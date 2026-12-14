---
kind: entry
status: new
title: 'The pre-commit gate: how gate.sh runs, and why the order of its Cargo commands matters'
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 new created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
anchors:
- docs/conventions/gate-ordering.md sha256:37a7bd15fcadd6b5e08c452528c4ac9590af25a69019815c8b1a8b68f182a459
- docs/conventions/harness-neutral-session-context.md sha256:affd08638081af98a1b773443e353cf2330d51fbe35f971c8ed8cfffcc0de1f5
- docs/issues/archive/2026-09-14-the-gate-ordering-guarantee-is-false-under-concurrency.md sha256:accb578bc59f3283db2969c2826bc22f249b427e85f201ba1b9b60943692b862
- scripts/gate.sh sha256:35667248a3ed65ff8126059d5919f9352ee1988e4d1f83e498ac19498e39d0fe
- tests/cli_doc.rs sha256:f06ad5ac328080ab6488702d586d73adfac27832587800fda3290a1bdae7edcc
- .github/workflows/ci.yml sha256:8d145e084098395439cc25a953fdf9132afa2aa648a20823fd37b400085f2c0e
---

**Moved from the topic `development-commands` on 2026-12-14.** Each claim was checked against the tree that day. Corrected in the move: the `ci.yml` line numbers (now job names), the path of the archived issue, the `cli_doc` test count and the pointer to the RAM tier calibration (a box entry now).

Run `./scripts/gate.sh` before completing any task (CLAUDE.md § Development Commands is the
canonical statement). It runs, in this order: the light Python lane
(`python3 ./scripts/python-tests.py --lane light`), `./bundled/fmt-mine.sh`, and then the three
Cargo commands below, inside a `target/` **leased from a pool for that one run**
(`~/.cache/codescout-gate`, `scripts/slot-pool.sh`). `docs/conventions/gate-ordering.md`
carries the full evidence for each command; this is the executable summary.

**A linked worktree gates once, at integration** (operator 2026-11-21, for now): per commit it runs the
targeted tests (`scripts/with-slot.sh cargo test …`); the full gate runs once on the rebased branch,
before `git merge --ff-only`. Steps: `docs/RELEASE.md` § Integrating a Branch into a Moving
`experiments`; what it gives up: `docs/conventions/gate-ordering.md` § A linked worktree gates once.
How often that gate is red: `python3 -I scripts/gate_runs.py --kind linked` (the pool log, one machine).

```bash
./bundled/fmt-mine.sh                           # replaces bare `cargo fmt`: formats only own/CLEAN paths
cargo clippy --workspace --all-targets --features local-embed -- -D warnings
cargo clippy --workspace --all-targets --no-default-features -- -D warnings   # same CLIPPY lane: lints the lean set (no default feature on)
cargo nextest run --workspace --no-default-features --no-fail-fast   # LEAN lane — runs THIRD
cargo test --workspace --doc --no-default-features                   # its doctest step (nextest runs none)
cargo nextest run --workspace --no-fail-fast                         # default lane — runs LAST
cargo test --workspace --doc                                         # its doctest step
```

How the script behaves, so you read its output right:

- The lanes are chained with `;`, never `&&`, so the default lane still runs (and rebuilds the
  binary) after an earlier failure. It prints `PYTHON LIGHT EXIT` and
  `GATE EXITS -> FMT= CLIPPY= LEAN= DEFAULT= FMT_STATE=` and exits non-zero if ANY lane failed.
- Options: `--check` (formatter read-only, needs no identity — the right mode for
  verification-only runs); `--context <abs path>` (harness-neutral session context for the
  formatter); `--exclusive-checkout <abs path>` (operator declaration that you own the checkout;
  conflicts with `--check`). Without a resolvable context the formatter is reported as blocked
  (`FMT_STATE=context-blocked`) and every other lane still runs.
  `docs/conventions/harness-neutral-session-context.md` has the modes and numeric outcomes.
- `fmt-mine.sh` exit codes: 0 clean/formatted, 1 differences or ownership refusal, 2 context/tool/usage error.
- The ONNX path (`local-embed`) is opt-in and in no test lane here: clippy compiles it, neither
  nextest lane builds it. The two ONNX weight tests in `crates/codescout-embed/src/local.rs` (they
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

**Why the order matters, not just the commands.** A shared `target/` and
`tests/cli_doc.rs` resolving `target/debug/codescout` at run time make a terminal lean lane
leave a binary built without the default features there, for whichever session runs the
default lane next. The librarian is in every build, so that binary still answers `doc`. Ending
on the default lane rebuilds it, so following the gate cannot arm the trap for anyone else — provided
both lanes actually run. Two later layers narrow that exposure, and neither makes the order
optional for someone who types the commands directly into a shared `target/` (the leased pool is
a mechanism for whoever runs `gate.sh` and a policy for everyone else): `gate.sh` leases a
private `target/`, and `tests/cli_doc.rs` now executes a **hardlink of the built binary**
(`pinned_binary()`, pinned to the inode, so a peer's rebuild-by-rename cannot swap it
mid-suite — `docs/issues/archive/2026-09-14-the-gate-ordering-guarantee-is-false-under-concurrency.md`).
The `artifact` CLI subcommand is gone (collapsed into `doc`); it is pinned by `the_old_artifact_subcommand_is_gone` in `tests/cli_doc.rs`, which
asserts Clap's own "unrecognized subcommand" error text for `artifact find`. Counted
2026-12-14 (`#[test]` attributes in `tests/cli_doc.rs`, not a `--list` run): **36** (40 listed on 2026-11-27,
16 on 2026-10-19).

**Each command is the wide form for a measured reason. Do not narrow any of them:**

- **The long clippy form is the gate, not garnish.** Bare `cargo clippy -- -D warnings`
  lints only the root package's *non-test* targets with default features, so it passes trees
  CI fails. CI runs BOTH (the `clippy` job in `ci.yml`: the narrow form, then the wide form and a lean `--no-default-features` form; named by job because the lines move); only the
  second reaches `#[test]` code and `codescout-embed`'s feature-gated `local` module.
- **The lean lane is `test`, not `check`.** A `check` compiles the lean test targets and
  never runs them, so a lean-only *runtime* failure is invisible to it. It is also the only
  gate command that runs *without* default features, so an unconditional module reaching a
  `#[cfg(feature = "http")]` one (any default feature) compiles clean locally and fails only in CI's slow
  3-OS `no-features` test-matrix lane (the `test` job in `ci.yml`, matrix entry `no-features` with `--no-default-features`), never in the fast clippy job.
- **Both test lanes carry `--workspace`.** Bare `cargo test` builds only the **root
  package's** targets, so every test in a workspace member is invisible to it — not a
  `tests/`-directory quirk, an inline `#[cfg(test)]` module is equally unreachable.
  `--workspace` strictly subsumes the bare form (verified by `-- --list` set-difference: 0
  tests present in bare and absent from workspace). CI's own test job uses
  `cargo nextest run --workspace ${{ matrix.config.flags }}` plus
  `cargo test --workspace --doc ${{ matrix.config.flags }}` (the `test` job in
  `.github/workflows/ci.yml`; named by job, not line number, because the line moves).
