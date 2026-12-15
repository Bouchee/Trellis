# Trellis 1.0.2-rc.1

此候选版恢复 Google Antigravity 支持。Codex 与 Antigravity 共用 AGENTS.md 和 .agents/skills/。平台专属提示由会话钩子提供。

## 安装

先用独立可信渠道取得的 Ed25519 公钥验证 SHA256SUMS.sig，再对照 SHA256SUMS 核对下载文件。ZIP 和 tar.gz 需完整解压后在解压目录执行安装命令。

| 平台 | 安装包 | 安装命令 |
| --- | --- | --- |
| macOS ARM64 | trellis-1.0.2-rc.1-macos-arm64.zip | `./trellis install` |
| Windows AMD64 | trellis-1.0.2-rc.1-windows-amd64.zip | `.\trellis.exe install` |
| Linux AMD64 | trellis-1.0.2-rc.1-linux-amd64.tar.gz | `./trellis install` |

Ubuntu 20.04 和 26.04 共用 Linux AMD64 静态 tar.gz。默认安装到 ~/.local/bin，安装后可直接运行 `trellis uninstall` 卸载。macOS 程序未经 Apple 公证，Windows 程序未经 Authenticode 签名。

## 启用 Antigravity

重启终端后运行 `trellis --version`。已有 1.0.1 原生项目先执行 `trellis update --dry-run`，检查后执行 `trellis update --yes`。在项目根目录运行 `trellis init --antigravity`。已有自定义 .agents/hooks.json 时请手动合并钩子。

Antigravity 客户端的实际会话仍待验证。
