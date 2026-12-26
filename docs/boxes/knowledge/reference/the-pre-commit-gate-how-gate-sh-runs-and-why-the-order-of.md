---
kind: entry
status: new
title: 'The pre-commit gate: how gate.sh runs, and why the order of its Cargo commands matters'
anchors:
- docs/conventions/gate-ordering.md sha256:bfc4366d5278844cbc6b42696a59072c824c166510d5456da693ca6d4ab049fb
- docs/conventions/harness-neutral-session-context.md sha256:f011ac34739e58adbda83e55944f1d6f0173a2d1999f3f58a6dec308e17832cd
- docs/issues/archive/2026-09-14-the-gate-ordering-guarantee-is-false-under-concurrency.md sha256:accb578bc59f3283db2969c2826bc22f249b427e85f201ba1b9b60943692b862
- scripts/gate.sh sha256:8026f1ff4148cfe84756b1ec7ed5f098d93a5c0f655402bd8456e9d8b8a6b6ed
- tests/cli_doc.rs sha256:d6a2504eded65f6d3f148f38069475b2a0c93d8ca23897db08c5b238484ba703
- '.github/workflows/ci.yml sha256:ebace2925e657acad0df3df3aba5aa25288901e6393b3743e321b697544c3bd0'
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 new created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-25 new confirmed codescout:fa612236-1abb-479c-8c03-015abbe31113'
status_since: 2026-12-25
---

**Moved from the topic `development-commands` on 2026-12-14.** Each claim was checked against the tree that day. Corrected in the move: the `ci.yml` line numbers (now job names), the path of the archived issue, the `cli_doc` test count and the pointer to the RAM tier calibration (a box entry now).

Run `./scripts/gate.sh` in the main checkout, once per release (CLAUDE.md § Development Commands is the
canonical statement). It runs, in this order: the light Python lane
(`python3 ./scripts/python-tests.py --lane light`), `./bundled/fmt-mine.sh`, and then the three
Cargo commands below, inside a `target/` **leased from a pool for that one run**
(`~/.cache/codescout-gate`, `scripts/slot-pool.sh`). `docs/conventions/gate-ordering.md`
carries the full evidence for each command; this is the executable summary.

**A linked worktree does not gate its own work** (operator 2026-12-20): per commit, and before
`git merge --ff-only`, it runs the targeted tests (`scripts/with-slot.sh cargo test …`), and `gate.sh`
refuses there (`CODESCOUT_GATE_BRANCH=1` runs it anyway). Steps: `docs/RELEASE.md` § Integrating a Branch
into a Moving `experiments`; what it gives up: `docs/conventions/gate-ordering.md` § A linked worktree gates once.
How often that gate is red: `python3 -I scripts/gate_runs.py --kind linked` (the pool log, one machine).

```bash
./bundled/fmt-mine.sh                           # replaces bare `cargo fmt`: formats only own/CLEAN paths
cargo clippy --workspace --all-targets --features local-embed -- -D warnings
cargo clippy --workspace --all-targets --no-default-features -- -D warnings   # same CLIPPY lane: lints the lean set (no default feature on)
cargo nextest run --workspace --no-fail-fast                         # the test lane, default features
cargo test --workspace --doc                                         # its doctest step
```

How the script behaves, so you read its output right:

- The lanes are chained with `;`, never `&&`, so the test lane still runs after an earlier
  failure. It prints `PYTHON LIGHT EXIT` and
  `GATE EXITS -> FMT= CLIPPY= DEFAULT= FMT_STATE=` and exits non-zero if ANY lane failed.
- Options: `--check` (formatter read-only, needs no identity — the right mode for
  verification-only runs); `--context <abs path>` (harness-neutral session context for the
  formatter); `--exclusive-checkout <abs path>` (operator declaration that you own the checkout;
  conflicts with `--check`). Without a resolvable context the formatter is reported as blocked
  (`FMT_STATE=context-blocked`) and every other lane still runs.
  `docs/conventions/harness-neutral-session-context.md` has the modes and numeric outcomes.
- `fmt-mine.sh` exit codes: 0 clean/formatted, 1 differences or ownership refusal, 2 context/tool/usage error.
- The ONNX path (`local-embed`) is opt-in and in no test lane here: clippy compiles it, the
  nextest lane does not build it. The two ONNX weight tests in `crates/codescout-embed/src/local.rs` (they
  panic without weights on disk) run only in CI's `local-embed` job. Until 2026-11-08 `local-embed`
  was in `default` and the gate exported `CODESCOUT_SKIP_ONNX_TESTS=1`; that export is gone. The
  gate prints what a green run does NOT cover (heavy Python suites, `server-stack`, the ONNX
  path).
- For a targeted run lease your own slot: `scripts/with-slot.sh cargo test --lib -- <filter>`
  (`--slot N` leases exactly slot-N; `--slot ram-N` leases exactly RAM slot-N). Do not reuse the
  path gate.sh printed by hand: it was leased for that run only.
- The RAM tier is opt-in per machine. `scripts/slot-pool.sh` reads it from
  `${XDG_CONFIG_HOME:-$HOME/.config}/codescout/gate-pool.env` (eight `CODESCOUT_GATE_RAM_*` keys,
  matched line by line, never sourced) or from the environment. It needs a zram mount, and it skips
  itself with a `RAM tier skipped: <why>` line when the mount, the memory floor or the pool budget
  fails. A named `--slot ram-N` never falls back to a disk slot: with the tier not configured, not
  admitted or N out of range, it exits 2 and runs nothing. Calibration:
  `codescout box knowledge/reference show gate-ram-tier-go-live-checks-and-calibration-2026-11-01-this`.

**The order.** The formatter, then clippy on both feature sets, then the test lane. The lean set
(`--no-default-features`) is linted and not test-run, so one feature set reaches `target/debug`. A diff that touches
`cfg(not(feature…))` or `cfg!(feature…)` runs its tests targeted:
`scripts/with-slot.sh cargo nextest run -p codescout --lib --no-default-features <filter>`. `tests/cli_doc.rs`
executes a **hardlink of the built binary** (`pinned_binary()`), so a peer's rebuild cannot swap it mid-suite.
The `artifact` CLI subcommand is gone (collapsed into `doc`); it is pinned by `the_old_artifact_subcommand_is_gone` in `tests/cli_doc.rs`, which
asserts Clap's own "unrecognized subcommand" error text for `artifact find`. Counted
2026-12-14 (`#[test]` attributes in `tests/cli_doc.rs`, not a `--list` run): **36** (40 listed on 2026-11-27,
16 on 2026-10-19).

**Each command is the wide form for a measured reason. Do not narrow any of them:**

- **The long clippy form is the gate, not garnish.** Bare `cargo clippy -- -D warnings`
  lints only the root package's *non-test* targets with default features, so it passes trees
  CI fails. CI runs BOTH (the `clippy` job in `ci.yml`: the narrow form, then the wide form and a lean `--no-default-features` form; named by job because the lines move); only the
  second reaches `#[test]` code and `codescout-embed`'s feature-gated `local` module.
- **The test lane carries `--workspace`.** Bare `cargo test` builds only the **root
  package's** targets, so every test in a workspace member is invisible to it — not a
  `tests/`-directory quirk, an inline `#[cfg(test)]` module is equally unreachable.
  `--workspace` strictly subsumes the bare form (verified by `-- --list` set-difference: 0
  tests present in bare and absent from workspace). CI's own test job uses
  `cargo nextest run --workspace ${{ matrix.config.flags }}` plus
  `cargo test --workspace --doc ${{ matrix.config.flags }}` (the `test` job in
  `.github/workflows/ci.yml`; named by job, not line number, because the line moves).
