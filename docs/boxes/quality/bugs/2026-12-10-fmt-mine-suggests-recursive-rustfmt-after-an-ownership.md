---
kind: entry
status: fixed
title: fmt-mine suggests recursive rustfmt after an ownership refusal
closed: 2026-12-10
created: 2026-12-10
entry_kind: bug
log:
- '2026-12-10 fixed created codescout:anonymous'
severity: low
status_since: 2026-12-10
anchors:
- bundled/fmt-mine.sh#refuse_not_mine sha256:c371a7cbffafed14baaf709b069e9ae3e2385cfe45032d3ac24e1f2ce2cf2327
---

## Reproduction

An ownership refusal printed `rustfmt --edition 2021` with only the listed paths. A temporary Cargo project declared an out-of-line module under `src/lib.rs`. After the refusal named only `src/lib.rs`, running the printed command formatted that file and changed the unlisted module.

## Fix and verification

The manual command printed after the refusal now uses `--config skip_children=true --`. The command still asks the reader to establish ownership first.

The shell regression runs the exact emitted command. It failed on the unlisted module byte comparison before the fix. With rustfmt 1.10.0-stable the same test passed, and the named file was formatted. The upstream project documents [`skip_children`](https://github.com/rust-lang/rustfmt/blob/main/Configurations.md#skip_children) as unstable. The test exercises the CLI override on the formatter in use.

`bash tests/fmt-mine.sh` and `./scripts/gate.sh --check` passed.

## Fix provenance

- **SHA:** `6de42b69fdb0166ebb64ec8510cdf9870753d9fb`
- **patch-id:** `f72fc194d42761be266f57d9000bea82fbbb4bc0`
