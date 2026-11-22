---
kind: entry
status: fixed
title: edit_code insert before a function leaves a blank line between an inserted attribute and the function's own attribute
closed: 2026-11-22
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-22 open -> fixed codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
severity: low
status_since: 2026-11-22
unverified: 'RESOLVED: the cause is the unconditional blank line for before, read in the code. Not run: an insert through rust-analyzer on a rebuilt binary, and any language other than the attribute, decorator and doc-comment forms tested on the decision function.'
---

## Summary

`edit_code(action="insert", position="before", symbol=<a function that has attributes>, body="#[cfg(unix)]")` puts the inserted line above the function's attributes, which is right, but it also leaves a blank line after it. An attribute followed by a blank line and then `#[test]` is valid Rust, and rustfmt does not accept it without a change, so the author has to remove the blank line by hand.

## Symptom (Effect)

Observed four times on 2026-11-18, each time on a test function of `src/cli/boxes/commit.rs` and `src/lsp/client.rs`:

```
    #[cfg(unix)] // a symbolic link needs the unix `symlink` call
<blank line>
    #[test]
    fn a_symbolic_link_is_refused_and_so_is_a_missing_file() {
```

The body had a trailing newline in one call and none in the others; the blank line appeared in both.

## Reproduction

On any Rust file with a function that carries `#[test]`: `edit_code(action="insert", position="before", symbol="tests/<test fn>", path=..., body="#[cfg(unix)]")`, then read the lines around `inserted_at_line`.

## Environment

codescout 0.15.0 on `experiments` at `830137b4c`, Rust, rust-analyzer as the language server, 2026-11-18.

## Root cause

`do_insert` (`src/tools/symbol/edit_code.rs`) pushed a blank line after the inserted body whenever `position` was `before`, in two places: the line list and the `reassemble` closure. Read in this session; the language server does not take part. Measured by reading the code, not by a run.

## Evidence

The four insert calls and the reads of the resulting lines in this session. The reads showed the blank line each time. The rustfmt claim was checked: a file with `#[cfg(unix)]`, a blank line and `#[test]` makes `rustfmt --check --edition 2021` exit 1 with a diff that removes the blank line.

## Hypotheses tried

None yet.

## Fix

`blank_follows_insert` (`src/symbol/edit.rs`) decides the blank line for both places. For `before` it returns false when the body holds only attribute (`#[`), decorator (`@`) and doc-comment (`///`) lines. A multi-line attribute keeps the blank line. `after` is unchanged.

## Tests added

`a_body_of_attributes_only_is_not_cut_from_the_symbol_it_precedes`, `a_body_with_code_or_nothing_still_gets_a_blank_line_before_the_symbol` and `after_gets_a_blank_line_only_when_the_next_line_holds_text` in `src/tools/symbol/tests.rs`. A mutation that always returns true fails the first. They test the decision function, not an insert through rust-analyzer.

## Workarounds

After the insert, remove the blank line with a single-line `edit_file` replacement (the pair `#[cfg(unix)]` plus blank line plus `#[test]` becomes the two lines).

## Resume

none. The fix reaches the installed binary at the next `./scripts/rb.sh`; an insert through rust-analyzer on a rebuilt binary is not run yet.

## References

- `src/cli/boxes/commit.rs` and `src/lsp/client.rs` at the commits that gated the unix-only tests (`60cd2553d`).

## Fix provenance

- **SHA:** `75dd25e82` (`experiments`)
- **patch-id:** `0b831fbb0332cc7be9ff1fbee19616bdbc7ef95e`
