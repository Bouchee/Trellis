mod common;
use common::{cli, fail, run, snapshot};
use std::fs;

#[test]
fn update_transactions() -> std::io::Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("项目 test");
    fs::create_dir(&root)?;
    run(cli(&root).args(["init", "--yes", "--codex", "--user", "alice"]));
    let base = root.join(".trellis");
    let workflow = base.join("workflow.md");
    let version = base.join(".version");
    let current = fs::read(&version)?;
    let update = |flags: &[&str]| run(cli(&root).arg("update").args(flags));
    let reject = |flags: &[&str]| fail(cli(&root).arg("update").args(flags));

    fs::write(&version, "0.2.0")?;
    let before = snapshot(&root);
    for flag in ["--yes", "-y"] {
        assert!(reject(&[flag]).contains("unexpected argument"));
        assert!(reject(&["--migrate", flag]).contains("unexpected argument"));
    }
    assert_eq!(snapshot(&root), before);
    update(&["--no-backup"]);
    assert_eq!(fs::read(&version)?, current);
    assert!(!fs::read_dir(&base)?.any(|f| f
        .unwrap()
        .file_name()
        .to_string_lossy()
        .starts_with(".backup-")));

    let template = fs::read(&workflow)?;
    let old = b"local edits\n";
    fs::write(&workflow, old)?;
    let before = snapshot(&root);
    reject(&[]);
    update(&["--skip-all"]);
    assert_eq!(snapshot(&root), before);
    update(&["--create-new"]);
    let copy = base.join("workflow.md.new");
    assert_eq!(fs::read(&copy)?, template);
    assert_eq!(fs::read(&workflow)?, old);
    fs::write(&copy, b"existing")?;
    reject(&["--create-new"]);
    assert_eq!(fs::read(&copy)?, b"existing");

    fs::write(&version, "0.2.0")?;
    let lock = base.join(".update.lock");
    fs::File::create(&lock)?;
    let before = snapshot(&root);
    reject(&["--force"]);
    assert_eq!(snapshot(&root), before);
    fs::remove_file(lock)?;
    let permissions = fs::metadata(&workflow)?.permissions();
    let mut readonly = permissions.clone();
    readonly.set_readonly(true);
    fs::set_permissions(&workflow, readonly)?;
    let before = snapshot(&root);
    reject(&["--force"]);
    assert_eq!(snapshot(&root), before);
    fs::set_permissions(&workflow, permissions)?;
    update(&["--force"]);
    assert_eq!(fs::read(&workflow)?, template);
    assert_eq!(fs::read(&version)?, current);
    assert!(fs::read_dir(&base)?.any(|f| {
        let f = f.unwrap();
        f.file_name().to_string_lossy().starts_with(".backup-")
            && fs::read(f.path().join("files/.trellis/workflow.md")).is_ok_and(|v| v == old)
    }));
    let before = snapshot(&root);
    update(&[]);
    assert_eq!(snapshot(&root), before);

    let legacy = !base.join(".workflow-version").exists();
    if legacy {
        fs::write(&version, "0.4.0")?;
        let src = root.join(".factory/droids/check.md");
        fs::create_dir_all(src.parent().unwrap())?;
        fs::write(&src, old)?;
        let dest = src.with_file_name("trellis-check.md");
        fs::write(&dest, "custom")?;
        let before = snapshot(&root);
        reject(&["--force", "--migrate"]);
        assert_eq!(snapshot(&root), before);
        fs::remove_file(&dest)?;
        reject(&["--force"]);
        update(&["--force", "--migrate"]);
        assert_eq!(fs::read(dest)?, old);
        assert!(!src.exists());
        assert_eq!(fs::read(&version)?, current);
        let before = snapshot(&root);
        update(&["--migrate"]);
        assert_eq!(snapshot(&root), before);
    }
    fs::write(&version, "0.1.0")?;
    let folder = base.join("structure");
    fs::create_dir(&folder)?;
    let custom = folder.join("custom");
    fs::write(&custom, old)?;
    if legacy {
        reject(&["--migrate", "--force"]);
        let receipt: serde_json::Value =
            serde_json::from_slice(&fs::read(base.join(".template-hashes.json"))?)?;
        assert_eq!(receipt["__version"], 2);
    } else {
        update(&[]);
        assert_eq!(fs::read(&version)?, current);
    }
    assert_eq!(fs::read(custom)?, old);
    Ok(())
}
