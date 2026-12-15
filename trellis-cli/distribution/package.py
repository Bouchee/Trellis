"""Verify a native binary and smoke-test its per-user installer before upload."""
from hashlib import sha256
import json
import os
from pathlib import Path
import platform
import shutil
import struct
import subprocess
import sys
import tempfile

binary = Path(sys.argv[1]).resolve()
dest = Path(sys.argv[2]).resolve()
windows = sys.platform == "win32"
name = "trellis.exe" if windows else "trellis"
script = "install.ps1" if windows else "install.sh"
data = binary.read_bytes()
if windows:
    offset, = struct.unpack_from("<I", data, 0x3C)
    assert data[:2] == b"MZ" and data[offset:offset + 6] == b"PE\0\0\x64\x86", "Expected PE AMD64"
elif sys.platform == "linux":
    if data[:6] != b"\x7fELF\x02\x01" or data[18:20] != b"\x3e\x00":
        raise ValueError("Expected Linux x86-64 ELF")
    headers = subprocess.check_output(["readelf", "-l", "-d", binary], text=True)
    if "INTERP" in headers or "NEEDED" in headers:
        raise ValueError("Linux release binary must be static")
else:
    assert sys.platform == "darwin" and platform.machine() == "arm64"
    assert struct.unpack_from("<II", data) == (0xFEEDFACF, 0x0100000C), "Expected Mach-O ARM64"
    subprocess.run(["codesign", "--verify", "--strict", binary], check=True)
dest.mkdir(parents=True, exist_ok=False)
shutil.copy2(binary, dest / name)
shutil.copy2(Path(__file__).with_name(script), dest / script)
checksum = sha256(data).hexdigest()
(dest / "SHA256SUMS").write_bytes(f"{checksum}  {name}\n".encode())
commit = os.environ.get("GITHUB_SHA") or subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
(dest / "BUILD.txt").write_text(f"{commit}\n{platform.system()} {platform.machine()}\n", encoding="utf8")

with tempfile.TemporaryDirectory() as tmp:
    info = json.loads(subprocess.check_output([binary, "version", "--json"], cwd=tmp))
    ref = os.environ.get("GITHUB_REF", "")
    if ref.startswith("refs/tags/") and ref != "refs/tags/rust-v" + info["cli"]:
        raise SystemExit("Rust tag does not match the binary")
    manifest = {
        "schema": 1, "version": info["cli"], "format": info["format"], "workflow": info["workflow"],
        "platform": "windows-amd64" if windows else ("linux-amd64" if sys.platform == "linux" else "macos-arm64"),
        "commit": commit, "filename": name, "size": len(data), "sha256": checksum,
    }
    (dest / "manifest.json").write_bytes((json.dumps(manifest, sort_keys=True, indent=2) + "\n").encode())
    folder = Path(tmp) / "user bin"
    folder.mkdir()
    installed = folder / name
    env = dict(os.environ, TRELLIS_BIN_DIR=str(folder), TRELLIS_STATE_HOME=str(Path(tmp)/"state"))
    command = ["pwsh", "-NoProfile", "-File", script] if windows else ["sh", script]

    def invoke(*args, ok=True):
        p = subprocess.run([*command, *args], cwd=dest, env=env, capture_output=True, timeout=45)
        assert (p.returncode == 0) == ok, (args, p.stdout, p.stderr)

    installed.write_bytes(b"unrelated")
    invoke(ok=False)
    assert installed.read_bytes() == b"unrelated"
    installed.unlink()
    check = dest / "SHA256SUMS"
    valid = check.read_bytes()
    check.write_bytes(b"0" * 64 + valid[64:])
    invoke(ok=False)
    assert not installed.exists()
    check.write_bytes(valid)
    invoke()
    invoke()
    assert installed.read_bytes() == data
    assert shutil.which("trellis", path=str(folder)) is not None
    out = subprocess.check_output([installed, "--version"], env=dict(env, PATH=str(folder)), text=True)
    assert out.strip() == "trellis " + manifest["version"]
    assert sha256(installed.read_bytes()).hexdigest() == manifest["sha256"]
    project = Path(tmp)/"project"
    project.mkdir()
    subprocess.run([installed, "init", "--codex", "--yes", "--user", "fixture"],
                   cwd=project, env=dict(env, PATH=str(folder)), check=True)
    assert not (project / ".trellis/scripts").exists()
    assert (project/".trellis/.version").read_text() == info["cli"]
    assert (project/".trellis/.workflow-version").read_text() == info["workflow"]
    invoke("-Uninstall" if windows else "uninstall")
    assert not installed.exists()
    print("PASS", out.strip(), checksum, name)
