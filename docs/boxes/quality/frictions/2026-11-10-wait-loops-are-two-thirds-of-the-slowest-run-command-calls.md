---
kind: entry
status: fixed-verified
title: Wait loops are two thirds of the slowest `run_command` calls
closed: 2026-12-17
created: 2026-11-10
entry_kind: friction
fr: FR-14
friction_kind: latency
log:
- '2026-12-17 open -> fixed-verified codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
severity: med
status_since: 2026-12-17
tool: run_command
---

## FR-14 — Wait loops are two thirds of the slowest `run_command` calls

**Valid:** dated 2026-11-10

**Kind:** latency · **Tool:** `run_command` · **Severity:** med

**Status:** open

**Fix (one shape):** committed in `22e322857` (patch-id `ab32a999bfd43e79b4f4105d129c86b64c0baead`), 2026-11-11. `run_command` refuses a `pgrep -f` wait loop, which can never end. 29 calls ran one (15 of them 25 s or longer). Other wait shapes (`while kill -0`, `until` on a file, plain `sleep`) are not covered, and the 344 slow loops of this entry are probably mostly those. Checked live on a rebuilt server (2026-11-12, binary built 13:49 EET): `while pgrep -f nothing_will_match_this_zz; do sleep 1; done` was refused before it ran, with the hint to wait on a pid with `tail --pid=<pid> -f /dev/null` and the bracket-class form of the pattern. Not shown: that the refusals change what agents do (the 344 slow loops are mostly other shapes).

344 of the 512 slowest `run_command` rows (the slowest 1%) are wait loops that use `until`, `while`, `sleep` or `pgrep`. 166 of them ended at their timeout, and all 344 are recorded as `success` ([[quality-frictions:FR-2]]). Build and test rows are 125 of the 512 and show no errors. Example: row 197597, 3,000,065 ms, `while pgrep -f "cargo test --lib$" …; do sleep 10; done`. Two timed-out rows poll with `pgrep -f "cargo test --lib symlinked_temp_dir"`, which matches its own command line (a trap the progressive-disclosure guide already records). Overall latency: p50 94 ms, p90 10,897 ms, p99 291,621 ms. The wake-hook guidance says to start long jobs with `run_in_background` and to end the turn, not to poll.

**Detail:** [[run-command-wait-loops-are-two-thirds-of-the-slowest-calls]]

**Index row:** | FR-14 | 2026-11-11 | med | latency | run_command | open | **Wait loops are two thirds of the slowest `run_command` calls** — 344 of 512; 166 ended at their timeout |

## Closed

Swept 2026-12-17 (D16). The pgrep -f gate is at src/tools/run_command/inner.rs:884-893 (22e322857). In the slowest 1% of run_command calls, 2026-12-01 to 12-17, wait-shaped commands fell from 344 of 512 (67%) to 25 of 323 (8%); the filter is a crude keyword match.
