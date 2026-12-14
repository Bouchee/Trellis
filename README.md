# Trellis Rust

[简体中文](README_CN.md) · [RC notes](crates/trellis-cli/distribution/notes/rust-v1.0.0-rc.2.md) · [CLI guide](crates/trellis-cli/README.md)

Trellis keeps the context for AI coding tasks in your repository. When you resume a task in a new session, the agent can read the agreed scope, project conventions, and previous checks.

This Rust fork of [Trellis](https://github.com/mindfold-ai/Trellis) ships a native CLI. The **1.0.0-rc.2** binaries run core commands and managed hooks without Node.js, Python, or a Rust toolchain. Git operations still require Git.

## Install the CLI

Choose the archive for your machine from a trusted [release](https://github.com/Bouchee/Trellis/releases). For a signed release, verify `SHA256SUMS.sig` with an independently trusted Ed25519 key. Match the archive digest against `SHA256SUMS`. Extract the entire archive and run the installer from that directory.

| Platform | Install | Default directory |
| --- | --- | --- |
| macOS ARM64 | `sh install.sh` | `~/.local/bin` |
| Windows AMD64 | `pwsh -NoProfile -File .\install.ps1` | `%LOCALAPPDATA%\Trellis\bin` |

Restart your terminal and editor. Run `trellis --version` to check for `1.0.0-rc.2`. If an older npm launcher takes precedence, inspect `type -a trellis` on macOS or `Get-Command trellis -All` on Windows. Put the native directory first on both the terminal and editor PATH.

To build from source, run `cargo build --locked --release` at the repository root. Install the resulting `target/release/trellis-rs` as `trellis` on PATH so hooks can find it. On Windows, keep the `.exe` extension.

## Start a new project

If the project already contains `.trellis/`, skip to [existing projects](#existing-projects). Otherwise, run these commands at the project root. Replace `alice` with your developer name. This example uses Codex. Supported hosts are Codex (`--codex`, default), Claude Code (`--claude`), Factory Droid (`--droid`), and Pi (`--pi`). Combine flags to enable multiple hosts.

```sh
trellis init --codex --yes --user alice
trellis context --mode default
trellis task list
```

Look for the **Bootstrap Guidelines** task. Open the project in Codex and try this prompt.

> Continue Bootstrap Guidelines. Find the test commands in this repository and show me where each one comes from. Ask before adding them to the project specs.

## Continue work across sessions

| Question | Where to look |
| --- | --- |
| Which conventions apply? | `.trellis/spec/` contains project rules and examples. |
| What did we agree to build? | Each task in `.trellis/tasks/` has a status and can include a `prd.md` with acceptance criteria. |
| What was checked last time? | `.trellis/workspace/` contains developer journals. |

For example, when adding CSV export, record the column order and encoding in the task plan. After implementation, record which files you tested. In a new session, run `trellis task list` and give the agent the task path. For an `in_progress` task, `trellis task bind TASK_PATH` attaches it to the session without repeating start hooks.

For larger changes, use the [Poteto playbooks](crates/trellis-core/assets/source/trellis-poteto-mode/SKILL.md). Choose `prototype` to compare approaches in isolated directories or `feature` to plan interfaces and parallel work.

## Existing projects

Installing the CLI leaves existing workspaces unchanged. Run `trellis version` in each project to inspect the CLI, workspace format, and workflow.

### Update a native workspace

Preview the changes with `trellis update --dry-run`. Review local edits before running `trellis update --yes` to apply non-conflicting changes.

### Migrate a legacy Python workspace

First rehearse on a private copy with synchronization paused. Check that every device supports workspace format `1`.

```sh
trellis migration-check
trellis update --migrate --dry-run
```

The first command inventories legacy scripts. The preview also covers host hooks and templates. If migration is blocked, review each flagged file and preserve custom settings before retrying. After a successful rehearsal, repeat the checks in the original project. Apply the reviewed changes there.

```sh
trellis update --migrate --yes
trellis version
trellis update --dry-run
```

Check for `"legacy_python":false` in the workspace report and zero pending migrations in the preview. Use the native CLI on every device from then on.

Migration requires recovery data. Keep the backup directory private and save the printed SHA-256 separately. See [recovery instructions](crates/trellis-cli/README.md#legacy-migration-rehearsal). Run `trellis local-state` to locate device settings. [Importing identity and sessions](crates/trellis-cli/README.md#new-workspaces) is a separate step.

[Maintain native templates](crates/trellis-core/assets/README.md) · [Build and test without Node.js](crates/trellis-cli/README.md#development)

[Upstream project](https://github.com/mindfold-ai/Trellis) · [AGPL-3.0](LICENSE)
