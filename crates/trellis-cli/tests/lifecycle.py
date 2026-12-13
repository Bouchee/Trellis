"""Compare lifecycle state in disposable repos; omit the binary for a Python baseline."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

source = Path(__file__).resolve().parents[3]
native = [str(Path(sys.argv[1]).resolve()), "task"] if len(sys.argv) > 1 else None


def exercise(root, rust_first):
    scripts = root / ".trellis/scripts"
    shutil.copytree(source / ".trellis/scripts", scripts, ignore=shutil.ignore_patterns("__pycache__"))
    (root / ".codex").mkdir()
    (root / ".trellis/config.yaml").write_text("packages:\n  cli:\n    path: crates\ndefault_package: cli\n")
    py = [sys.executable, str(scripts / "task.py")]
    first, second = (native or py, py) if rust_first else (py, native or py)
    cwd = root / "项目 A"
    cwd.mkdir()
    env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    env.update(PYTHONUTF8="1", TRELLIS_DEVELOPER="dev", GIT_CONFIG_NOSYSTEM="1",
               GIT_CONFIG_GLOBAL=os.devnull, GIT_TERMINAL_PROMPT="0")

    def run(cmd, *args, session="a", code=0):
        p = subprocess.run([*cmd, *args], cwd=cwd, capture_output=True,
                           env=dict(env, TRELLIS_CONTEXT_ID=session), encoding="utf-8")
        assert p.returncode == code, (cmd, args, p.returncode, p.stdout, p.stderr)
        return p.stdout.strip()

    def git(*args):
        return run(["git", "-C", str(root)], *args)

    def data(path):
        return json.loads((root / path / "task.json").read_text(encoding="utf-8"))

    git("init", "-q", "-b", "feature")
    git("config", "user.name", "Fixture")
    git("config", "user.email", "fixture@example.invalid")
    git("commit", "--allow-empty", "-qm", "initial")
    args = ["create", "测试 parent", "-s", "parent", "-d", "goal", "--meta", "key=a=b",
            "--base-branch", "main", "--no-start"]
    parent = run(first, *args)
    before = data(parent)
    assert before["meta"] == {"key": "a=b"} and before["package"] == "cli"
    run(first, *args, code=1)
    run(second, "bind", parent, code=1)
    run(second, "start", parent, code=1)
    assert data(parent) == before
    run(first, "current", code=1)
    run(second, "start", "parent", "--allow-empty-context")
    assert data(parent)["branch"] == "feature"
    for cmd in (first, second):
        assert run(cmd, "current") == parent
    assert json.loads(run(first, "current", "--json")) == json.loads(run(second, "current", "--json"))
    run(first, "bind", parent, session="b")
    run(second, "finish")
    assert run(first, "current", session="b") == parent
    assert data(parent)["status"] == "in_progress"
    child = run(first, "create", "Child", "-d", "child", "--parent", parent)
    assert run(second, "current") == child
    assert data(child)["parent"] == Path(parent).name
    assert data(parent)["children"] == [Path(child).name]
    run(second, "start", child, "--allow-empty-context")
    run(first, "archive", child, "--no-commit", code=1)
    assert data(child)["status"] == "in_progress"
    assert run(second, "current") == child
    archived = run(first, "archive", parent, "--no-commit")
    assert data(archived)["status"] == "completed" and data(child)["parent"] is None
    run(second, "current", session="b", code=1)
    run(first, *args, code=1)
    assert git("log", "-1", "--format=%s") == "initial"
    git("add", child)
    git("commit", "-qm", "track child")
    (root / "unrelated").write_text("unrelated")
    git("add", "unrelated")
    dest = run(second, "archive", child, "--skip-branch-validation")
    assert data(dest)["completedAt"]
    assert git("log", "-1", "--format=%s") == "chore(task): archive " + Path(child).name
    assert git("diff", "--cached", "--name-only") == "unrelated"
    run(first, "current", code=1)
    print("PASS", first[0], "->", second[0])
    return before


with tempfile.TemporaryDirectory(prefix="trellis lifecycle ") as tmp:
    a = exercise(Path(tmp) / "a", True)
    b = exercise(Path(tmp) / "b", False)
    assert a == b, (a, b)


if native:
    with tempfile.TemporaryDirectory(prefix="trellis hooks ") as tmp:
        repo = Path(tmp)
        shutil.copytree(source / ".trellis/scripts", repo / ".trellis/scripts",
                        ignore=shutil.ignore_patterns("__pycache__"))
        events = ["after_create", "after_start", "after_finish", "after_archive"]
        (repo / ".trellis/config.yaml").write_text(
            "hooks:\n" + "".join(f"  {event}:\n    - echo {event} >> events.txt\n" for event in events)
        )
        for args in (["create", "demo", "-d", "hooks"], ["start", "demo"],
                     ["finish"], ["archive", "demo", "--no-commit"]):
            subprocess.run(native + args, cwd=repo, check=True,
                           env=dict(os.environ, TRELLIS_CONTEXT_ID="test", TRELLIS_DEVELOPER="dev"))
        assert [s.strip() for s in (repo / "events.txt").read_text().splitlines()] == events
        print("PASS hook order")
