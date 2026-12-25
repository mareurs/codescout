---
kind: entry
status: fixed
title: 'build check: a write inside the debounce window after a finished check is deferred and never replayed'
closed: 2026-12-25
created: 2026-12-24
entry_kind: bug
log:
- '2026-12-24 open created codescout:f89fb351-d513-4860-a36f-08913d1233cd'
- '2026-12-25 open -> landed codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
- '2026-12-25 landed -> fixed codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
severity: low
status_since: 2026-12-25
---

**Summary:** in a shared checkout, a source write that lands after a check has ended but less than `debounce` after that check started gets no check. The build verdict then describes the tree before that write, until the next write.

**Root cause (read, not reproduced):** `may_start` (`src/agent/build_check.rs:218`) refuses for two reasons: a check runs, or the debounce window is open. `decide_start` calls `defer()` for both. Only the task of a running check calls `drain_pending`; when no check runs, nobody replays the deferred write. A check that ends fast (a held cargo lock, a skip) leaves the largest gap.

**Found by:** [[2026-12-01-auto-reindex-build-check-is-the-precedent-for-a-debounced]]

**Resume:** write a test for `decide_start` with a finished state and `now` inside the window, then drain after the rest of the window. The auto-reindex task has the trailing shape.

## Now

Fixed by 7e2096b63 and db8e3d295, merged in b4e6805cc, not in the installed build yet. A write that the debounce window refuses starts one task; when the window closes, it checks the write, unless a check that started meanwhile has taken it. Reproduced first: `a_burst_after_a_finished_check_is_checked_once_when_the_window_closes` saw 0 checks before the fix and sees 1 after it. Full gate green.

**Not covered:** a replay that finds the cargo lock held is skipped and not tried again, as every check is. A second checkout is a bug of its own: [[2026-12-25-build-check-a-write-in-a-second-checkout-inside-the-debounce]].

**Verify after the next install:** in a shared checkout, two Rust edits one second apart, the second one breaking the build, lead to a build notice with no third edit.

## Closed

Fixed by 7e2096b63 and db8e3d295, merged in b4e6805cc, installed 2026-12-25 as 4b84adbdf.

Replayed 2026-12-25 through `codescout start` on a throwaway crate, with two live sessions in its registry. Two edits 1.07 s apart, the second one breaking the build, then one `read_file` 8 s later:

- d1ecb398c (before the fix): no notice.
- 4b84adbdf: "your uncommitted edit does not compile", with `src/lib.rs:2`.
- Control, one breaking edit: both builds give the notice.

**For the next replay:** read the notice through any tool but `run_command`; `post_process` returns before the notice for that tool, so it never carries one.
