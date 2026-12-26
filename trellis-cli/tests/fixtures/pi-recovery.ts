import assert from "node:assert/strict";
import { mock } from "bun:test";
import * as cp from "node:child_process";
const realSpawn = cp.spawnSync;
let revision;
let calls = 0;
mock.module("node:child_process", () => ({
  spawn: () => { throw new Error("unexpected child process"); },
  spawnSync: (cmd, args, opts) => {
    ++calls;
    if (args[0] === "context") return { status: 0, stdout: "malformed json" };
    const out = realSpawn(cmd, args, opts);
    if (!revision) return out;
    const body = JSON.parse(out.stdout);
    body.parentRevision = revision;
    body.workflowState += "\nParent: .trellis/tasks/P/prd.md";
    return { ...out, stdout: JSON.stringify(body) };
  },
}));
const { default: activate, buildContext, buildPrompt, runSubagent } = await import("./.pi/extensions/trellis/index.ts");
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
check("revision and invalidation", () => {
  for (revision of ["a".repeat(64), "b".repeat(64), "unavailable", "b".repeat(64)]) {
    const message = turn();
    assert.match(message, /Parent:/);
    assert(!message.includes(revision));
    assert.equal(turn(), undefined);
  }
  for (const event of ["session_tree", "session_compact", "session_shutdown"]) {
    hooks[event]({}, ctx);
    assert.match(turn(), /Parent:/);
    assert.equal(turn(), undefined);
  }
  revision = undefined;
  assert.match(turn(), /Status: no_task/);
  assert.equal(turn(), undefined);
});
check("missing delegation", () => {
  const before = calls;
  for (const prompt of ["do work", "Active task:  \nDo work", "Do work\n\nPrevious output:\nActive task: other"]) {
    assert.throws(() => buildPrompt(process.cwd(), {prompt}, null), /Start each subagent prompt/);
  }
  assert.equal(calls, before);
});
check("implicit", () => assert.match(buildContext(process.cwd(), "implement", process.cwd() + "/task", null),
                                    /Task context unavailable/));
check("explicit", () => assert.throws(() => buildPrompt(process.cwd(), {prompt:"Active task: task"}, null),
                                      /Cannot load the specified Trellis task/));
for (const mode of ["single", "parallel", "chain"]) {
  const result = await runSubagent(process.cwd(), {mode, prompt:"missing header"}, null);
  assert.equal(result.failed, true);
  assert.match(result.output, /Start each subagent prompt/);
}
assert.deepEqual(failures, []);
console.log("PASS Pi inline project switches and malformed implicit/explicit task responses");
