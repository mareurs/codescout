---
kind: entry
status: done
title: New fixture files were invisible to the reserved-path set, so generated filler could silently overwrite a row of the instrument
closed: 2026-08-25
created: 2026-08-25
entry_kind: friction
status_since: 2026-08-25
archived: 2026-12-01
---

## F-17 — New fixture files were invisible to the reserved-path set, so generated filler could silently overwrite a row of the instrument

**Valid:** dated 2026-08-25

**Observed:** 2026-08-25, same pre-dispatch scout as [[F-16]], while checking whether
Task 1's four new dependent files could collide with anything.

**When:** Reading `gen_fixture.py`'s emission order before composing the Task 1 dispatch.

**Expected (plan):** Task 1 Step 8 writes four new files into the generated tree
(`src/intl/manifest.py`, `src/orders/crossborder.py`, `src/pricing/registry.py`,
`src/exports/customs_feed.py`, plus `src/intl/__init__.py` and `pricing.toml`) and says
nothing further about them.

**Got (scouted reality):** `gen_fixture.py:515` defines `_planted_paths()`, which returns
`{SITES} | {DECOYS} | {"src/intl/checkout.py", "src/pricing/quotes.py"}`. That set is
consumed as `protected` / `reserved` by filler-module planning at `:1212`, `:1217`, `:1221`
and `:1231`, and `_module_filename(rng, used, reserved, rel_dir)` at `:586` skips a
candidate only when `rel_path not in reserved` (`:599`). `build()` at `:1167` runs
`_emit_planted` **before** `_emit_filler_modules`. So a filler module that draws a
colliding path overwrites the planted file — after it was written, with no error, no
warning, and a byte-stable tree either way.

The new paths are exactly the collision-prone kind: `manifest`, `registry`, `dispatch`,
`digest`, `window`, `labels`, `counters`, `cache` are all ordinary nouns, and the filler
vocabulary is a noun pool.

**Probable cause:** the plan reasoned about the fixture as a set of files to write, not as
a two-pass generator with a reservation protocol between the passes. The protocol is only
visible if you read `build()` — `_write` itself is an unguarded overwrite.

**Workaround / ruling:** Task 1 registers all six new planted paths in `_planted_paths()`;
Task 2 registers its eight anti-oracle filler files there too. Carried in the Task 1
dispatch as ruling `GAP-C`, marked not-optional.

**Severity:** high — a dropped dependent does not fail anything. `test_all_six_dependents_
exist_with_their_declared_forms` would catch a total loss, but the plan's own scoring reads
L2 out of the trace against `DEPENDENTS`, so a row that exists in the constant and not on
disk scores as "the agent never reached it" for every run in both arms. That is a
fabricated number, not a broken test, and it would have been indistinguishable from a real
result.

**Status:** fixed-verified — ruled before dispatch; Task 1 carries it.

**Fix idea / Pointer:** SDD ledger pre-flight row 10, `Ruling: GAP-C`. The general form is
worth keeping: **a generator with a reserve-then-emit protocol has two write surfaces, and
adding a file to one without the other is silent.** Same family as [[F-16]] — both are
"the plan described the artifact, not the machine that produces it".

**Index row:** | F-17 | New fixture files were invisible to the reserved-path set, so filler could silently overwrite a dependent | fixed-verified |
