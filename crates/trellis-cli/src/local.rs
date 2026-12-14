use clap::Subcommand;
use serde_json::json;
use std::{fs, io::Write, path::Path, time::SystemTime};

type Result = std::result::Result<(), Box<dyn std::error::Error>>;

#[derive(Subcommand)]
pub enum Mem {
    /// Search the current project's journal entries, newest files first.
    Search {
        query: String,
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
}

#[derive(Subcommand)]
pub enum Channel {
    /// Append a message to a device-local project channel.
    Post { name: String, text: String },
    /// Print recent messages as JSON lines.
    Messages {
        name: String,
        #[arg(long, default_value_t = 20)]
        last: usize,
    },
}

fn directory(path: &Path) -> Result {
    if !path.symlink_metadata()?.is_dir() {
        return Err("Expected an unlinked project directory".into());
    }
    Ok(())
}

impl Mem {
    pub fn run(self, root: &Path) -> Result {
        let Self::Search { query, mut limit } = self;
        if query.trim().is_empty() {
            return Err("Supply a search term".into());
        }
        let query = query.to_lowercase();
        let base = root.join(".trellis");
        directory(&base)?;
        let journals = base.join("workspace");
        directory(&journals)?;
        let mut files = vec![];
        for user in fs::read_dir(journals)? {
            let user = user?;
            if !user.file_type()?.is_dir() {
                continue;
            }
            for entry in fs::read_dir(user.path())? {
                let file = entry?;
                let name = file.file_name();
                let name = name.to_string_lossy();
                if name.starts_with("journal-")
                    && name.ends_with(".md")
                    && file.file_type()?.is_file()
                {
                    files.push((file.metadata()?.modified()?, file.path()));
                }
            }
        }
        files.sort();
        for (_, path) in files.into_iter().rev() {
            let data = fs::read_to_string(&path)?;
            let lines: Vec<_> = data.lines().enumerate().collect();
            for (n, line) in lines.into_iter().rev() {
                if limit == 0 {
                    return Ok(());
                }
                if line.to_lowercase().contains(&query) {
                    println!(
                        "{}",
                        json!({"path":path.strip_prefix(root)?,"line":n+1,"text":line})
                    );
                    limit -= 1;
                }
            }
        }
        Ok(())
    }
}

impl Channel {
    pub fn run(self, root: &Path) -> Result {
        let name = match &self {
            Self::Post { name, .. } | Self::Messages { name, .. } => name,
        };
        if name.is_empty()
            || name.len() > 80
            || !name
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
        {
            return Err("Use letters, numbers, hyphens or underscores for channel names".into());
        }
        let mut dir = trellis_core::state::base(root)?;
        if matches!(self, Self::Post { .. }) {
            fs::create_dir_all(&dir)?;
        }
        directory(&dir)?;
        for segment in [".runtime", "channels", name] {
            dir.push(segment);
            if !dir.try_exists()? && matches!(self, Self::Post { .. }) {
                if let Err(e) = fs::create_dir(&dir) {
                    if e.kind() != std::io::ErrorKind::AlreadyExists {
                        return Err(e.into());
                    }
                }
            }
            directory(&dir)?;
        }
        match self {
            Self::Post { text, .. } => {
                if text.trim().is_empty() {
                    return Err("Empty message".into());
                }
                let stamp = SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)?
                    .as_nanos();
                let id = format!("{stamp:020}-{}", std::process::id());
                let tmp = dir.join(format!("{id}.tmp"));
                let message = json!({"id":id,"author":trellis_core::developer(root),"text":text});
                let mut file = fs::File::create_new(&tmp)?;
                writeln!(file, "{message}")?;
                file.sync_all()?;
                drop(file);
                fs::rename(tmp, dir.join(format!("{id}.json")))?;
                println!("{message}");
            }
            Self::Messages { last, .. } => {
                let mut files = vec![];
                for entry in fs::read_dir(dir)? {
                    let entry = entry?;
                    if entry.file_type()?.is_file()
                        && entry.path().extension().is_some_and(|e| e == "json")
                    {
                        files.push(entry.path());
                    }
                }
                files.sort();
                for path in &files[files.len().saturating_sub(last)..] {
                    println!(
                        "{}",
                        serde_json::from_slice::<serde_json::Value>(&fs::read(path)?)?
                    );
                }
            }
        }
        Ok(())
    }
}
