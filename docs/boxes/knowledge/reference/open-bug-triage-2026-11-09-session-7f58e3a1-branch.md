---
kind: entry
status: dropped
title: Open-bug triage, 2026-11-09 (session 7f58e3a1, branch `experiments`)
closed: 2026-12-13
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-13 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-13
---

**Moved from the topic `bug-triage-2026-11-09` on 2026-12-14.**

Input for a separate decision sweep. The user's rule: fix what needs no decision; leave every bug that needs a decision for this sweep. Method: 8 read-only agents checked 80 `open`/`investigating` bugs against HEAD `4d9b3fbd5`. A line marked "triage" is a subagent's classification and was not re-checked. Slugs, not ids, name the bugs, because an archive move changes the id. The bug file is the source of truth for status; this note keeps only the open choices and the reasons.

Statuses below were read from the files on 2026-11-27. Files are `docs/issues/<slug>.md`, except the two `2026-11-22-*` bugs, which are in `docs/boxes/quality/bugs/`.

## Decisions still open (triage options as the subagent stated them)
- [2026-11-09-grader-restores-only-the-dirs-of-golds-test-files-so-agent-edited-fixtures-fail-the-snapshot](../../docs/issues/archive/2026-11-09-grader-restores-only-the-dirs-of-golds-test-files-so-agent-edited-fixtures-fail-the-snapshot.md) (open): (a) restore each snapshot dir's fixture root, plus a grader version and a re-grade, (b) restore every path the task's test command reads, (c) drop ruff-15626 from the pool.
- `2026-11-07-generated-contrast-tests-invert-repair-oracle` (open): (a) close as a negative finding, (b) keep open and design verifier v2, (c) move to the effort-steering tracker as a research note.
- [2026-11-06-public-policy-ice-without-signal](../../docs/issues/archive/2026-11-06-public-policy-ice-without-signal.md) (open): (a) new grade-policy version with an ICE signature, old one frozen, (b) record ICE-only logs as a known limit, (c) defer until a native run shows one. `grade_policy.py` is not on `experiments`.
- [2026-11-06-experiment-caches-retained-by-home-snapshots](../../docs/issues/archive/2026-11-06-experiment-caches-retained-by-home-snapshots.md) (open): (a) a non-snapshotted Btrfs subvolume for experiment target dirs, (b) exclude the path in the snapshot config (machine config), (c) accept the space until snapshots age out.
- [2026-11-04-hint-pilot-cleanup-removal-race](../../docs/issues/archive/2026-11-04-hint-pilot-cleanup-removal-race.md) (open): (a) close as superseded by `agent_lifecycle` `cleanup_owned` (`f89af31e3`), (b) patch the frozen pilot (breaks its fingerprint).
- [2026-11-04-hint-pilot-canary-presence-not-witnessed](../../docs/issues/archive/2026-11-04-hint-pilot-canary-presence-not-witnessed.md) (open): (a) close as fixed in `hint_authority_completion/driver.py` (`083d95a8b`), (b) also patch the frozen `audit.py`.
- `2026-11-22-eight-lib-tests-fail-when-the-suite-runs-on-cores` (open, bugs box): hinted max 29,859 ms against the 30 s ceiling. (a) a lean red-only attribution path, (b) raise `ATTRIBUTION_TIMEOUT_DEFAULT`, (c) leave and watch `usage.db`.
- `2026-11-22-tracker-conventions-sections-that-a-write-needs-are-declared` (bugs box): (a) close, step 2 stays pull-only with a reopen trigger (the scout's recommendation), (b) implement the four coupled changes (L). Status not re-read.
- Policy, in claude-plugins: whether to drop the `acknowledge_risk` route in `pre-tool-guard.mjs` and scope the tracker-hygiene nudge in `session-start.mjs` to the codescout repo. Lines were verified at claude-plugins `c5113d4`, long ago.

## Policy: records fixed OUTSIDE any repo (triage)
The fix lives in resident or `/tmp` helper scripts or a private scratch root, so no repo commit exists and the "verified on experiments" archive rule cannot be met. Decide one policy for all: `fixed` with a `no_fix_commit` reason, or `mitigated`, or `wontfix`. All are still `open` (2026-11-27).
- Resident helper fixes with out-of-repo tests: `2026-11-07-saved-grader-boundary-mutation-gaps`, `2026-11-07-saved-grader-output-path-allows-retry` (its Fix says it stays open for durable integration), `2026-11-06-adapter-common-reconcile-bypass`, and the `adapter-*-coverage`, `adapter-freeze-gate-source-binding` and `supervisor-*-coverage` records of 2026-11-06.
- Contained in `/tmp` scripts: `2026-11-05-external-controller-bootstrap-misses-lifecycle-path`, `2026-11-22-nested-read-only-memory-mount-leaves-member-configuration`, [2026-11-05-external-index-preparation-omits-member-scopes](../../docs/issues/archive/2026-11-05-external-index-preparation-omits-member-scopes.md).
- Untracked instrument: `2026-11-09-evidence-archive-verifier-rejects-hardlinks`.
- Fix belongs to the Codex TUI: `2026-11-22-managed-worktree-inventory-retains-an-attachment-whose` (the subagent proposes wontfix plus an upstream report).

## Waiting on others, do NOT duplicate
- Fixed only on research branches; close when merged into `experiments`. Re-checked 2026-11-27: `0bff60540`, `fe8bb4b34`, `36fec1201`, `c1d51c446` and `774d81703` are still NOT ancestors of HEAD.
- Opt-in fix, open until a registered v2 run exercises it (owner session `fbe38184` asked not to close): `setup-ab-cs-arm-lists-native-tools`, `setting-sources-local-skips-the-project-claude-md`.
- Owned by the Codex effort-steering session `01a15ca9`, code only in its worktree `/home/marius/.codex/worktrees/cf66/codescout` (exists; `tools/effort_protocol/` is still absent on `experiments`): the embedding-relay, preparation, execution-profile, executor-cleanup, test-input-inventory, cargo-profile, rejected-execution-profile, empty-coverage, readiness-witness and effort-evidence-cleanup bugs of 2026-11-09, plus its one-off scripts. triage
- Blocked (triage): `2026-11-22-parallel-background-command-replies-can-name-each-other-s`, `2026-11-22-concurrent-calls-that-carry-a-workspace-pin-leave-no-usage`, the native tmpfs and disk-tmpdir incidents, the one-off qualification runs, the crash-classifier and two grade-policy bugs.
- Branch `fix/mux-closes-provenance-leases-20261109` exists and stays unmerged on purpose: a measurement showed a mux descendant writes tracked files and runs `build.rs`.

## Closed

Archived 2026-12-14 at the operator's word. A triage snapshot of 2026-11-09. Checked on disk: of 18 slugs, 8 are wontfix, 1 is fixed, 5 have no file and 4 are still open, and those 4 are tracked in their own files.
