---
kind: entry
status: fixed
title: 'edit_file batch edits[] matches exactly only: none of the single-edit recovery tiers run, and batches fail 3.5 times as often (3.9% against 1.1%)'
anchors:
- src/tools/edit_file/mod.rs sha256:177c6ce8301856f5248b0acbe3bc3827450e57f80f17cc8e34a62167f3ac80c2
claimed_by: 45436b46-5cf4-42a6-a1e6-8f339fab7786
closed: 2026-12-17
created: 2026-12-16
entry_kind: bug
log:
- '2026-12-16 open created codescout:45436b46-5cf4-42a6-a1e6-8f339fab7786'
- '2026-12-16 open -> taken codescout:45436b46-5cf4-42a6-a1e6-8f339fab7786'
- '2026-12-16 edited:claimed_by codescout:45436b46-5cf4-42a6-a1e6-8f339fab7786'
- '2026-12-16 taken -> landed codescout:45436b46-5cf4-42a6-a1e6-8f339fab7786'
- '2026-12-17 landed -> fixed codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
severity: low
status_since: 2026-12-17
unverified: that the single-path whitespace fallback would apply the 43 indentation-only batch failures (uniqueness of the trimmed window not checked); no test was run
---

## Summary

`edit_file` with a batch `edits[]` matches each `old_string` byte for byte and nothing else. The single-edit path has four recovery tiers (escaped newline or tab, escaped quote, CRLF, and a whitespace-normalized match that ignores leading indentation). None of them runs for a batch. In the 30-day window of `.codescout/usage.db`, batch calls fail with `edit_stale_match` in 3.91% of calls (167 of 4,267). Single calls fail in 1.13% (143 of 12,615). A failed batch rolls back every edit in it.

## Symptom

```
edit[1]: old_string not found in src/librarian/tools/doc_ref.rs. Nearest content at lines …
— hint: Batch aborted — no changes written. Copy the actual bytes shown (or from read_file) and retry.
```

The single path, for the same difference in indentation, applies the edit (`applied_via` names the tier).

## Reproduction

Not run. Reproduce on `HEAD` (`git rev-parse HEAD` at filing: `042d85a82`):

1. A `.rs` file with a block indented by four spaces.
2. `edit_file(path, edits=[{old_string: <the block indented by two spaces>, new_string: "x"}])`: expect the failure above.
3. The same `old_string` as a single `old_string`/`new_string` call: expect the whitespace-normalized fallback to apply it, if the trimmed match is unique.

## Root cause

`src/tools/edit_file/mod.rs`, batch loop (the `match_count == 0` branch, near line 675): `content.matches(old_s).count()` and, on zero, `not_found_msg` with the hint `Batch aborted`. The single path, `perform_edit` (lines 1024 to 1363), runs `decode_literal_escapes`, the escaped-quote repair, `find_crlf_tolerant_windows` (line 1126) and `find_normalized_windows` (line 1192, off for `.py`, `.pyi`, `.hs`, `.yaml` and `.yml`) before it returns `No exact or whitespace-normalized match.` The batch code has none of these calls. I read both paths in the source; I did not run either.

## Evidence

Failure rate by call shape, `edit_file` rows of `.codescout/usage.db`, window 2026-11-17 to 2026-12-16:

| Shape | `edit_stale_match` | Calls | Rate |
|---|---|---|---|
| batch `edits[]` | 167 | 4,267 | 3.91% |
| single `old_string` | 143 | 12,615 | 1.13% |

The gap holds in every week (SQLite `%W`). Batch: W46 43 of 1,248 (3.4%), W47 83 of 1,775 (4.7%), W48 15 of 586 (2.6%), W49 19 of 366 (5.2%), W50 7 of 293 (2.4%). Single: 1.0%, 1.4%, 1.1%, 1.3%, 0.5%. 165 of the 167 batch failures say `Batch aborted`.

Retries that show the cause. Of the 310 `edit_stale_match` rows, 275 were followed by a successful edit of the same file within 10 minutes. In 53 of those, the retry `old_string` equals the failing one after whitespace is collapsed. In 47 of the 53 the difference is leading indentation only. 43 of the 47 are batch calls and 42 of the 47 are `.rs` files, where the whitespace-normalized fallback is on in the single path. 5 of the 47 are `.py` files, where it is off by design. 4 of the 47 are single calls. I compared the first `old_string` of each call only.

Tests that pin the single-path tiers: not looked up.

## Design record

The gap is a known, deferred follow-up, not a new finding. `docs/superpowers/specs/2026-06-04-edit-file-whitespace-normalized-fallback-design.md` ("Scope: line-aligned, single-edit only for v1. … The batch path … is deferred to a follow-up") and `docs/superpowers/specs/2026-06-16-edit-file-escaped-quote-recovery-design.md` ("Batch mode (`edits[]`) has no recovery ladder at all … not yet observed biting `edit_file` in the data … best fixed by factoring the single-path resolver into a shared helper") name it. The 30-day data of 2026-12-16 is the observation the second spec waited for. `box find` did not surface either spec at filing: the search covered boxes, not `docs/superpowers/specs/`.

## Fix

In `src/tools/edit_file/mod.rs` (branch `fix/edit-file-batch-recovery`):
- `recover_batch_edit` runs the ladder of `perform_edit` for one edit of a batch that matched nothing byte for byte: literal escapes, escaped quotes, CRLF, then whitespace-normalized (off for `.py`, `.pyi`, `.hs`, `.yaml`, `.yml`). Every tier needs a unique match. A non-unique normalized match refuses the batch with `edit[i]: old_string matches N regions after whitespace normalization`. Nothing is written.
- `splice_crlf_window` and `splice_normalized_window` are the two splice steps, moved out of `perform_edit`. Both paths call them, so the delicate line-ending and re-indent code exists once.
- A batch with a recovered edit is checked once, after the last edit: if it leaves a parse error that the file did not have, the batch is refused and nothing is written (`edit[i]: the <tier> would leave syntax errors …`). The single path checks each recovered edit; a batch cannot, because a later edit may repair what an earlier one leaves.
- The answer of a batch that recovered an edit is `{"status":"ok","recovered":[{"edit":i,"applied_via":"…"}],"note":"…"}`. An exact batch answers as before.

Not done: the single path still has its own copy of the ladder order, with its per-edit syntax gates. The parity test `a_batch_and_a_single_edit_recover_each_tier_to_the_same_file` fails when one path gains a tier that the other lacks. The escape tiers in a batch do not run `finalize_edit_content` (the repair that decodes over-escaped new text); a single edit does.

## Tests added

In `src/tools/edit_file/tests.rs`:
- `a_batch_edit_applies_an_indentation_only_miss_on_a_rust_file`
- `a_batch_edit_leaves_an_exact_batch_answer_unchanged`
- `a_batch_indentation_miss_is_still_a_miss_on_a_python_file`
- `a_batch_edit_that_matches_two_windows_after_normalization_writes_nothing`
- `a_batch_recovered_edit_that_breaks_the_parse_writes_nothing`
- `a_batch_and_a_single_edit_recover_each_tier_to_the_same_file` (three tiers, single against batch)

Changed: `a_batch_miss_names_the_file_and_the_nearest_content` used an indentation difference to cause a miss. It now uses text that is not in the file, because an indentation difference is recovered.

Four of the six new tests failed before the change, each because the batch reported a miss: the Rust indentation test, the two-windows test, the parse test and the parity test. The Python test and the exact-answer test pin behaviour that stays, so they pass on both sides (the Python test first failed on a bad fixture: a 2-space `old_string` is a substring of an 8-space line; it now uses 10 spaces). `cargo test --lib -- tools::edit_file`: 319 passed, 0 failed, 1 ignored.

## Resume

Run the gate once at integration (`./scripts/gate.sh`), merge `fix/edit-file-batch-recovery`, then `codescout box bugs provenance <entry> <sha>` and close this entry `fixed` once the batch rate falls toward the single rate. Re-run `stale_deep.py` and `stale_retry.py` (attached) on a window that starts after the release.

## Fix provenance

- **SHA:** `062e50d043e7e6e527479e9a1fc9dfbe5206e4d2` (`experiments`)
- **patch-id:** `ff0addbb613bdfd51b8af4f8ff80c5ba8a9422ba`

## Closed

Verified 2026-12-17 on HEAD 0fb7ddf6d: 062e50d04 is in HEAD; the six tests of Tests added run in tools::edit_file::tests and pass in a full nextest --lib run (13210 passed).
