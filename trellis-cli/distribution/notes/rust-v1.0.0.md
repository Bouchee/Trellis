# Trellis 1.0.0

Rust CLI 首个正式版，提供 macOS ARM64 和 Windows AMD64 安装包。核心命令和托管钩子无需 Node.js、Python 或 Rust 工具链。涉及版本控制的操作仍需 Git。

## 从 RC2 升级

- 新项目默认使用 Codex。可组合 `--codex`、`--claude`、`--droid` 和 `--pi` 启用 Codex、Claude Code、Factory Droid 和 Pi。
- 仅支持上述四个平台。其他平台的初始化参数已移除，旧项目中的相关配置不再维护。依赖这些集成的项目请先评估兼容性。
- 四个平台共享工作流导航。Claude Code 和 Pi 精简启动上下文，Droid 和 Pi 改用共享的 `trellis-finish-work` 技能。
- 工作区格式仍为 1，内置工作流仍为 pstack-ste 1.3.1。安装 CLI 不会同步工作区。已有原生项目可运行 `trellis update --dry-run` 检查差异。

## 安装与校验

通过独立可信渠道确认 Ed25519 公钥，验证 `SHA256SUMS.sig`，再对照 `SHA256SUMS` 检查压缩包摘要。Windows 程序未使用 Authenticode 签名，macOS 程序未经过 Apple 公证。

完整解压后，在 macOS 运行 `sh install.sh`，在 Windows 运行 `pwsh -NoProfile -File .\install.ps1`。重启终端和编辑器，运行 `trellis --version` 确认版本为 1.0.0。

旧 Python 项目请先阅读[迁移说明](https://github.com/Bouchee/Trellis/blob/rust-v1.0.0/README_CN.md)，在副本上预演迁移。
