---
kind: entry
status: fixed
title: 'build check: a write in a second checkout inside the debounce window of the first is never checked'
closed: 2026-12-25
created: 2026-12-25
entry_kind: bug
log:
- '2026-12-25 open created codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
- '2026-12-25 open -> landed codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
- '2026-12-25 landed -> fixed codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
severity: low
status_since: 2026-12-25
---

**Summary:** one session keeps one `SessionBuildState`, but `on_source_write` gets its root per call (`src/agent/mod.rs`, near :1615). When a session writes a Rust file in checkout A, and then one in checkout B while A's check runs or its debounce window is open, the check that replays the deferred write runs in A only. B gets no check until the next write there.

**Found by:** the review of the fix of [[2026-12-24-build-check-a-write-inside-the-debounce-window-after-a]], 2026-12-25, by reading. The drain loop had the same gap before that fix. Not reproduced.

**Fix direction:** key the state by root, as `auto_reindex` does with its timers.

## Now

Fixed by 31d762f29 and 04479db8b, merged in d99256c1e, not in the installed build yet. The state is kept by root (`BuildChecks`), so a write in a second checkout has its own check, and a notice names its checkout. Reproduced first: two tests failed with one state for all roots, and a third one failed when the wiring used the active project.

**Verify after the next install:** in one session, a Rust write in checkout A and, within a second, a breaking one in a shared checkout B through `workspace` lead to a notice with `Checkout: <B>`.

## Closed

Verified on the installed build 0f203b22a, 2026-12-25, through `codescout start` with two throwaway crates, each shared by two live sessions: a write in A, then at once a breaking write in B through `workspace`. 8 of 8 runs gave the notice, with `Checkout: <B>`; on 4b84adbdf 2 of 8 did. The old build missed the write only when it landed while the check of A ran.
