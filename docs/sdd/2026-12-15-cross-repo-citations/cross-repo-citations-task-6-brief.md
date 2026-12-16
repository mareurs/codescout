> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 6 section after the line of dashes.

# Checked citations of another repository: implementation plan

**Goal:** `codescout box check <collection>` reports a `[[repo/key]]` or `[[repo/key:TOKEN]]` citation in a live entry that names a repository, a document or a token that does not exist, and writes nothing in any other repository.

**Architecture:** A new module `derived/foreign.rs` opens the derived index of another checkout `immutable=1` (no file created or changed), looks a key and a token up in it, and turns a repository name into a verdict. `checkouts::find_named` finds a checkout by its declared name. `box check` takes the citations from the entry text with `grammar::extract` and adds a `cross_repo` finding list and notes.

**Tech Stack:** Rust, `rusqlite` (URI open flags), `git2` (read of `HEAD`), the existing `librarian::identity` and `librarian::derived` modules.

**Spec:** `docs/superpowers/specs/2026-12-15-cross-repo-citations-design.md` (read it first; this plan follows its § Design). Bug: `docs/boxes/quality/bugs/2026-12-14-a-box-entry-cannot-refer-to-a-file-or-an-entry-of-another.md`.

## Global Constraints

- Work in the linked worktree `.worktrees/cross-repo-citations` (branch `feat/cross-repo-citations`, from `experiments`). Targeted tests: `scripts/with-slot.sh cargo test ...`. The gate `./scripts/gate.sh` runs once at integration.
- No write of any kind in a repository other than the one checked: no file, no `-shm` or `-wal`, no lock, no refresh, no build of its index.
- A note never changes the exit code of `box check`; a finding does (`Findings::is_empty`).
- A repository is named by `.codescout/repo.toml` (`repo_name::read`). A repository without it is named `repo` by the index and is not citable.
- Agent-facing text states the current behaviour only, with no history. Every text of the repository is English.
- Commit by path: never `git add` a directory; `git add -- <file>` for each file, then `git commit -m ... -- <those files>`. End each message with `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`. No push.
- One `foreign::open` per repository per `box check` run, not per citation. A collection with no foreign citation opens nothing.

## Review Focus

Each line below has its test in the task that owns the code.

1. A target index whose newest rows are still in the WAL: the view is the older commit, so a missing key is a note, not a finding (Task 1, Task 4).
2. A target folder that the user cannot write to (`.codescout` mode 555): the index is still served (Task 1).
3. A citation that names the citing repository's own name is not foreign (Task 5).
4. An archived or terminal entry with a broken citation is not reported (Task 5).
5. A `workspace.toml` that is absent or unreadable: the check still runs, by scan folders, with a note (Task 4, Task 5).

---

### Task 6: End to end, prompt text, the bug

**Files:**
- Modify: `tests/cli_box.rs` (new test), the prompt surfaces that describe `box check` (find them with `grep -rn "box check" src/prompts .codescout/system-prompt.md`), `docs/boxes/quality/bugs/2026-12-14-a-box-entry-cannot-refer-to-a-file-or-an-entry-of-another.md`.

**Interfaces:**
- Consumes: the `codescout box <collection> check` binary path, as the other tests of `tests/cli_box.rs` run it.

- [ ] **Step 1: Write the failing test** `a_citation_of_another_repository_is_checked_through_the_binary`: two temp checkouts (`citer`, `target`; `target` has `repo.toml`, an entry and a built index; `citer` has a box with one entry citing `[[target/<key>]]` and `[[target/<missing>]]`), a `workspace.toml` that holds both in one umbrella, set through `LIBRARIAN_WORKSPACE`. Assert: exit code 1; stdout names the missing key once and not the present one; after the run, the listing of `target/.codescout/` is unchanged. Then delete `target/.codescout/derived.db` and assert exit code 0 and a `not checked` note.

- [ ] **Step 2: Run to verify it fails.** Run: `scripts/with-slot.sh cargo test --test cli_box a_citation_of_another_repository`. Expected: FAIL before Task 5 is merged into the worktree, PASS after.

- [ ] **Step 3: Prompt text.** Where a prompt surface lists what `box check` reports, add one line: a `[[repo/key]]` citation of another repository is checked against that repository's derived index, read-only; a repository that is not served is a note. State the current behaviour only.

- [ ] **Step 4: The bug.** In the bug of 2026-12-14, correct the Evidence: the index does write a `cross_repo` edge; the grammar parses the form; the gap was that `box check` read no citation and no repository was found by name. Record the decisions of the spec in § Suggested fix. Do not close it: closing waits for the merge (`codescout box quality/bugs` verbs, provenance as for the nested-collections bug).

- [ ] **Step 5: Gate and commit.** Run `./scripts/gate.sh` once in the worktree (long: `run_in_background=true`, wait for the wake). Commit the files by path: `feat(box): checked citations of another repository, end to end`.

---

