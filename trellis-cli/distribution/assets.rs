use flate2::{write::GzEncoder, Compression};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{Cursor, Write},
    path::Path,
    process::{Command, Stdio},
};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub type Files = BTreeMap<String, Vec<u8>>;
pub const TARGETS: [(&str, &str, &str); 3] = [
    ("windows-amd64", "trellis.exe", "install.ps1"),
    ("macos-arm64", "trellis", "install.sh"),
    ("linux-amd64", "trellis", "install.sh"),
];
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const HERE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/distribution");

pub fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub fn checked_files(
    dir: &Path,
    (platform, exe, installer): (&str, &str, &str),
    commit: &str,
) -> Result<Files> {
    let mut files = Files::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| "Invalid filename")?;
        if !entry.file_type()?.is_file()
            || ![exe, installer, "manifest.json", "SHA256SUMS", "BUILD.txt"]
                .contains(&name.as_str())
        {
            return Err("Unexpected package contents".into());
        }
        files.insert(name, fs::read(entry.path())?);
    }
    if files.len() != 5 {
        return Err("Incomplete package".into());
    }
    let meta: Value =
        serde_json::from_str(include_str!("../../trellis-core/assets/versions.json"))?;
    let hash = digest(&files[exe]);
    let mut expected = json!({"schema":1,"version":VERSION,"platform":platform,"filename":exe,
        "commit":commit,"size":files[exe].len(),"sha256":hash,"format":meta["format"],"workflow":meta["workflow"]});
    if serde_json::from_slice::<Value>(&files["manifest.json"])? != expected {
        return Err("Package does not match the release".into());
    }
    if files["SHA256SUMS"] != format!("{hash}  {exe}\n").as_bytes() {
        return Err("Invalid checksum file".into());
    }
    if std::str::from_utf8(&files[installer])?.replace("\r\n", "\n")
        != fs::read_to_string(Path::new(HERE).join(installer))?.replace("\r\n", "\n")
    {
        return Err("Installer differs from release source".into());
    }
    if std::str::from_utf8(&files["BUILD.txt"])?.lines().next() != Some(commit) {
        return Err("Unexpected build commit".into());
    }
    files.remove("manifest.json");
    expected["files"] = json!(files
        .iter()
        .map(|(name, data)| (name, digest(data)))
        .collect::<BTreeMap<_, _>>());
    expected.sort_all_objects();
    files.insert(
        "manifest.json".into(),
        format!("{expected:#}\n").into_bytes(),
    );
    Ok(files)
}

pub fn signature(signer: &mut Command, data: &[u8]) -> Result<Vec<u8>> {
    let mut child = signer
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let sent = child.stdin.take().unwrap().write_all(data);
    let out = child.wait_with_output()?;
    sent?;
    if !out.status.success() || out.stdout.len() != 128 || !lower_hex(&out.stdout) {
        return Err("Release signature failed".into());
    }
    Ok(out.stdout)
}

fn lower_hex(data: &[u8]) -> bool {
    data.iter()
        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
}

pub fn check_identity(signer: &mut Command, commit: &str) -> Result<()> {
    if !signer
        .env_remove("TRELLIS_RELEASE_PRIVATE_KEY")
        .arg("--check-release-key")
        .status()?
        .success()
    {
        return Err("Release public key missing or inconsistent with installer".into());
    }
    let head = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(HERE)
        .env_remove("TRELLIS_RELEASE_PRIVATE_KEY")
        .output()?;
    if !head.status.success() || std::str::from_utf8(&head.stdout)?.trim() != commit {
        return Err("Checked-out commit differs from the release commit".into());
    }
    check_checkout(Path::new(HERE), commit)
}

pub fn check_checkout(dir: &Path, commit: &str) -> Result<()> {
    let git = |args: &[&str]| {
        Command::new("git")
            .current_dir(dir)
            .env_remove("TRELLIS_RELEASE_PRIVATE_KEY")
            .args(args)
            .output()
    };
    let tag = git(&[
        "rev-parse",
        "--verify",
        &format!("refs/tags/rust-v{VERSION}^{{commit}}"),
    ])?;
    if !tag.status.success() || std::str::from_utf8(&tag.stdout)?.trim() != commit {
        return Err("Missing release tag or tag points to a different commit".into());
    }
    let status = git(&["status", "--porcelain", "--untracked-files=all"])?;
    if !status.status.success() || !status.stdout.is_empty() {
        return Err("Release requires a clean working tree".into());
    }
    Ok(())
}

fn pack(
    (platform, exe, installer): (&str, &str, &str),
    files: Files,
) -> Result<(&'static str, Vec<u8>)> {
    let mode = |name: &str| {
        if name == exe || name == installer {
            0o755
        } else {
            0o644
        }
    };
    if platform == "linux-amd64" {
        let mut archive = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::default()));
        for (name, data) in files {
            let mut entry = tar::Header::new_ustar();
            entry.set_size(data.len() as u64);
            entry.set_mode(mode(&name));
            archive.append_data(&mut entry, name, data.as_slice())?;
        }
        Ok(("tar.gz", archive.into_inner()?.finish()?))
    } else {
        let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data) in files {
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated)
                .unix_permissions(mode(&name));
            archive.start_file(name, options)?;
            archive.write_all(&data)?;
        }
        Ok(("zip", archive.finish()?.into_inner()))
    }
}

pub fn assemble(
    source: &Path,
    output: &Path,
    tag: &str,
    commit: &str,
    signer: &mut Command,
) -> Result<()> {
    let version = semver::Version::parse(VERSION)?;
    let rc = version.pre.strip_prefix("rc.").is_some_and(|n| {
        !n.is_empty() && !n.starts_with('0') && n.bytes().all(|b| b.is_ascii_digit())
    });
    if tag != format!("rust-v{VERSION}")
        || !version.build.is_empty()
        || !(version.pre.is_empty() || rc)
    {
        return Err("Expected matching release tag".into());
    }
    if commit.len() != 40 || !lower_hex(commit.as_bytes()) {
        return Err("Invalid source commit".into());
    }
    if fs::read_to_string(Path::new(HERE).join(format!("notes/{tag}.md")))?
        .trim()
        .is_empty()
    {
        return Err("Missing release notes".into());
    }
    let mut assets = Files::new();
    let packages = TARGETS
        .into_iter()
        .map(|target| {
            let dir = source.join(format!("trellis-{}", target.0));
            checked_files(&dir, target, commit).map(|files| (target, files))
        })
        .collect::<Result<Vec<_>>>()?;
    for (target, mut files) in packages {
        files.insert(
            "manifest.sig".into(),
            signature(signer, &files["manifest.json"])?,
        );
        let (ext, data) = pack(target, files)?;
        assets.insert(format!("trellis-{VERSION}-{}.{ext}", target.0), data);
    }
    let sums = assets
        .iter()
        .map(|(name, data)| format!("{}  {name}\n", digest(data)))
        .collect::<String>()
        .into_bytes();
    assets.insert("SHA256SUMS.sig".into(), signature(signer, &sums)?);
    assets.insert("SHA256SUMS".into(), sums);
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::create_dir(output)?;
    for (name, data) in assets {
        let path = output.join(name);
        fs::write(&path, &data)?;
        if fs::read(&path)? != data {
            return Err("Written release asset differs from signed content".into());
        }
    }
    Ok(())
}
