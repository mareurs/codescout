---
kind: entry
status: landed
title: Deny `read_file` on `.md` (direct deny, no warn stage)
closed: 2026-11-28
created: 2026-05-18
entry_kind: hookify
status_since: 2026-05-24
archived: 2026-11-28
---

### H-2 — Deny `read_file` on `.md` (direct deny, no warn stage)

**Pattern:** `read_file` invoked with a path ending in `.md`. Already
hard-rejected by the in-server tool gate (`"Use read_markdown for
markdown files"`), but the rejection costs a tool round-trip + leaves
a row in `tool_calls`. Hookify catches it pre-call.

**Confirming data:**
- **[[codescout-usage-frictions-2026-q2:U-2]]** — 3 same-turn slips in session `42874b1a`, all blocked by
  the in-server gate. Backing rows:
  `pika_observations.subkind='read_file_markdown'` (3 rows).
- **Cross-session shape confirmation (deferred):** no second-session
  data yet. [[codescout-pika:H-2]] stays `proposed` until a second session writes ≥1
  more `read_file_markdown` slip.

**Proposed hookify rule:**

- **Predicate:** tool name `read_file`, `path` matches regex `\.md$`.
- **Decision:** `deny` straight off (skip the `warn` stage that [[codescout-pika:H-1]]
  used). Justification: the in-server tool gate *already* hard-rejects
  this — there is no legitimate `read_file(*.md)` call. `warn` is
  redundant; `deny` saves the round-trip.
- **Reason text:** *"Markdown files must use `read_markdown(path)` —
  heading-addressed, size-adaptive, slice-able. `read_file` on `.md`
  is hard-rejected by the in-server gate; calling it costs a wasted
  round-trip and a `tool_calls` row. Use `read_markdown` first try."*

**Promote-when:**
- A second user-asked scan (different `cc_session_id`) writes ≥1 more
  `read_file_markdown` slip row, confirming the pattern is not
  session-local quirk. (Lower bar than [[codescout-pika:H-1]]'s ≥10 because the in-server
  gate already certifies the predicate is universally invalid.)

**Status:** **shipped (deny) — 2026-05-24 (claude-plugins:4587283d).**

**Promotion evidence:**
- [[codescout-usage-frictions-2026-q2:U-2]]: 3 same-turn slips in session `42874b1a`, all blocked by the in-server gate's "Use read_markdown for markdown files" rejection. Same-turn recurrence (3 slips before the in-server rejection changed behavior) was the decisive signal — substrate-route required.
- The original Promote-when bar required "a second user-asked scan (different cc_session_id) writes ≥1 more read_file_markdown slip row". That bar was inherited from [[codescout-pika:H-1]]'s shape but doesn't actually apply here: the in-server gate already certifies the predicate is universally invalid, so the "session-local quirk" concern is N/A. Shipping ahead of the literal bar with this rationale; revising the [[codescout-pika:H-2]] Promote-when to "in-server gate confirms predicate universally invalid + ≥1 same-turn recurrence" would have been the methodologically clean alternative but yields the same outcome.

**Hook details:**
- File: `claude-plugins/codescout-companion/hooks/il4-deny-hook.sh` (50 lines, mirrors `il3-deny-hook.sh` shape).
- Predicate: `tool_name` matches `mcp__.*__read_file` AND `tool_input.path` ends in `.md` / `.MD` / `.Md` / `.mD` (case-insensitive `.md` suffix).
- Narrow ship: `.markdown` and `.mdx` extensions NOT matched. Add if usage data shows demand — currently zero observed slips on those extensions.
- Tests: `il4-deny-hook.test.sh` covers 18 cases (deny variants, source-ext allows, narrow-ship allows, wrong-tool sentinels, malformed input). 18/18 PASS.
- `hooks.json` PreToolUse matcher `mcp__.*__read_file` now points at `il4-deny-hook.sh`. Placed immediately after the IL3 entry for symmetry.

**Notes:**
- Asymmetry with [[codescout-pika:H-1]]: [[codescout-pika:H-1]] started `warn` because pipes are legitimate
  inside `bash -c "…|…"` script bodies. [[codescout-pika:H-2]] has no analogous
  false-positive — `.md` is `.md`. Direct-deny is correct first ship.
- Same-turn recurrence (3 slips in one turn) is the dominant signal,
  not cross-session count. The model did not learn from the first
  in-server rejection within the turn — memory route too slow;
  substrate route required.

**Valid:** dated 2026-09-02

**Re-verified 2026-09-02 — still shipped and wired; the § *Hook details* above are stale in their
specifics.** The hook is `hooks/il4-deny-hook.mjs`, a **Node** script, not the
`il4-deny-hook.sh` ("50 lines, mirrors `il3-deny-hook.sh` shape") this entry describes; it was
ported at some point and nothing updated the prose. `hooks.json:103` points at the `.mjs` correctly.
The test file is still `il4-deny-hook.test.sh`, which is what makes the drift look like a missing
script rather than a rename.

**I nearly filed a broken-hook bug off that.** A targeted `ls` of the path this entry names returned
*No such file or directory* while its test file sat beside it and `hooks.json` still matched
`il4-deny-hook` — a shape that reads exactly like a live PreToolUse matcher pointing at nothing. What
corrected it was iterating **every** script `hooks.json` references and checking each for existence:
zero missing. A lookup scoped to one name cannot distinguish *gone* from *renamed*; a check over the
whole namespace can. Second occurrence of that exact save within ten minutes — see `I-4`'s
label-vs-content table — which is `R-3` twice in one sweep.



---
