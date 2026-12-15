mod common;

use common::{cli, fail, run};
use serde_json::{json, Value};
use std::{
    fs,
    io::{Seek, Write},
};

#[test]
fn selection_hooks_and_limits() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("project");
    fs::create_dir(&root).unwrap();
    let command = || {
        let mut c = cli(&root);
        c.env("TRELLIS_CONTEXT_ID", "pi_materials");
        c
    };
    run(command().args(["init", "pi", "codex", "-u", "qa", "--yes"]));
    let b = run(command().args(["task", "create", "Target", "-d", "target-B"]));
    let _a = run(command().args(["task", "create", "Active", "-d", "active-A"]));
    let text = root.join("text");
    fs::write(&text, "中文案例".repeat(100)).unwrap();
    fs::write(root.join("review"), "review-only").unwrap();
    let task = root.join(&b);
    let manifest = task.join("implement.jsonl");
    for directory in [".trellis/spec", ".trellis/spec/"] {
        run(command().args([
            "task",
            "add-context",
            &b,
            "implement",
            directory,
            "guidelines",
        ]));
    }
    assert_eq!(fs::read_to_string(&manifest).unwrap().lines().count(), 1);
    let agent = |dir: &str, role: &str, host: &str| {
        let mut c = command();
        c.args([
            "context",
            "--mode",
            "agent",
            "--role",
            role,
            "--platform",
            host,
            "--json",
            "--task",
            dir,
        ]);
        c
    };
    let get = |role: &str, host: &str| -> Value {
        serde_json::from_str(&run(&mut agent(&b, role, host))).unwrap()
    };
    let load = || get("implement", "pi");
    fs::write(&manifest, " \n\t\n").unwrap();
    assert_eq!(load()["complete"], false);
    let inline = get("implement", "antigravity");
    assert_eq!(inline["complete"], true);
    assert!(inline["body"].as_str().unwrap().contains("target-B"));
    fs::write(
        &manifest,
        r#"{"path":"text"}
{"file":"./text"}
{"file":"skip","type":"directory"}
"#,
    )
    .unwrap();
    fs::write(task.join("check.jsonl"), r#"{"path":"review"}"#).unwrap();
    let info = load();
    let body = info["body"].as_str().unwrap();
    let marker = "<!-- trellis-hook-injected -->";
    assert_eq!(info["complete"], true);
    assert_eq!(body.lines().nth(1), Some(marker));
    assert!(body.contains("target-B") && !body.contains("active-A"));
    assert_eq!(body.matches("## text\n").count(), 1);
    assert!(!body.contains("review-only"));
    assert!(get("check", "pi")["body"]
        .as_str()
        .unwrap()
        .contains("review-only"));
    assert!(!get("research", "pi")["body"]
        .as_str()
        .unwrap()
        .contains("中文"));

    let prompt = format!("Active task: {b}\nImplement");
    let hook = |host: &str, payload: Value| {
        let mut input = tempfile::tempfile().unwrap();
        write!(input, "{payload}").unwrap();
        input.rewind().unwrap();
        let mut c = command();
        c.args(["hook", "inject-subagent-context", "--platform", host])
            .stdin(input);
        c
    };
    for host in ["codex", "claude", "droid"] {
        let payload = json!({"tool_input":{"subagent_type":"trellis-implement","prompt":prompt}});
        let data: Value = serde_json::from_str(&run(&mut hook(host, payload))).unwrap();
        let result = &data["hookSpecificOutput"];
        if host == "codex" {
            assert_eq!(result["additionalContext"], body);
        } else {
            assert_eq!(
                result["updatedInput"]["prompt"],
                format!("{body}\n\n{prompt}")
            );
        }
    }
    #[cfg(unix)]
    {
        let saved = root.join("saved-active");
        let active = root.join(&_a);
        fs::rename(&active, &saved).unwrap();
        std::os::unix::fs::symlink(&saved, &active).unwrap();
        let mut explicit = hook(
            "codex",
            json!({"agent_type":"trellis-implement","prompt":prompt}),
        );
        let delegated: Value = serde_json::from_str(&run(&mut explicit)).unwrap();
        assert_eq!(delegated["hookSpecificOutput"]["additionalContext"], body);
        fail(&mut hook(
            "codex",
            json!({"agent_type":"trellis-implement"}),
        ));
        fs::remove_file(&active).unwrap();
        fs::rename(saved, active).unwrap();
    }

    let config = root.join(".trellis/config.yaml");
    for limit in [0, 1, 7, 60, 100, body.len() - 1, body.len()] {
        fs::write(
            &config,
            format!("context_injection:\n  max_total_bytes: {limit}"),
        )
        .unwrap();
        let out = load();
        let content = out["body"].as_str().unwrap();
        assert!(limit == 0 || content.len() <= limit);
        assert_eq!(out["complete"], limit == 0 || limit >= body.len());
        assert!(!content.contains('�') && !content.trim_end().ends_with("## text"));
    }
    fs::write(&config, "context_injection:\n  max_file_bytes: 7\n").unwrap();
    let out = load();
    let content = out["body"].as_str().unwrap();
    assert_eq!(out["complete"], false);
    assert!(content.contains("中文\n[truncated]") && !content.contains(marker));
    fs::write(&config, "context_injection:\n  max_file_bytes: 1\n").unwrap();
    let tiny = load();
    assert_eq!(
        tiny["omitted"],
        json!([{"path":"text","reason":"truncated"}])
    );
    let content = tiny["body"].as_str().unwrap();
    assert!(content.contains("[truncated] text") && !content.contains("## text"));
    fs::write(&config, "{}").unwrap();
    for bytes in [b"bad\0body".as_slice(), b"\xff"] {
        fs::write(&text, bytes).unwrap();
        let out = load();
        assert_eq!(out["complete"], false);
        assert!(out["body"].as_str().unwrap().contains("[binary] text"));
    }
    let reject = |name: &str| {
        fail(&mut agent(name, "implement", "pi"));
    };
    for row in [
        r#"{"path":"text","file":"review"}"#,
        r#"{"file":"../secret"}"#,
        r#"{"path":""}"#,
        "bad",
        "null",
    ] {
        fs::write(&manifest, row).unwrap();
        reject(&b);
    }
    fs::write(&manifest, r#"{"file":".trellis"}"#).unwrap();
    assert_eq!(load()["complete"], false);
    let valid = r#"{"path":"text"}"#;
    fs::write(&manifest, valid).unwrap();
    run(command().args(["task", "validate", &b]));
    fs::write(&manifest, "bad\n{\"file\":\"review\"}\n").unwrap();
    fail(command().args(["task", "start", &b, "--platform", "codex"]));
    let record =
        || serde_json::from_slice::<Value>(&fs::read(task.join("task.json")).unwrap()).unwrap();
    assert_eq!(record()["status"], "planning");
    run(command().args(["task", "start", &b]));
    assert_eq!(record()["status"], "in_progress");
    fs::write(&manifest, valid).unwrap();
    for invalid in ["", "../", "missing"] {
        reject(invalid);
    }
    let absolute: Value =
        serde_json::from_str(&run(&mut agent(task.to_str().unwrap(), "implement", "pi"))).unwrap();
    assert_eq!(absolute["task"], b);
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(&root, root.join("alias")).unwrap();
        reject(root.join("alias").join(&b).to_str().unwrap());
        fs::remove_file(&text).unwrap();
        symlink(root.join("review"), &text).unwrap();
        reject(&b);
        fs::remove_file(task.join("task.json")).unwrap();
        symlink(root.join(_a).join("task.json"), task.join("task.json")).unwrap();
        reject(&b);
    }
}
