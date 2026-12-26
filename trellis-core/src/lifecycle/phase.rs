use super::*;

fn normalized(s: &str) -> String {
    s.to_ascii_lowercase().replace(['-', '_', ' '], "")
}

pub(super) fn has_steps(text: &str) -> bool {
    text.lines().any(|line| {
        line.strip_prefix("#### ")
            .and_then(|title| title.split_whitespace().next())
            .and_then(|step| step.split_once('.'))
            .is_some_and(|(a, b)| a.parse::<u8>().is_ok() && b.parse::<u8>().is_ok())
    })
}

impl Store<'_> {
    pub fn phase(&self, step: Option<&str>, platform: Option<&str>) -> Result<String> {
        let workflow =
            fs::read_to_string(manage::checked_material(self.root, ".trellis/workflow.md")?)?;
        let mut started = false;
        let mut lines = vec![];
        let mut end_tag = None;
        let mut keep = true;
        let mut blanks = 0;
        let label = platform.map(|p| {
            let (mode, diagnostic) = self.dispatch(p);
            if let Some(message) = diagnostic {
                eprintln!("{message}");
            }
            normalized(match (mode, p) {
                (DispatchMode::Inline, _) => "codex-inline",
                (_, "claude") => "Claude Code",
                (_, "codex") => "codex-sub-agent",
                _ => p,
            })
        });
        for line in workflow.lines() {
            if !started {
                started = match step {
                    Some(id) => {
                        line.strip_prefix("#### ")
                            .and_then(|s| s.split_whitespace().next())
                            == Some(id)
                    }
                    None => line.trim() == "## Phase Index",
                };
                if !started {
                    continue;
                }
            } else if step.is_some() {
                if line.starts_with("#### ") || line.starts_with("## ") || line.trim() == "---" {
                    break;
                }
            } else if line.trim() == "## Phase 1: Plan" {
                break;
            }
            if step.is_none() {
                if let Some(tag) = &end_tag {
                    if line.trim() == tag {
                        end_tag = None;
                    }
                    continue;
                }
                if let Some(tag) = line
                    .trim()
                    .strip_prefix("[workflow-state:")
                    .filter(|s| s.ends_with(']') && !s[..s.len() - 1].contains(']'))
                {
                    end_tag = Some(format!("[/workflow-state:{tag}"));
                    continue;
                }
            }
            if let Some(label) = &label {
                if let Some(marker) = line
                    .trim_end()
                    .strip_prefix('[')
                    .and_then(|s| s.strip_suffix(']'))
                {
                    if marker
                        .trim_start_matches('/')
                        .starts_with(|c: char| c.is_ascii_alphabetic())
                        && !marker.contains(['[', ']'])
                    {
                        keep = marker.starts_with('/')
                            || marker.split(',').any(|name| normalized(name) == *label);
                        continue;
                    }
                }
                if !keep {
                    continue;
                }
                if line.trim().is_empty() {
                    blanks += 1;
                } else {
                    blanks = 0;
                }
                if blanks > 2 {
                    continue;
                }
            }
            lines.push(line);
        }
        if !started {
            return Err("Workflow section not found. Read .trellis/workflow.md directly and follow project approvals.".into());
        }
        let rendered = lines.join("\n").trim_end().to_owned();
        Ok(match platform {
            Some(p) => rendered.replace("--platform <platform>", &format!("--platform {p}")),
            None => rendered,
        })
    }
}
