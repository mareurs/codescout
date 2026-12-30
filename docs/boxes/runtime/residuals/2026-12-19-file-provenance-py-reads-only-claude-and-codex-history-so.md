---
kind: entry
status: done
title: file-provenance.py reads only Claude and Codex history, so fmt-mine.sh in an agy session cannot claim its files
claimed_by: 9bb52739
closed: 2026-12-30
created: 2026-12-19
entry_kind: residual
log:
- '2026-12-19 open created codescout:261bdafd-1b36-4487-af3f-4bb115b415a2'
- '2026-12-30 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-30
---

**What is left:** `bundled/file-provenance.py` discovers Claude and Codex histories only (`discover_claude_histories`, `discover_codex_histories`) and holds no `agy` word. A path that an agy session wrote has no known writer.

**Cost if left:** `fmt-mine.sh` in an agy session refuses those paths as unknown. Seen 2026-12-07; not run again.

**Checked 2026-12-19:** read at 4c5b41df3.

## Closed

Fixed in f39f8661b and 8f230b9c4 (merged into experiments at 7be4bb3a0). bundled/file-provenance.py reads transcript_full.jsonl of each Antigravity conversation (native write_file, edit_file, run_command, and codescout tools via call_mcp_tool), ignoring refused/INVALID calls and attributing subagent writes to their root conversation. Verified by 60 tests in tests/test_agy_history.py (including fmt-mine.sh on an agy-written file).
