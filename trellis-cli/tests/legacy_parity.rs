//! Check an isolated task list against the original Python implementation.
mod common;
use common::{cli, isolate, legacy, run};
use serde_json::{json, Value};
use std::{fs, process::Command};

#[test]
#[ignore = "requires the Python reference interpreter"]
fn task_list_matches_python() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("fixture");
    let nested = root.join("trellis-cli/tests");
    fs::create_dir_all(&nested).unwrap();
    legacy::install(&root);
    let git = |args: &[&str]| {
        let mut cmd = Command::new("git");
        isolate(&mut cmd, &root);
        run(cmd.args(args))
    };
    git(&["init", "-q", "-b", "fixture/parity"]);
    let native = || {
        let mut cmd = cli(&root);
        cmd.current_dir(&nested).env("TRELLIS_DEVELOPER", "zerob");
        cmd
    };
    for (name, who) in [("pending", "zerob"), ("active", "other")] {
        run(native().args([
            "task",
            "create",
            name,
            "--slug",
            name,
            "-d",
            "goal",
            "--assignee",
            who,
            "--no-start",
        ]));
    }
    run(native().args(["task", "start", "active", "--allow-empty-context"]));
    let read = |cmd: &mut Command| -> Value { serde_json::from_str(&run(cmd)).unwrap() };
    for flags in [
        &[][..],
        &["--status", "planning"],
        &["--status", "in_progress"],
        &["--mine"],
    ] {
        let mut py = Command::new(legacy::python());
        isolate(&mut py, &root);
        py.current_dir(&nested)
            .env("TRELLIS_DEVELOPER", "zerob")
            .env("PYTHONUTF8", "1")
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .arg(root.join(".trellis/scripts/task.py"));
        let mut reference = read(py.args(["list", "--json"]).args(flags));
        let actual = read(native().args(["task", "list", "--json"]).args(flags));
        assert_eq!(actual, reference, "{flags:?}");
        assert_eq!(
            actual["tasks"].as_array().unwrap().len(),
            if flags.is_empty() { 2 } else { 1 }
        );
        if flags.is_empty() {
            reference["branch"] = json!(git(&["branch", "--show-current"]));
            reference["developer"] = json!("zerob");
            assert_eq!(read(native().args(["context", "--json"])), reference);
            git(&[
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=test@example.invalid",
                "commit",
                "--allow-empty",
                "-m",
                "fixture",
            ]);
            git(&["checkout", "--detach", "HEAD"]);
            assert!(git(&["branch", "--show-current"]).is_empty());
            reference["branch"] = Value::Null;
            assert_eq!(read(native().args(["context", "--json"])), reference);
        }
        if flags == ["--mine"] {
            assert_eq!(
                read(native().args(["task", "list", "--assignee", "zerob", "--json"])),
                actual
            );
        }
    }
}
