"""Pass one synthetic workspace between native runners without distributing test artifacts."""
import base64
from hashlib import sha256
import io
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import zipfile

binary = Path(sys.argv[1]).resolve()
device = sys.platform
env = {k: v for k, v in os.environ.items() if not k.startswith(("GIT_", "TRELLIS_", "PART"))}
env.update(TRELLIS_CONTEXT_ID="fixture_" + device, PATH=str(binary.parent))


def run(*args):
    return subprocess.run([binary, *args], cwd=root, env=env, check=True, timeout=45,
                          stdout=subprocess.PIPE, encoding="utf8").stdout.strip()


def shared():
    for file in sorted(root.rglob("*")):
        path = file.relative_to(root)
        if not file.is_file() or {".runtime", ".developer", ".current-task"} & set(path.parts):
            continue
        yield path.as_posix(), file.read_bytes()


with tempfile.TemporaryDirectory() as folder:
    env["TRELLIS_STATE_HOME"] = str(Path(folder) / "device-state")
    root = Path(folder) / "shared fixture"
    root.mkdir()
    if device == "linux":
        run("init", "--yes", "--user", "origin", "--codex")
        task = run("task", "create", "Runner handoff", "-d", "Fixture", "--no-start")
        run("task", "add-context", task, "implement", ".trellis/workflow.md", "fixture")
        run("task", "add-context", task, "check", ".trellis/workflow.md", "fixture")
        run("task", "start", task)
        run("session", "add", "--title", "Linux origin", "--no-commit")
        data = io.BytesIO()
        with zipfile.ZipFile(data, "w", zipfile.ZIP_DEFLATED) as archive:
            for key, value in shared():
                archive.writestr(key, value)
        encoded = base64.b64encode(data.getvalue()).decode()
        # Keep the compressed fixture in job outputs. Split to fit Windows env values.
        assert len(encoded) < 240000
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf8") as out:
            for i in range(8):
                print(f"part{i}={encoded[i*30000:(i+1)*30000]}", file=out)
        print("Fixture bytes", len(encoded), sha256(data.getvalue()).hexdigest())
    else:
        data = base64.b64decode("".join(os.environ[f"PART{i}"] for i in range(8)))
        print("Receiving", sha256(data).hexdigest())
        with zipfile.ZipFile(io.BytesIO(data)) as archive:
            for entry in archive.infolist():
                path = root / entry.filename
                assert path.resolve().is_relative_to(root.resolve()) and ":" not in entry.filename
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(archive.read(entry))
        initial = dict(shared())
        assert not (root / ".trellis/.developer").exists()
        run("developer", "init", device)
        task, = (root / ".trellis/tasks").glob("*-runner-handoff")
        ref = task.relative_to(root).as_posix()
        run("task", "bind", ref)
        assert run("task", "current") == ref
        assert "workflow.md" in run("task", "list-context", ref)
        assert "Linux origin" in run("mem", "search", "Linux origin")
        run("session", "add", "--title", "Resumed " + device, "--no-commit")
        assert "Resumed " + device in run("mem", "search", "Resumed")
        status = run("update", "--yes")
        assert "No changes needed." in status, status
        final = dict(shared())
        assert all(final[k] == v for k, v in initial.items() if not k.startswith(".trellis/workspace/"))
        print("PASS Linux workspace resumed on", device)
