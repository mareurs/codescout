# Cross-Process Write Serialization
When multiple codescout MCP server instances run against the same project directory simultaneously (e.g. two IDE windows, two Claude Code sessions, or a background indexer alongside an active session), write-tool calls are now serialized so they cannot corrupt each other.

## How It Works

Two lock layers protect each write:

1. **In-process mutex** — `tokio::sync::Mutex<()>` per `ActiveProject`. Acquired first. Serializes concurrent write-tool calls within a single codescout process.
2. **Cross-process flock** — `fs4` advisory lock on `.codescout/write.lock`. Acquired second. Serializes writes across all codescout instances on the same project.

The lock is held for the full duration of the tool call and released on drop (`WriteGuard` RAII).

A write that reads the derived index builds a cold one before it waits for the lock, so a build does not run inside it. A build takes 12 to 26 s on a repository of 9,000 files, and a second writer waits only `write_lock_timeout_secs`. This covers a `memory` write that names a `box` and the `codescout` CLI writers; `audit-doc-refs --write-baseline` reads no index and builds none. A checkout that has not opted in has no index, and nothing is built for it.

## Behavior on Contention

If a write-tool call cannot acquire the cross-process lock within the timeout, it returns a `RecoverableError` (MCP `isError: false`). The agent receives a message:

```
another codescout instance is writing to this project
Retry in a moment — the holder should release shortly.
```

Because `isError` is false, sibling tool calls in the same MCP batch continue normally.

## Configuration

Set `write_lock_timeout_secs` in `.codescout/project.toml` under `[security]`:

```toml
[security]
write_lock_timeout_secs = 10  # default: 5
```

## Covered Write Tools

The following tools acquire the write lock: `create_file`, `edit_file`, `edit_code`, and `memory` write actions (`write`, `add`, `edit`, `now`, `close`, `drop`, `delete`, `reviewed`).

Read tools (`read_file`, `symbols`, `symbols`, etc.) skip the lock entirely — no overhead on reads.

## Lock File

The lock file lives at `.codescout/write.lock` inside the project root. It is created automatically on `workspace(action: activate)` and is gitignored.
