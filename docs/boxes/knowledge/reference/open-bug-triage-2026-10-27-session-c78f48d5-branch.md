---
kind: entry
status: dropped
title: Open-bug triage, 2026-10-27 (session c78f48d5, branch `experiments`)
closed: 2026-12-13
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-13 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-13
---

**Moved from the topic `bug-triage-2026-10-27` on 2026-12-14.**

Rule from the user: no push until the CODE bugs are fixed; every other bug is PARKED with a written reason, status untouched.

Provenance of each line: "verified" = I read the code or ran it this session. "triage" = a read-only subagent classified it from the bug's Summary/Fix/Resume; I did not re-check it. Re-verify a "triage" line before acting on it.

## Re-check 2026-10-30 (session c78f48d5): parked bugs closed by others since this list was written
Read from `doc(find)` statuses and the archive commit subjects; I did not read the fixes or run their tests. Old ids are matched to archived records by title where an archive move changed the id.
- 66ed82fd Catalog::open lock: status `fixed`. b259645d worktree memory resolution: status `fixed` (peer commit 889c9f996 names 841a8fcb7). 03b55d94 T- prefix rename: `wontfix` (3c3d57bfc).
- 863fb5cf legacy Qdrant collection: now 437b2d2e, `fixed`, archived by 8fc480909 as an operator deletion. 052e24f9 $HOME write scope: matches 3a26a20c, `fixed`, archived by f9b0fc9f8 via the extra_write_roots route.
- 33ae9fe7 unbounded reads: not in the open list; I did not find its new status.
- New open bugs not on this list: 53ed8726 (staging a split hunk, 2026-10-29), 13cffc33 (not read).

## Fixed this session (all on `experiments`, PUSHED 2026-10-30: origin/experiments ee9e9cff5..ea3c12600, by me on the user's say-so with CODESCOUT_PUSH_ACK naming 76494b3d, 130d3f5b and 01a1892f; full gate green on the exact tip; commits made after ea3c12600 are not pushed)
- ca68c33b err_family overflow (03c125594), 30c21b0a three error shapes (3ba135be5), 191ec294 java pre-warm (ce424fa47), 16481a2a mux lock truncation (a99be50a5), b6b305c9 --debug log dir (ad4c6ed51). Verified, gated.
- Fixed by PEERS, seen as archived at 1e4223a2a: c04d2f54 edit_file batch hints, 030b05de librarian-guard placeholder. Verified only that the archive commit exists.

## In flight elsewhere, do NOT duplicate
- ecb3508a guard_worktree_write ignores the target. Claimed 2026-10-27 by session 01a15ca9 (Codex), plan at `/tmp/codescout-real-task-20261024/docs/superpowers/plans/2026-10-27-checked-real-use-worktree-write.md`. My independent, tested patch is at `/home/marius/.cache/cc-tmp/claude-1000/-home-marius-work-claude-codescout/c78f48d5-9e76-462a-9332-4df5cdfb65dd/scratchpad/worktree-guard-target.patch` (patch-id 6a84205bfdd7e314e4aa74886097bd5734e89a57, NOT committed, NOT gated). Known gap in it: it treats only the project root and linked worktrees as "inside", not workspace members that live elsewhere.
- 61f69981 judge audit context: owned by codescout-90 (session a2a15b69).

## Parked: needs the user's decision (verified quote unless noted)
- 4410d44c doc comment outlives work: DECIDED by the user on 2026-10-30: option B, do not build the gate; bug set to `mitigated` (5e6f0891e). Reason measured that day: 4 true forward references remain, and the proposed gate cannot see the `Phase N`/`Task N` tags where five of eight stale comments lived (306 matching lines in 81 files, not read). The `CODESCOUT_EMBEDDER_MODEL_NAME` shadow-warning question in that record was not examined. verified
- 11ad8f27 memory call resolves root 3x: DECIDED by the user on 2026-10-30: option C, leave it parked (low severity, unreproduced, workaround is `workspace=`). The bug record (a9ae0e82c) holds the narrowed fix (one `Agent::default_workspace_root()` pin per call) and why no test can see it: under cfg(test) the embedder and store doubles return before any root is resolved. Revisit only if the race is observed, or if the `_with`/`_backend` seams are made reachable from the memory call path. Read from code, not run. `with_project_at(Some(root))` keys on the workspace root; a focused sub-project root is not that key, and the code documents per-call resolution as deliberate. Needs a default-workspace-root accessor and a decision on the no-project call. verified (inferred from reading, not run)
- e0ddd77d classify_write_path leaf links: still `open`. A peer commit 1a305b646 (session 3d630369) records the policy as decided "by delegation" (the operator told that session "as you say is best, trust you"), keeps option 1's policy half with no new refusal, and pins two characterization tests in 4d70f9594. Not built: the replaced-link notice. Unverified there: macOS, Windows, case-insensitive filesystems, the check-versus-write race. I read the commit text and diff stat only; I did not run the tests or check the delegation quote. UPDATE 2026-10-27: the user answered "da" to keeping this leaf-link write policy, so the decision is now the user's own; the bug body says "CONFIRMED BY THE USER ON 2026-10-27". The issue stays `open` for the untested items (edit_code rename, doc(update)/doc(create) on links, macOS, Windows, race).
- b259645d worktree memory resolution; d003063b doc(get) start_line file-relative: DONE 2026-10-30 by the user's choice of option A, fixed in e9eaf5f26 (patch-id f36dc893e23baedf7762ea42fbe6f65c25173c42), records in bfb2883fd; archived in 5b15b48af, new id b1abe1bb34d75c8b (the old id d003063b9086c779 no longer resolves); BREAKING for callers that counted from the body. Measured first: four silently shifted calls in one session over 2026-10-16..30, a floor. Gated on an isolated worktree. (b259645d itself was fixed by a peer, see the Re-check section.) 78d98432 ~5,566 stranded host rows: DECIDED by the user on 2026-10-30: option A, accept the loss; `wontfix` in ea3c12600. The parent (1f70ca0c) keeps its two open questions (the gap list, another host merging) in its caveat. Checked on the workstation only: its catalog has no previous host id, so the stranded count was not read. 37bfe6d3 labelled-sample spec vs packet.py; b9eec235 tracker-conventions section delivery; 5ee9a523 worktree supersedes link (a/b/c owner choice); 66ed82fd Catalog::open lock (measure first); (77db9ce3 atomic_write setuid is now FIXED by a peer: 9289dc7cf masks the mode with !0o6000, archived at 7ce74b877 as id a4de20dd, status fixed. I matched the old id to that bug by title; the archived file carries no old id. Read from commit messages and stat, tests not run); 052e24f9 write in $HOME approval scope; c0351801 params-ledger high-water (premise stale); 7579b32b guide-topic graph. triage

## Parked: other repo / platform / data
- Other repo (claude-plugins, researcher): c04e0d83 "Four such captures" hook text, 2f6b6a8b subagent bootstrap, 3872dc40 cd-chain remedy, 03b55d94 T- prefix rename, 3870c801 plugin version gate. triage
- Windows only: c77c2a6e atomic_write vs watchers. triage
- Deletes data: 863fb5cf legacy Qdrant `artifacts` collection. verified that it is a data deletion; deletion itself not examined.

## Parked: re-check or process
- Zombies, recurrence not run: b51cb1aa, 8cb280ef, 73158c50, 3c5fa35d (only an ancestor-.git probe, clean). triage
- Process, not code: 9ca234d4, e421be68, 7879e82a, b8f756b5 (adoption, "not a decision"), fff5758f (buffer part fixed 4487a34c2), dd576a52 (Tier 1 shipped b1873d72f; Tier 2 lacks a demand argument). triage
- 33ae9fe7 unbounded reads: remaining are two unreproduced questions. triage
- 8941001d staging not a state you can hold: rule is in the tail and the convention page; a detector for a peer's unstage has no design. verified
- 510f27fe the shell reads files on the read deny list: filed by me (403f91187), then CLOSED as wontfix by operator decision of 2026-10-29 (b15dd5279, session 76494b3d): the shell stays exempt, a test pins it, the manual is corrected. Read from the commit message and stat only; I did not read the test.
- 3d7e38fd provenance at session grain: now MITIGATED by me, not fixed (3b1b97232 note, 7113fb1c4 record). Claude Code's native context has no asker agent id, so the refusal is not built. Open decision: a verdict policy for subagent-written paths (for example treat as SHARED). verified, gated.
  DECIDED by the user on 2026-10-29: option A, keep the note and build no refusal for now; revisit option B if a third incident occurs.

## Closed

Archived 2026-12-14 at the operator's word. A triage snapshot of 2026-10-27 with 0 reads in 30 days; its bug ids were not mapped to files: their state is not verified.
