"""Run the generated Pi extension with Bun, without starting a model."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

exe = Path(sys.argv[1]).resolve()
if not shutil.which("bun"):
    sys.exit("Bun is required for Pi recovery checks")

with tempfile.TemporaryDirectory() as temp:
    base = Path(temp)
    env = {k: v for k, v in os.environ.items() if not k.startswith(("TRELLIS_", "PI_"))}
    env.update(TRELLIS_STATE_HOME=temp + "/device", PATH=temp + os.pathsep + env["PATH"])
    shutil.copy2(exe, base / ("trellis.exe" if os.name == "nt" else "trellis"))
    for name in ("A", "B"):
        root = base / name
        root.mkdir()
        subprocess.run([exe, "init", "pi", "--yes", "--user", "qa"], cwd=root, env=env,
                       check=True, capture_output=True, timeout=20)
        (root / ".trellis/config.yaml").write_text("pi:\n  dispatch_mode: inline\n")
    pi = root / ".pi/extensions/trellis/index.ts"
    # Export only in the disposable fixture so no sub-agent process can start.
    with pi.open("a", encoding="utf-8") as out:
        out.write("\nexport { buildContext, buildPrompt };\n")
    test = root / "recovery.ts"
    test.write_text(r'''
import assert from "node:assert/strict";
import { mock } from "bun:test";
import * as cp from "node:child_process";
const realSpawn = cp.spawnSync;
mock.module("node:child_process", () => ({
  spawn: cp.spawn,
  spawnSync: (cmd, args, opts) => args[0] === "context"
    ? { status: 0, stdout: "malformed json" }
    : realSpawn(cmd, args, opts),
}));
const { default: activate, buildContext, buildPrompt } = await import("./.pi/extensions/trellis/index.ts");
const hooks = {};
activate({ on: (name, handler) => { hooks[name] = handler; } });
const ctx = { cwd: process.cwd(), sessionManager: { getSessionId: () => "qa" } };
hooks.session_start({}, ctx);
const turn = () => hooks.before_agent_start({ prompt: "test" }, ctx)?.message?.content;
const failures = [];
function check(name, fn) {
  try { fn(); } catch (e) { failures.push(name + ": " + e.message); }
}
check("inline switch", () => {
  for (const cwd of [process.cwd(), process.cwd() + "/../A", process.cwd()]) {
    ctx.cwd = cwd;
    const msg = turn();
    assert.match(msg, /Status: no_task/);
    assert(!msg.includes("trellis-task-context-update"), "unexpected task material in inline mode");
    assert.equal(turn(), undefined);
  }
});
check("implicit", () => assert.match(buildContext(process.cwd(), "implement", process.cwd() + "/task", null),
                                    /Task context unavailable/));
check("explicit", () => assert.throws(() => buildPrompt(process.cwd(), {prompt:"Active task: task"}, null),
                                      /Cannot load the specified Trellis task/));
assert.deepEqual(failures, []);
console.log("PASS Pi inline project switches and malformed implicit/explicit task responses");
''', encoding="utf-8")
    subprocess.run(["bun", test], cwd=root, env=env, check=True, timeout=30)
