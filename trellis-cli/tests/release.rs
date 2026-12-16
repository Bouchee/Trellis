//! Exercise the native release package with disposable credentials only.
#[path = "../distribution/assets.rs"]
mod assets;
mod common;
#[path = "release/install.rs"]
mod install;
use assets::*;
use common::{fail, isolate, run};
use serde_json::{json, Value};
use std::{env, fs, io::Read, path::Path, process::Command};

fn unpack(path: &Path, exe: &str, installer: &str) -> Files {
    let mut files = Files::new();
    let mut read = |name: String, mode: u32, reader: &mut dyn Read| {
        assert_eq!(
            mode & 0o777,
            if name == exe || name == installer {
                0o755
            } else {
                0o644
            }
        );
        let mut data = vec![];
        reader.read_to_end(&mut data).unwrap();
        assert!(files.insert(name, data).is_none());
    };
    let file = fs::File::open(path).unwrap();
    if path.extension().unwrap() == "zip" {
        let mut zip = zip::ZipArchive::new(file).unwrap();
        for i in 0..zip.len() {
            let mut item = zip.by_index(i).unwrap();
            read(item.name().into(), item.unix_mode().unwrap(), &mut item);
        }
    } else {
        let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(file));
        for entry in tar.entries().unwrap() {
            let mut item = entry.unwrap();
            read(
                item.path().unwrap().to_str().unwrap().into(),
                item.header().mode().unwrap(),
                &mut item,
            );
        }
    }
    files
}

#[test]
#[ignore = "requires TRELLIS_PACKAGE, TRELLIS_PREVIOUS_BIN and prebuilt sign and release examples"]
fn signed_release() -> Result<()> {
    let source =
        Path::new(&env::var_os("TRELLIS_PACKAGE").expect("Set TRELLIS_PACKAGE")).canonicalize()?;
    let manifest: Value = serde_json::from_slice(&fs::read(source.join("manifest.json"))?)?;
    let commit = manifest["commit"].as_str().unwrap();
    let platform = manifest["platform"].as_str().unwrap();
    let tag = format!("rust-v{VERSION}");
    let tmp = tempfile::tempdir()?;
    let base = tmp.path().canonicalize()?;
    let output = base.join("assets");
    let examples = Path::new(env!("CARGO_BIN_EXE_trellis-rs"))
        .parent()
        .unwrap()
        .join("examples");
    let example =
        |name: &str| Command::new(examples.join(format!("{name}{}", env::consts::EXE_SUFFIX)));
    let signer = || {
        let mut cmd = example("sign");
        cmd.env_remove("TRELLIS_RELEASE_PRIVATE_KEY")
            .env_remove("TRELLIS_RELEASE_PUBLIC_KEY");
        cmd
    };
    let [secret, public]: [String; 2] = serde_json::from_str(&run(signer().arg("--test-key")))?;
    assert!(signature(&mut signer(), b"missing").is_err());
    let mut key = signer();
    key.env("TRELLIS_RELEASE_PRIVATE_KEY", secret)
        .env("TRELLIS_RELEASE_PUBLIC_KEY", &public);
    assert!(signature(
        key.env("TRELLIS_RELEASE_PUBLIC_KEY", "00".repeat(32)),
        b"wrong"
    )
    .is_err());
    key.env("TRELLIS_RELEASE_PUBLIC_KEY", &public);
    assert!(
        check_identity(signer().env("TRELLIS_RELEASE_PUBLIC_KEY", &public), commit)
            .unwrap_err()
            .to_string()
            .contains("Release public key")
    );
    assert!(fail(
        example("release")
            .arg(&base)
            .arg(&output)
            .arg(&tag)
            .arg(commit)
            .env_remove("TRELLIS_RELEASE_PRIVATE_KEY")
            .env("TRELLIS_RELEASE_PUBLIC_KEY", &public)
    )
    .contains("Release public key missing or inconsistent"));
    assert!(!output.exists());
    // Test the release executable's checkout gate without a real key or checkout.
    let repo = tmp.path().join("fixture.git");
    run(Command::new("git")
        .args(["init", "--bare", "-q"])
        .arg(&repo));
    fs::write(repo.join("HEAD"), format!("{commit}\n"))?;
    for (candidate, error) in [
        ("0".repeat(40), "Checked-out commit differs"),
        (commit.to_owned(), "Missing release tag"),
    ] {
        assert!(fail(
            example("release")
                .arg(&base)
                .arg(&output)
                .arg("wrong-tag")
                .arg(candidate)
                .env("GIT_DIR", &repo)
                .env_remove("TRELLIS_RELEASE_PRIVATE_KEY")
                .env(
                    "TRELLIS_RELEASE_PUBLIC_KEY",
                    trellis_core::upgrade::installer::RELEASE_KEY
                )
        )
        .contains(error));
        assert!(!output.exists());
    }
    assert!(TARGETS.iter().any(|t| t.0 == platform));
    for (p, name, installer) in TARGETS {
        let dir = base.join(format!("trellis-{p}"));
        fs::create_dir(&dir)?;
        if p == platform {
            for file in fs::read_dir(&source)? {
                let file = file?;
                fs::copy(file.path(), dir.join(file.file_name()))?;
            }
        } else {
            let hash = digest(b"fixture");
            let mut fake = manifest.clone();
            fake["platform"] = json!(p);
            fake["filename"] = json!(name);
            fake["size"] = json!(7);
            fake["sha256"] = json!(hash);
            fs::write(dir.join(name), b"fixture")?;
            fs::copy(Path::new(HERE).join(installer), dir.join(installer))?;
            fs::write(dir.join("manifest.json"), serde_json::to_vec(&fake)?)?;
            fs::write(dir.join("SHA256SUMS"), format!("{hash}  {name}\n"))?;
            fs::write(dir.join("BUILD.txt"), commit)?;
        }
    }
    for (bad_tag, bad_commit) in [
        (format!("{tag}-wrong"), commit.to_owned()),
        (tag.clone(), "f".repeat(40)),
    ] {
        assert!(assemble(&base, &output, &bad_tag, &bad_commit, &mut key).is_err());
        assert!(!output.exists());
    }
    assemble(&base, &output, &tag, commit, &mut key)?;
    let sums = fs::read(output.join("SHA256SUMS"))?;
    assert_eq!(
        signature(&mut key, &sums)?,
        fs::read(output.join("SHA256SUMS.sig"))?
    );
    assert_eq!(fs::read_dir(&output)?.count(), 5);
    let mut expected_sums = vec![];
    for target @ (p, name, installer) in TARGETS {
        let dir = base.join(format!("trellis-{p}"));
        let ext = if p == "linux-amd64" { "tar.gz" } else { "zip" };
        let filename = format!("trellis-{VERSION}-{p}.{ext}");
        let path = output.join(&filename);
        expected_sums.push((filename, digest(&fs::read(&path)?)));
        let mut files = checked_files(&dir, target, commit)?;
        files.insert(
            "manifest.sig".into(),
            signature(&mut key, &files["manifest.json"])?,
        );
        let unpacked = unpack(&path, name, installer);
        assert!(unpacked == files, "archive mismatch on {p}");
        if p != platform {
            continue;
        }
        fs::write(dir.join(installer), b"tampered")?;
        assert!(checked_files(&dir, target, commit).is_err());
        for (file, data) in unpacked {
            fs::write(dir.join(file), data)?;
        }
        install::check(&dir, &public);
        let exe = base.join(name);
        fs::copy(dir.join(name), &exe)?;
        fs::write(base.join(".trellis-sha256"), digest(&fs::read(&exe)?))?;
        let mut cmd = Command::new(exe);
        isolate(&mut cmd, &base);
        cmd.env("TRELLIS_STATE_HOME", base.join("state"))
            .args(["upgrade", "--package"])
            .arg(&dir)
            .args(["--key", &public]);
        assert!(run(&mut cmd).contains("newer: false"));
        fs::write(
            dir.join("manifest.json"),
            [files["manifest.json"].as_slice(), b" "].concat(),
        )?;
        fail(&mut cmd);
    }
    expected_sums.sort();
    assert_eq!(
        String::from_utf8(sums)?,
        expected_sums
            .into_iter()
            .map(|(name, hash)| format!("{hash}  {name}\n"))
            .collect::<String>()
    );
    Ok(())
}

#[test]
fn release_checkout() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let git = |args: &[&str]| run(Command::new("git").current_dir(dir.path()).args(args));
    git(&["init", "-q"]);
    git(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.org",
        "-c",
        "commit.gpgSign=false",
        "commit",
        "--allow-empty",
        "-qm",
        "fixture",
    ]);
    let head = git(&["rev-parse", "HEAD"]);
    assert!(check_checkout(dir.path(), &head).is_err());
    git(&[
        "-c",
        "tag.gpgSign=false",
        "tag",
        &format!("rust-v{VERSION}"),
    ]);
    check_checkout(dir.path(), &head)?;
    assert!(check_checkout(dir.path(), &"0".repeat(40)).is_err());
    fs::write(dir.path().join("untracked"), "change")?;
    assert!(check_checkout(dir.path(), &head).is_err());
    git(&["add", "untracked"]);
    assert!(check_checkout(dir.path(), &head).is_err());
    Ok(())
}
