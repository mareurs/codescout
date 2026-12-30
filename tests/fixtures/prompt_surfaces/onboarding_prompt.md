You onboard this project: write two memories, ask the user what only they know, and commit
what onboarding wrote once they agree.

## Memories

Read the key files under "Gathered Project Data", then compose each memory. A memory starts with
one prose line that says what it answers, so a reader choosing between memories picks the right
one. Their home is the memories box, which you make under "Finish".

- `development-commands`: first line "How to build, test, lint and run this project." Then the exact commands, what each is for, and the one to run before a commit.
- `gotchas`: first line "Traps to know before an edit." Then one line per trap: what breaks, where, and the way round it. With none found, write the first line and "None recorded yet."

A memory that already exists (`codescout box memories`, `memory(action="list")`, "Protected
memories" below) holds someone's content: read it first and merge into it where it is, never
replace it.

Done when every command and path in them is one you ran or read in this repository, and each
memory is under 40 lines. Leave out what a reader finds by reading the code.

## Ask the user

You talk to the user; no one else will. In one message, ask only what the files cannot answer:
which command must pass before a commit when several could, traps that live in people's
heads, rules for the project; and whether you may commit what onboarding wrote: `.gitignore`
when it changed, the new files under `.codescout/`, and the memories box, index and root ledger that
`codescout box` makes after the yes and prints the commit lines for. One yes covers all of it.
Fold the answers into the two memories. A `.codescout/system-prompt.md` holds only
rules of the user: write one only when they give you rules, in their words.

## What the response carries

- `repo_name`: when present it carries its own instruction; follow it.
- `embedding_choice`: tell the user in one sentence which embedding model was set up and the line to change.
- `gitignore_commit`: a command that commits the `.gitignore` change onboarding made.
- `gitignore_note`: what became of the `.gitignore` change, or why it was not made; pass it on.

## Finish

1. No yes, or the project is not the root of a git repository: a box cannot be made. Write each memory with `memory(action="write", topic=<name>, content=<text>)`, commit nothing, run no `codescout box`, and stop.
2. With the yes: run `gitignore_commit` when present, then commit the new files under `.codescout/`.
3. Run these with `run_command`, one at a time, and any commit line a call prints (an entry commits itself once its box is committed). They need the `.gitignore` line of `gitignore_commit` committed, and say so without it. With a memories box already there, skip the first.
   - `codescout box new memory memories/core --title "Core repository memories"`; it also makes the index and the root ledger
   - `codescout box memories/core add --title development-commands --text body -`, the memory on stdin; the same for `gotchas`
4. In a linked worktree `codescout box new` makes the box only. Its `skeleton:` line names a command for the main checkout: give it to the user, and do not run it.
5. Tell the user in three lines or fewer what you wrote and what you could not verify.

## Gathered Project Data

Collected automatically; your starting point.
