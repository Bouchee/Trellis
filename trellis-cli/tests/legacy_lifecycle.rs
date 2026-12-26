mod common;
use common::{cli, legacy, run};
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

fn invoke(cmd: &mut Command, expected: i32) -> (String, String) {
    let out = common::output(cmd, 30, false);
    assert_eq!(out.status.code(), Some(expected), "{cmd:?} {out:?}");
    (
        String::from_utf8(out.stdout).unwrap().trim().to_owned(),
        String::from_utf8(out.stderr).unwrap(),
    )
}
fn git(root: &Path, args: &[&str]) -> String {
    let mut c = Command::new("git");
    common::isolate(&mut c, root);
    run(c.args(args))
}
fn init(root: &Path, branch: &str) {
    fs::create_dir_all(root.join(".trellis")).unwrap();
    git(root, &["init", "-q", "-b", branch]);
    git(root, &["config", "user.name", "Fixture"]);
    git(root, &["config", "user.email", "fixture@example.invalid"]);
}
fn record(root: &Path, name: &str) -> Value {
    serde_json::from_slice(&fs::read(root.join(name).join("task.json")).unwrap()).unwrap()
}
fn exercise(root: &Path, rust_first: bool) -> Value {
    legacy::install(root);
    fs::create_dir(root.join(".codex")).unwrap();
    fs::write(
        root.join(".trellis/config.yaml"),
        "packages:\n  cli:\n    path: crates\ndefault_package: cli\n",
    )
    .unwrap();
    let cwd = root.join("项目 A");
    fs::create_dir(&cwd).unwrap();
    init(root, "feature");
    git(root, &["commit", "--allow-empty", "-qm", "initial"]);
    let command = |rust: bool| {
        let mut c = if rust {
            let mut c = cli(&cwd);
            c.arg("task");
            c
        } else {
            let mut c = Command::new(legacy::python());
            common::isolate(&mut c, &cwd);
            c.arg(root.join(".trellis/scripts/task.py"));
            c
        };
        c.env(
            "TRELLIS_STATE_HOME",
            root.parent().unwrap().join("device-state"),
        )
        .env("PYTHONUTF8", "1")
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .env("TRELLIS_DEVELOPER", "dev")
        .env("TRELLIS_CONTEXT_ID", "a")
        .env("GIT_TERMINAL_PROMPT", "0");
        c
    };
    let first = |args: &[&str], code| invoke(command(rust_first).args(args), code).0;
    let second = |args: &[&str], code| invoke(command(!rust_first).args(args), code).0;
    let data = |name: &str| record(root, name);
    let create = [
        "create",
        "测试 parent",
        "-s",
        "parent",
        "-d",
        "goal",
        "--meta",
        "key=a=b",
        "--base-branch",
        "main",
        "--no-start",
    ];
    let parent = first(&create, 0);
    let before = data(&parent);
    assert_eq!(before["meta"], json!({"key":"a=b"}));
    assert_eq!(before["package"], "cli");
    first(&create, 1);
    second(&["bind", &parent], 1);
    second(&["start", &parent], 1);
    assert_eq!(data(&parent), before);
    first(&["current"], 1);
    second(&["start", "parent", "--allow-empty-context"], 0);
    assert_eq!(data(&parent)["branch"], "feature");
    assert_eq!(first(&["current"], 0), parent);
    assert_eq!(second(&["current"], 0), parent);
    let current = ["current", "--json"];
    assert_eq!(
        serde_json::from_str::<Value>(&first(&current, 0)).unwrap(),
        serde_json::from_str::<Value>(&second(&current, 0)).unwrap()
    );
    run(command(rust_first)
        .env("TRELLIS_CONTEXT_ID", "b")
        .args(["bind", &parent]));
    second(&["finish"], 0);
    assert_eq!(
        run(command(rust_first)
            .env("TRELLIS_CONTEXT_ID", "b")
            .arg("current")),
        parent
    );
    assert_eq!(data(&parent)["status"], "in_progress");
    let child = first(&["create", "Child", "-d", "child", "--parent", &parent], 0);
    assert_eq!(second(&["current"], 0), child);
    let child_name = Path::new(&child).file_name().unwrap().to_str().unwrap();
    assert_eq!(
        data(&child)["parent"],
        Path::new(&parent).file_name().unwrap().to_str().unwrap()
    );
    assert_eq!(data(&parent)["children"], json!([child_name]));
    second(&["start", &child, "--allow-empty-context"], 0);
    first(&["archive", &child, "--no-commit"], 1);
    assert_eq!(data(&child)["status"], "in_progress");
    assert_eq!(second(&["current"], 0), child);
    if rust_first {
        // Native archive now refuses to detach active children. Legacy still does it implicitly.
        first(&["archive", &parent, "--no-commit"], 1);
        assert_eq!(data(&parent)["children"], json!([child_name]));
        first(&["remove-subtask", &parent, &child], 0);
    }
    let archived = first(&["archive", &parent, "--no-commit"], 0);
    assert_eq!(data(&archived)["status"], "completed");
    assert!(data(&child).get("parent").unwrap().is_null());
    invoke(
        command(!rust_first)
            .env("TRELLIS_CONTEXT_ID", "b")
            .arg("current"),
        1,
    );
    first(&create, 1);
    assert_eq!(git(root, &["log", "-1", "--format=%s"]), "initial");
    git(root, &["add", &child]);
    git(root, &["commit", "-qm", "track child"]);
    fs::write(root.join("unrelated"), "unrelated").unwrap();
    git(root, &["add", "unrelated"]);
    let dest = second(&["archive", &child, "--skip-branch-validation"], 0);
    assert!(!data(&dest)["completedAt"].as_str().unwrap().is_empty());
    assert_eq!(
        git(root, &["log", "-1", "--format=%s"]),
        format!("chore(task): archive {child_name}")
    );
    assert_eq!(git(root, &["diff", "--cached", "--name-only"]), "unrelated");
    first(&["current"], 1);
    before
}
#[test]
#[ignore = "requires Python legacy reference"]
fn cross_implementation_task_lifecycle() {
    let tmp = tempfile::tempdir().unwrap();
    assert_eq!(
        exercise(&tmp.path().join("a"), true),
        exercise(&tmp.path().join("b"), false)
    );
}

fn task(root: &Path, args: &[&str], code: i32) -> (String, String) {
    invoke(
        cli(root)
            .env("TRELLIS_CONTEXT_ID", "pi_cli1")
            .env("TRELLIS_DEVELOPER", "dev")
            .arg("task")
            .args(args),
        code,
    )
}
#[test]
fn hooks_and_streams() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("hooks");
    legacy::install(&root);
    let events = [
        "after_create",
        "after_start",
        "after_finish",
        "after_archive",
    ];
    let mut config = String::from("hooks:\n");
    for event in events {
        config += &format!("  {event}:\n    - echo {event} >> events.txt\n");
    }
    fs::write(root.join(".trellis/config.yaml"), config).unwrap();
    for args in [
        &["create", "demo", "-d", "hooks"][..],
        &["start", "demo"],
        &["finish"],
        &["archive", "demo", "--no-commit"],
    ] {
        task(&root, args, 0);
    }
    assert_eq!(
        fs::read_to_string(root.join("events.txt"))
            .unwrap()
            .lines()
            .map(str::trim)
            .collect::<Vec<_>>(),
        events
    );
    let noisy = tmp.path().join("noisy");
    legacy::install(&noisy);
    fs::write(noisy.join(".trellis/config.yaml"),"hooks:\n  after_create:\n    - echo HOOK_NOISE_CREATE && exit 1\n  after_archive:\n    - echo HOOK_NOISE_ARCHIVE && exit 1\n").unwrap();
    let (name, err) = task(
        &noisy,
        &["create", "Clean Stdout", "-d", "goal", "--no-start"],
        0,
    );
    assert!(name.starts_with(".trellis/tasks/") && !name.contains("HOOK_NOISE_CREATE"));
    assert!(err.contains("HOOK_NOISE_CREATE"));
    let (archived, err) = task(&noisy, &["archive", &name, "--no-commit"], 0);
    assert!(
        archived.starts_with(".trellis/tasks/archive/") && !archived.contains("HOOK_NOISE_ARCHIVE")
    );
    assert!(err.contains("HOOK_NOISE_ARCHIVE"));
}
#[test]
fn ignored_paths_invalid_sessions_and_worktree_owner() {
    let tmp = tempfile::tempdir().unwrap();
    for tracked in [false, true] {
        let repo = tmp.path().join(format!("tracked-{tracked}"));
        init(&repo, "feature");
        git(&repo, &["commit", "--allow-empty", "-qm", "init"]);
        let ignore = repo.join(".gitignore");
        if !tracked {
            fs::write(&ignore, ".trellis/\n").unwrap();
        }
        let name = task(
            &repo,
            &["create", "Ign Task", "-d", "goal", "--base-branch", "main"],
            0,
        )
        .0;
        if tracked {
            git(&repo, &["add", "--", &name]);
            git(&repo, &["commit", "-qm", "track"]);
            fs::write(ignore, ".trellis/\n").unwrap();
        }
        let (out, err) = task(
            &repo,
            &["archive", &name, "--skip-branch-validation"],
            i32::from(tracked),
        );
        if !tracked {
            assert!(out.starts_with(".trellis/tasks/archive/"));
        }
        assert!(err.contains("Do NOT use `git add -f .trellis/`") && !err.contains("Use -f"));
    }
    let repo = tmp.path().join("same");
    init(&repo, "main");
    git(&repo, &["commit", "--allow-empty", "-qm", "init"]);
    let name = task(
        &repo,
        &[
            "create",
            "Same Branch",
            "-d",
            "goal",
            "--base-branch",
            "main",
            "--no-start",
        ],
        0,
    )
    .0;
    assert!(task(&repo, &["start", &name], 0).1.contains("base_branch"));
    task(&repo, &["archive", &name, "--no-commit"], 1);
    let session = repo.join(".trellis/.runtime/sessions/pi_cli1.json");
    for s in ["{broken", r#"{"current_task":"12-13-old"}"#] {
        fs::write(&session, s).unwrap();
        task(&repo, &["current"], 1);
        task(&repo, &["finish"], 0);
        assert!(!session.exists());
    }
    let repo = tmp.path().join("owner");
    init(&repo, "main");
    fs::write(repo.join(".trellis/config.yaml"), "{}\n").unwrap();
    git(&repo, &["add", ".trellis/config.yaml"]);
    git(&repo, &["commit", "-qm", "init"]);
    fs::write(repo.join(".trellis/.developer"), "name=wt-owner\n").unwrap();
    let wt = tmp.path().join("wt");
    git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "wt-feat",
            wt.to_str().unwrap(),
        ],
    );
    let created = run(cli(&wt).args(["task", "create", "WT Task", "-d", "goal", "--no-start"]));
    assert_eq!(record(&wt, &created)["assignee"], "wt-owner");
}
