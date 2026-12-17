---
kind: entry
status: open
title: 'FR-3: re-measure output_bytes of door rows on 2026-12-21 and close the friction or keep it open'
created: 2026-12-17
entry_kind: residual
log:
- '2026-12-17 open created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**When:** on or after 2026-12-21, so the binary that carries `1f842f9bb` (built 2026-12-17 16:57 UTC by `./scripts/rb.sh`) has written about four days of door rows.

**What:** FR-3 (`docs/boxes/quality/frictions/2026-11-10-usage-db-cannot-show-what-the-agent-saw.md`) stays `open` until the door rows of `codescout call` carry `output_bytes`. The fix is `1f842f9bb`; bug `2026-12-17-codescout-call-rows-carry-no-output-bytes-49-of-door-rows-21` is `fixed`, and one live row (`call:doc`, id 630678, `output_bytes` 253) confirmed it.

**Command (read-only):**

```
sqlite3 -readonly ./.codescout/usage.db "select tool_name, count(*), sum(output_bytes is null) from tool_calls where client_name='door' and called_at >= '2026-12-17 17:00:00' group by tool_name order by 2 desc;"
```

**Read it as:** every `call:doc`, `call:search_by_description`, `call:librarian` and `call:box` row that ended in success should have a value. A NULL on a success row is a defect. A NULL on an error row is by design (an error records none). Then run `python3 scripts/friction-probe.py --rows door --since '2026-12-17 17:00:00'` and read the column coverage it prints.

**Decide:**
- no NULL on a success row: close FR-3 as `fixed-verified` (it needs the probe output in the reason);
- NULL on a success row: file one bug that names the tool and the path, and keep FR-3 `open`.

**Also open:** the 3,297 `call:box` rows with NULL from 2026-11-26 to 2026-12-17 were not examined. Check whether they are errors or a path that skips `with_output_bytes` in `src/cli/boxes/mod.rs`.
