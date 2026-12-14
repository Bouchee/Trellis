"""Build an isolated old version. Generate a disposable signing key per fixture."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

repo = Path(__file__).resolve().parents[2]
exe = Path(sys.argv[1]).resolve()
windows = os.name == "nt"
name = "trellis.exe" if windows else "trellis"
version = subprocess.check_output([exe, "--version"], text=True).split()[1]


def call(*args, fail=False):
    p = subprocess.run([helper, "upgrade", "--bin-dir", folder, *args], cwd=base,
                       capture_output=True, encoding="utf8", timeout=40)
    assert (p.returncode != 0) == fail, (args, p.stdout, p.stderr)
    return p.stdout.strip()


def sign():
    (package/"manifest.json").write_bytes(json.dumps(meta).encode())
    signer = repo / "target/debug/examples" / ("sign.exe" if windows else "sign")
    private, public = json.loads(subprocess.check_output([signer, "--test-key"]))
    env = dict(os.environ, TRELLIS_RELEASE_PRIVATE_KEY=private, TRELLIS_RELEASE_PUBLIC_KEY=public)
    signature = subprocess.check_output([signer], input=(package/"manifest.json").read_bytes(), env=env)
    (package/"manifest.sig").write_bytes(signature)
    return public


with tempfile.TemporaryDirectory() as tmp:
    base = Path(tmp)
    package = base/"package"
    folder = base/"installed bin"
    folder.mkdir()
    package.mkdir()
    source = base/"source"
    for package_dir in ("trellis-cli", "trellis-core"):
        shutil.copytree(repo / package_dir, source / package_dir, ignore=shutil.ignore_patterns("target", "__pycache__"))
    for f in ["Cargo.toml","Cargo.lock"]:
        content=(repo/f).read_text("utf8")
        if f=="Cargo.toml":
            content=content.replace(f'version = "{version}"','version = "0.0.1"',1)
        else:
            for crate in ["trellis-core","trellis-rs"]:
                prefix=f'name = "{crate}"\nversion = '
                content=content.replace(prefix+f'"{version}"',prefix+'"0.0.1"')
        (source/f).write_text(content,"utf8")
    subprocess.run(["cargo","build","--offline","--locked","-q","--target-dir",base/"build"],
                   cwd=source,check=True,timeout=480)
    old = base/"build/debug"/exe.name
    helper = base/name
    shutil.copy2(old,helper)
    target=folder/name
    shutil.copy2(old,target)
    receipt=folder/".trellis-sha256"
    pin=hashlib.sha256(old.read_bytes()).hexdigest()
    receipt.write_text(pin)
    shutil.copy2(exe,package/name)
    meta={"schema":1,"version":version,"platform":{"win32":"windows-amd64","darwin":"macos-arm64","linux":"linux-amd64"}[sys.platform],
          "filename":name,"size":exe.stat().st_size,"sha256":hashlib.sha256(exe.read_bytes()).hexdigest()}
    args=["--package",package,"--key"]
    key=sign()
    assert "newer: true" in call(*args,key)
    call(*args,"00"*32,"--yes",fail=True)
    call("--package",base/"missing","--key",key,fail=True)
    (package/name).write_bytes(b"damaged")
    call(*args,key,"--yes",fail=True)
    shutil.copy2(exe,package/name)
    meta["version"]="999.0.0"
    call(*args,sign(),"--yes",fail=True)
    meta["version"]=version
    key=sign()
    lock=folder/".trellis-upgrade.lock"
    lock.touch()
    call(*args,key,"--yes",fail=True)
    lock.unlink()
    if windows:
        with target.open("rb"):
            call(*args,key,"--yes",fail=True)
    assert receipt.read_text()==pin and target.read_bytes()==old.read_bytes()
    assert pin in call(*args,key,"--yes")
    assert target.read_bytes()==exe.read_bytes() and receipt.read_text()==meta["sha256"]
    shutil.copy2(exe,helper)
    call(*args,key,"--yes",fail=True)
    assert pin in call("--rollback",pin)
    backup=folder/(".trellis-previous-"+pin)
    backup.write_bytes(b"damage")
    call("--rollback",pin,"--yes",fail=True)
    shutil.copy2(old,backup)
    call("--rollback",pin,"--yes")
    assert target.read_bytes()==old.read_bytes() and receipt.read_text()==pin
    print("PASS offline signature, missing package, damage, version, contention, upgrade and rollback")
