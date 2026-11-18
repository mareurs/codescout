---
id: '1e05f4a3bb804f98'
kind: bug
status: open
title: 'BUG: edit_code rename and references sweep the project root, so an edit in a linked worktree meets the main checkout''s copy of the same file and the reply says INCOMPLETE when nothing is missing'
owners:
- marius
tags:
- cluster/unclassified
- lsp
- worktree
opened: 2026-11-18
severity: medium
unverified: The cause of the references warning is inferred from its message, not from its code. The false-negative case (a real miss inside the worktree) was not tested. Seen once per tool, on one worktree.
---

# BUG: edit_code rename and references sweep the project root, so an edit in a linked worktree meets the main checkout's copy of the same file and the reply says INCOMPLETE when nothing is missing

## Summary

With the main project active, `edit_code(action="rename", path=".worktrees/<wt>/…")` renames every occurrence in the worktree file through the language server, then answers `status: incomplete` and "they will not compile". The text sweep that follows the rename walks the project root. It finds the main checkout's copy of the same relative path, which the language server did not edit, and counts it as a source file that still names the old symbol. `references` printed the same kind of false warning. Found 2026-11-18 while checking the worktree routing fix (`e0e36385bef18e11`), in a scratch worktree.

## Class fit

No class in the part of the roster that was readable describes this defect, so the tag is the sanctioned escape hatch. The nearest class is a value right in one frame and read in another: the language server worked in the worktree root, and the sweep checked the project root. The roster was read only to line 500 of 936, so whether it fits was not decided.

## Symptom (Effect)

```
edit_code(action="rename", symbol="function_f_in", new_name="function_f_in_renamed",
          path=".worktrees/lsp-edit-check-20261118/src/tools/symbol/worktree_routing_tests.rs")
-> status "incomplete", files_changed 1, total_edits 5
   completeness_warning: "the LSP resolved no reference outside the declaration file, so only that
   file was renamed — but `function_f_in` appears as a whole word in 1 other source file(s):
   src/tools/symbol/worktree_routing_tests.rs ..."
   verify_hint: "INCOMPLETE: ... they will not compile."
```

What is true: `git diff --stat` in the worktree showed 5 insertions and 5 deletions in that one file, so all five occurrences were renamed. The main checkout's file was untouched (`git status` empty, five occurrences of the old name). The "other source file" is that main copy.

`references(symbol="function_f_in", path=<the same file>)` returned the 5 correct places in the worktree file and this warning: "LSP returned 0 references outside the definition file, but `function_f_in` appears as a whole word in 1+ other source file(s) (e.g. src/tools/symbol/worktree_routing_tests.rs)", the path again relative to the main checkout.

## Reproduction

1/1 for each tool, on a server whose binary was built after `64105b3e1`, with the main project active and a linked worktree under `.worktrees/` that holds a file whose relative path also exists in the main checkout (any worktree of this repository does). Call `edit_code(action="rename")` or `references` on a symbol defined and used only in that worktree file.

## Environment

Linux, Claude Code, `target/release/codescout` built 2026-11-18 12:52, worktree at `f25086214`.

## Root cause

Established in the code, `src/tools/symbol/edit_code.rs`: the rename arm takes `root` from `require_project_root_for(ctx.workspace_override)` (line 855) and runs `text_sweep(&root, …)` (lines 1057 to 1061) and `text_sweep_in_files(&root, …)` (line 1127) with it. The comment at line 1117 says `text_sweep` skips the files the language server edited. Those are the worktree's absolute paths, so the main checkout's copy is not skipped. A second sweep at lines 1441 to 1447 uses the same project root.

Not established: that `references` has the same cause. Its code was not read; only its message shape and the main-relative path point there.

## Evidence

- The two replies above, 2026-11-18, from a scratch worktree that was removed afterwards.
- `git diff --stat` in the worktree (5 and 5) and `git status --short` for the same path in the main checkout (empty).
- Seen alongside and not filed here: the first `call_graph` call on a server that was still loading answered `0 edges` with no notice; the same call after the load answered 4 edges.

## Hypotheses tried

- The sweep never walks the worktree's other files, so a real miss in the worktree would be invisible: not tested.

## Fix

N/A. Direction: give the sweep the root of the server that did the edit, `util::path_security::lsp_root_for(&root, &full_path)`, as the routing fix does for the language server.

## Tests added

N/A.

## Workarounds

For a path under `.worktrees/`, ignore the completeness warning and check with `git diff` in the worktree and a build. Do not "fix" the file the warning names: it is the main checkout's.

## Resume

1. Read the text scan of `references` and confirm or refute the same cause.
2. Write a failing test: a rename in a linked worktree, with a same-named file in the main checkout, must answer `ok`.
3. Fix the sweep root, then check the false-negative case (a real miss inside the worktree).

## References

- `docs/issues/2026-11-18-documentsymbol-is-null-for-a-file-in-a-linked-worktree-because-the-main-rust-analyzer-excludes-dot-worktrees.md` (`e0e36385bef18e11`), fixed in `64105b3e1`
- `src/tools/symbol/edit_code.rs`, `src/symbol/edit.rs`
