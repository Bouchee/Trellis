mod common;

use common::{fail, run, snapshot};
use std::{fs, path::Path, process::Command};

fn cli(root: &Path) -> Command {
    let mut cmd = common::cli(root);
    cmd.env("GIT_ALLOW_PROTOCOL", "file");
    cmd
}

fn workflow(root: &Path, args: &[&str]) -> String {
    run(cli(root).arg("workflow").args(args))
}

fn reject(root: &Path, args: &[&str]) {
    let before = snapshot(root);
    fail(cli(root).arg("workflow").args(args));
    assert!(snapshot(root) == before, "partial write for {args:?}");
}

#[test]
fn switching_templates_preserves_project_edits_and_ownership() -> std::io::Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("项目 test");
    fs::create_dir(&root)?;
    run(cli(&root).args(["init", "codex", "-y", "-u", "alice"]));
    let base = root.join(".trellis");
    let file = base.join("workflow.md");
    let marker = base.join(".workflow-version");
    let native = fs::read(&file)?;
    let native_version = fs::read(&marker)?;
    let config = base.join("config.yaml");
    let local = fs::read_to_string(&config)?.replacen(
        "max_journal_lines: 2000",
        "max_journal_lines: 1234  # local setting",
        1,
    );
    assert!(local.contains("# local setting"));
    fs::write(&config, &local)?;
    let skill = root.join(".agents/skills/trellis-check/SKILL.md");
    fs::write(&skill, "# Local checks")?;
    fs::write(base.join(".version"), "1.0.1")?;
    let tasks = snapshot(&base.join("tasks"));
    let before = snapshot(&root);
    let list = workflow(&root, &["--list"]);
    assert!(
        list.contains("native") && list.contains("upstream"),
        "{list}"
    );
    workflow(&root, &["--template", "upstream", "--dry-run"]);
    assert!(snapshot(&root) == before);
    workflow(&root, &["--template", "upstream", "--create-new"]);
    let preview = base.join("workflow.md.new");
    let upstream = fs::read(&preview)?;
    assert_ne!(upstream, native);
    fs::remove_file(&preview)?;
    assert!(snapshot(&root) == before);

    workflow(&root, &["--template", "upstream"]);
    assert_eq!(fs::read(&file)?, upstream);
    assert_ne!(fs::read(&marker)?, native_version);
    assert!(fs::read_to_string(&config)?.contains("1234  # local setting"));
    let local = local.replace("1234", "1567");
    let revised = fs::read_to_string(&config)?.replace("1234", "1567");
    fs::write(&config, revised)?;
    let switched = snapshot(&root);
    workflow(&root, &["--template", "upstream"]);
    assert!(snapshot(&root) == switched);
    workflow(&root, &["--template", "native"]);
    assert_eq!(fs::read(&file)?, native);
    assert_eq!(fs::read(&marker)?, native_version);
    assert_eq!(fs::read_to_string(&config)?, local);
    assert_eq!(fs::read(&skill)?, b"# Local checks");
    assert_eq!(fs::read(base.join(".version"))?, b"1.0.1");
    assert!(snapshot(&base.join("tasks")) == tasks);
    let pending = run(cli(&root).args(["update", "--dry-run"]));
    assert!(
        pending.contains("modified .trellis/config.yaml"),
        "{pending}"
    );
    Ok(())
}

#[test]
fn local_conflicts_and_invalid_targets_are_atomic() -> std::io::Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("project");
    fs::create_dir(&root)?;
    run(cli(&root).args(["init", "pi", "--workflow", "upstream", "-y", "-u", "alice"]));
    let base = root.join(".trellis");
    let file = base.join("workflow.md");
    let upstream = fs::read_to_string(&file)?;
    assert!(!upstream.contains(".trellis/scripts/"));
    run(cli(&root).arg("update"));
    assert_eq!(fs::read_to_string(&file)?, upstream);
    let lock = base.join(".update.lock");
    fs::write(&lock, "")?;
    reject(&root, &["--template", "native"]);
    fs::remove_file(lock)?;
    fs::write(&file, "local changes")?;
    reject(&root, &["--template", "native"]);
    fs::write(base.join("workflow.md.new"), "existing preview")?;
    reject(&root, &["--template", "native", "--create-new"]);
    workflow(&root, &["--template", "native", "--force"]);
    assert_ne!(fs::read_to_string(&file)?, "local changes");
    workflow(&root, &["--rollback"]);
    assert_eq!(fs::read_to_string(&file)?, "local changes");
    reject(&root, &["--template", "native"]);
    #[cfg(unix)]
    {
        let other = tmp.path().join("unrelated");
        fs::rename(&file, &other)?;
        std::os::unix::fs::symlink(&other, &file)?;
        reject(&root, &["--template", "native", "--force"]);
        assert_eq!(fs::read_to_string(other)?, "local changes");
    }
    Ok(())
}

#[test]
fn registry_update_and_rollback_follow_the_selected_source() -> std::io::Result<()> {
    let tmp = tempfile::tempdir()?;
    let registry = tmp.path().join("registry");
    fs::create_dir(&registry)?;
    let git = |args: &[&str]| {
        let mut cmd = Command::new("git");
        common::isolate(&mut cmd, &registry);
        run(cmd
            .args([
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.autocrlf=false",
            ])
            .args(args));
    };
    git(&["init", "-q"]);
    let source = format!("file://{}", registry.display());
    fs::write(
        registry.join("index.json"),
        r#"{"templates":[{"type":"workflow","id":"team","name":"Team","path":"guide.md"}]}"#,
    )?;
    let publish = |text: &str| {
        fs::write(registry.join("guide.md"), text).unwrap();
        git(&["add", "-A"]);
        git(&["commit", "-qm", "publish"]);
    };
    publish("# Original");
    let root = tmp.path().join("existing");
    let fresh = tmp.path().join("fresh");
    fs::create_dir(&root)?;
    fs::create_dir(&fresh)?;
    run(cli(&fresh).args([
        "init",
        "codex",
        "-y",
        "-u",
        "alice",
        "--workflow",
        "team",
        "--workflow-source",
        &source,
    ]));
    run(cli(&root).args(["init", "codex", "-y", "-u", "alice"]));
    reject(
        &root,
        &["--template", "absent", "--workflow-source", &source],
    );
    workflow(&root, &["--template", "team", "--marketplace", &source]);
    let listed = workflow(&root, &["--list"]);
    assert!(listed.contains("team"), "{listed}");
    publish("# Revised");
    for project in [&root, &fresh] {
        let file = project.join(".trellis/workflow.md");
        run(cli(project).arg("update"));
        assert_eq!(fs::read_to_string(&file)?, "# Original");
        let before = snapshot(project);
        workflow(project, &["--update", "--dry-run"]);
        assert!(snapshot(project) == before);
        workflow(project, &["--update"]);
        assert_eq!(fs::read_to_string(&file)?, "# Revised");
        let updated = snapshot(project);
        workflow(project, &["--update"]);
        assert!(snapshot(project) == updated);
    }
    fs::rename(&registry, tmp.path().join("offline"))?;
    reject(&root, &["--update"]);
    workflow(&root, &["--rollback"]);
    assert_eq!(
        fs::read_to_string(root.join(".trellis/workflow.md"))?,
        "# Original"
    );
    Ok(())
}

#[test]
fn preview_and_rollback_reject_unusable_inputs_without_writes() -> std::io::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path().join("project");
    fs::create_dir(&root)?;
    run(cli(&root).args(["init", "-y", "-u", "alice"]));
    let base = root.join(".trellis");
    let file = base.join("workflow.md");
    let config = base.join("config.yaml");
    for bad in [
        "42",
        "- list",
        "workflow_template: native\nworkflow_template: repeated",
    ] {
        fs::write(&config, bad)?;
        reject(&root, &["--template", "upstream", "--dry-run"]);
        reject(&root, &["--template", "upstream"]);
    }
    for old in [
        "",
        "# Private settings\n",
        "setting: a",
        "workflow_template: native\nnext: b\n",
        "one: 1\nworkflow_template: \"native\"\ntwo: 2\n",
        "a: 1\r\nb: 2\r\n",
    ] {
        fs::write(&config, old)?;
        workflow(&root, &["--template", "upstream"]);
        workflow(&root, &["--rollback"]);
        assert_eq!(fs::read_to_string(&config)?, old);
    }
    let settings = "# keep me\n";
    fs::write(&config, settings)?;
    workflow(&root, &["--template", "upstream"]);
    let extra = "unrelated: true\n";
    fs::write(&config, fs::read_to_string(&config)? + extra)?;
    workflow(&root, &["--rollback"]);
    assert_eq!(fs::read_to_string(&config)?, settings.to_owned() + extra);
    let body = fs::read(&file)?;
    fs::remove_file(&file)?;
    assert!(workflow(&root, &["--list"]).contains("missing"));
    workflow(&root, &["--update"]);
    assert_eq!(fs::read(&file)?, body);
    let backup = base.join(".backup-workflow.json");
    let mut corrupt: serde_json::Value = serde_json::from_slice(&fs::read(&backup)?)?;
    corrupt["body"] = serde_json::json!("");
    fs::write(backup, corrupt.to_string())?;
    reject(&root, &["--rollback"]);
    Ok(())
}

#[test]
fn local_workflow_controls_approvals_and_keeps_parent_review() -> std::io::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path().join("project");
    fs::create_dir(&root)?;
    run(cli(&root).args(["init", "codex", "-y", "-u", "alice"]));
    run(cli(&root).args(["task", "create", "parent", "-d", "scope"]));
    let file = root.join(".trellis/workflow.md");
    let event = |name: &str| {
        let text = run(cli(&root).args(["hook", name, "--platform", "codex"]));
        serde_json::from_str::<serde_json::Value>(&text).unwrap()["hookSpecificOutput"]
            ["additionalContext"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    fs::write(&file, "# Local procedure\nGet explicit approval.\n")?;
    let start = event("session-start");
    assert!(start.contains("workflow.md") && !start.contains("--mode phase"));
    assert!(event("inject-workflow-state").contains("parent's current PRD"));
    let local="#### 1.0 Local checks\n[workflow-state:planning]\nWait for sign-off.\n[/workflow-state:planning]\n";
    fs::write(&file, local)?;
    let main = event("inject-workflow-state");
    assert!(main.contains("Wait for sign-off.") && main.contains("parent's current PRD"));
    assert!(
        run(cli(&root).args(["hook", "inject-workflow-state", "--platform", "codex"])).is_empty()
    );
    fs::write(&file, format!("{local}Additional decision.\n"))?;
    assert_ne!(main, event("inject-workflow-state"));
    Ok(())
}

#[test]
fn repeated_init_keeps_selection_and_update_rejects_unrecorded_switches() -> std::io::Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("project");
    fs::create_dir(&root)?;
    let init = [
        "init",
        "codex",
        "--workflow",
        "upstream",
        "-y",
        "-u",
        "alice",
    ];
    run(cli(&root).args(init));
    let before = snapshot(&root);
    run(cli(&root).args(init));
    assert!(before == snapshot(&root));
    fail(cli(&root).args(["init", "codex", "--workflow", "native", "--force"]));
    assert!(before == snapshot(&root));
    let base = root.join(".trellis");
    let cfg = base.join("config.yaml");
    fs::write(
        &cfg,
        fs::read_to_string(&cfg)?.replace(
            "workflow_template: \"upstream\"",
            "workflow_template: \"native\"",
        ),
    )?;
    for stale in [false, true] {
        if stale {
            let receipt = base.join(".template-hashes.json");
            let mut data: serde_json::Value = serde_json::from_slice(&fs::read(&receipt)?)?;
            data.as_object_mut().unwrap().remove("workflow");
            fs::write(receipt, data.to_string())?;
        }
        let snapshot_before = snapshot(&root);
        fail(cli(&root).args(["update", "--skip-all"]));
        fail(cli(&root).args(["update", "--force"]));
        assert!(snapshot_before == snapshot(&root));
    }
    Ok(())
}
