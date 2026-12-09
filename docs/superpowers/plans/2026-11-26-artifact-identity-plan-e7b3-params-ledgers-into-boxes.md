# E7b-3: the params ledgers move into boxes Implementation Plan

> **For agentic workers:** the controller runs this plan in the main checkout with the operator, as E7b-2 Tasks 1 and 2 ran. These are data tasks: no subagent, no worktree. Steps use checkbox (`- [ ]`) syntax.

**Goal:** the six params ledgers that sessions still write become boxes, so that nothing instructs a refused `append_entry` or `update_entry`.

**Architecture:** one script with a table of ledgers reads the old catalog read-only (`?mode=ro`) and the old file from `HEAD`, and files each entry with `codescout box <key> add`. A verify mode compares every entry with its source, 1:1. The operator approves the status mapping of each ledger before its `apply`. Same method as `docs/research/data/2026-11-25-e7b2-hamsa-to-box.py`.

**Tech Stack:** Python 3 (stdlib, `python3 -I`), `codescout box`, `codescout doc`, git.

**Spec:** `docs/superpowers/specs/2026-11-25-typed-state-file-homes-design.md` (params leave the store, B: params ledgers end and migrate into boxes); E7b-2 plan `docs/superpowers/plans/2026-11-25-artifact-identity-plan-e7b2-params-leave-the-store.md` (Rulings R2, R4 and the repoint policy carry over).

## Global Constraints

- The old catalog is opened with `?mode=ro`, never written. Never run `cutover plan` here: it refuses on a machine with several codescout sessions.
- No `trackers apply` (E7b-2 R4): the body-compare script is the evidence of a lossless move.
- Entry text is never retyped. The script copies the old section verbatim; the params fields become `**Field:** value` lines above it (operator, 2026-11-26).
- Entry kind and titles follow the old id: `<ID>: <title>`, so a search by the old id finds the entry.
- A 16-hex id that nothing resolves is fenced in a block (commit guard `dead-artifact-ids`; the hamsa script has `fence_dead_id`).
- Repoint only the living documents (E7b-2 policy): TAXONOMY, scripts, tests, guides, memories. Never rewrite dated history. Never use `box repoint` where a ledger splits in two.
- Commit each ledger by exact names, in main. Nothing is pushed. Bugs and residuals go through `codescout box ...`.
- Write all repository text in English.

## Measured inputs (catalog read-only, 2026-11-26)

| Ledger | Prefix | Artifact | Collection | Entries | Status values in params |
|---|---|---|---|---|---|
| claim-decay | DC | `7d813ce54cb9f1c5` | claims | 6 | fixed-once 2, check-shipped 1, check-proposed 2, open 1 |
| system-retrospective-improvements | - | `6f5ec09c63aef864` | tasks | 17 | done 9, open 6, dropped 1, in-progress 1 |
| tool-usage-patterns | T | `f2ecdd76a6189efb` | observations | 34 | none 32, open 2 (`verdict` carries the meaning) |
| review-catches | RC | `3fc46942aafb886e` | catches | 56 | none 56 (`promotion`, `outcome` carry it) |
| provenance-subsystem | PV | `e12cd7e0060ed9b8` | items | 68 | settled 43, open 17, carried 4, descoped 2, killed 1, superseded 1 |
| open-issue-work-queue | - | `9a892c2a5976e296` | tasks | 77 | done 35, done-archived 35, blocked 2, open 3, dropped 1, zombie 1 |
| codex-pilot-checks-2026-10-13 | - | [[codex-pilot-checks-2026-10-13]] (id before the move) | tasks | 12 | done 12 |

`legibility-backlog` (106) is not migrated: its writers are refused (R5 of E7b-2). `docs/research/README.md` holds 15 more params entries (Task 8 inventories them). The same ledger names exist in other repositories (a second `claim-decay` in stefanini, 29 entries); those repositories migrate in E8.

## Rulings

- **R1 (operator).** The typed fields become `**Field:** value` lines in the entry body, as in hamsa. No field is declared in a box readme. Cost: entries cannot be filtered by field until a box declares one.
- **R2 (operator).** `codex-pilot-checks-2026-10-13` (12 entries, all `done`) is archived in place, not migrated. Its params stay readable until E8.
- **R3 (controller).** Box homes: `quality/` takes `claim-decay`, `review-catches`, `tool-usage-patterns`; `knowledge/` takes `provenance-subsystem`; `runtime/` takes `open-issue-work-queue` and `system-retrospective-improvements`. Key = the ledger name. Cost if wrong: one `box` move per ledger.
- **R4 (controller).** Statuses are decided per ledger by the operator from a table the script prints (as hamsa). A ledger whose params hold no status (T, RC) gets its status from the field that carries the meaning; the script proposes, the operator approves.
- **R5 (controller).** After a ledger is verified, its old file moves to `docs/research/<date>-<name>-history.md` and keeps only the prose that is not an entry (the question, the inclusion test, the protocol). Its sidecar under `docs/augmentations/` is removed. Cost if wrong: prose that should have gone to the box readme stays in a research note.

## Review Focus

- An entry whose section has no params row, or a params row with no section: the script lists them in `table` and refuses `apply` until the operator rules on each.
- A field value with a newline, a pipe, a backtick fence or a 16-hex id: the verify mode finds it again byte for byte.
- A status that the new box readme does not declare: `apply` refuses before it writes.
- A run that stops half way: a second `apply` writes only the entries that are not present (the entry holds `**Old id:**`).
- Two ledgers in one commit: refused. One ledger, one commit.

---

## Per-ledger procedure (Tasks 2 to 7 follow it)

- [ ] **Step 1: table.** `python3 -I docs/research/data/2026-11-26-e7b3-ledger-to-box.py <name> table`. It prints one line per old id: params row yes or no, section yes or no, proposed status. Stop: the operator reads it.
- [ ] **Step 2: box and mapping.** Show the box readme draft (title, `exit-when`, statuses, template, home from R3) and the status mapping. Stop: the operator approves both. Then `codescout box new ... <key>` in the home of R3.
- [ ] **Step 3: apply.** `... <name> apply` files each entry with `--kind`, `--status` and the body on stdin. It refuses until the mapping holds a valid status for every id.
- [ ] **Step 4: verify.** `... <name> verify` compares every entry with its params row and its section. Expected: `N of N`. Any other result is a stop.
- [ ] **Step 5: cut.** The old file moves to `docs/research/<date>-<name>-history.md` (`doc(action="move")`) and loses its entry sections (`cut` prints what stays); the sidecar is removed.
- [ ] **Step 6: repoint.** The TAXONOMY row (append tool: `codescout box <key> add ...`), guides, scripts, tests and memories that name the old path or the old call. Dry run first.
- [ ] **Step 7: commit** by exact names (`git add -- <names>`, read `git diff --cached`, `git commit -- <names>`). The commit message carries the entry count and the verify result.

## Task 1: the script and the census

**Files:**
- Create: `docs/research/data/2026-11-26-e7b3-ledger-to-box.py`
- Create: `docs/research/data/2026-11-26-e7b3-ledger-census.txt`

**Interfaces:** Produces `LEDGERS`, a table keyed by ledger name with: artifact id, collection, old file, box key, box home, heading regex of an entry section, the ordered list of params fields to print, the status source. Modes: `table`, `proposal` (writes `docs/research/data/2026-11-26-e7b3-<name>-statuses.json`), `apply`, `verify`, `cut`. The script reads `~/.local/share/librarian/catalog.db` with `?mode=ro` and the old file with `git show HEAD:<path>`.

- [ ] **Step 1:** write the script from the hamsa one; the per-ledger parts live in `LEDGERS`, not in code branches.
- [ ] **Step 2:** `table` over all six ledgers writes the census file: per ledger, entries with a row and a section, entries with one only, field set, and the status proposal. Expected: every old id has both a row and a section, or the census lists the exceptions by id.
- [ ] **Step 3:** commit script and census (`git commit -- <both>`). Stop: the operator reads the census. Exceptions are ruled before Task 2.

## Tasks 2 to 7: one ledger each

Order: smallest first. Each follows the per-ledger procedure above.

| Task | Ledger | Box (R3) | Entries |
|---|---|---|---|
| 2 | claim-decay | `quality/claim-decay` | 6 |
| 3 | system-retrospective-improvements | `runtime/system-retrospective-improvements` | 17 |
| 4 | tool-usage-patterns | `codescout/tool-usage-patterns` | 34 |
| 5 | review-catches | `quality/review-catches` | 56 |
| 6 | provenance-subsystem | `knowledge/provenance-subsystem` | 68 |
| 7 | open-issue-work-queue | `runtime/open-issue-work-queue` | 77 |

Task 2 is the proof run: after Step 4 the operator rules whether the method holds before Task 3 begins.

## Task 8: codex-pilot-checks and the research README

- [ ] **Step 1:** `docs/trackers/codex-pilot-checks-2026-10-13.md` moves to `docs/trackers/archive/` (R2). Its sidecar prompt must not tell a session to write it: remove the sidecar, keep the row.
- [ ] **Step 2:** inventory the 15 params entries of `docs/research/README.md` (read-only): what they are, who writes them. Stop: the operator rules (box, archive or leave).

## Task 9: close

- [ ] **Step 1:** `grep` over `docs/`, `src/prompts/`, `docs/augmentations/` and `scripts/` for `append_entry` or `update_entry` with `entry_collection` as an instruction. Expected: only dated history and fixtures remain.
- [ ] **Step 2:** the `residuals` entry `e7b-2: deferred minors and eight live ledgers ...` records what Tasks 2 to 8 closed.
- [ ] **Step 3:** update the `STATE` line of `.codescout/memories/artifact-identity-state.md` (E7b-3 done, E7c-1 next). Commit by name. Nothing is pushed.

## Status

Done 2026-11-26, in main with the operator. Tasks 1 to 7: the script and the census, then the six ledgers (claim-decay 6, system-retrospective-improvements 17, tool-usage-patterns 34, review-catches 56, provenance-subsystem 68, open-issue-work-queue 77), each verified 1:1 and committed alone. Task 8: codex-pilot-checks archived; the research index retired after a read-only check showed its 15 rows identical to the frontmatter of the files (R2 and the operator's ruling for the index). Task 9: the residuals entry `e7b-3: what the params-ledger moves left`, the lessons in `context-migration`, the STATE line.

Departures from the plan: provenance-subsystem uses `kind_from: "type"` (five entry kinds, operator); review-catches and open-issue-work-queue have no research note (their prose is the readme); five `Bug:` lines of open-issue-work-queue hold a fenced dead id; Task 8 Step 2 became a decision, not an inventory (retire the index).
