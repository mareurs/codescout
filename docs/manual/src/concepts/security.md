# Security & Permissions

codescout is designed to be safe to run autonomously: an agent can explore
any codebase it needs to understand, but it **cannot write outside its current
project without explicit opt-in**. This page explains the model, the defaults,
and the configuration knobs.

## The Core Model

The permission model is asymmetric by design:

| Operation | Default | Restriction |
|---|---|---|
| **Read** | Permissive — anywhere on disk | Deny-list of sensitive locations |
| **Write** | Restricted — project root only | Hard boundary; opt-in escapes via config |
| **Shell** | Enabled by default | Disable via `shell_command_mode = "disabled"`, which also hides `run_command`; cwd sandboxed to project root |
| **Git** | Enabled | Can disable per-project |

This asymmetry is intentional. An agent doing code intelligence work legitimately
needs to read widely — library source, system headers, adjacent repositories.
But writes touching unrelated projects or system files would be a serious
mistake. The boundary keeps agents capable and safe simultaneously.

## Why Write Restriction Matters for Agents

When an agent runs autonomously with multiple parallel tool calls in flight, a
write-boundary violation produces a `RecoverableError` — not a fatal crash. This
means:

- The agent receives a clear error message and a corrective hint
- **Sibling parallel tool calls are not aborted** — the rest of the work
  continues uninterrupted
- The user is never asked to intervene mid-task for a permissions issue

Writes outside the project root are blocked, not just warned about. This is
intentional: the boundary needs to be hard for the safety guarantee to hold.

## Read Policy

`read_file`, `grep`, `tree` (with glob), and all symbol tools can read from
any path on the filesystem, subject to one restriction: the **built-in deny
list**.

### Built-in Read Deny List

These locations are always blocked, regardless of configuration:

```
~/.ssh
~/.aws
~/.gnupg
~/.config/gcloud
~/.config/gh
~/.docker/config.json
~/.netrc
~/.npmrc
~/.kube/config
```

On Linux, `/etc/shadow` and `/etc/gshadow` are also blocked. On macOS,
`/etc/master.passwd` is blocked.

**This list cannot be overridden.** It exists to prevent an agent from
accidentally leaking credentials even if pointed at a project that tries to read
them.

**The deny list binds the file tools, not the shell.** `read_file`, `edit_file` and
`create_file` check it (probed on Linux, with a canary file), and they also refuse a
symbolic link that points into it. The other tools that take a path are documented
to check it as well, but were not probed. `run_command` takes a command string
instead, and it does **not** check the deny list: `cat ~/.ssh/<file>` through
`run_command` returns the file's contents, and the output reaches the model's context
and the session transcript. This is deliberate (operator decision, 2026-10-29). The
server cannot read a command string reliably: variable expansion, `bash -c`, `eval`
and command substitution all defeat a parser, so a check on the string would give a
false sense of safety. A test pins this behaviour
(`the_shell_gates_do_not_consult_the_read_deny_list`). To keep a session away from a
path through the shell, deny the path in the harness's own permissions, or set
`shell_command_mode = "disabled"`. The full list is `denied_read_prefixes()` in
`src/platform/unix.rs`; the entries above are only the main ones. Only Linux was
tested.

### The Deny List Is Not Configurable

The built-in deny list cannot be extended or shrunk via `project.toml` — there
is no `denied_read_patterns` option (an earlier config field by that name was
removed when the `profile` system replaced it; docs describing it were stale).
The only lever is `profile`:

```toml
[security]
profile = "root"
```

`profile = "root"` does **not** add a stronger sandbox — it disables the
deny-list check entirely for absolute-path reads. Reach for it only for
system-administration projects that legitimately need unrestricted read
access, and understand it as an opt-out, not an upgrade.

## Write Policy

`create_file`, `edit_file`, and `edit_code` (all actions — `replace`,
`insert`, `remove`, `rename`) enforce a **project root
boundary**. The check happens before any I/O:

1. **Deny list first** — the target path is checked against the built-in deny
   list. Even `extra_write_roots` cannot bypass this.
2. **Boundary check** — the canonicalized path must fall under the project root
   or an explicitly configured `extra_write_roots` entry.
3. **Symlink escape prevention** — the parent directory is canonicalized (the target
   file itself may not exist yet), so a symlinked directory pointing outside the
   root is caught, including below a directory that does not exist yet. If the
   target file is itself a symlink it is followed (chains, relative links and
   dangling links included, up to 40 links): a link whose end is in the deny list,
   a loop, a chain longer than 40 links, a link that cannot be read and a link
   whose end holds an unresolvable `..` are refused.
   A link inside a write root (the project root, an `extra_write_roots` entry, an
   approved directory, the temp dir) whose end is elsewhere (and not deny-listed)
   is allowed: `create_file`, `edit_file`, `edit_markdown` and `edit_code`
   `replace`/`insert`/`remove` replace the link with a regular file and never write
   to the end. `edit_code` `rename` does write through the link, so it additionally
   requires the end to be inside a write root.

### Allowing Writes Outside the Project Root

For multi-repo setups where the agent legitimately needs to write across
repositories, add the target directory to `extra_write_roots`:

```toml
[security]
extra_write_roots = [
    "/home/user/other-project",
]
```

The deny list still applies first. `extra_write_roots` only extends where writes
land — it cannot unlock credential paths. Each entry must be an absolute path:
an empty or relative entry is refused when the project config loads (a leading `~`
is not expanded).

**A single file directly in your home, such as `~/.bashrc` or `~/.vimrc`.** No `@ack_*` handle
can make such a file writable: every directory that contains it is refused as too broad,
because a root over your home would admit every file in it. List the file's absolute path
instead, which admits that file and nothing next to it:

```toml
[security]
extra_write_roots = [
    "/home/user/.bashrc",
    "/home/user/.vimrc",
]
```

The file does not need to exist yet. Only you can add the entry: the agent cannot change a
project's security table. A listed path is a prefix, so a path below it is admitted too; for an
existing file such a write fails, and for a name that does not exist yet it would let a directory
of that name be created. A file in a NEW folder directly in your home (`~/projects/new/a.txt`)
needs no entry: approve that folder when the write offers it.

### Disabling Writes Entirely

For read-only sessions:

```toml
[security]
file_write_enabled = false
```

## Shell Policy (`run_command`)

Shell execution is **on by default** (`shell_command_mode = "warn"`). To turn shell off,
set the mode to `"disabled"`:

```toml
[security]
shell_command_mode = "disabled"
```

`"warn"` is the default; `"unrestricted"` currently behaves identically — only `"disabled"`
changes `run_command` behaviour today.

With `"disabled"`, `run_command` is **not advertised at all** — it is filtered out of
`list_tools`, so the agent never sees its description or schema and does not reach for it.
A call that arrives anyway is still refused. Both halves are load-bearing: the tool list is
built from the *session-default* project, while the refusal reads the `workspace`-pinned
one, so a pinned call into a shell-disabled project is caught only by the refusal.

Note one consequence of hiding rather than merely refusing: `run_command` is the only way to
query an `@cmd_*` output buffer, so an agent that cannot see the tool cannot read buffers
either.

| `shell_command_mode` | Behaviour |
|---|---|
| `"warn"` | Commands run normally. The default. |
| `"unrestricted"` | Commands run normally. Currently identical to `"warn"`. |
| `"disabled"` | `run_command` is hidden from the tool list; any call that still arrives returns an error. |

### Shell Sandbox

Even with shell enabled, the `cwd` parameter is restricted to subdirectories
within the project root — path traversal (`../`) is rejected. The shell command
itself is unrestricted (it can reference any absolute path), but the working
directory anchor is always the project.

Under `CODESCOUT_GUARDS=strict`, dangerous commands (`rm -rf`, `dd`, `mkfs`, etc.) require
`acknowledge_risk: true` to run; the default mode skips the built-in patterns. See
[Workflow & Config](../tools/workflow-and-config.md) for the full list.

## Per-Tool Switches

Individual feature categories can be toggled independently:

```toml
[security]
file_write_enabled = true    # create_file, edit_file, symbol writes
shell_command_mode = "warn"  # run_command: "warn" | "unrestricted" | "disabled"
indexing_enabled   = true    # index(action: build), workspace(action: status)
```

Disabling a category returns a `RecoverableError` with a hint explaining which
config field to set — the agent understands why it was blocked without user
intervention.

## Summary

- **Reads**: anywhere except the built-in credential deny list. The file tools enforce
  it; `run_command` does not (see [Built-in Read Deny List](#built-in-read-deny-list))
- **Writes**: project root only, by default — hard boundary, not a warning
- **Shell**: on by default; `shell_command_mode = "disabled"` hides `run_command` from the
  tool list and refuses any call that still arrives; cwd sandboxed to project
- **Violations**: `RecoverableError` → agent gets a hint, no user interruption, no
  sibling call cancellation

→ [Configuration reference: `[security]`](../configuration/project-toml.md#security--access-controls)
→ [Troubleshooting access errors](../troubleshooting.md#file-operations)
