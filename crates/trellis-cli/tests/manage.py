"""Native task metadata without a Python workspace."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

binary = Path(sys.argv[1]).resolve()
env = dict(os.environ, TRELLIS_DEVELOPER="alice", TRELLIS_CONTEXT_ID="fixture")


def task(*args, ok=True):
    result = subprocess.run([binary, "task", *args], cwd=root, capture_output=True, env=env,
                            encoding="utf8", timeout=15)
    assert (result.returncode == 0) == ok, (args, result.stderr, result.stdout)
    return result.stdout.strip()


def record(name):
    return json.loads((root / name / "task.json").read_bytes())


with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    (root / ".trellis/tasks").mkdir(parents=True)
    (root / ".codex").mkdir()
    parent = task("create", "parent", "-d", "goal", "--no-start")
    child = task("create", "child", "-d", "scope", "--no-start")
    task("set-branch", child, "feature/test")
    task("set-base-branch", child, "main")
    task("set-scope", child, "cli")
    task("set-meta", child, "notes", "测试")
    assert record(child)["meta"]["notes"] == "测试" and record(child)["scope"] == "cli"
    task("set-branch", child, "../invalid", ok=False)
    task("add-subtask", parent, child)
    task("add-subtask", child, parent, ok=False)
    task("add-context", child, "../escape", child, ok=False)
    task("add-context", child, "implement", "../outside", ok=False)
    for name in ["implement", "check"]:
        for _ in range(2):
            task("add-context", child, name, child + "/prd.md", "context")
        assert len((root / child / (name + ".jsonl")).read_text().splitlines()) == 1
    task("validate", child)
    task("start", child)
    assert child in task("list-context", child)
    renamed = task("rename", child, "renamed", "--dry-run")
    assert task("current") == child and not (root / renamed).exists()
    assert task("rename", child, "renamed") == renamed == task("current")
    assert record(parent)["children"] == [Path(renamed).name]
    assert renamed in task("list-context", renamed)
    task("validate", renamed)
    task("remove-subtask", parent, renamed)
    assert record(renamed)["parent"] is None and not record(parent)["children"]
    task("finish")
    archive = task("archive", renamed, "--no-commit")
    assert archive in task("list-archive")
    task("validate", archive)
    assert archive in json.loads(task("list-archive", "--json"))["tasks"]
print("PASS metadata, context, task graph, rename and archived self references")
