# Native Trellis CLI

Download the matching archive from [GitHub Releases](https://github.com/Bouchee/Trellis/releases). Verify the signed checksums before installation. Extract the entire archive. Check BUILD.txt against the expected Git commit. SHA256SUMS detects corruption of the executable. The Windows binary has no Authenticode signature and the macOS build has no Developer ID notarization. Use only trusted releases.

| Package | Install from the extracted folder | Uninstall |
| --- | --- | --- |
| trellis-macos-arm64 (ZIP starting at 1.0.2-rc.1) | `./trellis install` | `./trellis uninstall` |
| trellis-macos-arm64 (1.0.0 or legacy installer) | `sh install.sh` | `sh install.sh uninstall` |
| trellis-linux-amd64 (static tar.gz) | `./trellis install` | `./trellis uninstall` |
| trellis-windows-amd64 (new signed ZIP) | `.\trellis.exe install` | `.\trellis.exe uninstall` |
| trellis-windows-amd64 (1.0.0 or legacy installer) | `pwsh -NoProfile -File .\install.ps1` | `pwsh -NoProfile -File .\install.ps1 -Uninstall` |

Run these commands from the complete extracted release folder. The native installer checks the manifest signature against the 1.0.0 Ed25519 public key, or an independently verified `--key` for another signer. Verify the archive before running any executable. Existing files require a matching installation receipt. Replacement keeps a rollback copy. On Windows the installer uses Windows PowerShell only to update the user PATH. It does not run a downloaded script or change execution policy.

The archive installers use ~/.local/bin on macOS and Linux and %LOCALAPPDATA%\Trellis\bin on Windows. Set TRELLIS_BIN_DIR to an absolute directory to manage PATH yourself. Keep that setting for uninstall. The default installer adds ~/.local/bin to .zprofile on macOS or .profile on Linux. Uninstall keeps this shared search path. Restart the terminal and editor. Check `type -a trellis` or `Get-Command trellis -All` and `trellis --version` before using a project. Put the native binary first if an npm shim shadows it. GUI editors must inherit the same PATH.

Starting with 1.0.2-rc.1, run `trellis uninstall` from PATH on all three platforms. Keep the same TRELLIS_BIN_DIR if you used a custom destination. The uninstall command preserves rollback copies and project data. Windows schedules removal of the running executable after exit. If the file stays locked, a later install or uninstall in the same directory retries cleanup after checking its name, architecture and digest.

## Updating workspaces

Starting with 1.0.2-rc.2, remove `--yes` and `-y` from all `update` commands.
Run `trellis update` in a native workspace or `trellis update --migrate` in a legacy workspace.
Both commands apply changes immediately, including in scripts. Add `--dry-run` for a read-only preview.
Unresolved conflicts stop the transaction before any update is applied.

## Manage a workflow independently

Run `trellis workflow --list` in an initialized project. It works offline and shows the
selection, source, revision and SHA-256 of the active text with LF line endings.
The label in `.workflow-version` identifies the template family. Two CLI builds can
ship different Rust adaptations of the same source revision.

| Selection | Behavior |
| --- | --- |
| `native` | Existing default. Bundled pstack-ste with STE writing and planning guidance. |
| `upstream` | Bundled [Rust adaptation](../trellis-core/assets/upstream-rust.md) of [Trellis v0.6.17](https://github.com/mindfold-ai/Trellis/blob/v0.6.17/packages/cli/src/templates/trellis/workflow.md). Can ask about a task even for a small request. |
| Registry ID | A project-selected Markdown workflow. Review it for Rust CLI compatibility and project approvals before activation. |

For a new workspace, use `trellis init codex --workflow upstream`. Omit `--workflow` to keep the default.
For existing projects, preview the change and choose when to switch.

```sh
trellis workflow --template upstream --dry-run
trellis workflow --template upstream --create-new
# Compare .trellis/workflow.md.new with .trellis/workflow.md, then activate.
trellis workflow --template upstream
trellis workflow --update --dry-run
trellis workflow --update
trellis workflow --rollback
trellis workflow --template native
```

A dry run writes nothing. A preview writes only `.trellis/workflow.md.new` and
refuses to replace a different preview. Selection resolves the template again.
Use a reviewed, fixed tag when publishing a workflow. If the active file contains
local edits, review the differences first. Pass `--force` only to replace those edits.
A successful replacement keeps one local undo copy in `.trellis/.backup-workflow.json`.
Rollback works offline and preserves unrelated changes to settings. Keep the backup private.
Use `--update` to restore a missing workflow from a known source.

### Registry workflows

A Git registry needs an `index.json` and the listed Markdown file.

```json
{"templates":[{"type":"workflow","id":"team","name":"Team","path":"team.md"}]}
```

```sh
trellis workflow --list --workflow-source "file:///absolute/path/to/registry#v1"
trellis workflow --template team --workflow-source "file:///absolute/path/to/registry#v1"
trellis workflow --update --workflow-source "file:///absolute/path/to/registry#v2"
```

Use a trusted local Git path, HTTPS URL or `gh:owner/repo`. An optional `#branch`
or `#tag` selects a Git ref. `--marketplace` is an alias for `--workflow-source`.
Do not include credentials. The project records the source and resolved Git commit in
`.trellis/.template-hashes.json`. A local path must be accessible on the machine running
the refresh. For older custom workflows with no recorded source, supply it explicitly.
An ordinary `trellis update` retains a non-default workflow. Use `trellis workflow --update`
to refresh it. Only the workflow, its selector and its tracking and recovery data change.
This operation leaves the CLI, workspace version, tasks, hooks and skills alone.

After changing workflows, read the selected file again or start a new session.
Custom workflows without numbered steps use the local document directly.
The CLI still enforces task depth and relationship checks. Parent review reminders
do not grant approval to write.

## Client coverage

These are support targets as of 2026-12-15. Trellis does not block older clients. A version check alone does not verify hook delivery.

| Client | Minimum | Verification basis |
| --- | --- | --- |
| Claude Code | ≥ 2.1.347 | [Official hook documentation](https://code.claude.com/docs/en/hooks) only. No live Claude session. |
| Codex CLI | ≥ 0.177.4 | Stable CLI. The desktop preview is outside this baseline. |
| Factory Droid | ≥ 1.34.0 | The host version applies regardless of the selected model. |
| Pi | ≥ 1.10.0 | Use the Pi extension events. |
| Antigravity CLI | ≥ 1.5.31 | CLI only. IDE and App have independent versions. |

Antigravity IDE ≥ 2.10.0 and App ≥ 2.41.1 are documentation targets pending client tests.
When the host cannot identify a session or confirm that context survived, Trellis can repeat a reminder to avoid losing instructions.

### Dispatch mode

Set `dispatch_mode` under the matching platform key in `.trellis/config.yaml`. For example:

```yaml
codex:
  dispatch_mode: inline
droid:
  dispatch_mode: auto
```

Use `claude`, `codex`, `droid`, `pi` or `antigravity` as the key.
The default `auto` delegates except on Antigravity, which runs inline.
Use `inline` to work in the main session or `sub-agent` to request delegation.
Invalid values and unsupported delegation select inline execution with a diagnostic.

In a mixed workspace, run `trellis task start <dir> --platform codex` after approval. Substitute the current host.
Inline mode keeps other clients’ manifests intact. Delegation requires curated implementation and check manifests.
Omitting the flag preserves the earlier checks on existing manifests.

### Plan work under a parent

Use one root and direct children. Keep smaller steps in the current implementation plan.
Before adding a child, check the parent's current PRD, plan and evidence. Resolve conflicts before writing.

```sh
trellis task create "Delivery" -d "Define acceptance" --slug delivery
trellis task create "Verify export" -d "Check the output" --parent delivery
```

Use the exact directory path printed by the CLI for automation and delegation.
Paths and dated directory names must match exactly, even after a rename or archive.
A bare slug must match the entire slug of one active task. Partial suffixes no longer select tasks.

Record each child once in the parent plan. Keep independent tasks separate.
A parent can keep its original manifest references to a child's evidence after archiving the child.
Run `trellis task list-context <parent>` to see the resolved archive paths.
Trellis checks both ends of the link and requires a unique completed archive. It does not rewrite your Markdown.

Archive children before their parent. Older, deeper trees can still be closed from the leaves upward.
An archived child still refers to its parent. Do not rename that parent or attach it under another task.
`task create --force` refuses linked or invalid records. Back up both records before reconciling a broken link.

New work can proceed with a warning when an unrelated record is unreadable.
Existing links still require verification. Repair damaged records before overwriting, renaming or archiving when reverse references cannot be checked.
For shared workspaces, link only the `.trellis` or `.trellis/tasks` directory.
Keep individual task directories, records, archive directories and material files unlinked.

Task writers sharing the same physical task directory and device state home use a local lock.
Retry after `TASK_LOCK_BUSY`. The lock does not coordinate other machines, manual edits or older clients.

### Inspect task materials

Run this read-only command from the workspace. Use the task directory printed by `trellis task current`.

```sh
trellis context --mode agent --role implement --platform codex --task <dir> --json
```

Omit `--task` to use the current task. An invalid explicit task fails without falling back to another task.
The `implement` and `check` roles select their own manifests. The `research` role uses only the task documents.
The JSON contains `task`, `role`, `body`, `complete`, and `omitted`. Without `--json`, the command prints the body.
Check `omitted` before using incomplete context. Only retrieve missing text from safe project paths.
The byte budget counts UTF-8 material, headers, notices and the completion marker. Zero disables the corresponding limit.

For a child, read the current PRD at the `Parent:` path before changes.
A complete marker covers the injected materials only. The parent PRD is not embedded by default.
Start each delegated request with `Active task: <task-dir>` on its own line.
If Codex omits that request from SubagentStart, the role retrieves context using the delegated path.
Pi requires the path for each delegated prompt. Claude and Droid leave calls without a task header unchanged.
Context injection does not grant approval. Claude auto mode may reject a rewritten Agent request pending review.

## New workspaces

Run `trellis init` for Codex or specify one or more platforms, such as `trellis init codex pi`. Names and flags can be mixed. The supported names are `codex`, `claude`, `droid`, `pi` and `antigravity`. Version 1.0.0 requires the older flag syntax and `--yes`. Older host directories are outside the native update set.

Use `--yes` or `--skip-existing` for unattended initialization. Modified managed files are kept unless you explicitly approve replacement or use `--force`. Files outside Trellis ownership stay in place. Run `trellis context --mode default` and `trellis update --dry-run` to inspect it. Use `trellis update` to apply non-conflicting changes. Add `--no-backup` to omit a persistent backup for ordinary updates. Migrations still require recovery data. Back up edited files before choosing a conflict policy. Legacy Python workspaces require a separate migration. Keep the old launcher available for those projects.

Install the CLI on each device. New native projects keep identity, sessions, tickets and channels outside the checkout. Run `trellis local-state` to see the active directory. It is keyed by canonical checkout path under %LOCALAPPDATA%/Trellis/runtime, ~/Library/Application Support/Trellis/runtime or $XDG_STATE_HOME/trellis/runtime (default ~/.local/state/trellis/runtime). TRELLIS_STATE_HOME overrides the parent directory. Moving a checkout changes its key.

Existing projects keep using their in-tree state until imported. Stop active clients and run `trellis local-state --import` on every device before removing shared identity and session files. The command copies .developer and session JSON only, refuses conflicting local files and leaves the originals untouched. Move any existing channel history separately before switching. Exclude legacy .trellis/.developer, .trellis/.runtime and .trellis/.current-task from sync after import. Initialize the local identity with `trellis developer init NAME` and bind an existing task with `trellis task bind TASK_PATH`. Share tasks, specs, workspace journals and managed configuration. Coordinate edits to the same file before syncing.

Core commands and managed hooks run without Python or Node. Git operations require Git. Optional integrations use their own host or executable. Native channel post/messages exchanges local session messages. Native mem search reads project journals. Worker spawning, forum channels and private host transcript indexing are unavailable in 1.0.0.

## Google Antigravity

Build 1.0.2-rc.5 and put the resulting binary on PATH as `trellis` for each client. Verify `trellis --version` in the client environment. For an existing native 1.0.1 project, review `trellis update --dry-run` and apply `trellis update` first.

Run `trellis init --antigravity` or `trellis init codex antigravity`. The IDE, CLI and App use shared `.agents/skills/` and the root `AGENTS.md`. Trellis leaves existing `.agent/skills/` files untouched. Start with `/trellis-start` and resume with `/trellis-continue`. These [skill commands replace deprecated workflows](https://antigravity.google/docs/migration/workflows-to-skills/). Trellis runs inline on Antigravity.

Review the [workspace hooks](https://antigravity.google/docs/hooks/) before enabling them. If you already have `.agents/hooks.json`, Trellis keeps that file. Merge the top-level `trellis` entry from the [hook template](../trellis-core/assets/source/antigravity/hooks.json.tmpl) manually. Preserve existing handlers and avoid duplicate commands.

Start a new conversation in each client. Check that SessionStart supplies project context and a conversation-specific `TRELLIS_CONTEXT_ID`. Use that value for each Trellis shell command. PreInvocation supplies workflow state when it changes. If hooks are unavailable, set a distinct `TRELLIS_CONTEXT_ID` beginning with `antigravity_` per conversation and run `trellis context --mode default` and `trellis task current --source` manually.

## Versions and releases

Use `trellis --version` for the program and `trellis version --json` for all three versions including the installed workspace. Cargo.toml sets the program version for both crates. The native assets/versions.json in trellis-core defines the supported format and pins the built-in workflow to its source commit and original SHA-256. The generated Rust adaptation has its own managed file hash. Run `cargo run --locked --example assets` after changing template sources or version metadata. See the [asset guide](../trellis-core/assets/README.md).

- .trellis/.format-version is an integer schema marker. A missing marker is allowed for older projects. Unknown formats block writes even with --force. A native update can add the marker to a pre-marker native project.
- .trellis/.version records the CLI version that last initialized or updated the workspace. A CLI installation alone leaves existing projects untouched.
- .trellis/.workflow-version records the workflow source and version, currently pstack-ste@1.3.2. Custom registry workflows use custom:ID.
- Legacy migration accepts workspace versions up to and including 0.6.17. Script and receipt checks still apply. Native workspaces use `trellis update` without `--migrate`. Once migrated, use the new CLI for updates on every device. Old clients can misinterpret Rust versions as historical template releases and replay migrations.
- Prefix the Cargo version with `rust-v` to name the release tag.

### Release procedure

Build locally on the maintainer's Mac, Windows PC and Ubuntu WSL instance. Use GitHub for source, tags and release downloads only. Pushing a tag does not build or publish a release.

1. Review the Cargo version and `trellis-cli/distribution/notes/<tag>.md`. Use a clean checkout of the same tagged commit on all three hosts. Compare `git rev-parse HEAD` with the tag's commit. For an exported source archive, verify its digest after transfer and set `GITHUB_SHA` to the full source commit for packaging.
2. Run the [development checks](#development) on each host. Build the signer and release tool together with `cargo build --locked --example sign --example release`. Keep release credentials off the build hosts during tests.
3. From the repository root, build the native executable using the command for the host.

| Host | Build | Executable |
| --- | --- | --- |
| Apple silicon Mac | `cargo build --release --locked --target aarch64-apple-darwin` | `target/aarch64-apple-darwin/release/trellis-rs` |
| Windows x64 with native GNU toolchain | `cargo build --release --locked` | `target/release/trellis-rs.exe` |
| Ubuntu WSL x64 | `RUSTFLAGS="-C target-feature=+crt-static" cargo build --release --locked --target x86_64-unknown-linux-gnu` | `target/x86_64-unknown-linux-gnu/release/trellis-rs` |

4. Replace `BINARY` with the executable path above. Choose a fresh destination for each build. The Linux check rejects dynamic dependencies.

```sh
cargo run --locked --example package -- BINARY target/dist
TRELLIS_PREVIOUS_BIN="$PWD/target/previous/trellis" TRELLIS_PACKAGE="$PWD/target/dist" cargo test --locked --test release -- --ignored
```

On Windows use PowerShell with PowerShell 7 available as `pwsh`. Linux requires `readelf` and macOS requires `codesign`. The release test requires `TRELLIS_PREVIOUS_BIN` (absolute path to an older native executable). Run the test twice per host, once with 1.0.2-rc.4 and once with 1.0.1. For example, use the previous executable under target/previous/ shown below. These tests use disposable keys.

```powershell
cargo run --locked --example package -- BINARY target/dist
$env:TRELLIS_PREVIOUS_BIN = (Resolve-Path target/previous/trellis.exe).Path
$env:TRELLIS_PACKAGE = (Resolve-Path target/dist).Path
cargo test --locked --test release -- --ignored
```

5. Copy each tested directory to the Mac under `target/packages/`. Name the directories `trellis-macos-arm64`, `trellis-windows-amd64` and `trellis-linux-amd64`. Verify each SHA256SUMS and check BUILD.txt against the tag.
6. In the clean tagged checkout on the Mac, run `target/debug/examples/release target/packages target/signed TAG COMMIT` with the actual tag and full commit. Supply the Ed25519 PKCS#8 PEM from Keychain as `TRELLIS_RELEASE_PRIVATE_KEY` and the independently verified public key hex as `TRELLIS_RELEASE_PUBLIC_KEY` only to that process. The release tool requires a clean working tree and a local tag pointing to HEAD. It checks the installer trust anchor and the three manifests. Keep private keys out of files, logs and uploads.
7. Verify the Ed25519 signature on SHA256SUMS and check all three archives. Push the reviewed tag if needed. For a candidate, run `gh release create "$tag" target/signed/* --verify-tag --prerelease --notes-file "trellis-cli/distribution/notes/$tag.md"` with the tag variable set. Omit `--prerelease` only for an approved stable release. Download the five published files to a fresh directory and compare them byte for byte with the signed output.

## Upgrade and migration previews

The archive includes manifest.json with the executable size and digest, commit, target platform and versions. This describes the build and does not authenticate its publisher. Automatic replacement is not enabled.

Run `trellis migration-check` to inventory .trellis/scripts without executing scripts or changing files. The JSON distinguishes known historical content matching the local receipt (verified), known content lacking a matching receipt (unconfirmed), changed files at known paths (modified) and other paths (unknown). Any links or malformed receipt JSON stop the scan. This inventory does not authorize deletion or cover host hooks and skills.

### Offline upgrade

Use an independently verified Ed25519 public key (32 bytes as hex). The local signer signs the exact manifest.json bytes and stores the 64-byte signature as hex in manifest.sig. Never take the trusted key from the downloaded archive. Unsigned test packages cannot be used for this upgrade. The initial installer still assumes a trusted download.

```sh
trellis upgrade --package DIR --key TRUSTED_PUBLIC_KEY_HEX
trellis upgrade --package DIR --key TRUSTED_PUBLIC_KEY_HEX --yes
trellis upgrade --rollback PREVIOUS_SHA256
trellis upgrade --rollback PREVIOUS_SHA256 --yes
```

Keep the rollback digest printed on success. The old binary remains in the installation directory. On Windows, run an identical copy of the installed executable from a separate directory and supply --bin-dir pointing to the original installation. Close other instances first. Checks work offline. No automatic downloads or remote version polling.

### Legacy migration rehearsal

Migration retires legacy update-check and idle markers directly under .trellis/.runtime only when both filename and contents match the old writer. Sessions, shell tickets and other runtime files remain untouched.

Migration includes recognized CPython 3.12–3.14 caches for verified retiring scripts under .trellis/scripts, .codex/hooks and .factory/hooks. The preview lists directories eligible for removal, including .codex/skills. Only empty directories are removed. Unknown cache names, unsupported headers and custom files remain in place. Restore recreates removed directories and recovers retired files.


Stop syncing the disposable copy, ensure each recipient's native CLI supports the same format, then run `trellis update --migrate --dry-run`. Review all changes including host hooks. Run `trellis update --migrate` to apply the migration and back up retired files. Modified or unconfirmed managed scripts block migration. Keep the printed backup name and manifest SHA-256 separately. Verify recovery with `trellis restore-migration .backup-NAME --sha256 DIGEST` and append --yes to restore. Changed live files or damaged backups stop restore. Keep .trellis/.backup-* private and outside synchronization. Old untracked custom scripts and optional status line scripts may remain.

## Development

The regular Rust tests require Cargo and Git. They do not require Python. The upgrade test builds a temporary older CLI offline and uses disposable signing keys.

```sh
cargo fmt --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

Run the shared platform digest check against a standalone build. The test dependency enables `serde_json/preserve_order`, which can change JSON key order. Keep the standalone executable outside the test build directory. Use an absolute path for `TRELLIS_TEST_BIN`. On Windows, append `.exe` to the executable name.

```sh
cargo build --locked --target-dir target/standalone
TRELLIS_TEST_BIN="$PWD/target/standalone/debug/trellis-rs" cargo test --locked --test portable
```

The portable test checks the standalone digest against `trellis-cli/tests/shared.sha256`. Review differences before changing that file.

Run these additional tests separately:

- With Bun installed, run `cargo test --locked --test pi_recovery -- --ignored` for the generated Pi extension.
- On the producing Linux runner, set `GITHUB_OUTPUT` to a fresh output file. Run `cargo test --locked --test exchange -- --ignored export_workspace --nocapture`.
- Forward the eight outputs `part0` through `part7` as `PART0` through `PART7` on the receiving runner. Run `cargo test --locked --test exchange -- --ignored import_workspace --nocapture`. A local round trip runs by default.

### Historical compatibility

The Rust tests create disposable projects. They do not read a developer's local Trellis workspace.
Default tests run without Python. The optional reference groups below have separate prerequisites.
Run these commands from the repository root. On Windows, use the corresponding shell syntax and append `.exe` to binary paths.

**Original Python implementation.** The tests unpack the frozen scripts from `trellis-core/assets/legacy-templates.json.gz`.
Set `TRELLIS_PYTHON` to select an interpreter. The default is `python3` on Unix and `python` on Windows.

```sh
cargo test --locked --test legacy_developer --test legacy_lifecycle --test legacy_parity -- --include-ignored
```

**Frozen CLI.** Keep this build in its own target directory. It provides historical templates for migration and update tests.

```sh
cargo build --locked --features trellis-rs/legacy-fixtures --target-dir target/legacy
export TRELLIS_LEGACY_BIN="$PWD/target/legacy/debug/trellis-rs"
cargo test --locked --test legacy_migrate -- --ignored frozen_scripts
cargo test --locked --test legacy_project -- --ignored legacy_projects
cargo test --locked --test legacy_update -- --ignored --exact preview
```

**Released scripts.** Set `TRELLIS_RELEASED_REPO` to the absolute path of a trusted Git checkout containing commit `833a5846d18ad7a5ccd8c41c876d89cc936f5fd9`.
The test checks the local repository by default. It fails if the required objects are missing. It does not fetch history.

```sh
cargo test --locked --test legacy_migrate -- --ignored released_scripts
```

**Independent comparison.** Set `TRELLIS_REFERENCE_BIN` to a separately built compatible reference executable.
A copy of the candidate is rejected. Record both source revisions and executable hashes.
The matching handoff case requires identical initial templates. The published case also exercises user edits.

```sh
cargo test --locked --test legacy_project --test legacy_update -- --ignored compare_
cargo test --locked --test legacy_handoff -- --ignored
```

With all prerequisites present, run `cargo test --locked --test 'legacy_*' -- --include-ignored`.
A skipped check provides no evidence of compatibility. Packaging and signing use Rust examples and do not require Python.

Run `cargo run --locked --example assets -- --check` to verify the native bundles.
