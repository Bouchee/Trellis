//! Machine-local state is scoped to a canonical checkout, never to a project-supplied path.
use crate::project::checked;
use sha2::{Digest, Sha256};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

fn local(root: &Path) -> io::Result<PathBuf> {
    let home = env::var_os("TRELLIS_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            if cfg!(windows) {
                env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("Trellis/runtime"))
            } else if cfg!(target_os = "macos") {
                env::home_dir().map(|p| p.join("Library/Application Support/Trellis/runtime"))
            } else {
                env::var_os("XDG_STATE_HOME")
                    .map(PathBuf::from)
                    .filter(|p| p.is_absolute())
                    .or_else(|| env::home_dir().map(|p| p.join(".local/state")))
                    .map(|p| p.join("trellis/runtime"))
            }
        })
        .filter(|p| p.is_absolute())
        .ok_or_else(|| io::Error::other("Missing absolute local state home"))?;
    let canonical = root.canonicalize()?;
    let name = format!(
        "{:x}",
        Sha256::digest(canonical.as_os_str().as_encoded_bytes())
    );
    let dir = home.join(&name);
    if dir.starts_with(&canonical) || home.is_symlink() || dir.is_symlink() {
        return Err(io::Error::other("Invalid device state directory"));
    }
    checked(&home, &name).map_err(|e| io::Error::other(e.to_string()))
}

// A session can visit multiple checkouts, including workspaces using legacy shared state.
pub(crate) fn notice_scope(root: &Path) -> io::Result<(PathBuf, String)> {
    let project = local(root)?;
    let home = project
        .parent()
        .ok_or_else(|| io::Error::other("Missing state home"))?;
    let hash = project
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| io::Error::other("Missing checkout hash"))?;
    Ok((home.to_owned(), hash.to_owned()))
}

pub fn base(root: &Path) -> io::Result<PathBuf> {
    let shared = root.join(".trellis");
    if cfg!(feature = "legacy-fixtures") || !shared.join(".format-version").try_exists()? {
        return Ok(shared);
    }
    let dir = local(root)?;
    // Old clients can keep using shared files until each machine explicitly imports them.
    if !dir.join(".developer").try_exists()?
        && (shared.join(".developer").try_exists()? || shared.join(".runtime").try_exists()?)
    {
        return Ok(shared);
    }
    Ok(dir)
}

pub(crate) fn initial(root: &Path) -> io::Result<PathBuf> {
    if cfg!(feature = "legacy-fixtures")
        || root.join(".trellis/.developer").try_exists()?
        || root.join(".trellis/.runtime").try_exists()?
    {
        Ok(root.join(".trellis"))
    } else {
        local(root)
    }
}

pub fn import(root: &Path) -> Result<(), Box<dyn std::error::Error>> {
    if !root.join(".trellis/.format-version").is_file() {
        return Err("Migrate the workspace first".into());
    }
    let target = local(root)?;
    let shared = checked(root, ".trellis")?;
    let mut files = vec![".developer".to_owned()];
    let sessions = checked(&shared, ".runtime/sessions")?;
    if sessions.is_dir() {
        for item in fs::read_dir(sessions)? {
            let item = item?;
            let name = item
                .file_name()
                .into_string()
                .map_err(|_| "Invalid session filename")?;
            if name.ends_with(".json") {
                files.push(format!(".runtime/sessions/{name}"));
            }
        }
    }
    let mut entries = vec![];
    for key in files {
        let path = checked(&shared, &key)?;
        if !path.is_file() || path.metadata()?.len() > 4194304 {
            return Err(format!("Invalid state file {key}").into());
        }
        let bytes = fs::read(path)?;
        if key == ".developer" {
            if !std::str::from_utf8(&bytes)?.lines().any(|l| {
                l.strip_prefix("name=")
                    .is_some_and(|n| !n.trim().is_empty())
            }) {
                return Err("Invalid developer identity".into());
            }
        } else if !serde_json::from_slice::<serde_json::Value>(&bytes)?.is_object() {
            return Err("Invalid session".into());
        }
        entries.push((key, bytes));
    }
    if target.try_exists()? {
        for (key, bytes) in entries {
            if fs::read(checked(&target, &key)?)? != bytes {
                return Err("Local state differs. No files overwritten.".into());
            }
        }
        return Ok(());
    }
    let parent = target.parent().ok_or("Missing state home")?;
    fs::create_dir_all(parent)?;
    let stage = tempfile::tempdir_in(parent)?;
    for (key, bytes) in entries {
        let path = checked(stage.path(), &key)?;
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, bytes)?;
    }
    fs::rename(stage.path(), target)?;
    Ok(())
}
