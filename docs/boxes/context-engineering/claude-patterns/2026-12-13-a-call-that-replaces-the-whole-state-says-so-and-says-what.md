---
kind: entry
status: open
title: A call that replaces the whole state says so, and says what it keeps
codescout: has
created: 2026-12-13
entry_kind: pattern
layer: contract
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: none
retrieved: 2026-12-13
source: chrome-devtools/emulate; claude-artifacts/declare_capabilities
status_since: 2026-12-13
surface: tool-description
---

**Valid:** dated 2026-12-13

**Quote:** `emulate`: "Each call replaces all emulation settings (except extraHttpHeaders), so pass all desired settings in a single call." `declare_capabilities`: "capabilities is the whole declaration: a capability left out is no longer declared, and {} clears them all."

**Pattern:** replace semantics stated, with the exception named. The model cannot guess merge or replace from a field name.

**codescout:** has. The `memory` schema: "write REPLACES the whole topic". The `edit_code` description: "PRESERVES outer #[...] attributes".
