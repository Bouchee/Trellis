mod common;

use common::{cli, fail, run};
use serde_json::{json, Value};
use std::fs;

#[test]
fn task_graph_rename_and_archive() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("project");
    fs::create_dir_all(root.join(".trellis/tasks")).unwrap();
    fs::create_dir(root.join(".codex")).unwrap();
    let task = |args: &[&str]| {
        let mut cmd = cli(&root);
        cmd.env("TRELLIS_DEVELOPER", "alice")
            .env("TRELLIS_CONTEXT_ID", "fixture")
            .arg("task")
            .args(args);
        cmd
    };
    let record = |name: &str| -> Value {
        serde_json::from_slice(&fs::read(root.join(name).join("task.json")).unwrap()).unwrap()
    };
    let parent = run(&mut task(&["create", "parent", "-d", "goal", "--no-start"]));
    let child = run(&mut task(&["create", "child", "-d", "scope", "--no-start"]));
    for (key, value) in [
        ("set-branch", "feature/test"),
        ("set-base-branch", "main"),
        ("set-scope", "cli"),
    ] {
        run(&mut task(&[key, &child, value]));
    }
    run(&mut task(&["set-meta", &child, "notes", "测试"]));
    assert_eq!(record(&child)["meta"]["notes"], "测试");
    assert_eq!(record(&child)["scope"], "cli");
    fail(&mut task(&["set-branch", &child, "../invalid"]));
    run(&mut task(&["add-subtask", &parent, &child]));
    fail(&mut task(&["add-subtask", &child, &parent]));
    fail(&mut task(&["add-context", &child, "../escape", &child]));
    fail(&mut task(&[
        "add-context",
        &child,
        "implement",
        "../outside",
    ]));
    for role in ["implement", "check"] {
        for _ in 0..2 {
            run(&mut task(&[
                "add-context",
                &child,
                role,
                &format!("{child}/prd.md"),
                "context",
            ]));
        }
        let manifest = root.join(&child).join(format!("{role}.jsonl"));
        assert_eq!(fs::read_to_string(manifest).unwrap().lines().count(), 1);
    }
    run(&mut task(&["validate", &child]));
    run(&mut task(&["start", &child]));
    assert!(run(&mut task(&["list-context", &child])).contains(&child));
    let renamed = run(&mut task(&["rename", &child, "renamed", "--dry-run"]));
    assert_eq!(run(&mut task(&["current"])), child);
    assert!(!root.join(&renamed).exists());
    assert_eq!(run(&mut task(&["rename", &child, "renamed"])), renamed);
    assert_eq!(run(&mut task(&["current"])), renamed);
    assert_eq!(
        record(&parent)["children"],
        json!([root.join(&renamed).file_name().unwrap().to_str().unwrap()])
    );
    assert!(run(&mut task(&["list-context", &renamed])).contains(&renamed));
    run(&mut task(&["validate", &renamed]));
    run(&mut task(&["remove-subtask", &parent, &renamed]));
    assert!(record(&renamed)["parent"].is_null());
    assert_eq!(record(&parent)["children"], json!([]));
    run(&mut task(&["finish"]));
    let archive = run(&mut task(&["archive", &renamed, "--no-commit"]));
    assert!(run(&mut task(&["list-archive"])).contains(&archive));
    run(&mut task(&["validate", &archive]));
    let list: Value = serde_json::from_str(&run(&mut task(&["list-archive", "--json"]))).unwrap();
    assert!(list["tasks"].as_array().unwrap().contains(&json!(archive)));
}
