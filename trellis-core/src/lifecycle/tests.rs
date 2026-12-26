use super::*;

#[test]
fn archive_preserves_sessions_on_inconsistent_relations() -> Result<()> {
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
fn archive_rolls_back_a_saved_task_after_session_cleanup_fails() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let store = Store::open(root)?;
    let file = store.record("leaf");
    fs::create_dir_all(file.parent().unwrap())?;
    let original = br#"{"status":"planning"}"#;
    fs::write(&file, original)?;
    // A second link lets us distinguish rollback after save from rejection before save.
    let witness = root.join("original");
    fs::hard_link(&file, &witness)?;
    fs::create_dir_all(&store.runtime)?;
    fs::write(store.runtime.join("sessions"), "not a directory")?;
    assert!(store.archive("leaf", true, false).is_err());
    fs::write(witness, "probe")?;
    assert_eq!(fs::read(&file)?, original);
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

fn init_git(root: &Path, branch: &str) -> Result<()> {
    for args in [
        vec!["init", "-q", "-b", branch],
        vec!["config", "user.name", "Tester"],
        vec!["config", "user.email", "tester@example.invalid"],
        vec!["commit", "--allow-empty", "-qm", "initial"],
    ] {
        let out = Command::new("git")
            .current_dir(root)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .args(args)
            .output()?;
        assert!(
            out.status.success(),
            "git failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    Ok(())
}

fn base_create(title: &str) -> Create {
    Create {
        title: title.into(),
        description: "desc".into(),
        slug: None,
        priority: "P2".into(),
        assignee: Some("dev".into()),
        parent: None,
        package: None,
        base_branch: Some("main".into()),
        meta: vec![],
        no_start: true,
        force: false,
    }
}

fn write_ticket(
    root: &Path,
    context_key: &str,
    commands: &[&str],
    offset_secs: f64,
) -> Result<PathBuf> {
    let dir = root.join(".trellis/.runtime/shell-tickets");
    fs::create_dir_all(&dir)?;
    let now = chrono::Utc::now().timestamp_millis() as f64 / 1000.;
    let path = dir.join(format!("{context_key}.json"));
    let subcommands: Vec<Value> = commands.iter().map(|c| json!({"name": c})).collect();
    fs::write(
        &path,
        serde_json::to_vec(&json!({
            "context_key": context_key,
            "cwd": root,
            "created_at_epoch": now + offset_secs.min(0.0),
            "expires_at_epoch": now + offset_secs,
            "subcommands": subcommands,
        }))?,
    )?;
    Ok(path)
}

#[test]
fn ac1_archive_and_journal_gitignore_and_auto_commit_settings() -> Result<()> {
    // 1. Untracked task under gitignored .trellis/ skips commit cleanly.
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    init_git(root, "feature")?;
    fs::write(root.join(".gitignore"), ".trellis/\n")?;
    let store = Store::open(root)?;
    let reference = store.create(base_create("Ignored Demo"))?;
    let dest = store.archive(&reference, false, true)?;
    assert!(root.join(&dest).join("task.json").is_file());
    assert_eq!(store.git(&["log", "-1", "--format=%s"])?, "initial");

    // 2. Tracked source task under gitignored .trellis/ returns Err without leaking `Use -f`.
    let temp2 = tempfile::tempdir()?;
    let root2 = temp2.path();
    init_git(root2, "feature")?;
    let store2 = Store::open(root2)?;
    let ref2 = store2.create(base_create("Tracked Demo"))?;
    store2.git(&["add", "--", &ref2])?;
    store2.git(&["commit", "-qm", "track task"])?;
    fs::write(root2.join(".gitignore"), ".trellis/\n")?;
    let err = store2.archive(&ref2, false, true).unwrap_err().to_string();
    assert!(!err.contains("Use -f"), "must not leak git -f hint: {err}");
    assert!(
        err.contains("ignored by .gitignore"),
        "unexpected error: {err}"
    );

    // 3. String false variants disable session_auto_commit.
    for yaml in [
        "session_auto_commit: false\n",
        "session_auto_commit: \"no\"\n",
        "session_auto_commit: \"OFF\"\n",
        "session_auto_commit: \"0\"\n",
        "session_auto_commit: 0\n",
    ] {
        let t = tempfile::tempdir()?;
        fs::create_dir_all(t.path().join(".trellis"))?;
        fs::write(t.path().join(".trellis/config.yaml"), yaml)?;
        let s = Store::open(t.path())?;
        assert!(!s.auto_commit_enabled(), "expected disabled for {yaml}");
    }

    // 4. Nested subdirectory repo (.git in parent) detected via is_git_worktree().
    let parent = tempfile::tempdir()?;
    init_git(parent.path(), "feature")?;
    let nested = parent.path().join("subproj");
    fs::create_dir_all(nested.join(".trellis"))?;
    let s_nested = Store::open(&nested)?;
    assert!(s_nested.is_git_worktree());

    // 5. Journal add_session under gitignored .trellis/ skips commit cleanly.
    let temp3 = tempfile::tempdir()?;
    let root3 = temp3.path();
    init_git(root3, "feature")?;
    fs::write(root3.join(".gitignore"), ".trellis/\n")?;
    fs::create_dir_all(root3.join(".trellis"))?;
    crate::init_developer(root3, "dev")?;
    let store3 = Store::open(root3)?;
    let num = store3.add_session(Session {
        title: "Ignored Journal".into(),
        commit: "-".into(),
        commit_subject: vec![],
        summary: "summary".into(),
        package: None,
        branch: Some("feature".into()),
        change: vec![],
        test: vec![],
        next_step: vec![],
        idempotency_key: None,
        no_commit: false,
        extra: String::new(),
    })?;
    assert_eq!(num, 1);
    assert_eq!(store3.git(&["log", "-1", "--format=%s"])?, "initial");
    Ok(())
}

#[test]
fn ac2_create_archive_ds_store_blank_chars_priority_packages_and_codex_mode() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    fs::create_dir_all(root.join(".trellis/tasks/archive"))?;
    fs::write(root.join(".trellis/tasks/archive/.DS_Store"), b"mac")?;
    fs::create_dir_all(root.join(".codex"))?;
    fs::write(
        root.join(".trellis/config.yaml"),
        "packages: {}\ncodex:\n  dispatch_mode: bogus\n",
    )?;
    let store = Store::open(root)?;

    // Reject BLANK_CHARS-only title or description.
    for blank in ["   ", "\u{FEFF}", "\u{001F}\u{0085}\u{2003}"] {
        let mut c = base_create(blank);
        assert!(store.create(c).is_err());
        c = base_create("Valid");
        c.description = blank.into();
        assert!(store.create(c).is_err());
    }

    // Reject invalid priority.
    let mut bad_prio = base_create("Bad Prio");
    bad_prio.priority = "P9".into();
    assert!(store.create(bad_prio).is_err());

    // Empty packages:{} ignores --package, blank --base-branch falls back,
    // .DS_Store in archive doesn't crash, bogus codex.dispatch_mode skips manifests.
    let mut ok_req = base_create("Good Task");
    ok_req.priority = "P0".into();
    ok_req.package = Some("nonexistent".into());
    ok_req.base_branch = Some(" \u{FEFF} ".into());
    let created = store.create(ok_req)?;
    let record = object(&root.join(&created).join("task.json"))?;
    assert!(record["package"].is_null());
    assert_eq!(record["priority"], "P0");
    assert_eq!(record["base_branch"], "main");
    assert!(!root.join(&created).join("implement.jsonl").exists());
    assert!(!root.join(&created).join("check.jsonl").exists());

    // Valid codex.dispatch_mode: sub-agent creates manifests.
    fs::write(
        root.join(".trellis/config.yaml"),
        "codex:\n  dispatch_mode: sub-agent\n",
    )?;
    let store_sub = Store::open(root)?;
    let created_sub = store_sub.create(base_create("Subagent Task"))?;
    assert!(root.join(&created_sub).join("implement.jsonl").is_file());
    assert!(root.join(&created_sub).join("check.jsonl").is_file());
    Ok(())
}

#[test]
fn ac3_archive_rejects_same_branch_without_local_ref_and_allows_deleted_feature_branch(
) -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    init_git(root, "other")?;
    let store = Store::open(root)?;

    // Same branch == base_branch must fail even though refs/heads/main does NOT exist locally.
    let same = root.join(TASKS).join("12-13-same");
    fs::create_dir_all(&same)?;
    fs::write(
        same.join("task.json"),
        r#"{"status":"in_progress","branch":"main","base_branch":"main"}"#,
    )?;
    assert!(store.archive("12-13-same", true, false).is_err());

    // Merged & deleted feature branch (branch != base_branch) warns but does NOT block archive.
    let merged = root.join(TASKS).join("12-13-merged");
    fs::create_dir_all(&merged)?;
    fs::write(
        merged.join("task.json"),
        r#"{"status":"in_progress","branch":"feat/deleted","base_branch":"main"}"#,
    )?;
    let dest = store.archive("12-13-merged", true, false)?;
    assert!(root.join(dest).join("task.json").is_file());
    Ok(())
}

#[test]
fn ac4_corrupt_and_legacy_sessions_and_normalized_archive_session_cleanup() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let store = Store::open(root)?;
    fs::create_dir_all(root.join(SESSIONS))?;

    // Corrupt JSON session: active_for returns None, finish_for deletes file (independent of ambient env).
    let sess = root.join(SESSIONS).join("pi_s1.json");
    fs::write(&sess, "{broken")?;
    assert_eq!(store.active_for("pi_s1")?, None);
    store.finish_for("pi_s1")?;
    assert!(!sess.exists());

    // Legacy non-repo-relative session path: active_for returns None, finish_for deletes file.
    fs::write(&sess, r#"{"current_task":"12-13-old"}"#)?;
    assert_eq!(store.active_for("pi_s1")?, None);
    store.finish_for("pi_s1")?;
    assert!(!sess.exists());

    // Archive clears sessions with ./ prefix, trailing /, backslashes, and canonical abs path.
    let task_dir = root.join(TASKS).join("12-13-norm");
    fs::create_dir_all(&task_dir)?;
    fs::write(task_dir.join("task.json"), r#"{"status":"in_progress"}"#)?;
    let canon = task_dir.canonicalize()?;
    let samples = [
        ("s1.json", "./.trellis/tasks/12-13-norm/".to_owned()),
        ("s2.json", ".trellis\\tasks\\12-13-norm".to_owned()),
        ("s3.json", canon.to_string_lossy().into_owned()),
    ];
    for (file, ref_val) in &samples {
        fs::write(
            root.join(SESSIONS).join(file),
            serde_json::to_vec(&json!({"current_task": ref_val}))?,
        )?;
    }
    store.archive("12-13-norm", true, true)?;
    for (file, _) in &samples {
        assert!(
            !root.join(SESSIONS).join(file).exists(),
            "session {file} should be cleared"
        );
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn ac5_symlinks_and_malformed_config_and_linked_tasks_dir() -> Result<()> {
    use std::os::unix::fs::symlink;

    let temp = tempfile::tempdir()?;
    let root = temp.path();
    fs::create_dir_all(root.join(".trellis/tasks/real"))?;
    fs::write(
        root.join(".trellis/tasks/real/task.json"),
        r#"{"id":"real"}"#,
    )?;

    // Symlinked config.yaml is refused.
    let outside = temp.path().join("outside.yaml");
    fs::write(&outside, "session_auto_commit: false\n")?;
    symlink(&outside, root.join(".trellis/config.yaml"))?;
    assert!(Store::open(root).is_err());
    fs::remove_file(root.join(".trellis/config.yaml"))?;

    // Malformed config.yaml fails open with defaults.
    fs::write(root.join(".trellis/config.yaml"), ": [unclosed\n")?;
    let store = Store::open(root)?;
    assert!(store.auto_commit_enabled());
    fs::remove_file(root.join(".trellis/config.yaml"))?;

    // Symlinked task dir and symlinked task.json are skipped by tasks().
    let ext_task = temp.path().join("ext_task");
    fs::create_dir_all(&ext_task)?;
    fs::write(ext_task.join("task.json"), r#"{"id":"ext"}"#)?;
    symlink(&ext_task, root.join(".trellis/tasks/linked_dir"))?;
    fs::create_dir_all(root.join(".trellis/tasks/linked_file"))?;
    symlink(
        ext_task.join("task.json"),
        root.join(".trellis/tasks/linked_file/task.json"),
    )?;
    let rows = crate::tasks(root, None, None)?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["id"], "real");

    // start() refuses symlinked implement.jsonl.
    let ext_jsonl = temp.path().join("secret.jsonl");
    fs::write(&ext_jsonl, "{\"file\":\"a\"}\n")?;
    symlink(&ext_jsonl, root.join(".trellis/tasks/real/implement.jsonl"))?;
    assert!(store.start("real", false).is_err());

    // Top-level .trellis/tasks symlink (#567/#414) is allowed while runtime/archive symlinks remain refused.
    let temp2 = tempfile::tempdir()?;
    let shared_tasks = temp2.path().join("shared_tasks");
    fs::create_dir_all(&shared_tasks)?;
    let repo = temp2.path().join("repo");
    fs::create_dir_all(repo.join(".trellis"))?;
    symlink(&shared_tasks, repo.join(".trellis/tasks"))?;
    let linked_store = Store::open(&repo)?;
    let created = linked_store.create(base_create("Linked Tasks Dir"))?;
    assert_eq!(
        linked_store.resolve(&created)?,
        Path::new(&created).file_name().unwrap().to_str().unwrap()
    );
    assert_eq!(crate::tasks(&repo, None, None)?.len(), 1);

    // Top-level `.trellis` symlink (#567/#414) is also allowed end-to-end.
    let shared_trellis = temp2.path().join("shared_trellis");
    fs::create_dir_all(&shared_trellis)?;
    let repo_linked = temp2.path().join("repo_linked");
    fs::create_dir_all(&repo_linked)?;
    symlink(&shared_trellis, repo_linked.join(".trellis"))?;
    let linked_top = Store::open(&repo_linked)?;
    let top_created = linked_top.create(base_create("Linked Top Trellis"))?;
    assert_eq!(
        linked_top.resolve(&top_created)?,
        Path::new(&top_created)
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
    );
    assert_eq!(crate::tasks(&repo_linked, None, None)?.len(), 1);
    Ok(())
}

#[test]
fn ac6_resolve_suffix_expired_tickets_platforms_and_worktree_developer() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let store = Store::open(root)?;

    // resolve() matches arbitrary `*-<name>` suffix, `./`, trailing `/`, and canonical absolute path.
    let dated = root.join(TASKS).join("2026-12-13-demo");
    fs::create_dir_all(&dated)?;
    fs::write(dated.join("task.json"), "{}")?;
    assert_eq!(store.resolve("demo")?, "2026-12-13-demo");
    assert_eq!(
        store.resolve("./.trellis/tasks/2026-12-13-demo/")?,
        "2026-12-13-demo"
    );
    assert_eq!(
        store.resolve(&dated.canonicalize()?.to_string_lossy())?,
        "2026-12-13-demo"
    );

    // Expired tickets are deleted during ticket() lookup; fresh ticket resolves unambiguously.
    let expired = write_ticket(root, "expired_1", &["start"], -120.0)?;
    let fresh = write_ticket(root, "pi_sess1", &["start"], 60.0)?;
    assert_eq!(store.ticket("start", None).as_deref(), Some("pi_sess1"));
    assert!(!expired.exists(), "expired ticket should be cleaned up");
    fs::remove_file(fresh)?;

    // Supported platform names are preserved verbatim in session JSON.
    for platform in crate::project::PLATFORMS {
        let key = format!("{platform}_sess1");
        let mut changes = Changes::default();
        store.activate_for(&key, ".trellis/tasks/2026-12-13-demo", &mut changes)?;
        changes.commit();
        let sess = object(&root.join(SESSIONS).join(format!("{key}.json")))?;
        assert_eq!(sess["platform"], platform);
    }

    // Linked git worktree inherits main checkout `.trellis/.developer`.
    let main_repo = temp.path().join("main-repo");
    fs::create_dir_all(&main_repo)?;
    init_git(&main_repo, "main")?;
    fs::create_dir_all(main_repo.join(".trellis"))?;
    crate::init_developer(&main_repo, "alice")?;
    let wt_path = temp.path().join("linked-wt");
    let out = Command::new("git")
        .current_dir(&main_repo)
        .args(["worktree", "add", "-q", "-b", "wt-branch"])
        .arg(&wt_path)
        .output()?;
    assert!(out.status.success());
    assert_eq!(crate::developer(&wt_path).as_deref(), Some("alice"));
    Ok(())
}
