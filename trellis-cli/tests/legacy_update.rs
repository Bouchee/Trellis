//! Legacy template update previews must leave files, timestamps and Git status intact.
mod common;
use common::legacy;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::SystemTime,
};
fn run(root: &Path, exe: &Path, args: &[&str], ok: bool) -> String {
    let mut cmd = Command::new(exe);
    common::isolate(&mut cmd, root);
    cmd.args(args)
        .env_remove("TRELLIS_CONTEXT_ID")
        .env("CI", "true")
        .env("NO_COLOR", "1")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env(
            "TRELLIS_PYTHON_CMD",
            if cfg!(windows) { "python" } else { "python3" },
        );
    let out = common::output(&mut cmd, 60, false);
    assert_eq!(out.status.success(), ok, "{args:?}: {out:?}");
    String::from_utf8([out.stdout, out.stderr].concat()).unwrap()
}
type Times = BTreeMap<PathBuf, (SystemTime, Option<PathBuf>)>;
fn snapshot(root: &Path) -> (common::Snapshot, Times, String) {
    let tree = common::snapshot(root);
    let times = tree
        .keys()
        .map(|p| {
            let path = root.join(p);
            let meta = path.symlink_metadata().unwrap();
            (
                p.clone(),
                (
                    meta.modified().unwrap(),
                    path.is_symlink().then(|| fs::read_link(path).unwrap()),
                ),
            )
        })
        .collect();
    (
        tree,
        times,
        run(root, Path::new("git"), &["status", "--porcelain"], true),
    )
}
fn clone_tree(root: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(root).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        let t = dst.join(entry.file_name());
        if path.is_dir() {
            clone_tree(&path, &t)
        } else {
            fs::copy(path, t).unwrap();
        }
    }
}
fn changes(s: &str) -> BTreeSet<&str> {
    s.lines()
        .filter_map(|l| {
            let (item, _) = l.split_once(" [")?;
            matches!(
                item.split_once(' ')?.0,
                "new" | "auto" | "modified" | "deleted"
            )
            .then_some(item)
        })
        .collect()
}
fn exercise(reference: Option<&Path>) {
    let exe = legacy::binary();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("项目 with spaces");
    fs::create_dir(&root).unwrap();
    run(&root, Path::new("git"), &["init", "-q"], true);
    let check = |flags: &[&str], ok, compare| {
        let before = snapshot(&root);
        let mut args = vec!["update", "--dry-run"];
        args.extend_from_slice(flags);
        let out = run(&root, &exe, &args, ok);
        assert!(snapshot(&root) == before, "preview mutated files: {args:?}");
        assert_eq!(run(&root, &exe, &args, ok), out);
        assert!(
            snapshot(&root) == before,
            "second preview mutated files: {args:?}"
        );
        if let Some(other) = reference.filter(|_| compare) {
            let tmp = tempfile::tempdir().unwrap();
            let dst = tmp.path().join("project");
            clone_tree(&root, &dst);
            let expected = run(&dst, other, &args, true);
            assert_eq!(changes(&expected), changes(&out), "{expected}\n{out}");
            assert_eq!(
                expected.contains("Already up to date!"),
                out.contains("Already up to date!")
            );
        }
        out
    };
    let preview = || check(&[], true, true);
    let local = |flags: &[&str]| check(flags, true, false);
    assert!(preview().contains("not initialized"));
    run(
        &root,
        &exe,
        &["init", "--codex", "--pi", "--yes", "--user", "alice"],
        true,
    );
    let before = snapshot(&root);
    assert!(run(&root, &exe, &["update"], true).contains("No changes needed"));
    assert!(snapshot(&root) == before);
    let clean = preview();
    assert!(clean.contains("Already up to date!") && clean.contains("0 hash repairs"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let old = root.metadata().unwrap().permissions();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o555)).unwrap();
        let readonly = local(&[]);
        fs::set_permissions(&root, old).unwrap();
        assert_eq!(readonly, clean);
    }
    let base = root.join(".trellis");
    let receipt = base.join(".template-hashes.json");
    let mut data: Value = serde_json::from_slice(&fs::read(&receipt).unwrap()).unwrap();
    let version = base.join(".version");
    let current = fs::read(&version).unwrap();
    fs::write(&version, "0.6.16").unwrap();
    assert!(preview().contains("0.6.16 ->"));
    assert_eq!(fs::read(&version).unwrap(), b"0.6.16");
    fs::write(&version, &current).unwrap();
    let retired = root.join(".codex/agents/trellis-reviewer.toml");
    fs::write(&retired, b"user customization").unwrap();
    assert!(local(&["--force"])
        .contains("safe-file-delete .codex/agents/trellis-reviewer.toml -> - [skip-modified]"));
    fs::remove_file(retired).unwrap();
    let agent = root.join(".codex/agents/trellis-check.toml");
    let original = fs::read_to_string(&agent).unwrap();
    let mut edited = original.clone();
    let i = edited.find("sandbox_mode").unwrap();
    let end = i + edited[i..].find('\n').unwrap() + 1;
    edited.insert_str(end, "model = \"local-model\"\n");
    fs::write(&agent, edited).unwrap();
    assert!(preview().contains("Already up to date!"));
    fs::write(agent, original).unwrap();
    let agents = root.join("AGENTS.md");
    fs::write(
        &agents,
        format!(
            "Local instructions\n{}",
            fs::read_to_string(&agents).unwrap()
        ),
    )
    .unwrap();
    assert!(local(&[]).contains("Already up to date!"));
    let workflow = base.join("workflow.md");
    fs::write(&workflow, b"edited").unwrap();
    let script = ".trellis/scripts/task.py";
    fs::write(root.join(script), b"old\r\n").unwrap();
    data["hashes"][script] = json!(format!("{:x}", Sha256::digest(b"old\n")));
    fs::remove_file(base.join("scripts/get_context.py")).unwrap();
    fs::remove_file(base.join(".gitignore")).unwrap();
    fs::write(&receipt, data.to_string()).unwrap();
    let out = preview();
    for expected in [
        "new .trellis/.gitignore",
        "deleted .trellis/scripts/get_context.py",
        "auto .trellis/scripts/task.py",
        "modified .trellis/workflow.md [confirm]",
    ] {
        assert!(out.contains(expected), "{out}");
    }
    for (flags, action) in [
        (&["-s"][..], "skip"),
        (&["-n"], "create .new"),
        (&["-f", "-s"], "overwrite"),
    ] {
        assert!(local(flags).contains(&format!("modified .trellis/workflow.md [{action}]")));
    }
    let config = base.join("config.yaml");
    fs::write(
        &config,
        format!(
            "{}\nupdate:\n  skip:\n    - .trellis/scripts/\n",
            fs::read_to_string(&config).unwrap()
        ),
    )
    .unwrap();
    assert!(preview().contains("skip .trellis/scripts/task.py"));
    fs::write(&version, "0.6.17-beta.10").unwrap();
    assert!(!local(&[]).contains("blocked"));
    fs::write(&version, "99.0.0").unwrap();
    assert!(local(&[]).contains("blocked"));
    assert!(local(&["--allow-downgrade"]).contains("skip .trellis/scripts/task.py"));
    fs::remove_file(&version).unwrap();
    assert!(local(&[]).contains("unknown"));
    fs::write(&version, "0.4.0").unwrap();
    let old = root.join(".factory/droids/check.md");
    fs::create_dir_all(old.parent().unwrap()).unwrap();
    fs::write(&old, b"local").unwrap();
    assert!(local(&[]).contains("requires --migrate"));
    let migrating = local(&["--migrate"]);
    assert!(
        migrating.contains("auto .trellis/scripts/task.py")
            && migrating.contains("trellis-check.md [confirm]")
    );
    fs::write(old.with_file_name("trellis-check.md"), "collision").unwrap();
    assert!(local(&["--migrate", "--force"]).contains("trellis-check.md [conflict]"));
    fs::write(version, current).unwrap();
    fs::write(config, "{}").unwrap();
    for raw in [
        Some("broken"),
        Some("{}"),
        Some(r#"{"workflow.md":"old"}"#),
        None,
    ] {
        if let Some(raw) = raw {
            fs::write(&receipt, raw).unwrap()
        } else {
            fs::remove_file(&receipt).unwrap()
        }
        assert!(local(&[]).contains("modified .trellis/workflow.md"));
    }
    fs::remove_file(&workflow).unwrap();
    let outside = temp.path().join("outside");
    fs::write(&outside, "outside").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, &workflow).unwrap();
    #[cfg(windows)]
    if std::os::windows::fs::symlink_file(&outside, &workflow).is_err() {
        fs::create_dir(temp.path().join("other")).unwrap();
        run(&root,Path::new("pwsh"),&["-NoProfile","-Command","New-Item -ItemType Junction -Path link -Target (Resolve-Path ../other).Path | Out-Null"],true);
        fs::rename(base.join("scripts"), base.join("saved")).unwrap();
        fs::rename(root.join("link"), base.join("scripts")).unwrap();
    }
    assert!(check(&[], false, false).contains("Refusing"));
    assert_eq!(fs::read(outside).unwrap(), b"outside");
}
#[test]
#[ignore = "requires TRELLIS_LEGACY_BIN"]
fn preview() {
    exercise(None)
}
#[test]
#[ignore = "requires TRELLIS_LEGACY_BIN and TRELLIS_REFERENCE_BIN"]
fn compare_previews() {
    exercise(Some(&legacy::reference()))
}
