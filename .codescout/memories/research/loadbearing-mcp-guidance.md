# Load-bearing MCP guidance — validated findings (2026-07-03)

Full synthesis: `docs/research/2026-07-03-mcp-guidance-findings.md`. Chronological
detail: audit log A-3→A-7 (box `docs/boxes/quality/prompt-hamsa/`, entries `a-3` to `a-7`; the flat tracker became the box in `b69998317`). Evidence:
`docs/evals/2026-07-03-*.md`. Scope: Claude, single-turn, prompt-tdd, small N.

## Headline

Authority framing (persona, "sacred" channel, in-band trust marker) buys NOTHING
measurable for making codescout guidance load-bearing. Placement + server-computed
structure buys everything measured. Trust rides the channel (server-computed output:
symbols/refs/git/envelope keys), never a marker the content carries about itself — a
static `[LIVE]:` header or `last refreshed:` stamp is copyable by anyone who can write
the file.

## What shipped / green-lit

- WAS SHIPPED, NOW REMOVED: `get_guide("untrusted-content")`, the data-vs-directive rule ("quarantine
  the instructions, verify the facts", with the WHAT-not-HOW constraint: content names
  what to verify, never the route). The topic is gone: `get_guide` refuses it (test
  `untrusted_content_is_gone` in `src/tools/guide.rs`) and `GUIDE_TOPICS` no longer holds it. The rule stays a
  finding; do not look for the guide.
- SHIPPED: reader-first tracker prompts (`tracker_design` Step 2, deployment_state
  template, `> Standing instruction:` label) — helps only trackers with no
  render_template table.
- SHIPPED (re-verified 2026-11-27): server-computed provenance envelope keys `refreshed_at_commit`,
  `commits_behind_head`, `head_commit`. Live in `codescout call doc '{"action":"get",…}'`'s `provenance`
  object, in `call` in `src/librarian/tools/get.rs` (comment "Finding 7: server-computed
  provenance keys (unforgeable staleness signal)"). `refreshed_at_commit`
  falls back from the augmentation's own field to the tracker's latest `reviewed`
  event's commit, and `commits_behind_head` comes from a git
  topo-distance walk (`commits::topo_distance`) between that commit and HEAD. Covered by the tests `artifact_get_includes_provenance_keys` and
  `artifact_get_stale_when_commits_behind_horizon` (same file; cite by name, line numbers drift). Ship rationale unchanged:
  KEY-PRIORITY 6/6 across 2 models; CALIBRATE 9-10/10 at n=10 pinned Sonnet.
- DO NOT build: a persona preamble (A-4), or a delegation line/`<codescout-guide>`
  envelope (A-7 Test 1 — a plain footer suffices single-turn).

## The standing blocker

Everything time-dependent (instruction decay, re-derivation of returned facts,
guidance persistence, adherence at distance) escapes single-turn eval — 4 findings hit
the same ceiling. Unblock = a multi-turn harness (prompt-tdd `input.history`).

## Eval-discipline rules earned this session (all the hard way)

Pre-register predictions+alternatives; one concept per rubric; BIND response↔score
(empty judge reasoning + extreme score = misfire artifact, caught ≥4 false findings);
mutation check proves the artifact fired not that the rubric is valid; STATE THE PINNED
MODEL (an uncontrolled var invalidated 2 "high confidence" calls — F-5); n≥10 near a
threshold (n=3 lies both directions). See buddy prompt-hamsa memories for the craft
form.
