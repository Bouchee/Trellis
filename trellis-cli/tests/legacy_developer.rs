mod common;

use common::{cli, legacy, run};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io::Write, path::Path, process::Command};

fn workspace_files(path: &Path) -> BTreeMap<String, Vec<u8>> {
    fs::read_dir(path)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            (
                entry.file_name().into_string().unwrap(),
                fs::read(entry.path()).unwrap(),
            )
        })
        .collect()
}
fn rejected(cmd: &mut Command) {
    let out = common::output(cmd, 30, false);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
}
fn exercise(base: &Path, native_init: bool) -> BTreeMap<String, String> {
    let root = base.join("main tree");
    legacy::install(&root);
    let tr = root.join(".trellis");
    let native = |cwd: &Path| {
        let mut c = cli(cwd);
        c.env("TRELLIS_CONTEXT_ID", "fixture");
        c
    };
    let py = |cwd: &Path, script: &str| {
        let mut c = Command::new(legacy::python());
        common::isolate(&mut c, cwd);
        c.env("PYTHONUTF8", "1")
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .env("TRELLIS_CONTEXT_ID", "fixture")
            .arg(format!(".trellis/scripts/{script}.py"));
        c
    };
    let git = |cwd: &Path, args: &[&str]| {
        let mut c = Command::new("git");
        common::isolate(&mut c, cwd);
        run(c.args(args))
    };
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["config", "user.name", "Fixture"],
        &["config", "user.email", "fixture@example.invalid"],
        &["add", ".trellis"],
        &["commit", "-qm", "fixture"],
    ] {
        git(&root, args);
    }
    let name = "测试 Dev";
    let identity = tr.join(".developer");
    let ws = tr.join("workspace").join(name);
    rejected(native(&root).args(["developer", "get"]));
    run(native(&root).args(["developer", "init", "--help"]));
    for invalid in ["../outside", "a\\b", ".", "  ", "bad\nname"] {
        rejected(native(&root).args(["developer", "init", invalid]));
    }
    assert!(!identity.exists() && !ws.parent().unwrap().exists());
    let init = |who: &str| {
        if native_init {
            run(native(&root).args(["developer", "init", who]))
        } else {
            run(py(&root, "init_developer").arg(who))
        }
    };
    init(name);
    assert_eq!(run(&mut py(&root, "get_developer")), name);
    let initial: BTreeMap<_, _> = workspace_files(&ws)
        .into_iter()
        .map(|(k, v)| (k, String::from_utf8(v).unwrap().replace("\r\n", "\n")))
        .collect();
    assert_eq!(
        initial.keys().map(String::as_str).collect::<Vec<_>>(),
        ["index.md", "journal-1.md"]
    );
    let before = fs::read(&identity).unwrap();
    init("other");
    assert_eq!(fs::read(&identity).unwrap(), before);
    let linked = base.join("linked");
    git(
        &root,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            linked.to_str().unwrap(),
        ],
    );
    let mut reader = native(&linked);
    reader.args(["developer", "get"]);
    let mut readers = [reader, py(&linked, "get_developer")];
    let local = linked.join(".trellis/.developer");
    for c in &mut readers {
        assert_eq!(run(c), name);
        assert!(!local.exists());
    }
    fs::write(&local, "name=local\n").unwrap();
    for c in &mut readers {
        assert_eq!(run(c), "local");
        assert_eq!(run(c.env("TRELLIS_DEVELOPER", "override")), "override");
    }
    assert_eq!(fs::read(identity).unwrap(), before);
    run(py(&root, "task").args(["create", "Example", "-d", "fixture"]));
    let json = |text: String| serde_json::from_str::<Value>(&text).unwrap();
    assert_eq!(
        json(run(native(&root).args(["task", "list", "--mine", "--json"])))["tasks"][0]["assignee"],
        name
    );
    writeln!(fs::OpenOptions::new()
        .append(true)
        .open(tr.join("workflow.md"))
        .unwrap())
    .unwrap();
    let context = |rust: bool| {
        if rust {
            let mut c = native(&root);
            c.arg("context");
            c
        } else {
            py(&root, "get_context")
        }
    };
    for mode in ["default", "record", "packages", "phase"] {
        let flags = ["--mode", mode, "--json"];
        let actual = run(context(true).args(flags));
        let expected = run(context(false).args(flags));
        if mode == "phase" {
            assert_eq!(actual.replace("\r\n", "\n"), expected.replace("\r\n", "\n"));
            assert!(expected.contains("Phase Index"));
            let flags = ["--mode", "phase", "--platform", "codex", "--step", "2.1"];
            assert_eq!(
                run(context(true).args(flags)).replace("\r\n", "\n"),
                run(context(false).args(flags)).replace("\r\n", "\n")
            );
        } else {
            let reference = json(expected);
            assert_eq!(json(actual), reference);
            if mode != "packages" {
                assert_eq!(reference["developer"], name);
            }
            let flags = ["--mode", mode];
            assert_eq!(
                run(context(true).args(flags)).replace("\r\n", "\n"),
                run(context(false).args(flags)).replace("\r\n", "\n")
            );
        }
    }
    let first_args = [
        "--title",
        "First",
        "--commit",
        "-",
        "--summary",
        "测试",
        "--no-commit",
        "--idempotency-key",
        "sample",
    ];
    let add = |args: &[&str]| run(native(&root).args(["session", "add"]).args(args));
    run(py(&root, "add_session").args(first_args));
    let after = workspace_files(&ws);
    run(py(&root, "add_session").args(first_args));
    assert_eq!(workspace_files(&ws), after);
    assert!(after.values().all(|v| v.windows(5).any(|s| s == b"First")));
    let staged = || git(&root, &["diff", "--cached", "--name-only"]);
    assert!(staged().is_empty());
    add(&first_args);
    assert_eq!(workspace_files(&ws), after);
    rejected(native(&root).args(["session", "add", "--title", "Bad", "--commit", "deadbee"]));
    assert_eq!(workspace_files(&ws), after);
    let first = ws.join("journal-1.md");
    let content = fs::read_to_string(&first).unwrap();
    let date = content
        .split_once("**Date**: ")
        .unwrap()
        .1
        .lines()
        .next()
        .unwrap();
    // Reproduce the legacy sorted JSON fingerprint including its original spaces.
    let payload = format!(
        r#"{{"branch": "main", "changes": [], "commits": [], "date": "{date}", "developer": "{name}", "extra": "", "idempotency_key": "sample", "next_steps": [], "package": "", "summary": "测试", "tests": [], "title": "First"}}"#
    );
    let digest = format!("{:x}", Sha256::digest(payload));
    let (prefix, tail) = content.split_once("v=2 fp=").unwrap();
    let end = tail.find(|c: char| !c.is_ascii_hexdigit()).unwrap();
    assert!(end > 0);
    let old = format!("{prefix}fp={}{}", &digest[..16], &tail[end..]);
    assert_ne!(old, content);
    fs::write(&first, &old).unwrap();
    add(&first_args);
    assert_eq!(fs::read_to_string(&first).unwrap(), old);
    fs::write(first, &after["journal-1.md"]).unwrap();
    {
        let lock = fs::OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(root.join(".git/trellis-session.lock"))
            .unwrap();
        lock.try_lock().unwrap();
        rejected(native(&root).args(["session", "add", "--title", "Contended", "--no-commit"]));
    }
    assert_eq!(after, workspace_files(&ws));
    fs::write(tr.join("config.yaml"), "max_journal_lines: 45\n").unwrap();
    let oid = git(&root, &["rev-parse", "--short", "HEAD"]);
    let second = [
        "--title",
        "Second",
        "--commit",
        &oid,
        "--change",
        "work",
        "--test",
        "test",
        "--next-step",
        "next",
        "--idempotency-key",
        "second",
        "--no-commit",
    ];
    add(&second);
    let rotated = workspace_files(&ws);
    assert!(std::str::from_utf8(&rotated["journal-2.md"])
        .unwrap()
        .contains("Session 2:"));
    run(py(&root, "add_session").args(second));
    assert_eq!(rotated, workspace_files(&ws));
    fs::write(root.join("unrelated"), "unrelated").unwrap();
    git(&root, &["add", "unrelated"]);
    let commit = &second[..second.len() - 1];
    add(commit);
    let head = git(&root, &["rev-parse", "HEAD"]);
    assert_eq!(staged(), "unrelated");
    add(commit);
    assert_eq!(git(&root, &["rev-parse", "HEAD"]), head);
    let index = ws.join("index.md");
    fs::write(&index, "invalid index").unwrap();
    rejected(native(&root).args(["session", "add", "--title", "Fail", "--no-commit"]));
    fs::write(index, &rotated["index.md"]).unwrap();
    assert_eq!(rotated, workspace_files(&ws));
    git(&linked, &["switch", "-qc", "journal-branch"]);
    let peer = linked.join(".trellis/workspace").join(name);
    fs::create_dir_all(&peer).unwrap();
    fs::write(peer.join("journal-1.md"), "## Session 9: Other worktree\n").unwrap();
    git(&linked, &["add", ".trellis/workspace"]);
    git(&linked, &["commit", "-qm", "journal nine"]);
    assert_eq!(add(&["--title", "Next", "--no-commit"]), "Session 10");
    assert_eq!(staged(), "unrelated");
    for rust in [true, false] {
        let flags = ["--mode", "record", "--json"];
        assert_eq!(
            json(run(context(rust)
                .args(flags)
                .env("TRELLIS_CONTEXT_ID", "other")))
            .get("currentTask"),
            Some(&Value::Null)
        );
        assert_eq!(
            json(run(context(rust).args(flags)))["currentTask"]["name"],
            "example"
        );
    }
    initial
}

#[test]
#[ignore = "requires Python legacy reference"]
fn developer_worktree_context_journal_and_session_parity() {
    let tmp = tempfile::tempdir().unwrap();
    let expected = exercise(&tmp.path().join("py"), false);
    assert_eq!(exercise(&tmp.path().join("rs"), true), expected);
}
