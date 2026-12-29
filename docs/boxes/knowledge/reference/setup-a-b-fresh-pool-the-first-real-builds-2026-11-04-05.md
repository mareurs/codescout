---
kind: entry
status: in-force
title: 'Setup A/B: fresh pool, the first real builds (2026-11-04/05)'
created: 2026-12-29
entry_kind: reference
log:
- '2026-12-29 in-force created codescout:11524cc6-514a-433f-9da3-1e332885a596'
revisit_by: 2027-03-29
status_since: 2026-12-29
---

**Moved from the topic `research/setup-ab-fresh-pool-20261105` on 2026-12-29.** The topic was never committed on a branch. The text is as it was written then; later facts are in the related entries.


Builder merged into `experiments` (tools/setup-ab-eval/fresh_build.py, BUILDER_VERSION "2", warm build uses the template's `+toolchain`). Data: /home/marius/work/claude/setup-ab-data/fresh-build/ (records.jsonl, controls/, evidence/, spec-reader/, spec-verdicts.json, nushell-template2.jsonl). Not in git.

## Records (9) after strict gate + spec verdicts
rust-analyzer 23586 (F2P 1, P2P 8291), 23115 (1, 8159), 23096 (1, 8146), 22992 (1, 8181); nushell 19283 (2, 10896), 19172 (6, 9859), 18979 (70, 9082), 18976 (2, 9277), 18863 (2, 8620). Issue created_at 2026-08-01 .. 2026-11-01 (after the models' Jun 2026 cutoff).
Refused: RA 22852 (base compiled nothing: base_parsed_no_tests + p2p_empty), nushell 19394 and 19352 (same cause: test patch uses a gold-only symbol), nushell 19349 (genuine hang of the base test run, 90 min timeout; PR bug is a hang). Anti-retry markers (gate-failed.json) stay.

## Lessons (each measured)
- The task images carry an old rustup directory override; the first real build failed ("requires rustc 1.98"). Fix: derived base `sab-base-rust-analyzer-rs1991:f9b0fc9f8` (stable 1.99.1, /testbed override = stable) plus the builder change (warm step uses the template's `+stable`). A `docker commit` of a container made with `--entrypoint sh` keeps that entrypoint; repair with a Dockerfile `ENTRYPOINT []`.
- Nushell pins its toolchain per PR in rust-toolchain.toml (1.95.0/1.96.1/1.97.1); derived base `sab-base-nushell-tc:f9b0fc9f8` has all three (rustup install needs root). The live dataset has no nushell record, so the template is hand-made (nushell-template2.jsonl: `cargo test --workspace --no-fail-fast`, RA's generic cargo log parser). `--nocapture` broke the parser (test stdout without newline glued to the next result line: gold repeat mismatch); template2 drops it.
- Reader: claude-sonnet-5-5 one call per task (~$0.03-0.4), plus controller read of every verdict. A truncated test patch (60k chars) made 18979 unreliable; rerun with the full 172k patch. Controller overrides: 18976 length test (issue says "error, or 1") and 18979 exact-snapshot test set unspecified. The reader is unstable on exact-snapshot tests.
- `docker commit` pauses the container (status Paused is normal during the ~4 min commit). The machine slept 01:56-07:48 on 2026-11-05 (operator put it to sleep); timeouts use monotonic time so sleep did not cause the 19349 timeout.
- Cost so far: reader ~$0.9 total; builds are docker/disk/time only. Disk 147 GB free of 1.9 TB.

## Open
Bare-arm pre-screen of the 9 records (needs operator spend go); setting-sources decision (project source, bug b8c35dc28bd3e8dd); daily-setup arm onboarding; reader minors (see conversation): RUSTUP_AUTO_INSTALL=0 for the toolchain evidence step, `_test_toolchain` regex counts `rustc +X`.

## Relations

**Relates to:** [[setup-a-b-fresh-pool-batch-1-screen-corrected-offline-2026]]
