<p align="center">
<picture>
<source srcset="assets/trellis.png" media="(prefers-color-scheme: dark)">
<source srcset="assets/trellis.png" media="(prefers-color-scheme: light)">
<img src="assets/trellis.png" alt="Trellis Logo" width="500" style="image-rendering: -webkit-optimize-contrast; image-rendering: crisp-edges;">
</picture>
</p>

<p align="center">
<strong>An out-of-the-box engineering framework for AI coding.</strong><br/>
<sub>Trellis stores project specs, task plans, and session records in the repository so they can be reused on later tasks and sessions.</sub>
</p>

<p align="center">
<a href="./README_CN.md">简体中文</a> •
<a href="https://docs.trytrellis.app/">Upstream Docs</a> •
<a href="#quick-start">Quick Start</a> •
<a href="https://docs.trytrellis.app/advanced/multi-platform">Supported Platforms</a> •
<a href="https://docs.trytrellis.app/start/real-world-scenarios">Use Cases</a>
</p>

## What's in this fork

- **Poteto planning.** Ask for `prototype` to compare feasible approaches in isolated directories. Ask for `feature` to plan data, interfaces, and parallel work for a complex change. A workflow with selection rules can also choose either method. Trellis records the selection in the task plan and restores it on resume. [Playbooks](packages/cli/src/templates/common/bundled-skills/trellis-poteto-mode/SKILL.md)
- **Resume an existing task.** Give Trellis the task ID in a new session. For an `in_progress` task, `task.py bind` attaches it to the session without replaying `after_start` hooks. [Resume behavior](packages/cli/src/templates/common/commands/continue.md)
- **Keep reviewed plans focused.** A status reply keeps the existing PRD and review. A scoped revision updates only affected clauses and references. Material changes require fresh approval. Ask Trellis to consolidate several rounds of planning to remove obsolete drafts and keep valid exceptions, evidence, and open decisions. [Planning rules](packages/cli/src/templates/common/skills/brainstorm.md)

## Quick Start

Use Node.js 18.17 or later, Python 3.9 or later, and the repository’s pinned pnpm 10.32.1.

```bash
git clone https://github.com/Bouchee/Trellis.git
cd Trellis
git submodule update --init marketplace
pnpm install --frozen-lockfile
pnpm build
TRELLIS_FORK="$(pwd -P)"
```

In the same shell, switch to your project directory. For a new project, select the hosts you use. This example selects Codex, Pi, and Factory Droid.

```bash
node "$TRELLIS_FORK/packages/cli/bin/trellis.js" init --codex --pi --droid -u your-name
```

For a project already using Trellis, preview changes with `node "$TRELLIS_FORK/packages/cli/bin/trellis.js" update --dry-run`. Review the preview, then run the same command without `--dry-run`.

## Why Trellis?

| Capability | What it changes |
| --- | --- |
| **Project specs** | Store project conventions in `.trellis/spec/` and provide relevant context for each task. |
| **Task-centered workflow** | Keep PRDs, implementation context, review context, and task status in `.trellis/tasks/` so AI work stays structured. |
| **Project memory** | Journals in `.trellis/workspace/` preserve what happened last time, so each new session starts with real context. |
| **Team-shared standards** | Specs live in the repo, so one person's hard-won workflow or rule can benefit the whole team. |
| **Multi-platform setup** | Bring the same Trellis structure to 22 AI coding platforms instead of rebuilding your workflow per tool. |

## Workflow

1. **Plan.** Use `trellis-brainstorm` to clarify requirements and write `prd.md`. Complex tasks also need a design and implementation plan. Approve the reviewed plan explicitly before implementation.
2. **Execute.** Implement and verify the approved plan. Follow the active workflow for inline work or sub-agent dispatch. In dispatch mode, provide context through `implement.jsonl` and `check.jsonl`.
3. **Finish.** Update any affected project specs and commit the task changes after verification. Use your host's finish-work entry to archive the completed task and record the session. To resume unfinished work, give Trellis the task ID in the new session.

[Workflow template](packages/cli/src/templates/trellis/workflow.md) · [Finish-work steps](packages/cli/src/templates/common/commands/finish-work.md)

## Resources

| Need                            | Link                                                                           |
| ------------------------------- | ------------------------------------------------------------------------------ |
| Install upstream Trellis        | [Upstream Quick Start](https://docs.trytrellis.app/start/install-and-first-task) |
| Understand platform differences | [Supported Platforms](https://docs.trytrellis.app/advanced/multi-platform)     |
| See the workflow in practice    | [Real-World Scenarios](https://docs.trytrellis.app/start/real-world-scenarios) |
| Start from spec templates       | [Spec Templates](https://docs.trytrellis.app/templates/specs-index)            |
| Track upstream releases         | [Changelog](https://docs.trytrellis.app/changelog)                             |

## FAQ

<details>
<summary><strong>How is Trellis different from <code>CLAUDE.md</code>, <code>AGENTS.md</code>, or <code>.cursorrules</code>?</strong></summary>

Those files are useful entry points, but they tend to become monolithic. Trellis adds scoped specs, task PRDs, workflow gates, workspace memory, and platform-aware generated files around them.

</details>

<details>
<summary><strong>Is Trellis only for Claude Code?</strong></summary>

No. Trellis is a project layer that works across multiple coding agents and IDEs.

</details>

<details>
<summary><strong>Is Trellis for solo developers or teams?</strong></summary>

Both. Solo developers use it for memory and repeatable workflow. Teams get the larger benefit: shared standards, task boundaries, reviewable context, and platform portability.

</details>

<details>
<summary><strong>Do I have to write every spec file manually?</strong></summary>

No. Many teams start by letting AI draft specs from existing code and then tighten the important parts by hand. Trellis works best when you keep the high-signal rules explicit and versioned.

</details>

<details>
<summary><strong>Can teams use this without constant conflicts?</strong></summary>

Yes. Personal workspace journals stay separate per developer, while shared specs and tasks stay in the repo where they can be reviewed and improved like any other project artifact.

</details>

<details>
<summary><strong>Can I temporarily compare a project with and without Trellis?</strong></summary>

Yes. `trellis ablate` temporarily removes all supported project-owned Trellis
surfaces after creating a verified recovery transaction outside the project.
Start a fresh agent session for the comparison, then run `trellis restore` to
recover the exact prior state. Use `--dry-run` to preview either operation.
The private recovery transaction includes exact `.trellis` task, spec, and
workspace bytes, which may contain user-authored sensitive text, and is kept
until restore verifies successfully.

This is different from `trellis uninstall` (permanent removal) and
`TRELLIS_HOOKS=0` (hooks only). Ablation does not launch agents, manage
worktrees, hide Git changes, or remove the global CLI, channel logs, or host
transcripts. If a managed path changes while ablated, restore refuses all
writes until the conflict is resolved.

</details>

## Upstream Community

- [Official Docs](https://docs.trytrellis.app/)
- [GitHub Issues](https://github.com/mindfold-ai/Trellis/issues)
- [Discord](https://discord.com/invite/tWcCZ3aRHc)
- [Tech Blog](https://docs.trytrellis.app/blog)

<p align="center">
<a href="https://github.com/mindfold-ai/Trellis">Official Repository</a> •
<a href="./LICENSE">AGPL-3.0 License</a> •
Built by <a href="https://github.com/mindfold-ai">Mindfold</a>
</p>
