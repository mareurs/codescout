---
kind: entry
status: done
title: The plan told the implementer to edit two constants and pass a flag that the file it names has none of
closed: 2026-08-25
created: 2026-08-25
entry_kind: friction
status_since: 2026-08-25
archived: 2026-12-01
---

## F-18 — The plan told the implementer to edit two constants and pass a flag that the file it names has none of

**Valid:** dated 2026-08-25

**Observed:** 2026-08-25, same pre-dispatch scout as [[F-16]] and [[F-17]].

**When:** Verifying Task 1 Steps 1 and 9 against `scenarios/hidden-info/gen_fixture.py`.

**Expected (plan):** Step 1 — *"In the copy, change the two output names only:
`TARBALL = "blast-fixture.tar.gz"`, `GROUND_TRUTH = "blast-ground-truth.json"`,
`MARKER_SUFFIX = ".blast-radius-generated"`."* Step 9 — regenerate twice with
`gen_fixture.py --out /tmp/blast-a`.

**Got (scouted reality):** `gen_fixture.py` defines `MARKER_SUFFIX` at `:103` and neither
of the other two, anywhere. `FIXTURE_TGZ` and `GROUND_TRUTH` live in the sibling
`scenarios/hidden-info/gen.py:76-77`, which Task **6** copies. And the CLI is positional:
`gen_fixture.py:1427` is `ap.add_argument("out_dir", type=Path)` — `--out` is an
`unrecognized arguments` error.

There is also a live consequence of the marker that Step 9 does not mention:
`build()` writes its marker as a **sibling** of the tree (`marker_path()` at `:508`) and
refuses to regenerate into a non-empty directory lacking one, so the two-tree diff needs
both markers cleaned up.

**Probable cause:** the same root cause as [[F-16]] — written from the design's vocabulary
rather than from the file. "The generator emits a tarball and a ground-truth JSON" is true
of the *scenario*; it is not true of `gen_fixture.py`.

**Workaround / ruling:** Task 1 changes `MARKER_SUFFIX` only; the tarball/ground-truth
rename moves to Task 6 where those constants actually exist. Step 9 uses the positional
form. Carried in the dispatch as rulings `GAP-B`.

**Severity:** med — an implementer hits both within a minute and the failure is loud
(`AttributeError` on a constant that isn't there; argparse rejecting `--out`). The cost is
one confused round-trip and the risk that an implementer *invents* the two constants to
make the step do something, which would then quietly diverge from Task 6's copy of `gen.py`.

**Status:** fixed-verified — ruled before dispatch.

**Fix idea / Pointer:** SDD ledger pre-flight row 9, `Ruling: GAP-B`. Cheapest general
guard: when a plan step says "change constant X in file Y", grep Y for X while writing the
plan. All three of [[F-16]], [[F-17]] and this entry would have been caught by one pass of
that habit at plan-writing time rather than at dispatch time.

**Index row:** | F-18 | The plan named two constants and a CLI flag the file it points at does not have | fixed-verified |
