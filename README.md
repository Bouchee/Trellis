# Trellis Rust

[简体中文](README_CN.md) · [Download](https://github.com/Bouchee/Trellis/releases) · [CLI guide](trellis-cli/README.md)

This is a Rust rewrite of [Trellis](https://github.com/mindfold-ai/Trellis). Trellis stores project conventions, task requirements, and verification results in your repository so your coding assistant can resume work in a new session.

## Four changes from upstream

- **Native Rust CLI and hooks.** The `trellis` executable includes the project templates. Prebuilt packages run without Node.js, Python, or Rust.
- **Less context injected by hooks.** At session start, the assistant gets a brief summary of the project and current task. It loads detailed workflow instructions as it reaches each step.
- **Workflow documentation rewritten using ASD-STE100 rules.** Each concept has one name. Each instruction has one main action. The requirements document defines the acceptance criteria once. Design and implementation plans refer back to those criteria.
- **Poteto Mode.** Use `prototype` to compare competing approaches in isolated directories. Use `feature` to define data structures, interfaces, and work that can run in parallel before implementing a complex feature.

## Minimum client versions

Codex CLI ≥ 0.177.4 · Factory Droid ≥ 1.34.0 · Pi ≥ 1.10.0 · Antigravity CLI ≥ 1.5.31.
Claude Code ≥ 2.1.347 follows the official documentation only. See [client coverage](trellis-cli/README.md#client-coverage) for the verification limits.

## Install

Download the package for your system from [GitHub Releases](https://github.com/Bouchee/Trellis/releases). Extract the entire archive and run the install command from the extracted directory.

| System | Archive | Install command |
| --- | --- | --- |
| macOS (Apple silicon) | ZIP | `./trellis install` |
| Windows x86-64 | ZIP | `.\trellis.exe install` |
| Linux x86-64 | tar.gz | `./trellis install` |

Open a new terminal and run `trellis --version` to verify the installation.

## Usage

Run these commands in your project root. Replace `alice` with your name.

```sh
trellis init --user alice
trellis task list
```

Codex is the default. To select one or more assistants, run a command such as `trellis init claude` or `trellis init codex antigravity`. The supported names are `codex`, `claude`, `droid`, `pi`, and `antigravity`.

After setup, ask your assistant to establish project conventions.

> Continue the Bootstrap Guidelines task. Find the build and test commands in this repository and show me where each one comes from. Wait for my approval before adding them to the project guidelines.

To try [Poteto Mode](trellis-core/assets/source/trellis-poteto-mode/SKILL.md), tell your assistant which approaches to compare and what to measure.

> Use Poteto Mode to compare two CSV export prototypes. Load all rows into memory in one prototype and stream them in the other. Measure elapsed time and peak memory on the same dataset. Recommend an approach and leave the application code unchanged.

### Switch or update a workflow

Keep the bundled `native` default or preview the upstream Rust adaptation with
`trellis workflow --template upstream --dry-run`. To switch, remove `--dry-run`.
Use `trellis workflow --update` to refresh only the selected workflow.
Use `trellis workflow --rollback` to restore the previous workflow offline.
See [workflow management and registries](trellis-cli/README.md#manage-a-workflow-independently).

[CLI guide](trellis-cli/README.md) · [AGPL-3.0](LICENSE)
