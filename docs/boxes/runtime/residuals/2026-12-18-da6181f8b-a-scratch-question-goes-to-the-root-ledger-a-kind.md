---
kind: entry
status: done
title: da6181f8b (a scratch question goes to the root ledger; a kind refusal names the --kind call) is not in the installed codescout binary until the next ./scripts/rb.sh
closed: 2026-12-18
created: 2026-12-18
direction: box
entry_kind: residual
log:
- '2026-12-18 open created codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-18 open -> done codescout:53442150-b8fe-42da-8e11-5db8672645c2'
source: session 2026-12-18, bug residuals-cannot-hold-an-open-question
status_since: 2026-12-18
---

**Left:** `da6181f8b` is merged in `experiments` and the gate was green on its worktree, but no release ran, so the installed binary still refuses `scratch promote <question>` with no `--to` and gives no `--kind` hint.

**From:** the fix of quality/bugs `2026-12-18-residuals-cannot-hold-an-open-question-and-revisit-by-takes` (points 1 and 3), `src/cli/boxes/scratch.rs`.

**Next:** run `./scripts/rb.sh`, then `/mcp`; check with `codescout box scratch add --kind question --title T` and `codescout box scratch promote <key>` in a repository with a root ledger.

## Closed

Released with ./scripts/rb.sh on 2026-12-18 (HEAD contains da6181f8b). Checked with the installed CLI in a throwaway repository with a root ledger: promote --to runtime/residuals of a question is refused with the line `... --kind residual files it there as that kind; with no --to it goes to runtime/runtime` (exit 2); promote with no --to files it in runtime/runtime as entry_kind question. The feature is CLI only (codescout box), so /mcp is not needed for it; each MCP session still picks up the new server with its own /mcp.
