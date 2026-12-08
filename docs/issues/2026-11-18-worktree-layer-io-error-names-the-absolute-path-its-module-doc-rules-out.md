---
status: fixed
opened: 2026-11-18
closed: 2026-12-08
severity: low
owner: marius
related: []
tags:
- cluster/doc-contradicted-by-code
kind: bug
unverified: 'RESOLVED 2026-12-08. Fix and regression assertion verified in experiments source. Was: The error text was read from code (src/librarian/derived/worktree.rs:276 and src/librarian/read_door.rs:430-437), not provoked at runtime; no test reads the message of a working-tree I/O failure.'
---

# BUG: a working-tree read error of the derived layer names the absolute path that the module doc says no error holds

## Summary

`read_present` in `src/librarian/derived/worktree.rs` turns a read-door I/O error into `bail!("reading {rel_path} in the working tree: {e}")`. The door's I/O error text begins with the absolute path of the file, so the error names an absolute path. The module doc of the same file says "Nothing here puts an absolute path into an error or a stored value: a failure names the repository-relative path."

## Class fit

The trait is a document that states a behaviour the code contradicts: the module doc of `worktree.rs` rules out an absolute path in any error, and one error of the same file holds one. It differs from the class's usual member: the prose was not true when written. The doc line and the `bail!` arrived in the same commit, `361f2ee20`, two weeks after `d1b47ab5b` made the read door's I/O errors carry the path. The doc rests on what a plain `std::fs` error holds (no path), not on what the door's error holds.

## Symptom (Effect)

Not observed at runtime. From the code, a working-tree markdown file that the door opens and the OS then refuses (for example a permission error) fails the layered refresh with a text of this shape:

```text
reading docs/a.md in the working tree: /abs/path/to/checkout/docs/a.md: Permission denied (os error 13)
```

## Reproduction

Not yet reproducible by a test — best lead: in a linked or main checkout with the derived index, change a tracked markdown file in the working tree, `chmod 000` it, and run a codescout read that refreshes the derived index (`reader::open_fresh` → `update_with_working_tree`). Read the error text.

## Environment

Branch `feat/e4b1-refresh-20261117` (E4b-1), base `afacd53bc`. Unix (the permission repro); the text shape is the same on every platform.

## Root cause

- `src/librarian/read_door.rs:430-437` `io_at` wraps every OS error of `read_verified` as `ReadError::Io(std::io::Error::new(e.kind(), format!("{}: {e}", path.display())))`, with the absolute path the caller passed.
- `src/librarian/derived/worktree.rs:276` formats that error into the refresh's error: `Err(ReadError::Io(e)) => bail!("reading {rel_path} in the working tree: {e}")`.
- `src/librarian/derived/worktree.rs:33-34` states the opposite.

The refusal arm two lines below (`worktree.rs:277-283`) drops the door's message for the same reason, so the I/O arm is the one place that keeps it.

Inferred from src/librarian/derived/worktree.rs:276 and src/librarian/read_door.rs:434 — not measured.

## Evidence

```rust
// src/librarian/derived/worktree.rs:33-34
//! Nothing here puts an absolute path into an error or a stored value: a failure names the
//! repository-relative path.

// src/librarian/derived/worktree.rs:276
        Err(ReadError::Io(e)) => bail!("reading {rel_path} in the working tree: {e}"),

// src/librarian/read_door.rs:430-437
fn io_at(path: &Path) -> impl Fn(std::io::Error) -> ReadError + '_ {
    move |e| {
        ReadError::Io(std::io::Error::new(
            e.kind(),
            format!("{}: {e}", path.display()),
        ))
    }
}
```

`git log -S` (2026-11-18): the doc line and the `bail!` both come from `361f2ee20` (2026-11-16); `io_at` from `d1b47ab5b` (2026-11-02).

## Hypotheses tried

N/A — the mechanism is read from code; nothing was tried yet.

## Fix

Not done; filed during the E4b-1 fix wave, which leaves the code as it is. A likely fix: format only the kind, `bail!("reading {rel_path} in the working tree: {}", e.kind())`, as `seed.rs` does for its own I/O errors, and add a test that provokes the error (a working-tree file the OS refuses to read) and asserts that the text holds `rel_path` and not the checkout root.

## Tests added

None yet: the bug is filed, not fixed.

## Workarounds

None needed for function: the refresh fails either way and the next one retries. The text only shows a path of the user's own machine.

## Resume

Change `src/librarian/derived/worktree.rs:276` to format `e.kind()` instead of `e`. Add a unix test in `src/librarian/derived/worktree.rs` tests: a committed `docs/a.md`, changed in the working tree and set to mode 000, then `update_with_working_tree`; assert the error contains `docs/a.md` and not the checkout's absolute root. Skip the assert when the tests run as root (mode 000 does not stop root).

## References

- `src/librarian/derived/worktree.rs` (module doc, `read_present`)
- `src/librarian/read_door.rs` (`io_at`, `ReadError`)
- `docs/issues/archive/2026-11-02-doc-by-id-fails-with-a-bare-enoent-when-the-catalog-row-points-into-a-removed-worktree.md` (why `io_at` puts the path in the text)
- The E4b-1 whole-branch review (plan E4b-1, the derived refresh), Task 7 minor 7, kept in the branch's SDD ledger

## Triage (2026-12-08)

Verified on `experiments`: `read_present_with` strips the read door's absolute-path prefix while keeping the repository-relative path and the OS error. The fix adds a mode-000 directory-move regression assertion that the error does not name the checkout root.

## Fix provenance

- **SHA:** `06e70ab0dda263dd258297235cc858e82edb4bab` (`experiments`)
- **patch-id:** `db42f64b9c4109726ecd2c3953da113506973a65`
