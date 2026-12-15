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

## New workspaces

Run `trellis init` for Codex or specify one or more platforms, such as `trellis init codex pi`. Names and flags can be mixed. The supported names are `codex`, `claude`, `droid`, `pi` and `antigravity`. Version 1.0.0 requires the older flag syntax and `--yes`. Older host directories are outside the native update set.

Use `--yes` or `--skip-existing` for unattended initialization. Modified managed files are kept unless you explicitly approve replacement or use `--force`. Files outside Trellis ownership stay in place. Run `trellis context --mode default` and `trellis update --dry-run` to inspect it. Use `trellis update --yes` to apply non-conflicting changes. Add `--no-backup` to omit a persistent backup for ordinary updates. Migrations still require recovery data. Back up edited files before choosing a conflict policy. Legacy Python workspaces require a separate migration. Keep the old launcher available for those projects.

Install the CLI on each device. New native projects keep identity, sessions, tickets and channels outside the checkout. Run `trellis local-state` to see the active directory. It is keyed by canonical checkout path under %LOCALAPPDATA%/Trellis/runtime, ~/Library/Application Support/Trellis/runtime or $XDG_STATE_HOME/trellis/runtime (default ~/.local/state/trellis/runtime). TRELLIS_STATE_HOME overrides the parent directory. Moving a checkout changes its key.

Existing projects keep using their in-tree state until imported. Stop active clients and run `trellis local-state --import` on every device before removing shared identity and session files. The command copies .developer and session JSON only, refuses conflicting local files and leaves the originals untouched. Move any existing channel history separately before switching. Exclude legacy .trellis/.developer, .trellis/.runtime and .trellis/.current-task from sync after import. Initialize the local identity with `trellis developer init NAME` and bind an existing task with `trellis task bind TASK_PATH`. Share tasks, specs, workspace journals and managed configuration. Coordinate edits to the same file before syncing.

Core commands and managed hooks run without Python or Node. Git operations require Git. Optional integrations use their own host or executable. Native channel post/messages exchanges local session messages. Native mem search reads project journals. Worker spawning, forum channels and private host transcript indexing are unavailable in 1.0.0.

## Google Antigravity

Build 1.0.2-rc.1 and put the resulting binary on PATH as `trellis` for each client. Verify `trellis --version` in the client environment. For an existing native 1.0.1 project, review `trellis update --dry-run` and apply `trellis update --yes` first.

Run `trellis init --antigravity` or `trellis init codex antigravity`. The IDE, CLI and App use shared `.agents/skills/` and the root `AGENTS.md`. Trellis leaves existing `.agent/skills/` files untouched. Start with `/trellis-start` and resume with `/trellis-continue`. These [skill commands replace deprecated workflows](https://antigravity.google/docs/migration/workflows-to-skills/). Trellis runs inline on Antigravity.

Review the [workspace hooks](https://antigravity.google/docs/hooks/) before enabling them. If you already have `.agents/hooks.json`, Trellis keeps that file. Merge the top-level `trellis` entry from the [hook template](../trellis-core/assets/source/antigravity/hooks.json.tmpl) manually. Preserve existing handlers and avoid duplicate commands.

Start a new conversation in each client. Check that SessionStart supplies project context and a conversation-specific `TRELLIS_CONTEXT_ID`. Use that value for each Trellis shell command. PreInvocation supplies workflow state when it changes. If hooks are unavailable, set a distinct `TRELLIS_CONTEXT_ID` beginning with `antigravity_` per conversation and run `trellis context --mode default` and `trellis task current --source` manually.

## Versions and releases

Use `trellis --version` for the program and `trellis version --json` for all three versions including the installed workspace. Cargo.toml sets the program version for both crates. The native assets/versions.json in trellis-core defines the supported format and pins the built-in workflow to its source commit and original SHA-256. The generated Rust adaptation has its own managed file hash. Run `cargo run --locked --example assets` after changing template sources or version metadata. See the [asset guide](../trellis-core/assets/README.md).

- .trellis/.format-version is an integer schema marker. A missing marker is allowed for older projects. Unknown formats block writes even with --force. A native update can add the marker to a pre-marker native project.
- .trellis/.version records the CLI version that last initialized or updated the workspace. A CLI installation alone leaves existing projects untouched.
- .trellis/.workflow-version records the workflow source and version, currently pstack-ste@1.3.1. Custom registry workflows use custom:ID.
- Legacy migration accepts workspace versions up to and including 0.6.17. Script and receipt checks still apply. Native workspaces use `trellis update` without `--migrate`. Once migrated, use the new CLI for updates on every device. Old clients can misinterpret Rust versions as historical template releases and replay migrations.
- Prefix the exact Cargo version with `rust-v`. For example, use `rust-v1.0.2-rc.1`. Before pushing, check the tag policy and reviewers in the `rust-release` environment.

### Release procedure

Build the signer with `cargo build --locked --example sign` before running the release or upgrade tests. Use the default Cargo target directory. Supply signing credentials only to the release step.

A manual package run produces unsigned test artifacts. The publish job runs only on a pushed stable or RC tag matching the Cargo version, for example `rust-v1.0.0` or `rust-v1.0.0-rc.1`. Before tagging, review the candidate commit and its matching release notes under `distribution/notes/`. Restrict release tag creation and protect the GitHub environment `rust-release` with reviewer approval and trusted tag restrictions.

Provision the Ed25519 PKCS#8 PEM as environment secret `TRELLIS_RELEASE_PRIVATE_KEY` and the independently confirmed lowercase 32-byte public key hex as environment variable `TRELLIS_RELEASE_PUBLIC_KEY`. Distribute the public key through a separate trusted channel. Do not use fixture keys. The release entry point in `distribution/release.py` checks the tag, release notes, checkout and installer trust anchor before signing. It reads every written asset back before publication. The release job checks all three package manifests against the tagged commit, verifies the pinned key, signs the manifests and signs the exact archive checksum list. Signatures are lowercase hex. A missing or mismatched key stops the job.

After environment approval, CI publishes Windows AMD64 and macOS ARM64 ZIP files, one static Linux AMD64 tar.gz, SHA256SUMS and SHA256SUMS.sig. RC tags produce prereleases. Stable tags require a matching deployment policy. CI checks the static Linux binary and verifies the final package checksums.

Verify the checksum signature with an independently trusted public key before installing. Ubuntu 20.04 and 26.04 on AMD64 use the same static tar.gz.

## Upgrade and migration previews

The archive includes manifest.json with the executable size and digest, commit, target platform and versions. This describes the build and does not authenticate its publisher. Automatic replacement is not enabled.

Run `trellis migration-check` to inventory .trellis/scripts without executing scripts or changing files. The JSON distinguishes known historical content matching the local receipt (verified), known content lacking a matching receipt (unconfirmed), changed files at known paths (modified) and other paths (unknown). Any links or malformed receipt JSON stop the scan. This inventory does not authorize deletion or cover host hooks and skills.

### Offline upgrade

Use an independently verified Ed25519 public key (32 bytes as hex). The release job signs the exact manifest.json bytes and stores the 64-byte signature as hex in manifest.sig. Never take the trusted key from the downloaded archive. Unsigned CI packages cannot be used for this upgrade. The initial installer still assumes a trusted download.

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


Stop syncing the disposable copy, ensure each recipient's native CLI supports the same format, then run `trellis update --migrate --dry-run`. Review all changes including host hooks. Only an explicit `trellis update --migrate --yes` can retire legacy files. Modified or unconfirmed managed scripts block migration. Keep the printed backup name and manifest SHA-256 separately. Verify recovery with `trellis restore-migration .backup-NAME --sha256 DIGEST` and append --yes to restore. Changed live files or damaged backups stop restore. Keep .trellis/.backup-* private and outside synchronization. Old untracked custom scripts and optional status line scripts may remain.

## Development

Build with `cargo build --locked`. The development binary is named trellis-rs. Run tests/portable.py with the executable path as its argument. Pushes and pull requests run tests only. Use the Trellis Rust manual workflow with packaging enabled or a matching Rust tag to produce the three platform builds. Newer pushes cancel obsolete test runs for the same ref.

The legacy-fixtures feature builds a separate CLI from the frozen 0.6.17 resource bundles. To reproduce a migration test locally run these commands from the repository root (append .exe to executable paths on Windows).

```sh
cargo build --locked
cargo build --locked --features trellis-rs/legacy-fixtures --target-dir target/legacy
python3 trellis-cli/tests/migrate_native.py target/debug/trellis-rs target/legacy/debug/trellis-rs
```

Run `cargo run --locked --example assets -- --check` to verify the native bundles.
The optional comparison tests accept a separate executable. Run `project.py BINARY --compare REFERENCE` for initialization.
Use `update.py LEGACY --compare REFERENCE` and `handoff.py LEGACY REFERENCE` with two compatible legacy builds.
The normal test suite uses the frozen legacy fixtures and the shared platform digest.
