#![allow(dead_code)] // Each integration test compiles its own subset of these helpers.

use std::{env, path::Path, process::Command};

pub const BIN: &str = match option_env!("TRELLIS_TEST_BIN") {
    Some(path) => path,
    None => env!("CARGO_BIN_EXE_trellis-rs"),
};

pub fn cli(root: &Path) -> Command {
    let mut cmd = Command::new(BIN);
    isolate(&mut cmd, root);
    cmd
}

pub fn isolate(cmd: &mut Command, root: &Path) {
    for (k, _) in env::vars_os() {
        let key = k.to_string_lossy();
        if key.starts_with("GIT_") || key.starts_with("TRELLIS_") {
            cmd.env_remove(k);
        }
    }
    cmd.stdin(std::process::Stdio::null())
        .current_dir(root)
        .env("TRELLIS_CONTEXT_ID", "codex_test")
        .env(
            "TRELLIS_STATE_HOME",
            root.parent().unwrap().join("device-state"),
        )
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        );
}

// File-backed capture avoids blocking on full pipes while polling the child.
pub fn output(cmd: &mut Command, seconds: u64, tty: bool) -> std::process::Output {
    use std::io::{Read, Seek};
    use std::time::{Duration, Instant};
    let mut stdout = tempfile::tempfile().unwrap();
    let mut stderr = tempfile::tempfile().unwrap();
    cmd.stdout(stdout.try_clone().unwrap());
    if !tty {
        cmd.stderr(stderr.try_clone().unwrap());
    }
    let mut child = cmd
        .spawn()
        .unwrap_or_else(|e| panic!("{}: {e}", cmd.get_program().to_string_lossy()));
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if start.elapsed() >= Duration::from_secs(seconds) {
            let _ = child.kill();
            let _ = child.wait();
            panic!(
                "{} timed out after {seconds}s",
                cmd.get_program().to_string_lossy()
            );
        }
        std::thread::sleep(Duration::from_millis(3));
    };
    let mut out = std::process::Output {
        status,
        stdout: Vec::new(),
        stderr: Vec::new(),
    };
    stdout.rewind().unwrap();
    stdout.read_to_end(&mut out.stdout).unwrap();
    stderr.rewind().unwrap();
    stderr.read_to_end(&mut out.stderr).unwrap();
    out
}

pub fn run(cmd: &mut Command) -> String {
    let out = output(cmd, 30, false);
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

pub fn fail(cmd: &mut Command) -> String {
    let out = output(cmd, 30, false);
    assert!(!out.status.success(), "{out:?}");
    String::from_utf8(out.stderr).unwrap().trim().to_owned()
}

pub type Snapshot = std::collections::BTreeMap<std::path::PathBuf, (u32, Option<Vec<u8>>)>;

pub fn snapshot(root: &Path) -> Snapshot {
    fn visit(root: &Path, dir: &Path, tree: &mut Snapshot) {
        for item in std::fs::read_dir(dir).unwrap() {
            let p = item.unwrap().path();
            let meta = p.symlink_metadata().unwrap();
            #[cfg(unix)]
            let mode = std::os::unix::fs::MetadataExt::mode(&meta);
            #[cfg(not(unix))]
            let mode = u32::from(meta.permissions().readonly());
            let content = meta.is_file().then(|| std::fs::read(&p).unwrap());
            tree.insert(p.strip_prefix(root).unwrap().to_owned(), (mode, content));
            if meta.is_dir() {
                visit(root, &p, tree);
            }
        }
    }
    let mut tree = Snapshot::new();
    visit(root, root, &mut tree);
    tree
}

pub mod legacy;
