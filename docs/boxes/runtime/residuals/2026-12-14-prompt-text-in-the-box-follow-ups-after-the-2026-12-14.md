---
kind: entry
status: open
title: 'prompt text in the box: follow-ups after the 2026-12-14 migration'
created: 2026-12-14
direction: memory-and-surface
entry_kind: residual
log:
- '2026-12-14 open created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
status_since: 2026-12-14
---

The prompt-text-in-the-box project (spec `docs/superpowers/specs/2026-12-13-prompt-text-in-the-box-design.md`) ended on 2026-12-14 with 191 of 266 segments moved. These follow-ups remain; each is small.

**Verified on 2026-12-14**
- `build.rs` never clears `OUT_DIR/prompts` (it only calls `create_dir_all`, `build.rs:208`). A source file dropped from `PROMPT_SOURCES` leaves its assembled copy in an old `OUT_DIR`; a clean build does not.
- No check reads `files/`. A `*.md` that is filed there under a wrong segment name is ignored, and `composition check` stays silent.
- `cli_box::two_skeleton_calls_at_once_leave_one_valid_skeleton` (`tests/cli_box.rs`) failed once in the first `cargo nextest` lane of one of three gates, on a clean checkout, and passed alone 6 times in 6. The failure text is now in bug `2026-11-26-cli-box-two-skeleton-calls-at-once-leave-one-valid-skeleton`, with the likely cause: a refused root-ledger make is read as "the other call made it" only when the ledger already exists (`src/cli/boxes/skeleton.rs`). 150 runs under CPU load did not reproduce it; the fix is the owner's call.

**From the final review of the project, not re-checked**
- The tests of `scripts/prompt-text-to-box.py` assert only the return code on a refusal, not the reason in the message.
- When an `--attach` fails midway, the script gives no line that says which segments were moved and which were not.

**Decided 2026-12-20 (operator):** the proposal `2026-12-14-a-composition-fragment-of-a-reference-document-takes-no-part` is adopted as [[2026-12-20-a-composition-fragment-of-a-reference-document-may-omit-its]]. Next: amend `.codescout/box/templates/context-composition/readme.md:45` so `**Part of:**` is optional for a segment of the three reference documents, then migrate the 68 segments of `iron-laws-detail.md`, `librarian-runtime.md` and `scripting.md` (37, 18 and 13 markers) with `scripts/prompt-text-to-box.py`, and re-run `composition check` and the dump.
