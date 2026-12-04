# Prototype Playbook

Use this playbook in Phase 1 (step 1.2) when `prototype` was selected and the task has at least two viable implementation approaches with a real design trade-off.

## 1. Frame One Decision

1. State the single concrete technical decision to resolve and name the candidate approaches.
2. If existing evidence resolves the choice, record it and return to planning. Use `playbooks/feature.md` only if separately selected.

## 2. Executor Permission Boundary

The **main session** creates and runs the prototype. Keep production source files untouched during Phase 1.
Use `trellis-research` only for read-only investigation and notes in `{TASK_DIR}/research/`. Never delegate prototype creation or execution to it.

Create a fresh directory for each run, including retries. Replace `event-rollup` with the task slug (letters, digits, and hyphens):

```sh
node -p "require('node:fs').mkdtempSync(require('node:path').join(process.platform === 'win32' ? require('node:os').tmpdir() : '/tmp', 'trellis-proto-event-rollup-'))"
```

Use the printed path for every candidate in this comparison. The random suffix keeps concurrent runs of the same task separate.

## 3. Run A Controlled Comparison

1. Build the smallest harness that exercises the decision inside the new directory.
2. Run every candidate approach on the same representative inputs (or through one toggleable harness).
3. Capture real outputs, timings, error behavior, or other observable facts.

## 4. Record The Report

Write `{TASK_DIR}/research/<topic>-prototype.md` containing:

- The decision statement and candidate approaches
- A comparison table with observed evidence (outputs, timings, edge cases)
- Trade-offs and the recommended approach
- The absolute path printed for this run, marked as temporary

## 5. Return To Trellis Planning

1. Link the report and record the chosen approach in the task plan. Keep the `prototype` header unless the task also selected `feature`; in that case use `prototype -> feature`.
2. Complete Phase 1.4 approval before starting implementation.
3. Never copy throwaway prototype code directly into production source; re-implement cleanly to project standards in Phase 2.
