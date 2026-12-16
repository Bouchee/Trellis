//! Initialize native projects and optionally compare an independent implementation.
mod common;
use common::{legacy, BIN};
use flate2::read::GzDecoder;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn cli(bin: &Path, root: &Path) -> Command {
    let mut cmd = Command::new(bin);
    common::isolate(&mut cmd, root);
    cmd.env_remove("TRELLIS_CONTEXT_ID")
        .env("CI", "true")
        .env("PYTHONUTF8", "1")
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .env(
            "TRELLIS_PYTHON_CMD",
            if cfg!(windows) { "python" } else { "python3" },
        );
    cmd
}
fn run(bin: &Path, root: &Path, flags: &[&str]) -> String {
    let result = common::output(cli(bin, root).args(flags), 60, false);
    assert!(result.status.success(), "{flags:?} {result:?}");
    String::from_utf8(result.stdout).unwrap().trim().to_owned()
}
fn snapshot(root: &Path) -> BTreeMap<PathBuf, String> {
    common::snapshot(root)
        .into_iter()
        .filter_map(|(p, (_, data))| {
            let mut s = String::from_utf8(data?).unwrap().replace("\r\n", "\n");
            if p == Path::new(".trellis/.developer") {
                s = s.lines().next().unwrap().to_string();
            }
            if p.extension().is_some_and(|ext| ext == "json") {
                if let Ok(mut j) = serde_json::from_str::<Value>(&s) {
                    j.sort_all_objects();
                    s = j.to_string();
                }
            }
            Some((p, s))
        })
        .collect()
}
fn seed(root: &Path, kind: &str) {
    fs::create_dir(root).unwrap();
    match kind {
        "mono" => {
            fs::write(
                root.join("package.json"),
                r#"{"workspaces":["packages/*"]}"#,
            )
            .unwrap();
            for (name, file, body) in [
                ("api", "Cargo.toml", "[package]\nname=\"api\"\n"),
                ("web", "package.json", r#"{"name":"web"}"#),
            ] {
                let dir = root.join("packages").join(name);
                fs::create_dir_all(&dir).unwrap();
                fs::write(dir.join(file), body).unwrap();
            }
        }
        "frontend" => {
            fs::write(root.join("package.json"), r#"{"dependencies":{"vue":"3"}}"#).unwrap()
        }
        "backend" => fs::write(root.join("requirements.txt"), "").unwrap(),
        _ => {}
    }
}
fn scenario(bin: &Path, reference: Option<&Path>, kind: &str, flags: &[&str]) {
    let base = tempfile::tempdir().unwrap();
    let root = base.path().join("Rust 中文");
    seed(&root, kind);
    let mut init = vec!["init", "--yes", "--user", "alice"];
    init.extend_from_slice(flags);
    let call = |args: &[&str]| run(bin, &root, args);
    call(&init);
    let receipt: Value =
        serde_json::from_slice(&fs::read(root.join(".trellis/.template-hashes.json")).unwrap())
            .unwrap();
    assert_eq!(receipt["__version"], 2);
    for (p, digest) in receipt["hashes"].as_object().unwrap() {
        assert!(!p.contains('\\'));
        let text = fs::read_to_string(root.join(p))
            .unwrap()
            .replace("\r\n", "\n");
        assert_eq!(digest, &format!("{:x}", Sha256::digest(text)), "{p}");
    }
    let native = root.join(".trellis/.format-version").exists();
    if kind == "default" && native {
        assert!(root.join(".codex/hooks.json").is_file());
        for p in [".claude", ".factory", ".pi", ".cursor"] {
            assert!(!root.join(p).exists());
        }
    }
    let initial = snapshot(&root);
    let compare = |dir: &Path| {
        let files = snapshot(dir);
        assert_eq!(
            files.keys().collect::<Vec<_>>(),
            initial.keys().collect::<Vec<_>>(),
            "{kind} {flags:?}"
        );
        for (k, s) in &initial {
            assert!(files[k] == *s, "{kind} {flags:?}: {k:?} differs");
        }
    };
    if let Some(reference) = reference {
        let other = base.path().join("reference");
        seed(&other, kind);
        run(reference, &other, &init);
        compare(&other);
    }
    call(&init);
    compare(&root);
    if kind == "mono" {
        for p in ["api/backend", "web/frontend"] {
            assert!(root.join(format!(".trellis/spec/{p}/index.md")).exists());
        }
    }
    if kind == "empty" {
        assert_eq!(call(&["developer", "get"]), "alice");
        let json = |args: &[&str]| serde_json::from_str::<Value>(&call(args)).unwrap();
        assert_eq!(
            json(&["task", "list", "--json"])["tasks"][0]["id"],
            "00-bootstrap-guidelines"
        );
        assert_eq!(
            json(&["context", "--mode", "default", "--json"])["developer"],
            "alice"
        );
        call(&["session", "add", "--title", "Ready", "--no-commit"]);
        let agents = root.join("AGENTS.md");
        let custom = format!(
            "Keep above\n{}\nKeep below",
            fs::read_to_string(&agents).unwrap()
        );
        fs::write(&agents, &custom).unwrap();
        init.push("--force");
        call(&init);
        assert_eq!(fs::read_to_string(agents).unwrap(), custom);
        let state = PathBuf::from(call(&["local-state"]));
        if native {
            assert_eq!(state.parent().unwrap(), base.path().join("device-state"));
            assert!(
                !root.join(".trellis/.developer").exists()
                    && !root.join(".trellis/.runtime").exists()
            );
        }
        fs::remove_file(state.join(".developer")).unwrap();
        call(&["init", "--codex", "--yes", "--user", "Bob Smith"]);
        assert!(root
            .join(".trellis/tasks/00-join-bob-smith/task.json")
            .is_file());
        assert!(
            fs::read_to_string(root.join(".trellis/workspace/alice/journal-1.md"))
                .unwrap()
                .contains("Ready")
        );
    }
}
fn projects(bin: &Path, reference: Option<&Path>) {
    for kind in ["empty", "frontend", "backend"] {
        scenario(bin, reference, kind, &["--codex"]);
    }
    scenario(bin, reference, "mono", &["--codex", "--monorepo"]);
    scenario(bin, reference, "default", &[]);
    scenario(bin, reference, "shared", &["--codex", "--droid"]);
    let bundle: Value = serde_json::from_reader(GzDecoder::new(
        &include_bytes!("../../trellis-core/assets/templates.json.gz")[..],
    ))
    .unwrap();
    for key in bundle["portable"]["platforms"]
        .as_object()
        .unwrap()
        .keys()
        .filter(|k| *k != "codex")
    {
        scenario(bin, reference, "platform", &[&format!("--{key}")]);
    }
}
#[test]
fn native_projects() {
    projects(Path::new(BIN), None);
    ownership_and_invalid_developer(Path::new(BIN));
    linked_target_rejected(Path::new(BIN));
}
#[test]
#[ignore = "requires TRELLIS_LEGACY_BIN and TRELLIS_REFERENCE_BIN for the same initialization contract"]
fn compare_projects() {
    projects(&legacy::binary(), Some(&legacy::reference()))
}

#[test]
#[ignore = "requires TRELLIS_LEGACY_BIN"]
fn legacy_projects() {
    let binary = legacy::binary();
    projects(&binary, None);
    ownership_and_invalid_developer(&binary);
    linked_target_rejected(&binary);
}
fn ownership_and_invalid_developer(bin: &Path) {
    let base = tempfile::tempdir().unwrap();
    let root = base.path().join("project");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("AGENTS.md"), "my instructions").unwrap();
    fs::write(root.join(".gitattributes"), "*.txt text").unwrap();
    common::fail(cli(bin, &root).args(["init", "--yes", "--codex", "--user", "../outside"]));
    assert!(!root.join(".trellis").exists());
    run(bin, &root, &["init", "--yes", "--codex", "--user", "alice"]);
    assert_eq!(
        fs::read_to_string(root.join("AGENTS.md")).unwrap(),
        "my instructions"
    );
    assert!(fs::read_to_string(root.join(".gitattributes"))
        .unwrap()
        .starts_with("*.txt text\n"));
    let doc: Value =
        serde_json::from_slice(&fs::read(root.join(".trellis/.template-hashes.json")).unwrap())
            .unwrap();
    assert!(doc["hashes"].get("AGENTS.md").is_none());
}
fn linked_target_rejected(bin: &Path) {
    let base = tempfile::tempdir().unwrap();
    let root = base.path().join("project");
    let outside = base.path().join("outside");
    fs::create_dir(&root).unwrap();
    fs::create_dir(&outside).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, root.join(".codex")).unwrap();
    #[cfg(windows)]
    if let Err(e) = std::os::windows::fs::symlink_dir(&outside, root.join(".codex")) {
        eprintln!("SKIP Windows directory symlink unavailable: {e}");
        return;
    }
    common::fail(cli(bin, &root).args(["init", "--yes", "--codex", "--user", "alice"]));
    assert!(!root.join(".trellis").exists() && fs::read_dir(outside).unwrap().next().is_none());
}
