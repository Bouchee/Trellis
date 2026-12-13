"""Real legacy project to native, stale backup guards and exact content recovery."""
from pathlib import Path
import json
import os
import subprocess
import sys
import tempfile

repo = Path(__file__).resolve().parents[3]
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
    root = Path(tmp) / "迁移 fixture"
    root.mkdir()
    stub = Path(tmp) / "offline.cjs"
    stub.write_text("global.fetch=async()=>({ok:false});")
    legacy = [Path(sys.argv[2]).resolve()] if len(sys.argv)>2 else ["node","--require",stub,repo/"packages/cli/bin/trellis.js"]
    run(*legacy,"init","--yes","--user","alice",
        "--codex","--cursor","--claude","--with-statusline")
    meta = root / ".trellis"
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
    before = state()
    preview = run(exe,"update","--migrate","--dry-run")
    assert "Blocked migration" not in preview, preview[-1200:]
    assert before == state()
    run(exe,"update","--yes",fail=True)
    result = run(exe,"update","--migrate","--yes")
    backup = next(meta.glob(".backup-*"))
    digest = result.split("Restore SHA256: ")[1].strip()
    assert not hook.exists() and not (meta/"scripts/task.py").exists() and custom.read_text()=="local"
    assert (meta/".format-version").is_file()
    for key, value in before.items():
        if str(key.as_posix()).startswith((".trellis/tasks/",".trellis/spec/",".trellis/workspace/",".trellis/.developer",".trellis/.runtime/")):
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
    assert state()==before
    print("PASS migration preview, custom files, conflict refusal, idempotence, verified restore")
