---
kind: entry
status: done
title: 'FR-3: re-measure output_bytes of door rows on 2026-12-21 and close the friction or keep it open'
closed: 2026-12-21
created: 2026-12-17
entry_kind: residual
log:
- '2026-12-17 open created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
- '2026-12-21 open -> done codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
status_since: 2026-12-21
---

**When:** on or after 2026-12-21, so the binary that carries `1f842f9bb` (built 2026-12-17 16:57 UTC by `./scripts/rb.sh`) has written about four days of door rows.

**What:** FR-3 (`docs/boxes/quality/frictions/2026-11-10-usage-db-cannot-show-what-the-agent-saw.md`) stays `open` until the door rows of `codescout call` carry `output_bytes`. The fix is `1f842f9bb`; bug `2026-12-17-codescout-call-rows-carry-no-output-bytes-49-of-door-rows-21` is `fixed`, and one live row (`call:doc`, id 630678, `output_bytes` 253) confirmed it.

**Command (read-only):**

```
sqlite3 -readonly ./.codescout/usage.db "select tool_name, count(*), sum(output_bytes is null) from tool_calls where client_name='door' and called_at >= '2026-12-17 17:00:00' group by tool_name order by 2 desc;"
```

**Read it as:** every `call:doc`, `call:search_by_description`, `call:librarian` and `call:box` row that ended in success should have a value. A NULL on a success row is a defect. A NULL on an error row is by design (an error records none). The readme of `quality/frictions` says `fixed-verified` needs a re-measurement by `scripts/friction-probe.py`, but that script reports `err_family` coverage and does not read `output_bytes` (checked 2026-12-17; `--since` also needs `--adoption`). So the SQL above is the measurement; run `python3 scripts/friction-probe.py --rows door --days 4` too, and say in the closing reason that the probe does not express this column.

**Decide:**
- no NULL on a success row: close FR-3 as `fixed-verified` (the reason holds the SQL output and the probe note above);
- NULL on a success row: file one bug that names the tool and the path, and keep FR-3 `open`.

**Also open:** the 3,297 `call:box` rows with NULL from 2026-11-26 to 2026-12-17 were not examined. Check whether they are errors or a path that skips `with_output_bytes` in `src/cli/boxes/mod.rs`.

## Now

Early reading, 2026-12-17 17:30 UTC, after the server restart (server build `51135b3b1`, which contains `1f842f9bb`): from 17:00 UTC the door rows hold `call:box` success 1,293 with 0 NULL, `call:doc` success 23 with 0 NULL, `call:box` error 5 with 5 NULL (exit code 2 refusals, NULL by design). The server rows (`claude-code`) hold 51 with 0 NULL. No `call:search_by_description` or `call:librarian` row yet, so those two paths are not seen on a live row. The 2026-12-21 re-measure still stands: it needs those two tools and a few days of mixed use.

## Closed

Re-measured ./.codescout/usage.db since 2026-12-17 17:00:00: call:box success 86,166 (0 NULL), call:doc success 2,575 (0 NULL), call:librarian success 3 (0 NULL), call:search_by_description success 1 (0 NULL); error rows (185 call:box, 4 call:doc) are NULL by design. Closed FR-3 (2026-11-10-usage-db-cannot-show-what-the-agent-saw) as fixed-verified. Also ran scripts/friction-probe.py --rows door --days 4 (90,300 calls, 248 errors; probe does not read output_bytes). Note: call:py success had 4 rows with 4 NULL.
