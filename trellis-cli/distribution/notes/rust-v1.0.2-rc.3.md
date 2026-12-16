# Trellis 1.0.2-rc.3

## 相比 RC2 的变化

- 简单问答可直接处理，减少不必要的建任务提示。复杂请求仍按工作流确认任务范围。
- 统一多客户端的任务分派规则，按分派模式创建任务材料。子代理按角色读取上下文，恢复会话时重新定位当前任务。
- 常规集成测试、原生打包和签名检查迁移到 Rust。正式组包前核对本地标签、提交和工作区状态。

## 升级已有项目

安装 CLI 后重启终端和编辑器，运行 `trellis --version` 确认显示 `1.0.2-rc.3`。多设备共用项目时先升级所有设备。
从 1.0.1 或 RC2 升级时，先运行 `trellis update --dry-run` 检查差异，确认后运行 `trellis update`。旧 Python 工作区使用 `trellis update --migrate --dry-run` 预览。

从 RC2 开始，`update` 和 `update --migrate` 默认直接执行。请从脚本的这两条命令中移除 `--yes` 和 `-y`。

## 下载与安装

先用独立可信渠道取得的 Ed25519 公钥验证 SHA256SUMS.sig，再对照 SHA256SUMS 核对下载文件。ZIP 和 tar.gz 需完整解压后在解压目录执行安装命令。

| 平台 | 安装包 | 安装命令 |
| --- | --- | --- |
| macOS ARM64 | trellis-1.0.2-rc.3-macos-arm64.zip | `./trellis install` |
| Windows AMD64 | trellis-1.0.2-rc.3-windows-amd64.zip | `.\trellis.exe install` |
| Linux AMD64 | trellis-1.0.2-rc.3-linux-amd64.tar.gz | `./trellis install` |

Ubuntu 20.04 和 26.04 共用 Linux AMD64 静态 tar.gz。默认安装到 ~/.local/bin，安装后可直接运行 `trellis uninstall` 卸载。macOS 程序未经 Apple 公证，Windows 程序未经 Authenticode 签名。
