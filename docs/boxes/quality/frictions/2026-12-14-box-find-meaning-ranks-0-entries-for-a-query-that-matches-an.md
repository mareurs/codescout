---
kind: entry
status: inbox
title: box find --meaning ranks 0 entries for a query that matches an entry title, where search_by_description finds it first; it blames 0 current-model vectors and is the only semantic box search a script can call
created: 2026-12-14
entry_kind: friction
friction_kind: other
log:
- '2026-12-14 inbox created codescout:433dbe4f-1485-47a2-af23-2eafe7b47989'
session: 433dbe4f-1485-47a2-af23-2eafe7b47989
severity: low
status_since: 2026-12-14
tool: box
---

## Cost seen by a peer (self-report)

kat:3386633, 2026-12-14 (ask_session answer, as_of 16:03Z; not verified by this session): `codescout call search_by_description` answered "not callable through `codescout call`; callable tools: doc, librarian", so its eval scripts start `codescout start` over stdio and speak JSON-RPC (class `Mcp` in scripts/evals/measures/semantic-search/files/.../run.py, commit 8ea06ec0e; a copy is planned for scripts/evals/recon-friction-replay/replay.py). A result over about 9 KB came back as a `{output_id, summary, hint}` envelope with no `results`; its first run read that as a miss and reported 5/18. Fixed for the door: merged on experiments at 4586a018c (not pushed), a second family in the door, `codescout call search_by_description` prints the whole JSON and writes a `call:search_by_description` row. Fixed too: `box find --meaning` without a box key, and with the key of a box of several collections, ranks every collection with one `doc find` (an `or` of `rel_path` folders), merged on experiments at bef9d0334 (not pushed). Measured with the release binary: 0.88 s for 48 boxes.

## Evidence (auto)

- row 603870 · call:box · - · 2026-12-14 14:09:52.516 · exit code 2: find --meaning searches one box; give its key: codescout box <key> find --meaning <text>
