---
kind: entry
status: done
title: 'BL-50: `expects_augmentation` records existence, not shape'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-50
**Task:** `expects_augmentation` is a boolean, so a fresh clone knows an augmentation is missing but nothing records what it was
**Status:** done
**Phase:** 2
**Bug:** [[2026-08-28-augmentation-declaration-records-existence-not-shape]]

### BL-50 — `expects_augmentation` records existence, not shape

**Status:** done 2026-08-31 — all three items discharged. The last ran on the host that still held the shapes, which turned out to be this desktop: its catalog had all 23, so `fix=export_augmentations` published the remaining 14 and the corpus went 9 → 23 (`1ec456a4`, patch-id `a1967b8b671cba1c`).

**Resolution 2026-08-31 — the note above was right to distrust the zero, and wrong about why.**

It offered one alternative explanation: that the declarations changed rather than the shapes arriving. Neither was the case. The declarations were untouched (13 still read bare `true`) and no shape had arrived. `augmentation_declared_but_absent: 0` was simply **correct and uninformative**: the check measures whether THIS catalog holds a row for a declaring artifact, and this catalog held every one of them. A host that can still export is exactly the host on which that check reads zero. It can never answer the travel question, on any machine — the two hosts differ, and the check only ever describes the one you are standing on.

The discriminator was the sidecar count against the declaration count: **9 against 23**. Both travel in git, so either host could have settled it without reaching the other, and no network access was needed to answer "confirm the export ran on the other host".

One case was worse than the residual described. `docs/trackers/claim-decay.md` was augmented here and declared **nothing at all** — so it was not among the 13 and raised no alarm anywhere, because `augmentation_declared_but_absent` can only fire on a file that declares. Undeclared is strictly worse than declared-but-absent: the alarm was designed to be unreachable for it. Exported and stamped, bringing the true residual to 14.

Evidence is the probe, not the export's own count: `docs/boxes/quality/probes/files/2026-11-26-do-the-committed-augmentation-sidecars-of-this-repository/probe_augmentation_restore.py` reports **23/23 restored into a catalog that never held them, 23 distinct prompts, `params={}` throughout** (baseline 9/9). Distinct prompts is the discriminator a count cannot be — N artifacts restoring ONE sidecar still counts N. Gate green: fmt, clippy, lean 3418/0, default 4985/0.

**Valid:** dated 2026-10-01

*Re-checked 2026-10-01: every commit named in this section resolves, and the four patch-ids recorded here (`1ec456a4`, `c2039a16`, `5f88be65` and their ids) match `git patch-id --stable`; `docs/boxes/quality/probes/files/2026-11-26-do-the-committed-augmentation-sidecars-of-this-repository/probe_augmentation_restore.py` and both sidecar test names exist. The corpus reads 23 sidecars as of 2026-08-31 and 25 files under `docs/augmentations/` on 2026-10-01; the 23/23 restore probe result was not re-run.*

`docs/issues/archive/2026-08-28-augmentation-declaration-records-existence-not-shape.md`. A boolean tells
a fresh clone that an augmentation is missing and nothing tells it what the augmentation WAS. The
catalog is machine-local and gitignored, so frontmatter is the only surface that could carry the
shape. Breaks CLAUDE.md's documented `entry_filter` recipes on every new machine with no recovery
path. Pairs with `docs/conventions/cross-machine-catalog-resume.md`.


**Update 2026-08-30 — mechanism shipped; three things remain, one of them time-sensitive.**

Shipped: `e799f29d` (sidecar format, `parse_declaration`, reindex attach,
`fix=export_augmentations`), `1ad9af66` (the cross-machine round trip in one test),
`f565504a` (path-keyed sidecar names), `e1b91221` (the three docs that asserted the old
invariant). Gate green 4833/0.

**The design decision, taken by the operator:** shape travels in a committed sidecar
*including* `prompt`; `params` stay catalog-only, because they are live state and
committing them recreates the drift class BL-29/BL-40/BL-42 closed. So a restored tracker
comes back working and empty.

**The sharpest edge was not the feature.** `doctor::declares_true` returned `false` for
any string outside `true/yes/on/1`, so introducing a sidecar PATH would have made
`expects_augmentation: docs/augmentations/…yaml` read as **not declared** and switched the
check off on the artifacts most carefully configured — the failure that function's own doc
comment warned about, delivered by the change quoting it. Replaced with a three-state
`parse_declaration`; anything uninterpretable is now reported rather than skipped.

**Measured here before writing anything, correcting the bug file's framing:** doctor
reports 13 on THIS machine, not only on a fresh clone. `artifact_augmentation.updated_at`
dates a restore burst on 2026-08-28 09:16–10:11 — the CM-N stream. So 22 lost on a
437-commit pull, 9 restored by hand, 13 never were. There is no catalog backup.

**Remaining:**

1. ~~**Run the export here.**~~ **DONE 2026-08-30** — `c2039a16`, patch-id
   `63a943ba8e2a1a9b`. 9 sidecars under `docs/augmentations/`, 9 declarations upgraded
   from `true` to the path they name.
2. **`artifact_augment` write-through.** A sidecar goes stale when shape changes until
   someone re-exports. Export covers backfill and is idempotent, so this is not blocking.
3. ~~**The 13, and this one has a deadline.**~~ **DONE 2026-08-31** — `1ec456a4`, patch-id
   `a1967b8b671cba1c`. The deadline framing was right and the count was not: **14**, once
   `claim-decay.md` (augmented, declaring nothing) is counted. "THERE" resolved to this
   desktop. MCP invoked it, as predicted; the CLI gap ([[2026-11-26-bl-65-the-cli-s-doctor-exposes-no-fix-so-all-six-repairs-are:BL-65]]) never bound.

**Update 2026-08-30 (later) — the export ran, and two claims were verified rather than
assumed.**

First, that the running server actually carried `f565504a`. The dry run's *names* are the
evidence, not the binary's mtime: `docs-research-README.yaml` rather than `README.yaml`
means path-keyed code is the code executing. A rebuild on disk does not change a running
process's image, so mtime is the wrong instrument here — it would have said yes an hour
before the answer was yes.

Second, that the new path-valued declarations parse. `doctor` reports **zero**
`augmentation_declaration_unparseable` across all 9, which is what distinguishes "declared,
with a sidecar" from the silent `declares_true` failure described above.
`augmentation_declared_but_absent` stays at 13 and that is correct — those never had rows
here, so they were never exportable from this machine, and the check's detail now names the
remedy instead of only the symptom.

A corpus test shipped with it: `every_committed_sidecar_parses_and_carries_no_params` reads
every committed sidecar through the same deserializer the restore path uses. Under a
hand-added `params:` key the sibling unit test `a_written_sidecar_carries_no_params_key`
**stayed green** — it asserts the *writer* never emits one and is structurally blind to a
file that already carries it. That producer-vs-consumer gap is the test's whole reason to
exist, and it is the same shape as the memory `tests-that-cannot-fail` records.

**Update 2026-08-30 (later still) — the end-to-end claim is now proven on the real corpus,
and it was never tested before.** The two halves each had a test and the *conjunction* had
none: the unit tests round-trip a **synthetic** sidecar, and
`every_committed_sidecar_parses_and_carries_no_params` proves the nine real files parse.
Both pass in a world where the real corpus restores nothing.

`docs/boxes/quality/probes/files/2026-11-26-do-the-committed-augmentation-sidecars-of-this-repository/probe_augmentation_restore.py` closes it — copies the nine artifacts and their
sidecars into a throwaway git repo, points a server at a catalog that has never held them,
runs one `reindex`. Result: **9 declared, 9 indexed, 9 restored, 0 errors, `params={}`
throughout, 9 distinct prompts.** That is the bug reproduced and closed, not argued.

**The first run of that probe said `restored: 0`** — and the feature was fine; the probe was
wrong. `restore_declared_augmentations` resolves each sidecar against
`current_project::lookup_git_root(path)` and `continue`s **silently** when there is none, and
the temp corpus had no `.git`. So it reported `0 restored, 0 errors`, which is
character-identical to "nothing needed restoring". Had I stopped there I would have filed a
regression against working code. The probe now runs `git init`, and that caveat is the first
line of its blind-spot list.

Also worth keeping: the **count cannot see a collision**. Nine artifacts all restoring one
sidecar still counts nine — which is exactly the `README` stem collision `f565504a` fixed. The
discriminator is distinct *prompts*, so that is what the probe asserts. `entry_collection` is
not one: two trackers legitimately share `tasks`, and an earlier draft of the probe printed
`8 of 9` under a banner reading "must be distinct", i.e. a correct run described as a failure.

#### Closure record — moved out of the queue table 2026-09-13

The Status column became a projection of `params`, so the cell's prose lives here. Most of it restated this section; what follows is the part that did **not** appear above.

**Sidecar semantics.** `reindex` re-attaches a declared shape only when the catalog row is **ABSENT**, and never overwrites a live one. Shape travels; **`params` do not**.

**Write-through CLOSED** by `5f88be65` (patch-id `59ba22f9d7a6dfed`) — `artifact_augment` pushes a shape change to an *existing* sidecar at both write sites, mutation-verified per site. Export still only CREATES.

**A retracted note, kept because the retraction is the lesson.** This cell previously read *"not blocking — the export is idempotent"*. That was wrong, and wrong in an instructive direction: **idempotence was the defect's mechanism, not its mitigation** (`reconnaissance-patterns:R-131`). It fired live within a day, at `2a8decc5`.

**Detection added** by `03b86cd7` (`sidecar_shape_drift` + `sidecar_unparseable`), so the invariant no longer depends on anyone enumerating call sites. It reports and has **no `fix=`** — and its first live run justified that better than the argument for it did: the queue had drifted in **both directions at once**, so "which side is stale" is not even a property of an artifact. Repaired at `b05af94f`; the check now reports 0.

**Still not covered:** drift originating outside `artifact_augment` — a hand-edit, a graft, a worktree merge — remains undetected.

**(3) UNBLOCKED 2026-08-30** — `git push origin experiments` landed 209 commits (`894a5e26..b05af94f`); all six sidecar-mechanism commits reached `origin/experiments` with 9 sidecars published.

**CLOSED 2026-08-31** (`1ec456a4`, patch-id `a1967b8b671cba1c`) — "THERE" turned out to be this desktop, whose catalog held all 23. Corpus **9 → 23**, 0 failures; the probe reports 23/23 restored into a catalog that never held them, 23 distinct prompts, `params={}`. And it was **14, not 13**: `claim-decay.md` was augmented while declaring nothing.
