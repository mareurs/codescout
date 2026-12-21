---
kind: entry
status: fixed-verified
title: 'pathspec commit refuses a file restored with git checkout <rev> -- path: it says another session wrote the content'
closed: 2026-12-21
created: 2026-12-14
entry_kind: friction
friction_kind: other
log:
- '2026-12-14 inbox created codescout:a5e0a5d8-272a-495c-b0fb-f7cdc17533f8'
- '2026-12-21 inbox -> fixed-verified codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
session: a5e0a5d8-272a-495c-b0fb-f7cdc17533f8
severity: low
status_since: 2026-12-21
tool: git commit hook (pathspec guard)
---

**Did:** removed a miner-box entry with `git rm` (commit 4a2dbe174), then restored it with `git checkout 4a2dbe174^ -- <path>` and ran `git commit -m ... -- <path>`.
**Got:** "Refusing this pathspec commit: it captures content another session wrote", naming that path as "theirs". No file-provenance script existed at `./scripts/file-provenance.py` to check it.
**Truth:** the staged content was byte-identical to a blob already in git history. A checkout from a commit is not recorded by the edit hooks, and the miner subagent (same session, other writer id) had written the file first, so the guard read it as a peer's. The only routes left were to ask the operator or to bypass the guard.
**Worth keeping:** the guard cannot tell "restored from a committed blob" from "a peer's uncommitted edit". A check that the working-tree bytes equal a blob of HEAD or of an ancestor would let this through. The remedy text names `scripts/file-provenance.py`, which is absent here.
**Route that worked (found later the same day):** `git reset -q -- <path>`, then `git add -- <path>` by exact name (the recorder then attributes the row to the session), then `scripts/commit-mine.sh -m "..."`. The pathspec refusal did not name this route; only the bare-commit refusal and `commit-mine.sh` did. Pointing the pathspec refusal at "unstage and stage again by exact file name" would have saved several calls.


## Evidence (auto)

- row 603874 · call:box codescout/miner/add · - · 2026-12-14 14:10:49.235 · exit code 2: `--text` needs a field and a source: --text FIELD SOURCE (`-` is stdin)
- row 603795 · call:box codescout/miner/promote · - · 2026-12-14 13:45:47.944 · exit code 2: the target fields are invalid: field "severity" is required by the collection readme and the entry has none (one of "low", "med", "high")

## Closed

Fixed in `ff6d7e240` (`patch-id` `08880771b5ed197962ad15aa5d44eb1175a0628f`) on `fix/wave-e`: for non-joint pathspec refusals, `scripts/pre-commit-foreign-index.sh` now points to the safe self-restored-from-history route using the real `bundled/file-provenance.py <path>`, `git reset -q -- <path> && git add -- <path>`, and `scripts/commit-mine.sh -m "..."`, while explicitly warning never to `git reset` a path a peer staged. Verified by `tests/hooks-discrimination.sh` (492/492 passed: 490/492 in sandbox + both host-session `LIVE —`/`cc-socks/` assertions verified outside sandbox), `tests/commit-mine.sh` (111/111 passed), and a live replay in a throwaway git repo (refusal `RC1=1` printed the new guidance; `git reset -q -- restored.md && git add -- restored.md` + `scripts/commit-mine.sh` exited `RC2=0` and committed `76106ea`). Shell hook friction; verified by live replay rather than a usage.db error-rate probe.
