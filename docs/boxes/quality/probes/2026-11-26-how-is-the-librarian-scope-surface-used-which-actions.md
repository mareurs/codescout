---
kind: entry
status: live
title: 'How is the librarian scope surface used: which actions, explicit or omitted, requested against applied?'
tags:
- probe
created: 2026-11-26
entry_kind: probe
log:
- '2026-11-26 live created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
source: docs/PROBES.md, standalone scripts table
status_since: 2026-11-26
topics:
- librarian
---

**Measures:** How the librarian's `scope` surface is actually used: every action bucketed by how it treats scope (`scope_aware` / `scope_adhoc` / `id_addressed` / `machine_wide`), the explicit-vs-omitted rate, **requested → APPLIED** read from each response's own `scope` block, cross-repo yield cross-tabbed against the scope passed, `scope_fallback` fires, and (`--counter-test`) what the narrow default costs — zero-result rate by scope plus widening retries

**Run:** `codescout py <attached script> [DB…] [--crosstab] [--counter-test] [--since TS] [--json]`; with no DB args it scans `~/work` + `~/agents`

**Know before you run it:** **The routing table is STATIC**, transcribed from `src/librarian/tools/*.rs` — if those files change it lies; re-verify with `references(symbol="apply_scope", …)`. Two ways it has already been wrong, both reporting clean numbers: usage.db stores the **MCP content envelope**, so walking it without `unwrap()` finds no paths at all and reports a 0% cross-repo rate that reads as perfect isolation; and counting *any* absolute path as foreign made codescout its own largest foreign root (1407 hits), because `create`/`doctor`/`get` render absolute for in-project rows too. Worktree roots are normalised via `repo_root_of` — without it the overlay's main-checkout arm reads as 5 phantom default-scope leaks. Cross-repo detection is path-string based, so `get`-by-id — the main cross-repo vector — is structurally **under**-counted. The widening-retry count is a **ceiling** (pairs on session+time, not on question). One db per server root: a single-db run is one repo's view, not the machine's. Retention-swept ⇒ every count is a floor. Baseline 2026-08-27 (13 dbs, 6,445 calls, 24d): 76.6% `id_addressed`, 84.0% of scope-accepting calls omitted `scope`, `find`+omitted → **`repo`** 822×, `link_scan`+omitted → `project`, and `project == repo root` in **100%** of 923 scope blocks
