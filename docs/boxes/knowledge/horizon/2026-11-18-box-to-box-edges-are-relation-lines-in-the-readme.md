---
kind: entry
status: open
title: Box to box edges are relation lines in the readme
created: 2026-11-18
entry_kind: direction
log:
- '2026-11-18 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
source: conversation with the operator, 2026-11-18, session 65d9443f
status_since: 2026-11-18
when: next
---

**Claim:** one box refers to another with a labelled grammar line in the body of its `readme.md`, and that line is the only box-to-box edge. There is no registry of boxes, and no path to another box in a script.

**Rests on:** [[2026-11-18-a-box-can-hold-any-subject-not-only-code]]

**What exists (read 2026-11-18):**

- The key of a folder index is the name of its folder, so a citation of a box key resolves to the box (`docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md`, section "Identity: the key").
- A relation between two entries is a labelled line in the body. The check `cited_target_closed` reports a dependent entry when its target closes (`docs/superpowers/specs/2026-11-11-tracker-lifecycle-design.md`, D4).
- Promotion between collections is two lines, `Promoted from` and `Promoted to` (the same spec, D3).
- The derived index has an `edge` table with a `rel` column (identity plan E2), and plan E4b-2 Task 5 makes `graph` read it.

**What is missing:**

- No readme carries a relation line, and no meaning is attached to one at the level of a box.
- One edge is hidden in code: `.codescout/scripts/albert-feedback/file.py` reads another tracker family through the constant `FRICTIONS_DIR`. No graph can see it.
- `codescout box <key> check` reads one collection folder, so it cannot see a cited target in another box. Its output says so.
- A citation of another repository is report-only and gives no edge.
- No verb does a promotion.

**What it costs:** a check that reads across folders, through the whole-tree loader or the derived index, and a small vocabulary of labels for relations between boxes.

**What would show it is wrong:** a real relation between two boxes needs data that one line of text cannot carry.
