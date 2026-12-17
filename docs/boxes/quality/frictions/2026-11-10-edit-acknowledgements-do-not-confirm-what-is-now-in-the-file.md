---
kind: entry
status: fixed-verified
title: Edit acknowledgements do not confirm what is now in the file
closed: 2026-12-17
created: 2026-11-10
entry_kind: friction
fr: FR-10
friction_kind: other
log:
- '2026-12-17 open -> fixed-verified codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
severity: low
status_since: 2026-12-17
tool: edit_code, edit_file
---

## FR-10 — Edit acknowledgements do not confirm what is now in the file

**Valid:** dated 2026-11-10

**Kind:** other (response shape) · **Tool:** `edit_code`, `edit_file` · **Severity:** low

**Status:** open

After 923 of 10,685 successful edits that carry a path (9%; 188 principals, 108 sessions), the agent reads the same path again within 2 calls. 494 of those re-reads use `read_file` with `force=true`. The acknowledgement is `{status, wrote_to, rel_path}` only. Separately, `edit_stale_match` fired 147 times on `edit_file` (49 sessions), and for 73 of 143 path-bearing rows the agent had made a successful edit to that file after its last read. One fact weakens the obvious fix: the median acknowledgement is 158 bytes for edits that were re-read and 148 bytes for the rest, so acknowledgement size does not predict a re-read.

**Checked 2026-11-11, no change.** The acknowledgement size gives no support to a fix (see Detail). The stale-match half already has a repair path: the `edit_file` miss message names the nearest content and its line span (`not_found_msg`, in place since `857f9fc56`, 2026-06-04, so it was live for the whole window). Measured on `usage.db`, 30 days to 2026-11-11, filter `tool_name='edit_file'`, `outcome<>'success'`, `error_msg LIKE '%old_string not found%'`: 160 misses with a following call in the same session. The next call was `edit_file` for 83 (77 succeeded, 6 failed), `grep` 28, `read_file` 23, `run_command` 12, `edit_code` 8, `symbols` 5, `create_file` 1. So 48% of misses end with a successful retry in one call. A miss costs one call, not lost work. The count differs from the 147 above because the filter differs. Not shown: whether the retries used the nearest-content text.

**Detail:** [[edit-acknowledgements-do-not-confirm-what-is-now-in-the-file]]

**Index row:** | FR-10 | 2026-11-11 | low | other | edit_code, edit_file | open | **Edit acknowledgements do not confirm what is now in the file** — 9% of edits are re-read; hypothesis is weak |

## Closed

Swept 2026-12-17 (D16). CAP-18 (80521d08a, 29e1e85f7, 009171c8b): edit_file, edit_code and create_file answers carry post-write lines and checked (src/tools/write_report.rs). They do not echo content.
