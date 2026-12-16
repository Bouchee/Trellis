mod common;
use common::{cli, fail, run, snapshot};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs;

#[test]
fn version_domains_and_legacy_inventory() -> std::io::Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("project");
    fs::create_dir(&root)?;
    let command = |args: &[&str]| run(cli(&root).args(args));
    let reject = |args: &[&str]| fail(cli(&root).args(args));
    let result = |args: &[&str]| serde_json::from_str::<Value>(&command(args)).unwrap();

    let release = env!("CARGO_PKG_VERSION");
    if let Ok(reference) = std::env::var("GITHUB_REF") {
        if reference.starts_with("refs/tags/") {
            assert_eq!(reference, format!("refs/tags/rust-v{release}"));
        }
    }
    let mut meta: Value =
        serde_json::from_slice(include_bytes!("../../trellis-core/assets/versions.json"))?;
    meta["cli"] = json!(release);
    meta["workspace"] = Value::Null;
    assert_eq!(command(&["--version"]), format!("trellis {release}"));
    assert_eq!(result(&["version", "--json"]), meta);
    command(&["init", "--codex", "--yes", "--user", "test"]);
    let base = root.join(".trellis");
    let marker = base.join(".format-version");
    let version = base.join(".version");
    let workflow = base.join(".workflow-version");
    let receipt = base.join(".template-hashes.json");
    let format = meta["format"].to_string();
    assert_eq!(fs::read_to_string(&marker)?, format);
    assert_eq!(fs::read_to_string(&version)?.trim(), release);
    assert_eq!(meta["workflow"], "pstack-ste@1.3.2");
    assert_eq!(fs::read_to_string(&workflow)?, meta["workflow"]);
    assert_eq!(
        result(&["version", "--json"])["workspace"]["workflow"],
        meta["workflow"]
    );
    let before = snapshot(&root);
    assert!(reject(&["update", "--migrate"]).contains("without --migrate"));
    assert_eq!(snapshot(&root), before);

    let forget = |key: &str| -> std::io::Result<()> {
        let mut data: Value = serde_json::from_slice(&fs::read(&receipt)?)?;
        assert!(data["hashes"]
            .as_object_mut()
            .unwrap()
            .remove(key)
            .is_some());
        fs::write(&receipt, data.to_string())
    };
    for previous in ["0.6.16", "0.6.17"] {
        fs::write(&version, "999.0.0")?;
        let before = snapshot(&root);
        assert!(command(&["update"]).contains("blocked"));
        assert_eq!(snapshot(&root), before);
        fs::remove_file(&workflow)?;
        assert!(command(&["update"]).contains("blocked"));
        fs::write(&version, previous)?;
        forget(".trellis/.workflow-version")?;
        let before = snapshot(&root);
        fs::write(&version, "0.6.18")?;
        let unsupported = snapshot(&root);
        assert!(reject(&["update", "--allow-downgrade"]).contains("<= 0.6.17"));
        assert_eq!(snapshot(&root), unsupported);
        fs::write(&version, previous)?;
        assert!(command(&["update", "--dry-run"]).contains(".workflow-version"));
        assert_eq!(snapshot(&root), before);
        command(&["update", "--no-backup"]);
        assert_eq!(fs::read_to_string(&workflow)?, meta["workflow"]);
        assert_eq!(fs::read_to_string(&version)?, release);
        assert!(command(&["update"]).contains("No changes needed"));
    }
    fs::remove_file(&marker)?;
    forget(".trellis/.format-version")?;
    let before = snapshot(&root);
    command(&["update", "--dry-run"]);
    assert_eq!(snapshot(&root), before);
    command(&["update"]);
    assert_eq!(fs::read_to_string(&marker)?, format);
    for value in ["999", "invalid", ""] {
        fs::write(&marker, value)?;
        let before = snapshot(&root);
        assert_eq!(result(&["version", "--json"])["workspace"]["format"], value);
        for cmd in [
            ["init", "--force", "--yes"],
            ["update", "--force", "--allow-downgrade"],
            ["developer", "init", "other"],
        ] {
            assert!(reject(&cmd).contains("Unsupported workspace format"));
        }
        assert_eq!(snapshot(&root), before);
    }
    fs::remove_file(&marker)?;
    let frozen = include_bytes!("../../trellis-core/assets/legacy-templates.json.gz");
    let legacy: Value = serde_json::from_reader(flate2::read::GzDecoder::new(&frozen[..]))?;
    for host in ["python", "python3"] {
        let mut hashes = json!({});
        let mut verified = json!({});
        for (path, row) in legacy[host]["projects"]["fullstack"].as_object().unwrap() {
            if row[1] == true && path.starts_with(".trellis/scripts/") {
                let script = root.join(path);
                fs::create_dir_all(script.parent().unwrap())?;
                let body = legacy["strings"][row[0].as_u64().unwrap() as usize]
                    .as_str()
                    .unwrap()
                    .replace("\r\n", "\n");
                fs::write(script, &body)?;
                hashes[path] = json!(format!("{:x}", Sha256::digest(body.as_bytes())));
                verified[path] = json!("verified");
            }
        }
        assert_eq!(hashes.as_object().unwrap().len(), 28);
        fs::write(&receipt, json!({"__version":2,"hashes":hashes}).to_string())?;
        let before = snapshot(&root);
        let report = result(&["migration-check"]);
        assert_eq!(report["read_only"], true);
        assert_eq!(report["scripts"], verified);
        assert_eq!(snapshot(&root), before);
    }
    let scripts = base.join("scripts");
    fs::write(scripts.join("custom.py"), "custom")?;
    fs::write(scripts.join("task.py"), "edited")?;
    fs::write(&receipt, "{}")?;
    let before = snapshot(&root);
    let report = result(&["migration-check"]);
    for (name, status) in [
        ("custom", "unknown"),
        ("task", "modified"),
        ("get_context", "unconfirmed"),
    ] {
        assert_eq!(
            report["scripts"][format!(".trellis/scripts/{name}.py")],
            status
        );
    }
    assert_eq!(snapshot(&root), before);
    fs::write(&receipt, "{")?;
    let before = snapshot(&root);
    reject(&["migration-check"]);
    assert_eq!(snapshot(&root), before);
    #[cfg(unix)]
    {
        fs::write(&receipt, "{}")?;
        std::os::unix::fs::symlink(scripts.join("custom.py"), scripts.join("link"))?;
        assert!(reject(&["migration-check"]).contains("linked"));
    }
    Ok(())
}
