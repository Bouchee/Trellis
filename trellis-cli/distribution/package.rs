//! Verify a native binary and exercise its installer before upload.
use clap::Parser;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};

#[derive(Parser)]
struct Args {
    binary: PathBuf,
    dest: PathBuf,
}

fn run(cmd: &mut Command) -> String {
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{cmd:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

fn verify(binary: &Path, data: &[u8]) -> (&'static str, &'static str) {
    match (env::consts::OS, env::consts::ARCH) {
        ("windows", "x86_64") => {
            assert!(
                data.starts_with(b"MZ") && data.len() >= 64,
                "Expected PE AMD64"
            );
            let offset = u32::from_le_bytes(data[60..64].try_into().unwrap()) as usize;
            assert_eq!(
                data.get(offset..offset + 6),
                Some(b"PE\0\0\x64\x86".as_slice()),
                "Expected PE AMD64"
            );
            ("windows-amd64", "Windows AMD64")
        }
        ("linux", "x86_64") => {
            assert!(
                data.starts_with(b"\x7fELF\x02\x01") && data.get(18..20) == Some(b"\x3e\0"),
                "Expected Linux x86-64 ELF"
            );
            let headers = run(Command::new("readelf").args(["-l", "-d"]).arg(binary));
            assert!(
                !headers.contains("INTERP") && !headers.contains("NEEDED"),
                "Linux release binary must be static"
            );
            ("linux-amd64", "Linux x86_64")
        }
        ("macos", "aarch64") => {
            assert!(
                data.starts_with(b"\xcf\xfa\xed\xfe\x0c\0\0\x01"),
                "Expected Mach-O ARM64"
            );
            run(Command::new("codesign")
                .args(["--verify", "--strict"])
                .arg(binary));
            ("macos-arm64", "Darwin arm64")
        }
        _ => panic!("Unsupported release host"),
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let Args { binary, dest } = Args::parse();
    let binary = binary.canonicalize()?;
    let data = fs::read(&binary)?;
    let (platform, host) = verify(&binary, &data);
    let (name, script) = if cfg!(windows) {
        ("trellis.exe", "install.ps1")
    } else {
        ("trellis", "install.sh")
    };
    let commit = env::var("GITHUB_SHA")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| run(Command::new("git").args(["rev-parse", "HEAD"])));
    let tmp = tempfile::tempdir()?;
    let info: Value = serde_json::from_str(&run(Command::new(&binary)
        .args(["version", "--json"])
        .current_dir(tmp.path())))?;
    let version = info["cli"].as_str().ok_or("Missing CLI version")?;
    if let Some(tag) = env::var("GITHUB_REF")
        .unwrap_or_default()
        .strip_prefix("refs/tags/")
    {
        if tag != format!("rust-v{version}") {
            return Err("Rust tag does not match the binary".into());
        }
    }
    fs::create_dir_all(dest.parent().ok_or("Invalid output directory")?)?;
    fs::create_dir(&dest)?;
    fs::copy(binary, dest.join(name))?;
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("distribution")
            .join(script),
        dest.join(script),
    )?;
    let checksum = format!("{:x}", Sha256::digest(&data));
    let mut manifest = json!({"schema":1,"version":version,"format":info["format"],"workflow":info["workflow"],"platform":platform,"commit":commit,"filename":name,"size":data.len(),"sha256":checksum});
    manifest.sort_all_objects();
    fs::write(dest.join("manifest.json"), format!("{manifest:#}\n"))?;
    let newline = if cfg!(windows) { "\r\n" } else { "\n" };
    fs::write(
        dest.join("BUILD.txt"),
        format!("{commit}{newline}{host}{newline}"),
    )?;
    let folder = tmp.path().join("user bin");
    fs::create_dir(&folder)?;
    let installed = folder.join(name);
    let state = tmp.path().join("state");
    let invoke = |args: &[&str], ok: bool| {
        let mut cmd = if cfg!(windows) {
            let mut cmd = Command::new("pwsh");
            cmd.args(["-NoProfile", "-File"]);
            cmd
        } else {
            Command::new("sh")
        };
        let mut child = cmd
            .arg(script)
            .args(args)
            .current_dir(&dest)
            .env("TRELLIS_BIN_DIR", &folder)
            .env("TRELLIS_STATE_HOME", &state)
            .spawn()
            .unwrap();
        let start = Instant::now();
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                assert_eq!(status.success(), ok, "{cmd:?}");
                break;
            }
            if start.elapsed() >= Duration::from_secs(45) {
                let _ = child.kill();
                let _ = child.wait();
                panic!("Installer timed out")
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let check = dest.join("SHA256SUMS");
    let valid = format!("{checksum}  {name}\n");
    fs::write(&check, &valid)?;
    fs::write(&installed, b"unrelated")?;
    invoke(&[], false);
    assert_eq!(fs::read(&installed)?, b"unrelated");
    fs::remove_file(&installed)?;
    fs::write(&check, format!("{:064}  {name}\n", 0))?;
    invoke(&[], false);
    assert!(!installed.try_exists()?);
    fs::write(check, valid)?;
    invoke(&[], true);
    invoke(&[], true);
    assert_eq!(fs::read(&installed)?, data);
    let project = tmp.path().join("project");
    fs::create_dir(&project)?;
    let cli = |args: &[&str]| {
        run(Command::new("trellis")
            .current_dir(&project)
            .env("TRELLIS_BIN_DIR", &folder)
            .env("TRELLIS_STATE_HOME", &state)
            .env("PATH", &folder)
            .args(args))
    };
    let out = cli(&["--version"]);
    assert_eq!(out, format!("trellis {version}"));
    assert_eq!(
        format!("{:x}", Sha256::digest(fs::read(&installed)?)),
        checksum
    );
    cli(&["init", "--codex", "--yes", "--user", "fixture"]);
    assert!(!project.join(".trellis/scripts").try_exists()?);
    assert_eq!(
        fs::read_to_string(project.join(".trellis/.version"))?,
        version
    );
    assert_eq!(
        fs::read_to_string(project.join(".trellis/.workflow-version"))?,
        info["workflow"]
    );
    invoke(
        &[if cfg!(windows) {
            "-Uninstall"
        } else {
            "uninstall"
        }],
        true,
    );
    assert!(!installed.try_exists()?);
    println!("PASS {out} {checksum} {name}");
    Ok(())
}
