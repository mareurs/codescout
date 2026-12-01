---
kind: entry
status: live
title: Who staged this blob on a shared checkout?
tags:
- probe
created: 2026-11-26
entry_kind: probe
log:
- '2026-11-26 live created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
source: docs/PROBES.md, standalone scripts table
status_since: 2026-11-26
topics:
- provenance
---

**Measures:** **Who staged which blob** on a shared checkout — one row per staging event, keyed by `sessionId`, blob, path and route. This is the index's *ownership record*, and the only positive answer to *"was that content mine, and had I staged it?"*

**Run:** `grep '^<sessionId>' .git/session-stage-log` for one session's rows. For one PATH, key on its **staged blob**, never the path: `b=$(git ls-files -s -- <path> \| awk '{print substr($2,1,8)}'); grep "$b" .git/session-stage-log`. The script stays where it is: it is a git hook that `scripts/install-hooks.sh` installs.

**Know before you run it:** **It answers by TWO independent keys, which is what lets it settle a dispute instead of restating a belief** — and it is the instrument nobody reaches for. Measured 2026-09-02: three sessions spent an evening reconstructing "was that content staged?" from what each *remembered doing*; one could not answer from its own side at all, one inferred correctly, one would have quoted its own tool history. The log answered it in one call. Nothing points at it — not the `unreviewed-content` hook's remedy text, not `CLAUDE.md` § *Reaching a Peer Session*, and until this row not this page: **the index has a recorded owner and no read surface said so.** *Know the shape before you read it:* it records **staging**, never committing, so a file captured straight from the **worktree** has no row for its author — **absence of a row is the signal, and it looks identical to not having looked**. That absence is exactly what settled `docs/boxes/quality/bugs/2026-12-01-a-peer-session-s-commit-captured-this-session-s-in-flight.md` § *Instance 7*: the victim held exactly one row for the disputed file, whose blob matched its own *later* commit, so the captured blob was demonstrably someone else's staging. **One path holds a row per blob it has ever held, and the pre-image row is flagged `retained`** — so grepping the path returns that file's ownership *history*, in which the row bearing your own sessionId may be recording only that the content used to be yours. `tail -1` does not fix it: rows are append-ordered by staging event, not by which blob is currently in the index. An archive move compounds it, since a rename's row is keyed by the **post-move** blob and a pre-move path therefore matches nothing, making a recorded rename look unrecorded. Measured 2026-09-02: this instrument returned a **confident wrong owner** to two sessions inside ten minutes, in opposite directions — one never consulted it, one keyed it on the path — and the disambiguator was in the row both times (`prompt-surface-measurement-session-log:F-51`). `route=named` marks a deliberate `git add <path>` and is worth reading — it distinguishes a peer who is mid-commit from an incidental index write. Rows survive index churn only since `5e522fa4`; before it the log was a projection of the *current* index and a transient empty staged set erased ownership (`docs/issues/archive/2026-09-02-a-transiently-empty-index-destroys-stage-log-ownership.md`), so **treat any row predating that fix as absent rather than as evidence of no staging**

**Row source:** `.git/session-stage-log`, written by [`scripts/post-index-change-stage-log.sh`](../../../../scripts/post-index-change-stage-log.sh)
