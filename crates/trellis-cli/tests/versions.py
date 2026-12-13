"""Version domains and release guards, entirely offline."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import tomllib

exe = Path(sys.argv[1]).resolve()
repo = Path(__file__).resolve().parents[3]
cli = tomllib.loads((repo / "Cargo.toml").read_text("utf8"))["workspace"]["package"]["version"]
meta = json.loads((repo / "crates/trellis-core/assets/versions.json").read_bytes())
ref = os.environ.get("GITHUB_REF", "")
if ref.startswith("refs/tags/") and ref != "refs/tags/rust-v" + cli:
    raise SystemExit(f"Expected rust-v{cli}, got {ref}")


def run(*args, fail=False):
    p = subprocess.run([exe, *args], cwd=root, capture_output=True, encoding="utf8", timeout=30)
    assert (p.returncode != 0) == fail, (args, p.stdout, p.stderr)
    return p.stderr if fail else p.stdout.strip()


def snapshot():
    return {p: p.read_bytes() for p in root.rglob("*") if p.is_file()}


with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    assert run("--version") == "trellis " + cli
    assert json.loads(run("version", "--json")) == dict(meta, cli=cli, workspace=None)
    run("init", "--codex", "--yes", "--user", "test")
    marker = root / ".trellis/.format-version"
    assert marker.read_text() == str(meta["format"])
    assert (root / ".trellis/.version").read_text().strip() == meta["template"]
    marker.unlink()
    receipt = root / ".trellis/.template-hashes.json"
    data = json.loads(receipt.read_bytes())
    del data["hashes"][".trellis/.format-version"]
    receipt.write_text(json.dumps(data))
    before = snapshot()
    run("update", "--dry-run")
    assert snapshot() == before
    run("update", "--yes")
    assert marker.read_text() == str(meta["format"])
    for value in ("999", "invalid", ""):
        marker.write_text(value)
        before = snapshot()
        assert json.loads(run("version", "--json"))["workspace"]["format"] == value
        for cmd in [("init", "--force", "--yes"), ("update", "--force", "--allow-downgrade"),
                    ("developer", "init", "other")]:
            assert "Unsupported workspace format" in run(*cmd, fail=True)
        assert before == snapshot()
    print("PASS independent program, workspace, template and Rust tag versions")
