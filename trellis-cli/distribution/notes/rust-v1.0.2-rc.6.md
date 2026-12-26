# Trellis 1.0.2-rc.6

## 相比 RC5 的变化

- 新任务树最多两级。每个父任务可以有多个直属子任务。更细的步骤写入实施计划。旧的多层任务树仍可读取，归档时从最末级开始。
- 追加子任务前，工作流会提示核对父任务的最新需求、计划和已有成果。子任务上下文中的 `Parent:` 指向父任务的 `prd.md`。需求变更后会再次提示复核。
- 创建、挂接和归档时会检查父子关系。父任务仍有未归档的子任务时，CLI 会拒绝归档父任务。`task create --force` 也会拒绝覆盖已关联或损坏的任务记录。
- 路径和带日期的任务目录名必须精确匹配。使用简写时，请提供唯一且完整的 slug。子任务归档后，父任务的材料清单可以继续引用原路径。用 `trellis task list-context <父任务目录>` 查看解析结果。

## 子代理与审批

委派时，首行单独写 `Active task: <任务目录>`。若 Codex 的 `SubagentStart` 未提供委派正文，Hook 只给出回退提示。子代理需按委派路径读取任务上下文。Pi 也需要明确的委派路径。

上下文注入不授予工具执行权限。Claude Code 和 Droid 对缺少任务头的调用保留原输入。Claude Code 自动模式可能拒绝经 Hook 改写的 Agent 调用。

## 升级已有项目

1. 先在共用项目的各台设备上安装新版 CLI。重启终端和编辑器，运行 `trellis --version` 确认版本为 `1.0.2-rc.6`。
2. 在项目根目录运行 `trellis update --dry-run`。旧 Python 工作区请用 `trellis update --migrate --dry-run` 预览迁移。
3. 原生工作区确认差异后运行 `trellis update`。若已自定义 `.trellis/workflow.md`，可用 `trellis update --skip-all` 保留所有冲突文件，更新其余文件。请对照新版补入父任务复核规则。

## 下载与安装

先用独立可信渠道取得的 Ed25519 公钥验证 `SHA256SUMS.sig`，再对照 `SHA256SUMS` 核对下载文件。完整解压后，在解压目录执行安装命令。

| 平台 | 安装包 | 安装命令 |
| --- | --- | --- |
| macOS ARM64 | trellis-1.0.2-rc.6-macos-arm64.zip | `./trellis install` |
| Windows AMD64 | trellis-1.0.2-rc.6-windows-amd64.zip | `.\trellis.exe install` |
| Linux AMD64 | trellis-1.0.2-rc.6-linux-amd64.tar.gz | `./trellis install` |

Linux AMD64 提供静态构建。macOS 程序未经 Apple 公证，Windows 程序未经 Authenticode 签名。
