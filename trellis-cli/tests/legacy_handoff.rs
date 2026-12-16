//! Cross legacy workspaces in both directions, preserving identity and user data.
mod common;
use common::legacy;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, path::Path, process::Command};

fn run(exe: &Path, root: &Path, flags: &[&str]) -> String {
    let mut cmd = Command::new(exe);
    common::isolate(&mut cmd, root);
    cmd.args(flags)
        .env_remove("TRELLIS_CONTEXT_ID")
        .env("CI", "true")
        .env("NO_COLOR", "1")
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .env(
            "TRELLIS_PYTHON_CMD",
            if cfg!(windows) { "python" } else { "python3" },
        );
    let out = common::output(&mut cmd, 60, false);
    assert!(out.status.success(), "{flags:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap()
}
fn init(exe: &Path, root: &Path) -> String {
    fs::create_dir(root).unwrap();
    run(
        exe,
        root,
        &["init", "--yes", "--codex", "--droid", "--user", "alice"],
    );
    fs::read_to_string(root.join(".trellis/workflow.md"))
        .unwrap()
        .replace("\r\n", "\n")
}
fn handoff(published: bool) {
    let temp = tempfile::tempdir().unwrap();
    let a = legacy::binary();
    let b = legacy::reference();
    for (i, (first, second)) in [(&b, &a), (&a, &b)].into_iter().enumerate() {
        let root = temp.path().join(format!("case {i}"));
        let mut original = init(first, &root);
        if published {
            original = init(second, &temp.path().join(format!("recipient {i}")));
        }
        let base = root.join(".trellis");
        let workflow = base.join("workflow.md");
        let receipt = base.join(".template-hashes.json");
        let dev = base.join(".developer");
        let identity = fs::read(&dev).unwrap();
        let journal = base.join("workspace/alice/journal-1.md");
        fs::write(&journal, b"# Personal notes").unwrap();
        let old = b"old managed workflow\n";
        fs::write(&workflow, old).unwrap();
        let hashes = || serde_json::from_slice::<Value>(&fs::read(&receipt).unwrap()).unwrap();
        let mut doc = hashes();
        doc["hashes"][".trellis/workflow.md"] = json!(format!("{:x}", Sha256::digest(old)));
        fs::write(&receipt, doc.to_string()).unwrap();
        fs::write(base.join(".version"), "0.6.16").unwrap();
        let preview = |exe: &Path| run(exe, &root, &["update", "--dry-run"]);
        assert!(preview(second).contains(".trellis/workflow.md"));
        run(second, &root, &["update", "--force"]);
        assert_eq!(
            fs::read_to_string(&workflow).unwrap().replace("\r\n", "\n"),
            original
        );
        assert!(preview(second).contains("Already up to date!"));
        let check = preview(first);
        if published {
            assert!(
                !check.contains("modified .trellis/workflow.md")
                    && !check.contains("? .trellis/workflow.md"),
                "{check}"
            );
        } else {
            assert!(check.contains("Already up to date!"));
        }
        assert_eq!(fs::read(&journal).unwrap(), b"# Personal notes");
        assert_eq!(fs::read(&dev).unwrap(), identity);
        assert_eq!(
            hashes()["hashes"][".trellis/workflow.md"],
            format!("{:x}", Sha256::digest(original))
        );
    }
}
#[test]
#[ignore = "requires TRELLIS_LEGACY_BIN and TRELLIS_REFERENCE_BIN with matching templates"]
fn matching_handoff() {
    handoff(false)
}
#[test]
#[ignore = "requires TRELLIS_LEGACY_BIN and TRELLIS_REFERENCE_BIN for published templates"]
fn published_handoff() {
    handoff(true)
}
