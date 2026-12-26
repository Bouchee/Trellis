mod common;

use common::{cli, run, BIN};
use std::{env, fs, io::Write, path::Path, process::Command};

fn bun(base: &Path, root: &Path, file: &Path) -> Command {
    fs::copy(
        BIN,
        base.join(format!("trellis{}", env::consts::EXE_SUFFIX)),
    )
    .unwrap();
    let path = env::var_os("PATH").unwrap();
    let mut cmd = Command::new("bun");
    for (key, _) in env::vars_os() {
        if key.to_string_lossy().starts_with("TRELLIS_") || key.to_string_lossy().starts_with("PI_")
        {
            cmd.env_remove(key);
        }
    }
    cmd.current_dir(root)
        .env(
            "PATH",
            env::join_paths(std::iter::once(base.to_path_buf()).chain(env::split_paths(&path)))
                .unwrap(),
        )
        .env("TRELLIS_STATE_HOME", base.join("device-state"))
        .arg(file);
    cmd
}

#[test]
#[ignore = "requires Bun"]
fn explicit_task_overrides_active_task() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("project");
    fs::create_dir(&root).unwrap();
    let command = || {
        let mut c = cli(&root);
        c.env("TRELLIS_CONTEXT_ID", "pi_materials");
        c
    };
    run(command().args(["init", "pi", "codex", "-u", "qa", "--yes"]));
    let target = run(command().args(["task", "create", "Target", "-d", "target-B"]));
    run(command().args(["task", "create", "Active", "-d", "active-A"]));
    fs::write(root.join("text"), "中文案例".repeat(100)).unwrap();
    fs::write(
        root.join(&target).join("implement.jsonl"),
        "{\"path\":\"text\"}\n{\"file\":\"./text\"}\n{\"file\":\"skip\",\"type\":\"directory\"}\n",
    )
    .unwrap();
    let body = run(command().args([
        "context",
        "--mode",
        "agent",
        "--role",
        "implement",
        "--platform",
        "pi",
        "--task",
        &target,
    ]));
    assert!(body.contains("target-B") && body.contains("中文案例"));
    let ext = root.join(".pi/extensions/trellis/index.ts");
    let mut file = fs::OpenOptions::new().append(true).open(&ext).unwrap();
    file.write_all(
        br#"
import assert from "node:assert/strict";
assert.throws(() => buildPrompt(process.cwd(), {prompt:"missing"}, null), /Start each subagent/);
assert.throws(() => buildPrompt(process.cwd(), {prompt:"Active task: ../bad"}, null), /Cannot load/);
console.log(buildPrompt(process.cwd(), {prompt:process.env.BRIEF}, null));
"#,
    )
    .unwrap();
    drop(file);
    let result = run(bun(tmp.path(), &root, &ext)
        .env("TRELLIS_CONTEXT_ID", "pi_materials")
        .env("BRIEF", format!("Active task: {target}\nImplement")));
    assert!(result.contains(&body) && !result.contains("active-A"));
}

#[test]
#[ignore = "requires Bun"]
fn inline_switch_and_invalid_context_output() {
    let tmp = tempfile::tempdir().unwrap();
    for name in ["A", "B"] {
        let root = tmp.path().join(name);
        fs::create_dir(&root).unwrap();
        run(cli(&root).args(["init", "pi", "--yes", "--user", "qa"]));
        fs::write(
            root.join(".trellis/config.yaml"),
            "pi:\n  dispatch_mode: inline\n",
        )
        .unwrap();
    }
    let root = tmp.path().join("B");
    let ext = root.join(".pi/extensions/trellis/index.ts");
    fs::OpenOptions::new()
        .append(true)
        .open(ext)
        .unwrap()
        .write_all(b"\nexport { buildContext, buildPrompt, runSubagent };\n")
        .unwrap();
    let test = root.join("recovery.ts");
    fs::write(&test, include_str!("fixtures/pi-recovery.ts")).unwrap();
    assert!(run(&mut bun(tmp.path(), &root, &test)).contains("PASS Pi inline project switches"));
}

#[cfg(unix)]
#[test]
#[ignore = "requires Bun"]
fn shared_tasks_are_visible_to_the_pi_session() {
    use std::os::unix::fs::symlink;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("project");
    fs::create_dir(&root).unwrap();
    let command = || {
        let mut c = cli(&root);
        c.env("TRELLIS_CONTEXT_ID", "pi_shared");
        c
    };
    run(command().args(["init", "pi", "--yes", "--user", "tester"]));
    let tasks = root.join(".trellis/tasks");
    let shared = temp.path().join("shared");
    fs::rename(&tasks, &shared).unwrap();
    symlink(&shared, &tasks).unwrap();
    let p = run(command().args(["task", "create", "parent", "-d", "root"]));
    let c = run(command().args(["task", "create", "leaf", "-d", "child", "--parent", &p]));
    symlink(root.join(&c), tasks.join("nested-link")).unwrap();
    let ext = root.join(".pi/extensions/trellis/index.ts");
    fs::OpenOptions::new().append(true).open(&ext).unwrap().write_all(br#"
import assert from "node:assert/strict";
for (const ref of [".trellis/tasks/nested-link", ".trellis/tasks/../tasks/other", ".trellis/tasks/.."]) {
  assert.equal(activeTaskDir(process.cwd(), ref), null);
}
const ctx = sessionContext(process.cwd(), "pi_shared");
assert.equal(ctx.dir, join(process.cwd(), process.env.CHILD));
assert.match(ctx.runtime, /Parent: .*parent\/prd.md/);
assert.match(buildContext(process.cwd(), "implement", ctx.dir, "pi_shared"), /child/);
console.log("verified");
"#).unwrap();
    assert_eq!(
        run(bun(temp.path(), &root, &ext).env("CHILD", c)),
        "verified"
    );
}
