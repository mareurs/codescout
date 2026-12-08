---
kind: entry
status: wontfix
title: The first gate run of 2026-11-30 failed to compile codescout with `Send` is not general enough, and three rebuilds did not repeat it
anchors:
- scripts/gate.sh sha256:88330eb81d805b0e0d4cf1ef3b1d5c2574bc9da61c5017ba1a0b76c7fc0a9c7b
closed: 2026-12-08
created: 2026-11-30
entry_kind: bug
last_observed: 2026-11-30
log:
- '2026-11-30 zombie created codescout:4e26be92-f341-4f60-9414-961d8a6124ea'
- '2026-12-08 zombie -> wontfix codescout:75ee41c9-b84a-45d5-a2bd-58ade40328ea'
no_fix_commit: cause not found; nothing was changed for it
severity: low
status_since: 2026-12-08
unverified: 'the cause: whether a peer edit during the run or a rustc higher-ranked lifetime fault produced it; the error locations were not captured'
---

## Summary

One `./scripts/gate.sh` run failed in the clippy, lean and default lanes with a rustc error that did not return. A rerun of the same tree compiled.

## Symptom

From the end of the gate run (names only; the lane output with file and line was cut by `tail -60` and not kept):

- `lean: error: implementation of `std::marker::Send` is not general enough`
- `lean: error: could not compile `codescout` (lib) due to 2 previous errors`
- `default-doc: error: implementation of `FnOnce` is not general enough`
- `GATE EXITS -> FMT=0 CLIPPY=101 LEAN=101 DEFAULT=101`

## Reproduction

Not reproduced. After the failed run, on the same checkout:

- `cargo check --lib --no-default-features` passed.
- `cargo test --no-run --workspace --no-default-features` passed, twice.
- A second full `./scripts/gate.sh` compiled and clippy passed (one unrelated test failed).

Between the first run and the rest, other sessions committed to the shared checkout; whether one of them changed async code during the first run is not known.

## Root cause

Not found. `Send is not general enough` is the rustc message for a future that holds a borrow with a higher-ranked lifetime across an await. No source line was captured, so no code is named here.

## Resume

If it returns, keep the whole lane output (no `tail`), note `git rev-parse HEAD` and `git status --short src`, and read the two error locations before anything else.

## Closed

Closed as wontfix on the operator's word, 2026-12-08. The entry names no later occurrence (`last_observed` is 2026-11-30), and three rebuilds on the same tree compiled. A probable cause exists that this entry did not know: commit `cfb752ff7` of the same day (2026-11-30 13:19 +0200, a peer's change to `count_uses` in the symbols use-count pass) says that an unboxed stream made rustc fail with 'Send is not general enough' and fixes it by returning a `BoxFuture`. That matches the error text and the day; it is not shown that the first gate run compiled a tree holding the unboxed version, because the run's source lines and `git rev-parse HEAD` were not kept. So the cause is probable, not established. Reopen with the whole lane output and the commit if the error returns.
