use super::*;

#[test]
fn archive_rolls_back_child_updates_and_keeps_sessions_on_failure() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let store = Store::open(root)?;
    for name in ["parent", "child", "broken"] {
        fs::create_dir_all(root.join(TASKS).join(name))?;
    }
    fs::create_dir_all(root.join(SESSIONS))?;
    let session = root.join(SESSIONS).join("example.json");
    fs::write(&session, r#"{"current_task":".trellis/tasks/parent"}"#)?;
    let parent = r#"{"status":"in_progress","children":["child","broken"]}"#;
    let child = r#"{"parent":"parent","custom":true}"#;
    fs::write(store.record("parent"), parent)?;
    fs::write(store.record("child"), child)?;
    fs::write(store.record("broken"), "{")?;
    assert!(store.archive("parent", true, false).is_err());
    assert_eq!(fs::read_to_string(store.record("parent"))?, parent);
    assert_eq!(fs::read_to_string(store.record("child"))?, child);
    assert!(session.is_file());
    Ok(())
}

#[test]
fn archive_collision_and_outside_references_do_not_mutate_tasks() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let store = Store::open(root)?;
    let task = root.join(TASKS).join("demo");
    fs::create_dir_all(&task)?;
    fs::write(task.join("task.json"), "{}")?;
    let month = Local::now().format("%Y-%m").to_string();
    fs::create_dir_all(root.join(TASKS).join("archive").join(month).join("demo"))?;
    for reference in ["demo", "../demo", ".trellis/tasks/../../demo", "archive"] {
        assert!(store.archive(reference, true, true).is_err());
    }
    assert_eq!(fs::read_to_string(task.join("task.json"))?, "{}");
    Ok(())
}
