mod local;
use clap::{Args, Parser, Subcommand};
use serde_json::json;
use std::{
    env,
    io::{IsTerminal, Write},
    process::Command,
};

#[derive(Parser)]
#[command(name = "trellis", version, about = "Trellis native workspace CLI")]
struct Cli {
    #[command(subcommand)]
    command: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Install from an extracted, signed release archive for the current user.
    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    Install {
        /// Independently trusted Ed25519 public key (defaults to the official release key).
        #[arg(long)]
        key: Option<String>,
    },
    /// Remove the current user's managed installation.
    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    Uninstall,
    /// Check an offline signed update or rollback copy. Pass --yes to install.
    Upgrade {
        #[arg(long)]
        package: Option<std::path::PathBuf>,
        #[arg(long)]
        key: Option<String>,
        #[arg(long)]
        rollback: Option<String>,
        #[arg(long)]
        bin_dir: Option<std::path::PathBuf>,
        #[arg(long)]
        yes: bool,
    },
    /// Verify a native migration backup and optionally restore it.
    RestoreMigration {
        backup: String,
        #[arg(long)]
        sha256: String,
        #[arg(long)]
        yes: bool,
    },
    /// Inspect legacy script ownership without modifying the project.
    MigrationCheck,
    /// Show the device-local project directory or import legacy identity and sessions.
    LocalState {
        #[arg(long)]
        import: bool,
    },
    /// Report CLI, workspace format and workflow versions.
    Version {
        #[arg(long)]
        json: bool,
    },
    /// Search project journals locally.
    Mem {
        #[command(subcommand)]
        command: local::Mem,
    },
    /// Exchange messages between local sessions in this project.
    Channel {
        #[command(subcommand)]
        command: local::Channel,
    },
    /// Read a platform event on stdin and emit its native response.
    Hook {
        #[arg(value_parser=["session-start","inject-workflow-state","inject-subagent-context","inject-shell-session-context","statusline"])]
        event: String,
        #[arg(long,value_parser=trellis_core::project::PLATFORMS)]
        platform: String,
    },
    /// Optional Linearis integration for TASK_JSON_PATH lifecycle hooks.
    Linear {
        #[arg(value_parser=["create","start","archive","sync"])]
        event: String,
    },
    /// Inspect, switch, update or restore this project's workflow only.
    Workflow {
        /// Show the active workflow and the available templates (offline by default).
        #[arg(long, conflicts_with_all = ["template", "update", "rollback", "create_new", "force"])]
        list: bool,
        /// Select native, upstream, or a registry workflow ID.
        #[arg(long, conflicts_with_all = ["update", "rollback"])]
        template: Option<String>,
        /// Git registry (file://, https:// or gh:owner/repo, optionally #branch or #tag).
        #[arg(
            long,
            visible_alias = "marketplace",
            alias = "source",
            conflicts_with = "rollback"
        )]
        workflow_source: Option<String>,
        /// Refresh the selected workflow without updating the workspace.
        #[arg(long, conflicts_with = "rollback")]
        update: bool,
        /// Restore the previous selection and workflow from the local backup.
        #[arg(long)]
        rollback: bool,
        /// Show the planned change without writing any project files.
        #[arg(long, conflicts_with = "create_new")]
        dry_run: bool,
        /// Write only .trellis/workflow.md.new.
        #[arg(long, conflicts_with = "force")]
        create_new: bool,
        /// Replace local workflow edits, keeping a rollback copy.
        #[arg(short, long)]
        force: bool,
    },
    /// Apply conflict-free project updates. Use --dry-run to preview.
    Update {
        /// Skip the persistent backup for ordinary, conflict-free updates.
        #[arg(long, conflicts_with_all = [
            "force", "migrate", "skip_all", "create_new", "allow_downgrade"
        ])]
        no_backup: bool,
        #[arg(long)]
        dry_run: bool,
        #[arg(short, long)]
        force: bool,
        #[arg(short, long)]
        skip_all: bool,
        #[arg(short = 'n', long)]
        create_new: bool,
        /// Migrate a legacy workspace from version 0.6.17 or earlier.
        #[arg(long)]
        migrate: bool,
        #[arg(long)]
        allow_downgrade: bool,
    },
    /// Initialize a project with the bundled Trellis templates.
    Init {
        /// Platforms to add (default: codex). May be combined with --pi, --codex, etc.
        #[arg(value_name = "PLATFORM", value_parser = trellis_core::project::PLATFORMS)]
        hosts: Vec<String>,
        /// Keep existing files without prompting.
        #[arg(short, long)]
        yes: bool,
        #[arg(short, long)]
        user: Option<String>,
        /// Replace existing Trellis-managed files without prompting.
        #[arg(short, long, conflicts_with = "skip_existing")]
        force: bool,
        /// Skip existing files without prompting.
        #[arg(short, long)]
        skip_existing: bool,
        #[arg(long, conflicts_with = "no_monorepo")]
        monorepo: bool,
        #[arg(long)]
        no_monorepo: bool,
        #[arg(short = 't', long)]
        template: Option<String>,
        #[arg(short = 'r', long)]
        registry: Option<String>,
        #[arg(long, conflicts_with = "overwrite")]
        append: bool,
        #[arg(long)]
        overwrite: bool,
        #[arg(long)]
        workflow: Option<String>,
        #[arg(long)]
        workflow_source: Option<String>,
        #[arg(long)]
        with_statusline: bool,
    },
    Session {
        #[command(subcommand)]
        command: Box<SessionCommand>,
    },
    Developer {
        #[command(subcommand)]
        command: DeveloperCommand,
    },
    Task {
        #[command(subcommand)]
        command: Box<TaskCommand>,
    },
    Context {
        #[command(flatten)]
        output: Output,
        #[arg(short,long,value_parser=["default","record","packages","phase","agent"])]
        mode: Option<String>,
        #[arg(long,value_parser=["implement","check","research"])]
        role: Option<String>,
        #[arg(long)]
        task: Option<String>,
        #[arg(long)]
        step: Option<String>,
        #[arg(long,value_parser=trellis_core::project::PLATFORMS)]
        platform: Option<String>,
    },
}

#[derive(Subcommand)]
enum DeveloperCommand {
    Get,
    Init { name: String },
}

#[derive(Subcommand)]
enum TaskCommand {
    AddContext {
        dir: String,
        file: String,
        path: String,
        reason: Option<String>,
    },
    ListContext {
        dir: String,
    },
    Validate {
        dir: String,
    },
    SetBranch {
        dir: String,
        branch: String,
    },
    SetBaseBranch {
        dir: String,
        base_branch: String,
    },
    SetScope {
        dir: String,
        scope: String,
    },
    SetMeta {
        dir: String,
        key: String,
        value: String,
    },
    AddSubtask {
        parent: String,
        child: String,
    },
    RemoveSubtask {
        parent: String,
        child: String,
    },
    Rename {
        name: String,
        new_slug: String,
        #[arg(long)]
        dry_run: bool,
    },
    ListArchive {
        month: Option<String>,
        #[arg(long)]
        json: bool,
    },
    Create {
        title: String,
        #[arg(short, long)]
        slug: Option<String>,
        #[arg(short, long)]
        description: String,
        #[arg(short, long)]
        assignee: Option<String>,
        #[arg(short, long, default_value = "P2")]
        priority: String,
        #[arg(long)]
        parent: Option<String>,
        #[arg(long)]
        package: Option<String>,
        #[arg(long)]
        base_branch: Option<String>,
        #[arg(long)]
        meta: Vec<String>,
        #[arg(long)]
        no_start: bool,
        #[arg(long)]
        force: bool,
    },
    Start {
        dir: String,
        #[arg(long)]
        allow_empty_context: bool,
        /// Apply this host's dispatch mode when checking context manifests.
        #[arg(long,value_parser=trellis_core::project::PLATFORMS)]
        platform: Option<String>,
    },
    Bind {
        dir: String,
    },
    Current {
        #[arg(long)]
        json: bool,
        #[arg(long)]
        source: bool,
    },
    Finish,
    Archive {
        name: String,
        #[arg(long)]
        no_commit: bool,
        #[arg(long)]
        skip_branch_validation: bool,
    },
    List {
        #[arg(short, long)]
        status: Option<String>,
        #[arg(short, long, conflicts_with = "assignee")]
        mine: bool,
        #[arg(long)]
        assignee: Option<String>,
        #[command(flatten)]
        output: Output,
    },
}

#[derive(Args)]
struct Output {
    #[arg(short, long)]
    json: bool,
}

#[derive(Subcommand)]
enum SessionCommand {
    Add {
        #[arg(long)]
        title: String,
        #[arg(long, default_value = "-")]
        commit: String,
        #[arg(long)]
        commit_subject: Vec<String>,
        #[arg(long, default_value = "Session summary was not supplied.")]
        summary: String,
        #[arg(long)]
        package: Option<String>,
        #[arg(long)]
        branch: Option<String>,
        #[arg(long)]
        change: Vec<String>,
        #[arg(long)]
        test: Vec<String>,
        #[arg(long)]
        next_step: Vec<String>,
        #[arg(long)]
        idempotency_key: Option<String>,
        #[arg(long)]
        no_commit: bool,
        #[arg(long, conflicts_with = "stdin")]
        content_file: Option<std::path::PathBuf>,
        #[arg(long)]
        stdin: bool,
    },
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    use clap::{CommandFactory, FromArgMatches};
    use trellis_core::project::{Bundle, Existing, Init};
    let cwd = env::current_dir()?;
    let cli = if env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("init")) {
        let bundle = Bundle::load()?;
        let platforms = bundle.platforms()?;
        let app = Cli::command().mut_subcommand("init", |mut cmd| {
            for &flag in &platforms {
                cmd = cmd.arg(
                    clap::Arg::new(flag.to_owned())
                        .long(flag.to_owned())
                        .action(clap::ArgAction::SetTrue),
                );
            }
            cmd
        });
        let matches = app.get_matches();
        let args = matches.subcommand_matches("init").ok_or("Expected init")?;
        let Action::Init {
            hosts,
            yes,
            user,
            force,
            skip_existing,
            monorepo,
            no_monorepo,
            template,
            registry,
            append,
            overwrite,
            workflow,
            workflow_source,
            with_statusline,
        } = Cli::from_arg_matches(&matches)?.command
        else {
            unreachable!()
        };
        let selected = platforms
            .into_iter()
            .filter(|flag| args.get_flag(flag) || hosts.iter().any(|host| host == flag))
            .collect();
        let mode = if monorepo {
            Some(true)
        } else if no_monorepo {
            Some(false)
        } else {
            None
        };
        let count = bundle.init(
            &cwd,
            Init {
                user,
                existing: if force {
                    Existing::Force
                } else if yes
                    || skip_existing
                    || !std::io::stdin().is_terminal()
                    || !std::io::stderr().is_terminal()
                {
                    Existing::Keep
                } else {
                    Existing::Ask
                },
                selected,
                monorepo: mode,
                sources: trellis_core::project::Sources {
                    template,
                    registry,
                    append,
                    overwrite,
                    workflow,
                    workflow_source,
                    with_statusline,
                },
            },
        )?;
        let configured = bundle.configured_platforms(&cwd)?;
        println!(
            "Initialized Trellis. Platforms: {}. Tracking {count} template files.",
            configured.join(", ")
        );
        return Ok(());
    } else {
        Cli::parse()
    };
    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    match &cli.command {
        Action::Install { key } => {
            return trellis_core::upgrade::installer::install(key.as_deref())
        }
        Action::Uninstall => return trellis_core::upgrade::installer::uninstall(),
        _ => {}
    }
    if let Action::Upgrade {
        package,
        key,
        rollback,
        bin_dir,
        yes,
    } = cli.command
    {
        println!(
            "{}",
            trellis_core::upgrade::upgrade(
                package.as_deref(),
                key.as_deref(),
                rollback.as_deref(),
                bin_dir.as_deref(),
                yes
            )?
        );
        return Ok(());
    }
    if let Action::Version { json } = cli.command {
        let root = cwd.ancestors().find(|p| p.join(".trellis").is_dir());
        let data = Bundle::load()?.versions(root)?;
        if json {
            println!("{data}");
        } else {
            println!(
                "trellis {}  workspace format {}  workflow {}",
                env!("CARGO_PKG_VERSION"),
                data["format"],
                data["workflow"].as_str().unwrap_or_default()
            );
            if root.is_some() {
                println!("Installed workspace {}", data["workspace"]);
            }
        }
        return Ok(());
    }
    if let Action::Update {
        no_backup,
        force,
        skip_all,
        create_new,
        migrate,
        allow_downgrade,
        dry_run,
    } = cli.command
    {
        let options = trellis_core::project::Preview {
            no_backup,
            force,
            skip_all,
            create_new,
            migrate,
            allow_downgrade,
        };
        if !cwd.join(".trellis").is_dir() {
            println!("Error: Trellis not initialized in this directory. Run 'trellis init' first.");
            return Ok(());
        }
        println!("{}", Bundle::load()?.update(&cwd, options, dry_run)?);
        return Ok(());
    }
    if let Action::Hook { event, platform } = cli.command {
        use std::io::{IsTerminal, Read};
        if env::var("TRELLIS_HOOKS").as_deref() == Ok("0")
            || env::var("TRELLIS_DISABLE_HOOKS").as_deref() == Ok("1")
        {
            return Ok(());
        }
        let mut bytes = vec![];
        if !std::io::stdin().is_terminal() {
            std::io::stdin()
                .take(4 * 1024 * 1024 + 1)
                .read_to_end(&mut bytes)?;
        }
        let payload = if bytes.is_empty() {
            json!({})
        } else {
            match serde_json::from_slice::<serde_json::Value>(&bytes) {
                Ok(v) if v.is_object() => v,
                _ => return Ok(()),
            }
        };
        let hinted = payload["cwd"]
            .as_str()
            .map(std::path::Path::new)
            .filter(|p| p.is_absolute());
        let Some(root) = cwd
            .ancestors()
            .chain(hinted.into_iter().flat_map(|p| p.ancestors()))
            .find(|p| p.join(".trellis").is_dir())
        else {
            return Ok(());
        };
        if env::var_os("TRELLIS_CONTEXT_ID").is_none() {
            if let Some(id) = [
                "session_id",
                "sessionId",
                "conversation_id",
                "conversationId",
                "thread_id",
            ]
            .iter()
            .find_map(|k| payload[k].as_str().filter(|id| !id.is_empty()))
            {
                env::set_var("TRELLIS_CONTEXT_ID", format!("{platform}_{id}"));
            }
        }
        let store = trellis_core::lifecycle::Store::open(root)?;
        if let Some(message) = store.platform_hook(&event, &platform, &payload)? {
            println!("{message}")
        }
        return Ok(());
    }
    let root = cwd
        .ancestors()
        .find(|p| p.join(".trellis").is_dir())
        .ok_or("No .trellis directory found")?;
    trellis_core::project::check_format(root)?;
    let developer = trellis_core::developer(root);
    let (context, output, status, owner) = match cli.command {
        Action::Workflow {
            list,
            template,
            workflow_source,
            update,
            rollback,
            dry_run,
            create_new,
            force,
        } => {
            use trellis_core::project::{WorkflowAction, WorkflowOptions};
            let action = if let Some(id) = template.as_deref() {
                WorkflowAction::Select(id)
            } else if rollback {
                WorkflowAction::Rollback
            } else if update || (!list && (dry_run || create_new)) {
                WorkflowAction::Update
            } else {
                if force {
                    return Err("--force requires --template, --update or --rollback".into());
                }
                WorkflowAction::List
            };
            let options = WorkflowOptions {
                action,
                source: workflow_source.as_deref(),
                dry_run,
                create_new,
                force,
            };
            println!("{}", Bundle::load()?.workflow(root, options)?);
            return Ok(());
        }
        Action::RestoreMigration {
            backup,
            sha256,
            yes,
        } => {
            println!(
                "{}",
                trellis_core::project::restore_migration(root, &backup, &sha256, yes)?
            );
            return Ok(());
        }
        Action::LocalState { import } => {
            if import {
                trellis_core::state::import(root)?;
            }
            println!("{}", trellis_core::state::base(root)?.display());
            return Ok(());
        }
        Action::MigrationCheck => {
            println!("{}", Bundle::load()?.migration_check(root)?);
            return Ok(());
        }
        #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
        Action::Install { .. } | Action::Uninstall => unreachable!(),
        Action::Upgrade { .. }
        | Action::Version { .. }
        | Action::Init { .. }
        | Action::Update { .. }
        | Action::Hook { .. } => unreachable!(),
        Action::Mem { command } => return command.run(root),
        Action::Channel { command } => return command.run(root),
        Action::Linear { event } => {
            let path = env::var_os("TASK_JSON_PATH").ok_or("Missing TASK_JSON_PATH")?;
            trellis_core::lifecycle::Store::open(root)?
                .linear(&event, std::path::Path::new(&path))?;
            return Ok(());
        }
        Action::Session { command } => {
            let SessionCommand::Add {
                title,
                commit,
                commit_subject,
                summary,
                package,
                branch,
                change,
                test,
                next_step,
                idempotency_key,
                no_commit,
                content_file,
                stdin,
            } = *command;
            let extra = if stdin {
                std::io::read_to_string(std::io::stdin())?
            } else if let Some(path) = content_file {
                std::fs::read_to_string(path)?
            } else {
                String::new()
            };
            let session = trellis_core::lifecycle::Session {
                title,
                commit,
                commit_subject,
                summary,
                package,
                branch,
                change,
                test,
                next_step,
                idempotency_key,
                no_commit,
                extra,
            };
            let number = trellis_core::lifecycle::Store::open(root)?.add_session(session)?;
            println!("Session {number}");
            return Ok(());
        }
        Action::Developer { command } => {
            match command {
                DeveloperCommand::Get => {
                    println!("{}", developer.ok_or("Developer not initialized")?)
                }
                DeveloperCommand::Init { name } => {
                    println!("{}", trellis_core::init_developer(root, &name)?)
                }
            }
            return Ok(());
        }
        Action::Context {
            output,
            mode: None,
            role: None,
            task: None,
            ..
        } => (true, output, None, None),
        Action::Context {
            output,
            mode,
            role,
            task,
            step,
            platform,
        } => {
            let store = trellis_core::lifecycle::Store::open(root)?;
            let mode = mode.ok_or("--role and --task require --mode agent")?;
            if mode == "agent" {
                if step.is_some() {
                    return Err("--step does not apply to agent".into());
                }
                let data = store.agent_context(
                    task.as_deref(),
                    role.as_deref().ok_or("Missing --role")?,
                    platform.as_deref().ok_or("Missing --platform")?,
                )?;
                if output.json {
                    println!("{data}")
                } else {
                    print!("{}", data["body"].as_str().unwrap());
                }
            } else if task.is_some() || role.is_some() {
                return Err("--role and --task require --mode agent".into());
            } else if mode == "phase" {
                match store.phase(step.as_deref(), platform.as_deref()) {
                    Ok(text) => println!("{text}"),
                    Err(e) => {
                        eprintln!("{e}");
                        std::process::exit(2);
                    }
                }
            } else {
                let data = store.snapshot(&mode)?;
                if output.json {
                    println!("{data}");
                } else {
                    println!("{}", store.render_context(&mode, &data)?);
                }
            }
            return Ok(());
        }
        Action::Task { command } => match *command {
            TaskCommand::List {
                status,
                mine,
                assignee,
                output,
            } => {
                if mine && developer.is_none() {
                    if output.json {
                        eprintln!(
                            "{}",
                            json!({"error":"No developer set","hint":"Set TRELLIS_DEVELOPER"})
                        );
                    } else {
                        eprintln!("No developer set. Set TRELLIS_DEVELOPER");
                    }
                    std::process::exit(1);
                }
                (
                    false,
                    output,
                    status,
                    if mine { developer.clone() } else { assignee },
                )
            }
            command => {
                use trellis_core::lifecycle::{Create, Store};
                let store = Store::open(root)?;
                match command {
                    TaskCommand::AddContext {
                        dir,
                        file,
                        path,
                        reason,
                    } => store.add_context(&dir, &file, &path, reason.as_deref())?,
                    TaskCommand::ListContext { dir } => {
                        println!("{}", store.context_entries(&dir, false)?)
                    }
                    TaskCommand::Validate { dir } => {
                        println!("{}", store.context_entries(&dir, true)?)
                    }
                    TaskCommand::SetBranch { dir, branch } => {
                        store.set_field(&dir, "branch", None, &branch)?
                    }
                    TaskCommand::SetBaseBranch { dir, base_branch } => {
                        store.set_field(&dir, "base_branch", None, &base_branch)?
                    }
                    TaskCommand::SetScope { dir, scope } => {
                        store.set_field(&dir, "scope", None, &scope)?
                    }
                    TaskCommand::SetMeta { dir, key, value } => {
                        store.set_field(&dir, "meta", Some(&key), &value)?
                    }
                    TaskCommand::AddSubtask { parent, child } => {
                        store.link(&parent, &child, true)?
                    }
                    TaskCommand::RemoveSubtask { parent, child } => {
                        store.link(&parent, &child, false)?
                    }
                    TaskCommand::Rename {
                        name,
                        new_slug,
                        dry_run,
                    } => println!("{}", store.rename_task(&name, &new_slug, dry_run)?),
                    TaskCommand::ListArchive { month, json } => {
                        let entries = store.archived(month.as_deref())?;
                        if json {
                            println!("{}", json!({"tasks":entries}));
                        } else {
                            for item in entries {
                                println!("{item}")
                            }
                        }
                    }
                    TaskCommand::Create {
                        title,
                        slug,
                        description,
                        assignee,
                        priority,
                        parent,
                        package,
                        base_branch,
                        meta,
                        no_start,
                        force,
                    } => {
                        let reference = store.create_task(
                            Create {
                                title,
                                slug,
                                description,
                                assignee,
                                priority,
                                parent,
                                package,
                                base_branch,
                                meta,
                                no_start,
                                force,
                            },
                            false,
                        )?;
                        println!("{reference}");
                        let _ = std::io::stdout().flush();
                        store.run_hook("after_create", &root.join(&reference).join("task.json"));
                    }
                    TaskCommand::Start {
                        dir,
                        allow_empty_context,
                        platform,
                    } => {
                        store.start_for_platform(&dir, allow_empty_context, platform.as_deref())?
                    }
                    TaskCommand::Bind { dir } => store.bind(&dir)?,
                    TaskCommand::Current { json, source } => {
                        let state = store.current()?;
                        let path = state["current_task"]["dir"].as_str();
                        if json {
                            println!("{state}");
                        } else if source {
                            println!(
                                "Current task: {}\nSource: {}",
                                path.unwrap_or("(none)"),
                                state["source"].as_str().unwrap_or("none")
                            );
                            if state["stale"] == true {
                                println!("State: stale");
                            }
                        } else if let Some(path) = path {
                            println!("{path}");
                        }
                        if path.is_none() {
                            std::process::exit(1);
                        }
                    }
                    TaskCommand::Finish => store.finish()?,
                    TaskCommand::Archive {
                        name,
                        no_commit,
                        skip_branch_validation,
                    } => {
                        let dest =
                            store.archive_task(&name, no_commit, skip_branch_validation, false)?;
                        println!("{dest}");
                        let _ = std::io::stdout().flush();
                        store.run_hook("after_archive", &root.join(&dest).join("task.json"));
                    }
                    TaskCommand::List { .. } => unreachable!(),
                }
                return Ok(());
            }
        },
    };
    let tasks = trellis_core::tasks(root, status.as_deref(), owner.as_deref())?;
    let branch = context
        .then(|| {
            Command::new("git")
                .current_dir(root)
                .args(["branch", "--show-current"])
                .output()
                .ok()
        })
        .flatten()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .filter(|s| !s.is_empty());
    if output.json {
        let result = if context {
            json!({"branch":branch,"developer":developer,"tasks":tasks})
        } else {
            json!({"tasks":tasks})
        };
        println!("{result}");
    } else {
        if context {
            println!(
                "Branch: {}\nDeveloper: {}",
                branch.as_deref().unwrap_or("-"),
                developer.as_deref().unwrap_or("-")
            );
        }
        for t in tasks {
            println!(
                "{} [{}] {}",
                t["dir"].as_str().unwrap_or_default(),
                t["display_status"].as_str().unwrap_or_default(),
                t["title"].as_str().unwrap_or_default()
            );
        }
    }
    Ok(())
}
