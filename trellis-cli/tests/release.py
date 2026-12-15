"""Test the actual updater against a disposable signing key. Never access production keys."""
import hashlib
import importlib.util
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile
import zipfile
from unittest.mock import patch

source = Path(sys.argv[1]).resolve()
script = Path(__file__).resolve().parents[1]/"distribution/release.py"
spec = importlib.util.spec_from_file_location("rc_tools", script)
rc = importlib.util.module_from_spec(spec)
spec.loader.exec_module(rc)
manifest = json.loads((source/"manifest.json").read_bytes())
platform = manifest["platform"]
name, installer = rc.TARGETS[platform]
tag = "rust-v"+rc.VERSION
commit = manifest["commit"]
keys = json.loads(subprocess.check_output([rc.SIGNER, "--test-key"]))
os.environ.pop("TRELLIS_RELEASE_PRIVATE_KEY", None)
try:
    rc.signature(b"missing key")
except ValueError:
    pass
else:
    raise AssertionError("Accepted missing signing key")
with tempfile.TemporaryDirectory() as tmp:
    base = Path(tmp)
    folder = base/("trellis-"+platform)
    shutil.copytree(source,folder)
    files = rc.checked_files(folder,platform,commit)
    os.environ["TRELLIS_RELEASE_PRIVATE_KEY"], os.environ["TRELLIS_RELEASE_PUBLIC_KEY"] = keys
    # A valid disposable key must never pass the production trust check.
    try:
        rc.assemble(base, base/"rejected", tag, commit)
    except ValueError as error:
        assert "Release public key" in str(error)
        assert not (base/"rejected").exists()
    else:
        raise AssertionError("Disposable key passed production release validation")
    files["manifest.sig"] = rc.signature(files["manifest.json"])
    ext, payload = rc.pack(platform,files)
    assert ext == ("tar.gz" if platform == "linux-amd64" else "zip")
    if ext == "zip":
        with zipfile.ZipFile(io.BytesIO(payload)) as archive:
            if platform == "macos-arm64":
                for item in (name, installer):
                    assert (archive.getinfo(item).external_attr >> 16) & 0o777 == 0o755
            assert {n:archive.read(n) for n in archive.namelist()} == files
    else:
        with tarfile.open(fileobj=io.BytesIO(payload)) as archive:
            assert {n:archive.extractfile(n).read() for n in archive.getnames()} == files
            assert archive.getmember(name).mode == 0o755
    for n in ("manifest.json","manifest.sig"):
        (folder/n).write_bytes(files[n])
    def test_install():
        target = base.resolve() / "临时 bin"
        live = target / name
        receipt = target / ".trellis-sha256"
        env = dict(os.environ, TRELLIS_BIN_DIR=str(target), PATH=str(base))
        env.pop("TRELLIS_RELEASE_PRIVATE_KEY", None)

        def invoke(*args, ok=True):
            result = subprocess.run([folder / name, *args], cwd=base, env=env,
                                    capture_output=True, timeout=30)
            assert (result.returncode == 0) == ok, (args, result.stderr)

        install_args = ("install", "--key", keys[1])
        invoke("install", ok=False)  # An arbitrary signing key is not trusted by default.
        assert not target.exists()
        (folder / "manifest.sig").write_bytes(b"0" * 128)
        invoke(*install_args, ok=False)
        assert not target.exists()
        (folder / "manifest.sig").write_bytes(files["manifest.sig"])
        target.mkdir()
        live.write_bytes(b"unrelated")
        invoke(*install_args, ok=False)
        assert live.read_bytes() == b"unrelated"
        live.unlink()
        invoke(*install_args)
        invoke(*install_args)
        assert live.read_bytes() == files[name]
        assert receipt.read_text().strip() == manifest["sha256"]
        live.write_bytes(b"modified")
        invoke("uninstall", ok=False)
        invoke(*install_args, ok=False)
        assert live.read_bytes() == b"modified"
        receipt.write_text(hashlib.sha256(live.read_bytes()).hexdigest())
        invoke(*install_args)
        assert live.read_bytes() == files[name]
        if platform == "windows-amd64":
            prefix = ".trellis-retired-" + manifest["sha256"] + "."
            stale = target / (prefix + "abcdef123456")
            modified = target / (prefix + "abcdef123457")
            stale.write_bytes(files[name])
            modified.write_bytes(b"keep me")
            with stale.open("rb"):
                invoke(*install_args)
                assert stale.exists()
            invoke(*install_args)
            assert not stale.exists() and modified.read_bytes() == b"keep me"
        preserved = set(target.iterdir()) - {live, receipt}
        if platform == "windows-amd64":
            stale.write_bytes(files[name])
        subprocess.run([live, "uninstall"], cwd=base, env=env, check=True, timeout=30)
        assert not live.exists() and not receipt.exists()
        if platform == "windows-amd64":
            import time
            for _ in range(120):
                if set(target.iterdir()) == preserved:
                    break
                time.sleep(0.1)
            assert set(target.iterdir()) == preserved, list(target.iterdir())
        if platform != "windows-amd64":
            home = base.resolve() / "home"
            home.mkdir()
            env["SHELL"] = "/bin/bash"
            profile = home / (".zprofile" if platform == "macos-arm64" else ".profile")
            profile.write_text("export OTHER=keep")
            env.pop("TRELLIS_BIN_DIR")
            env["HOME"] = str(home)
            invoke(*install_args)
            invoke(*install_args)
            assert (home / ".local/bin/trellis").read_bytes() == files[name]
            assert profile.read_text() == 'export OTHER=keep\nexport PATH="$HOME/.local/bin:$PATH"\n'
            invoke("uninstall")
            assert not (home / ".local/bin/trellis").exists()
            assert profile.read_text().count(".local/bin") == 1
        print("PASS", platform, "signed CLI install, ownership, replacement and uninstall")

    test_install()
    exe = base/name
    shutil.copy2(folder/name,exe)
    (base/".trellis-sha256").write_text(hashlib.sha256(exe.read_bytes()).hexdigest())
    cmd = [exe,"upgrade","--package",folder,"--key",keys[1]]
    assert "newer: false" in subprocess.check_output(cmd, cwd=base, text=True)
    if len(sys.argv) == 3:
        # Rehearse the actual previous binary in a throwaway bin directory.
        old = Path(sys.argv[2]).resolve()
        previous = old.read_bytes()
        pin = hashlib.sha256(previous).hexdigest()
        install = base/"installed"
        install.mkdir()
        live = install/name
        shutil.copy2(old,live)
        (install/".trellis-sha256").write_text(pin)
        helper = base/("upgrade-helper"+old.suffix)
        shutil.copy2(old,helper)
        project = base/"shared project"
        project.mkdir()
        isolated = dict(os.environ, PATH=str(install), TRELLIS_STATE_HOME=str(base/"state"))
        for var in ("TRELLIS_RELEASE_PRIVATE_KEY","TRELLIS_RELEASE_PUBLIC_KEY","TRELLIS_DEVELOPER"):
            isolated.pop(var,None)
        def run(*args):
            return subprocess.check_output(args,cwd=project,env=isolated,text=True,encoding="utf8").strip()
        run(live,"init","--codex","--yes","--user","alice")
        before = {p:p.read_bytes() for p in project.rglob("*") if p.is_file()}
        options = [helper,"upgrade","--bin-dir",install]
        assert pin in run(*options,"--package",folder,"--key",keys[1],"--yes")
        assert live.read_bytes()==exe.read_bytes()
        assert run(live,"--version")=="trellis "+rc.VERSION
        assert {p:p.read_bytes() for p in project.rglob("*") if p.is_file()}==before
        shutil.copy2(exe,helper)
        run(*options,"--rollback",pin,"--yes")
        assert live.read_bytes()==previous
        assert {p:p.read_bytes() for p in project.rglob("*") if p.is_file()}==before
        print("PASS",run(live,"--version"),"->",rc.VERSION,"-> byte-identical rollback")
        run(exe,"update","--yes","--no-backup")
        assert (project/".trellis/.version").read_text()==rc.VERSION
        assert run(exe,"developer","get")=="alice"
        assert "No changes needed" in run(exe,"update","--yes")
        print("PASS independent workspace update and identity continuity")
    (folder/"manifest.json").write_bytes(files["manifest.json"]+b" ")
    assert subprocess.run(cmd,cwd=base,capture_output=True).returncode != 0
    (folder/"manifest.sig").unlink()
    shutil.copy2(source/"manifest.json",folder/"manifest.json")
    (folder/installer).write_bytes(b"tampered")
    try:
        rc.checked_files(folder,platform,commit)
    except ValueError:
        pass
    else:
        raise AssertionError("Accepted tampered installer")
    shutil.copy2(source/installer,folder/installer)
    os.environ["TRELLIS_RELEASE_PUBLIC_KEY"] = "00"*32
    try:
        rc.signature(b"wrong public key")
    except ValueError:
        pass
    else:
        raise AssertionError("Accepted wrong signing key")
    os.environ["TRELLIS_RELEASE_PUBLIC_KEY"] = keys[1]
    for other in rc.TARGETS.keys() - {platform}:
        alternate = base/("trellis-"+other)
        alternate.mkdir()
        other_name, other_installer = rc.TARGETS[other]
        shutil.copy2(rc.HERE/other_installer,alternate/other_installer)
        (alternate/other_name).write_bytes(b"fixture")
        fake = dict(manifest, platform=other, filename=other_name, size=7,
                    sha256=hashlib.sha256(b"fixture").hexdigest())
        (alternate/"manifest.json").write_text(json.dumps(fake))
        (alternate/"SHA256SUMS").write_bytes(f"{fake['sha256']}  {other_name}\n".encode())
        (alternate/"BUILD.txt").write_text(commit)
    output = base/"assets"
    # This fixture uses a disposable key and a synthetic checkout.
    with patch.object(rc, "check_release_identity") as identity:
        for wrong_tag, wrong_commit in ((tag+"-wrong",commit),(tag,"f"*40)):
            try:
                rc.assemble(base,output,wrong_tag,wrong_commit)
            except ValueError:
                assert not output.exists()
            else:
                raise AssertionError("Accepted mismatched candidate metadata")
        rc.assemble(base,output,tag,commit)
        identity.assert_called_with(commit)
    sums = (output/"SHA256SUMS").read_bytes()
    assert len(sums.splitlines()) == len(rc.TARGETS) and rc.signature(sums) == (output/"SHA256SUMS.sig").read_bytes()
    for line in sums.decode().splitlines():
        digest, filename = line.split()
        assert hashlib.sha256((output/filename).read_bytes()).hexdigest() == digest
print("PASS archive round trip, native manifest verification, tamper rejection and signing gates")
