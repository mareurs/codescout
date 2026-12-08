# workspace(action: activate) Output

`workspace(action: activate)` answers with a short **orientation card** in text. Every other
`workspace` action answers in JSON.

## Shape

For the project the server started with:

```text
activated my-project (rw) at /home/user/my-project · moved: every caller
index: behind by 6 commits — run codescout index
projects: my-project (.), web (packages/web, depends on my-project)
languages: python, rust
```

For another project the card also lists its memory topics and says how to return:

```text
activated other (rw) at /home/user/other · moved: every caller
index: up_to_date
languages: go
memories: architecture, conventions (+ research/ 4)
Switched project (read-write) — remember to workspace(action='activate', path="/home/user/my-project") when done.
```

The topics are left out for the startup project because the companion plugin's session-start
hook already listed them. A server that started with no project has no such list, so the first
activation shows the topics. `moved` is `every caller`, or `this subagent` for a subagent.

## Lines that appear only when they apply

| Line | When |
|------|------|
| `⚠ concurrent_activation_warning: …` | Another caller moved the server's project moments ago |
| `⚠ repo_name_unconfirmed: <instruction> (<action>)` | No `.codescout/repo.toml` exists, the user has not declined the dialog, and the activation is read-write |
| `⚠ repo_name_error: …` | `repo.toml` exists and cannot be read |
| `projects: …` | A multi-project workspace |
| `security_profile: root` | The profile is not the sandboxed `default` |
| `auto-registered libs: 12 (3 without source)` | Dependencies were registered |
| `not onboarded: …` | The project has no `onboarding` memory (see [Project Hints](project-hints.md)) |
| `linked worktree of …` | The root is a linked git worktree |
| `legacy index …` | A pre-Qdrant index file is still on disk |

## Repo name

The repo's name lives in the committed file `.codescout/repo.toml` at the repo root. On
`repo_name_unconfirmed`, ask the user to confirm or edit the suggested name, then run
`codescout onboard --repo-name <name>`. That command writes the committed file.

## Stale call names in custom instructions

The custom instructions (`.codescout/system-prompt.md`, or `system_prompt` in `project.toml`)
are text the project owns. When they refer to a codescout call that no longer exists, the
`## Project Status (details)` block that follows the card starts with one line:

```text
⚠ The custom instructions (.codescout/system-prompt.md or project.toml) name codescout calls that no longer exist: semantic_search → search_by_description. Fix the file.
```

A name counts when it follows a backtick, precedes `(`, or carries the `mcp__codescout__`
prefix. A bare word is read as prose.

## `workspace(action: status)` for full details

For health checks, memory staleness, drift detection and the commit ids of the index, call
`workspace(action: status)`.
