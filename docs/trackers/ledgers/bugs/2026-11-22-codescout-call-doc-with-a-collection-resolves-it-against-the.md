---
kind: entry
status: open
title: '`codescout call doc` with a collection resolves it against the working directory, so a create from a subfolder says no collection has a readme'
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
severity: low
status_since: 2026-11-22
unverified: 'Not established: what resolve_base_dir returns from a subfolder; whether other doc actions with a collection or a rel_path resolve the same way.'
---

**Summary:** `codescout call doc` with `"collection"` resolves the collection against the shell's working directory. From any subfolder of the repository it answers that no collection has a readme, although `codescout box <key> list` from the same folder finds the box.

**Symptom:** From `docs/issues`: `{"ok":false,"error":"no collection \"bugs\" has a readme in docs/trackers/ledgers, streams or temp; pass the key of an existing collection, or the folder of an archived one"}`. The same call from the repository root creates the entry.

**Reproduction:** HEAD `95e9f91e8`. `cd docs/issues`, then `codescout box bugs list` (lists 10 entries), then `codescout call doc '{"action":"create","collection":"bugs","kind":"bug","title":"probe","body":"x"}'` (refused, as above). Run both calls again from the root: the create works.

**Root cause:** Read, not traced: `src/librarian/tools/create_lifecycle.rs:243` takes its root from `resolve_base_dir(ctx, a.repo.as_deref())`, and `load_collection` (`src/librarian/lifecycle/collection.rs:149`) joins `docs/trackers/<lifecycle>/<key>` to that root. The box command resolves the repository root itself, so the two paths disagree. What `resolve_base_dir` returns from a subfolder was not read.

**Evidence:** Two runs on 2026-11-22 in one session, in the order above. The refusal text is quoted verbatim.

**Fix:** None yet. The refusal should name the root it searched, or the create should resolve the repository root as `box` does.

**Tests added:** None.

**Resume:** Read `resolve_base_dir`, then write a test that creates an entry from a subfolder of a fixture repository.
