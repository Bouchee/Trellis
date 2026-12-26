# Development Workflow

<!-- Trellis upstream v0.6.17 (833a5846), packages/cli/src/templates/trellis/workflow.md.
     Rust adaptation for Claude Code, Codex, Factory Droid, Pi and Antigravity. -->

## Core Principles

1. Plan before coding.
2. Use the current project specifications from the context, skills or files.
3. Record research, decisions and lessons in the project.
4. Work on one task at a time.
5. Review the specifications after each task.

## Trellis System

### Developer Identity

Use `trellis local-state` to locate the developer identity and session data.
If the developer identity is missing, initialize it once.

```bash
trellis developer init <your-name>
```

### Spec System

`.trellis/spec/` holds coding guidelines organized by package and layer.

- `.trellis/spec/<package>/<layer>/index.md` — entry point with **Pre-Development Checklist** + **Quality Check**. Actual guidelines live in the `.md` files it points to.
- `.trellis/spec/guides/index.md` — cross-package thinking guides.

```bash
trellis context --mode packages   # list packages / layers
```

Update the spec when you discover a new convention, a technical decision or a way to prevent a recurring bug.

### Task System

Each directory under `.trellis/tasks/{MM-DD-name}/` holds a task record in `task.json`.
Keep `prd.md`, optional `design.md`, `implement.md` and research in that directory.
In sub-agent mode, include `implement.jsonl` and `check.jsonl`.

```bash
# Task lifecycle
trellis task create "<title>" --description "<summary>" [--slug <name>] [--parent <dir>]
trellis task start <name> --platform <platform>  # activate a reviewed task
trellis task current --source      # show active task and source
trellis task finish                # clear active task (triggers after_finish hooks)
trellis task archive <name>        # move to archive/{year-month}/
trellis task list [--mine] [--status <s>]
trellis task list-archive

# Context for implementation and review
trellis task add-context <name> <role> <file> <reason>
trellis task list-context <name>
trellis task validate <name>

# Task metadata
trellis task set-branch <name> <branch>
trellis task set-base-branch <name> <branch>    # PR target
trellis task set-scope <name> <scope>

# Hierarchy
trellis task add-subtask <parent> <child>
trellis task remove-subtask <parent> <child>
```

Use `trellis task --help` for the full list of commands.
Use the directory path printed by `trellis task create` for task commands and delegation.
When a session identity is available, creation selects the task for planning.
After review and approval, `trellis task start` selects the task and sets its status to `in_progress`.
Use `trellis task bind <dir>` to resume an existing task in progress.
Use `trellis task finish` to clear the active selection without changing task status.
Archiving completes the task, moves it under `.trellis/tasks/archive/` and clears matching session pointers.

### Workspace System

Record sessions under `.trellis/workspace/<developer>/`.
The workspace index links to the developer's journals.

```bash
trellis session add --title "Title" --commit "hash" --summary "Summary"
```

### Context

Use the host from the session hook for `<platform>`.
If the hook is unavailable, identify the client with `trellis context --help`.
Choose `claude`, `codex`, `droid`, `pi` or `antigravity`.
Antigravity always runs inline. Other hosts can select inline mode in `.trellis/config.yaml`.

```bash
trellis context --mode default
trellis context --mode packages
trellis context --mode phase --platform <platform>
trellis context --mode phase --step <step> --platform <platform>
```

---

## Phase Index

```
Phase 1: Plan    → classify, get task-creation consent, then write planning artifacts
Phase 2: Execute → implement only after task status is in_progress
Phase 3: Finish  → verify, update spec, commit, and wrap up
```

### Request Triage

- For a simple conversation or small task, ask only whether this turn should create a Trellis task.
  If the user declines, skip Trellis for this session.
- For a complex task, ask for permission to create a task and enter planning.
  If the user declines, explain the work, clarify the scope or suggest a smaller split.
  Do not start broad implementation inline.
- Get separate approval before implementation. Reuse consent already given for the current action.

### Planning Artifacts

- `prd.md` — requirements, constraints, and acceptance criteria. Do not put technical design or execution checklists here.
- `design.md` — technical design covering boundaries, contracts, data flow, tradeoffs, compatibility, rollout / rollback shape.
- `implement.md` — execution plan with an ordered checklist, validation commands, review gates, and rollback points.
- `implement.jsonl` / `check.jsonl` — spec and research manifests for sub-agent context. They do not replace `implement.md`.
- Lightweight tasks may be PRD-only. Complex tasks must have `prd.md`, `design.md`, and `implement.md` before `trellis task start`.

### Parent / Child Task Trees

Use a parent task when one request contains several independently verifiable deliverables.
Keep the requirements, task map, cross-child acceptance criteria and final integration review in the parent.
Use one root with direct children. Keep individual steps in the current plan.
Record dependencies in the dependent child's `prd.md` or `implement.md`.
Before adding a child, follow step 1.0. Resolve parent conflicts before writing.
Link an existing task with `trellis task add-subtask <parent> <child>`.
Correct a mistaken link with `trellis task remove-subtask <parent> <child>`.

[workflow-state:no_task]
No active task. Classify the request and get task-creation consent before step 1.0.
For a simple conversation or small task, ask only whether this turn should create a Trellis task.
If the user declines, skip Trellis for this session.
For complex work, ask to create a task and enter planning.
If the user declines, clarify the scope or suggest a smaller split.
Before adding a child, follow step 1.0. Resolve parent conflicts before writing.
[/workflow-state:no_task]

[workflow-state:task_error]
The active task record could not be read. Do not create or activate another task.
Use trellis task current --source and inspect the affected task.json.
Preserve existing fields and artifacts. If the correct status is uncertain, ask before repairing the record.
[/workflow-state:task_error]

### Phase 1: Plan

- 1.0 Create task `[required · once]` after consent
- 1.1 Requirement exploration `[required · repeatable]`
- 1.2 Research `[optional · repeatable]`
- 1.3 Configure context `[required · once]` for sub-agent mode only
- 1.4 Activate task `[required · once]` after review and approval
- 1.5 Completion criteria

[workflow-state:planning]
Load trellis-brainstorm and stay in planning.
A lightweight task can use prd.md alone. For complex tasks, prepare prd.md, design.md and implement.md.
Before adding a child, follow step 1.0. Resolve parent conflicts before writing.
For a child, read the current parent PRD and relevant evidence. Pause affected writes if the source is missing or conflicts.
In step 1.3, curate implement.jsonl and check.jsonl before delegation.
Review the plan and obtain implementation approval before trellis task start in step 1.4.
[/workflow-state:planning]

[workflow-state:planning-inline]
Load trellis-brainstorm and stay in planning.
A lightweight task can use prd.md alone. For complex tasks, prepare prd.md, design.md and implement.md.
Before adding a child, follow step 1.0. Resolve parent conflicts before writing.
For a child, read the current parent PRD and relevant evidence. Pause affected writes if the source is missing or conflicts.
In inline mode, skip step 1.3 and use trellis-before-dev in Phase 2.
Review the plan and obtain implementation approval before trellis task start in step 1.4.
[/workflow-state:planning-inline]

### Phase 2: Execute
- 2.1 Implement `[required · repeatable]`
- 2.2 Quality check `[required · repeatable]`
- 2.3 Rollback `[on demand]`

[workflow-state:in_progress]
Main session only. Dispatch trellis-implement for step 2.1 and trellis-check for step 2.2.
Start every delegation with `Active task: <task-dir>` on its own line.
Sub-agents must carry out their role directly without dispatching other agents.
For a child, check the current parent PRD and evidence. Pause affected writes if the source is unavailable or conflicts.
Before adding a child, follow step 1.0. Resolve parent conflicts before writing.
Review specs with trellis-update-spec in step 3.3. Get commit approval in step 3.4 before wrapping up in step 3.5.
[/workflow-state:in_progress]

[workflow-state:in_progress-inline]
Run inline. Do not dispatch sub-agents.
Load trellis-before-dev, read the task documents, implement step 2.1 and verify with trellis-check in step 2.2.
For a child, check the current parent PRD and evidence. Pause affected writes if the source is unavailable or conflicts.
Before adding a child, follow step 1.0. Resolve parent conflicts before writing.
Review specs with trellis-update-spec in step 3.3. Get commit approval in step 3.4 before wrapping up in step 3.5.
[/workflow-state:in_progress-inline]

### Phase 3: Finish
- 3.2 Debug retrospective `[on demand]`
- 3.3 Spec update `[required · once]`
- 3.4 Commit changes `[required · once]`
- 3.5 Wrap-up reminder

[workflow-state:completed]
Check for uncommitted task changes. If needed, return to step 3.4 before step 3.5.
For a child, review parent acceptance and remaining gaps separately before archiving.
[/workflow-state:completed]

### Rules

1. Identify the current phase and resume at its first unfinished step.
2. Complete the required steps in order.
3. If implementation reveals a planning problem, revise the plan and get approval for the changed scope.
4. Reuse completed steps when their results still apply.
5. Check whether the task needs a lightweight or complex plan before diagnosing missing artifacts.

### Active Task Routing

When a user request matches one of these intents inside an active task, route first, then load the detailed phase step if needed.

[Claude Code, codex-sub-agent, Droid, Pi]

- Open or changed requirements -> `trellis-brainstorm` (1.1). Ready plan -> review or approval (1.4).
- `in_progress` implementation/check -> dispatch `trellis-implement` / `trellis-check`.
- For repeated debugging use `trellis-break-loop`. For spec updates use `trellis-update-spec`.

[/Claude Code, codex-sub-agent, Droid, Pi]

[codex-inline]

- Open or changed requirements -> `trellis-brainstorm` (1.1). Ready plan -> review or approval (1.4).
- Before editing use `trellis-before-dev`. After editing use `trellis-check`.
- For repeated debugging use `trellis-break-loop`. For spec updates use `trellis-update-spec`.

[/codex-inline]

### Loading Step Detail

Load the next step with the current host. Use this same host when starting the task.

```bash
trellis context --mode phase --step <step> --platform <platform>
```

---

## Phase 1: Plan

Classify the request, get task-creation consent when a task is needed, and produce the planning artifacts required before implementation.

#### 1.0 Create task `[required · once]`

Check `trellis task current --source` and `trellis task list` first.
Resume existing work when it already covers the request. Only create a new task with the user's consent.

Before you create or link a child, read the proposed parent's current PRD, plan and relevant evidence.
Explain the requirement, constraint, evidence and remaining gap before writing.
If evidence is missing, retrieve it. If requirements conflict, pause related writes and ask the user to resolve the conflict.
Reuse existing results. Keep steps in the current plan. Put independently verifiable deliverables directly under the root.
For research, define the question and stopping condition. For a correction, identify the observed failure.

```bash
trellis task create "<task title>" --description "<summary>" --slug <name>
```

Use a slug without the date prefix. For a child, add `--parent <parent-dir>` to this command.
After creating or linking a child, record its path, goal, prerequisites and progress once in the parent's `implement.md`.
Read the latest plan first. Preserve other entries. On resume, repair only missing registrations.
Keep the parent's requirements and design unchanged when registering a child.

The new task starts in `planning`. Save `trellis task start` for step 1.4.
Only start the parent when it has work of its own.

#### 1.1 Requirement exploration `[required · repeatable]`

Use `trellis-brainstorm` to explore the request with the user.
Research open questions first. Ask one unresolved question at a time and offer clear options.
Update `prd.md` with the user's decisions. Record the requirements, constraints and observable acceptance criteria.
For complex tasks, also prepare `design.md` and `implement.md` before implementation.
Keep the wording clear and use project terminology consistently.

Consider a parent task for a request with several independently verifiable deliverables.
Keep the original requirements, the task map and integration criteria in the parent.
Plan each deliverable in a direct child. Record any dependency in the dependent child's documents.
Follow step 1.0 before creating or linking a child.
Start the task that owns the next deliverable.

If requirements change, return to step 1.1 and revise the affected artifacts.

#### 1.2 Research `[optional · repeatable]`

Research open questions during requirement exploration. Check project files and available references before asking the user.

[Claude Code, codex-sub-agent, Droid, Pi]

Spawn the research sub-agent `trellis-research`.
Start with `Active task: <task-dir>` on the first line. Give the agent the research question.
Save the findings to `{TASK_DIR}/research/`.

[/Claude Code, codex-sub-agent, Droid, Pi]

[codex-inline]

Do the research in the main session and record the findings in `{TASK_DIR}/research/`.

[/codex-inline]

Use one file per question, such as `research/auth-library-comparison.md`.
Include relevant examples, API references, version constraints and project spec paths.
Save findings before returning to requirement exploration.

#### 1.3 Configure context `[required · once]`

[Claude Code, codex-sub-agent, Droid, Pi]

Prepare `{TASK_DIR}/implement.jsonl` and `{TASK_DIR}/check.jsonl` for the Phase 2 sub-agents.
Create missing manifests with `trellis task add-context`. Each needs real entries.

Use one JSON object per line, such as `{"file": "<path>", "reason": "<why>"}`.
Resolve paths from the project root.
Keep the implementation plan in `implement.md`. Use the manifests only for context.

- Include relevant spec indexes, guidelines and research in `implement.jsonl`.
- Include quality checks, review rules and relevant research in `check.jsonl`.
- Exclude source code and files that the agent will edit. Read those files directly during the task.

Find the relevant spec layers. Set `TASK_DIR` to the task path printed in step 1.0.
Edit the manifests directly or add each entry with the CLI.

```bash
trellis context --mode packages
trellis task add-context "$TASK_DIR" implement "<path>" "<reason>"
trellis task add-context "$TASK_DIR" check "<path>" "<reason>"
trellis task validate "$TASK_DIR"
```

Remove any old `_example` rows before validation. Verify both manifests before starting the task.
Skip this step only when both manifests already contain the required entries.

[/Claude Code, codex-sub-agent, Droid, Pi]

[codex-inline]

Skip this step. Context is loaded directly by the `trellis-before-dev` skill in Phase 2.

[/codex-inline]

#### 1.4 Activate task `[required · once]`

Review the current goal, scope, artifacts, risks and acceptance criteria with the user.
Use `prd.md` for a lightweight task. For a complex task, also review `design.md` and `implement.md`.
In sub-agent mode, verify both curated manifests from step 1.3.
Resolve open decisions and get explicit implementation approval for the reviewed plan.
Only then activate the task with the current platform.

```bash
trellis task start <task-dir> --platform <platform>
```

Check that the task is `in_progress` before implementation.
If the CLI reports a missing session identity, follow its instructions and retry.

#### 1.5 Completion criteria

| Condition | Required |
|------|:---:|
| `prd.md` exists | ✅ |
| User confirms task should enter implementation | ✅ |
| `trellis task start` has been run (status = in_progress) | ✅ |
| `research/` has artifacts (complex tasks) | recommended |
| `design.md` exists (complex tasks) | ✅ |
| `implement.md` exists (complex tasks) | ✅ |

[Claude Code, codex-sub-agent, Droid, Pi]

Both `implement.jsonl` and `check.jsonl` must contain at least one real curated entry.

[/Claude Code, codex-sub-agent, Droid, Pi]

---

## Phase 2: Execute

Turn reviewed planning artifacts into code that passes quality checks.

#### 2.1 Implement `[required · repeatable]`

For a child, read the current parent PRD and relevant evidence before changing files.
If the source is unavailable or conflicts with the task, pause related writes until resolved.

[Claude Code, codex-sub-agent, Droid, Pi]

Spawn the implement sub-agent `trellis-implement` to implement the reviewed task, run lint and check types.
Start with `Active task: <task-dir>` on its own line. Tell the agent to implement directly without dispatching further agents.
Check the context header against the delegated directory. If the context is missing, use the assigned role and directory.
Codex can send a fallback reminder without injecting task text. Never substitute the main session's task.

```bash
trellis context --mode agent --role implement --platform <platform> --task <task-dir> --json
```

Check `omitted` when the response is incomplete. Retrieve only missing safe text.
Read the curated references, `prd.md`, then `design.md` and `implement.md` when present.

[/Claude Code, codex-sub-agent, Droid, Pi]

[codex-inline]

1. Load the `trellis-before-dev` skill to read project guidelines
2. Read `{TASK_DIR}/prd.md`, then `design.md` if present, then `implement.md` if present
3. Consult materials under `{TASK_DIR}/research/`
4. Implement the code per reviewed artifacts
5. Run project lint and type-check

[/codex-inline]

#### 2.2 Quality check `[required · repeatable]`

For a child, read the current parent PRD and relevant evidence before changing files.
If the source is unavailable or conflicts with the task, pause related writes until resolved.

[Claude Code, codex-sub-agent, Droid, Pi]

Spawn the check sub-agent `trellis-check`.
Start with `Active task: <task-dir>` on its own line. Tell the agent to review directly without dispatching further agents.
Use the delegated task directory. If the context is missing, load it with the check role.

```bash
trellis context --mode agent --role check --platform <platform> --task <task-dir> --json
```

Review changes against specifications and task artifacts. Fix in-scope issues and verify each correction.

[/Claude Code, codex-sub-agent, Droid, Pi]

[codex-inline]

Load `trellis-check`. Check spec compliance, lint, types and tests.
For changes across layers, also check their consistency.
Fix issues within the approved scope and repeat the relevant checks.

[/codex-inline]

Before step 3.4, check the full task scope. List affected packages with `trellis context --mode packages`.
Follow the quality checks in each relevant spec index.
For a child, record the local results and any remaining gaps in the parent's acceptance criteria.

#### 2.3 Rollback `[on demand]`

- For a requirements defect, correct `prd.md` and review the changes before repeating step 2.1.
- For an implementation defect, correct or revert your affected changes and repeat step 2.1. Preserve unrelated work.
- If more research is needed, follow step 1.2 and record the findings in `research/`.

---

## Phase 3: Finish

Verify the work, capture lessons and record the outcome.

#### 3.2 Debug retrospective `[on demand]`

If a problem required repeated fixes, use `trellis-break-loop`.
Identify the root cause and explain why earlier fixes failed.
Propose a way to prevent the same issue.

#### 3.3 Spec update `[required · once]`

Use `trellis-update-spec` to review new conventions, pitfalls and technical decisions.
Update the relevant documents under `.trellis/spec/`.
If no change is needed, explain the decision and continue to step 3.4.

#### 3.4 Commit changes `[required · once]`

Review the decision from step 3.3 before staging changes.
If the task uncovered a missing spec change, return to step 3.3 first.
Keep code commits separate from later archive and journal commits.

1. Inspect every dirty path with `git status --porcelain`. If the working tree is clean, continue to step 3.5.
2. Check `git log --oneline -5` for the project's commit style and language.
3. Separate changes made for this task from unrecognized changes. Exclude unrecognized files unless the user explicitly includes them.
4. Group related changes into coherent commits. List the proposed message and files for each commit.
5. Show the whole plan and excluded files together. Request one confirmation for the batch.
6. After approval, stage the agreed files with `git add -- <files>` and use `git commit -m "<message>"` for each group.
7. If the user rejects the plan, stop. If they choose manual commits, wait for confirmation before step 3.5.

If the user requests an edited message, confirm the revised wording before committing.
Do not amend commits or push to a remote in this step.

#### 3.5 Wrap-up reminder

Review the evidence before closing a child.
Report which parent requirements the result supports, which remain open and what to do next.
Local success or a fully archived task tree alone cannot establish overall acceptance.
Archive children before their parent. Use `trellis task list-context <parent>` to find archived evidence.

Remind the user how to archive the task and record the session.
Use `/trellis:finish-work` in Claude Code. Use the `trellis-finish-work` skill on the other clients.

---

## Customizing the workflow

Edit `.trellis/workflow.md` to change the local steps or status reminders.
Keep each required step reachable from the matching workflow-state block.
Keep separate planning and execution reminders for inline and sub-agent modes.
Use `trellis context --mode phase --step <step> --platform <platform>` to review the rendered step.
Start a new session after changing the workflow.

Configure task lifecycle commands in `.trellis/config.yaml` under `hooks`.
The supported events are `after_create`, `after_start`, `after_finish` and `after_archive`.
Use `after_archive` for completion notifications. Finishing only clears the session's task selection.
