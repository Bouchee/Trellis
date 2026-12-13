use super::*;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub struct Session {
    pub title: String,
    pub commit: String,
    pub commit_subject: Vec<String>,
    pub summary: String,
    pub package: Option<String>,
    pub branch: Option<String>,
    pub change: Vec<String>,
    pub test: Vec<String>,
    pub next_step: Vec<String>,
    pub idempotency_key: Option<String>,
    pub no_commit: bool,
    pub extra: String,
}

fn normalize(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn cell(s: &str) -> String {
    normalize(s).replace('\\', "\\\\").replace('|', "\\|")
}

// Match Python json.dumps(sort_keys=True, ensure_ascii=False), including spaces.
fn canonical(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let mut keys = map.keys().collect::<Vec<_>>();
            keys.sort();
            let pairs = keys
                .into_iter()
                .map(|k| format!("{}: {}", json!(k), canonical(&map[k])))
                .collect::<Vec<_>>();
            format!("{{{}}}", pairs.join(", "))
        }
        Value::Array(items) => format!(
            "[{}]",
            items.iter().map(canonical).collect::<Vec<_>>().join(", ")
        ),
        _ => value.to_string(),
    }
}

fn fingerprint(payload: &Value) -> String {
    format!("{:x}", Sha256::digest(canonical(payload).as_bytes()))[..16].to_string()
}

fn bullets(header: &str, items: &[String], prefix: &str) -> String {
    if items.is_empty() {
        return String::new();
    }
    let body = items
        .iter()
        .map(|s| format!("{prefix}{s}"))
        .collect::<Vec<_>>()
        .join("\n");
    format!("\n\n### {header}\n\n{body}")
}

fn heading(line: &str) -> Option<u64> {
    line.strip_prefix("## Session ")?
        .split_once(':')?
        .0
        .parse()
        .ok()
}
fn max_session(text: &str) -> u64 {
    text.lines()
        .filter_map(|line| {
            heading(line)
                .or_else(|| {
                    line.strip_prefix("- **Total Sessions**: ")?
                        .trim()
                        .parse()
                        .ok()
                })
                .or_else(|| line.strip_prefix("| ")?.split_once(" |")?.0.parse().ok())
        })
        .max()
        .unwrap_or(0)
}

// v1 fingerprints included the entry date. Preserve the original marker on retry.
fn legacy_marker(files: &BTreeMap<u32, String>, payload: &Value) -> Result<Option<String>> {
    let mut found = None;
    for body in files.values() {
        let mut pending = None;
        for line in body.lines() {
            if heading(line).is_some() {
                pending = None;
            }
            if line.starts_with("<!-- trellis-session: fp=") {
                pending = Some(line);
            }
            if let Some(date) = line.strip_prefix("**Date**: ") {
                if let Some(marker) = pending.take() {
                    let mut old = payload.clone();
                    old["date"] = json!(date.trim());
                    if marker == format!("<!-- trellis-session: fp={} -->", fingerprint(&old)) {
                        if found.is_some() {
                            return Err("Ambiguous legacy session markers".into());
                        }
                        found = Some(marker.to_owned());
                    }
                }
            }
        }
    }
    Ok(found)
}

impl Session {
    fn evidence(&self, store: &Store) -> Result<Vec<(String, String)>> {
        let mut subjects = BTreeMap::new();
        for s in &self.commit_subject {
            let (id, title) = s.split_once('=').ok_or("Expected OID=SUBJECT")?;
            if title.trim().is_empty()
                || subjects
                    .insert(id.trim().to_lowercase(), title.trim().to_owned())
                    .is_some()
            {
                return Err("Empty or duplicate commit subject".into());
            }
        }
        let mut out = vec![];
        if self.commit.trim() != "-" {
            for oid in self
                .commit
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_ascii_lowercase)
            {
                if !(7..=40).contains(&oid.len()) || !oid.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err("Invalid commit OID".into());
                }
                if out.iter().any(|(id, _)| id == &oid) {
                    continue;
                }
                let subject = match subjects.remove(&oid) {
                    Some(s) => s,
                    None => {
                        store.git(&["show", "-s", "--format=%s", &format!("{oid}^{{commit}}")])?
                    }
                };
                out.push((oid, subject));
            }
        }
        if !subjects.is_empty() {
            return Err("Unused commit subject".into());
        }
        Ok(out)
    }

    fn payload(&self, developer: &str, commits: &[(String, String)]) -> Value {
        let list = |v: &[String]| v.iter().map(|s| normalize(s)).collect::<Vec<_>>();
        json!({"developer":developer,"title":normalize(&self.title),"summary":normalize(&self.summary),
            "package":self.package.as_deref().unwrap_or(""),"branch":self.branch.as_deref().unwrap_or(""),
            "commits":commits.iter().map(|(id,s)|(id,normalize(s))).collect::<Vec<_>>(),
            "changes":list(&self.change),"extra":normalize(&self.extra),"tests":list(&self.test),
            "next_steps":list(&self.next_step),"idempotency_key":self.idempotency_key.as_deref().unwrap_or("")})
    }

    fn render(&self, num: u64, date: &str, marker: &str, commits: &[(String, String)]) -> String {
        let mut text = format!(
            "\n\n## Session {num}: {}\n{marker}\n\n**Date**: {date}\n**Task**: {}",
            self.title, self.title
        );
        if let Some(pkg) = &self.package {
            text += &format!("\n**Package**: {pkg}");
        }
        if let Some(branch) = &self.branch {
            text += &format!("\n**Branch**: \x60{branch}\x60");
        }
        text += &format!("\n\n### Summary\n\n{}", self.summary);
        if self.change.is_empty() && !self.extra.is_empty() {
            text += &format!("\n\n### Main Changes\n\n{}", self.extra);
        } else {
            text += &bullets("Main Changes", &self.change, "- ");
        }
        text += "\n\n### Git Commits\n\n";
        if commits.is_empty() {
            text += "(No commits - planning session)";
        } else {
            text += "| Hash | Message |\n|------|---------|";
            for (id, s) in commits {
                text += &format!("\n| \x60{id}\x60 | {} |", cell(s));
            }
        }
        text += &bullets("Testing", &self.test, "- [OK] ");
        text += "\n\n### Status\n\n[OK] **Completed**";
        text += &bullets("Next Steps", &self.next_step, "- ");
        text.push('\n');
        text
    }
}

fn section(text: &mut String, key: &str, body: String) -> Result<()> {
    let open = format!("<!-- @@@auto:{key} -->");
    let close = format!("<!-- @@@/auto:{key} -->");
    let start = text.find(&open).ok_or("Missing journal index marker")? + open.len();
    let end = start
        + text[start..]
            .find(&close)
            .ok_or("Missing end of index section")?;
    text.replace_range(start..end, &format!("\n{body}\n"));
    Ok(())
}

fn update_index(
    mut index: String,
    files: &BTreeMap<u32, String>,
    num: u64,
    date: &str,
    session: &Session,
    commits: &[(String, String)],
) -> Result<String> {
    let active = *files.last_key_value().ok_or("Missing journal")?.0;
    section(&mut index,"current-status",format!("- **Active File**: \x60journal-{active}.md\x60\n- **Total Sessions**: {num}\n- **Last Active**: {date}"))?;
    let mut table = "| File | Lines | Status |\n|------|-------|--------|".to_string();
    for (part, body) in files.iter().rev() {
        let status = if *part == active {
            "Active"
        } else {
            "Archived"
        };
        table += &format!(
            "\n| \x60journal-{part}.md\x60 | ~{} | {status} |",
            body.lines().count()
        );
    }
    section(&mut index, "active-documents", table)?;
    let ids = if commits.is_empty() {
        "-".into()
    } else {
        commits
            .iter()
            .map(|(id, _)| format!("\x60{id}\x60"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut history=format!("| # | Date | Title | Commits | Branch |\n|---|------|-------|---------|--------|\n| {num} | {date} | {} | {ids} | \x60{}\x60 |",cell(&session.title),session.branch.as_deref().unwrap_or("-"));
    let previous = index
        .split_once("<!-- @@@auto:session-history -->")
        .ok_or("Missing history")?
        .1
        .split_once("<!-- @@@/auto:session-history -->")
        .ok_or("Missing history end")?
        .0;
    for row in previous.trim().lines().skip(2) {
        history.push('\n');
        history += row;
    }
    section(&mut index, "session-history", history)?;
    Ok(index.trim_end_matches('\n').to_owned())
}

impl Store<'_> {
    fn session_defaults(&self, args: &mut Session) -> Result<()> {
        let (_, task) = self.active_record()?;
        if let Some(map) = self.config["packages"]
            .as_object()
            .filter(|m| !m.is_empty())
        {
            if let Some(p) = &args.package {
                if !map.contains_key(p) {
                    return Err("Unknown package".into());
                }
            } else {
                args.package = [&task["package"], &self.config["default_package"]]
                    .into_iter()
                    .filter_map(Value::as_str)
                    .find(|s| map.contains_key(*s))
                    .map(str::to_owned);
            }
        } else {
            args.package = None;
        }
        if args.branch.is_none() {
            args.branch = task["branch"]
                .as_str()
                .filter(|b| {
                    ["refs/heads/", "refs/remotes/origin/"]
                        .iter()
                        .any(|prefix| {
                            self.git(&["show-ref", "--verify", &format!("{prefix}{b}")])
                                .is_ok()
                        })
                })
                .map(str::to_owned)
                .or_else(|| self.branch());
        }
        Ok(())
    }

    fn next_number(
        &self,
        relative: &str,
        index: &str,
        files: &BTreeMap<u32, String>,
    ) -> Result<u64> {
        let mut highest = files
            .values()
            .map(|s| s.lines().filter_map(heading).max().unwrap_or(0))
            .max()
            .unwrap_or(0)
            .max(max_session(index));
        let refs = self
            .git(&[
                "for-each-ref",
                "--format=%(refname)",
                "refs/heads/",
                "refs/remotes/",
            ])
            .unwrap_or_default();
        let mut args = vec![
            "grep",
            "-h",
            "-E",
            "^## Session [0-9]+:|^- [*][*]Total Sessions[*][*]:",
        ];
        args.extend(refs.lines().filter(|r| !r.ends_with("/HEAD")).take(100));
        if args.len() > 4 {
            args.extend(["--", relative]);
            if let Ok(rows) = self.git(&args) {
                highest = highest.max(max_session(&rows));
            }
        }
        Ok(highest.checked_add(1).ok_or("Session number overflow")?)
    }

    fn save_commit(&self, relative: &str, part: u32) -> Result<()> {
        let journal = format!("{relative}/journal-{part}.md");
        let index = format!("{relative}/index.md");
        let message = self.config["session_commit_message"]
            .as_str()
            .unwrap_or("chore: record journal");
        let (ok, _, err) = self.git_retry_index_lock(&["add", "--", &journal, &index])?;
        if !ok {
            if is_git_ignored_error(&err) {
                print_gitignore_warning(&[journal, index]);
                return Ok(());
            }
            return Err(err.into());
        }
        let (clean, _, _) =
            self.git_output(&["diff", "--cached", "--quiet", "--", &journal, &index])?;
        if !clean {
            let (ok, _, err) = self.git_retry_index_lock(&[
                "commit", "--only", "-m", message, "--", &journal, &index,
            ])?;
            if !ok {
                return Err(err.into());
            }
        }
        Ok(())
    }

    pub fn add_session(&self, mut args: Session) -> Result<u64> {
        let dev = crate::developer(self.root).ok_or("Developer not initialized")?;
        component(&dev)?;
        if args.title.trim().is_empty() || args.title.contains(['\r', '\n']) {
            return Err("Invalid title".into());
        }
        if args.idempotency_key.as_ref().is_some_and(|key| {
            !(1..=64).contains(&key.len())
                || !key
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        }) {
            return Err("Invalid idempotency key".into());
        }
        let commits = args.evidence(self)?;
        self.session_defaults(&mut args)?;
        let relative = format!(".trellis/workspace/{dev}");
        let dir = self.root.join(&relative);
        let idx = dir.join("index.md");
        if self.root.join(".trellis/workspace").is_symlink()
            || dir.is_symlink()
            || idx.is_symlink()
            || !idx.is_file()
        {
            return Err("Missing or linked workspace index".into());
        }
        let lock_dir = self
            .git(&["rev-parse", "--path-format=absolute", "--git-common-dir"])
            .map(PathBuf::from)
            .unwrap_or_else(|_| self.root.join(".trellis/.runtime"));
        fs::create_dir_all(&lock_dir)?;
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(lock_dir.join("trellis-session.lock"))?;
        lock.try_lock()
            .map_err(|_| "Another session writer is active")?;
        let index = fs::read_to_string(&idx)?.replace("\r\n", "\n");
        let mut files = BTreeMap::new();
        for (part, path) in super::context::journal_files(&dir)? {
            files.insert(part, fs::read_to_string(path)?.replace("\r\n", "\n"));
        }
        let mut part = *files.last_key_value().ok_or("No journal found")?.0;
        let mut payload = args.payload(&dev, &commits);
        let mut generation = 0;
        let mut matched = None;
        let marker = loop {
            let mut marker = format!("<!-- trellis-session: v=2 fp={} -->", fingerprint(&payload));
            if generation == 0 && !files.values().any(|s| s.contains(&marker)) {
                if let Some(old) = legacy_marker(&files, &payload)? {
                    marker = old;
                }
            }
            if files
                .values()
                .map(|body| body.lines().filter(|s| *s == marker).count())
                .sum::<usize>()
                > 1
            {
                return Err(
                    "Duplicate session markers; inspect the journal before retrying".into(),
                );
            }
            let Some((found, body)) = files
                .iter()
                .find(|(_, body)| body.lines().any(|s| s == marker))
            else {
                break marker;
            };
            let num = body
                .split_once(&marker)
                .and_then(|(prefix, _)| prefix.lines().rev().find_map(heading))
                .ok_or("Orphan journal marker")?;
            let tracked = self
                .git(&["show", &format!("HEAD:{relative}/journal-{found}.md")])
                .is_ok_and(|s| s.contains(&marker));
            if !tracked {
                matched = Some(num);
                part = *found;
                break marker;
            }
            if args.idempotency_key.is_some() {
                return Ok(num);
            }
            generation += 1;
            payload["generation"] = json!(generation);
        };
        let date = Local::now().format("%Y-%m-%d").to_string();
        let mut changes = Changes::default();
        let number = if let Some(num) = matched {
            num
        } else {
            let num = self.next_number(&relative, &index, &files)?;
            let entry = args.render(num, &date, &marker, &commits);
            let limit = self.config["max_journal_lines"].as_u64().unwrap_or(2000) as usize;
            if files[&part].lines().count() + entry.lines().count() > limit {
                let prev = part;
                part = part.checked_add(1).ok_or("Journal number overflow")?;
                files.insert(part,format!("# Journal - {dev} (Part {part})\n\n> Continuation from \x60journal-{prev}.md\x60 (archived at ~{limit} lines)\n> Started: {date}\n\n---\n\n"));
            }
            files
                .get_mut(&part)
                .ok_or("Missing journal")?
                .push_str(&entry);
            changes.replace(
                &dir.join(format!("journal-{part}.md")),
                Some(files[&part].as_bytes()),
            )?;
            num
        };
        if !index
            .lines()
            .any(|line| line.starts_with(&format!("| {number} |")))
        {
            if max_session(&index) > number {
                return Err("Cannot repair index across a later session".into());
            }
            let text = update_index(index, &files, number, &date, &args, &commits)?;
            changes.replace(&idx, Some(text.as_bytes()))?;
        }
        changes.commit();
        if self.auto_commit_enabled() && !args.no_commit && self.is_git_worktree() {
            self.save_commit(&relative, part)
                .map_err(|e| format!("Session {number} saved; Git commit failed: {e}"))?;
        }
        Ok(number)
    }
}
