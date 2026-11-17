---
kind: entry
status: known
title: 'Response shape and size: eight small ergonomics items (summary counts, status size, memory recall, error wording)'
build: afac1bb72
closed: 2026-11-17
created: 2026-11-17
entry_kind: friction
log:
- '2026-11-17 open created codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
- '2026-11-17 open -> known codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
severity: low
status_since: 2026-11-17
surface: references, workspace(status), memory, doc, edit_file, companion hook
---

Source: Albert's batch `albert-feedback-2026-11-part2`, finding A-017, reported 2026-11-17. Eight small items, each measured on 2026-11-17 in the codescout repository. This entry stays open as one batch; split an item into its own entry when it is worked on.

1. **`references` summary shows the shown subset as the count.** `references(symbol="LibrarianRecoverableError", path="src/librarian/tools/mod.rs")` gives `373 references in 45 files`, every file group labelled `(7)`. `grep` of one such file finds 49 occurrences. The buffered JSON ends with `"shown": 200, "total": 373` and a pagination hint; the summary the agent reads says neither. Wanted: `(7 of 49)` and `showing 200 of 373` in the first line.
2. **`workspace(status)` is large.** About 5 KB inline: 18 stale memory topics with their changed files and 30 "untracked" names, then a ~4 KB `workspace-state` guide auto-injected on first call. The answer to "which binary, is the index current" is in the first lines. Wanted: counts plus a `detail="memory"` option.
3. **`memory(action="recall", query="outside-root write approval")`.** Five hits all scored 0.43 to 0.44, the first unrelated. `content` is only the heading line (one empty). `created_at` mixes an epoch string (`"1794377707"`) and ISO (`"2026-11-10T20:54:37.46…+00:00"`). Wanted: a snippet around the match, one timestamp format, a relevance floor.
4. **`memory(action="read", topic="no-such-topic-zz")`** returns the list of all 65 topics (about 3 KB). The message is right; the list is long. Wanted: the 5 nearest names.
5. **`doc(action="get", id="abcd")`** gives `unknown artifact id 'abcd'. … an doc(action="move") since then …` (typo "an doc"). The message does not say that ids are 16 hex characters, so a short or mistyped id and a stale id look alike.
6. **`edit_file` ack replay** (`edit_file(path="@ack_…")`) answers `{"status":"ok","rel_path":"@ack_…"}`: the handle, not the file that was written. Verified on disk afterwards.
7. **`doc(action="create", collection=…)`** re-injects the flat-tracker guide (`kind: tracker`, `status: active`, `entry_prefix`), which does not apply to a lifecycle collection. Reproduced 2026-11-17; one subagent session did not see it, so it may depend on guide-ledger state. (This session saw the same re-injection on `doc(create)` in the `albert-feedback` collection.)
8. **Native `Write` to the session scratchpad is blocked** by the companion hook ("use create_file") although the scratchpad is described as free for temporary files.

**Repro:** Each 1/1, except item 7 (2/3 sessions).

**Re-check 2026-11-17 (server build `325a43f86`):** items 1 (references summary), 3 (memory recall), 4 (memory read of a missing topic: now names a nearest topic but still lists all 75) and 7 (collection create re-injects the flat-tracker guide) reproduce. Item 5 changed: `doc(get, id="abcd")` now says that no document has the key and names the 16-hex id. Items 2, 6 and 8 were not re-run. The four that reproduce are filed as `docs/issues/2026-11-17-response-shape-batch-references-summary-memory-recall-and-collection-create-guide.md`.

**Cost:** Each costs a retry, a grep to cross-check, or about 5 KB of context.

**Known?** Items 2 and 3: not filed. Item 7: stream entry 2026-11-16 in `docs/trackers/streams/experiments-field-test/`. Others: no.
