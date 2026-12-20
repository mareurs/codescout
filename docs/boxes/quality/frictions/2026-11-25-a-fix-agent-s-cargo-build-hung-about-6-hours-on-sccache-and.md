---
kind: entry
status: wontfix
title: A fix agent's cargo build hung about 6 hours on sccache, and a peer's uncommitted file broke split tests mid-run
closed: 2026-12-20
created: 2026-11-25
entry_kind: friction
friction_kind: other
log:
- '2026-11-25 inbox created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
- '2026-12-20 inbox -> wontfix codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
session: 72b5fd28-6ef7-470e-a187-fd7e23bdd49d
severity: low
status_since: 2026-12-20
tool: run_command
---

## Evidence (auto)

- row 455404 · call:box laws/add · - · 2026-11-25 10:05:02.056 · exit code 2: a live entry holds the same anchor: `git-check-ignore-v-prints-a-row-for-a-negated-rule-so-a-row` (`git check-ignore -v prints a row for a negated rule, so a row is not a verdict`) alread
- row 455381 · call:box bugs/add · - · 2026-11-25 10:03:58.969 · exit code 2: a live entry holds the same anchor: `2026-11-25-a-refused-add-kind-memory-on-a-hand-written-readme-restores` (`A refused add --kind memory on a hand-written readme restores the content bu
- row 455377 · call:box bugs/add · - · 2026-11-25 10:03:51.297 · exit code 2: a live entry holds the same anchor: `2026-11-25-promote-of-an-entry-that-the-target-splits-under-entry-cap` (`promote of an entry that the target splits under entry_cap prints a commit li
- row 455376 · call:box bugs/add · - · 2026-11-25 10:03:51.149 · exit code 2: a live entry holds the same anchor: `2026-11-25-a-link-written-with-the-box-dir-prefix-is-neither-rewritten` (`A link written with the box-dir prefix is neither rewritten by promote nor r
- row 455375 · call:box bugs/add · - · 2026-11-25 10:03:51.000 · exit code 2: a live entry holds the same anchor: `2026-11-25-show-section-also-prints-the-whole-files-block-of-the-entry` (`show --section also prints the whole files block of the entry`) already anch

## Closed

Not reproduced and no detail: the body holds only unrelated auto-evidence rows. 764ea2d0a (slot-pool.sh:1094 `sccache_server_fix`) fixes a different sccache failure (a dead TMPDIR makes compiles fail; it does not hang); no hang mechanism is established. Re-open with the command, the process list and a stack.
