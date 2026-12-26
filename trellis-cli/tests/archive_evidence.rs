mod common;

use common::{cli, fail, output, run};
use serde_json::{json, Value};
use std::fs;

#[test]
fn parent_manifests_follow_only_verified_archived_children() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("project");
    fs::create_dir_all(root.join(".trellis/tasks")).unwrap();
    let cmd = |args: &[&str]| {
        let mut c = cli(&root);
        c.env("TRELLIS_DEVELOPER", "alice").args(args);
        c
    };
    let parent = run(&mut cmd(&[
        "task",
        "create",
        "parent",
        "-d",
        "scope",
        "--no-start",
    ]));
    let child = run(&mut cmd(&[
        "task",
        "create",
        "child",
        "-d",
        "scope",
        "--parent",
        &parent,
        "--no-start",
    ]));
    let evidence = format!("{child}/validation.md");
    fs::write(root.join(&evidence), "VERIFIED_RESULT").unwrap();
    run(&mut cmd(&[
        "task",
        "add-context",
        &parent,
        "implement",
        &evidence,
    ]));
    let legacy = root.join(&parent).join("check.jsonl");
    fs::write(
        &legacy,
        json!({"path":evidence,"reason":"legacy"}).to_string(),
    )
    .unwrap();
    run(&mut cmd(&["task", "validate", &parent]));
    let manifests = ["implement", "check"].map(|role| {
        let path = root.join(&parent).join(format!("{role}.jsonl"));
        (role, fs::read(path).unwrap())
    });
    let archive = run(&mut cmd(&["task", "archive", &child, "--no-commit"]));
    let actual = format!("{archive}/validation.md");
    assert!(archive.starts_with(".trellis/tasks/archive/"));
    let agent = |role: &str| {
        cmd(&[
            "context",
            "--mode",
            "agent",
            "--task",
            &parent,
            "--role",
            role,
            "--platform",
            "codex",
            "--json",
        ])
    };
    let validate = || cmd(&["task", "validate", &parent]);
    let start = || cmd(&["task", "start", &parent, "--platform", "codex"]);
    run(&mut validate());
    run(&mut start());
    // Re-registering the physical path must not duplicate the logical entry.
    run(&mut cmd(&[
        "task",
        "add-context",
        &parent,
        "implement",
        &actual,
    ]));
    let list = run(&mut cmd(&["task", "list-context", &parent]));
    assert_eq!(list.matches(&actual).count(), 2, "{list}");
    for (role, original) in manifests {
        let data: Value = serde_json::from_str(&run(&mut agent(role))).unwrap();
        assert_eq!(data["complete"], true, "{data}");
        let body = data["body"].as_str().unwrap();
        assert!(
            body.contains(&actual) && body.contains("VERIFIED_RESULT"),
            "{body}"
        );
        let manifest = root.join(&parent).join(format!("{role}.jsonl"));
        assert_eq!(fs::read(manifest).unwrap(), original);
    }
    let reject = || {
        fail(&mut validate());
        fail(&mut start());
        let out = output(&mut agent("implement"), 30, false);
        assert!(!String::from_utf8_lossy(&out.stdout).contains("VERIFIED_RESULT"));
        assert!(!String::from_utf8_lossy(&out.stdout).contains("SHADOW"));
        if out.status.success() {
            let data: Value = serde_json::from_slice(&out.stdout).unwrap();
            assert_eq!(data["complete"], false);
            assert!(!data["omitted"].as_array().unwrap().is_empty());
        }
    };
    fs::create_dir(root.join(&child)).unwrap();
    fs::write(root.join(&child).join("validation.md"), "SHADOW").unwrap();
    reject();
    fs::remove_dir_all(root.join(&child)).unwrap();
    let parent_record = root.join(&parent).join("task.json");
    let original = fs::read(&parent_record).unwrap();
    let mut detached: Value = serde_json::from_slice(&original).unwrap();
    detached["children"] = json!([]);
    fs::write(&parent_record, detached.to_string()).unwrap();
    reject();
    fs::write(parent_record, original).unwrap();
    let file = root.join(&actual);
    fs::remove_file(&file).unwrap();
    reject();
    fs::write(&file, "VERIFIED_RESULT").unwrap();
    let record = root.join(&archive).join("task.json");
    let saved = fs::read(&record).unwrap();
    let mut meta: Value = serde_json::from_slice(&saved).unwrap();
    meta["parent"] = json!("other");
    fs::write(&record, meta.to_string()).unwrap();
    reject();
    fs::write(&record, &saved).unwrap();
    let duplicate = root
        .join(".trellis/tasks/archive/2000-01")
        .join(child.rsplit('/').next().unwrap());
    fs::create_dir_all(&duplicate).unwrap();
    fs::write(duplicate.join("task.json"), saved).unwrap();
    fs::write(duplicate.join("validation.md"), "VERIFIED_RESULT").unwrap();
    reject();
    fs::create_dir(root.join(&child)).unwrap();
    fs::copy(&record, root.join(&child).join("task.json")).unwrap();
    fs::write(root.join(&evidence), "SHADOW").unwrap();
    reject();
    fs::remove_dir_all(root.join(&child)).unwrap();
    #[cfg(unix)]
    {
        fs::remove_dir_all(duplicate).unwrap();
        let outside = temp.path().join("outside");
        fs::rename(&file, &outside).unwrap();
        std::os::unix::fs::symlink(outside, file).unwrap();
        reject();
    }
}
