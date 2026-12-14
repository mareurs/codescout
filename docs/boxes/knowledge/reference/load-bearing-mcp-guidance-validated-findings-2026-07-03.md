---
kind: entry
status: in-force
title: Load-bearing MCP guidance — validated findings (2026-07-03)
anchors:
- docs/research/2026-07-03-mcp-guidance-findings.md sha256:2815e52b438a7fbb694e1ec7bfe623ceae5baf5a893d4ac8c824fcb79be91403
- src/librarian/tools/get.rs sha256:b42e68dc7fe494cf602585f80161f9dad91adf5974a7b7b988d212a171c8f7ef
- src/tools/guide.rs sha256:350a23d99c9d3b9a8a17915d52b17b51710b14bbd8053e6b845653ffa2e0c2aa
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-13 in-force confirmed codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force confirmed codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-14
---

**Moved from the topic `research/loadbearing-mcp-guidance` on 2026-12-14.**

Full synthesis: `docs/research/2026-07-03-mcp-guidance-findings.md`. Chronological
detail: audit log A-3→A-7 (box `docs/boxes/codescout/prompt-hamsa/`, entries `a-3` to `a-7`; the flat tracker became the box in `b69998317`). Evidence:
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
- SHIPPED (re-verified 2026-12-03): the server-computed provenance key `refreshed_at_commit`, in
  `codescout call doc '{"action":"get",…}'`'s `provenance` object (`call` in
  `src/librarian/tools/get.rs`): the commit of the document's newest `reviewed` event section,
  absent when it has none. `commits_behind_head` and `head_commit` are not served: `get` reads
  no commit distance (E8-2 K4). Covered by
  `get_derived_tests::provenance_comes_from_the_newest_reviewed_event_only`. Ship rationale
  (for the original three-key envelope): KEY-PRIORITY 6/6 across 2 models; CALIBRATE 9-10/10 at
  n=10 pinned Sonnet.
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

## Reaffirmed

2026-12-14: Re-checked 2026-12-14: test untrusted_content_is_gone exists in src/tools/guide.rs, and refreshed_at_commit is served by src/librarian/tools/get.rs; both research documents it cites exist.
