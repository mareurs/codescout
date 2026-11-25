---
kind: entry
status: open
title: 'WIN-27: first full wine suite showed 20 pre-existing failures'
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** WIN-27
**Area:** test-portability
**Since:** 2026-07-02
**Ref:** docs/issues/archive/2026-07-02-windows-gnu-wine-20-test-failures.md
**Old status:** open
**Summary:** first full wine suite (windows-gnu CI) showed 20 pre-existing failures; 8-test guide_hint cluster FIXED 2026-07-05 (make_server now seeds LIBRARIAN_WORKSPACE so build_tool_context does not depend on the absent ~/.config workspace under wine) and un-skipped in CI, verified 10 pass/1 ignored under wine; 12 remain skipped (symbols/glob-walk emulation quirks, preflight/gitignore, markdown compact, run_command quoting, head_sha) plus validate_prune_request_gates (the one real-Windows MSVC failure)

`test-portability` · **open** · 2026-07-02 · `docs/issues/archive/2026-07-02-windows-gnu-wine-20-test-failures.md`
The 8-test `guide_hint` cluster was fixed 2026-07-05 and un-skipped; 12 remain skipped as emulation quirks.

**Valid:** dated 2026-07-02
