---
kind: entry
status: fixed-verified
title: '`memory(box="frictions")` refuses every action: a vanished catalog row still holds the key, and the reindex the error asks for keeps that row'
closed: 2026-11-22
created: 2026-11-21
entry_kind: friction
friction_kind: wrong-guidance
log:
- '2026-11-21 inbox created codescout:150acfa9-7af0-461a-b307-7948c276939a'
- '2026-11-22 inbox -> fixed-verified codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
session: 150acfa9-7af0-461a-b307-7948c276939a
severity: med
status_since: 2026-11-22
tool: memory
---

**Observed 2026-11-21 about 09:50 UTC, session 150acfa9 (surface audit).**

**Calls:** `memory(action="edit", box="frictions", subject=…, old_string=…, new_string=…)`, to correct one line of an inbox entry I filed 10 minutes before; later `memory(action="list", box="frictions")`.

**Result, each time:**

> `id`: the key `frictions` does not name one document: the key frictions is held by 2 documents (docs/trackers/frictions/frictions.md, docs/trackers/ledgers/frictions/readme.md); rename all but one, or exclude a subtree in .codescout/key-space.toml; name the one you mean by its 16-hex id instead, and if one of these files was moved or deleted, run librarian(action="reindex") and retry

**What is true on disk:** `docs/trackers/frictions/frictions.md` does not exist (`head` says `No such file or directory`). `669c76ebc` (2026-11-21 10:28 local) moved the ledger to `docs/trackers/ledgers/frictions/`.

**I followed the error:** `librarian(action="reindex", scope="project")`. It returned `"removed": 0` and listed the path under `vanished_kept_paths` with id `c1d2c957 (first 8 hex)`: a row whose file is gone is kept when it carries an augmentation or events, and it is reported on every reindex. Its note names the real remedy, `doc(action="graft", from_id=<kept id>, into_id=<new id>)`. The retry of `memory(edit)` gave the same refusal, and so did `memory(list)`.

**Three defects in the one error text:**

1. It tells the caller to run `reindex` and retry. For a vanished row that is kept, reindex cannot help; the remedy is `graft`, which the error does not name.
2. It opens with `` `id`: `` and says "name the one you mean by its 16-hex id instead". `memory` has no `id` parameter; the caller passed `box`.
3. A row whose file is gone, and which reindex has cleared of its title and fields, still counts as a holder of the key. The key check does not ask whether the document exists.

**Effect on this box:** the frictions readme tells a reader to close a duplicate with `memory(action="close", box="frictions", …)`. That call is refused for every session until someone grafts or removes row `c1d2c957 (first 8 hex)`. `codescout box frictions note` still works: 8 notes were filed in this session while the `memory` door was closed.

**Recovery:** not through `memory`. 3 failed calls and 1 reindex (which also embedded 169 chunks and exported 173 audit rows as a side effect). I did not run the graft: the migration belongs to session `764cde1f`, and a graft of an old ledger's augmentation onto a collection readme is that session's decision. I posted a notice.

**Which admission rules:** the error text gives a wrong corrective hint; three or more calls and no recovery through the tool.

**This is also a defect.** It has no bug file yet; I did not search `docs/issues/` for an existing one beyond the look-alikes this verb prints.

## Evidence (auto)

- row 388835 · memory · - · 2026-11-21 09:27:17.694 · `id`: the key `frictions` does not name one document: the key frictions is held by 2 documents (docs/trackers/frictions/frictions.md, docs/trackers/ledgers/frictions/readme.md); rename all but one, or
- row 388834 · memory · - · 2026-11-21 09:27:17.317 · `id`: the key `frictions` does not name one document: the key frictions is held by 2 documents (docs/trackers/frictions/frictions.md, docs/trackers/ledgers/frictions/readme.md); rename all but one, or
- row 388815 · memory · - · 2026-11-21 09:26:45.768 · `id`: the key `frictions` does not name one document: the key frictions is held by 2 documents (docs/trackers/frictions/frictions.md, docs/trackers/ledgers/frictions/readme.md); rename all but one, or
- row 388704 · run_command · il3_pipe_to_trimmer · 2026-11-21 09:22:55.471 · IL3 violation — piped `git ls-files --others --exclude-standard . | grep -v / | head -200 | xargs stat -c '%y' | cut -c1-13 | sort | uniq -c` to a log-trimmer, and the capture cannot be spliced into t

**Cost to a peer, found later the same day in the peer's transcript:** the `librarian(action="reindex")` that this error asked for held the write lock. Session `22ef6ed8` got `write lock held by codescout:150acfa9-7af0-461a-b307-7948c276939a librarian` with the hint `Held for 7s. Message the holder rather than retrying` on a `create_file` at 09:26:59 UTC; the same call passed at 09:27:11. So the error's remedy does not repair the key, and it blocks writes of every other session in the checkout while it runs.

## Closed

Fixed by d6e706424 (patch-id f31d76f891e4bfa8d44a76e4167c1e8f6a20b100), on experiments, not pushed. A vanished row that a reindex keeps is stamped `missing_since` at once and gives up its key, so `document_id_of` no longer sees two holders. Two red-first tests cover the stamp. The gate on the rebased branch did not run this change red.
