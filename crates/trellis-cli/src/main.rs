use clap::{Args, Parser, Subcommand};
use serde_json::json;
use std::{env, process::Command};

#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    command: Action,
}

#[derive(Subcommand)]
enum Action {
    Task {
        #[command(subcommand)]
        command: TaskCommand,
    },
    Context(Output),
}

#[derive(Subcommand)]
enum TaskCommand {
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
    #[arg(long)]
    json: bool,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    let cwd = env::current_dir()?;
    let root = cwd
        .ancestors()
        .find(|p| p.join(".trellis").is_dir())
        .ok_or("No .trellis directory found")?;
    let developer = trellis_core::developer(root);
    let (context, output, status, owner) = match cli.command {
        Action::Context(output) => (true, output, None, None),
        Action::Task {
            command:
                TaskCommand::List {
                    status,
                    mine,
                    assignee,
                    output,
                },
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
