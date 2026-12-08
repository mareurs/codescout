# Index Scope Guard
Before the automatic re-index walks and embeds a directory, codescout checks whether the
scope looks broad enough to be accidental. A scope past the guard is not indexed
automatically: its files stay dirty until `codescout index` builds them. The guard also
declines the background indexing of a library whose root is past it.

`codescout index` itself, run from a shell, does not ask for confirmation: it indexes the
project it is run in.

## Triggers

The guard fires if either:

1. **The project root is a known-broad directory**, such as:
   - Your home directory (`~`)
   - The parent of home (e.g. `/home`)
   - A system root: `/`, `/usr`, `/etc`, `/var`, `/tmp`, `/root`, `/opt`, `/proc`, `/sys`
2. **The approximate raw source size exceeds the threshold** (default 500 MB of
   eligible content, respecting `.gitignore` and hidden-file rules — same
   filter the index build uses).

When either trigger fires, the automatic re-index stops for the session and logs the root,
the eligible file count and the approximate size.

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
automatic path from walking it.
