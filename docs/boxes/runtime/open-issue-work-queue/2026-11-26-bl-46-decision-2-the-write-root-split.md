---
kind: entry
status: done
title: 'BL-46: Decision 2: the write-root split'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-46
**Task:** Decision 2: the write-root split — RULED: refuse an unpinned write under a read-only activation; do NOT resolve to a last-writable root
**Status:** done
**Status note:** **DONE 2026-09-14 — ruled and shipped.** Ruling: refuse an unpinned write under a read-only activation (name the project, offer the pin), which keeps lock target == write target; `last_writable_root` proved unnecessary and `with_project_at` was untouched (52 refs / ~10 twins / ~4,600 tests all out of scope). The remaining gap shipped as archived bug `04eb9e09fdfa0703` — `check_tool_access` now gates on `Tool::is_write` instead of a five-name allowlist — at `a13b31c6`, patch-id `16e5289ce733a192d7faae30803863f65febab88`. Three tests at three grains, each mutation-checked against production; 23 leaking write calls measured. Detail in the body section.
**Bug:** [[2026-09-14-read-only-blocks-five-tool-names-not-the-writes-it-promises]]
**Phase:** 2

### BL-46 — Decision 2: the write-root split

**Status:** not-started (implementation). **The decision is settled** — see the ruling below.

**Valid:** dated 2026-09-14

**Rests on:** `docs/trackers/archive/bug-ledger-resume-2026-08-28-2026-10-30.md` § *Two decisions waiting on a human*.

Answered in principle 2026-08-28: a read-only activation means *exploring only, no writing*.
One implementation was tried and **reverted**, with the blast radius measured — making a
read-only activation resident-but-never-default broke **14 tests**
(`activate_replaces_previous_project`, `is_home_false_after_switching`,
`activate_hint_shows_switched_when_away_from_home`, …). Those tests are the specification of
browse-by-activate, and the change would have forced a `workspace=` pin on every call to
explore the repo just activated — which is not "exploring only", it is "not exploring".

#### RULED 2026-09-14 — refuse, do not re-resolve

The entry used to prescribe: *"unpinned **writes** resolve to the last writable root, while
unpinned **reads** keep resolving to the activated one"*, needing a `last_writable_root` field
plus write-awareness threaded into `with_project_at`. **Both halves are superseded.** The
operator ruled for the third option: an unpinned write under a read-only activation is
**refused**, naming the project and offering `workspace=<path>`.

**Why the last-writable-root form was rejected, and it is not a preference.** The librarian
catalog is machine-global and `doc(action="update", id=…)` resolves its target file from the
artifact id, not from the active project. So a session that activated repo B read-only and
issued an unpinned `doc(update)` on one of B's artifacts would have taken **repo A's write lock
while writing repo B's bytes** — lock target ≠ write target, which is precisely what the write
guard exists to prevent and what `src/server.rs:753-756` records fixing once already for the
pinned case. The refuse form cannot produce that state: there is no second root to diverge to.

**Consequences of the ruling, measured:**

- `last_writable_root` is **not needed**. No new field on `AgentInner`, nothing to keep in sync.
- `with_project_at` is **untouched** — 52 references across 10 files, ~10 forwarding "pinned
  twins" (`project_root_for`, `security_config_for`, `mark_file_dirty_for`,
  `call_edges_project_id_for`, …), and the ~4,600 tests that sit on it. The entry's own cost
  estimate evaporates with the design it costed.
- `with_project_at_mut` was never the write path and is not part of this. Its doc comment says
  write tools mutating via interior mutability go through the **read** `with_project_at`; the
  mut/non-mut split tracks Rust borrow mutability, not write semantics.

#### What actually remains — shipped as `04eb9e09fdfa0703`

The ruling's behaviour was **already partly shipped, and the remaining gap is now fixed and
archived**:
`docs/issues/archive/2026-09-14-read-only-blocks-five-tool-names-not-the-writes-it-promises.md`
— `a13b31c6`, patch-id `16e5289ce733a192d7faae30803863f65febab88`.

`check_tool_access` (`src/util/path_security.rs:637-686`) refuses writes for a hand-maintained
five-name allowlist — `approve_write | create_file | edit_file | edit_code | library` — and ends
`_ => {} // All other tools are always allowed`. `doc`, `memory` and `onboarding` are
`is_write == true` and pass straight through, so a read-only activation does not stop them
today.

**The seam is already built and already exercised.** `call_tool_inner`
(`src/server.rs:1256-1277`) branches on `workspace_override` + `tool.is_write(&input)` together,
to upgrade a *pinned* workspace to writable on first residency. This work is the `None` arm of
that same `if`, and `src/server.rs:652-658` already holds both `name` and `input` where
`check_tool_access` is called. No new primitive, no new plumbing.

**The cost to count before shipping** — `read_only: true` is the *default* for a foreign
activation, so enforcing it will surface as new refusals in cross-repo workflows that currently
append to a sibling repo's trackers after a bare `activate`. That is the intended semantics, but
it is a behaviour change, not just a closed hole.
