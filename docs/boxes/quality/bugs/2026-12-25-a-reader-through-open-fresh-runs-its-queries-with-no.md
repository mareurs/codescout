---
kind: entry
status: landed
title: a reader through open_fresh runs its queries with no transaction, so a commit by another process between two of them mixes two states
created: 2026-12-25
entry_kind: bug
log:
- '2026-12-25 open created codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
- '2026-12-26 open -> landed codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
severity: low
status_since: 2026-12-26
---

**Summary:** `open_fresh` gave a read-write connection in autocommit, where each statement sees its own state of the WAL. Its callers (about 20 places: `src/librarian/kg/hydrate.rs`, `src/librarian/kg/shortlist.rs`, `src/librarian/lifecycle/anchored.rs`, everything through `read_fresh` in `src/librarian/tools/get_derived.rs` and `read_members` in `src/librarian/derived/fanout.rs`) ask several questions of it. A refresh by another process between two statements gives new edges beside old documents.

**Who is hit:** the write-time checks and the shortlist of a box write (`load_kg_input`), `doc get` with its links, `context`, `find`. The reads that write nothing go through `IndexReads` and are fixed: [[2026-12-25-a-box-read-whose-index-is-current-when-it-starts-mixes-two]].

**Found by:** the review of that fix, 2026-12-25, by reading.

**Reproduced:** 2026-12-26 on the installed build 0f203b22a with the attached `fresh_read_race.py` (200 runs, delay up to 0.6 s): 152 reads of `doc get` with `include_links` were paused while another process refreshed the index; 1 answered with the old title beside the new links.

**Fix (b69415d5f, merged into experiments as 87234b3d0, not pushed):** `open_fresh` returns the connection inside a read transaction that already holds its snapshot (`pin_current`, `pin` in `src/librarian/derived/reader.rs`), so no caller changes. Only read on it: a write is rolled back when it is dropped. While a `Fresh` is held the WAL cannot be reset.

**Tests:** `a_fresh_index_answers_from_one_state_while_another_process_refreshes_it` and `a_fresh_index_holds_its_state_from_before_the_first_query`, both red before the change; `concurrent_cold_opens_build_the_index_once` is red when the look after the build lock does not pin. 6205 tests of the librarian, box and intent modules pass; clippy is clean. The full gate did not run for this change.

**Left to verify:** the attached script on an installed build that holds the fix, and the time of a read against the old build.

**Not covered:** an answer that opens the index twice: [[2026-12-26-find-semantic-and-context-open-the-derived-index-twice-in]].
