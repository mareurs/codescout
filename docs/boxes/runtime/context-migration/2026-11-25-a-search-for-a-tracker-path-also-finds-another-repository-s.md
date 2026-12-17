---
kind: entry
status: promoted
title: A search for a tracker path also finds another repository's tracker of the same name, so read the citing text before you repoint
closed: 2026-12-17
created: 2026-11-25
entry_kind: lesson
log:
- '2026-11-25 open created codescout:49e636cc-40a1-4734-b0a8-38417b41be6c'
- '2026-12-17 open -> promoted codescout:post-release-d16'
status_since: 2026-12-17
---

**What happened (measured 2026-11-25):** after the move of `docs/trackers/prompt-hamsa-audit-log.md`, `doc(move)` listed 37 `inbound_path_citations`, and a grep of the path found the same names. Two files in claude-plugins, `buddy/skills/prompt-hamsa/references/eval.md` and `docs/templates/eval-pre-registration.md`, cite `docs/trackers/prompt-hamsa-audit-log.md` § Protocol. They mean the tracker of **codescout**, which has the same relative path and holds the Protocol (P-1..P-8); the claude-plugins file has no heading named Protocol (checked on the version before the move). A repoint by path would have pointed them at the wrong document.

**What I did:** I sorted the hits into four groups by reading the sentence: our own citations (repointed), codescout's file (left), the provenance lines I had written myself into 24 entries (reworded to name the tracker, not the path), and frozen history such as `repo-remediation-backlog.md` (left; only its old id was repointed).

**Worth keeping:** two repositories can hold a tracker with one path, and a path match carries no owner. Look for the words "codescout" or a `[[repo/key]]` form in the sentence before you change a citation, and expect the codescout copy to move later (its E7b-2 step 1), which makes those two citations stale again.

## Closed

**Promoted to:** claude-plugins:codescout-companion/skills/migrating-trackers/references/mapping.md (commit `33c5abb1`)

A citation of a tracker path may belong to another repository: read its sentence before you repoint it. The two claude-plugins citations of this entry were later repointed at the codescout protocol note.
