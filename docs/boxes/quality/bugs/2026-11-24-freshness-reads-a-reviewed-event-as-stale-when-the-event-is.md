---
kind: entry
status: fixed
title: freshness reads a reviewed event as stale when the event is written into the document as text
closed: 2026-12-13
created: 2026-11-24
entry_kind: bug
log:
- '2026-11-24 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-08 edited:severity codescout:7e1e8036-5985-4b9b-8ddd-1812f9cf971c'
- '2026-12-13 open -> fixed codescout:e6dfda01-f5d2-404f-97ef-a5fa26fb08c3'
severity: med
status_since: 2026-12-13
---

**What happens:** `freshness::compute` (`src/librarian/freshness.rs`) says `stale` when the file's mtime is later than the newest `reviewed` event's `created_at`. When an event is also written into the document as a text section, the file write comes after the event's `created_at`, so the document reads `stale` right after its own review. Every later `note`, `intent` or `verdict` that writes a section moves the mtime again.

**Verified (2026-11-26, E7c-1):** `a_plain_document_reads_stale_after_its_review_known_wrong` (`tests/librarian/timemachine_smoke.rs`) pins the bug live. A plain document gets a `reviewed` event, then a `note` event 20 ms later, and `get` over the old catalog answers `stale` (the derived `get` stays as it is described below): the note's text twin moves the file's mtime past the review. The 20 ms sleep makes that so on every run; without it a single `reviewed` event reads `stale` only when its own twin lands in a later millisecond. The test asserts today's `stale`, goes red when the bug is fixed, and is flipped to `fresh` in the fix commit. `timemachine_full_chain` was deleted in E8-7 (`ff647876c`); `a_plain_document_reads_stale_after_its_review_known_wrong` is the test that pins the bug. (Before that, `timemachine_full_chain` did not reproduce the bug: its tracker was seeded as a root `CLAUDE.md`, a document a harness reads by content, which gets no text twin.)

**Verified earlier:** on branch `feat/e7a-cutover-d12-20261124` (R3 made every non-ledger document an event home), `cargo test --test librarian timemachine_full_chain` failed with `freshness_at_as_of` `stale` instead of `fresh` (the test was deleted in E8-7, `ff647876c`; `a_plain_document_reads_stale_after_its_review_known_wrong` pins the bug). The row's `file_mtime` was 1795555109716 and the `reviewed` event's `created_at` 1795555109713. The same test passes on `experiments` (fce381e47), where that document gets no twin.

**Not run, from reading:** the derived arm of `get` (`src/librarian/tools/get_derived.rs`) makes the same comparison with the section's `created_at_ms` and the file's own mtime, so a `reviewed` section in a checkout that reads the derived index should read `stale` too. The E7a fix wave reports that it already does for a single-writer document on `experiments`.

**Decision (operator, 2026-11-25), overtaken by E7c-1 (2026-11-26):** E7a contained it: the live old-catalog arm wrote a text twin only for a single-writer document, as before, and the derived arm kept R3. E7c-1 removed that old arm. Every writer is now on the derived path, so a plain document reads `stale` after its review again (the pin above). The freshness model stays as it is until E7e (reads on the derived index).

**Options still open for E7e:** (A) a twin write keeps the file's previous mtime; (B) keep the time of the last content edit apart from the file mtime and read it in `get`, `state_at` and `workspace_state_at`, so that event-section writes do not count (cleanest, largest); (C) accept `stale` after a review (contradicts the law `artifact-freshness-requires-a-reviewed-event-not-a-refresh`).

## Closed

Fixed in 7cffd139c (patch-id ab5f9a8c6721). Freshness no longer compares the file's mtime with the review's created_at. A `reviewed` event records `content_sha256`, the digest of the text outside the event sections; the document is fresh while that digest is the text's and stale once it differs. A later note, a fresh clone (mtime = clone time) and a replay at a past commit leave the answer as it was. The writer stamps the digest (`write_twin`); `get`, `state_at` now and the replay read it, the replay from `ParsedDocument::content_digest` (a required cache fact, no PARSER_VERSION bump). A review with no digest keeps the old mtime rule; the repository holds no such review. Pinned by `a_plain_document_stays_fresh_when_a_note_follows_its_review` and `a_plain_document_reads_stale_when_its_body_changes_after_its_review` (the first was the known-wrong test, now flipped). Mutation check: with the writer's stamp disabled, the first test goes red. Full gate green.
