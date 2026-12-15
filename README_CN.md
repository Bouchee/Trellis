[English](README.md) · [正式版说明](trellis-cli/distribution/notes/rust-v1.0.1.md) · [命令行指南](trellis-cli/README.md)

Trellis 把 AI 编程任务的上下文保存在项目仓库里。换个会话继续开发时，智能体可以查到上次确认的需求、项目约定和已经做过的验证。

本项目是 [Trellis](https://github.com/mindfold-ai/Trellis) 的 Rust 分支。使用 **1.0.1** 预编译程序运行核心命令和托管钩子，无需安装 Node.js、Python 或 Rust 工具链。涉及 Git 的操作仍需安装 Git。

## 安装命令行工具

从可信的[发行页面](https://github.com/Bouchee/Trellis/releases/tag/rust-v1.0.1)选择对应平台的压缩包。对于签名发行包，先通过独立可信渠道确认 Ed25519 公钥，用它验证 `SHA256SUMS.sig`，再对照 `SHA256SUMS` 核对压缩包摘要。完整解压后，在解压目录运行安装命令。

| 平台 | 安装命令 | 默认目录 |
| --- | --- | --- |
| macOS ARM64 | `./trellis install` | `~/.local/bin` |
| Windows AMD64 | `.\trellis.exe install` | `%LOCALAPPDATA%\Trellis\bin` |

以上命令适用于包含 `install` 子命令的新版签名包。请在完整解压的目录中运行。安装程序会验证签名清单和程序摘要，默认更新当前用户的 PATH。从 1.0.2-rc.1 开始可直接运行 `trellis uninstall`。1.0.1 卸载时在解压目录运行 `./trellis uninstall`（macOS）或 `.\trellis.exe uninstall`（Windows）。

从 1.0.2-rc.1 起，请在[发行页面](https://github.com/Bouchee/Trellis/releases)选择对应版本。macOS ARM64 和 Windows AMD64 使用 ZIP。Ubuntu 20.04 和 26.04 的 AMD64 设备共用同一份 Linux 静态 tar.gz。

- 当前用户安装：解压 tar.gz，在解压目录执行 `./trellis install`。卸载执行 `trellis uninstall`。

**已发布的 1.0.0** 仍使用 `sh install.sh`（macOS）或 `pwsh -NoProfile -File .\install.ps1`（Windows）。Windows 脚本受本机执行策略限制。

重启终端和编辑器，运行 `trellis --version`，确认版本与下载的发行包一致。如果仍显示旧版，macOS 用户可运行 `type -a trellis`，Windows 用户可运行 `Get-Command trellis -All`。检查终端和编辑器的 PATH，确保原生程序目录排在旧版 npm 启动器之前。

从源码构建时，在仓库根目录运行 `cargo build --locked --release`。将生成的 `target/release/trellis-rs` 以 `trellis` 的名称放到 PATH 中，供钩子调用。Windows 下保留 `.exe` 扩展名。

## 初始化新项目

在新项目根目录选择一条命令。省略平台名时默认启用 Codex。

```sh
trellis init
trellis init pi
trellis init claude
trellis init droid
trellis init codex pi
```

**以下命令需要 1.0.2-rc.1 或更新版本。** 使用 `trellis init --antigravity` 启用 Google Antigravity。与 Codex 共用项目时运行 `trellis init codex antigravity`。对于 1.0.1 项目，先用 `trellis update --dry-run` 预览变更，确认后运行 `trellis update --yes`，再添加 Antigravity。使用 `/trellis-start` 开始会话。如已有 `.agents/hooks.json`，请按[配置说明](trellis-cli/README.md#google-antigravity)手动合并钩子。

以上是当前源码的用法。**已发布的 1.0.0** 请用 `trellis init --yes` 或 `trellis init --pi --yes`。旧参数可与平台名混用。重复初始化会保留已有平台。遇到已管理文件的改动时，交互式终端会询问是否覆盖，默认保留。使用 `--yes` 可跳过提示并保留本地文件。

如需指定开发者，在初始化命令后加 `--user alice`，将 `alice` 换成你的名字。然后检查项目状态。

```sh
trellis context --mode default
trellis task list
```

首次初始化时指定开发者或自动读取到 Git 用户名后，任务列表中应出现 **Bootstrap Guidelines**。用 Codex 打开项目，试着这样开始第一轮对话。

> 继续 Bootstrap Guidelines 任务。找出仓库里的测试命令，列出每条命令的出处。等我确认后，再写入项目规范。

## 跨会话继续工作

| 想了解什么 | 去哪里查 |
| --- | --- |
| 项目有哪些约定？ | `.trellis/spec/` 保存项目规范和示例。 |
| 这次要做什么？ | `.trellis/tasks/` 记录各任务的状态，任务目录中的 `prd.md` 可用于记录需求和验收条件。 |
| 上次验证了什么？ | `.trellis/workspace/` 保存开发者的工作日志。 |

例如，开发 CSV 导出功能时，先在任务计划中约定列顺序和字符编码。实现后，把用于验证的样例文件记入日志。下次打开新会话，运行 `trellis task list`，将任务路径交给智能体。对于状态为 `in_progress` 的任务，可用 `trellis task bind TASK_PATH` 绑定当前会话，避免重复触发启动钩子。

复杂任务可使用 [Poteto 规划指南](trellis-core/assets/source/trellis-poteto-mode/SKILL.md)。用 `prototype` 在独立目录对比方案，用 `feature` 规划接口和可并行开展的工作。

## 已有项目

安装命令行工具后，已有工作区保持原样。在每个项目根目录运行 `trellis version`，查看程序版本、工作区格式和工作流版本。

### 更新原生工作区

先用 `trellis update --dry-run` 预览差异。核对本地修改后，运行 `trellis update --yes` 应用无冲突的更新。

### 迁移旧版 Python 工作区

仅支持 `.trellis/.version` 为 **0.6.17 及更早版本**的旧工作区，仍需通过脚本和模板校验。版本缺失、无效或高于上限时不会执行迁移。原生工作区直接使用 `trellis update`，无需 `--migrate`。此限制不影响 1.0.0 及后续版本的程序升级。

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

迁移必须生成恢复数据。将备份目录排除在共享同步之外，另行保存命令输出的 SHA-256。具体步骤见[恢复指南](trellis-cli/README.md#legacy-migration-rehearsal)。运行 `trellis local-state` 可查看设备状态目录。[导入开发者身份和会话](trellis-cli/README.md#new-workspaces)需要单独操作。

[维护原生模板](trellis-core/assets/README.md) · [在无 Node.js 环境中构建和测试](trellis-cli/README.md#development)

[上游项目](https://github.com/mindfold-ai/Trellis) · [AGPL-3.0](LICENSE)
