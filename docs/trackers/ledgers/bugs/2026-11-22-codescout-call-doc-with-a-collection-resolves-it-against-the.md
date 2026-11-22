---
kind: entry
status: fixed
title: '`codescout call doc` with a collection resolves it against the working directory, so a create from a subfolder says no collection has a readme'
closed: 2026-11-22
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-22 open -> fixed codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
severity: low
status_since: 2026-11-22
unverified: 'RESOLVED: resolve_base_dir returns current_project.abs_path, which was the subfolder; read in this session and reproduced with the resolve log line.'
---

**Summary:** `codescout call doc` with `"collection"` resolves the collection against the shell's working directory. From any subfolder of the repository it answers that no collection has a readme, although `codescout box <key> list` from the same folder finds the box.

**Symptom:** From `docs/issues`: `{"ok":false,"error":"no collection \"bugs\" has a readme in docs/trackers/ledgers, streams or temp; pass the key of an existing collection, or the folder of an archived one"}`. The same call from the repository root creates the entry.

**Reproduction:** HEAD `95e9f91e8`. `cd docs/issues`, then `codescout box bugs list` (lists 10 entries), then `codescout call doc '{"action":"create","collection":"bugs","kind":"bug","title":"probe","body":"x"}'` (refused, as above). Run both calls again from the root: the create works.

**Root cause:** `build_tool_context_with` resolved the current project from the process cwd as given, so `abs_path` was `docs/issues`, and `resolve_base_dir` (`src/librarian/tools/create.rs`) returned it. Measured by the log line `current project resolved: abs_path=.../docs/issues` in the repro. Earlier note: `src/librarian/tools/create_lifecycle.rs:243` takes its root from `resolve_base_dir(ctx, a.repo.as_deref())`, and `load_collection` (`src/librarian/lifecycle/collection.rs:149`) joins `docs/trackers/<lifecycle>/<key>` to that root. The box command resolves the repository root itself, so the two paths disagree.

**Evidence:** Two runs on 2026-11-22 in one session, in the order above. The refusal text is quoted verbatim.

**Fix:** `current_project_for` (`src/librarian/current_project.rs`) walks the process cwd up to the nearest `.git`; `build_tool_context_with` (`src/librarian/mod.rs`) calls it. An explicit `LIBRARIAN_CWD` is taken as given.

**Tests added:** `a_process_cwd_in_a_subfolder_resolves_to_the_repository_root`, `an_explicit_cwd_is_taken_as_given_even_in_a_subfolder`, `a_process_cwd_outside_any_repository_stays_itself` in `src/librarian/current_project.rs`. A mutation that drops the walk fails the first.

**Resume:** none. The fix reaches the installed binary at the next `./scripts/rb.sh`; the repro from `docs/issues` is not re-run on a rebuilt binary yet.

## Fix provenance

- **SHA:** `a176978e0` (`experiments`)
- **patch-id:** `85a53b5053957063d3ad8dd8e225b1ffc20529b3`
