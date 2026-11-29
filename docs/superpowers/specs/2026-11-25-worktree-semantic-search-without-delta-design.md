---
anchors:
- src/tools/semantic/semantic_search.rs#classify_worktree_index_state sha256:727d069f0ec6f96d54731cb4a15a627b0741a0df23c67c579a6cb0aff18994db
- src/tools/semantic/semantic_search.rs#approximate_main_plan sha256:2851a6327dc6bdb73200c0c2ffc5f7559d56adb34e26bf89ff3a2a52dc579c68
- src/tools/semantic/semantic_search.rs#approximate_main_opts sha256:b0e2b1d2b1a77868dcd3c9e19aff631f32f73b23d0dc1249a927654350381cd7
- src/tools/semantic/semantic_search.rs#worktree_approximate_note sha256:0ee0023acf55588398b5fc1b4e14919e9dca0323b310af2f04486ef62e842bd2
- src/retrieval/index_state.rs#read_index_state sha256:5bc7c2ffb04559ce52ebd06081d618d3c8514843fc138539508da37fc2cf15f0
---

# semantic_search in a worktree with no delta index: design

Date: 2026-11-25. Size: small change. Status: awaiting approval.

## Intent and why

In a linked worktree that has no delta index, `semantic_search` returns no results and a hint to run `index(action="build")`. Agents rarely run that call, so they get nothing and fall back to `grep`. Usage data (14-day window, [[2026-11-10-semantic-search-is-almost-unused:FR-16]]) shows 4 of 14 calls ended this way. Most agent work in this repository happens in worktrees. The tool must answer in one call.

## Goals

- In the `NotIndexed` state, one call returns ranked results from the main index.
- The response says how many changed files it did not search, and how to fix that.
- `semantic_search` stays read-only. Only `index(action="build")` writes a delta.

## Non-goals

- No automatic build of the delta.
- No change to the `Healthy` and `Suspect` states, or to `dirty_paths`.
- No change to how other tools promote `semantic_search` (separate work).

## Anti-goals

- A result from main must never present a stale version of a file that the worktree changed. Excluded files must not appear.
- The hint text must not claim exactness. The result set is approximate.

## Approaches considered

1. Better hint only. Rejected: the agent still gets no results.
2. **Serve main's index with an approximate exclusion set. Chosen.**
3. Build the delta on the first call. Rejected: it breaks the read-only rule, costs seconds to minutes, and fails when the embedder is down.

## Design (approach 2)

When `classify_worktree_index_state` returns `NotIndexed` (`src/tools/semantic/semantic_search.rs`):

1. Read `last_indexed_commit` of the main project with `read_index_state` (`src/retrieval/index_state.rs`).
2. Compute the changed set in the worktree: `git diff --name-only <last_indexed_commit>` plus untracked files that git does not ignore.
3. Query the main project with that set as `exclude_paths` on `SearchOpts`. The merged-query path already supports this.
4. Add one response string field with the number of excluded files and the text `run index(action="build") here to search them`.
5. If step 1 or 2 fails (no commit recorded, commit not resolvable, git error), keep today's behavior: empty results and the existing hint.

## Constraints

- The changed set is approximate. The main index may come from a dirty main tree, not from `last_indexed_commit`. The response field must say "approximate".
- The git call must have a timeout and must not run once per result.
- `Suspect` stays as it is: it must never read as "nothing is dirty".

## Tests the builder must write

- A worktree with one edited file: the file does not appear in results, and a file that did not change does appear.
- An untracked file is in the excluded count.
- Both directions of the fallback (step 5): git failure gives the old hint, success gives results.
- `Healthy` state output is byte-identical to before.

## Left to the builder

- Exact name and shape of the response field (follow `drift_note` style).
- Where the git call lives (`src/retrieval/` next to `drift.rs` is the likely place).
- Prompt surfaces: review per `src/prompts/README.md`, because the response shape changes.
