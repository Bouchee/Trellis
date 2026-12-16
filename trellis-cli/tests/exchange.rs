//! Move a synthetic workspace between native runners without sharing device state.
mod common;
use base64::{engine::general_purpose::STANDARD, Engine};
use common::{cli, run, BIN};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    env, fs,
    io::{Cursor, Write},
    path::Path,
};
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

fn shared(root: &Path) -> BTreeMap<String, Vec<u8>> {
    common::snapshot(root)
        .into_iter()
        .filter_map(|(path, (_, bytes))| {
            if path.iter().any(|item| {
                [".runtime", ".developer", ".current-task"]
                    .iter()
                    .any(|key| item == *key)
            }) {
                return None;
            }
            Some((path.to_str().unwrap().replace('\\', "/"), bytes?))
        })
        .collect()
}

fn invoke(root: &Path, device: &str, args: &[&str]) -> String {
    let mut cmd = cli(root);
    for (k, _) in env::vars_os() {
        if k.to_string_lossy().starts_with("PART") {
            cmd.env_remove(k);
        }
    }
    run(cmd
        .env("TRELLIS_CONTEXT_ID", format!("fixture_{device}"))
        .env("PATH", Path::new(BIN).parent().unwrap())
        .args(args))
}

fn produce() -> String {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("shared fixture");
    fs::create_dir(&root).unwrap();
    let call = |args: &[&str]| invoke(&root, "linux", args);
    call(&["init", "--yes", "--user", "origin", "--codex"]);
    let task = call(&[
        "task",
        "create",
        "Runner handoff",
        "-d",
        "Fixture",
        "--no-start",
    ]);
    for role in ["implement", "check"] {
        call(&[
            "task",
            "add-context",
            &task,
            role,
            ".trellis/workflow.md",
            "fixture",
        ]);
    }
    call(&["task", "start", &task]);
    call(&["session", "add", "--title", "Linux origin", "--no-commit"]);
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (path, bytes) in shared(&root) {
        zip.start_file(
            path,
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated),
        )
        .unwrap();
        zip.write_all(&bytes).unwrap();
    }
    let data = zip.finish().unwrap().into_inner();
    let encoded = STANDARD.encode(&data);
    assert!(encoded.len() < 240000);
    println!(
        "Fixture bytes {} {:x}",
        encoded.len(),
        Sha256::digest(&data)
    );
    encoded
}

fn receive(encoded: &str) {
    let data = STANDARD.decode(encoded).unwrap();
    println!("Receiving {:x}", Sha256::digest(&data));
    let mut zip = ZipArchive::new(Cursor::new(data)).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("shared fixture");
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).unwrap();
        assert!(!entry.name().contains(':') && !entry.is_symlink());
        let path = root.join(entry.enclosed_name().expect("invalid archive path"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::io::copy(&mut entry, &mut fs::File::create_new(path).unwrap()).unwrap();
    }
    let initial = shared(&root);
    assert!(!root.join(".trellis/.developer").exists());
    let device = match env::consts::OS {
        "macos" => "darwin",
        "windows" => "win32",
        other => other,
    };
    let call = |args: &[&str]| invoke(&root, device, args);
    call(&["developer", "init", device]);
    let tasks: Vec<_> = fs::read_dir(root.join(".trellis/tasks"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with("-runner-handoff"))
        .collect();
    assert_eq!(tasks.len(), 1);
    let task = format!(".trellis/tasks/{}", tasks[0]);
    call(&["task", "bind", &task]);
    assert_eq!(call(&["task", "current"]), task);
    assert!(call(&["task", "list-context", &task]).contains("workflow.md"));
    assert!(call(&["mem", "search", "Linux origin"]).contains("Linux origin"));
    let title = format!("Resumed {device}");
    call(&["session", "add", "--title", &title, "--no-commit"]);
    assert!(call(&["mem", "search", "Resumed"]).contains(&title));
    assert!(call(&["update"]).contains("No changes needed."));
    let after = shared(&root);
    for (path, bytes) in initial {
        if !path.starts_with(".trellis/workspace/") {
            assert!(after[&path] == bytes, "{path} changed");
        }
    }
}

#[test]
fn local_round_trip() {
    receive(&produce());
}

#[test]
#[ignore = "requires GITHUB_OUTPUT for the producing runner"]
fn export_workspace() {
    let encoded = produce();
    let mut file = fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(env::var_os("GITHUB_OUTPUT").unwrap())
        .unwrap();
    for i in 0..8 {
        let part = &encoded[(i * 30000).min(encoded.len())..((i + 1) * 30000).min(encoded.len())];
        writeln!(file, "part{i}={part}").unwrap();
    }
}
#[test]
#[ignore = "requires PART0 to PART7 from another runner"]
fn import_workspace() {
    let encoded: String = (0..8)
        .map(|i| env::var(format!("PART{i}")).unwrap())
        .collect();
    receive(&encoded);
}
