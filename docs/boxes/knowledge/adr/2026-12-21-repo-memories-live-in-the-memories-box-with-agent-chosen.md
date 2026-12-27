---
kind: entry
status: accepted
title: Repo memories live in the memories box with agent-chosen categories on one core memory type
anchors:
- src/librarian/lifecycle/types/memory.md sha256:17f3e710cb15b3cd5c41eaf918f9eb23e6477a4301810317f69033587348c29d
- src/cli/boxes/templates/memory/readme.md sha256:64a53add6b274ad62983efbea6029c0f091c5dc548c09a44f55f007815b584fb
- src/map/mod.rs#render_rows sha256:e79f316e2c5cf8a8dc2c5733937f5a9d962cfb7a7910a080981814439ba85b88
confidence: med
created: 2026-12-21
entry_kind: decision
log:
- '2026-12-21 accepted created codescout:agy:e5956d9d-04cb-4468-ab12-6c7c5ea3b5a2'
- '2026-12-21 accepted confirmed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-26 accepted confirmed codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
- '2026-12-27 accepted confirmed codescout:80327372-c300-4adc-aa9c-a146c530bfbf'
source: operator decision 2026-12-21 (Variant A), after usage.db and anchor audit
status_since: 2026-12-27
---

**Supersedes:** [[2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a]] (storage and organization only; the decoupled S2 delivery-at-edit experiment continues in [[2026-12-21-s2-experiment-anchored-box-entries-arrive-at-the-edit]]).

**Decision:** Repo-wide memories live in `docs/boxes/memories/` (`memories/<category>`), where agents freely create category collections (including nested groups such as `infra/ci`) using one Box v2 core type `memory` (`entry_kinds: [memory]`, `statuses: {new: open, in-force: deferred, superseded: terminal, dropped: terminal}`, `verbs: {confirm: in-force, drop: dropped}`, `entry_cap: 8192` with auto-split at `## `, `anchored_kinds`/`judged_kinds`/`memory_kinds: [memory]`, `key_style: name`, `commit: new-entries`). Use `--tag` for small or cross-cutting topics; create a category collection via `codescout box new memory <category> --title "..."` when a theme grows. `memory(topic=…)` and `.codescout/memories/` are deprecated (retained as fallback until [[2026-11-22-a-local-box-the-box-structure-outside-git-with-a-local-git]] and external consumer repos migrate; `.codescout/memories/onboarding.md` remains as the onboarded marker for `project_hints`). Future consolidation of `knowledge/adr` (`type: decision`) and `knowledge/laws` (`type: law`) into `memories/` is a place move, not a type merge.

**Scope:** Repo-wide memories in `docs/boxes/memories/`, the new Box v2 core type `memory` (5th core type alongside `bug`, `decision`, `law`, `task`; amends [[2026-12-08-box-v2-partition-a-core-set-of-entry-types-is-named-once]]), and deprecation of `memory(topic=…)` / `.codescout/memories/` as the primary repo-memory surface. Not covered: private machine-local memories (`.codescout/private-memories/`, waiting on [[2026-11-22-a-local-box-the-box-structure-outside-git-with-a-local-git]]), workspace member memories (`.codescout/projects/*/memories/`), external consumer repos until migrated, and the S2 delivery-at-edit experiment ([[2026-12-21-s2-experiment-anchored-box-entries-arrive-at-the-edit]]).

**Context:** Measured on 2026-12-20 from `.codescout/usage.db` (328,256 rows spanning 2026-11-08 to 2026-12-20), after P2 (2026-12-14) had already migrated 66 of 73 topics into `knowledge/reference` and `runtime/work-streams`:
- Post-P2 traffic ratio of `call:box` to `memory` is `52.0:1` (`945.2/d` vs `18.2/d`), with `0` calls to `memory(box=…)` across 26 days.
- Maintaining the separate topic store and `memory` MCP tool costs `17.3k+` LOC (`src/memory/` excluding `intent/` = `7,242` LOC, `src/tools/memory/` = `10,080` LOC, plus `src/memory/intent/` = `11,043` LOC).
- `.codescout/memories/*.anchors.toml` holds `24/61` (`39.3%`) stale anchors that are invisible to `codescout box check`.
- The `gotchas` stub cost `14` reads with only `2` follow-ups to `knowledge/laws` and `3/6` failed `edit` calls post-P2.
- Deleting 53 stubs caused only `1` 404 read in 6 days.

The earlier proposed ADR [[2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a]] bundled two separate questions: storage/organization (decided here in Variant A) and delivery-at-edit (S2, carried unchanged into [[2026-12-21-s2-experiment-anchored-box-entries-arrive-at-the-edit]]).

**Alternatives considered:**
- **Keep memories inside `knowledge/` instead of a dedicated `memories/` box.** Lost: `knowledge/` mixes reference knowledge, laws, ADRs, and ad-hoc notes; a dedicated `memories/` top-level box gives agents one memorable home for repo memories and lets future consolidation of `knowledge/adr` and `knowledge/laws` happen as a place move rather than a crowded catch-all.
- **Hybrid: keep the 7 map topics in `.codescout/memories/` permanently as product surface.** Lost: post-P2 evidence shows the remaining topic surface is barely used (`52.0:1` ratio), carries stale sidecar anchors (`39.3%`), misleads callers into stubs (`gotchas`), and forces maintaining two stores and two retrieval/anchor stacks.
- **Free-form schemas per memory category.** Lost: violates Box v2's partition of type and place ([[2026-12-08-box-v2-partition-a-core-set-of-entry-types-is-named-once]]), brings back drift by copy, and breaks uniform verbs, caps, and anchor checks across `memories/*`.

**Consequences:**
- Now easier: one store, one anchor mechanism checked by `codescout box check`, one write/read CLI grammar, agent-chosen categories without schema work, bounded entry sizes (`entry_cap: 8192` with auto-split at `## `), and a clear deprecation path for `memory(topic=…)` and `.codescout/memories/`.
- Now harder: external consumer repos, `.codescout/private-memories/`, and `.codescout/projects/*/memories/` still depend on the legacy topic store until migrated; `.codescout/memories/onboarding.md` remains as the onboarded marker until `project_hints` moves off it; the project map (`src/map/mod.rs`) must prefer `memories/` while keeping fallback for unmigrated repos.

**Change scenarios absorbed:**
- A memory theme outgrows tags: create `memories/<category>` (or nested `memories/infra/ci`) via `codescout box new memory <category> --title "..."` with zero schema authoring.
- A memory entry grows past 8 KB: `add` auto-splits at `## ` headings under `entry_cap: 8192`.
- Consolidating `knowledge/adr` or `knowledge/laws` under `memories/`: move the collections without merging `decision` or `law` into `memory`.
- Local/private memories move into boxes ([[2026-11-22-a-local-box-the-box-structure-outside-git-with-a-local-git]]): the remaining legacy topic store can then be removed.

**Revisit-when:**
- Agents create excessive tiny `memories/*` collections instead of using `--tag`, or fail to find memories across categories.
- The core type set in [[2026-12-08-box-v2-partition-a-core-set-of-entry-types-is-named-once]] grows past about 8 types.
- [[2026-11-22-a-local-box-the-box-structure-outside-git-with-a-local-git]] and external consumer repos finish migrating, enabling removal of `memory(topic=…)` and `.codescout/memories/` fallback.

**Anchored:** `src/librarian/lifecycle/types/memory.md`, `src/cli/boxes/templates/memory/readme.md`, and `src/map/mod.rs#render_rows`.

## Reaffirmed

2026-12-21: 2026-12-21: fixed supersede verb syntax in src/cli/boxes/templates/memory/readme.md (supersede <old> --title ... --text body -).

2026-12-26: render_rows calls MapSources::has_memories_box, the same condition by name; codescout onboard uses it too.

2026-12-27: The memory readme changed in 9235609a9: it now gives the command of a nested category as `codescout box new memory memories/<group>/<category>`. `codescout box new memory infra/ci` makes a box `infra` outside `memories/`, so the scenario above needs the full address. The decision holds.
