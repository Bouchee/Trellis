[English](README.md) · [候选版说明](crates/trellis-cli/distribution/notes/rust-v1.0.0-rc.2.md) · [命令行指南](crates/trellis-cli/README.md)

Trellis 把 AI 编程任务的上下文保存在项目仓库里。换个会话继续开发时，智能体可以查到上次确认的需求、项目约定和已经做过的验证。

本项目是 [Trellis](https://github.com/mindfold-ai/Trellis) 的 Rust 分支。使用 **1.0.0-rc.2** 预编译程序运行核心命令和托管钩子，无需安装 Node.js、Python 或 Rust 工具链。涉及 Git 的操作仍需安装 Git。

## 安装命令行工具

从可信的[发行页面](https://github.com/Bouchee/Trellis/releases)选择对应平台的压缩包。对于签名发行包，先通过独立可信渠道确认 Ed25519 公钥，用它验证 `SHA256SUMS.sig`，再对照 `SHA256SUMS` 核对压缩包摘要。完整解压后，在解压目录运行安装命令。

| 平台 | 安装命令 | 默认目录 |
| --- | --- | --- |
| macOS ARM64 | `sh install.sh` | `~/.local/bin` |
| Windows AMD64 | `pwsh -NoProfile -File .\install.ps1` | `%LOCALAPPDATA%\Trellis\bin` |

重启终端和编辑器，运行 `trellis --version`，确认版本为 `1.0.0-rc.2`。如果仍显示旧版，macOS 用户可运行 `type -a trellis`，Windows 用户可运行 `Get-Command trellis -All`。检查终端和编辑器的 PATH，确保原生程序目录排在旧版 npm 启动器之前。

从源码构建时，在仓库根目录运行 `cargo build --locked --release`。将生成的 `target/release/trellis-rs` 以 `trellis` 的名称放到 PATH 中，供钩子调用。Windows 下保留 `.exe` 扩展名。

## 初始化新项目

如果项目中已有 `.trellis/`，请直接阅读[已有项目](#已有项目)。新项目可在根目录运行以下命令，将 `alice` 换成你的开发者名称。这里以 Codex 为例。仅支持 Codex（`--codex`，默认）、Claude Code（`--claude`）、Factory Droid（`--droid`）和 Pi（`--pi`）。可组合多个参数。

```sh
trellis init --codex --yes --user alice
trellis context --mode default
trellis task list
```

任务列表中应出现 **Bootstrap Guidelines**。用 Codex 打开项目，试着这样开始第一轮对话。

> 继续 Bootstrap Guidelines 任务。找出仓库里的测试命令，列出每条命令的出处。等我确认后，再写入项目规范。

## 跨会话继续工作

| 想了解什么 | 去哪里查 |
| --- | --- |
| 项目有哪些约定？ | `.trellis/spec/` 保存项目规范和示例。 |
| 这次要做什么？ | `.trellis/tasks/` 记录各任务的状态，任务目录中的 `prd.md` 可用于记录需求和验收条件。 |
| 上次验证了什么？ | `.trellis/workspace/` 保存开发者的工作日志。 |

例如，开发 CSV 导出功能时，先在任务计划中约定列顺序和字符编码。实现后，把用于验证的样例文件记入日志。下次打开新会话，运行 `trellis task list`，将任务路径交给智能体。对于状态为 `in_progress` 的任务，可用 `trellis task bind TASK_PATH` 绑定当前会话，避免重复触发启动钩子。

复杂任务可使用 [Poteto 规划指南](crates/trellis-core/assets/source/trellis-poteto-mode/SKILL.md)。用 `prototype` 在独立目录对比方案，用 `feature` 规划接口和可并行开展的工作。

## 已有项目

安装命令行工具后，已有工作区保持原样。在每个项目根目录运行 `trellis version`，查看程序版本、工作区格式和工作流版本。

### 更新原生工作区

先用 `trellis update --dry-run` 预览差异。核对本地修改后，运行 `trellis update --yes` 应用无冲突的更新。

### 迁移旧版 Python 工作区

先在暂停同步的私有副本上演练。确认所有设备都支持工作区格式 `1`。

```sh
trellis migration-check
trellis update --migrate --dry-run
```

第一条命令清点旧脚本，第二条还会检查各工具的钩子和模板。如果迁移受阻，逐项核对提示的文件，保留自定义设置后再试。演练成功后，在原项目重复上述检查。确认变更范围后执行迁移。

```sh
trellis update --migrate --yes
trellis version
trellis update --dry-run
```

检查工作区报告中的 `legacy_python` 是否为 `false`，并确认预览中待迁移项为零。此后，所有设备都应使用原生 CLI 操作该项目。

迁移必须生成恢复数据。将备份目录排除在共享同步之外，另行保存命令输出的 SHA-256。具体步骤见[恢复指南](crates/trellis-cli/README.md#legacy-migration-rehearsal)。运行 `trellis local-state` 可查看设备状态目录。[导入开发者身份和会话](crates/trellis-cli/README.md#new-workspaces)需要单独操作。

[维护原生模板](crates/trellis-core/assets/README.md) · [在无 Node.js 环境中构建和测试](crates/trellis-cli/README.md#development)

[上游项目](https://github.com/mindfold-ai/Trellis) · [AGPL-3.0](LICENSE)
