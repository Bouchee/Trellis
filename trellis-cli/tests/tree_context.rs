mod common;

use common::{cli, run};
use serde_json::{json, Value};
use std::fs;

#[test]
fn disconnected_tasks_and_unverified_children_are_not_hidden() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("project");
    let tasks = root.join(".trellis/tasks");
    let save = |name: &str, parent: Option<&str>, children: Vec<&str>, status: &str| {
        let dir = tasks.join(name);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("task.json"),json!({"name":name,"parent":parent,"children":children,"status":status,"assignee":"alice"}).to_string()).unwrap();
    };
    save(
        "parent",
        None,
        vec!["missing", "archived", "child"],
        "planning",
    );
    save(
        "archive/2026-12/archived",
        Some("parent"),
        vec![],
        "completed",
    );
    save("child", Some("parent"), vec![], "in_progress");
    save("orphan", Some("parent"), vec![], "planning");
    save("loop", Some("loop"), vec!["loop"], "planning");
    let cmd = |args: &[&str]| run(cli(&root).env("TRELLIS_DEVELOPER", "alice").args(args));
    cmd(&["task", "bind", "child"]);
    let report = cmd(&["context", "--mode", "default"]);
    assert!(report.contains("Total: 4 active task(s)"), "{report}");
    assert!(report.contains("orphan/") && report.contains("loop/"));
    assert!(report.contains("Parent: .trellis/tasks/parent/prd.md"));
    assert!(report.contains("[1/3 done]") && report.contains("unresolved"));
    let record: Value =
        serde_json::from_str(&cmd(&["context", "--mode", "record", "--json"])).unwrap();
    let parent = record["myTasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["dir"] == "parent")
        .unwrap();
    assert_eq!(parent["childrenDone"], 1);
}
