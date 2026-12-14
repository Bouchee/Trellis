"""Identity interoperability and Python session baselines in disposable repositories."""
import hashlib
import json
import re
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

source = Path(__file__).resolve().parents[2]
binary = [str(Path(sys.argv[1]).resolve())] if len(sys.argv) > 1 else None
env = {k: v for k, v in os.environ.items()
       if not k.startswith(("GIT_", "TRELLIS_"))}
env.update(PYTHONUTF8="1", PYTHONDONTWRITEBYTECODE="1", TRELLIS_CONTEXT_ID="fixture",
           GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1")


def run(root, cmd, code=0, **overrides):
    result = subprocess.run(cmd, cwd=root, env=dict(env, **overrides),
                            capture_output=True, encoding="utf-8")
    assert result.returncode == code, (cmd, result.returncode, result.stdout, result.stderr)
    return result.stdout.strip()


def python(script, *args):
    return [sys.executable, ".trellis/scripts/" + script + ".py", *args]


def exercise(base, use_native):
    root = base / "main tree"
    trellis = root / ".trellis"
    shutil.copytree(source / ".trellis/scripts", trellis / "scripts",
                    ignore=shutil.ignore_patterns("__pycache__"))
    workflow = source / ".trellis/workflow.md"
    if workflow.exists():
        shutil.copyfile(workflow, trellis / "workflow.md")
    else:
        (trellis / "workflow.md").write_text(
            "## Phase Index\n\nExample\n## Phase 1: Plan\n#### 2.1 Example\n"
            "[codex-sub-agent]\nSelected\n[/codex-sub-agent]\n[Claude Code]\nOther\n[/Claude Code]\n"
        )
    for args in (["init", "-q", "-b", "main"], ["config", "user.name", "Fixture"],
                 ["config", "user.email", "fixture@example.invalid"], ["add", ".trellis"],
                 ["commit", "-qm", "fixture"]):
        run(root, ["git", *args])
    name = "测试 Dev"
    identity = trellis / ".developer"
    workspace = trellis / "workspace" / name
    get = python("get_developer")
    if binary:
        run(root, binary + ["developer", "get"], code=1)
        run(root, binary + ["developer", "init", "--help"])
        for invalid in ("../outside", "a\\b", ".", "  ", "bad\nname"):
            run(root, binary + ["developer", "init", invalid], code=1)
        assert not identity.exists() and not workspace.parent.exists()
    init = binary + ["developer", "init"] if use_native else python("init_developer")
    run(root, [*init, name])
    assert run(root, get) == name
    initial = {f.name: f.read_text(encoding="utf-8") for f in workspace.iterdir()}
    assert set(initial) == {"journal-1.md", "index.md"}
    before = identity.read_bytes()
    run(root, [*init, "other"])
    assert identity.read_bytes() == before
    linked = base / "linked"
    run(root, ["git", "worktree", "add", "-q", "--detach", str(linked)])
    for reader in [get] + ([binary + ["developer", "get"]] if binary else []):
        assert run(linked, reader) == name
        assert not (linked / ".trellis/.developer").exists()
    (linked / ".trellis/.developer").write_text("name=local\n", encoding="utf-8")
    for reader in [get] + ([binary + ["developer", "get"]] if binary else []):
        assert run(linked, reader) == "local"
        assert run(linked, reader, TRELLIS_DEVELOPER="override") == "override"
    assert identity.read_bytes() == before
    run(root, python("task", "create", "Example", "-d", "fixture"))
    if binary:
        rows = json.loads(run(root, binary + ["task", "list", "--mine", "--json"]))
        assert rows["tasks"][0]["assignee"] == name
    with (trellis / "workflow.md").open("a", encoding="utf-8") as f:
        f.write("\n")
    for mode in ("default", "record", "packages", "phase"):
        output = run(root, python("get_context", "--mode", mode, "--json"))
        if binary:
            actual = run(root, binary + ["context", "--mode", mode, "--json"])
            if mode == "phase":
                assert actual == output
                flags = ["--mode", "phase", "--platform", "codex", "--step", "2.1"]
                assert run(root, binary + ["context", *flags]) == run(root, python("get_context", *flags))
            else:
                assert json.loads(actual) == json.loads(output), (mode, actual, output)
                rendered = run(root, binary + ["context", "--mode", mode])
                expected = run(root, python("get_context", "--mode", mode))
                if expected != rendered:
                    import difflib
                    raise AssertionError("\n".join(difflib.unified_diff(expected.splitlines(), rendered.splitlines())))
        if mode == "phase":
            assert "Phase Index" in output
        else:
            context = json.loads(output)
            if mode != "packages":
                assert context["developer"] == name
    args = python("add_session", "--title", "First", "--commit", "-", "--summary",
                  "测试", "--no-commit", "--idempotency-key", "sample")
    run(root, args)
    after = {f.name: f.read_bytes() for f in workspace.iterdir()}
    run(root, args)
    assert after == {f.name: f.read_bytes() for f in workspace.iterdir()}
    assert all(b"First" in content for content in after.values())
    assert not run(root, ["git", "diff", "--cached", "--name-only"])
    if binary:
        native = binary + ["session", "add"]
        run(root, native + args[2:])
        assert after == {f.name: f.read_bytes() for f in workspace.iterdir()}
        run(root, native + ["--title", "Bad", "--commit", "deadbee"], code=1)
        assert after == {f.name: f.read_bytes() for f in workspace.iterdir()}
        # An older journal used the same normalized input plus a date.
        first = workspace / "journal-1.md"
        content = first.read_text(encoding="utf-8")
        date = content.split("**Date**: ")[1].splitlines()[0]
        payload = dict(developer=name, title="First", summary="测试", package="", branch="main",
                       commits=[], changes=[], extra="", tests=[], next_steps=[],
                       idempotency_key="sample", date=date)
        digest = hashlib.sha256(json.dumps(payload, ensure_ascii=False, sort_keys=True).encode()).hexdigest()[:16]
        old = re.sub(r"v=2 fp=[a-f0-9]+", "fp=" + digest, content)
        assert old != content
        first.write_text(old, encoding="utf-8")
        run(root, native + args[2:])
        assert first.read_text(encoding="utf-8") == old
        first.write_bytes(after[first.name])
        # Hold the shared lock to reproduce overlapping Rust writers deterministically.
        with (root / ".git/trellis-session.lock").open("a+b") as lock:
            if os.name == "nt":
                import msvcrt
                msvcrt.locking(lock.fileno(), msvcrt.LK_NBLCK, 1)
            else:
                import fcntl
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            run(root, native + ["--title", "Contended", "--no-commit"], code=1)
        assert after == {f.name: f.read_bytes() for f in workspace.iterdir()}
        (trellis / "config.yaml").write_text("max_journal_lines: 45\n")
        oid = run(root, ["git", "rev-parse", "--short", "HEAD"])
        second = ["--title", "Second", "--commit", oid, "--change", "work", "--test", "test",
                  "--next-step", "next", "--idempotency-key", "second", "--no-commit"]
        run(root, native + second)
        rotated = {f.name: f.read_bytes() for f in workspace.iterdir()}
        assert b"Session 2:" in rotated["journal-2.md"]
        run(root, python("add_session", *second))
        assert rotated == {f.name: f.read_bytes() for f in workspace.iterdir()}
        (root / "unrelated").write_text("unrelated")
        run(root, ["git", "add", "unrelated"])
        run(root, native + second[:-1])
        head = run(root, ["git", "rev-parse", "HEAD"])
        assert run(root, ["git", "diff", "--cached", "--name-only"]) == "unrelated"
        run(root, native + second[:-1])
        assert run(root, ["git", "rev-parse", "HEAD"]) == head
        index = workspace / "index.md"
        index.write_text("invalid index")
        run(root, native + ["--title", "Fail", "--no-commit"], code=1)
        index.write_bytes(rotated["index.md"])
        assert rotated == {f.name: f.read_bytes() for f in workspace.iterdir()}
        # A different branch has already allocated a larger number.
        run(linked, ["git", "switch", "-qc", "journal-branch"])
        peer = linked / ".trellis/workspace" / name
        peer.mkdir(parents=True)
        (peer / "journal-1.md").write_text("## Session 9: Other worktree\n")
        run(linked, ["git", "add", ".trellis/workspace"])
        run(linked, ["git", "commit", "-qm", "journal nine"])
        assert run(root, native + ["--title", "Next", "--no-commit"]) == "Session 10"
        assert run(root, ["git", "diff", "--cached", "--name-only"]) == "unrelated"
        assert run(root, binary + ["context", "--mode", "record", "--json"],
                   TRELLIS_CONTEXT_ID="other") != ""
        for cmd in (binary + ["context"], python("get_context")):
            record = [*cmd, "--mode", "record", "--json"]
            assert json.loads(run(root, record, TRELLIS_CONTEXT_ID="other"))["currentTask"] is None
            assert json.loads(run(root, record))["currentTask"]["name"] == "example"
        print("PASS legacy marker, lock contention, cross-branch numbering and session isolation")
        print("PASS mixed retries, rollover, scoped commit and rollback")
    print("PASS", "Rust" if use_native else "Python", "init, worktree, context, journal retry")
    return initial


with tempfile.TemporaryDirectory(prefix="trellis-identity-") as tmp:
    expected = exercise(Path(tmp) / "py", False)
    if binary:
        assert exercise(Path(tmp) / "rs", True) == expected
