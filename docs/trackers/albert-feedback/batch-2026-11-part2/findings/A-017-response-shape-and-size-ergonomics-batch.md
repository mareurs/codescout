# A-017 — response shape and size: a batch of small ergonomics findings

- **Kind:** friction
- **Severity:** low
- **Surface:** `references`, `workspace(status)`, `memory`, `doc`, `edit_file`, harness hook
- **Date:** 2026-11-17
- **Build:** afac1bb72

Each item was measured on 2026-11-17 in the codescout repository.

1. **`references` summary shows the shown subset as the count.** `references(symbol="LibrarianRecoverableError", path="src/librarian/tools/mod.rs")` → `373 references in 45 files`, every file group labelled `(7)`. `grep` of one such file finds 49 occurrences. The buffered JSON ends with `"shown": 200, "total": 373` and a pagination hint; the summary the agent reads says neither. Would rather: `(7 of 49)` and `showing 200 of 373` in the first line.
2. **`workspace(status)` is large.** About 5 KB inline: 18 stale memory topics with their changed files and 30 "untracked" names, then a ~4 KB `workspace-state` guide auto-injected on first call. The answer to "which binary, is the index current" is in the first lines. Would rather: counts plus a `detail="memory"` option.
3. **`memory(action="recall", query="outside-root write approval")`.** Five hits all scored 0.43–0.44, the first unrelated; `content` is only the heading line (one empty); `created_at` mixes an epoch string (`"1794377707"`) and ISO (`"2026-11-10T20:54:37.46…+00:00"`). Would rather: a snippet around the match, one timestamp format, a relevance floor.
4. **`memory(action="read", topic="no-such-topic-zz")`** returns the list of all 65 topics (≈3 KB). The message is right; the list is long. Would rather: the 5 nearest names.
5. **`doc(action="get", id="abcd")`** → `unknown artifact id 'abcd'. … an doc(action="move") since then …` (typo "an doc"); the message does not say ids are 16 hex characters, so a short or mistyped id and a stale id look alike.
6. **`edit_file` ack replay** (`edit_file(path="@ack_…")`) answers `{"status":"ok","rel_path":"@ack_…"}`: the handle, not the file that was written. Verified on disk afterwards.
7. **`doc(action="create", collection=…)`** re-injects the flat-tracker guide (`kind: tracker`, `status: active`, `entry_prefix`), which does not apply to a lifecycle collection (stream entry dated 2026-11-16 in the repository, reproduced 2026-11-17). One subagent session did not see it, so it may depend on guide-ledger state.
8. **Native `Write` to the session scratchpad is blocked** by the companion hook ("use create_file") although the scratchpad is described as free for temporary files.

**Expected / Idea:** see each item.

**Repro:** each 1/1 except item 7 (2/3 sessions).

**Evidence:** quoted in the items; no transcript attached.

**Cost:** each costs a retry, a grep to cross-check, or ~5 KB of context.

**Known?** Item 2 and 3 not filed. Item 7: stream entry 2026-11-16 in `docs/trackers/streams/experiments-field-test/`. Others: no.
