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
        let payload = json!({"tool_input":{"subagent_type":"trellis-implement","prompt":prompt,"description":"keep"}});
        let data: Value = serde_json::from_str(&run(&mut hook(host, payload))).unwrap();
        let result = &data["hookSpecificOutput"];
        if host == "codex" {
            assert_eq!(result["additionalContext"], body);
        } else {
            assert_eq!(result["updatedInput"]["description"], "keep");
            assert!(result.get("permissionDecision").is_none() && data.get("permission").is_none());
            assert!(run(&mut hook(
                host,
                json!({"tool_input":{"subagent_type":"trellis-implement","prompt":"no header"}})
            ))
            .is_empty());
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
        let fallback = run(&mut hook(
            "codex",
            json!({"agent_type":"trellis-implement"}),
        ));
        assert!(fallback.contains("--task") && !fallback.contains("active-A"));
        fail(&mut hook(
            "codex",
            json!({"agent_type":"trellis-implement","prompt":format!("Active task: {_a}")}),
        ));
        fail(&mut agent(&_a, "implement", "codex"));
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

#[test]
fn protect_task_documents_under_pressure() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let call = |args: &[&str]| run(cli(root).args(args));
    call(&["init", "codex", "--user", "qa"]);
    let dir = call(&["task", "create", "Budget", "-d", "context limits"]);
    let task = root.join(&dir);
    let load = |role: &str, host: &str| -> Value {
        serde_json::from_str(&call(&[
            "context",
            "--mode",
            "agent",
            "--task",
            &dir,
            "--role",
            role,
            "--platform",
            host,
            "--json",
        ]))
        .unwrap()
    };
    let write = |key: &str, size: usize| {
        fs::write(root.join(key), "x".repeat(size - 4) + "-END").unwrap();
    };
    let manifest = |role: &str, files: &[&str]| {
        let rows = files
            .iter()
            .map(|file| json!({"file":file}).to_string())
            .collect::<Vec<_>>();
        fs::write(task.join(format!("{role}.jsonl")), rows.join("\n")).unwrap();
    };
    let design = format!("{dir}/design.md");
    let prd = format!("{dir}/prd.md");
    let plan = format!("{dir}/implement.md");
    write(&design, 34155);
    write(&prd, 11914);
    write(&plan, 9243);
    write("rules", 1318);
    for role in ["implement", "check"] {
        manifest(role, &["rules", &design, &format!("./{design}"), &prd]);
        let v = load(role, "codex");
        assert_eq!(v["omitted"], json!([]));
        let body = v["body"].as_str().unwrap();
        assert_eq!(body.matches("-END").count(), 4);
        assert!(body.find("## rules").unwrap() < body.find(&design).unwrap());
    }
    write("design.md", 34155);
    manifest("check", &["design.md"]);
    assert_eq!(
        load("check", "codex")["omitted"],
        json!([{"path":"design.md","reason":"truncated"}])
    );

    // An oversized reference must yield to task documents and complete smaller references.
    write(&prd, 18304);
    write(&design, 24584);
    write(&plan, 40519);
    for (name, bytes) in [
        ("a", 1509),
        ("b", 7411),
        ("c", 13682),
        ("terms", 48536),
        ("e", 15449),
    ] {
        write(name, bytes);
    }
    manifest("implement", &["a", "b", "c", "terms", "e"]);
    manifest("check", &["c", "terms", "e", "b"]);
    for host in ["codex", "claude", "droid", "pi", "antigravity"] {
        for (role, count) in [("implement", 7), ("check", 6), ("research", 3)] {
            let v = load(role, host);
            let body = v["body"].as_str().unwrap();
            assert!(body.len() <= 131072);
            assert_eq!(body.matches("-END").count(), count);
            if role == "research" {
                assert_eq!(v["complete"], true);
                continue;
            }
            assert_eq!(v["omitted"], json!([{"path":"terms","reason":"truncated"}]));
            assert!(body.contains("## terms\nx") && body.contains("--json"));
            assert!(!body.contains("<!-- trellis-hook-injected -->"));
        }
    }
}

#[test]
fn overflow_is_visible_in_hook_body() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    run(cli(root).args(["init", "codex", "--user", "qa"]));
    let dir = run(cli(root).args(["task", "create", "Overflow", "-d", "protect PRD"]));
    let task = root.join(&dir);
    fs::write(task.join("prd.md"), "required outcome").unwrap();
    let mut rows = String::new();
    for i in 0..5 {
        let key = format!("rule{i}");
        fs::write(root.join(&key), "r".repeat(32000)).unwrap();
        rows += &format!("{}\n", json!({"file":key}));
    }
    fs::write(task.join("implement.jsonl"), rows).unwrap();
    let mut input = tempfile::tempfile().unwrap();
    write!(
        input,
        "{}",
        json!({"agent_type":"trellis-implement","prompt":format!("Active task: {dir}\nImplement")})
    )
    .unwrap();
    input.rewind().unwrap();
    let value: Value = serde_json::from_str(&run(cli(root)
        .args(["hook", "inject-subagent-context", "--platform", "codex"])
        .stdin(input)))
    .unwrap();
    let body = value["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(body.contains("required outcome"));
    assert!(body.contains("omitted") && body.contains("--json"));
    assert!(body.len() <= 131072);
}

#[test]
fn task_alias_and_overflow_recovery() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    run(cli(root).args(["init", "codex", "-u", "alice"]));
    let dir = run(cli(root).args(["task", "create", "Pressure", "-d", "task files"]));
    let task = root.join(&dir);
    let load = |role: &str| -> Value {
        serde_json::from_str(&run(cli(root).args([
            "context",
            "--mode",
            "agent",
            "--task",
            &dir,
            "--role",
            role,
            "--platform",
            "codex",
            "--json",
        ])))
        .unwrap()
    };
    fs::write(task.join("design.md"), "x".repeat(34155)).unwrap();
    let alias = task.join("Design.md");
    let same = alias.exists();
    if !same {
        fs::write(&alias, "different file").unwrap();
    }
    fs::write(
        task.join("implement.jsonl"),
        json!({"file":format!("{dir}/Design.md")}).to_string(),
    )
    .unwrap();
    let v = load("implement");
    assert_eq!(v["complete"], true);
    assert_eq!(
        v["body"].as_str().unwrap().contains("different file"),
        !same
    );
    assert_eq!(
        v["body"]
            .as_str()
            .unwrap()
            .matches(&format!("## {dir}/design.md"))
            .count(),
        1
    );

    for name in ["prd.md", "design.md", "implement.md"] {
        fs::write(task.join(name), "x".repeat(65536)).unwrap();
    }
    let v = load("research");
    let body = v["body"].as_str().unwrap();
    assert!(body.len() <= 131072);
    assert!(body.contains(&format!("[total_limit] {dir}/implement.md")));
    assert!(body.contains("--role research"));
    assert_eq!(v["omitted"].as_array().unwrap().len(), 2);
}

#[test]
fn custom_limits_and_long_reference_lists() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    run(cli(root).args(["init", "codex", "-u", "alice"]));
    let create = |name: &str| run(cli(root).args(["task", "create", name, "-d", "test"]));
    let dir = create("Target");
    let other = create("Other");
    let task = root.join(&dir);
    let load = || -> Value {
        serde_json::from_str(&run(cli(root).args([
            "context",
            "--mode",
            "agent",
            "--task",
            &dir,
            "--role",
            "implement",
            "--platform",
            "codex",
            "--json",
        ])))
        .unwrap()
    };
    let manifest = task.join("implement.jsonl");
    let config = root.join(".trellis/config.yaml");
    let limits = |n| {
        fs::write(&config,format!("context_injection:\n  max_total_bytes: {n}\n  max_file_bytes: 7\n  max_artifact_bytes: 0\n")).unwrap()
    };
    let key = format!("{other}/design.md");
    fs::write(root.join(&key), "中文案例").unwrap();
    fs::write(task.join("prd.md"), "TARGET-ONLY").unwrap();
    let mut refs = format!(
        "{}\n{}\n",
        json!({"file":format!("{dir}/prd.md")}),
        json!({"file":key})
    );
    fs::write(&manifest, &refs).unwrap();
    limits(0);
    let full = load();
    assert_eq!(full["omitted"], json!([{"path":key,"reason":"truncated"}]));
    assert!(full["body"].as_str().unwrap().contains("中文\n[truncated]"));
    for i in 0..40 {
        let name = format!("{i}-{}", "y".repeat(120));
        fs::write(root.join(&name), "other").unwrap();
        refs += &format!("{}\n", json!({"file":name}));
    }
    fs::write(manifest, refs).unwrap();
    limits(1024);
    let v = load();
    let body = v["body"].as_str().unwrap();
    assert!(body.len() <= 1024 && body.contains("TARGET-ONLY"));
    assert!(body.contains(&format!(
        "[{} omitted]",
        v["omitted"].as_array().unwrap().len()
    )));
    assert!(body.contains("--json") && !body.contains("trellis-hook-injected"));
}
