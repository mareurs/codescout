---
kind: entry
status: superseded
title: A dead artifact-id citation is refused at commit time on the machine that minted the id; CI makes no claim about ids
anchors:
- scripts/pre-commit-dead-artifact-ids.sh sha256:0e704e4dc7647a1c904df4e1d55adcc02ece332b435713d7443fdfb6938d7dc4
- src/librarian/tools/audit_doc_refs/mod.rs#live_ids_or_disabled sha256:87f3577001d567aac14564d77c1bf9fa0a41bad372e1334ec0df46d5fdaa965f
- src/librarian/tools/audit_doc_refs/severity.rs#default_severity sha256:41350a2bd10d7ee00e53e188518788080943c460d594c6c5703fadeebb2c7a9a
- src/librarian/ids.rs#artifact_id_from_abs sha256:e227c2bf1e18e602de457a8e242fa24c89653d7411f2ad7a04293fe4771a5da0
closed: 2026-12-03
confidence: high
created: 2026-11-23
entry_kind: decision
log:
- '2026-11-23 accepted created codescout:85b4e250-2773-4d70-a678-6ed309250f04'
- '2026-11-23 accepted confirmed codescout:85b4e250-2773-4d70-a678-6ed309250f04'
- '2026-11-27 accepted confirmed codescout:8be1f019-5144-4ade-800f-60c84abd9d46'
- '2026-12-03 accepted -> superseded codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
source: migrated from docs/adrs/2026-09-14-an-event-time-guard-cannot-own-a-state-invariant.md and docs/adrs/2026-09-14-an-id-keyed-on-an-absolute-path-cannot-be-checked-off-the-machine.md on 2026-11-23
status_since: 2026-12-03
---

**Decision:** The control for a citation of an artifact id that nothing resolves is a state check, not an event: the audit `audit_doc_refs`, with `ArtifactMissing` at `high`, run at commit time over the committer's own staged Markdown, on the machine and at the path where the cited ids were minted (`scripts/pre-commit-dead-artifact-ids.sh`); `doc(move)`'s `inbound_id_citations` is an aid that tells an author what to repoint, never the control; and CI makes no claim about artifact ids, because an id keyed on an absolute path cannot be checked off the machine that minted it.

**Scope:** Citations of 16-hex artifact ids (`sha256(abs_path)[..16]`) in Markdown files that a commit stages. Not covered: an id in a source comment (the audit caps it at `med`, so the hook never refuses it); path citations, which the CI audit does check at `high`; a commit that never reaches the hook (`--no-verify`); the three states in which the hook passes open and says so on stderr (no runnable binary, an audit that did not complete or a report it cannot read, a staged file whose bytes differ from the worktree); a machine whose catalog is empty, where the id check is off; and a checkout at another absolute path than the citing authors', where the check runs and can refuse a live citation (see Amendments).

**Context:** Decided 2026-09-14, in two records of that day that this entry merges: "an event-time guard cannot own a state invariant" and "an id keyed on an absolute path cannot be checked off the machine that minted it". An artifact id is `sha256` of the artifact's absolute path, so archiving or moving a file re-keys it and every citation of the old id resolves to nothing. Seven orphaned citations measured on 2026-09-14 fell into three modes: 5 archived before the move-time scan existed, 1 written 85 s after the move, 1 present 35 min before the move and shipped without its repoint. A move-time scan can see only citations that exist at its instant, so it is blind to the second mode by construction, and the most likely moment to cite a bug is just after archiving it. The catalog is machine-wide on purpose: an id minted in a sibling repository is a live id. And the id is not portable between checkouts: measured by cloning the repository to a second path and auditing there, the authors' path gave 9 high findings, all cross-repository, and the clone gave 50 (the display cap), all `artifact_id`. A CI runner is the second row. The ruling was tightened only after `ArtifactMissing` moved to `high` in a throwaway build: at `med` the precondition "`--fail-on high` exits 0" was vacuous, and the real population was 13, not 0.

**What no longer holds:** The event-time record said the repoint cost "lands on whoever runs CI". Its sibling record showed on the same day that CI cannot check ids: the CI audit job seeds an empty librarian workspace (`.github/workflows/ci.yml:1040`), and an empty catalog switches the id check off. The cost lands on the committer, at the hook. The id-keyed record also first framed fidelity as "a developer machine"; that frame was corrected on 2026-10-16 (Amendments).

**Alternatives considered:**
- Extend the move-time scan, or refuse a move while citations of the old id are live. Lost: still blind to a citation written after the move, and refusing blocks a correct archive on work that belongs in the same commit.
- Exempt `docs/trackers/**` from the id check. Lost: the ledgers are cited by `CLAUDE.md` and by each other; the measured repair cost was 6 repoints across about 5 weeks of archives.
- `--reindex` in CI, to seed the runner's catalog before the audit. Built, measured and removed on 2026-09-14: it seeds the runner's ids, which are the wrong ids, and moves CI from vacuous green to capped red with no true positive on either side.
- Scope the id set to the current project. Lost: every legitimate cross-repository citation becomes a finding.
- Commit a manifest of the repository's ids. Lost: it carries the minting machine's paths and decays on the first clone elsewhere.
- Re-key ids on the repository plus the repository-relative path. The one alternative that makes CI a valid observer of intra-repository citations; a migration of every id and every citation, not taken then. It is the artifact-identity work now under way (Revisit-when).

**Consequences:** Now easier: one time-independent instrument; a citation that dies for any reason, through any re-key path, is refused the same way, at the commit of the file that carries it; CI is honest, because it makes no claim about ids rather than a false one. Now harder: a dead citation reaches the branch when the hook does not run or passes open, and nothing catches it afterwards; on a checkout at another absolute path the hook can refuse a live citation; every archive of a file that a ledger cites makes a repoint for its committer; a committer is refused only for their own staged files, so an already-broken document elsewhere blocks nobody.

**Change scenarios absorbed:** A bug archived by a session that never reads the move response. A ledger entry written minutes after its subject was archived. A citation that dies through a re-key path that does not call `doc(move)`. A contributor who adds a catalog-seeding step to the CI audit: the note at the argument site says what they will get.

**Revisit-when:** The artifact-identity cutover lands: artifact ids stop being `sha256` of an absolute path, the citation grammar names keys (`docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md`), and plan E8 retires the audit of the old ids and deletes the old machine-wide catalog. Then CI can observe intra-repository citations, and the hook and this decision are judged again. The spec and plans of that work are not entries of a box, so this entry names the cutover here instead of carrying a Rests on line; their state is in the memory `artifact-identity-state`. Also: the repoint cost exceeds about one per archive; a re-key path appears that the audit cannot see.

**Evidence:** As of 2026-11-23:
- `src/librarian/ids.rs:17-23` (`artifact_id_from_abs`): `sha256` of the forward-slash-normalised absolute path, first 16 hex characters.
- `src/librarian/tools/audit_doc_refs/severity.rs:27-36` (`default_severity`): `Missing | FileMissing | ArtifactMissing => High`; its doc comment dates the move of `ArtifactMissing` to 2026-09-14 and says that an unreadable or empty catalog fails open.
- `src/librarian/tools/audit_doc_refs/mod.rs:553-557` (`live_ids_or_disabled`): `(!ids.is_empty()).then_some(ids)`; an empty catalog disables the id check. Nothing compares the checkout's path with the path the ids were minted at.
- `scripts/pre-commit-dead-artifact-ids.sh`: staged Markdown only (`:52`); a runnable binary or pass open (`:60-69`); staged bytes must equal the worktree, else the file is reported and skipped (`:85-90`); the audit runs with `--fail-on never` (`:101`) and the hook refuses on `artifact_id` findings with verdict `artifact_missing` at `high` (`:120-123`, `:151`). Wired into the hook at `scripts/pre-commit-run.sh:211-212`.
- `src/librarian/tools/mv.rs:967`: `doc(move)` answers `inbound_id_citations`, an informational field.
- `src/cli/audit_doc_refs.rs:52-71`: the note that there is deliberately no `--reindex`, with the two-path measurement.
- `.github/workflows/ci.yml:1040-1050`: the CI audit seeds an empty workspace and runs `audit-doc-refs --fail-on high`; `:215-221` says the dead-id guard lives in pre-commit because a runner mints different ids.

**Confidence basis:** High on the placement: the decisive property is arithmetic (two hashes of two strings) and was confirmed by a clone at a second path, not only inferred. Medium on declining move-time enforcement: the third mode would be caught earlier, by the author who still holds the context, and that cost is traded away.

## Amendments

**2026-10-16: the frame is the minting path, not "a developer machine".** The 2026-09-14 text said the check keeps full fidelity "on a developer machine". `live_ids_or_disabled` switches the check off only for an empty catalog. A developer whose checkout sits at another absolute path has a populated catalog, so the check runs, and every id minted at the other path misses: the 50-finding row of the clone measurement. Fidelity is a property of the machine and the path at which the citing ids were minted. The hook is only as trustworthy as that frame, and nothing in the code detects a checkout at another path; the id alone cannot tell. The decision (no CI placement, no `--reindex`) is unchanged. Trigger: `docs/issues/2026-10-16-artifact-id-adr-promises-full-fidelity-on-any-developer-machine.md` (fixed 2026-10-16).

**2026-11-28: a merge commit audits only the committer's own resolutions.** `scripts/pre-commit-dead-artifact-ids.sh` keeps a staged Markdown file only if it differs from every `MERGE_HEAD` parent (commits `d537133fc` and `a7d657ac9`, 2026-11-27). A file that the other parents changed is already history, so a merge does not refuse the committer for it. The placement, the severity and the three pass-open states are unchanged. A probe on 2026-11-28 in this opted-in checkout found `[[<16-hex>]]` of a dead id as `artifact_id` / `artifact_missing` / `high`; a bare, a backticked and an `id="..."` form of the same id were not found as id citations. `default_severity` also has a `LegacyId` arm at `low` (E4d-R7); the probe did not exercise it.

## Reaffirmed

2026-11-23: The anchored code changed only in a comment or a message that cited a moved `docs/adrs/` path; commit 595199368 repointed that citation to the adr box. The decision, and the code it rests on, are unchanged; the anchors are re-hashed.

2026-11-27: Checked at the bytes on 2026-11-28. The decision holds. The hook still reads staged Markdown only, passes open in the same states, runs the audit with --fail-on never and refuses on artifact_id / artifact_missing / high. artifact_id_from_abs and live_ids_or_disabled are unchanged in behavior (sha256 of the normalized absolute path, first 16 hex; an empty catalog disables the id check). default_severity keeps Missing, FileMissing and ArtifactMissing at high and gained a LegacyId arm at low. The one change of behavior since 2026-11-23 is the merge handling of the hook, recorded as an amendment together with a probe of what the audit finds as an id citation.

## Closed

**Superseded by:** [[2026-12-03-a-16-hex-artifact-id-citation-is-a-legacy-form-reported-at]]
