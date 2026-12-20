---
kind: entry
status: fixed-verified
title: box find --meaning ranks 0 entries for a query that matches an entry title, where search_by_description finds it first; it blames 0 current-model vectors and is the only semantic box search a script can call
closed: 2026-12-20
created: 2026-12-14
entry_kind: friction
friction_kind: other
log:
- '2026-12-14 inbox created codescout:433dbe4f-1485-47a2-af23-2eafe7b47989'
- '2026-12-20 inbox -> fixed-verified codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
session: 433dbe4f-1485-47a2-af23-2eafe7b47989
severity: low
status_since: 2026-12-20
tool: box
---

## Cost seen by a peer (self-report)

kat:3386633, 2026-12-14 (ask_session answer, as_of 16:03Z; not verified by this session): `codescout call search_by_description` answered "not callable through `codescout call`; callable tools: doc, librarian", so its eval scripts start `codescout start` over stdio and speak JSON-RPC (class `Mcp` in scripts/evals/measures/semantic-search/files/.../run.py, commit 8ea06ec0e; a copy is planned for scripts/evals/recon-friction-replay/replay.py). A result over about 9 KB came back as a `{output_id, summary, hint}` envelope with no `results`; its first run read that as a miss and reported 5/18. Fixed for the door: merged on experiments at 4586a018c (not pushed), a second family in the door, `codescout call search_by_description` prints the whole JSON and writes a `call:search_by_description` row. Fixed too: `box find --meaning` without a box key, and with the key of a box of several collections, ranks every collection with one `doc find` (an `or` of `rel_path` folders), merged on experiments at bef9d0334 (not pushed). Measured with the release binary: 0.88 s for 48 boxes.

## Evidence (auto)

- row 603870 · call:box · - · 2026-12-14 14:09:52.516 · exit code 2: find --meaning searches one box; give its key: codescout box <key> find --meaning <text>

## Now

Re-measured 2026-12-18, part fixed. Fixed: find --meaning with no key or over a box of several collections (bef9d0334, src/cli/boxes/read.rs:2197): the refusal 'find --meaning searches one box' fell from 5 of 35 calls to 0 of 92, and 82 of 83 keyless calls succeeded; the door 'codescout call search_by_description' exists (4586a018c). Not shown fixed: the title's 'ranks 0 entries' part. No commit names it; today's replay ranks the title match first with 55232 of 56956 chunks on the current model, which a reindex alone would also give; call:box rows store no output, so the case cannot be counted. Close after a replay on an index with stale vectors, or drop that part.

## Closed

The title's defect is fixed (read at the bytes of HEAD 523642634, 2026-12-21): with no vectors in the index, an exact entry title now enters the page (`lacks_vectors` then `fuse_title_rank`, src/memory/intent/boxes.rs:1229-1246, eb682feeb); keyless `find --meaning` searches every box (bef9d0334) and `codescout call search_by_description` answers (4586a018c). Pinned by `an_exact_title_enters_a_page_that_the_store_left_it_out_of`. Replay in a throwaway repository with 0 of 6 chunks embedded: an exact-title query gave '1 entry ranked' by `box runtime find --meaning` and by the keyless form. Residual, named: a paraphrase with under 60% title-word overlap (MIN_OVERLAP, boxes.rs ~1262) still returns 0 entries while the index has no vectors; the answer carries the reindex hint.
