---
kind: entry
status: dropped
title: Deny piped `run_command` (warn first)
closed: 2026-11-28
created: 2026-05-17
entry_kind: hookify
status_since: 2026-05-18
archived: 2026-11-28
---

### H-1 — Deny piped `run_command` (warn first)

**Pattern:** `run_command` invoked with a shell command whose body matches
`\| (head|tail|wc|grep)\b` (and likely also `awk|sed`). The pipe filters
MCP `run_command` output instead of using the `@cmd_*` buffer system.

**Confirming data:**
- **[[codescout-usage-frictions-2026-q2:U-1]]** — 45 slips in one session (`753e9a4a`), single-shape predicate.
  Backing rows: `pika_observations.cc_session_id='753e9a4a-a81f-4cf2-aeaa-a3877d35d1ce'`
  AND `subkind='iron_law_3'` (45 rows; originally 50, 5 self-matches
  retroactively deleted 2026-05-17 — see [[codescout-usage-frictions-2026-q2:U-1]] *Post-cleanup note*).
- **Smoke-scan observational** — 3090 historical pipe-shaped `run_command`
  calls in `.codescout/usage.db` across the whole project, recorded in
  `docs/trackers/archive/pika-phase-1-validation.md`. This is observational
  (no per-call judgment), not verdict-bearing. Used only as
  cross-session shape confirmation, not as the sole basis for promotion.

**Proposed hookify rule:**

- **Predicate:** tool name `run_command`, command body regex
  `\|\s*(head|tail|wc|grep|awk|sed)\b`.
- **Decision:** `warn` (not `deny` at first ship — pipes are legitimate
  inside `bash -c "…|…"` script bodies; deny would punish script-internal
  pipelines that have nothing to do with Iron Law 3).
- **Reason text:** *"Iron Law 3: `run_command` output piped to a filter.
  Run the command bare and query the returned `@cmd_*` buffer in a
  follow-up call (e.g. `grep FAILED @cmd_abc`). The buffer system exists
  to save context — use it."*

**Promote-when:**
- A second user-asked scan (different session) writes ≥10 IL3 slip rows
  with the same predicate shape, AND
- The `warn` rule has shipped and run for ≥1 session without false-positive
  complaints on script-internal pipes; then promote `warn` → `deny`.

**Status:** **NOT shipped as a companion deny — warn-only.** (Was recorded `shipped (deny) — 2026-05-18`; the 2026-06-11 pika audit flagged that as stale and left the cause unconfirmed.)

⚠️ **Resolved 2026-08-06 — the deny hook was orphaned by the `.sh` → `.mjs` port.** Verified at the source, not inferred:

- `hooks/hooks.json:94` registers `${CLAUDE_PLUGIN_ROOT}/hooks/il3-warn-hook.mjs`.
- `hooks/il3-warn-hook.mjs:2` — *"Port of il3-warn-hook.sh. Advisory only: allows the call, injects a context"*.
- `hooks/il3-deny-hook.sh` is present on disk, absent from `hooks.json`, and is still `.sh` while every registered hook in that directory has migrated to `.mjs`.

So the answer to the audit's open question is **neither reverted nor never-registered**: the migration ported the *warn* variant forward and left the *deny* variant behind in the old language. Nothing chose warn-only — it is migration residue. The hard deny observed in practice is codescout's **server-side `run_command` gate**, confirmed live ×4 in the 2026-08-06 session ([[codescout-usage-frictions-2026-q2:U-30]]): each rejection arrived as a companion `additionalContext` warning followed by a server `IL3 violation — … BLOCKED`.

**Why warn-only is worse than it looks.** Because the companion allows the call, its warning is delivered as context *on an already-committed call* — the model reads the rule after choosing the shape, which is the position where a warning changes least. The server then rejects, so the user pays two round-trips for one mistake. Deny at the hook layer with the corrected command pre-composed would cost one.

**Next action (pick one, do not leave both):**
1. Port `il3-deny-hook.sh` → `il3-deny-hook.mjs` and register it in `hooks.json`, keeping the bounded-LHS carve-out (`ls`/`cat`/`awk`/`sed`/`find -maxdepth N`) and the script-internal-pipe exemption that motivated `warn` originally; or
2. Delete `il3-deny-hook.sh`, accept server-side denial as the only gate, and stop describing companion IL3 as a deny rule anywhere.

Option 1 is the better trade only if the hook can also *rewrite* — a deny that merely repeats the server's verdict earlier saves nothing but a little latency. [[codescout-usage-frictions-2026-q2:U-30]]'s cases 2 and 3 (compound commands whose first clause is bounded, unbounded pipe hiding in a later clause) are the shapes any new predicate must catch.

**Promotion evidence:**
- [[codescout-usage-frictions-2026-q2:U-1]]: 45 strikes in one session (session `753e9a4a`), warn-mode caught all.
- [[codescout-usage-frictions-2026-q2:U-3]]: 9 strikes across this session (2026-05-18) despite explicit Pika
  warnings on each. Warn-mode failed to change behavior within a single
  long session — the buffer-query habit did not stick.
- Cumulative ≥50 slip rows across 3 sessions matches the strict
  ≥10-cross-session-rows criterion (52 > 10). FP rate under warn:
  zero documented complaints over multiple weeks of shipping.
- Deny hook tested locally before swap: positive case emits
  `permissionDecision: "deny"`, jq/yq pipes silently allowed,
  no-pipe commands silently allowed.

**Hook details:**
- File: `claude-plugins/codescout-companion/hooks/il3-deny-hook.sh`
  (copy of the warn variant with `additionalContext` → `permissionDecision:
  "deny" + permissionDecisionReason`).
- `hooks.json` PreToolUse matcher `mcp__.*__run_command` now points at
  the deny script.
- Warn variant (`il3-warn-hook.sh`) preserved in git history for
  emergency revert; not registered in `hooks.json`.

**Notes:**
- The 45-row evidence covers 8 command families (`git`, `find`, `cargo`,
  `ls`, `grep`, `cat @<buffer>`, `diff`, other) — the predicate is
  command-family-agnostic, which means a single regex catches all of them
  without per-family tuning. (`sqlite3` was a 9th family pre-cleanup but
  all 5 of its rows were Pika self-matches and were deleted.)
- 2 of the 45 (cat-buffer family) already use a `@file_*` reference but
  then pipe its content through `jq | wc -c` or `jq | head`. The hookify
  rule still applies — the violation is the trailing pipe, not the input.


---
