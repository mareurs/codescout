---
kind: entry
status: mitigated
title: 'RESIDUAL: Close the cli_doc/lean-lane race for sessions that run the four gate commands by hand (per-session CARGO_TARGET_DIR is only applied by scripts/gate.sh)'
closed: 2026-12-01
created: 2026-12-01
entry_kind: bug
log:
- '2026-12-01 mitigated created codescout:8c541498-0714-4837-82e3-307dbc08b5d7'
no_fix_commit: 'The mitigation is a decision and a measurement, not a code change: no companion-plugin hook was built (only this repository has scripts/with-slot.sh) and nothing in this repository changed. See ## Fix.'
related:
- docs/issues/archive/2026-09-14-the-gate-ordering-guarantee-is-false-under-concurrency.md
- docs/issues/archive/2026-08-30-shared-target-dir-feature-clobber-reds-the-cli-tests.md
severity: low
status_since: 2026-12-01
---

## Summary

Remaining work split out of `docs/issues/archive/2026-09-14-the-gate-ordering-guarantee-is-false-under-concurrency.md`, `docs/issues/archive/2026-08-30-shared-target-dir-feature-clobber-reds-the-cli-tests.md`, whose `unverified:` caveat named it and was, until this file, the only surface reporting it. Routed here on 2026-09-24 so the open-bug query reaches it: the parent caveat now opens `TRACKED <this file's id>`, and `doctor`'s `terminal_status_with_caveat` reports the parent again if this file closes or moves without the work.

**The work:** Close the cli_doc/lean-lane race for sessions that run the four gate commands by hand (per-session CARGO_TARGET_DIR is only applied by scripts/gate.sh).

## Parent caveat, verbatim

`docs/issues/archive/2026-09-14-the-gate-ordering-guarantee-is-false-under-concurrency.md` (status `mitigated`):

> The race itself is NOT closed -- only its legibility, and its arming for whoever runs scripts/gate.sh. cli_doc now names the cause instead of reading as the reader's own feature-gating regression, and the gate lanes build in a per-session CARGO_TARGET_DIR keyed on CLAUDE_CODE_SESSION_ID. WHAT REMAINS IS ADOPTION, NOT A DECISION -- the earlier form of this field named direction 1 as an unmade operator call, and a scoped variant of it shipped in 58b6bafc; four sessions had adopted it by 2026-09-15, 61 G across four isolated trees. A session that types the four commands by hand still shares target/ and can still replace target/debug/codescout inside another lane's run phase, so the script is a mechanism for whoever runs it and a policy for everyone else. RETRACTED 2026-09-15: this field previously named tests/cross_process_write_lock.rs and tests/librarian/mcp_integration.rs as carrying the same by-path exposure. Neither does -- mcp_integration is #[ignore]d against a binary the 2026-05-16 dissolution deleted, and cross_process_write_lock declares no required-features so it runs in both lanes and passes against a lean binary (measured, 5.04s). cli_doc is the only detector this corpus can have, which is why it must never be made to skip. Measured cost of the isolated lanes, first cold run: 13 G and 3m10s, against 358 G free and a 113 G shared tree.

`docs/issues/archive/2026-08-30-shared-target-dir-feature-clobber-reds-the-cli-tests.md` (status `fixed`):

> No regression test: nothing fails if the gate order is reverted, so this can silently regress via a CLAUDE.md edit. And the fix closes the TERMINAL state only, not the window — during the lean lane the binary is still librarian-less (measured: ~54s), so two sessions gating concurrently still collide and nothing detects that. Not archived for the first reason: the documented archive trigger requires a regression test. RESIDUAL CONFIRMED 2026-09-02, 3 days after closure: a session running the full four-command gate in the documented order got 10 of 11 cli_artifact failures with this file's exact `error: unrecognized subcommand 'artifact'` signature, because a peer's lean lane landed inside the window. Re-running both lanes alone immediately after gave exit 0 and 11/11, isolating it to concurrency rather than to ordering. This is the confirmation published rather than absorbed — the window half of this bug is LIVE and unmitigated, and the terminal-state fix cannot reach it. It also cost the observer a near-miss worth naming: the failure reads as a falsification of CLAUDE.md's "following the gate cannot arm the trap" claim, and a draft saying so got as far as being written before the isolating re-run; the archive already predicted the case in this very field.

## Fix

Mitigated 2026-10-31. Nothing in this repository changes, and no companion-plugin hook was built.

**Why no hook.** The only hook that could act is one that advises or refuses a bare `cargo test` in `../claude-plugins`. Its gate would be the file `scripts/with-slot.sh`, and only this repository has that file: a check of `scripts/with-slot.sh` and `scripts/gate.sh` in `~/work/*/` and `~/work/*/*/` (two directory levels) found them only here. A plugin hook for one repository would carry that repository's logic into every project that loads the plugin. The plugin's own history argues against both forms: a deny hook on `run_command` was downgraded to warn-only because it was high-friction (`il3-deny-hook.sh`), and the warn hook that replaced it was deleted because it fired on legal commands (`claude-plugins:a989d73`).

**Measured 2026-10-31** (`.codescout/usage.db`, `run_command` rows, 2026-10-01 to 2026-10-31):

- 3,941 calls ran through `scripts/with-slot.sh` or `scripts/gate.sh`.
- 22 more set `CARGO_TARGET_DIR=` themselves.
- 16 calls started a bare `cargo test`, `clippy`, `build` or `check`. Seven were `cargo build --release`, which writes `target/release`. Four used `--manifest-path`. Five ran against the shared `target/`: three `cargo test` calls (2026-10-17, 2026-10-21, 2026-10-28) and two `cargo clippy` calls (2026-10-18, 2026-10-29).

So hand-typed gate commands are about 0.1% of the cargo traffic. The window in `target/debug/codescout` is still open for those five, and the race is not closed. I did not check how many of the five overlapped a peer's gate run, and I did not check which of `clippy`, `build` and `test` replaces the shared binary.

**What a fix would need.** A per-run lease of `target/`, which a repo-level `.cargo/config.toml` cannot hand out, or a hook in a project-aware layer. Revisit if a second repository adopts per-run target leases, or if the count of bare commands grows.

## References

- `docs/issues/archive/2026-09-14-the-gate-ordering-guarantee-is-false-under-concurrency.md` — parent
- `docs/issues/archive/2026-08-30-shared-target-dir-feature-clobber-reds-the-cli-tests.md` — parent
