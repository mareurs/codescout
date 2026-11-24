---
kind: entry
status: open
title: 'Box template bundles: review findings deferred at the merge of 2bf19b41b'
created: 2026-11-24
entry_kind: note
log:
- '2026-11-24 open created codescout:b93b94fc-25c1-47de-aa74-0d437673c264'
status_since: 2026-11-24
topics:
- box-templates
---

Merged on 2026-11-24 as 2bf19b41b (10 commits). Spec: docs/superpowers/specs/2026-11-24-box-template-bundles-design.md. Plan: docs/superpowers/plans/2026-11-24-box-template-bundles.md. This is Part 1. Part 2 (the recon bundle and its migration, in claude-plugins) is a separate plan.

**Not run:** the three heavy Python suites never ran under `--import-mode=importlib` (this machine has no torch and no sklearn). They import only the standard library and load their modules by path. CI job `python-heavy` covers them; read its result once.

**Decided by the controller on the operator's word "you choose" (follow-up change):** (1) a template folder without `readme.md` is listed as broken with its remedy; (2) `box new <name>` with no template of that name and a `./<name>/readme.md` reads the folder as the template and says so in one line.

**Deferred Minor findings** (each judged "can wait" by the final review):
- Runner: sibling suites load twice, as separate modules, under importlib mode plus `PYTHONPATH=<root>/tests` (latent: no test patches a sibling's globals).
- `test_box_verbs_have_tests.py`: the root-verb test never plants its test file to show acceptance.
- `schema.rs`: the `parse_count` doc says "the two count keys" and has four callers; `template_version` without `template` shows no version in the text open view; the `template_version` test has no float and no above-u32 case.
- `templates.rs`: `a-b.py` and `a_b.py` share `test_a_b.py` and both are accepted; `list_bundle` has no cap on depth or size; with a broken `notes/` and a stray `notes.md`, the stray is named first.
- `new.rs`: `Refusal {reason, key_space_hint}` duplicates `write::Refusal` (`write.rs:86`, `refused()` at `write.rs:147`): reuse it. A verb name with a control character: refuse it in `read_bundle`, in place of naming the scripts folder in the commit line. `with_remedy` treats any "; " in a reason as a remedy. The test "a broken entry claims a name" is written twice (`by_name`, `refuse_a_clash`). `check_box_is_free` reports a link or file at the box folder as "holds files". A key held by a box of another lifecycle folder is found only by the door, after the copy (the undo handles it). No CLI test of the "; also remove <paths> by hand" clause. No test for a dangling link among the folders of the copy. A repository template folder that is a link is named by the link in `load` and by the target in the path form. The key check drops the `KeyError` text. `new.rs` has about 850 production lines: split the copy and undo unit into `copy.rs` when a second writer of bundle files appears.
- Text: `src/main.rs:254` (the `--help` of `box new`) names the path form but not the copy of verbs and tests; `.codescout/harness.md:34` does not say that a good folder of the same name stays the template; "Making a box" lists steps where a goal and a done-condition would cost fewer bytes (IRON LAWS 4 and 7).
- Tests: the visible skip of the traveling test is `eprintln!`, which libtest and nextest hide on a pass (the same blind spot as `tests/cli_py.rs:2282` and others); `starts_with("1 passed")` accepts "1 passed, 1 skipped".
- The door's own leftovers on a full disk or a failed take-back (a partial readme, or a stale catalog row); the door's message says to delete the readme.

**For Part 2:** a bundle that sits in a repository outside `.codescout/templates` has its `readme.md` indexed as a document under its folder name, so a box of the same key is refused after the copy (the copy is undone). A recon bundle kept in claude-plugins would hit this: keep it under `.codescout/templates`, or name the box differently.
