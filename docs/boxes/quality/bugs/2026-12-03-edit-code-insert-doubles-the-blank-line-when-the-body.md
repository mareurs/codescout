---
kind: entry
status: fixed
title: edit_code insert doubles the blank line when the body already ends with one; blank_follows_insert never reads the last line of the body
closed: 2026-12-03
created: 2026-12-03
entry_kind: bug
log:
- '2026-12-03 open created codescout:af8b5f36-00af-4fbe-a91b-9d57902ffc79'
- '2026-12-03 open -> fixed codescout:af8b5f36-00af-4fbe-a91b-9d57902ffc79'
severity: low
status_since: 2026-12-03
---

## Summary

`edit_code(action="insert")` adds a blank line of its own between the new code and the next item. When the `body` already ends with a blank line, the file gets two blank lines, and `rustfmt` removes one. The start of the body is handled (`blank_precedes_insert` adds none when the body opens with a blank line); the end is not (`blank_follows_insert` never reads the last line of the body). The tool should do what the agent meant: the agent wanted one separator.

Known as a friction since 2026-11-22: [[2026-11-22-edit-code-insert-before-or-after-a-symbol-leaves-a-stray]]. This entry adds the reproduction, the cause and the fix site.

## Symptom (Effect)

`./bundled/fmt-mine.sh --check` reports a removed blank line after each insert whose body ended with a blank line. Seen on 2026-12-03 in `src/cli/boxes/read.rs` (2 places), `src/librarian/lifecycle/write/tests.rs` and `src/usage/db.rs:2259`. Each of those inserts passed a body that ended with an empty line. The write itself reports `status: ok`, so nothing tells the caller.

## Reproduction

A scratch crate outside the repository (`Cargo.toml` plus `src/lib.rs` holding `fn first() {}`, a blank line, `fn second() {}`), called with `workspace` set to the crate:

1. `edit_code(action="insert", position="after", symbol="first", body="fn inserted_a() {}")` gives `first`, blank, `inserted_a`, blank, `second`. Correct.
2. The same with `body="fn inserted_b() {}\n\n"` (a body that ends with a blank line) gives `first`, blank, `inserted_b`, blank, blank, `second` (`cat -A` shows `$` `$` `$` after `inserted_b`). `rustfmt --check` exits 1 and removes one of them.
3. `position="before"`, `symbol="second"`, `body="fn inserted_c() {}\n\n"` gives the same two blank lines before `second`.

## Environment

HEAD `78b614764`, 2026-12-03, Rust files, top-level symbols. Not tested: Python or other languages, a body with attribute lines, an insert into an `impl` block.

## Root cause

`src/tools/symbol/edit_code.rs`, `do_insert` (`reassemble`): the body is split with `lines()`, so a trailing blank line stays as a last element `""`. `blank_precedes_insert` (`src/symbol/edit.rs:683`) returns false when `code.first()` is blank, as its doc comment says. `blank_follows_insert` (`src/symbol/edit.rs:664`) looks only at the first text line (`before`) or at `next` (`after`), never at `code.last()`. It returns true, `do_insert` pushes `""`, and the file holds the body's blank line plus this one.

## Evidence

The three `cat -A` results above, the `rustfmt --check` diff of case 2, and the two function bodies read at the lines named in Root cause.

## Fix

Not made. In `blank_follows_insert`, return false when `code.last()` is blank (the mirror of the `first()` test in `blank_precedes_insert`). The alternative is to trim the trailing blank lines of `code` once in `do_insert`, which also covers a body that ends with several.

## Tests added

None. A test would insert `"fn x() {}\n\n"` before and after a symbol and assert exactly one blank line on each side; it must fail without the fix.

## Workarounds

End the `body` without a blank line.

## Resume

Write the failing test, make the one-line change in `blank_follows_insert`, run `./scripts/gate.sh`. Then close the friction above as superseded by this bug, or fixed with it.

## Closed

Fixed in 3059cc555: blank_follows_insert returns false for a body with text that ends in a blank line. Test: a_body_that_ends_with_a_blank_line_has_its_separator_already.
