---
kind: entry
status: accepted
title: A read keeps the handle it reads, and one real file has one handle, in a pool with a byte budget
anchors:
- src/tools/output_buffer.rs#OutputBuffer/store_file_inner sha256:d634a3e8de7918d84390062dc6723d9c75c3ebebc25ee5729e998d076dc0eca7
- src/tools/output_buffer.rs#OutputBuffer/entry_cap sha256:1cfa77358caf622fc5b1a7a062c052e484179e4e671025b387b1a6ea7c6b2196
- src/tools/output_buffer.rs#MAX_POOL_BYTES sha256:5e3881f514322bd0f7c2b5e8d7ec071db895696e899d62b5b92417e2bb9ddad9
- src/tools/read_file.rs#read_from_buffer sha256:66fbedf237e672f92bb87eea4618a65ba1af8c846fd48d5aff802e5cbdd6f36a
confidence: high
created: 2026-11-23
entry_kind: decision
log:
- '2026-11-23 accepted created codescout:85b4e250-2773-4d70-a678-6ed309250f04'
- '2026-12-20 accepted confirmed codescout:1c3ea741-8189-4fcc-a66e-2d73829848bf'
source: migrated from docs/adrs/2026-10-08-a-read-keeps-the-handle-it-reads-and-one-real-file-has-one-handle.md on 2026-11-23
status_since: 2026-12-20
---

**Decision:** A read keeps the handle it reads, and one real file has one handle: a read of a buffer ref (`@cmd_*`, `@file_*`, `@tool_*`) answers with that ref and its own line numbers and makes no buffer, and every read of one real file (whole, a line range, a markdown section, through `read_file` or `read_markdown`) answers with the file's one live `@file_*` handle, found by its source path and updated in place when the file changed; the pool that holds the handles has a hard byte budget.

**Scope:** The output-buffer pool of the server (`OutputBuffer`) and the reads of `read_file` and `read_markdown`. Not covered, each a new artifact by design: the `grep` tool's own `@tool_*` result; a `run_command` over a buffer, which makes a new `@cmd_*`; the filtered view of a `memory` topic, which stays a snapshot handle, reused only when name and bytes are identical; `@tool_*` content-hash reuse and the `call_content` backstop, unchanged. A `json_path` or `toml_key` value of a real file that is larger than a page is paged on the file's own path and makes no handle at all. Not bounded: what a call reads (a whole-file `read_file` has no size limit, and `run_command` holds a command's whole output before the pool sees it); the budget bounds what the pool retains.

**Context:** Decided 2026-10-07 by the operator, after a live probe of the rebuilt binary (pool of 50, `OutputBuffer::new(50)`) showed a new handle on every call: a ranged read of `@file_*` twice gave two handles, a `json_path` read of `@tool_*` twice gave two, a range of `@cmd_*` gave a new `@file_*`, and a whole real file read twice gave two. `store_file` and `store` minted on every call and evicted the least recently used entry at capacity; each `next` of a paged buffer was a ranged read, so a long buffer flushed the pool. The comment on the slice store said it kept the response small ([[2026-03-to-2026-04-tool-misbehaviors:BUG-026]]), which was false: the page was already sized with `response_fits`. The operator's rule: when one handle holds the whole buffer, that handle is the one every later call refers to. This extends the one-handle-per-result decision of 2026-10-05 to one handle per thing read.

**Alternatives considered:**
- Keep the slice handle, so a slice stays greppable. Lost: its reason was false, and the source ref is already greppable.
- Deduplicate only, leaving a range or section on a snapshot handle of its own. Lost by the operator: a changed file still made a second handle.
- The whole-file handle only below a size limit. Offered, not chosen: one handle for every size.
- A byte budget on the pool, or a lazy whole-file entry that keeps path, stamp and hash and reads the text on access. Built together on 2026-10-09: the budget, with the lazy entry as what a whole file becomes when it is demoted. For an entry larger than its share, a marked prefix of whole lines for `@cmd_*`, `@tool_*` and snapshots, a lazy entry for a whole file; the store stays infallible.

**Consequences:** Now easier: a caller holds one ref for a buffer and one for a file, and the pool no longer fills with copies of one text. Now harder: a range or section read keeps the whole file (a probe of 12 files of 5 MB read by range kept 62,914,560 bytes, against 288,948 before), bounded since 2026-10-09 by the pool budget; a range or section handle follows the file, so a line number noted before an edit above it names other text; the refresh notice reaches only `run_command`, not a `read_file` of the handle; a resident entry compares mtimes and a demoted one hashes the file, so for a same-mtime rewrite the two kinds can answer differently; a value of a real file is re-read and re-parsed on every page, with no size guard, and pages can mix two versions if the file changes between them; while `@cmd_*` and `@tool_*` fill the pool, every whole file is demoted by the next store; two writes inside one millisecond cannot be ordered.

**Change scenarios absorbed:** A new tool pages a buffer and mints a handle for the page: `no_read_of_an_existing_buffer_mints_a_handle` reads every source kind in every arm, at a full pool of 50, and compares the set of handles. Two tools read one file: `every_over_budget_read_of_one_file_names_its_one_handle` follows whole, range and section reads through `read_file` and `read_markdown`. A file changes between two reads, or two readers race: the stale-write and future-mtime tests.

**Revisit-when:** The 128 MiB ceiling proves wrong (no measurement backs it), the half-limit share per entry proves too small or too large, or re-reading demoted files from disk becomes a cost worth a cache. The per-page re-parse of a real file's value becomes a problem (a cache would need an owner for its staleness). A tool ships a second handle (the `file_id` backstop of the one-measure decision, its Phase B, now concerns real-file arms only). `peer knowledge` returning a large remote buffer whole, which the local `call_content` wraps in a `@tool_*` (the tool is opt-in).

**Evidence:** As of 2026-11-23:
- `src/tools/read_file.rs:302-311` (`read_from_buffer`): "a read of a buffer never mints a handle"; every view is the ref plus a line range, or a `json_path` and a range of the extracted value.
- `src/tools/output_buffer.rs:1504-1624` (`store_file_inner`, the find-or-mint behind `store_file` and `store_file_read`): a whole-file store finds the live entry with the same `source_path` (`:1528-1542`) and brings it up to the new text, unless the reader stat'ed an older mtime than the entry carries and the file is no longer at the reader's version; a changed store marks the handle so its holders are told once.
- `src/tools/output_buffer.rs:1449-1462` (`OutputBuffer::store_file_read`): stamps the entry with the mtime taken before the read, capped at the clock.
- `src/tools/output_buffer.rs:287` (`MAX_POOL_BYTES = 128 MiB`), `:294` (`MIN_POOL_BYTES = 1 MiB`), `:331` (`RESOLVE_READS = 3`), `:656-692` (`with_byte_limit`: clamps to [1 MiB, 128 MiB] and logs the clamp), `:719-721` (`entry_cap`: half the limit); the byte counter `total_bytes` (`:624`) is changed by `remove_locked` (`:739`), `demote_locked` (`:757`), `admit_locked` (`:850`) and `retain_file_text_locked` (`:889`), and recounted from the entries by `make_room_locked` (`:780`) when the accounting drifted (`:836`).
- `src/server.rs:2449-2454` (`server_output_buffer`): the server's pool is 50 handles and `MAX_POOL_BYTES`.
- Guards: `src/tools/read_file_buffer_edge_tests.rs:1278` (`no_read_of_an_existing_buffer_mints_a_handle`), `src/tools/read_file_one_handle_tests.rs:237` (`every_over_budget_read_of_one_file_names_its_one_handle`).

**Confidence basis:** High on R1 (a buffer read mints nothing) and R3 (one handle per real file): measured on the merged tip against the baseline by an independent reviewer, in-process through `call_content`, and by a live probe of the rebuilt binary on 2026-10-08. Medium on the retention cost, which the operator accepted knowing it has no upper bound but the budget. The ceiling and the floor of the budget are chosen, not measured.

## Amendments

**2026-10-08: a value of a real file is paged on its own path.** A `json_path` or `toml_key` value of a real file that is larger than one page is paged as `read_file("<path>", json_path=…, start_line=N, end_line=M)`, with no handle; the line numbers are the value's own, because the value is re-serialized. This was the last place where one real file had a second handle, and `store_file_excerpt` was deleted.

**2026-10-09: the pool has a hard byte budget.** `BufferInner.total_bytes` counts `stdout` plus `stderr` of every entry and changes only through four helpers and the drift recount in `make_room_locked`, under the pool's one lock. The ceiling is 128 MiB (`MAX_POOL_BYTES`), default and maximum, chosen; `with_byte_limit` can only lower it, clamped to [1 MiB, 128 MiB]. One entry holds at most half the limit (ruling R-A: an entry of the whole limit was evicted by the next small store, and the caller got the wrong cause). A store that would pass the limit first demotes least-recently-used whole-file entries (the text is dropped; id, path, stamp and hash stay); only a store whose text exists nowhere else then evicts `@cmd_*`, `@tool_*` and snapshot entries. The text of a whole file never evicts anything, and a read of a demoted handle takes the text from disk without putting it back. The disk is read with the pool unlocked. An entry bigger than its share is stored as a marked prefix of whole lines (`buffer_truncated` on every later read), and the refusal for a gone handle names the 50-handle cap, the byte limit and a deleted file.

**2026-10-10: a read applies only to a settled entry.** The entry's state (stamp, demoted, hash) is taken under the lock before the disk is read, and the read applies when it is unchanged, or changed only to describe the text just read. A read that saw a resident entry never applies to one demoted meanwhile. `resolve` reads a file at most `RESOLVE_READS` (3) times and then serves the text it read without storing it; the once-only refresh notice is consumed only when the served text is the entry's own.

## Reaffirmed

2026-12-20: Checked at the bytes. The decision holds. Each changed anchor gained one argument and nothing else: `store_file_inner` passes `false` to the entry constructor (the lower-bound flag of a cut capture, 9cc79c8b0), and `read_from_buffer` passes `input` to `requested_line_range` (defb4481b). `entry_cap` and `MAX_POOL_BYTES` are unchanged.
