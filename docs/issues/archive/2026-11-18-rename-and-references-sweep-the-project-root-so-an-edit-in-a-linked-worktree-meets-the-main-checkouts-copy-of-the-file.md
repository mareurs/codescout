---
id: '1e05f4a3bb804f98'
kind: bug
status: fixed
title: 'BUG: edit_code rename and references sweep the project root, so an edit in a linked worktree meets the main checkout''s copy of the same file and the reply says INCOMPLETE when nothing is missing'
owners:
- marius
tags:
- cluster/unclassified
- lsp
- worktree
closed: 2026-11-18
opened: 2026-11-18
severity: medium
unverified: The live check ran on two scratch worktrees, one for `references` and `rename`, one for `remove`; the glob shapes of the overview are not covered. The gate ran before the last rebase, which added one commit that changes a memory file, and was not repeated. Not pushed.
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

Landed on `experiments` as `746aeb8b0` on 2026-11-18, by fast-forward from branch `fix/sweep-root-20261118`.

`text_sweep_in_tree(display_root, walk_root, …)` walks one tree and shows the paths relative to another; `text_sweep` calls it with the same root twice. `rename`, `remove` and `AttemptEnv::scan` (the corroboration scan of `references`) walk `lsp_root_for(project, edited file)` and keep the paths relative to the project, so a path copied from a reply names the worktree's file and not the main checkout's.

The gate was green on the tree before the last rebase. That rebase added one commit, which changes one memory file, and the gate was not run again on it.

Not changed: `text_sweep_in_files` (it takes absolute paths and needed no change), `audit_doc_refs`, and the hint text "Retry shortly".

## Fix provenance

- **SHA:** `746aeb8b0` (`experiments`)
- **patch-id:** `88be6dd9687f`

## Tests added

- `tools::symbol::sweep_root_tests`, 5 tests: a rename in a worktree is `ok` when the main checkout names the symbol; a rename in a worktree names the worktree's own file by its project-relative path; a rename in the project still reports a file of the project; a remove in a worktree does not warn about the main copy; a remove in a worktree reports a caller left in the worktree.
- `tools::symbol::references_settle_tests`, 2 tests: the main checkout's copy is not offered as a use in another file; a use in the worktree is named by its project-relative path.

Each positive test failed first for the stated reason (the main copy named, `incomplete` where `ok` was expected, the worktree's file missing). Gate green on 2026-11-18: FMT, CLIPPY, LEAN, DEFAULT, python light. `result_caps` passes with the `cap-class` annotation moved into `text_sweep_in_tree`.

## Workarounds

For a path under `.worktrees/`, ignore the completeness warning and check with `git diff` in the worktree and a build. Do not "fix" the file the warning names: it is the main checkout's.

## Resume

1. Done 2026-11-18, with the binary built at 14:00 (`target/release/codescout`): on a scratch worktree of `b5fb604f2`, `references` raised no warning when the main checkout alone named the symbol, and named the worktree's own file by its project-relative path when that file mentioned it; `edit_code(rename)` answered `incomplete` with only that file listed. Not re-checked: the glob overview. `remove` was checked live later on 2026-11-18 with the binary built at 18:50, on a fresh worktree of `1b45294c1` with the main checkout as the project: removing a function in the worktree's `src/lsp/client.rs` gave `remaining_references` that named only `.worktrees/probe-live-20261118/src/lsp/client.rs` (line 1858). The name existed only in the worktree, so a sweep of the main tree would have found nothing; the report shows the sweep walked the worktree.
2. The scan also runs once per call over the worktree's tree, which adds to the cost of a worktree server (bug [[2026-11-22-the-language-server-a-linked-worktree-gets-answers-its-first]]).

## References

- `docs/issues/2026-11-18-documentsymbol-is-null-for-a-file-in-a-linked-worktree-because-the-main-rust-analyzer-excludes-dot-worktrees.md` (`e0e36385bef18e11`), fixed in `64105b3e1`
- `src/tools/symbol/edit_code.rs`, `src/symbol/edit.rs`
