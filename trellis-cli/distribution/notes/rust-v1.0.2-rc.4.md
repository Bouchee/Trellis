# Trellis 1.0.2-rc.4

## 相比 RC3 的变化

- 精简八项核心技能及入口提示。五个平台共用同一份 `trellis-update-spec` 模板。
- `trellis-check` 在修复前检查关联任务状态。任务仍在规划时，报告问题并等待审批。只有 `in_progress` 任务允许修复。
- 开发和检查技能复用已注入的上下文。启动和续接指令明确平台参数、审批步骤及执行方法。
- 缺陷复盘不再要求立即提交。收尾前先区分当前任务与其他工作的未提交改动。

## 升级已有项目

安装 CLI 后重启终端和编辑器，运行 `trellis --version` 确认显示 `1.0.2-rc.4`。多设备共用项目时先升级所有设备。
从 1.0.1、RC2 或 RC3 升级时，先运行 `trellis update --dry-run` 检查差异，确认后运行 `trellis update`。旧 Python 工作区使用 `trellis update --migrate --dry-run` 预览。

从 RC2 开始，`update` 和 `update --migrate` 默认直接执行。请从脚本的这两条命令中移除 `--yes` 和 `-y`。

## 下载与安装

先用独立可信渠道取得的 Ed25519 公钥验证 SHA256SUMS.sig，再对照 SHA256SUMS 核对下载文件。ZIP 和 tar.gz 需完整解压后在解压目录执行安装命令。

| 平台 | 安装包 | 安装命令 |
| --- | --- | --- |
| macOS ARM64 | trellis-1.0.2-rc.4-macos-arm64.zip | `./trellis install` |
| Windows AMD64 | trellis-1.0.2-rc.4-windows-amd64.zip | `.\trellis.exe install` |
| Linux AMD64 | trellis-1.0.2-rc.4-linux-amd64.tar.gz | `./trellis install` |

Ubuntu 20.04 和 26.04 共用 Linux AMD64 静态 tar.gz。默认安装到 ~/.local/bin，安装后可直接运行 `trellis uninstall` 卸载。macOS 程序未经 Apple 公证，Windows 程序未经 Authenticode 签名。
