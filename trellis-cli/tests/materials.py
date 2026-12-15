"""Native task materials and Pi parity in disposable projects."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

exe = Path(sys.argv[1]).resolve()
marker = "<!-- trellis-hook-injected -->"
env = {k: v for k, v in os.environ.items() if not k.startswith("TRELLIS_")}

def run(*args, payload=None, fail=False):
    p = subprocess.run([exe, *args], cwd=root, env=env, input=json.dumps(payload or {}),
                       text=True, capture_output=True, timeout=20)
    assert (p.returncode != 0) == fail, (args, p.stdout, p.stderr)
    return p.stdout

def agent(task, role="implement", fail=False):
    text = run("context", "--mode", "agent", "--role", role, "--platform", "pi",
               "--json", "--task", task, fail=fail)
    if not fail:
        return json.loads(text)

with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp) / "project"
    root.mkdir()
    env.update(TRELLIS_CONTEXT_ID="pi_materials", TRELLIS_STATE_HOME=tmp + "/device")
    run("init", "pi", "codex", "-u", "qa", "--yes")
    b = run("task", "create", "Target", "-d", "target-B").strip()
    a = run("task", "create", "Active", "-d", "active-A").strip()
    (root/"text").write_text("中文案例"*100, encoding="utf-8")
    (root/"review").write_text("review-only")
    manifest = root/b/"implement.jsonl"
    for directory in (".trellis/spec", ".trellis/spec/"):
        run("task", "add-context", b, "implement", directory, "guidelines")
    assert len(manifest.read_text().splitlines()) == 1
    original = '{"path":"text"}\n{"file":"./text"}\n{"file":"skip","type":"directory"}\n'
    manifest.write_text(" \n\t\n")
    assert not agent(b)["complete"]
    inline = json.loads(run("context","--mode","agent","--platform","antigravity",
                            "--role","implement","--task",b,"--json"))
    assert inline["complete"] and "target-B" in inline["body"]
    manifest.write_text(original)
    (root/b/"check.jsonl").write_text('{"path":"review"}\n')
    info = agent(b)
    body = info["body"]
    assert info["complete"] and body.splitlines()[1] == marker
    assert "target-B" in body and "active-A" not in body and body.count("## text\n") == 1
    assert "review-only" not in body and "review-only" in agent(b, "check")["body"]
    assert "中文" not in agent(b, "research")["body"]
    prompt = "Active task: "+b+"\nImplement"
    for host in ("codex", "claude", "droid"):
        payload = {"tool_input":{"subagent_type":"trellis-implement","prompt":prompt}}
        data = json.loads(run("hook", "inject-subagent-context", "--platform", host,
                              payload=payload))["hookSpecificOutput"]
        if host == "codex":
            assert data["additionalContext"] == body
        else:
            assert data["updatedInput"]["prompt"] == body+"\n\n"+prompt

    if os.name != "nt":
        saved = root/"saved-active"
        (root/a).rename(saved)
        (root/a).symlink_to(saved, target_is_directory=True)
        args = ("hook", "inject-subagent-context", "--platform", "codex")
        delegated = run(*args, payload={"agent_type":"trellis-implement","prompt":prompt})
        assert json.loads(delegated)["hookSpecificOutput"]["additionalContext"] == body
        run(*args, payload={"agent_type":"trellis-implement"}, fail=True)
        (root/a).unlink()
        saved.rename(root/a)

    if shutil.which("bun"):
        binary = Path(tmp)/("trellis.exe" if os.name == "nt" else "trellis")
        shutil.copy2(exe, binary)
        env["PATH"] = tmp + os.pathsep + env["PATH"]
        pi = root/".pi/extensions/trellis/index.ts"
        # Call the actual generated prompt builder without launching a model.
        with pi.open("a",encoding="utf-8") as f:
            f.write("\nconsole.log(buildPrompt(process.cwd(), {prompt:process.env.BRIEF}, null));\n")
        p = subprocess.run(["bun",pi],cwd=root,env=dict(env,BRIEF=prompt),
                           capture_output=True,text=True,timeout=20)
        assert p.returncode == 0 and body in p.stdout and "active-A" not in p.stdout, p.stderr
        print("PASS Pi explicit task overrides active task")

    config = root/".trellis/config.yaml"
    for limit in [0,1,7,60,100,len(body.encode())-1,len(body.encode())]:
        config.write_text("context_injection:\n  max_total_bytes: "+str(limit))
        out = agent(b)
        assert not limit or len(out["body"].encode()) <= limit
        assert out["complete"] == (limit == 0 or limit >= len(body.encode()))
        assert "\ufffd" not in out["body"] and not out["body"].rstrip().endswith("## text")
    config.write_text("context_injection:\n  max_file_bytes: 7\n")
    out = agent(b)
    assert not out["complete"] and "中文\n[truncated]" in out["body"] and marker not in out["body"]
    config.write_text("context_injection:\n  max_file_bytes: 1\n")
    tiny = agent(b)
    assert tiny["omitted"] == [{"path":"text", "reason":"truncated"}]
    assert "[truncated] text" in tiny["body"] and "## text" not in tiny["body"]
    config.write_text("{}")
    for data in (b"bad\0body",b"\xff"):
        (root/"text").write_bytes(data)
        out = agent(b)
        assert not out["complete"] and "[binary] text" in out["body"]
    for row in ('{"path":"text","file":"review"}','{"file":"../secret"}','{"path":""}',"bad", "null"):
        manifest.write_text(row)
        agent(b,fail=True)
    manifest.write_text('{"file":".trellis"}')
    assert not agent(b)["complete"]
    manifest.write_text('{"path":"text"}')
    run("task","validate",b)
    manifest.write_text('bad\n{"file":"review"}\n')
    run("task", "start", b, "--platform", "codex", fail=True)
    assert json.loads((root/b/"task.json").read_text())["status"] == "planning"
    run("task", "start", b)
    assert json.loads((root/b/"task.json").read_text())["status"] == "in_progress"
    manifest.write_text('{"path":"text"}')
    for invalid in ("", "../", "missing"):
        agent(invalid,fail=True)
    assert agent(str(root/b))["task"] == b
    if os.name != "nt":
        (root/"alias").symlink_to(root, target_is_directory=True)
        agent(str(root/"alias"/b), fail=True)
        (root/"text").unlink()
        (root/"text").symlink_to(root/"review")
        agent(b,fail=True)
        (root/b/"task.json").unlink()
        (root/b/"task.json").symlink_to(root/a/"task.json")
        agent(b,fail=True)
    print("PASS material selection, isolation, budgets, markers and unsafe inputs")
