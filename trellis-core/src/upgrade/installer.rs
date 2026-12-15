//! Per-user installation from a signed archive. Never execute downloaded scripts.
use super::*;
use std::{env, path::PathBuf};

pub const RELEASE_KEY: &str = "b8b6d0874b496fb5f25ef766daf5a34c365cc127ef9ec20b59b234e27750a285";

fn destination() -> Result<(PathBuf, bool)> {
    let custom = env::var_os("TRELLIS_BIN_DIR").filter(|p| !p.is_empty());
    let update_path = custom.is_none();
    let dir = match custom {
        Some(p) => PathBuf::from(p),
        #[cfg(unix)]
        None => PathBuf::from(env::var_os("HOME").ok_or("Missing HOME")?).join(".local/bin"),
        #[cfg(windows)]
        None => PathBuf::from(env::var_os("LOCALAPPDATA").ok_or("Missing LOCALAPPDATA")?)
            .join("Trellis")
            .join("bin"),
    };
    if !dir.is_absolute() {
        return Err("Use an absolute install directory".into());
    }
    for part in dir.ancestors() {
        if let Some(name) = part.file_name() {
            checked(
                part.parent().ok_or("Invalid directory")?,
                name.to_str().ok_or("Invalid directory")?,
            )?;
        }
    }
    Ok((dir, update_path))
}

#[cfg(unix)]
fn update_path(dir: &Path, remove: bool) -> Result<()> {
    // Other tools share ~/.local/bin. Leave the PATH entry in place on uninstall.
    if remove {
        return Ok(());
    }
    let home = dir
        .parent()
        .and_then(Path::parent)
        .ok_or("Missing home directory")?;
    let name = if cfg!(target_os = "macos")
        || env::var_os("SHELL").is_some_and(|s| Path::new(&s).ends_with("zsh"))
    {
        ".zprofile"
    } else {
        [".bash_profile", ".bash_login"]
            .into_iter()
            .find(|p| home.join(p).exists())
            .unwrap_or(".profile")
    };
    let profile = checked(home, name)?;
    let line = r#"export PATH="$HOME/.local/bin:$PATH""#;
    let current = match fs::read_to_string(&profile) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    if !current.lines().any(|s| s.trim() == line) {
        let mut file = fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(profile)?;
        if !current.is_empty() && !current.ends_with('\n') {
            writeln!(file)?;
        }
        writeln!(file, "{line}")?;
    }
    println!("Restart your terminal and editor to reload PATH.");
    Ok(())
}

#[cfg(windows)]
fn update_path(dir: &Path, remove: bool) -> Result<()> {
    // Pass paths as data. Only the Windows user environment API needs PowerShell.
    let shell = PathBuf::from(env::var_os("SystemRoot").ok_or("Missing SystemRoot")?)
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let status = std::process::Command::new(shell)
        .env("TRELLIS_PATH_ENTRY", dir)
        .env("TRELLIS_PATH_ACTION", if remove { "remove" } else { "add" })
        .args(["-NoProfile", "-NonInteractive", "-Command", r#"
$ErrorActionPreference = 'Stop'
$bin = $env:TRELLIS_PATH_ENTRY
$old = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment').GetValue('Path', '', 'DoNotExpandEnvironmentNames')
$entries = @($old -split ';' | Where-Object { $_ -and $_ -ne $bin })
if ($env:TRELLIS_PATH_ACTION -eq 'add') { $entries = @($bin) + $entries }
$new = $entries -join ';'
if ($new -cne $old) { [Environment]::SetEnvironmentVariable('Path', $new, 'User') }
"#])
        .status()?;
    if !status.success() {
        return Err(format!(
            "Could not update user PATH. Check {} manually.",
            dir.display()
        )
        .into());
    }
    println!("Restart your terminal and editor to reload PATH.");
    Ok(())
}

fn owned(dir: &Path) -> Result<Vec<u8>> {
    let bytes = install_bytes(dir, BIN)?;
    if !std::str::from_utf8(&read(dir, RECEIPT, 128)?)?
        .trim()
        .eq_ignore_ascii_case(&digest(&bytes))
    {
        return Err("Refusing to change an unrecognized Trellis executable".into());
    }
    Ok(bytes)
}

pub fn install(key: Option<&str>) -> Result<()> {
    let running = env::current_exe()?;
    let package = running.parent().ok_or("Missing package directory")?;
    let (version, bytes) = candidate(package, key.unwrap_or(RELEASE_KEY), platform()?)?;
    if version != Version::parse(env!("CARGO_PKG_VERSION"))? || bytes != fs::read(&running)? {
        return Err("Run the executable from its matching signed release archive".into());
    }
    let (dir, manage_path) = destination()?;
    fs::create_dir_all(&dir)?;
    #[cfg(windows)]
    cleanup_retired(&dir)?;
    let bin = checked(&dir, BIN)?;
    let receipt = checked(&dir, RECEIPT)?;
    if bin.try_exists()? {
        if !receipt.try_exists()? {
            return Err("Existing executable has no Trellis installation receipt".into());
        }
        let current = owned(&dir)?;
        if current != bytes {
            println!(
                "{}",
                replace(&dir, &current, &bytes, Some(version.clone()))?
            );
        }
    } else {
        let staged = stage(&dir, &bytes, &running)?;
        let mut hash = NamedTempFile::new_in(&dir)?;
        hash.write_all(digest(&bytes).as_bytes())?;
        hash.as_file().sync_all()?;
        let saved = hash.persist_noclobber(&receipt)?;
        if let Err(err) = staged.persist_noclobber(&bin) {
            drop(saved);
            fs::remove_file(receipt)?;
            return Err(err.into());
        }
    }
    println!("Installed Trellis {version} at {}", bin.display());
    if manage_path {
        update_path(&dir, false)?;
    }
    Ok(())
}

#[cfg(windows)]
const RETIRED: &str = ".trellis-retired-";

#[cfg(windows)]
fn cleanup_retired(dir: &Path) -> Result<()> {
    if !dir.try_exists()? {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let name = entry?.file_name();
        let Some(name) = name.to_str() else { continue };
        let Some((hash, id)) = name.strip_prefix(RETIRED).and_then(|s| s.split_once('.')) else {
            continue;
        };
        if hash.len() != 64 || id.len() != 12 || !id.bytes().all(|c| c.is_ascii_alphanumeric()) {
            continue;
        }
        // Only retry verified binaries. Never remove backups, links or modified files.
        if install_bytes(dir, name)
            .is_ok_and(|b| digest(&b) == hash && architecture(&b, "windows-amd64"))
        {
            let path = dir.join(name);
            if let Err(err) = fs::remove_file(&path) {
                if err.kind() != std::io::ErrorKind::NotFound {
                    eprintln!("Cleanup still pending for {}: {err}", path.display());
                }
            }
        }
    }
    Ok(())
}

#[cfg(windows)]
fn remove_running(bin: &Path, hash: &str) -> Result<()> {
    use std::process::{Command, Stdio};
    let shell = PathBuf::from(env::var_os("SystemRoot").ok_or("Missing SystemRoot")?)
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    // Windows locks the running image. Only retry deletion of this unique retired file.
    let retired = tempfile::Builder::new()
        .prefix(&format!("{RETIRED}{hash}."))
        .rand_bytes(12)
        .tempfile_in(bin.parent().ok_or("Missing bin directory")?)?
        .into_temp_path();
    fs::rename(bin, &retired)?;
    let child = Command::new(shell)
        .env("TRELLIS_RETIRED_FILE", retired.as_os_str())
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            r#"
for ($i = 0; $i -lt 100; $i++) {
    try { [IO.File]::Delete($env:TRELLIS_RETIRED_FILE); exit 0 }
    catch { Start-Sleep -Milliseconds 100 }
}
exit 1
"#,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    if let Err(err) = child {
        fs::rename(&retired, bin)?;
        return Err(err.into());
    }
    Ok(())
}

pub fn uninstall() -> Result<()> {
    let (dir, manage_path) = destination()?;
    let bin = checked(&dir, BIN)?;
    let receipt = checked(&dir, RECEIPT)?;
    #[cfg(windows)]
    cleanup_retired(&dir)?;
    if bin.try_exists()? {
        let _current = owned(&dir)?;
        #[cfg(windows)]
        if bin.canonicalize()? == env::current_exe()?.canonicalize()? {
            remove_running(&bin, &digest(&_current))?;
            println!("File cleanup is scheduled after exit. A later install or uninstall retries locked files.");
        } else {
            fs::remove_file(bin)?;
        }
        #[cfg(unix)]
        fs::remove_file(bin)?;
        fs::remove_file(receipt)?;
    }
    if manage_path {
        update_path(&dir, true)?;
    }
    println!("Removed Trellis from {}", dir.display());
    Ok(())
}
