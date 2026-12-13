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

## Development

Build with `cargo build --locked`. The development binary is named trellis-rs. Run tests/portable.py with the executable path as its argument. The workflow runs compatibility checks on Linux, Windows and macOS before packaging only the two targets above. The legacy-fixtures feature is reserved for testing compatibility with the TypeScript templates.
