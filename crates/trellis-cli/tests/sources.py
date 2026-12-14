"""Offline registry fixtures. No network or global Git identity required."""
from pathlib import Path
import json
import subprocess
import sys
import tempfile

binary = Path(sys.argv[1]).resolve()


def git(*args):
    subprocess.run(["git", "-c", "user.name=Fixture", "-c", "user.email=test@example.invalid",
                    "-c", "commit.gpgsign=false", "-c", "core.autocrlf=false", *args],
                   cwd=registry, check=True, capture_output=True)


def publish():
    git("add", "-A")
    git("commit", "-qm", "fixture")


def run(*args, ok=True):
    result = subprocess.run([binary, *args], cwd=root, encoding="utf8", capture_output=True, timeout=60)
    assert (result.returncode == 0) == ok, (args, result.stdout, result.stderr)
    return result.stdout


def snapshot():
    return {p.relative_to(root): p.read_bytes() if p.is_file() else None for p in root.rglob("*")}


with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp) / "project"
    registry = Path(tmp) / "registry"
    root.mkdir()
    registry.mkdir()
    git("init", "-q")
    index = registry / "index.json"
    entries = [{"type": "spec", "id": "demo", "name": "Demo", "path": "specs"},
               {"type": "workflow", "id": "tdd", "name": "TDD", "path": "custom.md"}]
    index.write_text(json.dumps({"templates": entries}))
    (registry / "specs").mkdir()
    doc = registry / "specs/guide.md"
    doc.write_bytes(b"initial")
    (registry / "custom.md").write_bytes(b"# Custom workflow")
    publish()
    source = "file://" + str(registry)
    init = ["init", "--claude", "--codex", "--yes", "--user", "alice", "--with-statusline"]
    remote = ["--registry", source, "--template", "demo"]
    run(*init, *remote, "--workflow-source", source, "--workflow", "tdd")
    base = root / ".trellis"
    guide = base / "spec/guide.md"
    assert guide.read_bytes() == b"initial"
    assert (base / "workflow.md").read_bytes() == b"# Custom workflow"
    if (base/".format-version").exists():
        assert (base/".workflow-version").read_text()=="custom:tdd"
    assert "statusLine" in json.loads((root / ".claude/settings.json").read_bytes())
    doc.write_bytes(b"next")
    publish()
    before = snapshot()
    assert "auto .trellis/spec/guide.md" in run("update", "--dry-run")
    assert before == snapshot()
    run("update", "--yes")
    assert guide.read_bytes() == b"next"
    assert (base / "workflow.md").read_bytes() == b"# Custom workflow"
    if (base/".format-version").exists():
        assert (base/".workflow-version").read_text()=="custom:tdd"
    guide.write_bytes(b"local")
    (registry / "specs/new.md").write_bytes(b"extra")
    publish()
    run(*init, *remote, "--append")
    assert guide.read_bytes() == b"local" and (base / "spec/new.md").read_bytes() == b"extra"
    run(*init, *remote, "--overwrite")
    assert guide.read_bytes() == b"next"
    assert any(p.read_bytes() == b"local" for p in base.glob(".backup-spec-*/spec/guide.md"))
    before = snapshot()
    for content in ["broken", json.dumps({"templates": [dict(entries[0], path="../escape")]})]:
        index.write_text(content)
        publish()
        run(*init, *remote, "--overwrite", ok=False)
        assert before == snapshot()
    run(*init, "--registry", "file://" + str(registry / "absent"), "--overwrite", ok=False)
    assert before == snapshot()
print("PASS registry refresh, workflow, statusline, append, overwrite and invalid sources")
