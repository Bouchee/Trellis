#![cfg(unix)]
mod common;

use common::{cli, fail, run};
use serde_json::Value;
use std::{fs, os::unix::fs::symlink};

#[test]
fn shared_context_follows_only_the_supported_roots() {
    for anchor in [".trellis/tasks", ".trellis"] {
        let temp = tempfile::tempdir().unwrap();
        let owner = temp.path().join("owner");
        let peer = temp.path().join("peer");
        fs::create_dir_all(owner.join(".trellis/tasks")).unwrap();
        fs::create_dir_all(peer.join(anchor).parent().unwrap()).unwrap();
        symlink(owner.join(anchor), peer.join(anchor)).unwrap();
        fs::create_dir_all(peer.join(".trellis/spec")).unwrap();
        fs::write(peer.join(".trellis/spec/local.md"), "SPEC_BODY").unwrap();
        fs::write(peer.join(".trellis/workflow.md"), "WORKFLOW_BODY").unwrap();
        let cmd = |args: &[&str]| {
            let mut c = cli(&peer);
            c.env("TRELLIS_DEVELOPER", "alice").args(args);
            c
        };
        let parent = run(cli(&owner).env("TRELLIS_DEVELOPER", "alice").args([
            "task",
            "create",
            "parent",
            "-d",
            "parent",
            "--no-start",
        ]));
        let child = run(&mut cmd(&[
            "task", "create", "child", "-d", "child", "--parent", &parent,
        ]));
        let document = format!("{child}/prd.md");
        fs::write(peer.join(&document), "CHILD_BODY").unwrap();
        let agent = |name: &str| {
            cmd(&[
                "context",
                "--mode",
                "agent",
                "--role",
                "implement",
                "--platform",
                "codex",
                "--task",
                name,
                "--json",
            ])
        };
        for (role, file) in [
            ("implement", &document[..]),
            ("implement", ".trellis/spec/local.md"),
            ("check", ".trellis/workflow.md"),
        ] {
            run(&mut cmd(&["task", "add-context", &child, role, file]));
        }
        run(&mut cmd(&["task", "validate", &child]));
        run(&mut cmd(&["task", "start", &child, "--platform", "codex"]));
        let payload: Value = serde_json::from_str(&run(&mut agent(&child))).unwrap();
        assert_eq!(payload["complete"], true);
        let body = payload["body"].as_str().unwrap();
        let header = format!("Parent: {parent}/prd.md");
        assert!(
            body.contains(&header) && body.contains("CHILD_BODY") && body.contains("SPEC_BODY")
        );
        let notice = run(&mut cmd(&[
            "hook",
            "inject-workflow-state",
            "--platform",
            "codex",
        ]));
        assert!(
            notice.contains(&header) && notice.contains("Review the current parent requirements"),
            "{notice}"
        );
        assert!(run(&mut agent(peer.join(&child).to_str().unwrap())).contains(&header));
        let alias = peer.join(".trellis/tasks/linked-task");
        symlink(peer.join(&child), &alias).unwrap();
        fail(&mut agent(".trellis/tasks/linked-task"));
        fs::remove_file(alias).unwrap();
        let outside = temp.path().join("outside");
        fs::write(&outside, "MUST_NOT_LEAK").unwrap();
        symlink(&outside, peer.join(&child).join("design.md")).unwrap();
        fail(&mut agent(&child));
        fs::remove_file(peer.join(&child).join("design.md")).unwrap();
        symlink(&outside, peer.join(".trellis/spec/linked.md")).unwrap();
        fail(&mut cmd(&[
            "task",
            "add-context",
            &child,
            "implement",
            ".trellis/spec/linked.md",
        ]));
        fail(&mut cmd(&[
            "task",
            "add-context",
            &child,
            "implement",
            ".trellis/tasks/../spec/local.md",
        ]));
        let manifest = peer.join(&child).join("implement.jsonl");
        let original = fs::read(&manifest).unwrap();
        fs::remove_file(&manifest).unwrap();
        symlink(&outside, &manifest).unwrap();
        fail(&mut agent(&child));
        fs::remove_file(&manifest).unwrap();
        fs::write(&manifest, original).unwrap();
        let parent_prd = peer.join(&parent).join("prd.md");
        fs::remove_file(&parent_prd).unwrap();
        symlink(&outside, &parent_prd).unwrap();
        let bad: Value = serde_json::from_str(&run(&mut agent(&child))).unwrap();
        assert_eq!(bad["complete"], false);
        assert!(!bad.to_string().contains("MUST_NOT_LEAK"));
        let renamed = run(&mut cmd(&["task", "rename", &child, "rename-test"]));
        run(&mut cmd(&["task", "validate", &renamed]));
        let archived = run(&mut cmd(&[
            "task",
            "archive",
            &renamed,
            "--no-commit",
            "--skip-branch-validation",
        ]));
        assert!(run(&mut cmd(&["task", "list-archive"])).contains(&archived));
        run(&mut cmd(&["task", "validate", &archived]));
        let archive = peer.join(".trellis/tasks/archive");
        let stored = temp.path().join("stored-archive");
        fs::rename(&archive, &stored).unwrap();
        symlink(stored, archive).unwrap();
        fail(&mut cmd(&["task", "list-archive"]));
    }
}
