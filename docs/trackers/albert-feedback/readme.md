# Albert's batches, as received

Material that Albert sent with his field feedback, kept as it arrived. The findings were filed one by one in the ledger `docs/trackers/ledgers/albert-feedback/` (see `readme.md` there); this folder holds the rest of each batch: his own index, his originals of the findings, the environment note, the test log, and the deliverables he built (a portable skill with scripts).

One folder per batch: `batch-<YYYY-MM>-part<N>/`.

## Rules

- **Kept as received.** Do not edit, reformat or rename anything below a batch folder. Fix or supersede a claim in the ledger entry, not here. The only change to a received file is the exec bit: it was removed from the scripts.
- **Not run.** The scripts come from outside the repository. Nothing here is installed, imported or executed by any gate. Read them, copy a piece into a branch for review, run it in a throwaway repository.
- **Outside the key space.** This subtree is listed in `.codescout/key-space.toml`. The file names are dictated by the sender (`SKILL.md`, `TESTS.md`, an `index.md` of his own), so no file here has a key and none can collide with a repository document. The ledger's `readme.md` keeps the key `albert-feedback`.
- **Not a lifecycle collection.** The lifecycle layer only reads `docs/trackers/<ledgers|streams|temp>/`, and rejects code and non-markdown files there. That is why the bundle lives beside the ledger and not in it.

## Batches

### batch-2026-11-part1 (reported 2026-11-16)

Source: `albert-feedback-2026-11-part1.zip`, sha256 `fc319c5c985d9d02e6564f0f1a33a2074cbc096457da75bd0d04353d8fd4320b`. Extracted on 2026-11-17 into its own empty directory.

| Path | What it is | Where it was handled |
|---|---|---|
| `index.md` | His index of the batch | Superseded by the ledger |
| `environment.md` | Where and how he worked | Ledger entry `2026-11-17-environment-and-what-worked-well-in-batch-2026-11-part-1` |
| `findings/A-001-session-bridge-text-gaps.md` | His original finding A-001 | Ledger entry `2026-11-17-session-bridge-text-leaves-the-receiver-the-backup-s` (fixed; claude-plugins issue archived) |
| `findings/A-002-incremental-index-build-gives-no-remaining-work.md` | His original finding A-002 | Ledger entry `2026-11-17-an-incremental-index-build-gives-no-sense-of-how-much-work` (fixed) |
| `findings/A-003-mcp-reconnect-leaves-old-server-running.md` | His original finding A-003 | Ledger entry `2026-11-17-mcp-reconnect-left-the-replaced-server-running-still` |
| `findings/_TEMPLATE.md` | The template he used | Not used |
| `test-log.md` | His scenario table for the tool surface (build, connect, workspace, symbols, read_file, grep, ...). Only the `build` and `connect` rows have results; the `connect` row is A-003 | Read before reusing the deliverables |
| `deliverables/coordinating-shared-checkout/` | A portable skill: `SKILL.md`, `reference.md`, `TESTS.md`, and `scripts/` (`prepare-commit-msg`, `pre-push`, `notices.py`) | Not adopted. The git hooks that session-bridge ships (`session-bridge/git-hooks/` in claude-plugins) were written separately from codescout's own scripts and do not contain these scripts. |

### batch-2026-11-part2 (reported 2026-11-16 and 2026-11-17)

Source: `albert-feedback-2026-11-part2.zip`, sha256 `cd6b908a2a132ae12e3c0c643d85959ffe85e141cff6debd8fdc43986f6e593a`. Extracted on 2026-11-17 into its own empty directory. His folder inside the zip was named `albert-feedback-2026-11`; it is kept here as `batch-2026-11-part2/`. The zip has no `environment.md`. Build under test: `afac1bb72`, as in part 1.

| Path | What it is | Where it was handled |
|---|---|---|
| `index.md` | His index of the whole feedback so far (A-004 to A-017 and A-101 to A-105), plus "Worked well" and "Not codescout's fault" lists | Superseded by the ledger. The "Worked well" bullets are not filed as separate `win` entries. |
| `test-log.md` | His scenario table (build, connect, workspace, symbols, read_file, grep, tree, edit_code, create_file, call_graph, references, semantic_search, doc, memory, index, run_command, subagent flow) | Ledger entry `2026-11-17-deep-smoke-test-report-2026-11-17-method-test-log-leads-not` |
| `deliverables/smoke-test-report-2026-11-17.md` | His deep smoke test report: method, findings table, leads not filed, subagent flow, privacy scan | The same ledger entry |
| `findings/A-004` to `A-017` | His originals of the 14 findings of the 2026-11-17 smoke test | One ledger entry each. A-015 and A-016 are `known`. |
| `findings/A-101` to `A-105` | His originals of the 5 findings of 2026-11-16 | One ledger entry each. A-105 is `fixed` (claude-plugins `d32c1f6`, companion 1.22.3). |
| `findings/A-002-incremental-index-build-gives-no-remaining-work.md` | A shorter copy of the part 1 finding A-002 (it lacks the "Measured outcome" paragraph of the part 1 copy) | Already filed from part 1 (fixed at `7440c020f`). Not filed again. |

Entries filed from this batch: 19 findings plus 1 note, in `docs/trackers/ledgers/albert-feedback/`. Status at filing: 16 `open`, 2 `known` (A-015, A-016), 1 `fixed` (A-105), and the note. Albert's wording of each entry is kept; where this repository was checked, the entry says so. Two entries carry a re-check on the current build (A-005 and the `limit=0` case of A-015: both still reproduce). A-012 carries a doubt: the outside directory may have been inside the default write allowlist. After the fixes of the same day, the ledger holds the current status: nine findings are `fixed` at `7eab3a15d` (A-004, A-005, A-006, A-007, A-008, A-009, A-013, A-102, and four of the five calls of A-015), and A-011 was reproduced twice more. The state to resume from is the codescout memory `albert-feedback-state`.

## Adding a batch

1. Extract the zip into a new empty directory outside the repository. Do not run anything in it.
2. File each finding in the ledger first (`doc(create, collection="albert-feedback", ...)`).
3. Copy the extracted folder here as `batch-<YYYY-MM>-part<N>/`, clear the exec bits, and add a section to this file with the zip's sha256 and a row per path.
