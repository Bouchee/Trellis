# Feature Playbook

Use this playbook during Phase 1 design and Phase 2 implement/check when the task selected `feature` or `prototype -> feature`.

## 1. Define Data Shapes First (`design.md`)

1. Trace every affected subsystem, caller, and persistence boundary before designing edits.
2. Write the core data shapes or state model into `design.md`.
3. Prefer explicit state machines, table-driven logic, or clear types over scattered conditionals.
4. Record `Execution method: trellis-poteto-mode (feature)` (or `prototype -> feature`) at the top of `design.md` or `implement.md`, linking any `{TASK_DIR}/research/` prototype report.

## 2. Throughput Checkpoint (`implement.md`)

Write all four headings below into `implement.md`. Keep every heading; write `n/a: <reason>` when an item does not apply.

1. **Blocking first steps:** Prerequisites or shared interfaces that must land before parallel work starts.
2. **Independent workstreams:** Work units with non-overlapping files, modules, or layers that can run safely in parallel.
3. **Shared mutable state:** Split write targets first; serialize explicitly only where an invariant requires it.
4. **Smallest safe decomposition:** State the smallest safe split, or explain why a single executor is safest.

## 3. Context Registration (Step 1.3)

Register the project's existing copy of this playbook (for example `.agents/skills/trellis-poteto-mode/playbooks/feature.md` or `.claude/skills/trellis-poteto-mode/playbooks/feature.md`) and any prototype report in `{TASK_DIR}/research/` into both `implement.jsonl` and `check.jsonl` via `trellis task add-context`.

## 4. Implement, Check, And Record Evidence (Phase 2)

- **Sub-agent dispatch:**
  - Start every `trellis-implement` and `trellis-check` prompt with `Active task: <task-path>`.
  - Give `trellis-implement` the owned file scope, core data shapes from `design.md`, and the real verification entry point.
  - Have `trellis-check` re-verify through the same entry point, inspect spec compliance, and confirm no out-of-scope edits occurred.
- **Inline mode:** Follow the same owned scope, data shapes, and verification entry point directly in the main session.
- **Validation record (required even under `native` workflow):** Write the verification commands, raw output excerpts, and pass/fail verdicts to `{TASK_DIR}/validation.md`.

## 5. Prohibitions

- Do not require `arena` tooling or pin specific model names.
- Do not make incremental or speculative commits during implementation.
- Never run `git commit`, `git rebase`, `git push`, or open pull requests inside sub-agents; commits happen only in main-session Phase 3.4.
