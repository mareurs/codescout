---
kind: entry
status: accepted
title: The gate runs one test lane, on default features; the lean set is linted, not test-run
confidence: med
created: 2026-12-23
entry_kind: decision
log:
- '2026-12-23 accepted created codescout:ec143b08-70b0-4153-b695-b2c4f068683d'
source: operator approval 2026-12-23 of an Opus proposal; scripts/gate.sh
status_since: 2026-12-23
anchors:
- scripts/gate.sh sha256:c45e4d84b8e421887d330bc01460c48ea4f07e32ec79ba6a2af461ddc8d45cc9
---

**Decision:** `scripts/gate.sh` runs one Rust test lane, on default features. The lean set (`--no-default-features`) is linted with clippy and not test-run. A diff that touches `cfg(not(feature…))` or `cfg!(feature…)` runs its lean tests targeted: `scripts/with-slot.sh cargo nextest run -p codescout --lib --no-default-features <filter>`.

**Scope:** What the local gate runs. When it runs stays with [[2026-12-20-the-full-gate-runs-once-per-release-on-experiments-a-branch]], which this refines. CI's `no-features` matrix config is unchanged.

**Context:** 2026-12-23, a laptop short of disk and CPU. The lean lane took 834 of 2576 s in the last green run and ran 14911 tests next to the default lane's 15024. Lean clippy (`678f34bed`, 2026-11-09) catches the compile breaks the lane was made for. One case in the history was seen only by a lean run: `2c6f2677` left three ungated tests red under `--no-default-features` for over a day (`f3dbfdf4`); the expectations were wrong, not the product.

**Alternatives considered:**
- Keep both lanes: a third of the gate's time for a handful of assertions.
- A filtered lean lane inside the gate: still compiles the largest crate a second time.
- A lean lane only when `cfg` lines change: adds a mode, and an ungated test can break without such a change.
- Rely on CI: `origin/experiments` was last pushed 2026-11-10, so CI is not a backstop today.

**Consequences:** Now easier: up to about a third less gate time (an upper bound: not measured with the lane gone), fewer test executables on disk, and one feature set in `target/debug`, so the lane-order trap is gone inside the gate. Now harder: a lean runtime failure stays unseen until a targeted run or a CI run, and users can build the lean set. No longer test-run locally: the `not(feature = "remote-embed")` arms in `src/retrieval/client.rs` and `src/tools/config/tests.rs`, and the lean rerank passthrough in `src/retrieval/search.rs`.

**What watches it:** `claude_md_gate_lists_its_four_commands_in_the_load_bearing_order` and `live_gate_surfaces_name_the_same_test_lanes_as_claude_md` refuse a lean test lane in the gate's directive; `gate_script_prints_what_green_does_not_cover` pins the line that names what is not run. `scripts/gate_runs.py` keeps the lean exit of rows written when the lane existed.

**Change scenarios absorbed:** a new default feature is still linted lean; a lean-only compile break still reds CLIPPY.

**Revisit-when:** a lean-only runtime defect reaches a user or CI; `default` changes; a shipped build drops `remote-embed`.

**Confidence:** high on coverage, medium on the time saved.
