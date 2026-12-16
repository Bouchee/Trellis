//! Exercise a real older CLI and the existing signer with disposable keys.
mod common;
use common::{fail, run, BIN};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{env, fs, path::Path, process::Command};

fn copy_tree(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for item in fs::read_dir(src).unwrap() {
        let item = item.unwrap();
        let path = dst.join(item.file_name());
        if item.file_type().unwrap().is_dir() {
            if item.file_name() != "target" && item.file_name() != "__pycache__" {
                copy_tree(&item.path(), &path);
            }
        } else if item.file_type().unwrap().is_file() {
            fs::copy(item.path(), path).unwrap();
        }
    }
}

fn sign(package: &Path, signer: &Path, metadata: &Value) -> String {
    let manifest = package.join("manifest.json");
    fs::write(&manifest, serde_json::to_vec(metadata).unwrap()).unwrap();
    let [secret, public]: [String; 2] =
        serde_json::from_str(&run(Command::new(signer).arg("--test-key"))).unwrap();
    let signature = run(Command::new(signer)
        .env("TRELLIS_RELEASE_PRIVATE_KEY", secret)
        .env("TRELLIS_RELEASE_PUBLIC_KEY", &public)
        .stdin(fs::File::open(manifest).unwrap()));
    fs::write(package.join("manifest.sig"), signature).unwrap();
    public
}

#[test]
fn signed_upgrade_and_rollback() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path();
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let src = base.join("source");
    let version = env!("CARGO_PKG_VERSION");
    let suffix = env::consts::EXE_SUFFIX;
    let name = format!("trellis{suffix}");
    let installed = base.join("installed bin");
    let package = base.join("package");
    fs::create_dir(&installed).unwrap();
    fs::create_dir(&package).unwrap();
    for dir in ["trellis-cli", "trellis-core"] {
        copy_tree(&repo.join(dir), &src.join(dir));
    }
    let manifest = fs::read_to_string(repo.join("Cargo.toml")).unwrap();
    fs::write(
        src.join("Cargo.toml"),
        manifest.replacen(
            &format!("version = \"{version}\""),
            "version = \"0.0.1\"",
            1,
        ),
    )
    .unwrap();
    let mut lock = fs::read_to_string(repo.join("Cargo.lock"))
        .unwrap()
        .replace("\r\n", "\n");
    for krate in ["trellis-core", "trellis-rs"] {
        let prefix = format!("name = \"{krate}\"\nversion = ");
        lock = lock.replace(
            &format!("{prefix}\"{version}\""),
            &format!("{prefix}\"0.0.1\""),
        );
    }
    fs::write(src.join("Cargo.lock"), lock).unwrap();
    let build = common::output(
        Command::new(env!("CARGO")).current_dir(&src).args([
            "build",
            "--offline",
            "--locked",
            "--workspace",
            "--bin",
            "trellis-rs",
            "--example",
            "sign",
            "--target-dir",
            "target",
        ]),
        480,
        false,
    );
    assert!(build.status.success(), "{build:?}");
    let debug = src.join("target/debug");
    let old = debug.join(format!("trellis-rs{suffix}"));
    let signer = debug.join("examples").join(format!("sign{suffix}"));
    assert_eq!(run(Command::new(&old).arg("--version")), "trellis 0.0.1");
    let target = installed.join(&name);
    let receipt = installed.join(".trellis-sha256");
    let helper = base.join(&name);
    let old_bytes = fs::read(&old).unwrap();
    let payload = package.join(&name);
    fs::copy(BIN, &payload).unwrap();
    let current = fs::read(&payload).unwrap();
    let pin = format!("{:x}", Sha256::digest(&old_bytes));
    fs::copy(&old, &target).unwrap();
    fs::copy(&old, &helper).unwrap();
    fs::write(&receipt, &pin).unwrap();
    let host = match (env::consts::OS, env::consts::ARCH) {
        ("windows", "x86_64") => "windows-amd64",
        ("linux", "x86_64") => "linux-amd64",
        ("macos", "aarch64") => "macos-arm64",
        other => panic!("unsupported release target {other:?}"),
    };
    let mut meta = json!({"schema":1,"version":version,"platform":host,"filename":name,
        "size":current.len(),"sha256":format!("{:x}",Sha256::digest(&current))});
    let command = || {
        let mut c = Command::new(&helper);
        c.current_dir(base)
            .args(["upgrade", "--bin-dir"])
            .arg(&installed);
        c
    };
    let update = |key: &str| {
        let mut c = command();
        c.arg("--package").arg(&package).args(["--key", key]);
        c
    };
    let key = sign(&package, &signer, &meta);
    assert!(run(&mut update(&key)).contains("newer: true"));
    fail(update(&"00".repeat(32)).arg("--yes"));
    fail(command().args(["--package", "missing", "--key", &key]));
    fs::write(&payload, b"damaged").unwrap();
    fail(update(&key).arg("--yes"));
    fs::write(&payload, &current).unwrap();
    meta["version"] = json!("999.0.0");
    fail(update(&sign(&package, &signer, &meta)).arg("--yes"));
    meta["version"] = json!(version);
    let key = sign(&package, &signer, &meta);
    let lock = installed.join(".trellis-upgrade.lock");
    fs::write(&lock, []).unwrap();
    fail(update(&key).arg("--yes"));
    fs::remove_file(lock).unwrap();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let _open = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&target)
            .unwrap();
        fail(update(&key).arg("--yes"));
    }
    assert_eq!(fs::read_to_string(&receipt).unwrap(), pin);
    assert!(fs::read(&target).unwrap() == old_bytes);
    assert!(run(update(&key).arg("--yes")).contains(&pin));
    assert!(fs::read(&target).unwrap() == current);
    assert_eq!(fs::read_to_string(&receipt).unwrap(), meta["sha256"]);
    fs::copy(&payload, &helper).unwrap();
    fail(update(&key).arg("--yes"));
    assert!(run(command().args(["--rollback", &pin])).contains(&pin));
    let backup = installed.join(format!(".trellis-previous-{pin}"));
    fs::write(&backup, b"damage").unwrap();
    fail(command().args(["--rollback", &pin, "--yes"]));
    fs::copy(&old, &backup).unwrap();
    run(command().args(["--rollback", &pin, "--yes"]));
    assert!(fs::read(target).unwrap() == old_bytes);
    assert_eq!(fs::read_to_string(receipt).unwrap(), pin);
}
