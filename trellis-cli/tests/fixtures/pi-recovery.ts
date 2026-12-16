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
