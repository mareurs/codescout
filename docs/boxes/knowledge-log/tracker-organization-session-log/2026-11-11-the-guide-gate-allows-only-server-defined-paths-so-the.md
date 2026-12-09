---
kind: entry
status: done
title: The guide gate allows only server-defined paths, so the lifecycle layout must be a server convention
closed: 2026-11-11
created: 2026-11-11
entry_kind: win
status_since: 2026-11-11
archived: 2026-12-01
---

## W-1 — The guide gate allows only server-defined paths, so the lifecycle layout must be a server convention

**Valid:** dated 2026-11-11

**Impact:** med · **Pattern:** read-the-gate-before-writing-the-surface · **Status:** validated

**Scout:** The operator wants the lifecycle system "promoted in get_guide". Before drafting any
guide text I read the test that constrains guides. `src/prompts/mod.rs`
`no_guide_names_a_path_or_field_only_this_repo_has` refuses, in EVERY guide, the needles
`docs/templates/`, `docs/conventions/`, `docs/issues`, `docs/superpowers/` and others. Paths
the server itself defines are allowed: the test's own doc comment names `docs/trackers/` and
`docs/augmentations` as constants in `src/librarian` (`LEDGER_DIR` in
`src/librarian/tools/append_entry.rs:3772`, `SIDECAR_DIR` in `augmentation_sidecar.rs:33`).
`tracker_conventions_names_no_repo_specific_artifact_kind` also refuses `docs/issues`,
`_TEMPLATE`, `kind: bug` and "bug file" in `tracker-conventions`.

**Consequence for the design:** the guide can teach the lifecycle layout by name only if the
server defines it: the lifecycle folder names under `docs/trackers/` and the `lifecycle:` key
become server constants that doctor checks. Per-kind templates stay in the repo, and no guide
names their path. A repo-specific procedure goes to the repo's own template.

**Counterfactual:** A guide section that pointed to `docs/templates/tracker-<kind>.md`, or that
said "like docs/issues", would fail the gate at the next run. The design would then have to
be reshaped after the plan was written.

**Index row:** | W-1 | 2026-11-11 | med | read the gate before writing the surface | guide naming docs/templates/ would fail no_guide_names_a_path_or_field_only_this_repo_has | validated |
