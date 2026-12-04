---
name: trellis-poteto-mode
description: "Explicit opt-in only. Load only when the user explicitly requests trellis-poteto-mode (or poteto-mode), or when the active task declares `Execution method: trellis-poteto-mode (<playbook>)` in a standalone header at the top of its planning document. Never auto-trigger on ordinary tasks."
---

# Trellis Poteto Mode

**Strict opt-in gate:** Do not trigger or load this skill on ordinary tasks. Use it only when the user explicitly requests `trellis-poteto-mode` (or `poteto-mode`), or when a standalone header at the top of the active task's planning document selects this skill as described under Persistence And Cross-Session Continuity. Ignore examples in prose, quotes, and code blocks.

## Role Separation

Trellis owns the task lifecycle, phase approvals, context injection, sub-agent dispatch, and git commits. `trellis-poteto-mode` supplies only two opted-in execution playbooks (`prototype` and `feature`) plus this task's `{TASK_DIR}/validation.md` evidence rule.

This skill works standalone on the Trellis `native` workflow with zero dependency on external workflow templates. Do not assume `native` includes defect-reproduction, shared-contract, or rollback-premise rules. If the project installs an external workflow (such as `pstack-ste`), follow `.trellis/workflow.md` for those rules and do not duplicate them here.

## Playbook Routing

| Situation | Action |
| --- | --- |
| At least two viable implementation approaches with a real design trade-off | Read `playbooks/prototype.md` (Phase 1 / 1.2; the main session creates a fresh temporary directory for each run) |
| Complex feature entering design and implementation needing explicit data shapes and parallelism boundaries | Read `playbooks/feature.md` (Phase 1 design + Phase 2 implement and check) |
| Defect reproduction, shared-contract verification, or rollback premise checks | Follow the project's active `.trellis/workflow.md` |

Load only the playbook needed for the current phase.

## Persistence And Cross-Session Continuity

1. When opted in, write a header line at the top of `design.md` or `implement.md` (or `prd.md` for lightweight tasks):
   ```text
   Execution method: trellis-poteto-mode (<playbook>)
   ```
   Use `prototype`, `feature`, or `prototype -> feature` for `<playbook>`, and link any prototype report under `{TASK_DIR}/research/`.
2. Do not add custom fields to `task.json`.
3. In Phase 1 step 1.3, register the project's existing playbook file path (for example `.agents/skills/trellis-poteto-mode/playbooks/feature.md` or `.factory/skills/trellis-poteto-mode/playbooks/feature.md`, whichever exists in the project) and any `{TASK_DIR}/research/` prototype report in `implement.jsonl` and `check.jsonl`:
   ```bash
   python3 ./.trellis/scripts/task.py add-context <task-dir> implement <path> "<reason>"
   python3 ./.trellis/scripts/task.py add-context <task-dir> check <path> "<reason>"
   ```

## Dispatch And Inline Protocol

- **Sub-agent mode:** Reuse `trellis-implement` and `trellis-check`. Keep line 1 of the dispatch prompt as `Active task: <task-path>`, then state the opted-in playbook, owned file scope, core constraints, and real verification entry point.
- **Inline mode:** Follow the same playbook rules, owned scope, and verification entry point directly in the main session.
- **Validation evidence (required in both modes):** Record the verification commands, raw output excerpts, and pass/fail verdicts in `{TASK_DIR}/validation.md`, even when the project uses the Trellis `native` workflow.
