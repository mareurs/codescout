---
kind: entry
status: fixed-verified
title: box new in a fresh repository is refused until the derived-index line is committed by hand, then leaves the lock files untracked
closed: 2026-12-30
created: 2026-11-29
entry_kind: friction
friction_kind: other
log:
- '2026-11-29 inbox created codescout:d81e4594-6bf9-4133-a41a-9db16f08af9f'
- '2026-12-30 inbox -> fixed-verified codescout:e6292c59-ac37-453e-a513-740893e6257f'
session: d81e4594-6bf9-4133-a41a-9db16f08af9f
severity: low
status_since: 2026-12-30
tool: box
---

2026-11-29, a fresh `git init` repository (`../consumer`), `codescout box new --project ../consumer <template> consumer/design`:

1. First call: `NOT DONE — this checkout has not opted in to the derived index … commit the line /.codescout/derived.db* in its root .gitignore, then repeat the call`. One refused call and a manual `.gitignore` commit.
2. The second call succeeded and added `.hidden/` to `.gitignore` by itself, so the verb can edit `.gitignore`; it did not add the derived-index line it had just required.
3. After the first entries, `git status` showed `.codescout/` untracked: `checkout.lock`, `checkout.lock.holder`, `write.lock`, `write.lock.holder`. codescout keeps them out of its own repository by hand (`.gitignore` lines 139-148).

Expected (Iron Law 6, lenient): the first box write in a fresh checkout adds the derived-index line and the lock-file lines to `.gitignore`, as it already does for `.hidden/`, and says so in one line.

Also: `codescout box frictions note` refuses `--text body -`, which every other box verb takes; the help card shows `--body` or JSON on stdin.

## Now

The secondary `frictions note` report, also filed as [[2026-12-01-frictions-note-refuses-text-body-the-body-flag-that-every]], is addressed by `0166195f0` (patch-id `4dc8bdb55df73d5d501a61ae148fdc2ee5ec6b34`). With `--title` and `--tool`, use `--text body -` for standard input or give a UTF-8 file as the source. The existing inline and JSON forms are covered by the same test suite.

In a temporary checkout the verb filed the expected multiline body from each source, including a relative filename with spaces. The collection tests and `scripts/gate.sh --check` passed.

`box new` now names the local lock files that Git sees as untracked. The note points to path-scoped staging. In a separate temporary checkout the emitted commands committed the two readmes and the `.hidden/` rule while all four locks stayed untracked. A second run with effective local excludes omitted the note. Both Rust configurations in `scripts/gate.sh --check` passed. Fix `f3c643d8d` (patch-id `d68cef5dcf84869a79b6292c3c86938662671232`).

Activation owns the lock-file excludes under [[2026-11-21-a-make-in-a-fresh-repository-leaves-codescout-write-lock-and]]. The index opt-in still requires a committed root `.gitignore` line and the regression test checks that a refusal leaves no lock files.

## Now

Re-measured 2026-12-18, part fixed. Fixed: box new names untracked local lock files (f3c643d8d, src/cli/boxes/new.rs:1230), and frictions note takes --text body SOURCE (0166195f0; 14 'unrecognized arguments' errors before, 0 after). Still open, the main ask: in a fresh git repository with one empty commit, the installed binary bb40a5ffc answers 'codescout box new --project <dir> adr consumer/design --title T' with 'NOT DONE — this checkout has not opted in to the derived index ... commit the line /.codescout/derived.db* in its root .gitignore, then repeat the call' (exit 2). The first box write does not add the line itself.

## Closed

Fixed on branch bare-box-no-writes by 6ceabef79 (patch-id 07c7ee9bfdb4b87be20bc7b1415963f8d770b9d9), 4ddf7fb6b (patch-id 628d405945854dc68a8328510fa0acff900284b0), d1a2766d4 (patch-id e8276d51253a53377fb94bd865963cb2737ec5bf) and the tests of 6d041c16c (patch-id 60ff5e0d4345c058a2a80174945009442914a4ef). In a fresh git repository where no server ran, the first `box add` or `box new` succeeds in one call: it adds `/.codescout/derived.db*` to the root `.gitignore`, says so in one line, and its commit lines take the file. The CLI writes the lock files and the derived index into `info/exclude`, so `git status` lists none of them. A refused call leaves nothing. Verified with a live run of the debug binary in fresh repositories, 16002 of 16002 tests, clippy in both configurations and two independent reviews. A write to a box that exists already in a repository without the line is still refused with the line to add: that is the rule of the skeleton spec, Amendment 2026-12-30.
