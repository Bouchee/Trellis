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

    # AC-1, AC-3, AC-4, AC-6 CLI end-to-end regressions (stdout/stderr/exit codes)
    with tempfile.TemporaryDirectory(prefix="trellis regressions ") as tmp:
        base = Path(tmp)
        env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_") and k != "TRELLIS_DEVELOPER"}
        env.update(PYTHONUTF8="1", GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull, GIT_TERMINAL_PROMPT="0")

        def run_cli(cwd, args, *, session="pi_cli1", dev="dev", code=0):
            e = dict(env, TRELLIS_CONTEXT_ID=session)
            if dev is not None:
                e["TRELLIS_DEVELOPER"] = dev
            p = subprocess.run(native + args, cwd=cwd, capture_output=True, env=e, encoding="utf-8")
            assert p.returncode == code, (args, p.returncode, p.stdout, p.stderr)
            return p

        def git_in(cwd, *args):
            p = subprocess.run(["git", "-C", str(cwd), *args], capture_output=True, env=env, encoding="utf-8")
            assert p.returncode == 0, (args, p.stderr)
            return p.stdout.strip()

        # AC-1: .trellis/ gitignored (untracked -> exit 0 + warning, no `Use -f`; tracked -> exit 1 + warning, no `Use -f`)
        repo = base / "ac1"
        (repo / ".trellis").mkdir(parents=True)
        git_in(repo, "init", "-q", "-b", "feature")
        git_in(repo, "config", "user.name", "Fixture")
        git_in(repo, "config", "user.email", "fixture@example.invalid")
        git_in(repo, "commit", "--allow-empty", "-qm", "init")
        (repo / ".gitignore").write_text(".trellis/\n")
        t1 = run_cli(repo, ["create", "Ign Untracked", "-d", "goal", "--base-branch", "main"]).stdout.strip()
        p_arch = run_cli(repo, ["archive", t1, "--skip-branch-validation"])
        assert p_arch.stdout.strip().startswith(".trellis/tasks/archive/")
        assert "Do NOT use `git add -f .trellis/`" in p_arch.stderr
        assert "Use -f" not in p_arch.stderr

        repo2 = base / "ac1-tracked"
        (repo2 / ".trellis").mkdir(parents=True)
        git_in(repo2, "init", "-q", "-b", "feature")
        git_in(repo2, "config", "user.name", "Fixture")
        git_in(repo2, "config", "user.email", "fixture@example.invalid")
        git_in(repo2, "commit", "--allow-empty", "-qm", "init")
        t2 = run_cli(repo2, ["create", "Ign Tracked", "-d", "goal", "--base-branch", "main"]).stdout.strip()
        git_in(repo2, "add", "--", t2)
        git_in(repo2, "commit", "-qm", "track")
        (repo2 / ".gitignore").write_text(".trellis/\n")
        p_fail = run_cli(repo2, ["archive", t2, "--skip-branch-validation"], code=1)
        assert "Do NOT use `git add -f .trellis/`" in p_fail.stderr
        assert "Use -f" not in p_fail.stderr

        # AC-3: start warns when branch == base_branch; archive warns when recorded branch deleted
        repo3 = base / "ac3"
        (repo3 / ".trellis").mkdir(parents=True)
        git_in(repo3, "init", "-q", "-b", "main")
        git_in(repo3, "config", "user.name", "Fixture")
        git_in(repo3, "config", "user.email", "fixture@example.invalid")
        git_in(repo3, "commit", "--allow-empty", "-qm", "init")
        t3 = run_cli(repo3, ["create", "Same Branch", "-d", "goal", "--base-branch", "main", "--no-start"]).stdout.strip()
        p_start = run_cli(repo3, ["start", t3])
        assert "base_branch" in p_start.stderr
        run_cli(repo3, ["archive", t3, "--no-commit"], code=1)

        # AC-4: corrupt & legacy session files -> current exits 1, finish exits 0 and deletes file
        sess_file = repo3 / ".trellis/.runtime/sessions/pi_cli1.json"
        for payload in ["{broken", '{"current_task":"12-13-old"}']:
            sess_file.write_text(payload)
            run_cli(repo3, ["current"], code=1)
            run_cli(repo3, ["finish"], code=0)
            assert not sess_file.exists()

        # AC-6: noisy after_create & after_archive hooks never pollute stdout
        repo4 = base / "ac6-hooks"
        repo4.mkdir()
        shutil.copytree(source / ".trellis/scripts", repo4 / ".trellis/scripts",
                        ignore=shutil.ignore_patterns("__pycache__"))
        (repo4 / ".trellis/config.yaml").write_text(
            "hooks:\n  after_create:\n    - echo HOOK_NOISE_CREATE && exit 1\n  after_archive:\n    - echo HOOK_NOISE_ARCHIVE && exit 1\n"
        )
        p_c = run_cli(repo4, ["create", "Clean Stdout", "-d", "goal", "--no-start"])
        assert p_c.stdout.strip().startswith(".trellis/tasks/")
        assert "HOOK_NOISE_CREATE" not in p_c.stdout
        assert "HOOK_NOISE_CREATE" in p_c.stderr
        p_a = run_cli(repo4, ["archive", p_c.stdout.strip(), "--no-commit"])
        assert p_a.stdout.strip().startswith(".trellis/tasks/archive/")
        assert "HOOK_NOISE_ARCHIVE" not in p_a.stdout
        assert "HOOK_NOISE_ARCHIVE" in p_a.stderr

        # AC-6: linked git worktree inherits main checkout `.trellis/.developer`
        repo5 = base / "ac6-main"
        (repo5 / ".trellis").mkdir(parents=True)
        (repo5 / ".trellis/config.yaml").write_text("{}\n")
        git_in(repo5, "init", "-q", "-b", "main")
        git_in(repo5, "config", "user.name", "Fixture")
        git_in(repo5, "config", "user.email", "fixture@example.invalid")
        git_in(repo5, "add", ".trellis/config.yaml")
        git_in(repo5, "commit", "-qm", "init")
        (repo5 / ".trellis/.developer").write_text("name=wt-owner\n")
        wt = base / "ac6-wt"
        git_in(repo5, "worktree", "add", "-q", "-b", "wt-feat", str(wt))
        t_wt = run_cli(wt, ["create", "WT Task", "-d", "goal", "--no-start"], dev=None).stdout.strip()
        assert json.loads((wt / t_wt / "task.json").read_text())["assignee"] == "wt-owner"
        print("PASS regressions AC-1..AC-6")
