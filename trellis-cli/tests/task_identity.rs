mod common;

use common::{cli, fail, run, snapshot};
use serde_json::json;
use std::{fs, io::Write, process::Stdio};

#[test]
fn stale_references_never_select_another_task() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("project");
    fs::create_dir_all(root.join(".trellis/tasks")).unwrap();
    let cmd = || {
        let mut c = cli(&root);
        c.env("TRELLIS_DEVELOPER", "tester");
        c
    };
    let create =
        |slug: &str| run(cmd().args(["task", "create", slug, "-d", "test", "--slug", slug]));
    let original = create("repair");
    let name = original.rsplit('/').next().unwrap();
    let sibling = create(&format!("other-{name}"));
    fs::write(root.join(&sibling).join("prd.md"), "WRONG_TASK").unwrap();
    run(cmd().args([
        "task",
        "archive",
        &original,
        "--no-commit",
        "--skip-branch-validation",
    ]));
    let before = snapshot(tmp.path());
    let abs = root.join(&original);
    let alt = format!("./{original}/");
    let win = original.replace('/', "\\");
    for wrong in [&original, abs.to_str().unwrap(), &alt, &win, name, "repair"] {
        fail(cmd().args([
            "context",
            "--mode",
            "agent",
            "--task",
            wrong,
            "--role",
            "research",
            "--platform",
            "codex",
        ]));
        fail(cmd().args([
            "task",
            "archive",
            wrong,
            "--no-commit",
            "--skip-branch-validation",
        ]));
    }
    for args in [
        vec!["start", &original, "--allow-empty-context"],
        vec!["set-meta", &original, "foo", "bar"],
        vec!["rename", &original, "other"],
        vec!["create", "sub", "-d", "test", "--parent", &original],
    ] {
        fail(cmd().arg("task").args(args));
    }
    let mut hook = cmd()
        .args(["hook", "inject-subagent-context", "--platform", "codex"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let input =
        json!({"agent_type":"trellis-research","prompt":format!("Active task: {original}\nRead")});
    hook.stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let out = hook.wait_with_output().unwrap();
    assert!(!out.status.success() && out.stdout.is_empty());
    assert_eq!(snapshot(tmp.path()), before);
    let short = format!("other-{name}");
    let ctx = run(cmd().args([
        "context",
        "--mode",
        "agent",
        "--task",
        &short,
        "--role",
        "research",
        "--platform",
        "codex",
    ]));
    assert!(ctx.contains("WRONG_TASK"));
}

#[test]
fn date_and_path_are_exact_even_when_they_match_an_entire_slug() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("project");
    let dir = root.join(".trellis/tasks/12-26-01-02-design");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("task.json"), "{}").unwrap();
    fs::write(dir.join("prd.md"), "Included").unwrap();
    for wrong in [
        "01-02-design",
        ".trellis/tasks/01-02-design",
        "./01-02-design/",
    ] {
        fail(cli(&root).args([
            "context",
            "--mode",
            "agent",
            "--task",
            wrong,
            "--role",
            "research",
            "--platform",
            "codex",
        ]));
    }
}
