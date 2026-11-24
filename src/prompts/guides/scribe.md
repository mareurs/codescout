# Scribe

Hand a tracker edit to a background fork when you are mid-task and the edit needs judgment from the conversation or more than about two calls. Make a one-line note yourself.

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
- Commit with explicit paths: `git add -- <path>`, then `git commit -m "<message>" -- <path>`. Never `git add -A`.
- Touch no code. Touch no file the parent is editing. Do not continue the parent's task.
- File only what the brief names. When a decision is not yours, write nothing and say so in the reply.

## Reply

At most three lines: the keys filed, the paths committed, anything you refused.
