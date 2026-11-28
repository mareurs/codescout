---
id: dd576a520be29aba
kind: bug
status: mitigated
title: 'BUG: the tool-call recorder selects MCP calls only, so every usage question answers over a subset with no marker'
tags:
- cluster/selector-narrower-than-its-population
closed: 2026-11-02
opened: 2026-09-01
owner: marius
severity: medium
unverified: 'RESOLVED 2026-09-01 and the answer was NO — the shell_command_mode eval does not derive its verdict from usage.db, because no such eval arm exists: all ten prompt-engineering scenarios pin shell_command_mode="warn", and usage.db appears once in that harness (claude_code.py:191) as fixture SEED, never as a scoring input. The file''s original urgency framing is withdrawn in ## Summary. STILL UNVERIFIED: (a) the separate claim in memory gotchas:493 that ''Eval data showed Opus performing better with native Bash than with run_command'' has no discoverable eval artifact in either repo — not searched: Langfuse, the headroom repo, or session transcripts, so this is absence-in-my-search rather than absence; (b) no fix is implemented and the write-path fork in ## Fix is undecided; (c) Tier 2''s recorder now lacks a demand argument.'
---

## Summary

`.codescout/usage.db` records **codescout MCP calls only**. Native `Bash` tool calls leave no
row, so every question asked of that database — `/analyze-usage`, a Pika scan, any
`tool_calls` query — silently answers over a subset. The zero it returns for shell-mediated
misuse reads as *"no such misuse"* rather than *"never looked"*. **The urgency framing this file shipped with was WRONG, and is withdrawn here before anyone acted on it.** It read: *"This matters now rather than in general, because `security.shell_command_mode` is a live evaluation arm comparing native `Bash` against `run_command`, and the instrument can see one of the two arms."* Measured 2026-09-01, resolving this file's own `unverified:` field:

- **No arm varies `shell_command_mode`.** All **ten** scenarios in `prompt-engineering` that mention it pin it to `"warn"` — base, treatment, control and positive-control alike. It is fixed setup, not the variable under test, so that harness does not evaluate the shell path at all.
- **The harness does not score from `usage.db`.** `usage.db` appears exactly once across its `scripts/` and `src/`, at `src/prompt_tdd/adapters/claude_code.py:191`, in a comment about *seeding* it as fixture setup before launch. Scoring runs through per-scenario `check_*.py` checkers over run logs. Nothing reads `tool_calls` for a verdict.

So there is no live eval whose verdict this blindness distorts, and the file's slug — `...cannot-see-the-arm-under-evaluation` — is now inaccurate. It is deliberately **not renamed**: a move re-keys the artifact id and would strand `IC-18`'s member citation and `d061c1ee`'s commit message, which is a worse cost than a stale slug that this paragraph corrects on sight.

**What survives, unchanged and still worth fixing.** The blindness itself is measured and real: `/analyze-usage`, any Pika scan, and `docs/trackers/tool-usage-patterns.md` cannot see shell work routed through native `Bash`, and a zero from any of them reads as *"none"* rather than *"never looked"*. What changes is the deadline, not the defect — this is ordinary technical debt on a measurement surface, not something gating an in-flight decision. Tier 1 below (name the scope at every reader) is accordingly the whole of what is clearly owed; Tier 2's recorder now needs a demand argument it does not currently have.

**Re-verified 2026-09-25 (medium-tier sweep, `experiments` @ `fcd451de`) — partial.** The `Bash` half is
closed by policy: `permissions.deny` lists `Bash`, `Write`, `Edit` in all three profiles, so native shell work
no longer happens here to be missed. The recorder blind spot is still live for the other native tools:
`usage.db` holds 76,292 `tool_calls` rows and **0** with a capitalised (native) tool name (confirmed by the
coordinator; a subagent's own native `Read`/`Grep` calls left it at 0). The only writer is `write_record`
(`src/usage/db.rs:272`); the companion's `PostToolUse` hooks record nothing. No `tool_calls` reader states its
scope: `Report` (`src/mcp_resources/tool_usage.rs:75-84`) has no scope field, the dashboard never says "MCP
calls only" — the one scope note is `.claude/skills/analyze-usage/SKILL.md:387`. Tier 1 (a scope sentence on
every reader) is unbuilt. **Counting trap for whoever re-derives this:** match native names case-SENSITIVELY —
a case-insensitive match catches codescout's own `grep` (10,081 false hits).

## Symptom (Effect)

```
$ sqlite3 .codescout/usage.db \
    "SELECT COUNT(*), SUM(tool_name LIKE '%ash%'), COUNT(DISTINCT tool_name) FROM tool_calls;"
52769|0|26
```

**52,769** recorded calls, **0** matching `%ash%`, **26** distinct tool names — all of them
codescout tools:

```
run_command 19398 | grep 5694 | artifact 5313 | read_file 5213 | symbols 4394
edit_file 3422 | edit_code 2366 | read_markdown 2229 | edit_markdown 1425
create_file 1059 | workspace 713 | librarian 570 | …
```

No error, no warning, no `NULL`. A well-formed answer over a population that excludes an
entire tool.

## Reproduction

```
git rev-parse HEAD                      # 2026-09-01: bb4688fd
sqlite3 .codescout/usage.db "SELECT COUNT(*), SUM(tool_name LIKE '%ash%') FROM tool_calls;"
```

Then issue any native `Bash` call and re-run. The count does not move.

## Environment

Linux, codescout `v0.15.0`, branch `experiments`, MCP over stdio, `~/.claude-sdd` profile.
Six live sessions had this checkout as cwd at the time of measurement, so the corpus is
multi-session.

## Root cause

The recorder is wired at the **MCP server boundary**. `record_call` in `src/usage/db.rs:191`
is reached from the server's own dispatch path (`src/server.rs`), which by construction only
ever sees calls routed through this MCP server. Native `Bash` is a **harness** tool: it never
enters codescout's dispatch, so no code path exists that could record it. The selector is not
a filter someone wrote too narrowly — it is the boundary the recorder is mounted on, which is
why widening it needs a second capture point rather than a predicate change.

*measured 2026-09-01: the `sqlite3` query above, run in this repo — 0 of 52,769 rows and 26
distinct `tool_name` values, none of them a harness tool.* The mechanism itself
(`record_call`'s call site inside the server) is **inferred from the code and the query
result, not observed at runtime** — nothing here traced a `Bash` call to confirm it reaches no
writer.

## Evidence

### The table is not the problem — the mount point is

`tool_calls` already carries everything a recorder would need. The original `CREATE TABLE`
(`src/usage/db.rs:15`) lists seven columns, but later `ALTER TABLE … ADD COLUMN` migrations
add ten more, including `input_json`, `output_json`, `session_id`, `cc_session_id`,
`codescout_sha`, `project_sha`, `friction_target`, `err_family` and `project_root`
(`src/usage/db.rs:59`, insert at `:191`).

**Reading the `CREATE TABLE` alone gives a confidently wrong picture of the schema** — it was
read that way first here, and produced a false "there is nowhere to put the data" conclusion
that survived about ninety seconds. The live table is the create *plus every migration*.

### The hook surface already exists

`codescout-companion/hooks/hooks.json` wires `PostToolUse` alongside `PreToolUse`,
`SessionStart`, `Stop` and `UserPromptSubmit`. So a capture point for harness tools is
available and does not need inventing.

### CLAUDE.md already states the blindness — as a footnote, not as a defect

> *"`usage.db` records only codescout MCP calls … So shell work routed through `Bash` does not
> appear in `/analyze-usage`, `docs/trackers/tool-usage-patterns.md`, or the
> `pika_observations` table."*

The fact was known and recorded. What was not recorded is that it makes an in-flight
comparison unmeasurable on one side.

## Hypotheses tried

1. **Hypothesis:** the schema lacks columns for a shell command, so recording needs a
   migration. **Test:** read `src/usage/db.rs` past the `CREATE TABLE`. **Verdict:** rejected —
   `input_json` and nine other columns arrive via `ALTER TABLE`. **Evidence:** *The table is
   not the problem*.
2. **Hypothesis:** the companion has no `PostToolUse` surface, so a recorder has nowhere to
   mount. **Test:** `grep` the wired hook events in `hooks/hooks.json`. **Verdict:** rejected —
   `PostToolUse` is wired.
3. **Hypothesis:** the omission is a too-narrow predicate in the recorder. **Test:** locate the
   `record_call` call site. **Verdict:** rejected — it is the mount point, not a predicate;
   nothing filters `Bash` out because nothing ever offers it.

## Fix
### Re-verified 2026-09-24 — smaller than filed; narrow it, do not close it

Open-bug sweep (`deep-agent-workflow-observations:DWF-7`), verifier evidence. **The `Bash` half is closed by policy:** since the shell eval concluded on 2026-09-20, `permissions.deny` holds `Bash`, `Write` and `Edit` in all three profiles' `settings.json`, so native `Bash` work, the arm this file was about, no longer happens. **The rest is unchanged:** the recorder is still mounted on MCP calls only, so native `Read`, `Grep`, `Glob`, `Agent` and `WebFetch` remain unrecorded. Tier 1 (scope labels beside the counts) is not done: `src/mcp_resources/tool_usage.rs` (`doctor://tool-usage`) has no scope field. The only scope note, in `.claude/skills/analyze-usage/SKILL.md:255,387`, dates from `dffd1ce3` (2026-05) and sits in the session-analysis step, not beside the numbers. Suggested next step: retitle this file to the native-non-shell-tool blind spot, and build Tier 1.

Two tiers. **Do the first regardless; the second is the one that needs a decision.**

### Tier 1 — name the scope at every read surface (cheap, no new capture)

This is `IC-18`'s tool-facing remedy and the ADR it promotes to
(`docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`, Accepted): a suspicious negative
must name the scope it examined. Every surface that reads `tool_calls` — `/analyze-usage`, the
`usage` tool, `doctor://tool-usage`, the dashboard — should state *"codescout MCP calls only;
native harness tools are not recorded"* beside any count or zero. It does not fix the
blindness; it stops the blindness being invisible, which is the difference between a partial
answer and a misleading one.

### Tier 2 — the recorder (`codescout-usage-hookify:H-8`)

A `PostToolUse` hook on native `Bash` that writes a `tool_calls` row and **surfaces nothing to
the agent**.

- **Decision: `record`, never `deny` or `warn`.** `H-7` is the standing precedent — it rejected
  a `read_file`-on-source deny after a `usage.db` sweep showed 82–94% of those calls were
  legitimate, i.e. the threshold had been proposed before the measurement. Do not repeat that
  here. A deny keyed on "Bash touches `*.rs`" would also have blocked the mutation runs that
  produced `bug-fix-session-log:F-94`, which were the work and not the mistake.
- **Row shape:** `tool_name='bash'`, `input_json` carrying the command's first token plus an
  extension classification of its arguments, `outcome` from the exit code, `latency_ms`,
  `cc_session_id`. Deliberately **not** the raw command — see *Open question 2*.

**Open question 1 — the write path.** The insert is a Rust fn; hooks are `.mjs`. Three options:

| option | pro | con |
|---|---|---|
| hook shells out to a `codescout` CLI subcommand | schema ownership stays server-side | one extra process per Bash call |
| hook writes sqlite directly | no process spawn | couples the hook to the schema; concurrent-writer risk |
| server exposes a record endpoint | clean ownership | needs the server reachable from a hook |

Lean is the **CLI subcommand**: `H-8` requires the recorder be silent to the agent, so latency
is off the critical path, and schema ownership is the thing most expensive to get wrong.

**Open question 2 — what of the command to store.** Raw command lines carry paths, hostnames
and occasionally secrets, and `usage.db` is a long-lived local corpus read by scans. Storing
the first token plus an argument classification answers the coverage question without
accumulating shell history. Decide before shipping, not after.

**Do not tune anything on this data until it exists.** `H-8`'s `Promote-when` is deliberate:
ship the recorder, accumulate ~2 weeks, *then* ask whether any warn is justified against a real
denominator.

## Tests added

**Tier 1 tests added 2026-10-06 (commit `b1873d72`, listed under `## Partial fix (2026-10-06)`); Tier 2 is still nothing implemented.** When Tier 2 lands, the regression test must assert a `Bash`
call produces a `tool_calls` row, and must **fail before the hook is installed** — the natural
shape here is an absence assertion, which is monotone under "the recorder does nothing" and
would pass against a stub. Pair it with a positive row-shape assertion, per `CLAUDE.md`
§ *Testing Discipline*.

## Workarounds

None for the data already lost — the calls were never recorded and cannot be reconstructed
from `usage.db`. For a specific question, session transcripts under
`$CLAUDE_CONFIG_DIR/projects/<slug>/<session-id>.jsonl` do record `Bash` calls and can be
counted directly. Note that this is **per-profile**, so a count taken there must sweep all
three profile directories or it reproduces the same class one level up.

## Partial fix (2026-10-06)

- **SHA:** `b1873d72` (`experiments`)
- **patch-id:** `d2724049f0ae5eb7bacd3e7e0a9909898ed91d82`

What is covered: **Tier 1 only.** New `usage::RECORDER_SCOPE` (`src/usage/mod.rs`) = "codescout MCP calls only; native harness tools (Read, Grep, Glob, Bash, Agent, WebFetch) are not recorded". It is carried as a `scope` field on the `doctor://tool-usage` `Report` (`src/mcp_resources/tool_usage.rs`) and on the dashboard `/api/usage` response when that response carries counts (`src/dashboard/api/usage.rs`, attached only when `available == true`). `src/dashboard/static/dashboard.js` renders it under the usage summary line, and `docs/manual/src/concepts/tool-usage-doctor.md` documents the field. `/api/lsp` (reads `lsp_events`, not `tool_calls`) and the no-DB `/api/usage` response deliberately carry no scope.

Tests added (names read from the commit diff): `report_names_the_recorder_scope_beside_the_counts` and `non_usage_resource_does_not_carry_the_recorder_scope` in `src/mcp_resources/tool_usage.rs`; `usage_response_names_the_recorder_scope_beside_the_counts` (with an `/api/lsp` negative control) and `unavailable_usage_response_carries_no_scope` in `src/dashboard/routes.rs`. None of the four was re-run by this bookkeeping pass.

What is NOT covered:

- **Tier 2 (the [[codescout-usage-hookify:H-8]] recorder).** The write path (CLI subcommand, direct sqlite write or server endpoint) and what of the command to store are human decisions and remain open. Native `Read`, `Grep`, `Glob`, `Agent` and `WebFetch` calls are still unrecorded; Tier 1 only labels the gap.
- `.claude/skills/analyze-usage/SKILL.md` (~255 and ~387) keeps its own scope notes and was not touched.
- This file's Tier 1 text also lists "the `usage` tool" among readers of `tool_calls`. The commit changes `doctor://tool-usage` and the dashboard `/api/usage` only; a grep of `usage_stats_response` / `query_stats` callers found no other reader, but this pass did not exhaustively audit for one.
- The file's slug and title are stale; the file says it is deliberately not renamed (a move would re-key the artifact id).

Status stays `open` and the frontmatter `unverified:` caveat is kept: it concerns the Tier 2 write-path fork, the undiscovered eval artifact behind the memory `gotchas:493` claim, and Tier 2's missing demand argument, none of which this commit resolves.

## Re-verified 2026-10-16 (usage agent) -- Tier 1 green, SKILL.md reconciled, Tier 2 still a human decision

- Tier 1 re-run at the bytes with `--features dashboard` (a plain `cargo test --lib` filters `src/dashboard` out): `report_names_the_recorder_scope_beside_the_counts`, `non_usage_resource_does_not_carry_the_recorder_scope`, `usage_response_names_the_recorder_scope_beside_the_counts` and `unavailable_usage_response_carries_no_scope` all pass (4 passed, 0 failed, `scripts/with-slot.sh cargo test --lib --features dashboard -- <the four names>`).
- `.claude/skills/analyze-usage/SKILL.md` lines ~255 and ~386 now use the `usage::RECORDER_SCOPE` wording ("codescout MCP calls only; native harness tools (Read, Grep, Glob, Bash, Agent, WebFetch) are not recorded"), so there is one wording across the doctor report, the dashboard and the skill (commit `6c53c7f3`). That closes the "reconcile SKILL.md" follow-up.
- Still open, and not a code question: Tier 2 (the [[codescout-usage-hookify:H-8]] recorder: write path via CLI subcommand vs direct sqlite vs server endpoint, and what of a command to store). The user has not chosen; with `permissions.deny` blocking native `Bash`/`Write`/`Edit` in all three profiles the `Bash` demand argument is gone, leaving `Read`/`Grep`/`Glob`/`Agent`/`WebFetch` unrecorded. Status stays `open` and the `unverified:` caveat stays.

## Resume

### Tier 2 recorder written, 2026-11-02 — local commit, NOT released, NOT installed

> **SUPERSEDED 2026-11-02 — the recorder is dropped, not deferred.** The operator declined Tier 2 and `claude-plugins` commit `83de778` was reverted (`a73df86`). Both commits reached `origin/main` together in the `buddy` 0.11.14 push (`7461d86..6461d42`), so the hook never shipped in a `codescout-companion` release: `codescout-companion` stays at 1.20.27, with no net content change. Everything below is the record of what was built and measured; the hook is recoverable from `83de778`. Read § *Tier 2 recorder dropped* for the decision.

The operator chose a hook that appends JSONL, not a `usage.db` writer. `claude-plugins` commit `83de778` (branch `main`, local, not pushed) adds `codescout-companion/hooks/native-call-record.mjs`, its test and a `PostToolUse` entry in `hooks.json` for `Read|Grep|Glob|Agent|WebFetch`, registered `"async": true`. It writes one line per call to `$XDG_STATE_HOME/codescout/native-calls/<YYYY-MM>.jsonl` (default `~/.local/state`), shared by all profiles: `v`, `ts`, `project`, `session_id`, `tool_use_id`, `tool`, `duration_ms`, `profile`, and `agent_id`/`agent_type` only on a subagent's own call, plus `ext`, `subagent_type` or `host`. No path, pattern, prompt or URL path is written. Opt out with `CS_NATIVE_CALL_LOG=off`.

- **Latency, measured** (real `claude -p`, a hook that sleeps 4 s): no hook 6.6 s, synchronous 13.8 s, async 5.9 s. The hook itself costs 43 ms, of which `node` alone is 29 ms (30 runs). A test pins the async registration.
- **Tests:** 28 cases; 14 mutants, 14 killed, control green. `./tests/run-all.sh` green after the executable bit was set on the test.
- **Other hooks, measured:** each costs 40 to 48 ms (11 to 19 ms over `node`); `NODE_COMPILE_CACHE` gains under 2 ms; three hooks on one matcher ran in parallel (7.4 s against 8.4 s for one hook, serial would be about 12.8 s; one run each, model noise about 1.5 s). Only `cs-liveness` looks like an async candidate, and it clears a breaker file `pre-tool-guard` reads, so it was left alone.

Not done: `release.sh` (it pushes and needs a clean tree; a peer has an unstaged `docs/trackers/version-bump-checklist.md` there), the install in the four profiles, and a reader that joins the file with `tool_calls` on `session_id = cc_session_id`. Until the plugin is released and a session restarts, the file does not exist. Still not shown: `agent_id` on a subagent's `Grep`/`WebFetch`, and the payload of a failed call.


### Tier 2 recorder dropped, 2026-11-02 — status `mitigated`

Decision (operator): no recorder for native `Read`, `Grep`, `Glob`, `Agent`, `WebFetch`. The bug closes as `mitigated`: Tier 1 (`usage::RECORDER_SCOPE` on every `tool_calls` reader) is the whole of what is owed and it holds.

**Why, each claim checked on 2026-11-02:**

- **The `Bash` demand is closed by policy.** `permissions.deny` is `[Bash, Edit, NotebookEdit, Write]` in all four profiles (read from each `settings.json`). The deny was applied 2026-09-23 (`shell-gating-session-log` promotion status), after the `run_command`-vs-native-`Bash` eval concluded 2026-09-20.
- **`Read`, `Grep`, `Glob` are denied by `pre-tool-guard`, not by `permissions`.** Run with an isolated session id, `pre-tool-guard.mjs` returned `permissionDecision: "deny"` for a `Read` of source, a `Grep` and a `Glob`. A `PostToolUse` hook does not fire for a call a `PreToolUse` hook refused (the payload probe above saw no payload for the blocked `Glob`), so a recorder would see only the exceptions (skill payloads, config dirs, images/PDF) and the breaker stand-down.
- **`Agent` and `WebFetch` are allowed on purpose.** No question asks for them to be counted.
- **The calls are not absent.** A scan of this project's transcripts, last 7 days, 5 files: `~/.claude-kat` had `Read` 6, `Grep` 3, `Glob` 5, `Agent` 18; `~/.claude-stef` had `Read` 1, `Agent` 1; plus 15 occurrences of the deny text. That counts attempts, not completions, and a deny text can repeat inside a transcript, so it does not say how many passed. Only 9.8% of sessions keep a transcript (see the coverage line above), so the sample is small.
- **Nothing reads the file.** The reader that would join `native-calls/<YYYY-MM>.jsonl` to `tool_calls` on `session_id = cc_session_id` was not written, and would have had no real data: the file held 15 lines, all from the payload probe.

**What would reopen it:** a concrete question that needs native-call counts (for example, how often the guard lets a `Read` through). Then `83de778` is the starting point and its payload shapes above are measured, not documented.

### Payload probe, 2026-11-02 (Tier 2 design input; no code written)

One real `claude -p` run (2.1.316, `haiku`, a temp directory, a `--settings` file that appended every `PostToolUse` payload for `Read|Grep|Glob|Agent|WebFetch|Task` to a file; nothing persistent changed) asked for a `Read`, a `Grep`, a `Glob` and a subagent that reads a file. Four payloads came back.

- **Every payload carries:** `session_id`, `tool_use_id`, `tool_name`, `tool_input`, `tool_response`, `duration_ms`, `cwd`, `transcript_path`, `effort`, `permission_mode`, `prompt_id`, `hook_event_name`.
- **`agent_id` and `agent_type` appear only on a subagent's own call** (the `Read` of `b.txt`: `agent_id` set, `agent_type` `general-purpose`). The main thread's `Read`, `Grep` and `Agent` calls have neither key. The subagent's payload has the SAME `session_id` as its parent, so a join to `usage.db` on `cc_session_id` covers subagents.
- **`tool_input` keys:** `Read` `file_path`; `Grep` `path`, `pattern`; `Agent` `description`, `prompt`, `subagent_type`. `Agent`'s response carries `agentId`, `isAsync` and `status`: its payload is the launch, not the end.
- **`duration_ms` is free,** so a hook-written row can hold per-call latency without any new capture.
- **`Glob` produced no payload:** a hook blocked it before it ran (the run's own answer says so), so `PostToolUse` never fired. A failed call fires a different event, not tested here. `WebFetch` was not tested.
- **Coverage of the alternative:** of 194 sessions in `usage.db` since 2026-10-25 only 19 (9.8%) still have a transcript file under the four profiles, 44.1% of the calls. Transcripts alone cannot answer this. `usage.db` has `cc_session_id` on every row and `tool_use_id` on 62.7%.

Not shown: `agent_id` on `Grep`/`WebFetch` from a subagent (only `Read` was seen), interleaving of concurrent appends, and the payload of a failed call.

Tier 1 is in on `experiments` (local, not pushed at the time of writing). Remaining, needs a human decision: Tier 2 (*Open question 1*, the write path, and *Open question 2*, what of the command to store), and whether Tier 2 still has a demand argument now that `permissions.deny` blocks native `Bash` in all three profiles (the `Bash` half is closed by policy; `Read`, `Grep`, `Glob`, `Agent`, `WebFetch` remain unrecorded). Smaller follow-ups: reconcile `.claude/skills/analyze-usage/SKILL.md` ~255 / ~387 with `RECORDER_SCOPE` so there is one wording, and retitle the file to the native-non-shell-tool blind spot (only if the id-rekey cost named in `## Summary` is judged acceptable).

## Re-verified at HEAD 2026-10-30 (Group F pass) — fix vs marker decision

Verified at the bytes: `usage::RECORDER_SCOPE` exists (`src/usage/mod.rs:13`) and is attached at `src/mcp_resources/tool_usage.rs:157` (`doctor://tool-usage` Report) and `src/dashboard/api/usage.rs:29` (`/api/usage`, counts only). `usage::db::query_stats` has exactly one non-dashboard reader, `AgentUsageSource::snapshot` (`tool_usage.rs:197`), which is the same `doctor://tool-usage` path, so no read surface of `tool_calls` lacks the scope label (this closes the "did not exhaustively audit" caveat above; `/api/lsp` reads `lsp_events`). So **the marker is done and holds**.

**Decision for the recorder (Tier 2): marker, not fix.** Reasons: (1) the original demand, native `Bash`, is gone by policy (`permissions.deny`); (2) what remains unrecorded is `Read`/`Grep`/`Glob`/`Agent`/`WebFetch`, and the recorder is mounted at the MCP boundary, so recording them needs a second capture point in the `codescout-companion` plugin repo (`hooks.json` `PostToolUse`), outside this repository; (3) the three write-path options and the "what of the command to store" question are owner decisions the file already tabulates, and `H-8` itself says to ship nothing tuned before a denominator exists. No code changed in this pass. If the owner later wants Tier 2, the first test is the one `## Tests added` already specifies (absence assertion paired with a positive row-shape assertion, red before the hook exists).

Status stays `open`: needs an owner decision on Tier 2, or a close as `mitigated` (Tier 1 label) if the owner declines it.

## References

- `docs/trackers/codescout-usage-hookify.md` § `H-8` — the recorder proposal and its measurement
- `docs/trackers/codescout-usage-hookify.md` § `H-7` — why no gate ships before a base rate
- `docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md` — Tier 1's Accepted remedy
- `docs/trackers/issue-clusters.md` § `IC-18` — the defect class this instantiates
- `src/usage/db.rs:15` (create), `:59` (migrations), `:191` (insert)
- `claude-plugins/codescout-companion/hooks/hooks.json` — the `PostToolUse` surface
