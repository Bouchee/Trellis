# Trellis Rust

[English](README.md) · [下载](https://github.com/Bouchee/Trellis/releases) · [使用指南](trellis-cli/README.md)

这是 [Trellis](https://github.com/mindfold-ai/Trellis) 的 Rust 重构版。Trellis 把项目规范、任务需求和验证记录保存在仓库里，让 AI 编程助手在新会话中也能接着上次的工作继续开发。

## 相比原版的四项改动

- **用 Rust 重写命令行工具和钩子。** 将项目模板编译进 `trellis` 可执行文件。使用预编译包时，无需安装 Node.js、Python 或 Rust。
- **减少 Hook 注入的上下文。** 会话启动时只提供项目和当前任务的摘要。进入具体步骤时再读取对应的工作流指令，减少重复占用的上下文。
- **按 ASD-STE100 规则重写工作流文档。** 同一个概念使用同一个术语，每条指令只写一个主要动作。需求文档集中定义验收条件，设计和实施计划直接引用。
- **新增土豆模式（Poteto Mode）。** 有多个可行方案时，用 `prototype` 在独立目录里做原型对比。开发复杂功能时，用 `feature` 先明确数据结构、接口和可以并行的工作。

## 客户端最低适配版本

Codex CLI ≥ 0.177.4、Factory Droid ≥ 1.34.0、Pi ≥ 1.10.0、Antigravity CLI ≥ 1.5.31。
Claude Code ≥ 2.1.347 仅按官方文档适配。各端验证范围见[客户端说明](trellis-cli/README.md#client-coverage)。

## 安装

从 [GitHub Releases](https://github.com/Bouchee/Trellis/releases) 下载对应的压缩包。完整解压后，在解压目录运行安装命令。

| 系统 | 压缩包 | 安装命令 |
| --- | --- | --- |
| macOS（Apple 芯片） | ZIP | `./trellis install` |
| Windows x86-64 | ZIP | `.\trellis.exe install` |
| Linux x86-64 | tar.gz | `./trellis install` |

重新打开终端，运行 `trellis --version` 确认安装成功。

## 使用

在项目根目录运行以下命令。将 `alice` 换成你的名字。

```sh
trellis init --user alice
trellis task list
```

默认启用 Codex。也可以在 `init` 后指定一个或多个助手，例如 `trellis init claude` 或 `trellis init codex antigravity`。可选值为 `codex`、`claude`、`droid`、`pi` 和 `antigravity`。

新任务最多两级。追加子任务前先核对父任务的要求和已有成果，再把交付项登记到父任务的实施计划。旧任务树仍可从叶节点向上归档。详见[任务关系与兼容性](trellis-cli/README.md#plan-work-under-a-parent)。

首次初始化后，在编程助手中输入以下提示，建立项目规范。

> 继续 Bootstrap Guidelines 任务。找出项目的构建和测试命令，列出出处。等我确认后再写入项目规范。

要使用[土豆模式](trellis-core/assets/source/trellis-poteto-mode/SKILL.md)，在对话中直接说明要比较的方案和判断标准。

> 用土豆模式比较两种 CSV 导出方案。分别实现一次性导出和流式导出的最小原型。用同一份数据测量耗时和峰值内存，给出建议。先不要改业务代码。

### 单独切换或升级工作流

默认使用 `native`，即内置的 pstack-ste。运行 `trellis workflow --list` 查看项目当前选择和本地修改。
如需上游流程，先用 `trellis workflow --template upstream --dry-run` 预览，再用 `trellis workflow --template upstream` 切换。
该模板保留上游的建项询问方式，命令已适配 Rust。它无需 Python 脚本。

用 `trellis workflow --update` 单独更新当前工作流。用 `trellis workflow --rollback` 离线恢复上一次工作流。
切回默认流程请用 `trellis workflow --template native`。有本地修改时，先用 `--create-new` 生成对照文件。
详见[工作流管理与外部模板](trellis-cli/README.md#manage-a-workflow-independently)。

[命令行指南](trellis-cli/README.md) · [AGPL-3.0](LICENSE)
