---
kind: entry
status: open
title: 'A-68: remove Iron Law 1 from the served slice for a measured trial; restore it if the field shows a regression'
created: 2026-12-15
entry_kind: audit
log:
- '2026-12-15 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
status_since: 2026-12-15
---

**Artifact:** `docs/boxes/context-engineering/composition/files/2026-12-13-iron-law-full-read-the-iron-laws-heading-and-law-1-no-full/iron-law-full-read.md`, served as Iron Law 1 (`1. NEVER full-read source → symbols(path) overview, symbols(name=..., include_body=true) bodies. Line-range read_file is right for imports/glue.`). Text change: `62ae04ba7` on branch `chore/law1-lean`, 2026-12-15. Merged to `experiments`: 2026-12-15 (operator word), the hash is the one on `experiments`. Released: not yet.

**Operator request (2026-12-15):** relax the rules that the evidence does not support, note the moment, measure after, and keep the prompt surface lean. Chosen form: delete law 1 whole; laws 2 to 6 keep their numbers, because the IL-n labels sit in code and refusal texts. The list under `## Iron Laws` now starts at 2.

**Why law 1:** the proposal-layer arms found no failure that the law fixes. C (the slice without law 1) planned a shell read in 0 of 60 plans (A-65, A-66, A-67) and a whole-file read in 5 of 50 plans to read code (10%). In the field the law is present and 22% of main sessions still read source by shell (38% of source-read calls). The law has no measured effect on the shell route, and it costs 153 of 1,314 bytes of the 2,048-character client channel.

**Risks, stated before the trial:**
- A-1 (`held`) added the exemption sentence because an absolute NEVER made agents avoid `read_file` for imports (3/10 against 9/10). No arm tested a slice with no law 1 in the field; C tested it only at the proposal layer.
- `8ba5da906` (shell reads of source deliver anchored context) ships in the same release and moves the shell share in the same direction. The shell share cannot give a verdict. Read `whole` and `symbols`.
- The saved 153 bytes changed three tests that were calibrated to the longer slice (the laws test pins `2. NEVER`; the hostile status of the channel test carries 40 repeats; the long-path case of the worktree-banner test carries 6 session directories). The test edits keep the intent of each test.

**Instrument:** `scripts/probe_law1_field_use.py` (commit `ce6dc085a`), main-session transcripts of this repository, all profiles, calls deduplicated by `tool_use` id. Routes: `shell` (`sed -n`, `cat`, `head`, `tail`, `awk` over a source file), `whole` (`read_file` or `Read` of source with no range), `range`, `symbols`.

**Baseline (before the change), 2026-11-27 to 2026-12-14:** 472 main sessions, 4,357 source-read calls. Share of calls: shell 38.1%, whole 1.9%, range 34.2%, symbols 25.8%. Sub-windows, for noise: whole 3.4%, 0.8%, 0.8%; symbols 31%, 24%, 20%; shell 32%, 40%, 44%. These counts do not match the 60 of 197 sessions in the spec of `8ba5da906`: that count used another session filter, and this probe was not tuned to reproduce it.

**Prediction:** no regression. `whole` stays near 2% of source-read calls and `symbols` keeps a quarter of them. No gain is claimed except the 153 bytes.

**Pre-registered rule (fixed before the change shipped).** Window: from the release date that carries `62ae04ba7`, at least 14 days and at least 1,000 source-read calls. Run the probe on that window and on the baseline window.
- RESTORE (revert `62ae04ba7`'s fragment and golden) iff `whole` share is 6% or more (three times the baseline) or `symbols` share is 15% or less (below the lowest sub-window).
- Otherwise HOLDS: law 1 stays out and the 153 bytes stay saved.
- The `shell` share is reported with no verdict.
- Limits: the sessions are those of the people who build codescout; a share is a rate over heavy sessions, not a per-agent truth; short windows swing (the baseline sub-windows differ by 3 times on `whole`); a model change in the window confounds the result.

**Note 2026-12-15 (marker, A-70 and A-71).** The operator ran `rb.sh` by hand at 07:26 local (05:26 UTC): `~/.cargo/bin/codescout` is `a42b425bf` and serves the prompt without law 1. This is a local build, not a public release, but it opens the field window for the sessions of this machine; a session opened before 07:26 keeps the old prompt. Start the probe at `--since 2026-12-16` to leave out the mixed day, and keep the A-68 rule (14 days, 1,000 source-read calls): first verdict 2026-12-30 or later. The `Released: not yet` line above means no public release.
A real-MCP A/B (A-70, A-71; two binaries off one tree, 100 runs, 9.5 USD) found no cost of the removal: on a task that tempts a whole read (s5, `engine.rs`), the arm WITH law 1 made the forbidden bare read in 10 of 10 runs and the arm without it in 9 of 10, with similar bytes; no shell read in either. Law 1 does not bind when served. That does not show the field cost.

**Note 2026-12-25 (interim reading, no verdict).** `python3 -I scripts/probe_law1_field_use.py --since 2026-12-16`, day 10 of the 14 that the rule asks for, the last day partial. The rule above is unchanged and nothing is restored now; the verdict is due on 2026-12-30 or later.

| Route | Baseline (472 sessions, 4,357 calls) | Interim (24 sessions, 1,116 calls) |
|---|---|---|
| symbols | 25.8% | 9.2% |
| whole | 1.9% | 0.4% |
| range | 34.2% | 37.5% |
| shell (no verdict) | 38.1% | 52.8% |

- `symbols` is under the RESTORE line of 15%. If it holds at the verdict, the rule restores law 1.
- Read with care: only 10 of the 24 sessions used `symbols` at all. The share was already falling before the change (31%, 24%, 20% in the three sub-windows of the baseline). `8ba5da906` and A-69 are in the same window.
