mod common;
use common::{cli, fail, run};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

#[test]
#[ignore = "requires TRELLIS_LEGACY_BIN"]
fn frozen_scripts() -> std::io::Result<()> {
    migrate(false)
}

#[test]
#[ignore = "requires TRELLIS_LEGACY_BIN and Git objects from v0.6.17"]
fn released_scripts() -> std::io::Result<()> {
    migrate(true)
}

fn install_release(root: &Path, receipt: &Path) -> std::io::Result<()> {
    const COMMIT: &str = "833a5846d18ad7a5ccd8c41c876d89cc936f5fd9";
    let repo = env::var_os("TRELLIS_RELEASED_REPO")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .unwrap()
                .to_owned()
        });
    assert!(
        repo.is_absolute() && repo.is_dir(),
        "TRELLIS_RELEASED_REPO must be an absolute Git repository path"
    );
    let git = || {
        let mut cmd = Command::new("git");
        common::isolate(&mut cmd, &repo);
        cmd.env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_NO_REPLACE_OBJECTS", "1");
        cmd
    };
    let check = common::output(git().args(["cat-file", "-t", COMMIT]), 30, false);
    assert!(check.status.success() && check.stdout.starts_with(b"commit"),"Missing v0.6.17 commit {COMMIT}. Set TRELLIS_RELEASED_REPO to a local checkout containing that commit.");
    let mut info: Value = serde_json::from_slice(&fs::read(receipt)?)?;
    let scripts = [
        ".trellis/scripts/task.py",
        ".trellis/scripts/common/session_context.py",
        ".trellis/scripts/common/task_store.py",
        ".codex/hooks/inject-workflow-state.py",
        ".codex/hooks/session-start.py",
        ".claude/hooks/inject-workflow-state.py",
        ".claude/hooks/session-start.py",
    ];
    for path in scripts {
        let obj = common::output(
            git().args(["cat-file", "blob", &format!("{COMMIT}:{path}")]),
            30,
            false,
        );
        assert!(obj.status.success(), "Missing {COMMIT}:{path}");
        fs::write(root.join(path), &obj.stdout)?;
        let text = std::str::from_utf8(&obj.stdout)
            .unwrap()
            .replace("\r\n", "\n");
        info["hashes"][path] = json!(format!("{:x}", Sha256::digest(text)));
    }
    let missing = info["hashes"]
        .as_object_mut()
        .unwrap()
        .remove(scripts[0])
        .unwrap();
    fs::write(receipt, info.to_string())?;
    let before = state(root);
    assert!(fail(cli(root).args(["update", "--migrate"])).contains("task.py"));
    assert_eq!(state(root), before);
    info["hashes"][scripts[0]] = missing;
    fs::write(receipt, info.to_string())?;
    let preview = run(cli(root).args(["update", "--migrate", "--dry-run"]));
    assert!(!preview.contains("Blocked migration"), "{preview}");
    for path in scripts {
        assert!(preview.contains(&format!("retire {path} ")), "{path}");
    }
    Ok(())
}

// Backups are immutable evidence outside the restored project contents.
fn state(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    common::snapshot(root)
        .into_iter()
        .filter(|(p, _)| {
            !p.iter()
                .any(|part| part.to_string_lossy().starts_with(".backup-"))
        })
        .filter_map(|(key, (_, data))| Some((key, data?)))
        .collect()
}

fn migrate(released: bool) -> std::io::Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("迁移 fixture");
    fs::create_dir(&root)?;
    let mut legacy = Command::new(common::legacy::binary());
    common::isolate(&mut legacy, &root);
    run(legacy
        .env("CI", "true")
        .env("NO_COLOR", "1")
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .env(
            "TRELLIS_PYTHON_CMD",
            if cfg!(windows) { "python" } else { "python3" },
        )
        .args([
            "init",
            "--yes",
            "--user",
            "alice",
            "--codex",
            "--droid",
            "--claude",
            "--with-statusline",
        ]));
    let meta = root.join(".trellis");
    let receipt = meta.join(".template-hashes.json");
    if released {
        install_release(&root, &receipt)?;
    }
    let isolated = tmp.path().join("empty-bin");
    fs::create_dir(&isolated)?;
    let native = || {
        let mut cmd = cli(&root);
        cmd.env("PATH", &isolated)
            .env("CI", "true")
            .env("NO_COLOR", "1");
        cmd
    };
    let ok = |args: &[&str]| run(native().args(args));
    let reject = |args: &[&str]| fail(native().args(args));
    let snapshot = || state(&root);
    let backups = || {
        fs::read_dir(&meta)
            .unwrap()
            .map(|f| f.unwrap().file_name().into_string().unwrap())
            .filter(|s| s.starts_with(".backup-"))
    };
    let preview = ["update", "--migrate", "--dry-run"];
    let apply = ["update", "--migrate"];
    let version = meta.join(".version");
    let original = fs::read_to_string(&version)?;
    assert_eq!(original.trim(), "0.6.17");
    for value in ["0.6.18-beta.1", "0.6.18", "1.0.0", "invalid", ""]
        .map(Some)
        .into_iter()
        .chain([None])
    {
        if let Some(v) = value {
            fs::write(&version, v)?;
        } else {
            fs::remove_file(&version)?;
        }
        let before = snapshot();
        assert!(reject(&preview).contains("<= 0.6.17"));
        assert!(reject(&apply).contains("<= 0.6.17"));
        assert_eq!(before, snapshot());
        assert!(backups().next().is_none());
    }
    for value in ["0.6.9", "0.6.17-beta.1", "0.6.17+build.1"] {
        fs::write(&version, value)?;
        let before = snapshot();
        ok(&preview);
        assert_eq!(before, snapshot());
    }
    fs::write(&version, original)?;
    let custom = meta.join("scripts/mine.py");
    fs::write(&custom, "local")?;
    let hook = root.join(".codex/hooks/session-start.py");
    let workflow = meta.join("workflow.md");
    let collision = |path: &Path, body: &[u8]| -> std::io::Result<()> {
        let saved = fs::read(path)?;
        fs::write(path, body)?;
        let before = snapshot();
        assert!(ok(&preview).contains("Blocked migration"));
        reject(&apply);
        assert_eq!(before, snapshot());
        fs::write(path, saved)
    };
    collision(&hook, b"modified")?;
    let mut info: Value = serde_json::from_slice(&fs::read(&receipt)?)?;
    info["hashes"]
        .as_object_mut()
        .unwrap()
        .remove(".trellis/workflow.md");
    let cache = ".trellis/scripts/common/__pycache__/fixture.cpython-312.pyc";
    let opaque = root.join(cache);
    fs::create_dir_all(opaque.parent().unwrap())?;
    fs::write(&opaque, "opaque")?;
    info["hashes"][cache] = json!("old cache entry");
    fs::write(&receipt, info.to_string())?;
    collision(
        &workflow,
        &[fs::read(&workflow)?, b"local edit".to_vec()].concat(),
    )?;

    let runtime = meta.join(".runtime");
    let markers = [
        (format!("idle-{}.marker", "a".repeat(64)), "f".repeat(64)),
        ("update-check-codex_123.marker".into(), "checked\n".into()),
        (
            "update-check-dsh_session-123.marker".into(),
            "checked\r\n".into(),
        ),
    ];
    let retain = [
        ("idle-invalid.marker".into(), "a".repeat(64)),
        (format!("idle-{}.marker", "c".repeat(64)), "z".repeat(64)),
        ("update-check-custom.marker".into(), "user".into()),
        ("update-check-.marker".into(), "checked\n".into()),
        (
            "sessions/update-check-local.marker".into(),
            "checked\n".into(),
        ),
        (
            format!("shell-tickets/idle-{}.marker", "d".repeat(64)),
            "e".repeat(64),
        ),
    ];
    for (file, body) in markers.iter().chain(&retain) {
        let p = runtime.join(file);
        fs::create_dir_all(p.parent().unwrap())?;
        fs::write(p, body)?;
    }
    let empty = root.join(".codex/skills");
    fs::create_dir_all(&empty)?;
    let kept = root.join(".factory/hooks/.keep");
    fs::create_dir_all(kept.parent().unwrap())?;
    fs::write(&kept, "local")?;
    let pyc = meta.join("scripts/__pycache__/task.cpython-312.pyc");
    fs::create_dir_all(pyc.parent().unwrap())?;
    for (tag, magic) in [
        ("312", b"\xcb\r"),
        ("313.opt-1", b"\xf3\r"),
        ("314.opt-2", b"\x2b\x0e"),
    ] {
        let mut data = [0u8; 97];
        data[..2].copy_from_slice(magic);
        data[2..4].copy_from_slice(b"\r\n");
        data[16] = 0xe3;
        fs::write(pyc.with_file_name(format!("task.cpython-{tag}.pyc")), data)?;
    }
    let malformed = pyc.with_file_name("task.cpython-313.pyc");
    fs::write(&malformed, b"user".repeat(32))?;
    let before = snapshot();
    let plan = ok(&preview);
    assert!(!plan.contains("Blocked migration"), "{plan}");
    assert_eq!(snapshot(), before);
    reject(&["update"]);
    let digest = |msg: String| {
        msg.split_once("Restore SHA256: ")
            .unwrap()
            .1
            .trim()
            .to_owned()
    };
    let hash = digest(ok(&apply));
    let backup = backups().next().unwrap();
    assert_eq!(plan.matches("[legacy marker]").count(), markers.len());
    for (name, _) in &markers {
        assert!(!runtime.join(name).exists());
    }
    for (name, body) in retain {
        assert_eq!(fs::read_to_string(runtime.join(name))?, body);
    }
    assert!(plan.contains("prune .codex/skills") && plan.contains("task.cpython-312.pyc"));
    assert!(!empty.exists() && !pyc.exists() && !hook.parent().unwrap().exists());
    assert_eq!(fs::read(&kept)?, b"local");
    assert_eq!(fs::read(&malformed)?, b"user".repeat(32));
    assert!(!hook.exists() && !meta.join("scripts/task.py").exists());
    assert_eq!(fs::read(&custom)?, b"local");
    assert!(meta.join(".format-version").is_file());
    for (key, body) in &before {
        let Ok(p) = key.strip_prefix(".trellis") else {
            continue;
        };
        if ["tasks", "spec", "workspace", ".developer", ".runtime"]
            .iter()
            .any(|dir| p.starts_with(dir))
            && !markers
                .iter()
                .any(|(name, _)| runtime.join(name) == root.join(key))
        {
            assert_eq!(fs::read(root.join(key))?, *body);
        }
    }
    assert!(
        fs::read_to_string(root.join(".claude/settings.json"))?.contains("trellis hook statusline")
    );
    let info: Value = serde_json::from_slice(&fs::read(&receipt)?)?;
    assert!(info["hashes"].get(cache).is_none());
    assert_eq!(fs::read(&opaque)?, b"opaque");
    let after = snapshot();
    assert!(ok(&["update"]).contains("No changes needed"));
    assert_eq!(snapshot(), after);
    let restore = ["restore-migration", &backup, "--sha256", &hash, "--yes"];
    ok(&restore[..4]);
    reject(&[
        "restore-migration",
        &backup,
        "--sha256",
        &"0".repeat(64),
        "--yes",
    ]);
    fs::write(&workflow, "edited after migration")?;
    reject(&restore);
    assert_eq!(fs::read(&workflow)?, b"edited after migration");
    fs::write(&workflow, &after[Path::new(".trellis/workflow.md")])?;
    ok(&restore);
    assert_eq!(snapshot(), before);
    assert!(empty.is_dir());
    for item in [custom, opaque, malformed, kept.clone()] {
        fs::remove_file(item)?;
    }
    let before = snapshot();
    let hash = digest(ok(&apply));
    assert!(!meta.join("scripts").exists() && !kept.parent().unwrap().exists());
    let second = backups().find(|s| s != &backup).unwrap();
    ok(&["restore-migration", &second, "--sha256", &hash, "--yes"]);
    assert_eq!(snapshot(), before);
    assert!(kept.parent().unwrap().is_dir());

    fs::remove_file(runtime.join("sessions/update-check-local.marker"))?;
    let session = runtime.join("sessions/codex_a.json");
    fs::write(&session, br#"{"current_task":null}"#)?;
    ok(&apply);
    let shared = snapshot();
    for device in ["first", "second"] {
        let home = tmp.path().join(device);
        let mut cmd = native();
        cmd.env("TRELLIS_STATE_HOME", &home);
        let mut import = native();
        import
            .env("TRELLIS_STATE_HOME", &home)
            .args(["local-state", "--import"]);
        let local = PathBuf::from(run(&mut import));
        assert_eq!(local.parent(), Some(home.as_path()));
        assert_eq!(
            fs::read(local.join(".developer"))?,
            fs::read(meta.join(".developer"))?
        );
        let copied = local.join(".runtime/sessions/codex_a.json");
        assert_eq!(fs::read(&copied)?, fs::read(&session)?);
        assert_eq!(run(cmd.args(["developer", "get"])), "alice");
        run(&mut import);
        fs::write(&copied, "{}")?;
        fail(&mut import);
        assert_eq!(fs::read(&copied)?, b"{}");
        assert_eq!(snapshot(), shared);
    }
    Ok(())
}
