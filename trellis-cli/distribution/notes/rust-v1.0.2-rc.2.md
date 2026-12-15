# Trellis 1.0.2-rc.2

## 工作区更新

**命令行为有变化。** `trellis update` 和 `trellis update --migrate` 现在会直接执行，包括在脚本中运行时。
请从这两个命令中删除 `--yes` 或 `-y`，否则会报参数错误。其他子命令的确认选项保持不变。

| 工作区 | 只读预览 | 应用变更 |
| --- | --- | --- |
| 原生工作区 | `trellis update --dry-run` | `trellis update` |
| 0.6.17 及更早的 Python 工作区 | `trellis update --migrate --dry-run` | `trellis update --migrate` |

RC2 补齐 v0.6.17 的 3 个项目脚本和 4 个 Codex、Claude 钩子的 SHA-256 指纹。
迁移时仍会检查文件路径、内容和安装记录。未解决的冲突会阻止更新。
迁移成功后，请保存备份目录和恢复摘要。运行 `trellis version` 检查工作区版本。

## 安装

先用独立可信渠道取得的 Ed25519 公钥验证 SHA256SUMS.sig，再对照 SHA256SUMS 核对下载文件。ZIP 和 tar.gz 需完整解压后在解压目录执行安装命令。

| 平台 | 安装包 | 安装命令 |
| --- | --- | --- |
| macOS ARM64 | trellis-1.0.2-rc.2-macos-arm64.zip | `./trellis install` |
| Windows AMD64 | trellis-1.0.2-rc.2-windows-amd64.zip | `.\trellis.exe install` |
| Linux AMD64 | trellis-1.0.2-rc.2-linux-amd64.tar.gz | `./trellis install` |

Ubuntu 20.04 和 26.04 共用 Linux AMD64 静态 tar.gz。默认安装到 ~/.local/bin，安装后可直接运行 `trellis uninstall` 卸载。macOS 程序未经 Apple 公证，Windows 程序未经 Authenticode 签名。
