# Compact Tool Schemas & `workspace(action: activate)` Safety

## Compact tool schemas

A tool's description and schema travel in the client's requests again and again, so codescout
keeps them short:

- A parameter text says what the parameter is. How to use the tools together is in the server
  instructions and in the guides that arrive with the first call that needs them.
- A description has a limit of 300 characters by default. A test also limits the size of the
  whole tool list, because a limit per tool does not bound the sum.
- A few older spellings still work although the schema does not list them. For example,
  `read_file` reads `offset` and `limit`, and the schema names `start_line` and `end_line`.

See [Tool Description Diet](tool-description-diet.md) for where the long usage notes are.

## Which project a call uses

Each server process has one active project. It is the default for every call that does not name
another one. Two things change the project of a call:

| Need | Use |
|---|---|
| One call, or a few, in another project | `workspace: "<absolute path>"` on the call. It changes nothing for later calls |
| Longer work in another project | `workspace(action: activate, path: "<other>")`, then the work, then activate the first project again |
| Subagents that work in different projects at the same time | See the next section |

```
symbols(name: "Foo", workspace: "/home/me/project-a")
run_command(command: "cargo test", workspace: "/home/me/project-b")
```

Every tool except `workspace` and `get_guide` accepts `workspace`. Calls with different values
do not affect each other, also when they run at the same time.

An activated project is open for writing, at home and elsewhere. When the main agent goes to
another project and does not come back, its later calls read and write there.

## Subagents

What a subagent's `activate` moves depends on whether the server can tell the subagent from its
parent:

| Client | A subagent's `activate` moves |
|---|---|
| Claude Code with the companion plugin, OpenCode | only that subagent. Its later calls need no `workspace` |
| Codex | the subagent's own server process. That process starts in the folder of the session, not in the project that the parent activated |
| A client that does not identify its callers | every caller of the server, the parent included |

The answer to `activate` says which case applies: `moved: this subagent` or
`moved: every caller`. A subagent that reads `every caller` must activate the first project again
before it ends.

In Codex, and in a client that does not identify its callers, pass `workspace` on every call of a
subagent. It is the only safe way when subagents work in different projects at the same time.

A subagent that moved alone keeps its project when the server restarts. If that folder is gone,
its calls are refused until it activates another project or passes `workspace`; they never run in
the parent's project instead. Such a subagent cannot activate a member of the current workspace:
it passes `project_id` or `workspace`.

## Warnings

- **Reminder to return.** An `activate` that leaves the first project ends with the call that goes
  back. [`workspace` Output](activate-project-output-optimization.md) shows the full answer.
- **`concurrent_activation_warning`.** The answer to an `activate` that replaces, within a few
  seconds, a different project that another caller activated.
- **`_workspace_notice`.** Another caller moved the active project, and your call named no
  project. It says who moved it and where to, once for each move, and names the fix: pass
  `workspace`.

The last one needs to know who calls, so it does not appear in a client that does not identify its
callers. The warnings report a wrong project; they do not prevent it. Only `workspace` on the call
does.
