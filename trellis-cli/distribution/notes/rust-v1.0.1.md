# Trellis 1.0.1

macOS ARM64 和 Windows AMD64 现在都可以直接用解压后的程序安装、升级和卸载。Windows 无需运行 PowerShell 脚本或修改执行策略。

## 安装或从 1.0.0 升级

先通过独立可信渠道核对沿用的 1.0.0 Ed25519 公钥，验证 `SHA256SUMS.sig` 和压缩包摘要。完整解压后，在解压目录运行对应命令。

| 平台 | 安装或覆盖受管版本 | 卸载 |
| --- | --- | --- |
| macOS ARM64 | `./trellis install` | `./trellis uninstall` |
| Windows AMD64 | `.\trellis.exe install` | `.\trellis.exe uninstall` |

重启终端和编辑器，运行 `trellis --version` 确认版本为 1.0.1。安装程序会验证签名清单和程序摘要。自定义安装目录请沿用原来的 `TRELLIS_BIN_DIR`。Windows 程序未经 Authenticode 签名，macOS 程序未经 Apple 公证。

Linux 仅提供源码支持。运行 `cargo build --locked --release`，将 `target/release/trellis-rs` 以 `trellis` 的名称放入 PATH。

## 初始化和迁移

- 新项目用 `trellis init` 默认启用 Codex，也可直接指定平台，如 `trellis init pi`。
- 安装不会改动已有工作区。原生项目用 `trellis update --dry-run` 预览变更。旧版迁移仅支持 0.6.17 及以前版本。

[使用说明](https://github.com/Bouchee/Trellis/blob/rust-v1.0.1/README_CN.md)

Ed25519 公钥 `b8b6d0874b496fb5f25ef766daf5a34c365cc127ef9ec20b59b234e27750a285`
