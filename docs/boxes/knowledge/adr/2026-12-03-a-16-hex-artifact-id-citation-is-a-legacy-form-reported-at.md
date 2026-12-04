---
kind: entry
status: accepted
title: A 16-hex artifact-id citation is a legacy form reported at low; no instrument refuses a dead id
created: 2026-12-03
entry_kind: decision
log:
- '2026-12-03 accepted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-12-03
anchors:
- src/librarian/tools/audit_doc_refs/severity.rs#default_severity sha256:4807b552af5501c51271f4554eecc30c6034ab68447f271ae00576c7cb815eda
- src/librarian/tools/audit_doc_refs/mod.rs#Verdict sha256:01cb6b793cd47e4037b773dd81bc25a1428eccc52a13ec7c08663918da14aec5
---

**Supersedes:** [[2026-11-23-a-dead-artifact-id-citation-is-refused-at-commit-time-on-the]]

**Decision:** `audit_doc_refs` reports every 16-hex artifact-id citation (other than a document's own id) as `legacy_id` at `low`, and `link_scan` lists it among the legacy forms: a form to migrate to `[[key]]`, with no live-or-dead split. No pre-commit hook, CI job or verdict refuses or gates a dead id.

**Scope:** Citations of 16-hex ids (`sha256(abs_path)[..16]`) in Markdown and source comments. Not covered: key and path citations (`[[key]]`, `[[key:TOKEN]]`, repo-relative paths), which the audit and `doctor` still judge.

**Context:** 2026-12-03, artifact-identity plan E8-2. The derived index addresses a document by its repo-relative key; the machine-wide old catalog that held the live id set is no longer read (K7, E8-2 T2). Without that set no instrument can tell a live id from a dead one, and the old control (`scripts/pre-commit-dead-artifact-ids.sh`, `Verdict::ArtifactMissing` at `high`) had become inert: the verdict had no producer, so the hook could never refuse. An instrument that claims to refuse a dead citation and cannot is worse than none (E8-2 T5 Step 7, commit d9733c4db).

**Alternatives considered:**
- Keep the hook and the verdict as they were. Lost: they claim a refusal that never fires.
- Resolve a cited id against the checkout's own paths and call the rest dead. Lost: an id minted in another repository or at another absolute path is not dead, and the old frame (only the minting machine and path can judge) still holds for any id.

**Consequences:** Now easier: one form rule (cite by key), no machine-local state in any check, and CI and the commit hook make the same claim about ids, which is none. Now harder: a dead 16-hex citation reaches the branch and is reported only as a `low` legacy form; nothing tells it apart from a live one.

**Change scenarios absorbed:** An archive or move that re-keys a document cited by hex. A clone at another path. The deletion of the old catalog (E8-5).

**Revisit-when:** a 16-hex citation becomes resolvable again from committed state alone, or legacy-id citations stop shrinking.

**Evidence:** `src/librarian/tools/audit_doc_refs/severity.rs` (`default_severity`: `LegacyId => Low`; `High` only for `Missing | FileMissing`); `src/librarian/tools/audit_doc_refs/mod.rs` (`Verdict` has no dead-id variant; `LegacyId` sits in the `Resolved` bucket, so `--fail-on` never counts it); `scripts/pre-commit-run.sh` runs no artifact-id check.
