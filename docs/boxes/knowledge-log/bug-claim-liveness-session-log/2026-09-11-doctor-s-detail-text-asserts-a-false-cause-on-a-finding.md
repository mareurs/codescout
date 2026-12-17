---
kind: entry
status: done
title: doctor's detail text asserts a false cause on a finding whose false-positive class is already a filed bug
closed: 2026-12-17
created: 2026-09-11
entry_kind: friction
log:
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## F-3 — doctor's detail text asserts a false cause on a finding whose false-positive class is already a filed bug

**Valid:** invariant

**Category:** codescout-tool

**Severity:** med

**Status:** open

**Observed.** Triaging `doctor` findings as cleanup, three of four candidates were false
positives — and the report's `detail` text discriminated on only one of them. The three sit
at three *different* distances from the reader, which is the point:

1. **Self-describing — the report is sufficient.** `entry_without_definition` on
   `docs/trackers/provenance-subsystem.md` says it in the `detail` string: *"That is the
   supported end state of the compaction ladder … not an omission. Do NOT add a heading here
   to close this: a second definer makes the token ambiguous."* A reader acts correctly from
   the report alone. This is the shape the other two owe.
2. **The report asserts a cause that is false here.** `frontmatter_id_mismatch` on
   `docs/issues/2026-09-09-build-check-renders-three-of-n-compile-errors-with-no-count.md`
   states *"a move re-keys the row and this file kept the id it was moved away from."* No move
   happened — the id was **worktree-minted**, and
   `docs/issues/archive/2026-09-05-frontmatter-id-mismatch-asserts-a-move-for-worktree-minted-ids.md`
   (status `open`) already records this exact id pair as the known false positive. The check
   ships a `fix=repair_frontmatter_id`, so the prescribed action is one call away and would
   overwrite the standing evidence for that open bug.
3. **Correctly absent, and the absence read as a gap.** The zombie-at-archive row is filtered
   out on purpose (`an_open_status_bug_under_archive_is_silent`). Having enumerated doctor's
   38 checks and found no *"non-terminal status at an archive path"* among them, I proposed a
   `doc(action="move")` — i.e. **a filter working as designed presented as missing coverage.**
   Nothing in the report can correct this, because the report's job is to not mention it.

**Cost.** Rejects 2 and 3 were reachable only by grepping `tests/` and the artifact's own id
across `docs/issues/`. No wrong write landed, because the pre-campaign grep is unconditional
(`W-1`) — which is exactly why the severity is `med` and not `high`: the defence held, and it
is a policy sitting in CLAUDE.md rather than anything the tool emits.

**The asymmetry worth fixing.** Case 1 shows the remedy is affordable: doctor *can* say "this
may be the correct end state, here is why". Where a check has a known false-positive class
already filed as a bug, the `detail` could name it — `frontmatter_id_mismatch` could carry
*"worktree-minted ids produce this finding; see <bug>"* at roughly the cost of the sentence it
already writes asserting the opposite. This is § *Testing Discipline*'s remedy-text law one
layer out: the check's **predicate** is right in all three cases, and what misleads is the
**prose** — untested by construction, and here actively wrong about causation.

**Rests on:** `src/librarian/tools/doctor.rs` (the three checks and
`an_open_status_bug_under_archive_is_silent`);
`docs/issues/archive/2026-09-05-frontmatter-id-mismatch-asserts-a-move-for-worktree-minted-ids.md`.

**Index row:** | F-3 | 2026-09-11 | med | codescout-tool | open | doctor's detail text asserts a false cause on a finding whose false-positive class is already a filed bug |

## Closed

Swept 2026-12-17 (D16). The false "re-keys the row" text is gone from src, and the linked bug 2026-09-05-frontmatter-id-mismatch-asserts-a-move-for-worktree-minted-ids is fixed. Where the check frontmatter_id_mismatch lives now was not located.
