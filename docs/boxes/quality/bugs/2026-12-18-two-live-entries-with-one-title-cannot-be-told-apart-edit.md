---
kind: entry
status: fixed
title: 'Two live entries with one title cannot be told apart: edit, close and retitle by exact key are all refused, and the refusal names those same remedies'
closed: 2026-12-18
created: 2026-12-18
entry_kind: bug
log:
- '2026-12-18 open created codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-18 open -> fixed codescout:53442150-b8fe-42da-8e11-5db8672645c2'
related:
- '2026-12-17-box-edit-refuses-an-entry-by-its-exact-key-when-an-older'
severity: med
status_since: 2026-12-18
---

**Symptom:** a collection holds two live entries with the title `dup title`. Every write to either one is refused, even by its exact key: `close 2026-12-02-b dropped` and `edit 2026-12-02-b --title renamed` both answer "NOT DONE — the entry 2026-12-02-b has the title \"dup title\", which 2026-12-01-a also has: a write finds its entry by title, so it would not reach 2026-12-02-b; retitle or close all but one of them so that the title names one entry". Retitling and closing are exactly the calls it refuses, so only a hand edit of the file gets out.

**Reproduction (2026-12-18, scratch `git init` repo):** a ledger `k/k` with statuses `{open: open, dropped: terminal}`, two entries `2026-12-01-a.md` and `2026-12-02-b.md` with the same title; run the two calls above.

**Cause:** `src/cli/boxes/write/rewrite.rs` (around lines 640-668) refuses any write to an entry whose title another entry holds, because the write path finds its entry by title.

**Fix shape:** accept an exact key, at least for `--title` and `close`, so the remedy the refusal names can run.

**Friction:** [[2026-12-17-box-edit-refuses-an-entry-by-its-exact-key-when-an-older]].

## Closed

34ba61ebf: a box write finds its entry by exact key first (find_entry), and the CLI write path gives the box functions the key, so each of two live entries of one title is reachable; only an archived entry is refused. Verified 2026-12-18 with the released binary in a scratch repo: `edit 2026-12-02-b --title renamed` and `close 2026-12-01-a dropped` each wrote only the entry named.
