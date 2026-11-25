# Scribe

Hand a large tracker job to a background fork when you are mid-task and work is left for you: about ten entries or twenty box writes. Make a smaller job yourself, a one-line note included. A fork re-reads this conversation, so it costs more than it saves on a small job.

## Launch

    Agent(subagent_type="fork",
          prompt="Scribe: <what to file, in which box>. Read get_guide('scribe').")

- The fork has this conversation. Name the job, not the facts.
- The fork runs in the background: keep working. Its end notice carries its reply.
- While a scribe runs, you write to no box and commit no box path. A second finding waits for the end notice.
- Where the harness has no fork, make the edit yourself at your next pause.

## Contract (the scribe)

- Use the `codescout box` verbs. `codescout box` lists the boxes. `codescout box <key>` prints one box's rules.
- A verb that prints a git line commits nothing: run that line.
- Commit with explicit paths: `git add -- <path>`, then `git commit -m "<message>" -- <path>`. Never a bare `git add -A`; a printed `git add -A -- <paths>` names its paths and is safe to run.
- A box whose readme says `commit: batched` prints `pending: committed at the end of the turn`: run `codescout box flush` before you reply.
- Write in the current checkout. Only when the box refuses a linked worktree, put `--project <main>` right after `box`; `<main>` is the first line of `git worktree list`. Commit the paths with `git -C <main>`.
- Touch no code. Touch no file the parent is editing. Do not continue the parent's task.
- File only what the brief names. When a decision is not yours, write nothing and say so in the reply.

## Reply

At most three lines: the keys filed, the paths committed, anything you refused.
