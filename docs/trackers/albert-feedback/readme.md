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

## Adding a batch

1. Extract the zip into a new empty directory outside the repository. Do not run anything in it.
2. File each finding in the ledger first (`doc(create, collection="albert-feedback", ...)`).
3. Copy the extracted folder here as `batch-<YYYY-MM>-part<N>/`, clear the exec bits, and add a section to this file with the zip's sha256 and a row per path.
