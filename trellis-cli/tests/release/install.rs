use crate::common::{fail, isolate, run, snapshot};
use sha2::{Digest, Sha256};
use std::{env, fs, path::Path, process::Command};

pub fn check(folder: &Path, public: &str) {
    let folder = folder.canonicalize().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let target = base.join("临时 bin");
    let name = format!("trellis{}", env::consts::EXE_SUFFIX);
    let exe = folder.join(&name);
    let bytes = fs::read(&exe).unwrap();
    let digest = format!("{:x}", Sha256::digest(&bytes));
    let live = target.join(&name);
    let receipt = target.join(".trellis-sha256");
    let command = |path: &Path| {
        let mut cmd = Command::new(path);
        isolate(&mut cmd, &base);
        cmd.env("TRELLIS_STATE_HOME", base.join("state"))
            .env("TRELLIS_BIN_DIR", &target)
            .env("PATH", &base);
        cmd
    };
    let args = ["install", "--key", public];
    fail(command(&exe).arg("install"));
    assert!(!target.exists());
    let sig = folder.join("manifest.sig");
    let valid = fs::read(&sig).unwrap();
    fs::write(&sig, [b'0'; 128]).unwrap();
    fail(command(&exe).args(args));
    assert!(!target.exists());
    fs::write(&sig, valid).unwrap();
    fs::create_dir(&target).unwrap();
    fs::write(&live, b"unrelated").unwrap();
    fail(command(&exe).args(args));
    assert_eq!(fs::read(&live).unwrap(), b"unrelated");
    fs::remove_file(&live).unwrap();
    run(command(&exe).args(args));
    run(command(&exe).args(args));
    assert!(fs::read(&live).unwrap() == bytes);
    assert_eq!(fs::read_to_string(&receipt).unwrap().trim(), digest);
    fs::write(&live, b"modified").unwrap();
    fail(command(&exe).arg("uninstall"));
    fail(command(&exe).args(args));
    assert_eq!(fs::read(&live).unwrap(), b"modified");
    fs::write(&receipt, format!("{:x}", Sha256::digest(b"modified"))).unwrap();
    run(command(&exe).args(args));
    assert!(fs::read(&live).unwrap() == bytes);

    #[cfg(windows)]
    let preserved = {
        use std::os::windows::fs::OpenOptionsExt;
        let prefix = format!(".trellis-retired-{digest}.");
        let stale = target.join(format!("{prefix}abcdef123456"));
        let modified = target.join(format!("{prefix}abcdef123457"));
        fs::write(&stale, &bytes).unwrap();
        fs::write(&modified, b"keep me").unwrap();
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&stale)
            .unwrap();
        run(command(&exe).args(args));
        assert!(stale.exists());
        drop(held);
        run(command(&exe).args(args));
        assert!(!stale.exists());
        assert_eq!(fs::read(&modified).unwrap(), b"keep me");
        let mut keep = snapshot(&target);
        keep.remove(Path::new(&name));
        keep.remove(Path::new(".trellis-sha256"));
        fs::write(stale, &bytes).unwrap();
        keep
    };
    run(command(&live).arg("uninstall"));
    assert!(!live.exists() && !receipt.exists());
    #[cfg(windows)]
    {
        for _ in 0..120 {
            if fs::read_dir(&target).unwrap().count() == preserved.len() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        assert_eq!(snapshot(&target), preserved);
    }
    #[cfg(unix)]
    {
        let home = base.join("home");
        fs::create_dir(&home).unwrap();
        let profile = home.join(if cfg!(target_os = "macos") {
            ".zprofile"
        } else {
            ".profile"
        });
        fs::write(&profile, "export OTHER=keep").unwrap();
        let user = || {
            let mut cmd = command(&exe);
            cmd.env_remove("TRELLIS_BIN_DIR")
                .env("HOME", &home)
                .env("SHELL", "/bin/bash");
            cmd
        };
        run(user().args(args));
        run(user().args(args));
        let local = home.join(".local/bin/trellis");
        assert!(fs::read(&local).unwrap() == bytes);
        assert_eq!(
            fs::read_to_string(&profile).unwrap(),
            "export OTHER=keep\nexport PATH=\"$HOME/.local/bin:$PATH\"\n"
        );
        run(user().arg("uninstall"));
        assert!(!local.exists());
        assert_eq!(
            fs::read_to_string(profile)
                .unwrap()
                .matches(".local/bin")
                .count(),
            1
        );
    }

    let old = env::var_os("TRELLIS_PREVIOUS_BIN")
        .expect("Set TRELLIS_PREVIOUS_BIN for upgrade and rollback");
    let previous = fs::read(&old).unwrap();
    let pin = format!("{:x}", Sha256::digest(&previous));
    let helper = base.join(format!("upgrade-helper{}", env::consts::EXE_SUFFIX));
    fs::copy(&old, &live).unwrap();
    fs::copy(&old, &helper).unwrap();
    fs::write(&receipt, &pin).unwrap();
    let project = base.join("shared project");
    fs::create_dir(&project).unwrap();
    let in_project = |path: &Path| {
        let mut cmd = Command::new(path);
        isolate(&mut cmd, &project);
        cmd.env("PATH", &target);
        cmd
    };
    run(in_project(&live).args(["init", "--codex", "--yes", "--user", "alice"]));
    run(in_project(&live).args(["task", "create", "Keep", "-d", "Preserve task data"]));
    let tasks = project.join(".trellis/tasks");
    let original_tasks = snapshot(&tasks);
    let user_file = project.join("notes.txt");
    fs::write(&user_file, "user notes").unwrap();
    let before = snapshot(&project);
    let upgrade = || {
        let mut cmd = in_project(&helper);
        cmd.args(["upgrade", "--bin-dir"]).arg(&target);
        cmd
    };
    assert!(run(upgrade()
        .arg("--package")
        .arg(&folder)
        .args(["--key", public, "--yes"]))
    .contains(&pin));
    assert!(fs::read(&live).unwrap() == bytes);
    let version = env!("CARGO_PKG_VERSION");
    assert_eq!(
        run(in_project(&live).arg("--version")),
        format!("trellis {version}")
    );
    assert_eq!(snapshot(&project), before);
    fs::copy(&exe, &helper).unwrap();
    run(upgrade().args(["--rollback", &pin, "--yes"]));
    assert!(fs::read(&live).unwrap() == previous);
    assert_eq!(snapshot(&project), before);
    run(in_project(&exe).args(["update", "--dry-run"]));
    assert_eq!(snapshot(&project), before);
    run(in_project(&exe).args(["update", "--no-backup"]));
    assert_eq!(
        fs::read_to_string(project.join(".trellis/.version")).unwrap(),
        version
    );
    assert_eq!(snapshot(&tasks), original_tasks);
    assert_eq!(fs::read_to_string(user_file).unwrap(), "user notes");
    assert_eq!(run(in_project(&exe).args(["developer", "get"])), "alice");
    assert!(run(in_project(&exe).arg("update")).contains("No changes needed"));
}
