mod common;

use common::{cli, fail, run, snapshot};
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

fn task(root: &Path, args: &[&str]) -> Command {
    let mut c = cli(root);
    c.env("TRELLIS_DEVELOPER", "tester").arg("task").args(args);
    c
}
fn create(root: &Path, name: &str) -> String {
    run(&mut task(root, &["create", name, "-d", "test"]))
}
fn record(root: &Path, name: &str) -> Value {
    serde_json::from_slice(&fs::read(root.join(name).join("task.json")).unwrap()).unwrap()
}
fn reject(root: &Path, args: &[&str]) {
    let before = snapshot(root.parent().unwrap());
    fail(&mut task(root, args));
    assert_eq!(before, snapshot(root.parent().unwrap()));
}

#[test]
fn relation_guards() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("project");
    fs::create_dir_all(root.join(".trellis/tasks")).unwrap();
    let p = create(&root, "parent");
    let a = create(&root, "another");
    let c = run(&mut task(
        &root,
        &["create", "child", "-d", "x", "--parent", &p],
    ));
    for name in ["parent", "child"] {
        for parent in [None, Some(&p), Some(&a)] {
            let mut args = vec!["create", name, "-d", "replace", "--force"];
            if let Some(target) = parent {
                args.extend(["--parent", target]);
            }
            reject(&root, &args);
        }
    }
    reject(&root, &["create", "deep", "-d", "x", "--parent", &c]);
    reject(&root, &["add-subtask", &a, &p]);
    reject(&root, &["add-subtask", &c, &a]);
    reject(
        &root,
        &["archive", &p, "--no-commit", "--skip-branch-validation"],
    );
    let path = root.join(&p).join("task.json");
    let old = fs::read(&path).unwrap();
    let mut broken = record(&root, &p);
    broken["children"] = json!([]);
    fs::write(&path, broken.to_string()).unwrap();
    reject(&root, &["archive", &p, "--no-commit"]);
    reject(&root, &["create", "parent", "-d", "x", "--force"]);
    fs::write(&path, old).unwrap();
    run(&mut task(&root, &["archive", &c, "--no-commit"]));
    reject(&root, &["add-subtask", &a, &p]);
    reject(&root, &["create", "parent", "-d", "x", "--force"]);
    reject(&root, &["rename", &p, "detached"]);
    run(&mut task(&root, &["archive", &p, "--no-commit"]));
    run(&mut task(
        &root,
        &["create", "another", "-d", "x", "--force"],
    ));
    let file = root.join(a).join("task.json");
    for invalid in ["{", "{}"] {
        fs::write(&file, invalid).unwrap();
        reject(&root, &["create", "another", "-d", "x", "--force"]);
    }
    fs::remove_file(file).unwrap();
    reject(&root, &["create", "another", "-d", "x", "--force"]);
}

#[test]
fn concurrent_children() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("project");
    fs::create_dir_all(root.join(".trellis/tasks")).unwrap();
    for i in 0..10 {
        let p = create(&root, &format!("parent{i}"));
        let children = ["left", "right"].map(|side| {
            task(
                &root,
                &["create", &format!("{side}{i}"), "-d", "x", "--parent", &p],
            )
            .env("TRELLIS_CONTEXT_ID", side)
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap()
        });
        let refs = children.map(|c| {
            let o = c.wait_with_output().unwrap();
            assert!(o.status.success());
            String::from_utf8(o.stdout).unwrap().trim().to_owned()
        });
        let parent = record(&root, &p);
        assert_eq!(parent["children"].as_array().unwrap().len(), 2);
        for c in refs {
            assert!(parent["children"]
                .as_array()
                .unwrap()
                .contains(&json!(c.rsplit('/').next().unwrap())));
            assert_eq!(record(&root, &c)["parent"], p.rsplit('/').next().unwrap());
        }
    }
}

#[cfg(unix)]
#[test]
fn shared_task_directory_uses_one_lock() {
    use std::os::unix::fs::symlink;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("first");
    let other = tmp.path().join("second");
    fs::create_dir_all(root.join(".trellis/tasks")).unwrap();
    fs::create_dir_all(other.join(".trellis")).unwrap();
    symlink(root.join(".trellis/tasks"), other.join(".trellis/tasks")).unwrap();
    let parent = create(&root, "one");
    let lockdir = tmp.path().join("device-state/task-locks/v1");
    let lock = fs::File::open(
        fs::read_dir(&lockdir)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path(),
    )
    .unwrap();
    lock.try_lock().unwrap();
    let args = ["create", "two", "-d", "x", "--parent", &parent];
    assert!(fail(&mut task(&other, &args)).contains("TASK_LOCK_BUSY"));
    drop(lock);
    run(&mut task(&other, &args));
    assert_eq!(
        record(&root, &parent)["children"].as_array().unwrap().len(),
        1
    );
    assert_eq!(fs::read_dir(&lockdir).unwrap().count(), 1);
}

#[cfg(unix)]
#[test]
fn linear_network_does_not_lock_or_overwrite_concurrent_changes() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("project");
    fs::create_dir_all(root.join(".trellis/tasks")).unwrap();
    let parent = create(&root, "one");
    fs::write(
        root.join(".trellis/hooks.local.json"),
        r#"{"linear":{"team":"test"}}"#,
    )
    .unwrap();
    let fake = root.join("linearis");
    fs::write(
        &fake,
        r#"#!/bin/sh
set -e
"$BIN" task create two -d x --parent "$PARENT" --no-start >/dev/null
echo '{"identifier":"TST-7"}'
"#,
    )
    .unwrap();
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
    run(cli(&root)
        .args(["linear", "create"])
        .env("TASK_JSON_PATH", Path::new(&parent).join("task.json"))
        .env("PARENT", &parent)
        .env("TRELLIS_DEVELOPER", "test")
        .env("BIN", common::BIN)
        .env(
            "PATH",
            std::env::join_paths(
                std::iter::once(root.clone())
                    .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
            )
            .unwrap(),
        ));
    let updated = record(&root, &parent);
    assert_eq!(updated["meta"]["linear_issue"], "TST-7");
    assert_eq!(updated["children"].as_array().unwrap().len(), 1);
}

#[test]
fn historical_tree_archives_bottom_up() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("project");
    let tasks = root.join(".trellis/tasks");
    let names = ["aa", "bb", "cc", "dd"];
    for (index, name) in names.iter().enumerate() {
        let dir = tasks.join(name);
        fs::create_dir_all(&dir).unwrap();
        let parent = index.checked_sub(1).map(|i| names[i]);
        let children = &names[index + 1..(index + 2).min(names.len())];
        fs::write(
            dir.join("task.json"),
            json!({"id":name,"parent":parent,"children":children,"status":"planning"}).to_string(),
        )
        .unwrap();
    }
    for name in names.iter().rev() {
        let dest = run(&mut task(&root, &["archive", name, "--no-commit"]));
        assert_eq!(record(&root, &dest)["status"], "completed");
    }
}

#[cfg(unix)]
#[test]
fn after_hooks_can_reenter_task_cli() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("project");
    fs::create_dir_all(root.join(".trellis/tasks")).unwrap();
    let witness = create(&root, "witness");
    fs::write(
        root.join(".trellis/config.yaml"),
        r#"hooks:
  after_create: ['"$BIN" task set-meta witness phase create']
  after_start: ['"$BIN" task set-meta witness phase start']
  after_archive: ['"$BIN" task set-meta witness phase archive']
"#,
    )
    .unwrap();
    for (stage, args) in [
        ("create", vec!["create", "leaf", "-d", "goal"]),
        ("start", vec!["start", "leaf", "--allow-empty-context"]),
        (
            "archive",
            vec!["archive", "leaf", "--no-commit", "--skip-branch-validation"],
        ),
    ] {
        run(task(&root, &args).env("BIN", common::BIN));
        assert_eq!(record(&root, &witness)["meta"]["phase"], stage);
    }
}

#[test]
fn stale_references_cannot_adopt_a_new_task_with_the_missing_name() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("project");
    fs::create_dir_all(root.join(".trellis/tasks")).unwrap();
    let parent = create(&root, "parent");
    let other = create(&root, "other");
    let mut data = record(&root, &parent);
    let prefix = &parent.rsplit('/').next().unwrap()[..5];
    data["children"] = json!([format!("{prefix}-missing")]);
    fs::write(root.join(&parent).join("task.json"), data.to_string()).unwrap();
    reject(&root, &["create", "missing", "-d", "unrelated"]);
    reject(&root, &["rename", &other, "missing"]);
}

#[test]
fn malformed_neighbor_does_not_block_new_work_or_hide_a_broken_link() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("project");
    fs::create_dir_all(root.join(".trellis/tasks")).unwrap();
    let bad = create(&root, "bad");
    let file = root.join(&bad).join("task.json");
    fs::write(&file, "{").unwrap();
    let out = common::output(
        &mut task(&root, &["create", "other", "-d", "test"]),
        10,
        false,
    );
    assert!(out.status.success(), "{out:?}");
    let warning = String::from_utf8(out.stderr).unwrap();
    assert!(warning.replace('\\', "/").contains(&bad), "{warning}");
    let parent = String::from_utf8(out.stdout).unwrap();
    let parent = parent.trim();
    let child = run(&mut task(
        &root,
        &["create", "leaf", "-d", "test", "--parent", parent],
    ));
    assert_eq!(
        record(&root, &child)["parent"],
        parent.rsplit('/').next().unwrap()
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), "{");
    let clean = create(&root, "clean");
    reject(&root, &["create", "clean", "-d", "overwrite", "--force"]);
    reject(&root, &["archive", &clean, "--no-commit"]);
    fs::write(
        &file,
        json!({"children":[clean.rsplit('/').next().unwrap()]}).to_string(),
    )
    .unwrap();
    reject(&root, &["create", "clean", "-d", "overwrite", "--force"]);
    fs::write(
        &file,
        json!({"children":clean.rsplit('/').next().unwrap()}).to_string(),
    )
    .unwrap();
    reject(&root, &["create", "clean", "-d", "overwrite", "--force"]);
    fs::write(root.join(&child).join("task.json"), "{").unwrap();
    reject(
        &root,
        &["create", "another", "-d", "test", "--parent", parent],
    );
}

#[test]
fn force_rejects_incomplete_task_metadata() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("project");
    fs::create_dir_all(root.join(".trellis/tasks")).unwrap();
    let name = create(&root, "existing");
    let file = root.join(&name).join("task.json");
    let good = record(&root, &name);
    let args = ["create", "existing", "-d", "overwrite", "--force"];
    fs::write(
        &file,
        r#"{"id":"existing","children":[],"meta":{"keep":"data"}}"#,
    )
    .unwrap();
    reject(&root, &args);
    for (key, invalid) in [
        ("id", json!("wrong")),
        ("name", json!("")),
        ("status", json!("unknown")),
        ("title", json!(false)),
        ("description", json!(null)),
        ("priority", json!(8)),
        ("createdAt", json!("not-a-date")),
        ("meta", json!([])),
        ("parent", json!(false)),
        ("assignee", json!({})),
        ("subtasks", json!(false)),
        ("branch", json!([])),
    ] {
        let mut data = good.clone();
        data[key] = invalid;
        fs::write(&file, data.to_string()).unwrap();
        reject(&root, &args);
    }
    fs::write(&file, good.to_string()).unwrap();
    run(&mut task(&root, &args));
    assert_eq!(record(&root, &name)["description"], "overwrite");
}
