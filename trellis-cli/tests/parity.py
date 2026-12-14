"""Run with python parity.py <path-to-built-trellis-rs> in a Trellis checkout."""
import json
import os
from pathlib import Path
import subprocess
import sys

root = Path(__file__).resolve().parents[2]
binary = Path(sys.argv[1]).resolve()
env = dict(os.environ, TRELLIS_DEVELOPER="zerob", PYTHONUTF8="1")


def read(*args):
    return json.loads(subprocess.check_output(args, cwd=Path(__file__).parent, env=env))


for flags in ([], ["--status", "planning"], ["--status", "in_progress"], ["--mine"]):
    reference = read(sys.executable, root / ".trellis/scripts/task.py", "list", "--json", *flags)
    native = read(binary, "task", "list", "--json", *flags)
    assert native == reference, flags
    print(flags, len(native["tasks"]))
    if not flags:
        context = read(binary, "context", "--json")
        branch = subprocess.check_output(["git", "branch", "--show-current"], cwd=root).decode().strip()
        assert context == dict(reference, branch=branch or None, developer=env["TRELLIS_DEVELOPER"])
    if flags == ["--mine"]:
        assert native == read(binary, "task", "list", "--assignee", env["TRELLIS_DEVELOPER"], "--json")
