---
kind: entry
status: fixed-verified
title: 'box show: agents write <collection>/<entry> show, show <collection> <entry>, read/get adr <entry>, and the refusal names no corrected call'
closed: 2026-12-18
created: 2026-12-15
entry_kind: friction
friction_kind: other
log:
- '2026-12-15 inbox created codescout:a5e0a5d8-272a-495c-b0fb-f7cdc17533f8'
- '2026-12-17 inbox -> fixing codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
- '2026-12-18 fixing -> fixed-verified codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
session: a5e0a5d8-272a-495c-b0fb-f7cdc17533f8
severity: low
status_since: 2026-12-18
tool: box
---

**What happened (2026-12-15):** In the 547 subagent transcripts of one session (the context-miner on Haiku), 71 of 1,380 `codescout box` commands were refused (5.1%), and 49 runs had at least one refusal. 24 of the 71 say `no collection "<x>" has a readme`, where `<x>` is an entry address or a guessed collection: `box pika/<entry-key> show`, `box tool-usage-patterns/<entry-key> show`, `box miner/miner show <entry>`, `box read adr <entry>`, `box get knowledge/adr <entry>`. Others: `box show miner <entry>` (`miner` fits four collections), `box knowledge/adr <entry>` (the entry read as a verb), `box bugs/<entry> show` (`name an entry to show`).

**What I did:** Nothing in the box tool; the miner retried with `box find` or a second address form, one to three calls each. Counted with a script over `~/.claude-stef/projects/*/<session>/subagents/agent-*.jsonl`, `tool_result` text holding `NOT DONE` or `NOT SHOWN`.

**Fixed 2026-12-17:** branch `fix/friction-wave-2`, commit b3899899b, merged into experiments at d52441f3f. `show <collection> <entry>`, `show <collection>/<entry>` and `<collection>/<entry> show` show the entry and say how the call was read (`root::show_aim`). Not covered: `box miner <entry>` and `box read adr <entry>` (a verb or a collection guessed wrong). Test: `show_reads_the_collection_and_entry_forms_an_agent_writes`. Not yet re-measured with scripts/friction-probe.py.

**Worth keeping:** The right call is one an agent would guess (Iron Law B and F). When `<x>` is not a collection but `<collection>/<entry>` resolves to one collection and one live entry, show it and say in one line what was understood. When it cannot, the refusal should print the one corrected call (`codescout box <box>/<collection> show <entry>`), not only the rule.


## Evidence (auto)

- row 617202 · call:box bug-fix-session-log/show · - · 2026-12-15 10:18:21.592 · exit code 2: no collection "bug-fix-session-log" has a readme under docs/boxes/<box>/; pass the address or the name of an existing collection, as `codescout box` lists them
- row 617201 · call:box bugs/show · - · 2026-12-15 10:18:21.564 · exit code 2: no entry matches "W-63" among the 315 searched (live, terminal and archived); list them with `codescout box bugs list --all`
- row 617197 · call:box bugs/show · - · 2026-12-15 10:18:15.117 · exit code 2: no entry matches "2026-12-08-edit-file-edits-string-and-read-file-end-line-alone-refusals" among the 315 searched (live, terminal and archived); list them with `codescout box bugs list --
- row 617059 · call:box knowledge/adr/show · - · 2026-12-15 10:12:58.788 · exit code 2: no entry matches "2026-11-26-t-41-the-two-il-3-guards-need-no-change-both-are-already-off" among the 39 searched (live, terminal and archived); list them with `codescout box knowledge/adr
- row 617041 · call:box · - · 2026-12-15 10:12:27.099 · exit code 2: no entry matches "codescout/pika/2026-11-08-name-the-predicate-on-il3-refusals-warn-on-a-trimmer-pipe" in runtime/runtime (45 live, terminal and archived entries searched); use `codescout

## Closed

Replayed 2026-12-18 on the installed binary: `codescout box show quality/frictions <entry>` and `codescout box quality/frictions/<entry> show` both print the entry (status, title, path). Neither is refused any more.
