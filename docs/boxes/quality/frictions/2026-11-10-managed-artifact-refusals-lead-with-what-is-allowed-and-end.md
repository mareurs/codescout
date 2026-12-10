---
kind: entry
status: open
title: Managed-artifact refusals lead with what is allowed and end in shell reads
created: 2026-11-10
entry_kind: friction
fr: FR-8
friction_kind: wrong-guidance
severity: med
status_since: 2026-11-10
tool: edit_file, read_file
---

## FR-8 — Managed-artifact refusals lead with what is allowed and end in shell reads

**Valid:** dated 2026-11-10

**Kind:** wrong-guidance · **Tool:** `edit_file`, `read_file` · **Severity:** med

**Status:** open

**Fix (edit_file half):** committed in `61d06f320` (patch-id `5e64ca01601625ae67bb11b2adf2810f22f315b6`), 2026-11-11. The stamped-file refusal now opens on what is refused and gives the body route before the frontmatter route. The 110 `read_file` refusals and the shell-read route are unchanged: the hint already names `doc(get)`, and the guard cannot see the shell. Checked live on a rebuilt server (2026-11-11): a plain `old_string`/`new_string` `edit_file` call on a stamped bug file was refused with the new opening, the body route before the frontmatter route and the closing line that reads are never refused; nothing was written. Whether the 14 immediate retries per 90 refusals drop is not yet measured.

Librarian-managed refusals cost 200 rows: `edit_file` 90 (40 sessions) and `read_file` 110 (68 sessions). The `edit_file` message opens with "Reads and BODY edits are allowed directly, but only via a call that can prove it stays in the body", then refuses the plain `old_string`/`new_string` form the agent just used. 14 of the `edit_file` refusals were immediately retried as `edit_file`. For the 110 `read_file` refusals, the next call was `doc(get)` 36 times, the same `read_file` 21 times and a shell read 25 times (for example `sed -n '60,300p' docs/trackers/…`, row 182655). The shell route makes the guard advisory. This session met the same refusal when it read `docs/trackers/frictions/index.md`.

**Detail:** [[managed-artifact-refusals-lead-with-what-is-allowed-and-end-in-shell-reads]]

**Index row:** | FR-8 | 2026-11-11 | med | wrong-guidance | edit_file, read_file | open | **Managed-artifact refusals lead with what is allowed and end in shell reads** — 200 rows |

## Now

Verified on 2026-12-10. The refusal for `docs/trackers/operator-rules.md` still proposed the former 16-hex ID even though `doc get` now requires a document key. I reproduced the refusal, the rejection of the old ID and the successful read with the key returned by `find`. See [[2026-12-10-managed-ledger-refusal-suggests-legacy-ids-rejected-by-doc]].

The refusal now gives a quoted `codescout call doc` path query and uses the returned key in the applicable commands. A smoke test followed the emitted `find` and `get` for an archived ledger in a path containing an apostrophe via both Markdown and raw reads. The emitted allocation and prose edit commands worked on a temporary active ledger.

Commit `d6100d5fa8bfe7061564852906a12b0ad6ee3a63`, stable patch-id `e9b4ea851409d8e084d66fb02e3bd70a89fc4bde`. `./scripts/gate.sh --check` passed. This is a local verification of the recovery route.
