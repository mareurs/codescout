---
kind: entry
status: open
title: 'build check: a write in a second checkout inside the debounce window of the first is never checked'
created: 2026-12-25
entry_kind: bug
log:
- '2026-12-25 open created codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
severity: low
status_since: 2026-12-25
---

**Summary:** one session keeps one `SessionBuildState`, but `on_source_write` gets its root per call (`src/agent/mod.rs`, near :1615). When a session writes a Rust file in checkout A, and then one in checkout B while A's check runs or its debounce window is open, the check that replays the deferred write runs in A only. B gets no check until the next write there.

**Found by:** the review of the fix of [[2026-12-24-build-check-a-write-inside-the-debounce-window-after-a]], 2026-12-25, by reading. The drain loop had the same gap before that fix. Not reproduced.

**Fix direction:** key the state by root, as `auto_reindex` does with its timers.
