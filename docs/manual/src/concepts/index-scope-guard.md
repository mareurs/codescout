# Index Scope Guard
Before `codescout index` or the automatic re-index walks and embeds a directory, codescout
checks whether the scope looks broad enough to be accidental.

- `codescout index` on a terminal prints the scope to stderr and asks `Index it? [y/N]`;
  only `y` or `yes` goes on.
- `codescout index` with no terminal on stdin (a pipe, `run_command`) refuses with exit
  code 2; the message names the scope and says to re-run with `--yes` (`-y`), or to narrow
  the root with `-p <DIR>`.
- `codescout index --yes` skips the question. `--yes` conflicts with `--status` and `--verify`.
- The automatic re-index and the background indexing of a library stop for a scope past the
  guard. A library is indexed only through `[libraries] auto_index = true`: a search over it
  (`scope="lib:<name>"`) or registering it starts the build, and a root past the guard is
  declined; raise `security.max_index_bytes` to index it.

## Triggers

The guard fires if either:

1. **The project root is a known-broad directory**, such as:
   - Your home directory (`~`)
   - The parent of home (e.g. `/home`)
   - A system root: `/`, `/usr`, `/etc`, `/var`, `/tmp`, `/root`, `/opt`, `/proc`, `/sys`
2. **The approximate raw source size exceeds the threshold** (default 500 MB of
   eligible content, respecting `.gitignore` and hidden-file rules — same
   filter the index build uses).

When either trigger fires, the scope shows the root, the eligible file count and the
approximate size. An unreadable root is not a refusal: the build reports that itself.

## Configuration

Adjust the size threshold in `.codescout/project.toml`:

```toml
[security]
max_index_bytes = 1073741824   # 1 GB
```

The default is `524288000` (500 MB). Set it higher to allow larger projects
without the guard firing; lower to trigger it more aggressively.

Currently, the suspicious-path list is fixed — it is not configurable.

## Rationale

An agent that calls `workspace(action: activate, path: "~")` and then writes a file would
otherwise start an automatic re-index that walks the entire home directory, ingests every
file, and causes severe RAM spikes or OOM (see
`docs/issues/archive/2026-04-18-memory-leak-x-session-freeze.md`). The scope guard keeps the
automatic path from walking it, and makes a build there a decision.
