# Native Trellis preview

Download the **Rust CLI** workflow artifact for your machine from the codex/trellis-rs branch. Extract the entire archive. Check BUILD.txt against the expected Git commit. SHA256SUMS detects corruption of the executable. The Windows binary has no Authenticode signature and the macOS build has no Developer ID notarization. Install only from a trusted workflow run.

| Package | Install from the extracted folder | Uninstall |
| --- | --- | --- |
| trellis-macos-arm64 | `sh install.sh` | `sh install.sh uninstall` |
| trellis-windows-amd64 | `pwsh -NoProfile -File .\install.ps1` | `pwsh -NoProfile -File .\install.ps1 -Uninstall` |

The installers use ~/.local/bin on macOS and %LOCALAPPDATA%\Trellis\bin on Windows. Set TRELLIS_BIN_DIR to an absolute directory to manage PATH yourself. Keep that setting for uninstall. The default macOS install adds ~/.local/bin to .zprofile and leaves that shared search path on uninstall. Restart the terminal and editor. Check `type -a trellis` or `Get-Command trellis -All` and `trellis --version` before using a project. Put the native binary first if an npm shim shadows it. GUI editors must inherit the same PATH.

## New workspaces

Run `trellis init --codex --yes --user alice` in a new directory. Run `trellis context --mode default` and `trellis update --dry-run` to inspect it. Use `trellis update --yes` to apply non-conflicting changes. Back up edited files before choosing a conflict policy. Legacy Python workspaces require a separate migration. Keep the old launcher available for those projects.

Install the CLI on each device. Exclude .trellis/.developer, .trellis/.runtime and .trellis/.current-task from sync. Initialize the local identity with `trellis developer init NAME` and bind an existing task with `trellis task bind TASK_PATH`. Share tasks, specs, workspace journals and managed configuration. Coordinate edits to the same file before syncing.

Core commands and managed hooks run without Python or Node. Git operations require Git. Optional integrations use their own host or executable. Native channel post/messages exchanges local session messages. Native mem search reads project journals. Worker spawning, forum channels and private host transcript indexing remain outside this preview.

## Versions and releases

Use `trellis --version` for the program and `trellis version --json` for all three versions including the installed workspace. Cargo.toml sets the program version for both crates. The native assets/versions.json in trellis-core defines the supported workspace format and template revision. Regenerate native.mjs outputs when those change.

- .trellis/.format-version is an integer schema marker. A missing marker is allowed for older projects. Unknown formats block writes even with --force. A native update can add the marker to a pre-marker native project.
- .trellis/.version records the template revision and orders template migrations. A CLI-only patch does not change this file.
- Rust preview tags use rust-v followed by the exact Cargo version. Only macOS ARM64 and Windows AMD64 artifacts are built. The Rust branch has no npm publishing workflow. Check the default branch separately before publishing a GitHub Release.

## Upgrade and migration previews

The archive includes manifest.json with the executable size and digest, commit, target platform and versions. This describes the build and does not authenticate its publisher. Automatic replacement is not enabled.

Run `trellis migration-check` to inventory .trellis/scripts without executing scripts or changing files. The JSON distinguishes known historical content matching the local receipt (verified), known content lacking a matching receipt (unconfirmed), changed files at known paths (modified) and other paths (unknown). Any links or malformed receipt JSON stop the scan. This inventory does not authorize deletion or cover host hooks and skills.

### Offline upgrade

Use an independently verified Ed25519 public key (32 bytes as hex). The offline publisher signs the exact manifest.json bytes and stores the 64-byte signature as hex in manifest.sig. Never take the trusted key from the downloaded archive. Unsigned CI packages cannot be used for this upgrade. The initial installer still assumes a trusted download.

```sh
trellis upgrade --package DIR --key TRUSTED_PUBLIC_KEY_HEX
trellis upgrade --package DIR --key TRUSTED_PUBLIC_KEY_HEX --yes
trellis upgrade --rollback PREVIOUS_SHA256
trellis upgrade --rollback PREVIOUS_SHA256 --yes
```

Keep the rollback digest printed on success. The old binary remains in the installation directory. On Windows, run an identical copy of the installed executable from a separate directory and supply --bin-dir pointing to the original installation. Close other instances first. Checks work offline. No automatic downloads or remote version polling.

### Legacy migration rehearsal

Stop syncing the disposable copy, ensure each recipient's native CLI supports the same format, then run `trellis update --migrate --dry-run`. Review all changes including host hooks. Only an explicit `trellis update --migrate --yes` can retire legacy files. Modified or unconfirmed managed scripts block migration. Keep the printed backup name and manifest SHA-256 separately. Verify recovery with `trellis restore-migration .backup-NAME --sha256 DIGEST` and append --yes to restore. Changed live files or damaged backups stop restore. Keep .trellis/.backup-* private and outside synchronization. Old untracked custom scripts and optional status line scripts may remain.

## Development

Build with `cargo build --locked`. The development binary is named trellis-rs. Run tests/portable.py with the executable path as its argument. Pushes and pull requests run tests only. Use the Trellis Rust manual workflow with packaging enabled or a matching Rust tag to produce the two archives. Newer pushes cancel obsolete test runs for the same ref.

The legacy-fixtures feature builds a separate CLI from the frozen 0.6.17 resource bundles. To reproduce a migration test locally run these commands from the repository root (append .exe to executable paths on Windows).

```sh
cargo build --locked
cargo build --locked --features trellis-rs/legacy-fixtures --target-dir target/legacy
python3 crates/trellis-cli/tests/migrate_native.py target/debug/trellis-rs target/legacy/debug/trellis-rs
```

Node is used for the native asset consistency check and disposable test signatures. No JavaScript workspace installation is needed. Historical TypeScript comparisons, handoff.py and the two legacy bundle exporters require the older workspace. Use a separate checkout of b1ec95f0 for those operations. The files in packages/ remain as reference source.
