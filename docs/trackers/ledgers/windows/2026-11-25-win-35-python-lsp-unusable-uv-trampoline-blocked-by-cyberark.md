---
kind: entry
status: open
title: 'WIN-35: Python LSP unusable: uv trampoline blocked by CyberArk EPM'
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** WIN-35
**Area:** tooling
**Since:** 2026-08-07
**Ref:** session 2026-08-07 observation
**Old status:** open
**Summary:** Python LSP unusable on this host: `pyright`/`pyright-langserver` in `~/.local/bin` are uv trampoline `.exe` shims that fail with `uv trampoline failed to spawn Python child process / permission denied (os error 5)` after ~35s, so `edit_code` times out with `LSP request timed out after 30s: initialize` on every `.py` file and Iron Law 2 is unsatisfiable for Python here (fall back to `edit_file`). Cause is **CyberArk EPM** application control blocking the trampoline from spawning its Python child — **not** the WIN-18 CrowdStrike quarantine vector, which an earlier revision of this entry wrongly assumed from the shared `os error 5` signature. The two are distinct: WIN-18 *deletes* a freshly written unsigned PE; CyberArk *denies execution* and leaves the file intact. Not fixable from codescout — needs a CyberArk policy exception for the trampoline + venv interpreter; mitigation is a non-trampoline pyright (npm / bundled node). Separately actionable in codescout: surface the child's stderr on LSP init failure — the 35s failure exceeds the 30s init timeout, so a permanent failure reads to the agent as a retryable cold start

`tooling` · **open** · 2026-08-07 · session 2026-08-07 observation
`pyright` shims fail to spawn their Python child after ~35s, so `edit_code` times out on every `.py` file and Iron Law 2 is unsatisfiable for Python here. Not the WIN-18 vector — an earlier revision of the entry assumed that from the shared `os error 5`. Actionable in codescout: surface the child's stderr on init failure, since a 35s permanent failure past a 30s timeout reads as a retryable cold start.
