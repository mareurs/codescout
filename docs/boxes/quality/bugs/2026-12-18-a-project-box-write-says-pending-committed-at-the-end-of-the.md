---
kind: entry
status: fixed
title: 'A --project box write says ''pending: committed at the end of the turn'', but no Stop hook flushes a project other than the cwd''s, so the entry stays uncommitted'
closed: 2026-12-18
created: 2026-12-18
entry_kind: bug
log:
- '2026-12-18 open created codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-18 open -> fixed codescout:53442150-b8fe-42da-8e11-5db8672645c2'
related:
- '2026-12-18-a-project-write-says-pending-committed-at-the-end-of-the'
- '2026-12-18-a-read-only-box-collection-help-verb-call-sweeps-and-commits'
severity: med
status_since: 2026-12-18
unverified: the hook path (box-flush-stop.mjs checkouts(cwd)) was read by a triage agent, not by the filer
---

**Symptom:** a session whose cwd is another repository writes into this one with `codescout box --project <root> ...`. The answer is `PENDING` (`src/cli/boxes/record.rs:25`): "pending: committed at the end of the turn (codescout box flush)". The companion Stop hook (claude-plugins `codescout-companion/hooks/box-flush-stop.mjs`) flushes only the checkouts of the cwd's repository, so the write is not committed at the end of the turn. It stays untracked until a later sweep of a dead session commits it under another session's call.

**Evidence (2026-12-18):** two untracked entries of `quality/frictions` in the main checkout still had batch files in `.codescout/box/state/batched/`; both sessions ran with their cwd in another repository of this machine. A later read-only `help` call swept one of them (the friction `2026-12-18-a-read-only-box-collection-help-verb-call-sweeps-and-commits`).

**Fix shape:** S: when the target root is not the cwd's repository, the answer names `codescout box --project <root> flush` in place of the end-of-turn promise. M: the Stop hook also flushes the foreign roots this session wrote to.

**Frictions:** [[2026-12-18-a-project-write-says-pending-committed-at-the-end-of-the]], [[2026-12-18-a-read-only-box-collection-help-verb-call-sweeps-and-commits]].

## Closed

Fixed in 7174b1d4b and e7f21475e (merged 16e67ac12): a write into another repository names codescout box --project <root> flush, for door verbs and script verbs. A linked worktree keeps the plain line.
