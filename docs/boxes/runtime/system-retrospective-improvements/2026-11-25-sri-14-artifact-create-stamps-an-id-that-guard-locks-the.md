---
kind: entry
status: done
title: 'SRI-14: artifact(create) stamps an `id:` that guard-locks the file'
closed: 2026-11-25
created: 2026-11-25
entry_kind: task
log:
- '2026-11-25 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** SRI-14
**Task:** artifact(create) stamps id: into frontmatter, so librarian_guard locks every tool-created file to the artifact API
**Status:** done
**Notes:** DONE 2026-09-01, scope (2) operator-decided. Message half 0933bc95 (patch-id 42c3dcd17a52ed55f082c14de843173f88a2fb2c); behaviour half c26943b5 (patch-id f52fb2fc42fc03e58268187c0b1d4dc56b0b94d5), both experiments. New Access param (Read|BodyWrite|FrontmatterWrite); the stamped-only arm refuses FrontmatterWrite alone, augmented and ledger untouched. edit_markdown's own `frontmatter` param is the discriminator; edit_file passes FrontmatterWrite conservatively because it cannot bound its own edit extent, so edit_file on a stamped file still refuses (documented, not an oversight). Two measured arguments decided it: _TEMPLATE.md has no id: so documented-route bug files were never guarded (the population was creation-route-selected, 57/120 + 206), and read_file carries no guard at all so the read refusal never prevented a read. Direction (a) ruled out by enumeration - 60 consumers of the frontmatter id. 3 tests, mutation-verified: disabling the narrowing kills the Read row; over-permitting kills 7 tests including librarian_guard_fires_on_every_edit_file_write_path. Gate: clippy 0 errors, lean 3420, default 4806/1 on the known load-sensitive peer::server flake.

## SRI-14 — artifact(create) stamps an `id:` that guard-locks the file

**Status:** done 2026-09-01 — message half `0933bc95` (patch-id `42c3dcd17a52ed55`), behaviour half
`c26943b5`; scope (2) operator-decided. Was **HIGH** and the first of this batch worked. Both
patch-ids re-verified 2026-09-11 against the live tree, and the behaviour half is observable:
the stamped arm now refuses **frontmatter** writes only and says so in its own refusal text
(*"Reads and BODY edits are allowed directly"*), which is the fix rather than the defect.
**Valid:** dated 2026-09-01
**Bug:** `docs/issues/archive/2026-09-01-artifact-create-stamps-an-id-that-guard-locks-the-file.md`

**Why:** `artifact(action="create")` writes `id: '<16-hex>'` into frontmatter;
`librarian_guard`'s `stamped` arm (`src/util/librarian_guard.rs:95`) reads that as "the
librarian owns this file", so **every artifact the tool creates is permanently refused by
`edit_markdown` / `read_markdown`** — whatever its `kind`, augmented or not, ledger or not.
Verified by contrast in one session: `docs/TEAM-ONBOARDING.md` (tool-created, `kind: doc`,
plain prose) refused; `CONTRIBUTING.md` and `README.md` (catalog rows, indexed not created)
edited fine. Membership is not the trigger — the stamp is.

Three things make it worth doing first. It contradicts a ruling that was tried, probed and
reverted (`bb9a94d7`, documented in `get_guide("tracker-conventions")` § *Make the tracker
guarded*). The guard's own pinned test
`a_catalogued_but_unaugmented_file_stays_directly_editable` **cannot see it** — its sample
holds no *created* artifact, which is the recording-filter law, and here widening the sample
is the fix. And it was **masked until a repair**: the guard learned to read quoted ids
(`docs/issues/archive/2026-08-16-librarian-guard-misses-quoted-frontmatter-ids.md`) and
`create` emits the quoted form, so making the guard correct on its stated axis switched the
defect on across the whole created population.

**Shape:** decide between (a) stop stamping on create and let `reindex` associate path→id,
and (b) narrow the `stamped` predicate to the property the guard actually cares about —
*does this file's state live somewhere other than this file?*, which `augmented` and
`ledger` already answer. **Enumerate what consumes the frontmatter id before choosing**:
`doctor`'s `frontmatter_id_mismatch` / `repair_frontmatter_id` read it, and the conventions
guide says a ledger's identity must travel with the repo.

**Acceptance:** a `kind: doc` file produced by `artifact(create)` stays directly editable;
the new row in `a_catalogued_but_unaugmented_file_stays_directly_editable` **reds against
today's tree before the fix** (demand a deliberate break); and the `stamped` arm names why
it fired — today its `why` is the empty string (`src/util/librarian_guard.rs:106-108`),
which makes the arm most likely to fire unintentionally the one that explains itself least.
