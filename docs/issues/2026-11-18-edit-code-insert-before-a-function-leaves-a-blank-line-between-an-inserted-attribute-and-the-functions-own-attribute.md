---
id: '8c079ea350fba9a6'
kind: bug
status: open
title: 'BUG: edit_code insert before a function leaves a blank line between an inserted attribute and the function''s own attribute'
tags:
- cluster/value-correct-in-a-frame-its-name-does-not-state
opened: 2026-11-18
owner: marius
severity: low
unverified: The root cause was not read in the code. The behaviour was seen four times with one language server (rust-analyzer) and on two files; other languages were not tried.
---

## Summary

`edit_code(action="insert", position="before", symbol=<a function that has attributes>, body="#[cfg(unix)]")` puts the inserted line above the function's attributes, which is right, but it also leaves a blank line after it. An attribute followed by a blank line and then `#[test]` is valid Rust, and rustfmt does not accept it without a change, so the author has to remove the blank line by hand.

## Class fit

The result is correct for an item (a function, a struct) and wrong for an attribute: the tool applies one rule, a blank line after an inserted block, to a body whose shape is not a free-standing item. That is a value that is right in the frame of the call the tool was designed for and wrong in the frame of this one, which is what the class names.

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

Unknown. Not investigated: the tool's insert code was not read.

## Evidence

The four insert calls and the reads of the resulting lines in this session. The reads showed the blank line each time. The rustfmt claim was checked: a file with `#[cfg(unix)]`, a blank line and `#[test]` makes `rustfmt --check --edition 2021` exit 1 with a diff that removes the blank line.

## Hypotheses tried

None yet.

## Fix

Not implemented. A fix would not add the trailing blank line when the inserted body is only attributes, or when the next line is an attribute of the same symbol.

## Tests added

N/A: the bug is open and has no fix yet.

## Workarounds

After the insert, remove the blank line with a single-line `edit_file` replacement (the pair `#[cfg(unix)]` plus blank line plus `#[test]` becomes the two lines).

## Resume

Read the insert path of `edit_code` for the blank-line rule, then add a test that inserts `#[cfg(unix)]` before a function with `#[test]` and asserts the two attributes are adjacent.

## References

- `src/cli/boxes/commit.rs` and `src/lsp/client.rs` at the commits that gated the unix-only tests (`60cd2553d`).
