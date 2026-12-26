//! Exercise the installed CLI with only the copied executable on PATH.
mod common;
use common::{fail, run, BIN};
use flate2::read::GzDecoder;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};

const HOSTS: [&str; 5] = ["antigravity", "claude", "codex", "droid", "pi"];
const HOOK: [&str; 4] = ["hook", "inject-workflow-state", "--platform", "claude"];
const WORKFLOW: &str = ".trellis/workflow.md";
type Tree = BTreeMap<String, Vec<u8>>;

struct Fixture(tempfile::TempDir);
impl Fixture {
    fn new() -> Self {
        let base = tempfile::tempdir().unwrap();
        let bin = base.path().join("bin");
        fs::create_dir(&bin).unwrap();
        fs::copy(
            BIN,
            bin.join(format!("trellis{}", std::env::consts::EXE_SUFFIX)),
        )
        .unwrap();
        assert_eq!(fs::read_dir(bin).unwrap().count(), 1);
        Self(base)
    }
    fn project(&self, name: &str) -> PathBuf {
        let dir = self.0.path().join(name);
        fs::create_dir(&dir).unwrap();
        dir
    }
}
fn cli(root: &Path) -> Command {
    let bin = root.parent().unwrap().join("bin");
    let mut cmd = Command::new(bin.join(format!("trellis{}", std::env::consts::EXE_SUFFIX)));
    common::isolate(&mut cmd, root);
    cmd.env("PATH", bin);
    cmd
}
fn invoke(root: &Path, args: &[&str]) -> String {
    run(cli(root).args(args))
}
fn input(cmd: &mut Command, body: &str) -> String {
    use std::io::Seek;
    let mut input = tempfile::tempfile().unwrap();
    input.write_all(body.as_bytes()).unwrap();
    input.rewind().unwrap();
    run(cmd.stdin(input))
}
fn event(root: &Path, args: &[&str], body: Value) -> String {
    input(cli(root).args(args), &body.to_string())
}
fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}
fn hash(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

fn tree(root: &Path) -> Tree {
    common::snapshot(root)
        .into_iter()
        .filter_map(|(p, (_, v))| v.map(|bytes| (p.to_str().unwrap().replace('\\', "/"), bytes)))
        .collect()
}
fn copy(root: &Path, files: &Tree) {
    for (name, data) in files {
        if name
            .split('/')
            .any(|part| matches!(part, ".runtime" | ".developer" | ".current-task"))
        {
            continue;
        }
        let dst = root.join(name);
        fs::create_dir_all(dst.parent().unwrap()).unwrap();
        fs::write(dst, data).unwrap();
    }
}
fn shared(path: &str) -> bool {
    ![
        ".trellis/workspace/",
        ".trellis/tasks/",
        ".trellis/.developer",
    ]
    .iter()
    .any(|p| path.starts_with(p))
}
fn python_invocation(text: &str) -> bool {
    text.match_indices("python").any(|(i, _)| {
        let rest = &text[i + 6..];
        let tail = rest.strip_prefix('3').unwrap_or(rest);
        !text[..i].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
            && tail.starts_with(|c: char| c.is_ascii_whitespace())
            && ["-X", ".", "/", "-c"]
                .iter()
                .any(|s| tail.trim_start().starts_with(s))
    })
}
fn inspect(root: &Path) -> Tree {
    let initial = tree(root);
    assert!(!root.join(".trellis/scripts").exists());
    for (name, bytes) in &initial {
        assert!(
            ![".exe", ".dll", ".py", ".dylib", ".so", ".pyc"]
                .iter()
                .any(|s| name.ends_with(s)),
            "{name}"
        );
        assert!(
            !bytes.starts_with(b"MZ")
                && !bytes.starts_with(b"\x7fELF")
                && !bytes.starts_with(b"\xcf\xfa\xed\xfe"),
            "{name}"
        );
        let text = String::from_utf8_lossy(bytes);
        assert!(
            !text.contains(".trellis/scripts/") && !python_invocation(&text),
            "{name}"
        );
    }
    assert!(invoke(root, &["update", "--dry-run"]).contains("Already up to date!"));
    invoke(root, &["update"]);
    assert!(initial == tree(root), "update changed {root:?}");
    initial
}
fn commands(value: &Value, out: &mut BTreeSet<String>) {
    match value {
        Value::Array(arr) => {
            for item in arr {
                commands(item, out)
            }
        }
        Value::Object(map) => {
            for (k, v) in map {
                if matches!(k.as_str(), "command" | "bash" | "powershell")
                    && v.as_str().is_some_and(|s| s.starts_with("trellis hook "))
                {
                    out.insert(v.as_str().unwrap().to_owned());
                } else {
                    commands(v, out)
                }
            }
        }
        _ => {}
    }
}
fn session(root: &Path, host: &str, task: Option<&str>) -> String {
    let data = parse(&event(
        root,
        &["hook", "session-start", "--platform", host],
        json!({}),
    ));
    let text = data["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(!text.contains("Phase Index") && !text.contains("<workflow-state>"));
    if let Some(alias) = data.get("additional_context") {
        assert_eq!(alias, text)
    }
    assert!(text.chars().count() < 2000);
    for part in [
        "Git:",
        "Active tasks:",
        "Journal:",
        "guides/index.md",
        "1.1",
        "2.1",
        "2.2",
        "3.3",
    ] {
        assert!(text.contains(part), "{text}")
    }
    assert!(text.contains(&format!(
        "trellis context --mode phase --step <step> --platform {host}"
    )));
    if host == "pi" {
        assert_eq!(data["taskDir"], json!(task));
        let state = data["workflowState"].as_str().unwrap();
        assert!(
            state.contains("<workflow-state>") && state.contains(task.unwrap_or("Status: no_task"))
        );
    }
    text.to_owned()
}

#[test]
fn isolated_workspace() {
    let fixture = Fixture::new();
    let root = fixture.project("共享 project");
    let r = root.as_path();
    for args in [
        &["init", "pi", "unknown"][..],
        &["init", "--cursor", "--yes"],
        &["init", "--windsurf", "--yes"],
        &["hook", "inject-workflow-state", "--platform", "gemini"],
        &["context", "--mode", "phase", "--platform", "kiro"],
    ] {
        assert_eq!(
            common::output(cli(r).args(args), 25, false).status.code(),
            Some(2)
        );
        assert!(tree(r).is_empty())
    }
    invoke(
        r,
        &[
            "init",
            "--yes",
            "--user",
            "alice",
            "--codex",
            "--droid",
            "--pi",
            "--claude",
            "--with-statusline",
        ],
    );
    let initial = inspect(r);
    let idle = parse(&event(
        r,
        &["hook", "inject-workflow-state", "--platform", "codex"],
        json!({}),
    ));
    let notice = idle["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    for s in [
        "do not ask about tasks or create one unless requested",
        "low-risk",
        "ask once",
        "this session until requested",
        "Task creation does not authorize implementation",
    ] {
        assert!(notice.contains(s))
    }
    assert!(!notice.contains("ask only whether"));
    for path in [
        ".agents/skills/trellis-start/SKILL.md",
        ".pi/prompts/trellis-start.md",
    ] {
        let s = String::from_utf8_lossy(&initial[path]);
        assert!(
            s.contains("Request Triage")
                && !s.contains("ask only whether")
                && s.contains("trellis context")
        );
    }
    for (host, path) in [
        ("droid", ".factory/settings.json"),
        ("claude", ".claude/settings.json"),
    ] {
        let settings: Value = serde_json::from_slice(&initial[path]).unwrap();
        let hooks = &settings["hooks"];
        let kinds = ["startup", "resume", "clear", "compact", "fork"];
        // Count literal alternatives only after excluding wildcard or regex matchers.
        for hook in hooks["SessionStart"].as_array().unwrap() {
            assert!(hook["matcher"]
                .as_str()
                .unwrap()
                .split('|')
                .all(|event| kinds.contains(&event)));
        }
        for kind in kinds {
            if kind == "fork" && host == "droid" {
                continue;
            }
            let mut matches = hooks["SessionStart"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|h| h["matcher"].as_str().unwrap().split('|').any(|s| s == kind));
            assert_eq!(
                matches.next().unwrap()["hooks"][0]["command"],
                format!("trellis hook session-start --platform {host}")
            );
            assert!(matches.next().is_none())
        }
        if host == "claude" {
            let mut found = BTreeSet::new();
            commands(&hooks["UserPromptSubmit"], &mut found);
            assert!(found.contains("trellis hook inject-workflow-state --platform claude"))
        }
    }
    assert_eq!(invoke(r, &["developer", "get"]), "alice");
    assert!(!r.join(".trellis/.developer").exists());
    assert!(!fs::read_to_string(r.join(".trellis/.gitignore"))
        .unwrap()
        .contains("__pycache__"));
    let device = PathBuf::from(invoke(r, &["local-state"]));
    assert_eq!(
        device.parent().unwrap(),
        fixture.0.path().join("device-state")
    );
    assert!(
        invoke(r, &["context", "--mode", "phase", "--platform", "codex"]).contains("Phase Index")
    );
    let task = invoke(
        r,
        &[
            "task",
            "create",
            "Native task",
            "-d",
            "Portable project",
            "--no-start",
        ],
    );
    for role in ["implement", "check"] {
        invoke(r, &["task", "add-context", &task, role, WORKFLOW, "test"]);
    }
    invoke(r, &["task", "validate", &task]);
    let hosts = ["codex", "droid", "claude", "pi"];
    for host in hosts {
        let s = session(r, host, None);
        assert!(s.contains("No active task") && !s.contains("Native task"))
    }
    invoke(r, &["task", "start", &task]);
    assert_eq!(invoke(r, &["task", "current"]), task);
    for host in hosts {
        let s = session(r, host, Some(&task));
        assert!(s.contains("Native task") && s.contains(&task));
        assert!(event(
            r,
            &["hook", "inject-workflow-state", "--platform", host],
            json!({})
        )
        .contains("<workflow-state>"));
    }
    assert!(event(r, &HOOK, json!({})).is_empty());
    for host in ["codex", "claude", "droid"] {
        let prompt = ["hook", "inject-workflow-state", "--platform", host];
        let start = ["hook", "session-start", "--platform", host];
        for source in ["resume", "clear", "startup"] {
            event(r, &start, json!({"source":source}));
            assert!(event(r, &prompt, json!({"prompt":"no-trellis"})).is_empty());
            assert!(event(r, &prompt, json!({})).contains("UserPromptSubmit"));
            for _ in 0..9 {
                assert!(event(r, &prompt, json!({})).is_empty());
            }
        }
        assert!(event(r, &start, json!({"source":"compact"})).contains("Status: in_progress"));
        assert!(event(r, &prompt, json!({})).is_empty());
        let in_session = |id: &str| run(cli(r).args(prompt).env("TRELLIS_CONTEXT_ID", id));
        assert!(in_session("another").contains("Status: no_task"));
        assert!(event(r, &prompt, json!({})).is_empty());
        for _ in 0..2 {
            assert!(!in_session("").is_empty());
        }
    }
    invoke(r, &["hook", "session-start", "--platform", "claude"]);
    assert!(input(cli(r).args(HOOK), "bad").is_empty());
    assert!(event(r, &HOOK, json!({"prompt":"No-Trellis"})).is_empty());
    assert!(!event(r, &HOOK, json!({"prompt":"no-trellis-other"})).is_empty());
    assert!(input(cli(r).args(HOOK).env("TRELLIS_DISABLE_HOOKS", "1"), "{}").is_empty());
    let agent = parse(&event(
        r,
        &["hook", "inject-subagent-context", "--platform", "codex"],
        json!({"agent_type":"trellis-implement"}),
    ));
    let body = agent["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(body.contains("--task") && !body.contains("Portable project"));
    let explicit = event(
        r,
        &["hook", "inject-subagent-context", "--platform", "codex"],
        json!({"agent_type":"trellis-implement","prompt":format!("Active task: {task}")}),
    );
    assert!(explicit.contains("Portable project") && explicit.contains("workflow.md"));
    assert!(invoke(r, &["hook", "statusline", "--platform", "claude"]).contains("Native task"));
    invoke(
        r,
        &[
            "session",
            "add",
            "--title",
            "Portable journal",
            "--no-commit",
        ],
    );
    let journal = ".trellis/workspace/alice/journal-1.md";
    assert!(fs::read_to_string(r.join(journal))
        .unwrap()
        .contains("Portable journal"));
    let hit = parse(&invoke(
        r,
        &["mem", "search", "portable journal", "--limit", "1"],
    ));
    assert!(
        hit["text"].as_str().unwrap().contains("Portable journal")
            && hit["path"].as_str().unwrap().contains("alice")
    );
    let post = parse(&invoke(r, &["channel", "post", "设备", "first message"]));
    let second = |dir: &Path, args: &[&str]| {
        run(cli(dir)
            .args(args)
            .env("TRELLIS_CONTEXT_ID", "codex_second"))
    };
    assert_eq!(parse(&second(r, &["channel", "messages", "设备"])), post);
    assert!(invoke(r, &["context", "--mode", "default"]).contains("Native task"));
    assert!(
        !fs::read_to_string(r.join(".agents/skills/trellis-channel/SKILL.md"))
            .unwrap()
            .contains("trellis channel spawn")
    );
    assert!(!r.join(".trellis/.runtime").exists());
    for d in ["sessions", "channels"] {
        assert!(device.join(".runtime").join(d).is_dir());
    }
    let other = fixture.project("other");
    copy(&other, &tree(r));
    invoke(&other, &["developer", "init", "bob"]);
    second(&other, &["task", "bind", &task]);
    assert_eq!(second(&other, &["task", "current"]), task);
    assert_eq!(invoke(&other, &["developer", "get"]), "bob");
    assert!(fs::read_to_string(other.join(journal))
        .unwrap()
        .contains("Portable journal"));
    assert!(invoke(&other, &["update", "--dry-run"]).contains("Already up to date!"));
    let snap = tree(&other);
    assert!(initial
        .iter()
        .all(|(k, v)| !shared(k) || snap.get(k) == Some(v)));
    assert!(!other.join(".trellis/.runtime/channels").exists());
    second(
        &other,
        &["session", "add", "--title", "Second device", "--no-commit"],
    );
    let bob = ".trellis/workspace/bob";
    copy(&r.join(bob), &tree(&other.join(bob)));
    assert_eq!(invoke(r, &["developer", "get"]), "alice");
    assert_eq!(invoke(r, &["task", "current"]), task);
    assert!(invoke(r, &["mem", "search", "Second device"]).contains("Second device"));
    let version = r.join(".trellis/.version");
    let saved = fs::read(&version).unwrap();
    fs::write(&version, "999.0.0").unwrap();
    let before = tree(r);
    assert!(invoke(r, &["update"]).contains("blocked") && before == tree(r));
    fs::write(version, saved).unwrap();
    fs::write(r.join(WORKFLOW), "other device changes").unwrap();
    invoke(r, &["update", "--create-new"]);
    assert_eq!(fs::read(r.join(WORKFLOW)).unwrap(), b"other device changes");
    assert_eq!(
        fs::read(r.join(WORKFLOW).with_extension("md.new")).unwrap(),
        initial[WORKFLOW]
    );
    #[cfg(unix)]
    let from_path = || {
        let mut command = Command::new("trellis");
        common::isolate(&mut command, r);
        command
            .env("PATH", fixture.0.path().join("bin"))
            .arg("--version");
        command
    };
    #[cfg(unix)]
    assert!(run(&mut from_path()).starts_with("trellis "));
    fs::rename(cli(r).get_program(), fixture.0.path().join("bin/disabled")).unwrap();
    #[cfg(unix)]
    assert_eq!(
        from_path().output().unwrap_err().kind(),
        std::io::ErrorKind::NotFound
    );
    assert!(cli(r).output().is_err());
}

#[cfg(unix)]
fn interactive_init(root: &Path, answer: &[u8]) {
    use std::os::fd::FromRawFd;
    let (mut master, mut slave) = (-1, -1);
    // SAFETY: openpty fills two distinct owned descriptors on success; defaults are null.
    let (mut writer, tty) = unsafe {
        assert_eq!(
            libc::openpty(
                &mut master,
                &mut slave,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut()
            ),
            0
        );
        (fs::File::from_raw_fd(master), fs::File::from_raw_fd(slave))
    };
    writer.write_all(answer).unwrap();
    let out = common::output(
        cli(root)
            .arg("init")
            .stdin(tty.try_clone().unwrap())
            .stderr(tty),
        10,
        true,
    );
    assert!(out.status.success(), "{out:?}");
}
#[test]
fn platform_selection_and_local_changes() {
    let f = Fixture::new();
    let dir = f.project("positional");
    let root = dir.as_path();
    assert!(invoke(root, &["init"]).contains("Platforms: codex."));
    let hooks = root.join(".codex/hooks.json");
    let original = fs::read(&hooks).unwrap();
    let custom = br#"{"custom":true}"#;
    fs::write(&hooks, custom).unwrap();
    assert!(invoke(root, &["init", "codex", "pi"]).contains("Platforms: codex, pi."));
    assert_eq!(fs::read(&hooks).unwrap(), custom);
    assert!(invoke(root, &["init", "pi", "--droid", "--pi", "--yes"])
        .contains("Platforms: codex, droid, pi."));
    assert_eq!(fs::read(&hooks).unwrap(), custom);
    #[cfg(unix)]
    {
        interactive_init(root, b"\n");
        assert_eq!(fs::read(&hooks).unwrap(), custom);
        interactive_init(root, b"y\n");
        assert_eq!(fs::read(&hooks).unwrap(), original);
        fs::write(&hooks, custom).unwrap();
    }
    invoke(root, &["init", "--codex", "--force"]);
    assert_eq!(fs::read(hooks).unwrap(), original);
    let local = f.project("local");
    fs::create_dir(local.join(".pi")).unwrap();
    let settings = local.join(".pi/settings.json");
    fs::write(&settings, custom).unwrap();
    assert!(invoke(&local, &["init", "pi"]).contains("Platforms: pi."));
    assert_eq!(fs::read(settings).unwrap(), custom);
    assert!(!local.join(".codex").exists());
    assert!(invoke(&local, &["init", "--help"]).contains("--antigravity"));
    for (first, second) in [("codex", "antigravity"), ("antigravity", "codex")] {
        let root = f.project(&format!("first-{first}"));
        fs::create_dir_all(root.join(".agents/rules")).unwrap();
        fs::write(root.join(".agents/rules/custom.md"), "local").unwrap();
        let hooks = root.join(".agents/hooks.json");
        fs::write(&hooks, br#"{"custom":{}}"#).unwrap();
        assert!(invoke(&root, &["init", &format!("--{first}"), "--yes"])
            .contains(&format!("Platforms: {first}.")));
        let skills = || {
            let mut files = tree(&root);
            files.retain(|s, _| s == "AGENTS.md" || s.starts_with(".agents/skills/"));
            files
        };
        let original = skills();
        let instructions = String::from_utf8_lossy(&original["AGENTS.md"]).to_ascii_lowercase();
        assert!(!instructions.contains("codex") && !instructions.contains("antigravity"));
        for name in ["start", "continue"] {
            let text = String::from_utf8_lossy(
                &original[&format!(".agents/skills/trellis-{name}/SKILL.md")],
            );
            assert!(
                text.contains("--platform <platform>")
                    && !text.contains("--platform codex")
                    && !text.contains("--platform antigravity")
            );
        }
        let output = invoke(&root, &["init", second, "--yes"]);
        let actual = output
            .split_once("Platforms: ")
            .unwrap()
            .1
            .split('.')
            .next()
            .unwrap()
            .split(", ")
            .collect::<BTreeSet<_>>();
        assert_eq!(actual, BTreeSet::from([first, second]));
        assert!(original == skills());
        inspect(&root);
        assert_eq!(fs::read(hooks).unwrap(), br#"{"custom":{}}"#);
    }
    let root = f.project("legacy-skills");
    let agent = root.join(".agent");
    fs::create_dir_all(agent.join("skills/trellis-start")).unwrap();
    fs::write(agent.join("skills/trellis-start/SKILL.md"), "local").unwrap();
    invoke(&root, &["init", "--antigravity", "--yes"]);
    assert!(root.join(".agents/skills/trellis-start/SKILL.md").is_file());
    inspect(&root);
    assert_eq!(
        tree(&agent),
        Tree::from([("skills/trellis-start/SKILL.md".into(), b"local".to_vec())])
    );
}

#[test]
fn all_hosts_and_shared_digest() {
    let bundle: Value = serde_json::from_reader(GzDecoder::new(
        &include_bytes!("../../trellis-core/assets/templates.json.gz")[..],
    ))
    .unwrap();
    assert_eq!(
        bundle["portable"]["platforms"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<BTreeSet<_>>(),
        BTreeSet::from(HOSTS)
    );
    let f = Fixture::new();
    let base = f.0.path();
    let mut digests = BTreeMap::new();
    let mut all = BTreeSet::new();
    for host in HOSTS {
        let r = f.project(host);
        assert!(
            invoke(&r, &["init", host, "--user", "alice"]).contains(&format!("Platforms: {host}."))
        );
        let before = tree(&r);
        invoke(
            &r,
            &["init", "--yes", "--user", "alice", &format!("--{host}")],
        );
        assert!(before == tree(&r));
        let files = inspect(&r);
        if matches!(host, "pi" | "droid") {
            assert!(files.contains_key(".agents/skills/trellis-finish-work/SKILL.md"));
            assert!(
                !files.contains_key(".factory/commands/trellis/finish-work.md")
                    && !files.contains_key(".pi/prompts/trellis-finish-work.md")
            );
        }
        for (k, bytes) in files {
            if shared(&k) {
                digests.insert(format!("{host}/{k}"), hash(&bytes));
            }
            if k.ends_with(".json") {
                commands(&serde_json::from_slice(&bytes).unwrap(), &mut all);
            }
        }
    }
    let bytes = serde_json::to_vec_pretty(&digests).unwrap();
    let digest = hash(&bytes);
    if option_env!("TRELLIS_TEST_BIN").is_some() {
        assert_eq!(digest, include_str!("shared.sha256").trim());
    }
    println!("Shared SHA-256 {digest}");
    let cross = |r: &Path| run(cli(r).args(HOOK).env("TRELLIS_CONTEXT_ID", "cross-project"));
    for host in ["claude", "droid", "claude"] {
        let r = base.join(host);
        assert!(!cross(&r).is_empty() && cross(&r).is_empty());
    }
    let r = base.join("claude");
    let record = base
        .join("device-state/workflow-state/v1/claude")
        .join(format!("{}.json", hash(b"cross-project")));
    fs::write(&record, "corrupt").unwrap();
    assert!(!cross(&r).is_empty());
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        fs::remove_file(&record).unwrap();
        let sentinel = base.join("sentinel");
        fs::write(&sentinel, "keep").unwrap();
        symlink(&sentinel, record).unwrap();
        assert!(!cross(&r).is_empty() && !cross(&r).is_empty());
        assert_eq!(fs::read(sentinel).unwrap(), b"keep");
        let alias = base.join("alias-root");
        symlink(&r, &alias).unwrap();
        assert!(!run(cli(&r)
            .args(HOOK)
            .env("TRELLIS_CONTEXT_ID", "aliased-home")
            .env("TRELLIS_STATE_HOME", alias.join("leaked_state")))
        .is_empty());
        assert!(!r.join("leaked_state").exists());
    }
    assert_eq!(all.len(), 12);
    for line in all {
        let args = line.split_whitespace().skip(1).collect::<Vec<_>>();
        let host = args[args.iter().position(|s| *s == "--platform").unwrap() + 1];
        let payload = json!({"session_id":"test","agent_type":"trellis-research","command":"trellis task current","tool_input":{"subagent_type":"trellis-research","prompt":"Project"}});
        let output = input(
            cli(&base.join(host)).args(args).env(
                "TRELLIS_CONTEXT_ID",
                format!("smoke_{}", hash(line.as_bytes())),
            ),
            &payload.to_string(),
        );
        if line.contains("inject-shell-session-context")
            || (line.contains("inject-subagent-context") && host != "codex")
        {
            assert!(output.is_empty(), "{line}");
            continue;
        }
        if line.contains("inject-subagent-context") {
            assert!(output.contains("--task"));
        }
        assert!(!output.is_empty(), "{line}");
        if !line.contains("statusline") {
            parse(&output);
        }
    }
    antigravity(&base.join("antigravity"));
}

fn antigravity(root: &Path) {
    for p in [".codex", ".agents/rules", ".agent"] {
        assert!(!root.join(p).exists());
    }
    let codex = session(root, "codex", None);
    assert!(codex.contains(".codex/agents/") && !codex.contains("/trellis-start"));
    let config: Value =
        serde_json::from_slice(&fs::read(root.join(".agents/hooks.json")).unwrap()).unwrap();
    let call = |name: &str, id: &str, body: Value| {
        let line = config["trellis"][name][0]["command"].as_str().unwrap();
        input(
            cli(root)
                .args(line.split_whitespace().skip(1))
                .env("TRELLIS_CONTEXT_ID", id),
            &body.to_string(),
        )
    };
    let id = "antigravity_demo";
    for (name, expected) in [
        ("SessionStart", "--platform antigravity"),
        ("PreInvocation", "<workflow-state>"),
    ] {
        let response = parse(&call(
            name,
            id,
            json!({"conversationId":"demo","invocationNum":0,"lastUserInput":"hello"}),
        ));
        let message = response["injectSteps"][0]["systemMessage"]["systemMessage"]
            .as_str()
            .unwrap();
        assert!(message.contains(expected));
        if name == "SessionStart" {
            assert!(message.contains("Run steps inline") && !message.contains(".codex/agents/"));
        }
    }
    let invoke_seq = |seq: Option<u32>| {
        call(
            "PreInvocation",
            id,
            json!({"conversationId":"demo","invocationNum":seq}),
        )
    };
    for i in [1, 2] {
        assert!(invoke_seq(Some(i)).is_empty())
    }
    for i in [Some(4), Some(0), None, None] {
        assert!(!invoke_seq(i).is_empty())
    }
    let task = run(cli(root)
        .args(["task", "create", "AG probe", "-d", "test"])
        .env("TRELLIS_CONTEXT_ID", id));
    let record = root.join(task).join("task.json");
    let saved = fs::read(&record).unwrap();
    assert!(invoke_seq(Some(0)).contains("Status: planning"));
    fs::write(&record, "{").unwrap();
    for i in [1, 2] {
        assert!(invoke_seq(Some(i)).contains("Status: task_error"))
    }
    fs::write(record, saved).unwrap();
    assert!(invoke_seq(Some(3)).contains("Status: planning"));
    assert!(invoke_seq(Some(4)).is_empty());
    assert!(!call(
        "PreInvocation",
        "antigravity_other",
        json!({"conversationId":"other"})
    )
    .is_empty());
    assert!(call("PreInvocation", id, json!({"lastUserInput":"no-trellis"})).is_empty());
}

#[test]
fn dispatch_matrix() {
    let f = Fixture::new();
    let r = f.project("mixed-dispatch");
    let mut flags = vec!["init", "--user", "alice", "--yes"];
    flags.extend(HOSTS);
    invoke(&r, &flags);
    let cfg = r.join(".trellis/config.yaml");
    fs::write(&cfg, "codex:\n  dispatch_mode: ' INLINE '\n").unwrap();
    let task = invoke(
        &r,
        &["task", "create", "Mixed", "-d", "Verify platform selection"],
    );
    assert!(r.join(&task).join("implement.jsonl").is_file());
    for extra in [&[][..], &["--platform", "claude"]] {
        assert!(
            fail(cli(&r).args(["task", "start", &task]).args(extra)).contains("implement.jsonl")
        );
        let record = fs::read_to_string(r.join(&task).join("task.json")).unwrap();
        assert_eq!(parse(&record)["status"], "planning");
    }
    invoke(&r, &["task", "start", &task, "--platform", "codex"]);
    for host in HOSTS {
        for val in [
            "auto",
            "sub-agent",
            "' INLINE '",
            "bogus",
            "false",
            "''",
            "null",
        ] {
            fs::write(&cfg, format!("{host}:\n  dispatch_mode: {val}\n")).unwrap();
            let inline = host == "antigravity" || !matches!(val, "auto" | "sub-agent" | "null");
            let phase = |step| {
                invoke(
                    &r,
                    &[
                        "context",
                        "--mode",
                        "phase",
                        "--step",
                        step,
                        "--platform",
                        host,
                    ],
                )
            };
            assert_eq!(
                phase("2.1").contains("Spawn the implement sub-agent"),
                !inline
            );
            assert!(phase("1.4").contains(&format!("task start <task-dir> --platform {host}")));
            invoke(&r, &["hook", "session-start", "--platform", host]);
            let state = event(
                &r,
                &["hook", "inject-workflow-state", "--platform", host],
                json!({"conversationId":"dispatch","invocationNum":0}),
            );
            assert_eq!(
                state.contains("Do not dispatch implement"),
                inline,
                "{host} {val} {state}"
            );
            if host == "pi" {
                let data = parse(&invoke(&r, &["hook", "session-start", "--platform", host]));
                assert_eq!(
                    data["dispatchMode"],
                    if inline { "inline" } else { "sub-agent" }
                );
            }
        }
    }
    fs::write(
        &cfg,
        HOSTS
            .map(|s| format!("{s}:\n  dispatch_mode: inline\n"))
            .concat(),
    )
    .unwrap();
    let t = invoke(&r, &["task", "create", "Inline", "-d", "No manifests"]);
    assert!(!fs::read_dir(r.join(&t)).unwrap().any(|f| f
        .unwrap()
        .path()
        .extension()
        .is_some_and(|e| e == "jsonl")));
    invoke(&r, &["task", "start", &t, "--platform", "antigravity"]);
    fs::write(r.join(WORKFLOW), "# Custom workflow").unwrap();
    fs::write(cfg, "codex:\n  dispatch_mode: bogus\n").unwrap();
    assert!(parse(&invoke(
        &r,
        &["hook", "inject-workflow-state", "--platform", "codex"]
    ))["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap()
        .contains("implementation.\ncodex.dispatch_mode:"));
}

#[test]
fn parent_context_and_notice_refresh() {
    let f = Fixture::new();
    let r = &f.project("parent-refresh");
    invoke(r, &["init", "codex", "--user", "qa"]);
    let p = invoke(
        r,
        &[
            "task",
            "create",
            "Parent",
            "--slug",
            "父任务",
            "-d",
            "purpose",
        ],
    );
    let pi = || {
        parse(&event(
            r,
            &["hook", "session-start", "--platform", "pi"],
            json!({}),
        ))
    };
    assert!(pi().get("parentRevision").is_none());
    let c = invoke(
        r,
        &["task", "create", "Child", "-d", "goal", "--parent", &p],
    );
    let prd = format!("{p}/prd.md");
    let file = r.join(&prd);
    fs::write(&file, "parent-a").unwrap();
    let header = format!("Parent: {prd}");
    for role in ["implement", "check"] {
        invoke(r, &["task", "add-context", &c, role, "AGENTS.md", "spec"]);
    }
    let load = |role| {
        parse(&invoke(
            r,
            &[
                "context",
                "--mode",
                "agent",
                "--role",
                role,
                "--platform",
                "codex",
                "--json",
                "--task",
                &c,
            ],
        ))
    };
    for role in ["implement", "check", "research"] {
        let data = load(role);
        assert_eq!(data["complete"], true, "{}", data["omitted"]);
        let body = data["body"].as_str().unwrap();
        assert_eq!(body.lines().nth(1), Some("<!-- trellis-hook-injected -->"));
        assert_eq!(body.lines().nth(2), Some(header.as_str()));
        assert!(!body.contains("parent-a"));
    }
    let cfg = r.join(".trellis/config.yaml");
    let size = load("implement")["body"].as_str().unwrap().len();
    for limit in [size, size - 1, 96, 4] {
        fs::write(
            &cfg,
            format!("context_injection:\n  max_total_bytes: {limit}\n"),
        )
        .unwrap();
        let data = load("implement");
        let body = data["body"].as_str().unwrap();
        assert!(body.len() <= limit && !body.contains('�'));
        assert_eq!(data["complete"], limit == size);
        if limit == 4 {
            assert!(data["omitted"]
                .as_array()
                .unwrap()
                .iter()
                .any(|item| item["path"] == prd));
        }
    }
    fs::write(&cfg, "{}").unwrap();
    assert_eq!(pi()["parentRevision"], hash(b"parent-a"));
    let notify = || event(r, &HOOK, json!({}));
    assert!(notify().contains(&header));
    assert!(notify().is_empty());
    fs::write(&file, "parent-b").unwrap();
    assert!(notify().contains(&header));
    assert!(notify().is_empty());
    assert_eq!(pi()["parentRevision"], hash(b"parent-b"));
    let compact = event(
        r,
        &["hook", "session-start", "--platform", "claude"],
        json!({"source":"compact"}),
    );
    assert!(compact.contains(&header));
    assert!(notify().is_empty());
    let ag = |n| {
        event(
            r,
            &["hook", "inject-workflow-state", "--platform", "antigravity"],
            json!({"conversationId":"demo","invocationNum":n}),
        )
    };
    assert!(ag(0).contains(&header));
    assert!(ag(1).is_empty());
    fs::remove_file(&file).unwrap();
    assert!(ag(2).contains("Pause related writes"));
    assert!(ag(3).is_empty());
    assert!(notify().contains("Pause related writes"));
    assert_eq!(pi()["parentRevision"], "unavailable");
    assert_eq!(load("research")["complete"], false);
    fs::write(&file, "parent-b").unwrap();
    assert!(notify().contains("Review the current parent requirements"));
    assert!(ag(4).contains(&header));
    assert!(ag(5).is_empty());
    assert!(session(r, "codex", Some(&c)).contains(&header));
    let state =
        f.0.path()
            .join("device-state/workflow-state/v1/claude")
            .join(format!("{}.json", hash(b"codex_test")));
    let cached = parse(&fs::read_to_string(&state).unwrap());
    assert_eq!(cached["v"], 1);
    assert!(cached.get("parentRevision").is_none());
    fs::write(&state, "{").unwrap();
    assert!(notify().contains(&header));
    assert!(notify().is_empty());
}

#[test]
fn shell_session_tickets_do_not_authorize_commands() {
    let f = Fixture::new();
    let r = &f.project("tickets");
    invoke(r, &["init", "droid", "--user", "qa"]);
    let tickets = PathBuf::from(invoke(r, &["local-state"])).join(".runtime/shell-tickets");
    for payload in [
        json!({"command":"trellis task current"}),
        json!({"tool_input":{"command":"trellis task current"}}),
    ] {
        assert!(event(
            r,
            &[
                "hook",
                "inject-shell-session-context",
                "--platform",
                "droid"
            ],
            payload
        )
        .is_empty());
    }
    let files = fs::read_dir(tickets).unwrap();
    assert_eq!(files.count(), 2);
}

#[test]
fn parent_must_have_text_and_reciprocal_link() {
    let f = Fixture::new();
    let r = &f.project("parent-input");
    invoke(r, &["init", "codex", "--user", "qa"]);
    let p = invoke(r, &["task", "create", "Parent", "-d", "test"]);
    let child = invoke(
        r,
        &["task", "create", "Child", "-d", "test", "--parent", &p],
    );
    let record = r.join(&p).join("task.json");
    let prd = r.join(&p).join("prd.md");
    let pi = || {
        parse(&event(
            r,
            &["hook", "session-start", "--platform", "pi"],
            json!({}),
        ))
    };
    let check = || {
        assert_eq!(pi()["parentRevision"], "unavailable");
        let result = parse(&invoke(
            r,
            &[
                "context",
                "--mode",
                "agent",
                "--role",
                "research",
                "--platform",
                "codex",
                "--task",
                &child,
                "--json",
            ],
        ));
        assert_eq!(result["complete"], false);
        assert_eq!(result["omitted"][0]["reason"], "unreadable");
        assert!(!result["body"]
            .as_str()
            .unwrap()
            .contains("<!-- trellis-hook-injected -->"));
    };
    for bytes in [
        b"   \n".as_slice(),
        b"binary\0text",
        b"text\xff",
        b"tail\xe4",
    ] {
        fs::write(&prd, bytes).unwrap();
        check();
    }
    let long = format!("{}任务{}", " ".repeat(8191), " ".repeat(8192));
    fs::write(&prd, &long).unwrap();
    assert_eq!(pi()["parentRevision"], hash(long.as_bytes()));
    let mut parent: Value = serde_json::from_slice(&fs::read(&record).unwrap()).unwrap();
    parent["children"] = json!([]);
    fs::write(record, parent.to_string()).unwrap();
    check();
}
