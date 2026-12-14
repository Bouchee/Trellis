"""Version domains and release guards, entirely offline."""
import gzip
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import tomllib

exe = Path(sys.argv[1]).resolve()
repo = Path(__file__).resolve().parents[2]
cli = tomllib.loads((repo / "Cargo.toml").read_text("utf8"))["workspace"]["package"]["version"]
meta = json.loads((repo / "trellis-core/assets/versions.json").read_bytes())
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
    root = Path(tmp)/"project"
    root.mkdir()
    os.environ["TRELLIS_STATE_HOME"]=str(Path(tmp)/"device")
    assert run("--version") == "trellis " + cli
    assert json.loads(run("version", "--json")) == dict(meta, cli=cli, workspace=None)
    run("init", "--codex", "--yes", "--user", "test")
    marker = root / ".trellis/.format-version"
    assert marker.read_text() == str(meta["format"])
    version = root/".trellis/.version"
    workflow = root/".trellis/.workflow-version"
    assert version.read_text().strip() == cli
    assert workflow.read_text() == meta["workflow"] == "pstack-ste@1.3.1"
    assert json.loads(run("version","--json"))["workspace"]["workflow"] == meta["workflow"]
    receipt = root/".trellis/.template-hashes.json"
    before = snapshot()
    assert "without --migrate" in run("update", "--migrate", "--yes", fail=True)
    assert snapshot() == before
    for previous in ("0.6.16", "0.6.17"):
        # Exercise downgrade guards independently of the historical counter.
        version.write_text("999.0.0")
        before = snapshot()
        assert "blocked" in run("update","--yes") and snapshot()==before
        workflow.unlink()
        assert "blocked" in run("update","--yes")
        version.write_text(previous)
        data = json.loads(receipt.read_bytes())
        del data["hashes"][".trellis/.workflow-version"]
        receipt.write_text(json.dumps(data))
        before = snapshot()
        version.write_text("0.6.18")
        unsupported = snapshot()
        assert "<= 0.6.17" in run("update", "--yes", "--allow-downgrade", fail=True)
        assert snapshot() == unsupported
        version.write_text(previous)
        assert ".workflow-version" in run("update","--dry-run") and snapshot()==before
        run("update","--yes","--no-backup")
        assert workflow.read_text()==meta["workflow"] and version.read_text()==cli
        assert "No changes needed" in run("update","--yes")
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
    marker.unlink()
    legacy = json.loads(gzip.decompress((repo / "trellis-core/assets/legacy-templates.json.gz").read_bytes()))
    for host in ("python", "python3"):
        hashes = {}
        for path, (index, owned) in legacy[host]["projects"]["fullstack"].items():
            if owned and path.startswith(".trellis/scripts/"):
                script = root / path
                script.parent.mkdir(parents=True, exist_ok=True)
                body = legacy["strings"][index].replace("\r\n", "\n")
                script.write_text(body, encoding="utf8")
                hashes[path] = hashlib.sha256(body.encode()).hexdigest()
        receipt.write_text(json.dumps({"__version": 2, "hashes": hashes}))
        before = snapshot()
        result = json.loads(run("migration-check"))
        assert result["read_only"] and len(hashes) == 28
        assert result["scripts"] == dict.fromkeys(hashes, "verified")
        assert snapshot() == before
    custom = root / ".trellis/scripts/custom.py"
    custom.write_bytes(b"custom")
    (root / ".trellis/scripts/task.py").write_bytes(b"edited")
    receipt.write_text("{}")
    before = snapshot()
    rows = json.loads(run("migration-check"))["scripts"]
    assert rows[".trellis/scripts/custom.py"] == "unknown"
    assert rows[".trellis/scripts/task.py"] == "modified"
    assert rows[".trellis/scripts/get_context.py"] == "unconfirmed"
    assert before == snapshot()
    receipt.write_text("{")
    before = snapshot()
    run("migration-check", fail=True)
    assert before == snapshot()
    if os.name != "nt":
        receipt.write_text("{}")
        (custom.parent / "link").symlink_to(custom)
        assert "linked" in run("migration-check", fail=True)
    print("PASS read-only legacy inventory and preservation")
    print("PASS CLI version transition, format, workflow and Rust tag guards")
