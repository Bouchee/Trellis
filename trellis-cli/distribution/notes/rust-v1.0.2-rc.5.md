# Trellis 1.0.2-rc.5

## 相比 RC4 的变化

- 修复任务文档被重复列入上下文清单后提前截断的问题。当前任务的需求、设计和实施文档都使用任务文档额度。
- 总量不足时，优先保留任务文档，再分配参考资料额度。正文仍按原清单顺序展示。
- 上下文不完整时，在空间允许的情况下提示遗漏数量和补读方式。可通过 `trellis context --mode agent` 的 JSON 输出查看 `omitted`。
- 默认额度保持不变。单份参考资料为 32 KiB，单份任务文档为 64 KiB，总量为 128 KiB。

## 使用提示

长清单中的参考资料可能仍需补读。Antigravity CLI 无界面模式可能拦截未获授权的命令。若工具只展示输出预览，请按工具提示检查完整输出。

## 升级已有项目

安装 CLI 后重启终端和编辑器，运行 `trellis --version` 确认显示 `1.0.2-rc.5`。多设备共用项目时先升级所有设备。
从 1.0.1 或之前的 1.0.2 候选版 升级时，先运行 `trellis update --dry-run` 检查差异，确认后运行 `trellis update`。旧 Python 工作区使用 `trellis update --migrate --dry-run` 预览。

从 RC2 开始，`update` 和 `update --migrate` 默认直接执行。请从脚本的这两条命令中移除 `--yes` 和 `-y`。

## 下载与安装

先用独立可信渠道取得的 Ed25519 公钥验证 SHA256SUMS.sig，再对照 SHA256SUMS 核对下载文件。ZIP 和 tar.gz 需完整解压后在解压目录执行安装命令。

| 平台 | 安装包 | 安装命令 |
| --- | --- | --- |
| macOS ARM64 | trellis-1.0.2-rc.5-macos-arm64.zip | `./trellis install` |
| Windows AMD64 | trellis-1.0.2-rc.5-windows-amd64.zip | `.\trellis.exe install` |
| Linux AMD64 | trellis-1.0.2-rc.5-linux-amd64.tar.gz | `./trellis install` |

Ubuntu 20.04 和 26.04 共用 Linux AMD64 静态 tar.gz。默认安装到 ~/.local/bin，安装后可直接运行 `trellis uninstall` 卸载。macOS 程序未经 Apple 公证，Windows 程序未经 Authenticode 签名。
