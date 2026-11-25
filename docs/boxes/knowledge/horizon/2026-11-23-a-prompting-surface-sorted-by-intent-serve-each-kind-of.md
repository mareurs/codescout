---
kind: entry
status: open
title: 'A prompting surface sorted by intent: serve each kind of context to an agent at the moment it needs it'
created: 2026-11-23
entry_kind: idea
log:
- '2026-11-23 open created codescout:aac04bfc-277b-441d-9a77-fb82cd05d632'
source: operator request, session of 2026-11-23, after tracing the subagent Read/Write block
status_since: 2026-11-23
when: later
---

**The idea (operator, 2026-11-23):** the text that codescout and its companion plugin hand to an agent is one flat surface today. Sort it into categories, and serve each category by the intent of the agent: exploration, read-write, bug hunt, and so on. The agent can state its own intent, so the server need not guess. The aim is the right context at the right moment, and no more of it.

**What happened (2026-11-23):** see [[2026-11-23-a-subagent-could-not-read-a-file-four-times-in-a-row-then]]. A general-purpose subagent got a 12.2 KB `SubagentStart` payload. Claude Code replaced it with a 2 KB preview that ended inside the memory-name list, so the routing rules after it never arrived. The brief named only `Read` and `Write`. The subagent made six denied native Reads, and then lost its draft because the profile denies `Write`. Source: `~/.claude-stef/projects/-home-marius-work-claude-codescout/0bed4486-6e89-40e4-a3bd-d29d9c5c4294/subagents/agent-a34a924618101b62e.jsonl`.

**What exists (read 2026-11-23):**

- The `SubagentStart` hook of `codescout-companion`. Until 2026-11-23 it pushed the whole system prompt and every memory name. Now it sends a pointer of about 3.4 KB: load the tools, enter the project, pick a tool by intent, read the rest on demand. A test pins that its size does not depend on any user file.
- The server guide `project-activation-bootstrap`, delivered at the first codescout call. A short variant for subagents is specified in [[2026-11-09-subagent-bootstrap-short-variant-design]]. I did not check whether it is built.
- `explore-inject.mjs` rewrites a brief only when the brief names a path in another repository. `pre-task-hint.mjs` gives the dispatcher one hint per session.
- Claude Code cuts a hook payload at about 10 KB. Over 10 days, 536 of 1,959 `SubagentStart` payloads (27%) were replaced by a 2 KB preview.
- Each channel has its own trigger. No shared model says who needs which text, or when.

**What is missing:**

- **A category map.** Which text belongs to which kind of work (orient, find, read, write, run, bug hunt, document), with a byte budget for each category.
- **An intent signal.** How the agent says what it is about to do. Options not tried yet: a field on `workspace(action="activate")`, a line in the brief, or the first codescout call itself. It is not known which of these an agent follows.
- **A delivery rule per channel.** At spawn: small, ordered, never cut. At the first call of a category: the guide for that category. At a denied call: the deny names the call that passes.
- **A measure.** The share of subagents whose first tool call is a denied native call. No baseline exists, and the one incident is n=1.

**Rests on:** [[2026-11-09-subagent-bootstrap-short-variant-design]]. **Would show it wrong:** if, after the flat pointer of 2026-11-23, the share of subagents that start with a denied native call is already near zero, then intent routing adds a mechanism for a problem the pointer solved.

**Scope note:** this ledger covers the box and ledger system, and the prompting surface reaches beyond it. It is filed here on operator request. `codescout box horizon promote <entry> --to BOX` moves it if a better box exists.
