# Continue Current Task

Resume work on the current task — pick up at the right phase/step in `.trellis/workflow.md`.

---

## Step 1: Load Current Context

```bash
{{PYTHON_CMD}} ./.trellis/scripts/get_context.py
```

Confirms: current task, git state, recent commits.

If Step 1 shows no active task in this session and the user supplied a task ID, slug, or path:

1. Resolve the task directory and inspect `<task-dir>/task.json` (run `{{PYTHON_CMD}} ./.trellis/scripts/task.py list --json` or read `<task-dir>/task.json`).
2. **Only when `status` is `in_progress`**: bind the task to this session and verify:
   ```bash
   {{PYTHON_CMD}} ./.trellis/scripts/task.py bind <task-dir>
   {{PYTHON_CMD}} ./.trellis/scripts/task.py current
   ```
3. **When `status` is `planning`**: do **NOT** run `task.py start` (it prematurely flips `status` to `in_progress` and bypasses 1.4 review). Inspect its artifacts directly and route to **1.1** / **1.3** / **1.4** below.

## Step 2: Load the Phase Index

```bash
{{PYTHON_CMD}} ./.trellis/scripts/get_context.py --mode phase
```

Shows the Phase Index (Plan / Execute / Finish) with routing + skill mapping.

## Step 3: Decide Where You Are

`get_context.py` shows the active task's `status` field. Route by `status` + artifact presence. This command replaces the user needing to remember the Trellis flow; it does not itself approve implementation.

- `status=planning` + no `prd.md` → **1.1** (load `trellis-brainstorm`)
- `status=planning` + `prd.md` only → decide whether the task is lightweight or complex. Lightweight can move to **1.4** review; complex returns to **1.1** to add `design.md` + `implement.md`.
- `status=planning` + complex artifacts complete + sub-agent jsonl not curated (empty, or only a legacy `_example` placeholder row) → **1.3**
- `status=planning` + required artifacts complete + required jsonl curated or inline mode → **1.4** (ask for start review; only run `task.py start` after user confirms)
- `status=in_progress` + implementation not started → **2.1**
- `status=in_progress` + implementation done, not yet checked → **2.2**
- `status=in_progress` + check passed → **3.3** (spec update) → **3.4** (commit)
- `status=completed` (rare; usually archived immediately) → archive flow

Phase rules (full detail in `.trellis/workflow.md`):

1. Run steps **in order** within a phase — `[required]` steps must not be skipped
2. `[once]` steps are already done if the required output exists. `prd.md` alone can be enough only for lightweight tasks; complex tasks also need `design.md` and `implement.md`.
3. You may go back to an earlier phase if discoveries require it

## Step 4: Load the Specific Step

Once you know which step to resume at:

```bash
{{PYTHON_CMD}} ./.trellis/scripts/get_context.py --mode phase --step <X.X> --platform {{CLI_FLAG}}
```

Read the header of `design.md` or `implement.md` (use `prd.md` for a lightweight task).
Look for a standalone header line of the form `Execution method: trellis-poteto-mode (<playbook>)`.
Accept `prototype`, `feature`, or `prototype -> feature`. Ignore examples in prose, quotes, and code blocks.
Honor the user's latest selection, including a request to skip a playbook. Record that preference in the plan and update the header and any obsolete playbook entries in the context manifests.
Load only a selected playbook that applies to this step. With `prototype` alone, resume normal implementation after the comparison. Carry applicable constraints into sub-agent prompts. When no playbook applies, follow the active workflow.

Follow the loaded instructions. After each `[required]` step completes, move to the next.

---

## Reference

Full workflow and detailed phase steps live in `.trellis/workflow.md`. This command is only an entry point — the canonical guidance is there.
