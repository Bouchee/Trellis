use chrono::Local;
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
};

fn read_name(root: &Path) -> Option<String> {
    fs::read_to_string(crate::project::checked(&crate::state::base(root).ok()?, ".developer").ok()?)
        .ok()?
        .lines()
        .find_map(|line| line.strip_prefix("name="))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn main_checkout(root: &Path) -> Option<PathBuf> {
    // A bare repository's parent can be an unrelated checkout.
    if !root.join(".git").is_file() {
        return None;
    }
    let out = Command::new("git")
        .current_dir(root)
        .args(["worktree", "list", "--porcelain", "-z"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let listing = std::str::from_utf8(&out.stdout).ok()?;
    let mut first = listing.split('\0').take_while(|line| !line.is_empty());
    let path = PathBuf::from(first.next()?.strip_prefix("worktree ")?);
    if first.any(|line| line == "bare") || path.canonicalize().ok()? == root.canonicalize().ok()? {
        return None;
    }
    Some(path)
}

pub fn developer(root: &Path) -> Option<String> {
    std::env::var("TRELLIS_DEVELOPER")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .or_else(|| read_name(root))
        .or_else(|| read_name(&main_checkout(root)?))
}

fn create_once(path: &Path, content: &str) -> io::Result<()> {
    if path.is_symlink() {
        return Err(io::Error::other("Linked workspace file"));
    }
    if path.is_file() {
        return Ok(());
    }
    let mut pending = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    pending.write_all(content.as_bytes())?;
    pending.persist_noclobber(path)?;
    Ok(())
}

pub fn init_developer(root: &Path, name: &str) -> io::Result<String> {
    let name = name.trim();
    if name.is_empty()
        || name.ends_with('.')
        || name.starts_with('-')
        || name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        || name.chars().any(char::is_control)
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid developer name",
        ));
    }
    if let Some(existing) = developer(root) {
        return Ok(existing);
    }
    let base = crate::state::base(root)?;
    let identity = base.join(".developer");
    let workspace = root.join(".trellis/workspace");
    let dir = workspace.join(name);
    if identity.try_exists()? || identity.is_symlink() || workspace.is_symlink() || dir.is_symlink()
    {
        return Err(io::Error::other(
            "Existing developer metadata or linked workspace",
        ));
    }
    let now = Local::now();
    fs::create_dir_all(&dir)?;
    let journal = format!(
        concat!(include_str!("journal.txt"), "\n"),
        name = name,
        today = now.format("%Y-%m-%d")
    );
    let index = format!(include_str!("index.txt"), name = name);
    create_once(&dir.join("journal-1.md"), &journal)?;
    create_once(&dir.join("index.md"), &index)?;
    // Publish the identity last so a failed workspace setup can be retried.
    fs::create_dir_all(&base)?;
    let mut pending = tempfile::NamedTempFile::new_in(base)?;
    writeln!(
        pending,
        "name={name}\ninitialized_at={}",
        now.format("%Y-%m-%dT%H:%M:%S%.6f")
    )?;
    pending.persist_noclobber(identity)?;
    Ok(name.to_owned())
}
