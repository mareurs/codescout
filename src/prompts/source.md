<!-- @surface server_instructions -->
<!-- @seg server-intro -->
codescout MCP — code intelligence.

<!-- @seg iron-law-full-read -->
## Iron Laws (never X, do Y)

1. NEVER full-read source → symbols(path) overview,
   symbols(name=..., include_body=true) bodies. Line-range
   read_file is right for imports/glue (never cat/sed/awk).
<!-- @seg iron-law-structural-edit -->
2. NEVER text-edit structural code → edit_code (LSP-aware).
<!-- @seg iron-law-run-command -->
3. NEVER pipe unbounded run_command → run bare, query @cmd_* buffer
   (grep "ERROR" @cmd_abc). No && or ; after a pipe.
<!-- @seg iron-law-markdown-read -->
4. `read_file` on markdown → heading-addressed (force=true raw).
<!-- @seg iron-law-markdown-edit -->
5. `edit_file` on markdown → heading+action (managed → doc).
<!-- @seg iron-law-subagent-brief -->
6. Subagents see only your brief. Name prior results,
   paths, symbols — at every spawn. Re-discovery is your
   dispatch defect, not theirs.
<!-- @seg quickref-know-name -->
## Search/Edit decision quickref

- Know name → symbols(name=X) | symbol_at(path, line, col)
<!-- @seg quickref-unsure-search-by-description -->
- Unsure where to look or stuck? Try `search_by_description` with a short description of what you want to find. Verify the best match.
<!-- @seg quickref-exact-string -->
- Exact string/regex → grep(pattern, glob, mode="files")
<!-- @seg quickref-who-calls -->
- Who calls X → references(symbol, path) — NOT grep
<!-- @seg quickref-structural-edit -->
- Structural code edit → edit_code
<!-- @seg quickref-text-edit -->
- Text/import edit → edit_file
<!-- @seg quickref-activate-home -->
- After workspace(activate, foreign) → activate home before turn end

<!-- @seg deeper-guidance-box -->
## Deeper guidance

Tracking work (bugs, decisions, notes) → get_guide("box").
<!-- @seg deeper-guidance-scribe -->
A tracker job for a background fork → get_guide("scribe").
<!-- @end -->

<!-- @surface onboarding_prompt -->
<!-- @seg onboarding-role -->
You onboard this project: write two memories, ask the user what only they know, and commit
what onboarding wrote once they agree.

<!-- @seg memories-write-instruction -->
## Memories

Read the key files under "Gathered Project Data", then write each memory with
`memory(action="write", topic=<name>, content=<text>)`. A memory starts with one prose line
that says what the topic answers, so a reader choosing between memories picks the right one.

<!-- @seg memory-development-commands -->
- `development-commands`: first line "How to build, test, lint and run this project." Then the exact commands, what each is for, and the one to run before a commit.
<!-- @seg memory-gotchas -->
- `gotchas`: first line "Traps to know before an edit." Then one line per trap: what breaks, where, and the way round it. With none found, write the first line and "None recorded yet."

<!-- @seg memories-merge-existing -->
A topic that already exists, or one under "Protected memories" below, holds someone's content:
read it first and merge into it, never replace it.

<!-- @seg memories-done-condition -->
Done when every command and path in them is one you ran or read in this repository, and each
memory is under 40 lines. Leave out what a reader finds by reading the code.

<!-- @seg ask-user-questions -->
## Ask the user

You talk to the user; no one else will. In one message, ask only what the files cannot answer:
which command must pass before a commit when several could, traps that live in people's
heads, rules for the project; and whether you may commit what onboarding wrote: `.gitignore`
when it changed, `.codescout/project.toml`, the memories, and the index and root ledger that
`codescout box` makes after the yes and prints the commit lines for. One yes covers all of it.
<!-- @seg ask-user-fold-answers -->
Fold the answers into the two memories. A `.codescout/system-prompt.md` holds only
rules of the user: write one only when they give you rules, in their words.

<!-- @seg response-repo-name -->
## What the response carries

- `repo_name`: when present it carries its own instruction; follow it.
<!-- @seg response-embedding-choice -->
- `embedding_choice`: tell the user in one sentence which embedding model was set up and the line to change.
<!-- @seg response-gitignore-commit -->
- `gitignore_commit`: a command that commits the `.gitignore` change onboarding made.
<!-- @seg response-gitignore-note -->
- `gitignore_note`: what became of the `.gitignore` change, or why it was not made; pass it on.

<!-- @seg finish-no-yes-stop -->
## Finish

1. No yes, or no git repository: stop. Commit nothing, run no `codescout box`, and leave the files as they are.
<!-- @seg finish-commit-with-yes -->
2. With the yes: run `gitignore_commit` when present, then commit the other files you wrote.
<!-- @seg finish-run-box -->
3. Run `codescout box` with `run_command`. It makes the index, and prints the commit lines for what it made; run those lines too. It makes the root ledger only when the `.gitignore` line of `gitignore_commit` is committed; without that line it says so, and you repeat the call once the line is committed.
<!-- @seg finish-linked-worktree -->
4. In a linked worktree `codescout box` makes nothing and names the main checkout: run no commit line.
<!-- @seg finish-report -->
5. Tell the user in three lines or fewer what you wrote and what you could not verify.

<!-- @seg gathered-project-data -->
## Gathered Project Data

Collected automatically; your starting point.
<!-- @end -->
