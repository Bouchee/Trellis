"""Real legacy project to native, stale backup guards and exact content recovery."""
from pathlib import Path
import json
import os
import subprocess
import sys
import tempfile

exe = Path(sys.argv[1]).resolve()
env = {k:v for k,v in os.environ.items() if not k.startswith(("TRELLIS_", "GIT_"))}
env.update(CI="true", NO_COLOR="1", PYTHONDONTWRITEBYTECODE="1", GIT_CONFIG_NOSYSTEM="1",
           GIT_CONFIG_GLOBAL=os.devnull, TRELLIS_PYTHON_CMD="python" if os.name=="nt" else "python3")


def run(*args, fail=False):
    p = subprocess.run(args, cwd=root, capture_output=True, env=env, encoding="utf8", timeout=90)
    assert (p.returncode != 0) == fail, (args, p.stdout, p.stderr)
    return p.stderr if fail else p.stdout


def state():
    return {p.relative_to(root):p.read_bytes() for p in root.rglob("*")
            if p.is_file() and not any(k.startswith(".backup-") for k in p.parts)}


with tempfile.TemporaryDirectory() as tmp:
    env["TRELLIS_STATE_HOME"] = str(Path(tmp) / "device-state")
    root = Path(tmp) / "迁移 fixture"
    root.mkdir()
    legacy = [Path(sys.argv[2]).resolve()]
    run(*legacy,"init","--yes","--user","alice",
        "--codex","--droid","--claude","--with-statusline")
    # Only the fixture generator may use legacy tools. The native CLI gets an empty PATH.
    isolated = Path(tmp) / "empty-bin"
    isolated.mkdir()
    env["PATH"] = str(isolated)
    meta = root / ".trellis"
    version = meta / ".version"
    original_version = version.read_bytes()
    assert original_version.strip() == b"0.6.17"
    for value in ("0.6.18-beta.1", "0.6.18", "1.0.0", "invalid", "", None):
        if value is None:
            version.unlink()
        else:
            version.write_text(value)
        before = state()
        for mode in ("--dry-run", "--yes"):
            assert "<= 0.6.17" in run(exe, "update", "--migrate", mode, fail=True)
        assert before == state() and not list(meta.glob(".backup-*"))
    for value in ("0.6.9", "0.6.17-beta.1", "0.6.17+build.1"):
        version.write_text(value)
        before = state()
        run(exe, "update", "--migrate", "--dry-run")
        assert before == state()
    version.write_bytes(original_version)
    custom = meta / "scripts/mine.py"
    custom.write_text("local")
    hook = root / ".codex/hooks/session-start.py"
    saved = hook.read_bytes()
    hook.write_text("modified")
    before = state()
    assert "Blocked migration" in run(exe,"update","--migrate","--dry-run")
    run(exe,"update","--migrate","--yes",fail=True)
    assert before == state()
    hook.write_bytes(saved)
    receipt=meta/".template-hashes.json"
    info=json.loads(receipt.read_bytes())
    info["hashes"].pop(".trellis/workflow.md",None)
    cache=".trellis/scripts/common/__pycache__/fixture.cpython-312.pyc"
    (root/cache).parent.mkdir(exist_ok=True)
    (root/cache).write_bytes(b"opaque")
    info["hashes"][cache]="old cache entry"
    receipt.write_text(json.dumps(info), encoding="utf8")
    workflow=meta/"workflow.md"
    original=workflow.read_bytes()
    workflow.write_bytes(original+b"local edit")
    changed=state()
    assert "Blocked migration" in run(exe,"update","--migrate","--dry-run")
    run(exe,"update","--migrate","--yes",fail=True)
    assert state()==changed
    workflow.write_bytes(original)
    runtime = meta/".runtime"
    markers = {"idle-"+"a"*64+".marker": b"f"*64,
               "update-check-codex_123.marker": b"checked\n",
               "update-check-dsh_session-123.marker": b"checked\r\n"}
    retained = {"idle-invalid.marker": b"a"*64, "idle-"+"c"*64+".marker": b"z"*64,
                "update-check-custom.marker": b"user", "update-check-.marker": b"checked\n",
                "sessions/update-check-local.marker": b"checked\n",
                "shell-tickets/idle-"+"d"*64+".marker": b"e"*64}
    for name,body in {**markers,**retained}.items():
        path = runtime/name
        path.parent.mkdir(parents=True,exist_ok=True)
        path.write_bytes(body)
    empty = root/".codex/skills"
    empty.mkdir(exist_ok=True)
    kept = root/".factory/hooks/.keep"
    kept.parent.mkdir(parents=True,exist_ok=True)
    kept.write_bytes(b"local")
    pyc = meta/"scripts/__pycache__/task.cpython-312.pyc"
    pyc.parent.mkdir(exist_ok=True)
    for tag,magic in (("312",b"\xcb\r"),("313.opt-1",b"\xf3\r"),("314.opt-2",b"\x2b\x0e")):
        pyc.with_name(f"task.cpython-{tag}.pyc").write_bytes(magic+b"\r\n"+bytes(12)+b"\xe3"+bytes(80))
    malformed = pyc.with_name("task.cpython-313.pyc")
    malformed.write_bytes(b"user"*32)
    before = state()
    preview = run(exe,"update","--migrate","--dry-run")
    assert "Blocked migration" not in preview, preview[-1200:]
    assert before == state()
    run(exe,"update","--yes",fail=True)
    result = run(exe,"update","--migrate","--yes")
    backup = next(meta.glob(".backup-*"))
    digest = result.split("Restore SHA256: ")[1].strip()
    assert preview.count("[legacy marker]")==len(markers)
    assert all(not (runtime/name).exists() for name in markers)
    assert all((runtime/name).read_bytes()==body for name,body in retained.items())
    assert "prune .codex/skills" in preview and "task.cpython-312.pyc" in preview
    assert not empty.exists() and not pyc.exists() and not hook.parent.exists()
    assert kept.read_bytes()==b"local" and malformed.read_bytes()==b"user"*32
    assert not hook.exists() and not (meta/"scripts/task.py").exists() and custom.read_text()=="local"
    assert (meta/".format-version").is_file()
    for key, value in before.items():
        if str(key.as_posix()).startswith((".trellis/tasks/",".trellis/spec/",".trellis/workspace/",".trellis/.developer",".trellis/.runtime/")):
            if key.parent!=Path(".trellis/.runtime") or key.name not in markers:
                assert (root/key).read_bytes()==value
    assert "trellis hook statusline" in (root/".claude/settings.json").read_text("utf8")
    assert cache not in json.loads(receipt.read_bytes())["hashes"]
    assert (root/cache).read_bytes()==b"opaque"
    after = state()
    assert "No changes needed" in run(exe,"update","--yes")
    assert after == state()
    restore = [exe,"restore-migration",backup.name,"--sha256",digest]
    run(*restore)
    run(*restore[:-1],"0"*64,"--yes",fail=True)
    workflow=meta/"workflow.md"
    workflow.write_text("edited after migration")
    run(*restore,"--yes",fail=True)
    assert workflow.read_text()=="edited after migration"
    workflow.write_bytes(after[workflow.relative_to(root)])
    run(*restore,"--yes")
    assert state()==before and empty.is_dir()
    for item in (custom,root/cache,malformed,kept):
        item.unlink()
    before = state()
    result = run(exe,"update","--migrate","--yes")
    assert not (meta/"scripts").exists() and not kept.parent.exists()
    second = next(p for p in meta.glob(".backup-*") if p!=backup)
    run(exe,"restore-migration",second.name,"--sha256",result.split("Restore SHA256: ")[1].strip(),"--yes")
    assert state()==before and kept.parent.is_dir()
    # Simulate two devices importing the same shared state before removing shared copies.
    (runtime/"sessions/update-check-local.marker").unlink()
    session = runtime/"sessions/codex_a.json"
    session.write_bytes(b'{"current_task":null}')
    run(exe,"update","--migrate","--yes")
    shared = state()
    for device in ("first","second"):
        env["TRELLIS_STATE_HOME"] = str(Path(tmp)/device)
        local = Path(run(exe,"local-state","--import").strip())
        assert local.parent == Path(tmp)/device
        assert (local/".developer").read_bytes()==(meta/".developer").read_bytes()
        copied = local/".runtime/sessions"/session.name
        assert copied.read_bytes()==session.read_bytes()
        assert run(exe,"developer","get").strip()=="alice"
        run(exe,"local-state","--import")
        copied.write_bytes(b"{}")
        run(exe,"local-state","--import",fail=True)
        assert copied.read_bytes()==b"{}" and shared==state()
    print("PASS migration preview, custom files, conflict refusal, idempotence, verified restore")
