"""Assemble signed release assets from native package jobs. No tagging or publishing."""
from hashlib import sha256
import io
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tarfile
import tomllib
import zipfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
VERSION = tomllib.loads((ROOT/"Cargo.toml").read_text("utf8"))["workspace"]["package"]["version"]
META = json.loads((ROOT/"trellis-core/assets/versions.json").read_bytes())
TARGETS = {"windows-amd64": ("trellis.exe", "install.ps1"),
           "macos-arm64": ("trellis", "install.sh"),
           "linux-amd64": ("trellis", "install.sh")}


def checked_files(folder, platform, commit):
    exe, installer = TARGETS[platform]
    names = {exe, installer, "manifest.json", "SHA256SUMS", "BUILD.txt"}
    if {p.name for p in folder.iterdir()} != names:
        raise ValueError("Unexpected package contents")
    files = {name: (folder/name).read_bytes() for name in names}
    digest = sha256(files[exe]).hexdigest()
    expected = dict(schema=1, version=VERSION, platform=platform, filename=exe,
                    commit=commit, size=len(files[exe]), sha256=digest,
                    format=META["format"], workflow=META["workflow"])
    if json.loads(files["manifest.json"]) != expected:
        raise ValueError("Package does not match the release")
    if files["SHA256SUMS"] != f"{digest}  {exe}\n".encode():
        raise ValueError("Invalid checksum file")
    if files[installer].replace(b"\r\n", b"\n") != (HERE/installer).read_bytes().replace(b"\r\n", b"\n"):
        raise ValueError("Installer differs from release source")
    if files["BUILD.txt"].splitlines()[0] != commit.encode():
        raise ValueError("Unexpected build commit")
    # Bind the installer and metadata too, without changing the updater's schema.
    expected["files"] = {k: sha256(v).hexdigest() for k,v in files.items() if k != "manifest.json"}
    files["manifest.json"] = (json.dumps(expected, sort_keys=True, indent=2)+"\n").encode()
    return files


SIGNER = ROOT / "target/debug/examples" / ("sign.exe" if sys.platform == "win32" else "sign")


def signature(data):
    result = subprocess.run([SIGNER], input=data, capture_output=True)
    if result.returncode or not re.fullmatch(rb"[a-f0-9]{128}", result.stdout):
        raise ValueError("Release signature failed. Check the Ed25519 key and public key pin.")
    return result.stdout


def pack(platform, files):
    stream = io.BytesIO()
    if platform != "linux-amd64":
        with zipfile.ZipFile(stream, "w") as archive:
            for name, data in sorted(files.items()):
                entry = zipfile.ZipInfo(name)
                entry.create_system = 3
                entry.external_attr = (0o100755 if name in TARGETS[platform] else 0o100644) << 16
                archive.writestr(entry, data, compress_type=zipfile.ZIP_DEFLATED)
        return "zip", stream.getvalue()
    with tarfile.open(fileobj=stream, mode="w:gz") as archive:
        for name, data in sorted(files.items()):
            entry = tarfile.TarInfo(name)
            entry.mode = 0o755 if name in TARGETS[platform] else 0o644
            entry.size = len(data)
            archive.addfile(entry, io.BytesIO(data))
    return "tar.gz", stream.getvalue()


def check_release_identity(commit):
    result = subprocess.run([SIGNER, "--check-release-key"], capture_output=True)
    if result.returncode:
        raise ValueError("Release public key missing or inconsistent with installer")
    env = os.environ.copy()
    env.pop("TRELLIS_RELEASE_PRIVATE_KEY", None)
    head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, env=env, text=True)
    if head.strip() != commit:
        raise ValueError("Checked-out commit differs from the release commit")


def assemble(source, output, tag, commit):
    if tag != "rust-v"+VERSION or not re.fullmatch(r"\d+\.\d+\.\d+(?:-rc\.[1-9]\d*)?", VERSION):
        raise ValueError("Expected matching release tag")
    if not re.fullmatch("[a-f0-9]{40}",commit):
        raise ValueError("Invalid source commit")
    notes = HERE/"notes"/f"{tag}.md"
    if not notes.is_file() or not notes.read_text("utf8").strip():
        raise ValueError("Missing release notes")
    check_release_identity(commit)
    packages = {p: checked_files(source/("trellis-"+p),p,commit) for p in TARGETS}
    assets = {}
    for platform, files in packages.items():
        files["manifest.sig"] = signature(files["manifest.json"])
        ext, data = pack(platform, files)
        assets[f"trellis-{VERSION}-{platform}.{ext}"] = data
    sums = "".join(f"{sha256(v).hexdigest()}  {k}\n" for k,v in sorted(assets.items())).encode()
    assets["SHA256SUMS"] = sums
    assets["SHA256SUMS.sig"] = signature(sums)
    output.mkdir(parents=True,exist_ok=False)
    for name,data in assets.items():
        (output/name).write_bytes(data)
    for name, data in assets.items():
        if (output/name).read_bytes() != data:
            raise ValueError(f"Written release asset differs from signed content: {name}")


if __name__ == "__main__":
    assemble(Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3], sys.argv[4])
