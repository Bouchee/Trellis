"""Build an isolated old version. Generate a disposable signing key per fixture."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

repo = Path(__file__).resolve().parents[3]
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
    return subprocess.check_output(["node","-e", """
        const crypto=require('node:crypto'),fs=require('node:fs');
        const {publicKey,privateKey}=crypto.generateKeyPairSync('ed25519');
        fs.writeFileSync('manifest.sig',crypto.sign(null,fs.readFileSync('manifest.json'),privateKey).toString('hex'));
        process.stdout.write(publicKey.export({format:'der',type:'spki'}).subarray(-32).toString('hex'));
    """], cwd=package, text=True)


with tempfile.TemporaryDirectory() as tmp:
    base = Path(tmp)
    package = base/"package"
    folder = base/"installed bin"
    folder.mkdir()
    package.mkdir()
    source = base/"source"
    shutil.copytree(repo/"crates",source/"crates",ignore=shutil.ignore_patterns("target","__pycache__"))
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
    meta={"schema":1,"version":version,"platform":"windows-amd64" if windows else "macos-arm64",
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
