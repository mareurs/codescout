---
kind: entry
status: dropped
title: 'Test-Design Discipline: (1 of 2) One test per branch; both sides of every condition'
closed: 2026-12-14
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

Each new `if` / `match`-arm / `Some`-vs-`None` branch needs a test that REACHES that branch.
Stage-2: `resolve_cite_ref` shipped with 2 of 3 resolution branches untested; a read path
gated on slug-present had its slug-None side unexercised. Function-level "is it called by a
test" is NOT enough — a well-tested function can hide a dead branch (coverage tools mark the
function covered; only branch coverage or mutation testing sees the gap).

### Corollary: a minimal fixture never reaches a cap, truncation, or ordering branch

When a change adds a **cap, truncation, aggregation, or ordering**, the fixture must EXCEED
the cap. A one-element fixture proves only the empty and single-element cases, and unit
fixtures are built to be minimal — which is exactly what hides this class.

2026-08-07 (F-12, `docs/trackers/archive/release-promotion-session-log.md`): `grep`'s new
`completeness_warning` shipped with seven tests, clippy clean, 3522 green, and CI 15/15 on
attempt 1 — and its output was useless. Every fixture created exactly ONE hidden entry, so
`if more > 0` was never executed. The real repo has 16, alphabetical ordering put `.github/`
twelfth, and the cap of 5 cut the single entry the feature existed to surface. The
`both sides of every condition` lens above catches it; it was applied to the `Option` two
lines up (three tests pin the `None` side) and not to the truncation two lines down. Having
the lens is not the same as sweeping every new branch with it.

Pairs with W-12: for any change to tool-facing OUTPUT (warnings, hints, summaries, rendered
text), call it once against the real repository and read the bytes. That is a step distinct
from the gate and from `cargo rb` + reconnect — the latter only establishes that the new code
is running, not that what it says is useful.

### Corollary: an invariant test proves the SHAPE, never the ASSIGNMENT

When a bug is "these numbers don't add up", the obvious test is the arithmetic — and it is
the one that cannot catch the bug's twin. An identity that holds for *any* assignment
verifies the shape and says nothing about whether each item is in the right place.

2026-08-07, measured rather than reasoned. `audit_doc_refs`'s three summary counters covered
7 of 10 `Verdict` variants, so 2,426 of 47,094 refs were counted in `n_refs_found` and in no
bucket. The fix routed every verdict through one exhaustive `match`, and got two tests:
`summary_counters_partition_every_verdict` (one finding per verdict; buckets must sum to
found) and `resolved_basename_counts_as_resolved_everywhere` (that verdict specifically must
land in `resolved`). Mutating `bucket()` to put `ResolvedBasename` in `broken` **killed the
second and left the first green** — because summing correctly is true under every possible
assignment. Writing only the obvious test would have let the mutation live.

So: for any partition, grouping, routing table, or dispatch map, write **two** tests — one
for the invariant, one for at least one specific member's placement, chosen as the member
whose misplacement would be most consequential. And prefer an **exhaustive `match` with no
wildcard arm** over any test: adding a variant then fails to compile until it is handled. A
test asserts a partition; an exhaustive match *is* one.

**It recurred within 48 hours, with the halves swapped.** 2026-08-08: `doctor`'s new
`abs_path_outside_managed_roots` cap built `by_check` above the truncation and read `"total"`
from `all_violations.len()` below it, so the two disagreed in the same `summary` object
whenever the cap fired — 311 vs 30 on the live catalog. That cap shipped WITH a member test
(`by_check == 25`), which stays green under the defect; the invariant twin was the missing one
this time. Fixed in `6f261da9` by taking both numbers above the truncation and adding
`summary_total_partitions_by_check`, which also asserts `total > shown` so the fixture cannot
silently stop exercising the truncation branch (the cap corollary above). Two occurrences in
one repo in two days: treat "a count and its breakdown in the same object" as a standing
review trigger.

### Corollary: a fixture spelled the way the code spells it cannot discriminate

2026-08-08 (F-21). `resolve_git_bash_never_selects_the_wsl_launcher` asserted that a
`bash.exe` under `%SystemRoot%\System32` — the WSL launcher — is never selected. It passed,
and the exclusion it tested never fired on any real host.

The production code built the excluded directory as `%SystemRoot%`.join("System32"); the test
injected `PATH=C:\Windows\System32`, the same spelling; `Path` equality folds case only on the
drive-letter prefix, so the byte-exact compare matched. Windows setup writes that PATH entry
as `C:\Windows\system32`, lowercase, where it does not.

The fixture was derived from the code instead of from the environment — precisely the input
that cannot discriminate. This generalises well past paths: any test whose input is produced
by the same expression as the code under test (a shared constant, a helper both sides call, a
value copied out of the implementation) verifies self-consistency, not behaviour.

Ask: **where does this fixture's value come from, and would the real caller produce it?** For
a normalizing comparison specifically, feed every spelling the environment actually emits, and
add the positive control — "never selects the wrong one" and "never selects one at all" are
the same assertion until something pins the accepting case.

### Corollary: a `#[cfg]`-gated test is not evidence on the platform that never compiles it

2026-08-08 (W-16). `src/platform/windows.rs` is `#[cfg(windows)]`, so its tests are not built
by `cargo test` on Linux at all: a type error surfaces as a red CI leg minutes out, and a
logic error surfaces only on the one leg of four that runs it. That is the substrate which let
F-21's fixture survive.

Two cheap responses, both applied there:

- Put the pure, platform-independent half of the logic in the facade module that compiles
  everywhere (`platform/mod.rs`) and test it there. `windows_dir_eq`'s case-folding is
  asserted on all four legs; only the resolver consuming it is asserted on one.
- Before pushing `#[cfg]`-gated test code, run `cargo check --target <target> --tests` — ~6 s
  warm, and `rust-toolchain.toml` already pins `x86_64-pc-windows-gnu`.

Clippy consequence worth knowing: a helper whose only caller sits inside `#[cfg(windows)]` is
dead code on Linux under `-D warnings`. `pub` rather than `pub(crate)` is the resolution the
module already uses for `posix_tokenize` and `shell_path_str`.

### Corollary: a test whose discriminating power comes from the environment passes everywhere you run it

2026-08-08 (F-32). The `cli_artifact` round-trip tests parse the CLI's `--json` stdout — the
right assertion, and the one that eventually caught a real defect. They could only ever fail
on a host with **no** Qdrant listening on 6334, because `qdrant-client`'s compatibility probe
`println!`s onto stdout only when it cannot reach a server. Every developer machine running
the stack passed them; CI, which runs no Qdrant, was the sole place they failed — and the
feature gate meant CI had never compiled them either.

This is a fourth way a test can be unable to fail, and the one that reading the test cannot
reveal: the assertion is correct in isolation. The other three are *deleted with its consumer*,
*asserts a subset under a name claiming all*, and *never compiled by any lane*.

**Part of:** [[test-design-discipline-review-lenses]]

### Closed

Archived 2026-12-14 at the operator's word; the sections EXECUTED is not TESTED and indeterminate are kept as their own entries. The examples of this section come from the old catalog (2026-07-17): dst_ref is no longer in src, resolve_cite_ref still is. The ideas are not written in docs/conventions or knowledge/laws under these terms (searched 2026-12-14); that docs/conventions/testing-discipline.md covers some of them in other words was estimated by term counts, not read line by line.
