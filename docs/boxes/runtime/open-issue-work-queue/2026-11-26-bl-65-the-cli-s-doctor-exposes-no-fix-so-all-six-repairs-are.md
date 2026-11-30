---
kind: entry
status: done
title: 'BL-65: the CLI''s `doctor` exposes no `--fix`, so all six repairs are MCP-only'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-65
**Task:** the CLI's `doctor` exposes no `--fix`, so all six repairs are MCP-only
**Status:** done
**Next:** CLOSED in params 2026-09-10 to match the BODY, which had said done since 2026-09-09 — `953c98f3`, patch-id `8de7522768dd6dacacd293eae5d881442470422a` (experiments), bug archived as `4692a5219854dcce`. This was `params_behind_body`, not an open task: the row was reachable by `entry_filter={status:{eq:'open'}}` while the body carried the fix SHA, the patch-id and the full account. A triage query over params alone therefore reports it as available work, and that is how it was picked up. CORRECTION TO THIS FIELD'S OWN FIRST DRAFT, recorded rather than overwritten: it claimed "the key-set coverage test this row argued for was NOT written". False — that test IS the fix. `953c98f3` reads the scanner's `struct Args` field names out of source and refuses any param neither emitted nor declared-omitted-with-a-reason (`SCANNER_PARAMS_THE_CLI_OMITS`), so it reds on ADDITION to the tool, the direction all four instances failed in. I inferred an absence from the params row, a surface that cannot show it — the same shape as this entry's original defect, whose root cause was inferred from `--help`. Independently verified at the bytes before any of that was read: `codescout doctor --fix=export_augmentations --json` against `target/release` returns `mode: dry_run`, `totals: {exported: 1, failed: 0, skipped: 23}` with the create-not-refresh reason on each skip; all six repairs are exposed with `--confirm`/`--root`/`--old-root`/`--new-root`/`--limit`/`--offset`. That verification stands and is worth keeping — a listed flag is a declaration, not an execution — but it re-derived what the body already recorded. `--scope` remains the one declared omission, pending [[2026-09-09-doctor-accepts-a-scope-argument-and-never-reads-it]] (old id in the fenced block below). INCIDENTAL, from the dry run: `docs/trackers/system-retrospective-improvements.md` holds an augmentation with NO committed sidecar, so its shape lives only in this catalog and a fresh clone restores nothing — one `--confirm` away, deliberately not run.
**Bug:** [[2026-08-30-cli-doctor-exposes-no-fix-flag]]
**Phase:** 1

### BL-65 — the CLI's `doctor` exposes no `--fix`, so all six repairs are MCP-only

**Status:** **done** 2026-09-09 — `953c98f3`, patch-id
`8de7522768dd6dacacd293eae5d881442470422a` (**experiments**). Fixed by the key-set test
this entry and `BL-60`'s Resume both argued for, not by a fourth round of flags.

**Valid:** dated 2026-08-30

`docs/issues/archive/2026-08-30-cli-doctor-exposes-no-fix-flag.md`. `librarian(action="doctor",
fix=…)` offers six repairs; `codescout doctor` offers none — its args are `--project`,
`--json`, `--no-color`, `--fail-on-violations`. The subcommand's own help calls it a
"Read-only scan", which is accurate about the CLI and describes half of what `doctor` is.

**Both halves are closed.** Seven of the scanner's eight params are now flags, and the
`about` text no longer says "Read-only scan" — it also stopped enumerating four checks,
which was feeding
`docs/issues/archive/2026-09-02-doctor-doc-surfaces-describe-six-of-its-twenty-three-checks.md`.
The eighth param, `scope`, is deliberately not exposed and the omission is **declared** in
`SCANNER_PARAMS_THE_CLI_OMITS`: the scanner accepts and validates it and never widens the
scanned population with it, so a `--scope` flag's only observable effect would be making
the report assert a scope it did not apply. That stays open as
`docs/issues/archive/2026-09-09-doctor-accepts-a-scope-argument-and-never-reads-it.md`, and the
flag lands in the same commit as the selector.

**Third instance of one mechanism in one day.** The CLI keeps its own clap structs and
hand-marshals into the tool's JSON; `Args` carries no `deny_unknown_fields` and every
optional field is `#[serde(default)]`, so a param on one surface is **defaulted in
silence** on the other rather than rejected. Preceded by the `--force` gap (`19289b1f`,
archived) and [[2026-11-26-bl-60-the-cli-s-artifact-create-artifact-update-silently:BL-60]] (`0c4931ef`).

**Why it is worth more than its size.** It strands `fix=export_augmentations` ([[2026-11-26-bl-50-expects-augmentation-records-existence-not-shape:BL-50]]),
which exists specifically to be run on the machine whose catalog still HOLDS augmentations
this one lost — and the natural interface on that machine is the shell. Still reachable
there via MCP, so this is a usability gap and not a dead end; the file says so rather than
overstating it.

**Root cause is marked INFERRED** — read off `--help`, not from `DoctorArgs`. Reproduced by
running the binary rather than reading the struct, on [[2026-11-26-bl-60-the-cli-s-artifact-create-artifact-update-silently:BL-60]]'s lesson that a bug file's
"nothing to run" is a claim rather than an instruction.

**The remedy two independent findings now point at**, and it is not a fourth round of
flags: a test asserting the CLI's marshalled key set covers the tool's `Args` field set.
That closes the mechanism instead of its next instance. [[2026-11-26-bl-60-the-cli-s-artifact-create-artifact-update-silently:BL-60]]'s Resume argues the same.

**done** — `953c98f3`, patch-id `8de7522768dd6dac…`. **That remedy is what shipped**, not a fourth round of flags: the guard reads the scanner's `struct Args` field names out of source and refuses any param that is neither emitted nor declared-omitted-with-a-reason, so it reds on **ADDITION to the tool** — the direction all four instances failed in. Root cause is no longer inferred from `--help`; it was `Map::new()` in the wrapper, read at the bytes.

`--scope` is the one declared omission, and its blocker **CLEARED 2026-09-10** (`33e740960f758b6d` fixed and archived). The selector is wired, so the flag is now *owed* rather than deferred — and the omission's reason string in `src/cli/doctor.rs` was rewritten to say so, because **its guard checks that a reason EXISTS and never that the reason is still TRUE**. That is the reusable half: a guard over declared exemptions inherits the decay of every exemption it accepts.

*(Moved out of the queue table 2026-09-13. The section above ends at the remedy two findings pointed AT; this is the record that it shipped, which existed nowhere but that cell.)*

**Id that the text above mentions as dead:**

```
d4b61746950b86b7
```
