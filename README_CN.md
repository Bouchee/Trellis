<p align="center">
<picture>
<source srcset="assets/trellis.png" media="(prefers-color-scheme: dark)">
<source srcset="assets/trellis.png" media="(prefers-color-scheme: light)">
<img src="assets/trellis.png" alt="Trellis Logo" width="500" style="image-rendering: -webkit-optimize-contrast; image-rendering: crisp-edges;">
</picture>
</p>

<p align="center">
<strong>开箱即用的 AI 编码工程化框架</strong><br/>
<sub>Trellis 将项目规范、任务计划和会话记录保存在仓库中，便于后续任务和会话复用。</sub>
</p>

<p align="center">
<a href="./README.md">English</a> •
<a href="https://docs.trytrellis.app/zh">上游文档</a> •
<a href="#快速开始">快速开始</a> •
<a href="https://docs.trytrellis.app/zh/advanced/multi-platform">支持平台</a> •
<a href="https://docs.trytrellis.app/zh/start/real-world-scenarios">使用场景</a>
</p>

## 此 fork 的改动

- **Poteto 规划。** 有多个可行方案时，可指定 `prototype`，在独立目录中对比方案。复杂功能可指定 `feature`，先确定数据、接口和并行分工。工作流包含选择规则时，也可以按任务采用这两种方法。Trellis 将选择写入任务计划，续接时恢复。[规划方法](packages/cli/src/templates/common/bundled-skills/trellis-poteto-mode/SKILL.md)
- **续接已有任务。** 在新会话中提供任务编号。对处于 `in_progress` 的任务，`task.py bind` 将它关联到当前会话，且不会再次触发 `after_start` hook。[续接规则](packages/cli/src/templates/common/commands/continue.md)
- **按需修改已评审的计划。** 查询进度时沿用已有 PRD 和评审。局部修订只更新受影响的条款和引用。需求有实质变化时，须重新取得实施批准。用户要求整理多轮规划时，删除废弃草案，保留有效例外、证据和待决问题。[规划规则](packages/cli/src/templates/common/skills/brainstorm.md)

## 快速开始

准备 Node.js 18.17 或更高版本、Python 3.9 或更高版本，以及仓库指定的 pnpm 10.32.1。

```bash
git clone https://github.com/Bouchee/Trellis.git
cd Trellis
git submodule update --init marketplace
pnpm install --frozen-lockfile
pnpm build
TRELLIS_FORK="$(pwd -P)"
```

在同一终端切换到项目目录。首次初始化时选择实际使用的平台。下例同时选用 Codex、Pi 和 Factory Droid。

```bash
node "$TRELLIS_FORK/packages/cli/bin/trellis.js" init --codex --pi --droid -u your-name
```

如果项目已经使用 Trellis，先运行 `node "$TRELLIS_FORK/packages/cli/bin/trellis.js" update --dry-run` 预览变更。核对预览后，去掉 `--dry-run` 再运行同一条命令。

## 为什么用 Trellis？

| 能力 | 带来的改变 |
| --- | --- |
| **项目规范** | 将约定存放在 `.trellis/spec/`，按任务提供相关规范。 |
| **任务驱动工作流** | PRD、实现上下文、审查上下文与任务状态统一存放于 `.trellis/tasks/`，AI 开发过程保持结构化、可追溯。 |
| **项目记忆** | `.trellis/workspace/` 中的工作日志（journal）会保留上一次会话的脉络，因此每次新会话都能基于真实上下文开始。 |
| **团队共享标准** | Spec 随仓库一同版本化，个人总结出的规则与流程可以直接成为整个团队的基础设施。 |
| **多平台复用** | 同一套 Trellis 结构覆盖 22 个 AI coding 平台，无需为每个工具单独搭建工作流。 |

## 工作流程

1. **规划。** 用 `trellis-brainstorm` 澄清需求并写入 `prd.md`。复杂任务还需设计和实施计划。明确批准当前评审版本后，才开始实现。
2. **执行。** 按已批准的计划实施并验证。按当前工作流选择主会话直接执行或委派子代理。委派模式使用 `implement.jsonl` 和 `check.jsonl` 提供上下文。
3. **收尾。** 验证通过后，更新必要的项目规范并提交任务改动。任务完成后使用当前平台的 finish-work 入口归档任务并记录会话。任务未完成时，可在新会话中提供任务编号来续接。

[工作流模板](packages/cli/src/templates/trellis/workflow.md) · [收尾步骤](packages/cli/src/templates/common/commands/finish-work.md)

## 资源

| 需求 | 链接 |
| --- | --- |
| 查阅上游安装说明 | [上游快速开始](https://docs.trytrellis.app/zh/start/install-and-first-task) |
| 了解各平台之间的差异 | [支持平台](https://docs.trytrellis.app/zh/advanced/multi-platform) |
| 查看实际使用场景 | [真实场景](https://docs.trytrellis.app/zh/start/real-world-scenarios) |
| 从 Spec 模板起步 | [Spec 模板](https://docs.trytrellis.app/zh/templates/specs-index) |
| 查阅上游版本记录 | [更新日志](https://docs.trytrellis.app/zh/changelog) |

## 常见问题

<details>
<summary><strong>Trellis 与 <code>CLAUDE.md</code>、<code>AGENTS.md</code>、<code>.cursorrules</code> 有何区别？</strong></summary>

这些文件本身是有用的入口，但容易在长期使用中变得冗长臃肿。Trellis 在此之上补充了：作用域明确的 Spec、按任务划分的 PRD、工作流关卡、工作区记忆，以及按平台自动生成的适配文件。

</details>

<details>
<summary><strong>Trellis 是否仅支持 Claude Code？</strong></summary>

并非如此。Trellis 是项目层基础设施，可在多种 coding agent 与 IDE 中使用。

</details>

<details>
<summary><strong>Trellis 适合个人开发者还是团队？</strong></summary>

两者皆可。个人开发者主要受益于记忆机制与可复用的工作流；团队使用收益更大——标准统一、任务边界清晰、上下文可审查，且具备跨平台可移植性。

</details>

<details>
<summary><strong>是否需要手动编写每一个 Spec 文件？</strong></summary>

并不需要。多数团队的做法是先由 AI 基于现有代码生成初稿，再人工收紧关键规则。Trellis 的效果取决于是否将高价值规则显式化并纳入版本管理。

</details>

<details>
<summary><strong>团队协作时是否会频繁产生冲突？</strong></summary>

工作日志按开发者保存。共享规范与任务随仓库提交，由团队共同评审。

</details>

<details>
<summary><strong>可以临时对比启用与关闭 Trellis 的项目表现吗？</strong></summary>

可以。`trellis ablate` 会先在项目外创建并验证恢复事务，然后临时移除
Trellis 管理的全部项目级表面。请新开一个 agent 会话进行对比；完成后运行
`trellis restore`，即可精确恢复到消融前的状态。两个命令都支持
`--dry-run` 预览。
私有恢复事务会包含 `.trellis` 中 task、spec 和 workspace 的精确字节，
其中可能有用户编写的敏感文本；事务会保留到恢复完成验证为止。

它不同于永久删除的 `trellis uninstall`，也不同于只关闭 hooks 的
`TRELLIS_HOOKS=0`。消融不会启动 agent、管理 worktree、隐藏 Git 变更，
也不会删除全局 CLI、channel 日志或宿主会话记录。如果消融期间某个受管理
路径被修改，恢复会拒绝全部写入，直到冲突被处理。

</details>

## 上游社区

- [官方文档](https://docs.trytrellis.app/zh)
- [GitHub Issues](https://github.com/mindfold-ai/Trellis/issues)
- [Discord](https://discord.com/invite/tWcCZ3aRHc)
- [技术博客](https://docs.trytrellis.app/zh/blog)

### 联系我们

<p align="center">
<img src="assets/wx_link11.jpg" alt="微信群" width="260" />
&nbsp;&nbsp;&nbsp;&nbsp;
<img src="assets/feishu-group-qr.jpg" alt="飞书话题群" width="260" />
</p>

<p align="center">
<a href="https://github.com/mindfold-ai/Trellis">官方仓库</a> •
<a href="./LICENSE">AGPL-3.0 License</a> •
由 <a href="https://github.com/mindfold-ai">Mindfold</a> 构建
</p>
