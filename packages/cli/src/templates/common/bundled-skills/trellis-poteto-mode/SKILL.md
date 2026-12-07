---
name: trellis-poteto-mode
description: "Run a prototype comparison or plan a complex feature when requested by the user, selected by a routing rule in the active project workflow, or restored from the task’s Execution method header. Ordinary tasks follow the current workflow."
---

# Trellis Poteto Mode

Follow an explicit user request first. Otherwise use the playbooks selected by the active project workflow or recorded in the task's standalone `Execution method:` header. Ignore examples in prose, quotes, and code blocks. A workflow without a selection rule (such as `native`) requires a user request or an existing task header. Task complexity alone does not activate this skill.

## Role Separation

Trellis owns the task lifecycle, phase approvals, context injection, sub-agent dispatch, and git commits. `trellis-poteto-mode` supplies only two execution playbooks (`prototype` and `feature`) plus this task's `{TASK_DIR}/validation.md` evidence rule.

This skill works standalone on the Trellis `native` workflow with zero dependency on external workflow templates. Do not assume `native` includes defect-reproduction, shared-contract, or rollback-premise rules. If the project installs an external workflow (such as `pstack-ste`), follow `.trellis/workflow.md` for those rules and do not duplicate them here.

## Playbook Routing

| Situation | Action |
| --- | --- |
| At least two viable implementation approaches with a real design trade-off | Read `playbooks/prototype.md` (Phase 1 / 1.2; the main session creates a fresh temporary directory for each run) |
| Complex feature entering design and implementation needing explicit data shapes and parallelism boundaries | Read `playbooks/feature.md` (Phase 1 design + Phase 2 implement and check) |
| Defect reproduction, shared-contract verification, or rollback premise checks | Follow the project's active `.trellis/workflow.md` |

Select each playbook independently. Load only a selected playbook that applies to the current step. A `prototype` selection ends after the comparison; Phase 2 follows the normal workflow.

## Persistence And Cross-Session Continuity

1. Record the selection in a standalone header line at the top of `design.md` or `implement.md` (or `prd.md` for lightweight tasks):
   ```text
   Execution method: trellis-poteto-mode (<playbook>)
   ```
   Use `prototype`, `feature`, or `prototype -> feature` for `<playbook>`, and link any prototype report under `{TASK_DIR}/research/`.
2. When the user changes a selection, record their preference in the plan, update or remove the header, and remove obsolete playbook entries from the context manifests. Keep any useful research report.
3. In Phase 1 step 1.3, add the installed feature playbook to `implement.jsonl` and `check.jsonl` only if `feature` was selected. Use the project path, such as `.agents/skills/trellis-poteto-mode/playbooks/feature.md` or `.factory/skills/trellis-poteto-mode/playbooks/feature.md`.
   Include any prototype report relevant to implementation in both manifests, even when the task used only `prototype`.
   ```bash
   python3 ./.trellis/scripts/task.py add-context <task-dir> implement <path> "<reason>"
   python3 ./.trellis/scripts/task.py add-context <task-dir> check <path> "<reason>"
   ```

## Dispatch And Inline Protocol

- **Sub-agent mode:** Reuse `trellis-implement` and `trellis-check`. Keep line 1 of the dispatch prompt as `Active task: <task-path>`, then state the opted-in playbook, owned file scope, core constraints, and real verification entry point.
- **Inline mode:** Follow the same playbook rules, owned scope, and verification entry point directly in the main session.
- **Validation evidence (required in both modes):** Record the verification commands, raw output excerpts, and pass/fail verdicts in `{TASK_DIR}/validation.md`, even when the project uses the Trellis `native` workflow.
