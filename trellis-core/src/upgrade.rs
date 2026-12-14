//! Offline upgrades. The trust anchor comes from the operator, never from the package.
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
pub mod installer;

use crate::project::checked;
use ed25519_dalek::{Signature, VerifyingKey};
use semver::Version;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{fs, io::Write, path::Path};
use tempfile::NamedTempFile;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const RECEIPT: &str = ".trellis-sha256";
const BIN: &str = if cfg!(windows) {
    "trellis.exe"
} else {
    "trellis"
};

fn hex<const N: usize>(s: &str) -> Result<[u8; N]> {
    let mut bytes = [0; N];
    if s.len() != N * 2 || !s.is_ascii() {
        return Err("Invalid hex length".into());
    }
    for (i, v) in bytes.iter_mut().enumerate() {
        *v = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16)?;
    }
    Ok(bytes)
}
fn digest(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}
fn read(dir: &Path, name: &str, max: u64) -> Result<Vec<u8>> {
    let file = checked(dir, name)?;
    let m = fs::symlink_metadata(&file)?;
    if !m.is_file() || m.len() > max {
        return Err(format!("Invalid file: {name}").into());
    }
    Ok(fs::read(file)?)
}
fn install_bytes(dir: &Path, name: &str) -> Result<Vec<u8>> {
    read(dir, name, 128 * 1024 * 1024)
}
fn architecture(bytes: &[u8], platform: &str) -> bool {
    match platform {
        "linux-amd64" => {
            bytes.len() >= 64
                && bytes.starts_with(b"\x7fELF\x02\x01\x01")
                && matches!(&bytes[16..20], [2 | 3, 0, 62, 0])
        }
        "macos-arm64" => bytes.starts_with(&[0xcf, 0xfa, 0xed, 0xfe, 12, 0, 0, 1]),
        "windows-amd64" if bytes.starts_with(b"MZ") && bytes.len() >= 64 => {
            let pos = u32::from_le_bytes(bytes[60..64].try_into().unwrap()) as usize;
            bytes
                .get(pos..)
                .is_some_and(|s| s.starts_with(b"PE\0\0\x64\x86"))
        }
        _ => false,
    }
}
fn candidate(package: &Path, key: &str, platform: &str) -> Result<(Version, Vec<u8>)> {
    let manifest = read(package, "manifest.json", 65536)?;
    let signature = read(package, "manifest.sig", 256)?;
    let sig = Signature::from_bytes(&hex(std::str::from_utf8(&signature)?.trim())?);
    VerifyingKey::from_bytes(&hex(key)?)?
        .verify_strict(&manifest, &sig)
        .map_err(|_| "Invalid manifest signature")?;
    let data: Value = serde_json::from_slice(&manifest)?;
    let name = if platform == "windows-amd64" {
        "trellis.exe"
    } else {
        "trellis"
    };
    if data["schema"] != 1 || data["filename"] != name || data["platform"] != platform {
        return Err("Unsupported schema, executable or platform".into());
    }
    let version = Version::parse(data["version"].as_str().ok_or("Missing version")?)?;
    let bytes = install_bytes(package, name)?;
    if data["size"] != bytes.len()
        || data["sha256"] != digest(&bytes)
        || !architecture(&bytes, platform)
    {
        return Err("Invalid package size, SHA-256 or executable architecture".into());
    }
    Ok((version, bytes))
}
fn stage(dir: &Path, bytes: &[u8], original: &Path) -> Result<NamedTempFile> {
    let mut f = tempfile::Builder::new()
        .suffix(if cfg!(windows) { ".exe" } else { "" })
        .tempfile_in(dir)?;
    f.write_all(bytes)?;
    f.as_file()
        .set_permissions(fs::metadata(original)?.permissions())?;
    f.as_file().sync_all()?;
    if fs::read(f.path())? != bytes {
        return Err("Staging verification failed".into());
    }
    Ok(f)
}

fn replace(dir: &Path, current: &[u8], next: &[u8], expected: Option<Version>) -> Result<String> {
    let _lock = tempfile::Builder::new()
        .prefix(".trellis-upgrade.lock")
        .rand_bytes(0)
        .tempfile_in(dir)?;
    let bin = checked(dir, BIN)?;
    let receipt = checked(dir, RECEIPT)?;
    let old = digest(current);
    let backup = format!(".trellis-previous-{old}");
    let dst = checked(dir, &backup)?;
    let staged = stage(dir, next, &bin)?.into_temp_path();
    #[cfg(target_os = "macos")]
    if !std::process::Command::new("/usr/bin/codesign")
        .args(["--verify", "--strict"])
        .arg(&staged)
        .status()?
        .success()
    {
        return Err("macOS code signature verification failed".into());
    }
    if let Some(v) = expected {
        let out = std::process::Command::new(&staged)
            .arg("--version")
            .current_dir(dir)
            .output()?;
        if !out.status.success()
            || std::str::from_utf8(&out.stdout)?.trim() != format!("trellis {v}")
            || fs::read(&staged)? != next
        {
            return Err("Signed version does not match executable".into());
        }
    }
    let new_receipt = stage(dir, digest(next).as_bytes(), &receipt)?;
    let original = stage(dir, current, &bin)?;
    if dst.try_exists()? {
        if install_bytes(dir, &backup)? != current {
            return Err("Rollback copy collision".into());
        }
    } else {
        stage(dir, current, &bin)?.persist_noclobber(&dst)?;
    }
    if install_bytes(dir, BIN)? != current
        || !std::str::from_utf8(&read(dir, RECEIPT, 128)?)?
            .trim()
            .eq_ignore_ascii_case(&old)
    {
        return Err("Installation changed during upgrade".into());
    }
    staged.persist(&bin).map_err(|e|format!("Cannot replace executable. Close running instances or run a trusted copy from another directory: {e}"))?;
    if let Err(e) = new_receipt.persist(&receipt) {
        original.persist(&bin).map_err(|err| {
            format!(
                "Receipt and restoration failed: {err}. Original: {}",
                dst.display()
            )
        })?;
        return Err(e.into());
    }
    Ok(format!(
        "Installed {}. Rollback SHA256: {old}",
        digest(next)
    ))
}

fn platform() -> Result<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Ok("windows-amd64"),
        ("linux", "x86_64") => Ok("linux-amd64"),
        ("macos", "aarch64") => Ok("macos-arm64"),
        _ => Err(
            "Installation and upgrade support macOS ARM64, Linux AMD64 and Windows AMD64 only"
                .into(),
        ),
    }
}

pub fn upgrade(
    package: Option<&Path>,
    key: Option<&str>,
    rollback: Option<&str>,
    bin_dir: Option<&Path>,
    apply: bool,
) -> Result<String> {
    let platform = platform()?;
    let running = std::env::current_exe()?;
    let dir = bin_dir
        .unwrap_or(running.parent().ok_or("No executable directory")?)
        .canonicalize()?;
    if dir.ancestors().any(|p| p.join(".trellis").exists()) {
        return Err("Refusing to update a program inside a workspace".into());
    }
    let current = install_bytes(&dir, BIN)?;
    if current != fs::read(&running)?
        || !std::str::from_utf8(&read(&dir, RECEIPT, 128)?)?
            .trim()
            .eq_ignore_ascii_case(&digest(&current))
    {
        return Err("Run the installed Trellis binary or an identical trusted copy".into());
    }
    let (next, expected) = match (package, key, rollback) {
        (Some(p), Some(k), None) => {
            let (v, b) = candidate(p, k, platform)?;
            let installed = Version::parse(env!("CARGO_PKG_VERSION"))?;
            if !apply {
                return Ok(format!(
                    "Installed {installed}, verified package {v}, newer: {}",
                    v.cmp_precedence(&installed).is_gt()
                ));
            }
            if !v.cmp_precedence(&installed).is_gt() {
                return Err("Upgrade requires a newer version".into());
            }
            (b, Some(v))
        }
        (None, None, Some(pin)) => {
            hex::<32>(pin)?;
            let b = install_bytes(&dir, &format!(".trellis-previous-{pin}"))?;
            if digest(&b) != pin || !architecture(&b, platform) {
                return Err("Invalid rollback copy".into());
            }
            if !apply {
                return Ok(format!("Verified rollback copy {pin}"));
            }
            (b, None)
        }
        _ => return Err("Supply --package DIR --key TRUSTED_HEX or --rollback SHA256".into()),
    };
    replace(&dir, &current, &next, expected)
}

#[test]
fn linux_requires_a_complete_x86_64_elf_header() {
    let mut header = [0; 64];
    header[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
    header[16] = 3;
    header[18] = 62;
    assert!(architecture(&header, "linux-amd64"));
    assert!(!architecture(&header[..63], "linux-amd64"));
    header[18] = 183;
    assert!(!architecture(&header, "linux-amd64"));
}
