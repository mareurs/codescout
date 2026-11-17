# coordinating-shared-checkout — reference

## Why these three mechanisms

Sessions that share a checkout commit as the same git author, from the same tree, seconds
apart. Author name, commit adjacency and the dirty-file list therefore carry no ownership
signal. A `Session-Id:` trailer makes "whose commit is this?" answerable from the commit
itself, forever. Once every commit names its session, a pre-push hook can refuse to publish a
commit whose session is not the pusher's, and the notice board tells the affected sessions
what changed under them.

## File fallback layout

```
<main worktree>/docs/notices/
  20261116T101500123456Z-1a2b3c4d-ci-gate-now-runs-the-schema-check.md
<git common dir>/notice-cursors/<session id>      one line: the newest notice name seen
```

- File names sort by UTC time, so "newest first" is a reverse name sort and needs no index.
- Writes go to a dot-prefixed temp file and are renamed: a reader never sees half a notice.
- The board lives under the **main** worktree so sessions in linked worktrees share it.
- Cursors live inside the git common dir: never committed, never swept by `git add`.
- First `read` of a session shows notices from the last 3 days, at most 8. Later reads show
  everything after the cursor. `--peek` leaves the cursor; `--all` ignores it.
- A session never sees its own notices (matched on the first 8 characters of its id).
- Control characters and U+2028/U+2029 become spaces on output, so a notice cannot fake
  extra turns or headers in the reader's context.
- No relevance filter: the reader judges relevance itself. Keep refs precise for that reason.
- Retention: delete old files by hand or in a periodic job; nothing expires them.
- The board is untracked in the working tree, so a peer's `git add -A` sweeps it. Either commit
  notices only by explicit path, or add `docs/notices/` to `.git/info/exclude` so it never shows.
- A body keeps its newlines, so a sender can write text that looks like a heading. The footer
  line is always printed after it; the header line (`from session … at …`) is the trusted part.

### Showing notices automatically in Claude Code without the plugin

Add a hook in `.claude/settings.json` (or the user settings) so new notices reach the model:

```json
{
  "hooks": {
    "SessionStart": [{ "hooks": [{ "type": "command",
      "command": "python3 \"$CLAUDE_PROJECT_DIR\"/.claude/skills/coordinating-shared-checkout/scripts/notices.py read --quiet" }] }],
    "UserPromptSubmit": [{ "hooks": [{ "type": "command",
      "command": "python3 \"$CLAUDE_PROJECT_DIR\"/.claude/skills/coordinating-shared-checkout/scripts/notices.py read --quiet" }] }]
  }
}
```

Adjust the path to where the skill is installed. Stdout of these two hook events is added to
the model's context. Every printed notice already ends with the data-not-instruction line.

## Session id sources

| harness | variable |
|---|---|
| Claude Code | `CLAUDE_CODE_SESSION_ID` (set in every child process, current after `/clear`) |
| anything else | export `AGENT_SESSION_ID` in the session's shell |

A subagent inherits its parent's id, so its commits count as the parent's: the unit of
ownership is the window that shares the tree. After `/clear` a Claude Code session gets a new
id, and its earlier commits then count as foreign to it; ack them by id if your user agrees.

## Push guard semantics

- Range per pushed ref: `<remote sha>..<local sha>`, or, for a new branch, every commit not
  already on that remote.
- A commit is foreign if **any** of its Session-Id values differs from yours (an amended
  commit carries both ids and needs the ack).
- Untrailered commits pass with a note. They name no session; the guard cannot vouch for them.
- `SESSION_PUSH_ACK=<id>` matches the full id. An ack that matched nothing is reported.
- Deleting a remote branch is not checked (nothing is published).
- No session id in the environment: the guard does nothing. A human at a terminal decides.

### The ladder: clearing a mixed stack without any ack

When your commit sits on top of another session's, you cannot push yours alone: a push sends
the whole prefix. Ask the session that owns the lowest commit to push it by refspec, then the
next one, up to yours. Check `git rev-list --count origin/<branch>..<your-sha>` is `1` before
you push your rung. An authorisation names a set of commits; a branch push sends a prefix —
re-derive the range right before pushing, because a peer may have committed on top meanwhile.

## Shared-tree hygiene that goes with it

- Commit by pathspec in one command (`git commit -- <paths>`), never `git add -A` or
  `git add <dir>`: the index is shared, and a broad add takes peers' files.
- Push by refspec, never a bare `git push`: another session may have changed the checked-out
  branch since your commit.
- Never `reset` to a relative ref (`HEAD~1`) on a shared branch; quote the sha you read.
- Do not `checkout` back to recover from a foreign checkout; it moves the tree under everyone.

## Plugin vs fallback

| | session-bridge plugin | file fallback |
|---|---|---|
| platform | Linux only (reads `/proc`, Claude message sockets) | any OS with git and Python 3 |
| delivery | hooks inject relevant notices into context | `notices.py read`, or the hook above |
| relevance | a model filter, needs a quoted match in your transcript | none; reader judges |
| cost | filter calls and asks are billed | none |
| asking a peer | `ask_session` (read-only fork) | ask through user or harness messaging |
| backup notice from a commit | yes, for watched paths | no |
