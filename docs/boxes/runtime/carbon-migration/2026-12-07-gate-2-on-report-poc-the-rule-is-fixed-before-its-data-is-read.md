---
kind: entry
status: done
title: 'Gate 2 on report-poc: the rule is fixed before its data is read; S2 uses the amended ADR rule, not the 50% text'
closed: 2026-12-24
created: 2026-12-07
entry_kind: decision
log:
- '2026-12-07 open created codescout:75840d0b-294c-4395-8871-c0310db04460'
- '2026-12-24 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-24
---

**What happened or what I chose:** The operator chose report-poc (`/home/marius/work/acme/client/report-poc`) for gate 2 of [[2026-12-08-validation-backlog-stage-4b-hard-task-eval-non-codescout-box]] on 2026-12-07. This rule was written before any report-poc number of the two measures below was read. Seen before writing: the box list of report-poc (`recon` 98 hot, `research` 55, `bugs` 32, `laws` 1) and its commit count since 2026-11-01 (797).

**The rule.**
- **G2-use (box used outside codescout):** at least 20 distinct Claude Code session ids author a `log:` line of a report-poc box entry (`<date> <status> created|changed codescout:<uuid>`) in the window. Not counted: `codescout:anonymous` and lines that a batched `box flush` writes with no session id. Source: the `log:` frontmatter of `docs/boxes/**/*.md` in report-poc.
- **G2-S2 (anchored entries arrive at the call):** `python3 -I docs/research/data/2026-11-24-s2-delivery-replay/s2_live_measure.py <report-poc root>`, dirty builds counted (the script's default). Pass: window of at least 7 days, (a) at least 80% of the (pair, entry) combinations at an edit were delivered on an earlier call, and (b) average bytes per pair over all pairs at most 2 KB. (c) reach and (d) use are reported with no threshold. Fewer than 20 combinations in (a) gives no ruling on (a), as the 0.7-day first look in codescout (5 combinations) showed.
- **Window:** from the first `anchored-entries` delivery in report-poc's `usage.db` (the script's default start) to the run.
- **Verdict:** gate 2 passes when G2-use and G2-S2 pass. A pass meets the first revisit trigger of [[2026-12-05-the-box-boundary-is-the-versioned-json-contract-not-a-crate]] (real use outside codescout); it does not by itself start a `cs-box` crate.

**Why not the backlog's wording:** the backlog says "laws delivery at edit: >=50% coverage". That is the S2 pass rule before the amendment of 2026-11-24, which could not fail: an edit call carries its own path, so a delivery at the edit reaches 100% by construction (F-13 of `knowledge-log/memory-architecture-session-log`). The amended rule measures delivery before the edit, and it covers the anchored entries of every box, not only `laws`.

**Blind spots, accepted before the run:** `usage.db` sees codescout MCP calls only, so a native `Read` or `Edit` is not counted. Without the companion's principal stamp a parent and its subagents are one pair, so (a), (c) and (d) read high. G2-use counts authors of entries, not readers. report-poc is a repository the operator works in with codescout installed, so it is outside codescout's own code but not outside its maintainer's habits.

**Ruling after the first read (2026-12-13, operator).** Asked how the verdict counts the 10,841 `unjudged` rows of the first read (2026-12-07), with three options (count them as "not covered"; leave them out of the denominator; wait for the new snapshots and rule later), the operator answered "ok" to the message that named the first option as the recommendation. This entry records the first option: an `unjudged` delivery counts as not covered, because nothing proves it arrived before the edit. If the operator meant another option, edit this paragraph. No verdict follows yet: the first read has 3 of the 20 combinations that (a) needs. From the next read on, a worktree that is gone later is judged from its snapshot (24 saved in `report-poc/.codescout/s2-roots/`).

**Final ruling (2026-12-24, operator — split verdict).**
- **G2-use: PASS.** Verified across `report-poc/docs/boxes/**/*.md` (`1,165` entries in `34` collections): **57** distinct Claude Code session IDs authored `log:` lines (`created` or status transitions) since `2026-12-02` (`56` strictly after Dec 2; `43` since Dec 9; `>= 20` required; `codescout:anonymous` and non-UUID lines excluded). This decisively meets the *"real use outside codescout"* revisit trigger of [[2026-12-08-the-box-boundary-is-the-versioned-json-contract-not-a-crate]] (without by itself starting a `cs-box` crate).
- **G2-S2: FAIL / SUPERSEDED.** The 2026-12-19 machine restore rolled `report-poc/.codescout/` back to a ~`2026-07-29` backup (losing Dec 2–19 `tool_calls` and the 24 Dec-9 `.codescout/s2-roots/` snapshots, while `RETENTION_SWEEP_SQL` purged May–Jul rows). On the historical 2026-12-09 read under the 2026-12-13 ruling (`unjudged = not covered`), `151/225` (`67.1%`) deliveries were unjudged and the gone-worktree sensitivity run was `16/22` (`72.7% < 80%`). On the post-restore live run (`2026-12-20 21:01:50..2026-12-24 16:46:13`, `3.8 d` < `7 d`), `(a) = 0/0` (`NO RULING`), `(b) = 1,149 B` over 16 delivered pairs / `361 B` over all 51 pairs (`<= 2,048 B`), `(c) = 16/51` (`31.4%`), `(d) = 4/16` (`25.0%`); even the most generous sensitivity (S5: gone worktrees + `.worktrees/` prefix strip + parent/subagent merge) reached only `12/18` (`66.7%`, `< 20` and `< 80%`). Because the `(a) >= 80%` rule has since been superseded by the `(e)` use-lift rule (`>= +15 pp`, `revisit_by: 2027-01-15`) in [[2026-12-21-s2-experiment-anchored-box-entries-arrive-at-the-edit]], Gate 2 closes on this split verdict instead of re-running the retired `(a)` threshold.
- **Follow-up bug filed:** Investigation uncovered that MCP `Tool::call_content` fails to normalize `.worktrees/<wt>/<path>` paths (`0/328` deliveries vs working `codescout box at`), filed as [[2026-12-24-mcp-tool-call-content-fails-to-match-anchored-box-entries]].

## Closed

Operator split verdict 2026-12-24: G2-use PASS (57/20 sessions since 2026-12-02); G2-S2 FAIL/SUPERSEDED by ADR 2026-12-21.
