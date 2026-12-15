"""Black-box native workspace, simulated hosts and cross-device fixture exchange."""
import gzip
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

exe = Path(sys.argv[1]).resolve()
bundle = json.loads(gzip.decompress((Path(__file__).resolve().parents[2] /
                    "trellis-core/assets/templates.json.gz").read_bytes()))
tools = list(bundle["portable"]["platforms"])
assert set(tools) == {"claude", "codex", "droid", "pi", "antigravity"}
env = {k: v for k, v in os.environ.items() if not k.startswith(("TRELLIS_", "GIT_"))}
env.update(TRELLIS_CONTEXT_ID="codex_test", GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull)


def run(*flags, payload=None, context="codex_test", disabled=False):
    variables = dict(env, TRELLIS_CONTEXT_ID=context)
    if disabled:
        variables["TRELLIS_DISABLE_HOOKS"] = "1"
    proc = subprocess.run(["trellis", *flags], cwd=root, input=payload or "", env=variables,
                          encoding="utf8", capture_output=True, timeout=25)
    assert proc.returncode == 0, (flags, proc.stderr)
    return proc.stdout.strip()


def tree():
    return {file.relative_to(root).as_posix(): file.read_bytes()
            for file in root.rglob("*") if file.is_file()}


def commands(value):
    if isinstance(value, dict):
        for k, v in value.items():
            if k in ("command", "bash", "powershell") and isinstance(v, str) and v.startswith("trellis hook "):
                yield v
            else:
                yield from commands(v)
    if isinstance(value, list):
        for v in value:
            yield from commands(v)


def inspect_project():
    initial = tree()
    assert not (root / ".trellis/scripts").exists()
    for name, data in initial.items():
        assert not name.endswith((".exe", ".dll", ".py", ".dylib", ".so", ".pyc")), name
        assert not data.startswith((b"MZ", b"\x7fELF", b"\xcf\xfa\xed\xfe")), name
        assert b".trellis/scripts/" not in data, name
        assert not re.search(rb"\bpython3?\s+(?:-X|[./]|-c)", data), name
    out = run("update", "--dry-run")
    assert "Already up to date!" in out, out
    run("update")
    assert initial == tree(), (tools, set(initial) ^ set(tree()), out)
    return initial


with tempfile.TemporaryDirectory() as tmp:
    env["TRELLIS_STATE_HOME"] = str(Path(tmp) / "device-state")
    base = Path(tmp)
    bindir = base / "bin"
    bindir.mkdir()
    local = bindir / ("trellis.exe" if os.name == "nt" else "trellis")
    shutil.copy2(exe, local)
    env["PATH"] = str(bindir)
    # Windows subprocess resolves unqualified commands against the parent PATH.
    os.environ["PATH"] = str(bindir)
    assert not any(shutil.which(x) for x in ["python", "python3", "node", "npm", "cargo", "rustc"])
    root = base / "共享 project"
    root.mkdir()
    for flags in [("init", "pi", "unknown"), ("init", "--cursor", "--yes"), ("init", "--windsurf", "--yes"),
                  ("hook", "inject-workflow-state", "--platform", "gemini"),
                  ("context", "--mode", "phase", "--platform", "kiro")]:
        result = subprocess.run([local, *flags], cwd=root, env=env, capture_output=True)
        assert result.returncode == 2 and not tree(), flags
    run("init", "--yes", "--user", "alice", "--codex", "--droid", "--pi", "--claude", "--with-statusline")
    initial = inspect_project()
    # Exercise the actual per-turn prompt and both manual startup routes.
    idle = json.loads(run("hook", "inject-workflow-state", "--platform", "codex", payload="{}"))
    notice = idle["hookSpecificOutput"]["additionalContext"]
    assert "do not ask about tasks or create one unless requested" in notice
    assert "low-risk" in notice and "ask once" in notice and "this session until requested" in notice
    assert "Task creation does not authorize implementation" in notice
    assert "ask only whether" not in notice
    for entry in (".agents/skills/trellis-start/SKILL.md", ".pi/prompts/trellis-start.md"):
        assert b"Request Triage" in initial[entry] and b"ask only whether" not in initial[entry]
    assert b"trellis context" in initial[".agents/skills/trellis-start/SKILL.md"]
    claude = json.loads(initial[".claude/settings.json"])["hooks"]
    droid = json.loads(initial[".factory/settings.json"])["hooks"]
    for event in ("startup", "resume", "clear", "compact"):
        assert sum(bool(re.fullmatch(h["matcher"], event)) for h in droid["SessionStart"]) == 1
    for event in ("startup", "resume", "clear", "compact", "fork"):
        matches = [h for h in claude["SessionStart"] if re.fullmatch(h["matcher"], event)]
        assert len(matches) == 1 and matches[0]["hooks"][0]["command"] == "trellis hook session-start --platform claude"
    assert "trellis hook inject-workflow-state --platform claude" in set(commands(claude["UserPromptSubmit"]))
    assert "alice" == run("developer", "get")
    assert not (root/".trellis/.developer").exists()
    assert "__pycache__" not in (root/".trellis/.gitignore").read_text()
    device = Path(run("local-state"))
    assert device.parent == base/"device-state"
    assert "Phase Index" in run("context", "--mode", "phase", "--platform", "codex")
    ref = run("task", "create", "Native task", "-d", "Portable project", "--no-start")
    for kind in ["implement", "check"]:
        run("task", "add-context", ref, kind, ".trellis/workflow.md", "test")
    run("task", "validate", ref)

    def compact_session(platform, expected_dir=None):
        start = json.loads(run("hook", "session-start", "--platform", platform, payload="{}"))
        body = start["hookSpecificOutput"]["additionalContext"]
        assert "Phase Index" not in body and "<workflow-state>" not in body
        assert start.get("additional_context", body) == body
        assert "Git:" in body and "Active tasks:" in body and "Journal:" in body
        assert "guides/index.md" in body and len(body) < 2000
        assert f"trellis context --mode phase --step <step> --platform {platform}" in body
        assert all(step in body for step in ("1.1", "2.1", "2.2", "3.3"))
        if platform == "pi":
            assert start["taskDir"] == expected_dir
            assert "<workflow-state>" in start["workflowState"]
            assert (expected_dir or "Status: no_task") in start["workflowState"]
        return body

    compact_hosts = ("codex", "droid", "claude", "pi")
    for host in compact_hosts:
        idle = compact_session(host)
        assert "No active task" in idle and "Native task" not in idle
    run("task", "start", ref)
    assert run("task", "current") == ref
    for host in compact_hosts:
        active = compact_session(host, ref)
        assert "Native task" in active and ref in active
        assert "<workflow-state>" in run("hook", "inject-workflow-state", "--platform", host, payload="{}")
    hook = ["hook", "inject-workflow-state", "--platform", "claude"]
    assert not run(*hook, payload="{}")  # already delivered by the loop
    for host in ("codex", "claude", "droid"):
        prompt = ("hook", "inject-workflow-state", "--platform", host)
        event = ("hook", "session-start", "--platform", host)
        for source in ("resume", "clear", "startup"):
            run(*event, payload=json.dumps({"source": source}))
            assert not run(*prompt, payload='{"prompt":"no-trellis"}')
            assert "UserPromptSubmit" in run(*prompt, payload="{}")
            for _ in range(9):
                assert not run(*prompt, payload="{}")
        assert "Status: in_progress" in run(*event, payload='{"source":"compact"}')
        assert not run(*prompt, payload="{}")
        assert "Status: no_task" in run(*prompt, context="another")
        assert not run(*prompt, payload="{}")
        assert run(*prompt, context="") and run(*prompt, context="")
    run("hook", "session-start", "--platform", "claude")
    assert not run(*hook, payload="bad")
    assert not run(*hook, payload='{"prompt":"No-Trellis"}')
    assert run(*hook, payload='{"prompt":"no-trellis-other"}')
    assert not run(*hook, payload="{}", disabled=True)
    agent = json.loads(run("hook", "inject-subagent-context", "--platform", "codex",
                           payload='{"agent_type":"trellis-implement"}'))
    body = agent["hookSpecificOutput"]["additionalContext"]
    assert "Portable project" in body and "workflow.md" in body, body[:200]
    assert "Native task" in run("hook", "statusline", "--platform", "claude")
    run("session", "add", "--title", "Portable journal", "--no-commit")
    assert b"Portable journal" in (root / ".trellis/workspace/alice/journal-1.md").read_bytes()
    hit = json.loads(run("mem", "search", "portable journal", "--limit", "1"))
    assert "Portable journal" in hit["text"] and "alice" in hit["path"]
    post = json.loads(run("channel", "post", "设备", "first message"))
    assert json.loads(run("channel", "messages", "设备", context="codex_second")) == post
    assert "Native task" in run("context", "--mode", "default")
    assert "trellis channel spawn" not in (root / ".agents/skills/trellis-channel/SKILL.md").read_text("utf8")
    assert not (root/".trellis/.runtime").exists()
    assert (device/".runtime/sessions").is_dir()
    assert (device/".runtime/channels").is_dir()
    original = root
    # Replicate only shared project data. Device-local identity and sessions stay local.
    other = base / "other"
    shutil.copytree(root, other, ignore=shutil.ignore_patterns(".runtime", ".developer", ".current-task"))
    root = other
    run("developer", "init", "bob")
    run("task", "bind", ref, context="codex_second")
    assert run("task", "current", context="codex_second") == ref
    assert "bob" == run("developer", "get")
    assert b"Portable journal" in (root / ".trellis/workspace/alice/journal-1.md").read_bytes()
    assert "Already up to date!" in run("update", "--dry-run")
    snapshot = tree()
    assert all(snapshot[k] == v for k, v in initial.items() if not k.startswith(
        (".trellis/workspace/", ".trellis/.developer", ".trellis/tasks/")))
    assert not (root / ".trellis/.runtime/channels").exists()
    run("session", "add", "--title", "Second device", "--no-commit", context="codex_second")
    shutil.copytree(root / ".trellis/workspace/bob", original / ".trellis/workspace/bob")
    root = original
    assert run("developer", "get") == "alice" and run("task", "current") == ref
    assert "Second device" in run("mem", "search", "Second device")
    version = root / ".trellis/.version"
    saved = version.read_bytes()
    version.write_bytes(b"999.0.0")
    before = tree()
    assert "blocked" in run("update") and before == tree()
    version.write_bytes(saved)
    workflow = root / ".trellis/workflow.md"
    workflow.write_bytes(b"other device changes")
    run("update", "--create-new")
    assert workflow.read_bytes() == b"other device changes"
    assert workflow.with_suffix(".md.new").read_bytes() == initial[".trellis/workflow.md"]
    local.rename(bindir / "temporarily-disabled")
    assert not shutil.which("trellis")
    (bindir / "temporarily-disabled").rename(local)
    print("PASS isolated PATH, native CLI, session hooks and device handoff", flush=True)
    root = base / "positional"
    root.mkdir()
    assert "Platforms: codex." in run("init")
    hooks = root / ".codex/hooks.json"
    original = hooks.read_bytes()
    hooks.write_bytes(b'{"custom":true}')
    assert "Platforms: codex, pi." in run("init", "codex", "pi")
    assert hooks.read_bytes() == b'{"custom":true}'
    assert "Platforms: codex, droid, pi." in run("init", "pi", "--droid", "--pi", "--yes")
    assert hooks.read_bytes() == b'{"custom":true}'
    if os.name == "posix":
        import pty

        for answer, expected in [(b"\n", b'{"custom":true}'), (b"y\n", original)]:
            master, slave = pty.openpty()
            try:
                os.write(master, answer)
                result = subprocess.run([local, "init"], cwd=root, env=env, stdin=slave,
                                        stderr=slave, stdout=subprocess.PIPE, timeout=10)
                assert result.returncode == 0 and hooks.read_bytes() == expected
            finally:
                os.close(slave)
                os.close(master)
        hooks.write_bytes(b'{"custom":true}')
    run("init", "--codex", "--force")
    assert hooks.read_bytes() == original
    root = base / "local"
    root.mkdir()
    (root / ".pi").mkdir()
    settings = root / ".pi/settings.json"
    settings.write_bytes(b'{"custom":true}')
    assert "Platforms: pi." in run("init", "pi")
    assert settings.read_bytes() == b'{"custom":true}'
    assert not (root / ".codex").exists()
    assert "--antigravity" in run("init", "--help")
    for first, second in [("codex", "antigravity"), ("antigravity", "codex")]:
        root = base / ("first-" + first)
        root.mkdir()
        (root / ".agents/rules").mkdir(parents=True)
        (root / ".agents/rules/custom.md").write_text("local")
        hooks = root / ".agents/hooks.json"
        hooks.write_bytes(b'{"custom":{}}')
        assert f"Platforms: {first}." in run("init", "--" + first, "--yes")
        original = {k: v for k, v in tree().items() if k == "AGENTS.md" or k.startswith(".agents/skills/")}
        assert not re.search(rb"codex|antigravity", original["AGENTS.md"], re.I)
        for name in ("start", "continue"):
            skill = original[f".agents/skills/trellis-{name}/SKILL.md"]
            assert b"--platform <platform>" in skill
            assert not re.search(rb"--platform (codex|antigravity)", skill)
        result = run("init", second, "--yes")
        assert set(result.split("Platforms: ")[1].split(".")[0].split(", ")) == {first, second}, result
        assert original == {k: v for k, v in tree().items() if k == "AGENTS.md" or k.startswith(".agents/skills/")}
        inspect_project()
        assert hooks.read_bytes() == b'{"custom":{}}'
    root = base / "legacy-skills"
    custom = root / ".agent/skills/trellis-start/SKILL.md"
    custom.parent.mkdir(parents=True)
    custom.write_bytes(b"local")
    run("init", "--antigravity", "--yes")
    assert (root / ".agents/skills/trellis-start/SKILL.md").is_file()
    inspect_project()
    assert {p: p.read_bytes() for p in (root / ".agent").rglob("*") if p.is_file()} == {custom: b"local"}
    all_commands = set()
    digests = {}
    for tool in tools:
        root = base / tool
        root.mkdir()
        assert f"Platforms: {tool}." in run("init", tool, "--user", "alice")
        before = tree()
        run("init", "--yes", "--user", "alice", "--" + tool)
        assert tree() == before
        files = inspect_project()
        if tool in ("droid", "pi"):
            assert ".agents/skills/trellis-finish-work/SKILL.md" in files
            assert ".factory/commands/trellis/finish-work.md" not in files
            assert ".pi/prompts/trellis-finish-work.md" not in files
        for key, body in sorted(files.items()):
            if not key.startswith((".trellis/workspace/", ".trellis/tasks/", ".trellis/.developer")):
                digests[tool + "/" + key] = hashlib.sha256(body).hexdigest()
            if key.endswith(".json"):
                all_commands.update(commands(json.loads(body)))
    # A single session can alternate between projects with identical idle prompts.
    for tool in ("claude", "droid", "claude"):
        root = base / tool
        assert run(*hook, context="cross-project")
        assert not run(*hook, context="cross-project")
    cache = base / "device-state/workflow-state/v1/claude"
    key = hashlib.sha256(b"cross-project").hexdigest()
    record = cache / (key + ".json")
    record.write_text("corrupt")
    assert run(*hook, context="cross-project")
    if os.name != "nt":
        record.unlink()
        sentinel = base / "sentinel"
        sentinel.write_text("keep")
        record.symlink_to(sentinel)
        assert run(*hook, context="cross-project") and run(*hook, context="cross-project")
        assert sentinel.read_text() == "keep"
    if os.name != "nt":
        alias = base/"alias-root"
        alias.symlink_to(root, target_is_directory=True)
        previous = env["TRELLIS_STATE_HOME"]
        env["TRELLIS_STATE_HOME"] = str(alias/"leaked_state")
        assert run(*hook, context="aliased-home")
        assert not (root/"leaked_state").exists()
        env["TRELLIS_STATE_HOME"] = previous
    for command in sorted(all_commands):
        argv = command.split()[1:]
        root = base / argv[argv.index("--platform") + 1]
        output = run(*argv, context="smoke_"+hashlib.sha256(command.encode()).hexdigest(), payload=json.dumps({"session_id":"test","agent_type":"trellis-research",
                     "command":"trellis task current","tool_input":{"subagent_type":"trellis-research","prompt":"Project"}}))
        assert output, command
        if "statusline" not in command:
            json.loads(output)
    root = base / "antigravity"
    assert not (root / ".codex").exists()
    assert not (root / ".agents/rules").exists()
    assert not (root / ".agent").exists()
    codex = compact_session("codex")
    assert ".codex/agents/" in codex and "/trellis-start" not in codex
    config = json.loads((root / ".agents/hooks.json").read_text())["trellis"]
    for event, marker in [("SessionStart", "--platform antigravity"), ("PreInvocation", "<workflow-state>")]:
        args = config[event][0]["command"].split()[1:]
        payload = json.dumps({"conversationId": "demo", "invocationNum": 0, "lastUserInput": "hello"})
        output = run(*args, context="antigravity_demo", payload=payload)
        message = json.loads(output)["injectSteps"][0]["systemMessage"]["systemMessage"]
        assert marker in message
        if event == "SessionStart":
            assert "Run steps inline" in message and ".codex/agents/" not in message
    def invocation(seq):
        return run(*args, context="antigravity_demo", payload=json.dumps({"conversationId": "demo", "invocationNum": seq}))
    assert not invocation(1) and not invocation(2)
    assert invocation(4) and invocation(0) and invocation(None) and invocation(None)
    ag_ref = run("task", "create", "AG probe", "-d", "test", context="antigravity_demo")
    record = root / ag_ref / "task.json"
    saved = record.read_bytes()
    assert "Status: planning" in invocation(0)
    record.write_text("{")
    assert "Status: task_error" in invocation(1)
    assert "Status: task_error" in invocation(2)
    record.write_bytes(saved)
    assert "Status: planning" in invocation(3)
    assert not invocation(4)
    assert run(*args, context="antigravity_other", payload='{"conversationId":"other"}')
    assert not run(*args, payload='{"lastUserInput":"no-trellis"}')
    assert len(all_commands) == 12, sorted(all_commands)
    # Mixed hosts share manifests. The executing host decides whether to require them.
    root = base / "mixed-dispatch"
    root.mkdir()
    run("init", *tools, "--user", "alice", "--yes")
    config = root / ".trellis/config.yaml"
    config.write_text("codex:\n  dispatch_mode: ' INLINE '\n")
    ref = run("task", "create", "Mixed", "-d", "Verify platform selection")
    assert (root/ref/"implement.jsonl").is_file()
    for flags in ([], ["--platform", "claude"]):
        result = subprocess.run(["trellis", "task", "start", ref, *flags], cwd=root, env=env, capture_output=True)
        assert result.returncode and b"implement.jsonl" in result.stderr
        assert json.loads((root/ref/"task.json").read_text())["status"] == "planning"
    run("task", "start", ref, "--platform", "codex")
    for tool in tools:
        for setting in ("auto", "sub-agent", "' INLINE '", "bogus", "false", "''", "null"):
            config.write_text(f"{tool}:\n  dispatch_mode: {setting}\n")
            inline = tool == "antigravity" or setting not in ("auto", "sub-agent", "null")
            args = ("--platform", tool)
            phase = run("context", "--mode", "phase", "--step", "2.1", *args)
            assert ("Spawn the implement sub-agent" in phase) == (not inline), (tool, setting)
            assert f"task start <task-dir> --platform {tool}" in run("context", "--mode", "phase", "--step", "1.4", *args)
            # Each matrix case starts a new host session to isolate prompt deduplication.
            run("hook", "session-start", *args, payload="{}")
            state = run("hook", "inject-workflow-state", *args,
                        payload='{"conversationId":"dispatch","invocationNum":0}')
            assert ("Do not dispatch implement" in state) == inline, (tool, setting, state)
            if tool == "pi":
                mode = json.loads(run("hook", "session-start", *args, payload="{}"))["dispatchMode"]
                assert mode == ("inline" if inline else "sub-agent")
    config.write_text("".join(f"{tool}:\n  dispatch_mode: inline\n" for tool in tools))
    ref = run("task", "create", "Inline", "-d", "No manifests")
    assert not list((root/ref).glob("*.jsonl"))
    run("task", "start", ref, "--platform", "antigravity")
    (root/".trellis/workflow.md").write_text("# Custom workflow")
    config.write_text("codex:\n  dispatch_mode: bogus\n")
    fallback = json.loads(run("hook", "inject-workflow-state", "--platform", "codex"))
    assert "implementation.\ncodex.dispatch_mode:" in fallback["hookSpecificOutput"]["additionalContext"]
    print("PASS", len(tools), "platforms,", len(all_commands), "hook commands", flush=True)
    if len(sys.argv) > 2:
        Path(sys.argv[2]).write_bytes(json.dumps(digests, sort_keys=True, indent=2).encode())
