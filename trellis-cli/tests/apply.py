"""Exercise update transactions in disposable projects."""
from pathlib import Path
import json
import os
import stat
import subprocess
import sys
import tempfile

binary = Path(sys.argv[1]).resolve()


def run(*flags, ok=True):
    result = subprocess.run([binary, *flags], cwd=root, capture_output=True,
                            encoding="utf8", timeout=60)
    assert (result.returncode == 0) == ok, (flags, result.stdout, result.stderr)
    return result.stdout + result.stderr


def state():
    return {p.relative_to(root): (p.stat().st_mode, p.read_bytes() if p.is_file() else None)
            for p in root.rglob("*")}


with tempfile.TemporaryDirectory() as tmp:
    os.environ["TRELLIS_STATE_HOME"] = str(Path(tmp) / "device-state")
    root = Path(tmp) / "项目 test"
    root.mkdir()
    run("init", "--yes", "--codex", "--user", "alice")
    base = root / ".trellis"
    workflow = base / "workflow.md"
    version = base / ".version"
    current = version.read_bytes()
    version.write_bytes(b"0.2.0")
    before = state()
    for flag in ("--yes", "-y"):
        for args in [(), ("--migrate",)]:
            assert "unexpected argument" in run("update", *args, flag, ok=False)
    assert state() == before
    run("update","--no-backup")
    assert version.read_bytes()==current and not list(base.glob(".backup-*"))
    template = workflow.read_bytes()
    old = b"local edits\n"
    workflow.write_bytes(old)
    before = state()
    run("update", ok=False)
    run("update", "--skip-all")
    assert state() == before
    run("update", "--create-new")
    copy = base / "workflow.md.new"
    assert copy.read_bytes() == template and workflow.read_bytes() == old
    copy.write_bytes(b"existing")
    run("update", "--create-new", ok=False)
    assert copy.read_bytes() == b"existing"
    version.write_bytes(b"0.2.0")
    lock = base / ".update.lock"
    lock.touch()
    before = state()
    run("update", "--force", ok=False)
    assert state() == before
    lock.unlink()
    mode = workflow.stat().st_mode
    workflow.chmod(stat.S_IREAD)
    try:
        before = state()
        run("update", "--force", ok=False)
        assert state() == before
    finally:
        workflow.chmod(mode)
    run("update", "--force")
    assert workflow.read_bytes() == template and version.read_bytes() == current
    assert any(p.read_bytes() == old for p in base.glob(".backup-*/files/.trellis/workflow.md"))
    before = state()
    run("update")
    assert state() == before
    if (base / ".workflow-version").exists():
        # Rust releases must never re-run historical Node migration manifests.
        version.write_bytes(b"0.1.0")
        folder=base/"structure"
        folder.mkdir()
        (folder/"custom").write_bytes(old)
        run("update")
        assert (folder/"custom").read_bytes()==old and version.read_bytes()==current
    else:
        version.write_bytes(b"0.4.0")
        src = root / ".factory/droids/check.md"
        src.parent.mkdir(parents=True)
        src.write_bytes(old)
        dest = src.with_name("trellis-check.md")
        dest.write_bytes(b"custom")
        before = state()
        run("update", "--force", "--migrate", ok=False)
        assert state() == before
        dest.unlink()
        run("update", "--force", ok=False)
        run("update", "--force", "--migrate")
        assert dest.read_bytes() == old and not src.exists() and version.read_bytes() == current
        before = state()
        run("update", "--migrate")
        assert state() == before
        receipt = base / ".template-hashes.json"
        version.write_bytes(b"0.1.0")
        folder = base / "structure"
        folder.mkdir()
        (folder / "custom").write_bytes(old)
        # A protected target that already contains user data must not be replaced.
        run("update", "--migrate", "--force", ok=False)
        assert (folder / "custom").read_bytes() == old
        assert json.loads(receipt.read_bytes())["__version"] == 2
print("PASS update backups, idempotence, collisions, lock and read-only guards")
