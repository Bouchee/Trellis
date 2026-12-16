mod common;
use common::{cli, fail, run, snapshot};
use serde_json::{json, Value};
use std::{fs, process::Command};

#[test]
fn registry_refresh_and_custom_workflow() -> std::io::Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("project");
    let registry = tmp.path().join("registry");
    fs::create_dir(&root)?;
    fs::create_dir(&registry)?;
    let git = |args: &[&str]| {
        let mut git = Command::new("git");
        common::isolate(&mut git, &registry);
        run(git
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
    let publish = || {
        git(&["add", "-A"]);
        git(&["commit", "-qm", "fixture"]);
    };
    git(&["init", "-q"]);
    let index = registry.join("index.json");
    let entries = json!({"templates":[
        {"type":"spec","id":"demo","name":"Demo","path":"specs"},
        {"type":"workflow","id":"tdd","name":"TDD","path":"custom.md"}
    ]});
    fs::write(&index, entries.to_string())?;
    fs::create_dir(registry.join("specs"))?;
    let doc = registry.join("specs/guide.md");
    fs::write(&doc, "initial")?;
    fs::write(registry.join("custom.md"), "# Custom workflow")?;
    publish();

    let source = format!("file://{}", registry.display());
    let init = [
        "init",
        "--claude",
        "--codex",
        "--yes",
        "--user",
        "alice",
        "--with-statusline",
    ];
    let remote = ["--registry", &source, "--template", "demo"];
    run(cli(&root).args(init).args(remote).args([
        "--workflow-source",
        &source,
        "--workflow",
        "tdd",
    ]));
    let base = root.join(".trellis");
    let guide = base.join("spec/guide.md");
    let check_workflow = || -> std::io::Result<()> {
        assert_eq!(fs::read(base.join("workflow.md"))?, b"# Custom workflow");
        if base.join(".format-version").exists() {
            assert_eq!(
                fs::read_to_string(base.join(".workflow-version"))?,
                "custom:tdd"
            );
        }
        Ok(())
    };
    assert_eq!(fs::read(&guide)?, b"initial");
    check_workflow()?;
    let settings: Value = serde_json::from_slice(&fs::read(root.join(".claude/settings.json"))?)?;
    assert!(settings.get("statusLine").is_some());
    fs::write(&doc, "next")?;
    publish();
    let before = snapshot(&root);
    assert!(run(cli(&root).args(["update", "--dry-run"])).contains("auto .trellis/spec/guide.md"));
    assert_eq!(snapshot(&root), before);
    run(cli(&root).arg("update"));
    assert_eq!(fs::read(&guide)?, b"next");
    check_workflow()?;
    fs::write(&guide, "local")?;
    fs::write(registry.join("specs/new.md"), "extra")?;
    publish();
    run(cli(&root).args(init).args(remote).arg("--append"));
    assert_eq!(fs::read(&guide)?, b"local");
    assert_eq!(fs::read(base.join("spec/new.md"))?, b"extra");
    run(cli(&root).args(init).args(remote).arg("--overwrite"));
    assert_eq!(fs::read(&guide)?, b"next");
    assert!(fs::read_dir(&base)?.any(|f| {
        let f = f.unwrap();
        f.file_name().to_string_lossy().starts_with(".backup-spec-")
            && fs::read(f.path().join("spec/guide.md")).is_ok_and(|v| v == b"local")
    }));
    let before = snapshot(&root);
    let mut invalid = entries["templates"][0].clone();
    invalid["path"] = json!("../escape");
    for content in [
        String::from("broken"),
        json!({"templates":[invalid]}).to_string(),
    ] {
        fs::write(&index, content)?;
        publish();
        fail(cli(&root).args(init).args(remote).arg("--overwrite"));
        assert_eq!(snapshot(&root), before);
    }
    let absent = format!("file://{}", registry.join("absent").display());
    fail(
        cli(&root)
            .args(init)
            .args(["--registry", &absent, "--overwrite"]),
    );
    assert_eq!(snapshot(&root), before);
    Ok(())
}
