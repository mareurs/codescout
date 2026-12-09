---
kind: entry
status: landed
title: '`edit_file(replace_all=true)` right after an insert rewrote the line inside the helper being introduced, making it call itself'
closed: 2026-11-02
created: 2026-08-06
entry_kind: friction
status_since: 2026-11-02
archived: 2026-11-28
---

### U-37 — `edit_file(replace_all=true)` right after an insert rewrote the line inside the helper being introduced, making it call itself

**Observed:** 2026-08-06, de-saturating `scan_meta.degraded` in
`src/librarian/tools/audit_doc_refs/resolver.rs`.

**Sequence, and the order is the whole bug:**

1. `edit_code(action="insert")` added a helper whose body was
   `ctx.degraded_languages.borrow_mut().push(lang.to_string());` guarded by an
   `if lang != "unknown"`.
2. `edit_file(old_string="ctx.degraded_languages.borrow_mut().push(lang.to_string());",
   new_string="note_degraded(ctx, lang);", replace_all=true)` to convert the two real
   call sites.

Step 2 matched **three** occurrences, not two — the third being the line inside the helper
from step 1. Result:

```rust
fn note_degraded(ctx: &ResolveCtx<'_>, lang: &str) {
    if lang != "unknown" {
        note_degraded(ctx, lang);   // <- unbounded recursion
    }
}
```

**Got:** `cargo check` **passed** — infinite recursion is not a compile error, and clippy's
`only_used_in_recursion` did not fire on this shape either. It surfaced as
`has overflowed its stack / fatal runtime error: stack overflow, aborting` (SIGABRT) in
`resolver_unknown_when_lsp_offline`, i.e. only because a test happened to exercise that
path.

**Severity:** med — no wrong code shipped, but the failure mode is a hard process abort and
the only thing that caught it was test coverage on the affected branch. A helper introduced
on a path with no test would have compiled, passed clippy, and recursed in production.

**Root cause:** `replace_all` is scoped to the file *as it is at that moment*, which
includes anything the previous call inserted. "Replace every call site" and "the helper
contains a copy of the call site" are the same string, and nothing distinguishes them.

**Fix idea, in order of preference:**

1. **Do the `replace_all` FIRST, then insert the helper.** The helper cannot be caught by a
   replace that already ran. Zero tooling changes; purely ordering.
2. Write the helper body differently from the call sites it replaces — here, using a local
   binding or a different receiver expression would have made the strings non-identical.
3. Tool-side: `edit_file` could report the **match count** on `replace_all` ("replaced 3
   occurrences"), which would have made this visible immediately. It currently returns a
   bare `"ok"`, so the caller never learns the arity of what they just did. That is the
   cheap generalisable fix, and it helps every `replace_all` caller, not just this shape.

**Status:** mitigated 2026-11-02 — fix idea (3) is done: `edit_file` with `replace_all` now answers `{"status": "ok", "replaced": N}` (`experiments` at `f77ac83c9`, bug `0a2b075281ab6c82`; four tests and the clean-worktree gate). A three-site edit that was meant as two now shows `replaced: 3`. Ideas (1) and (2) stay discipline: the tool still replaces the helper's own copy. Not re-read in a live call: the running server predates the change.
