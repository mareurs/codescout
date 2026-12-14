---
kind: entry
status: open
title: 'A-57: tools/list cut: parameters with no call in 36 days, call_graph, the library scope and the box half of memory'
created: 2026-12-13
entry_kind: audit
log:
- '2026-12-13 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
status_since: 2026-12-13
---

**Date:** 2026-12-14

**Artifact:** `tools/list`: the schemas and descriptions of `edit_file`, `memory`, `symbols`, `references`, `search_by_description`, `workspace`, `run_command`, `tree`, `call_graph`; the prompt text and hints that name what is removed.

**Symptom:** none observed. The surface is 24,322 chars (`python3 scripts/probe_tool_surface.py`), 37 under `TOOL_SURFACE_CHAR_BUDGET`. Every cut is a deletion and carries the H12 burden: prove nothing regressed.

**Gap:** `usage.db`, 2026-11-08 to 2026-12-13, benchmark clients (`probe`, `timing`, `t4-measure`, `mcptools`) excluded: 13 parameters have 0 calls (`tree.offset`, `run_command.interactive`, `memory.{kind,fields,new_title,project_id}`, `search_by_description.{offset,scope,include_memories,archived,project_id}`, `workspace.{name,language}`, 1,368 chars). `edit_file.frontmatter` has 11 calls of 18,308 and none since 2026-12-03; 4 of the 11 were refused by the librarian guard. `scope` has 12 calls on 3 tools and `workspace` actions `libraries` and `register_library` have 0. `memory` takes `box` in 20 of 819 calls; `codescout box` is the one method for boxes (19,863 door calls). `call_graph` has 24 calls in 10 sessions, 5 in the last 14 days.

**Move:** Remove from the schema, in this order, one commit each: (1) `edit_file.frontmatter`; (2) the box half of `memory` (`box`, `kind`, `fields`, `new_title`, `status`, `project_id`, actions `now` and `close`); (3) the zero-call parameters above; (4) the library surface: `scope` on `symbols`, `references`, `search_by_description`, and the `libraries` and `register_library` actions (the library code stays; a leftover argument is accepted and a line says it changes nothing, as `read_only` is); (5) the `call_graph` tool, with the four `references` messages that name it rewritten to `grep` and the text-scan check. A call that carries a removed key gets a `RecoverableError` or a note that names the replacing call (`box edit`, `doc update`, `old_string`). Kept on purpose: `edit_code.at_line`, `symbol_at`, the `workspace` parameter (in 55% of calls, origin not verified).

**Outcome (2026-12-14, built; the 14-day prediction is not yet observed):** Steps 1, 2, 4 and 5 shipped as written; step 3 shrank to `run_command.interactive`. `tree` stayed by the operator's ruling. Of the 13 zero-call parameters, 12 stay: a parameter with no call can still be taught by a hint, a guide or a prompt, and removing it leaves the text lying. `project_id` is taught by the workspace onboarding prompt, the memory templates and the project status block; `archived` by the `search_by_description` hint; `include_memories` by the `context-miner` guide; `offset` by the `next_offset` pagination contract. `tools/list`: 24,322 to 20,495 chars (14 tools), budget 24,359 to 21,000. Commits on branch `tools-surface-cut`: `ff34ac6fd`, `17196096f`, `88ad0935e`, `6120089e6`, `3bb26bb70`. The librarian guard did not refuse the frontmatter edits it was credited with: the 4 refusals were 2026-11-20..24 and the guard was relaxed after. Companion text in `claude-plugins` named `call_graph` in the reconnaissance skill, `cs_rules.md`, `.codescout/system-prompt.md`, the hook matchers and the pika skill; commits `9900773a`, `3957f5ff` and `b645daa3` (local, not pushed) removed it. Two places keep the name on purpose or by decision: the observed-name list of `observation-contract.mjs` (it validates events recorded before the removal, so `call_graph` is matched by call form in `RETIRED_TOOL_NAMES`, `171c66b20`) and the `codescout-display` card. After the restart of 2026-12-14 the live surface was checked call by call: `scope` and `interactive` answer "not applied", `edit_file(frontmatter=…)` is refused with a pointer. That check found two leftovers, both fixed on `experiments` (`bba362401`, 2,326 lines deleted): the call-edge cache had no writer left but 11 write-tool sites still invalidated it on every write, and `memory` said "not applied" about the box keys it still read.

**Prediction:** After the change, over the first 14 days of use: (a) `tools/list` falls by at least 3,000 chars; (b) the error rate of each touched tool stays within +1.5 points of its 14-day baseline (2026-11-30 to 2026-12-13): `edit_file` 2.84%, `memory` 2.93%, `symbols` 0.40%, `references` 2.73%, `workspace` 1.88%, `run_command` 0.13%, `search_by_description` 0.00%, `tree` 5.00%; (c) fewer than 1 call in 500 of a tool carries a removed key; (d) no session calls `grep` right after a `references` refusal that named `call_graph`. A tool that breaks (b) or (c) has that one parameter restored.

**Eval status:** absent. This is the A-arm of A-55 stage 2: inspection plus `usage.db` before and after. `usage.db` sees MCP calls only and keeps 30 days, so every count is a floor, and a low count may mean "not discovered" (trap 3 of the surface probe).

**Confidence:** medium. The window is 36 days, one maintainer's habits dominate it, and the 14-day rates move with the tasks that ran.
