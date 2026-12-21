---
kind: entry
status: live
title: Claude Code 2.1.353 pre-trust dialog binds cc-socks without session.json or MCPs and ignores Ctrl+D and Ctrl+C
created: 2026-12-21
entry_kind: finding
evidence: primary
harnesses:
- claude-code
log:
- '2026-12-21 live created codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-21 edited:title codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
retrieved: 2026-12-21
source: local /proc inspection of Claude Code 2.1.353 PIDs 135133 and 137610
status_since: 2026-12-21
---

**Valid:** dated 2026-12-21

**Finding:** In Claude Code `2.1.353` (`/home/marius/.local/share/claude/versions/2.1.353`, Bun runtime on Linux x86_64), when `claude --resume` starts in a directory that has not passed the workspace trust gate, it blocks on the `Trust this folder?` TUI dialog (`❯ No, exit / Yes, I trust this folder — enter to confirm · esc to cancel`) in a pre-initialization state that is invisible to `session-bridge` and ignores both `Ctrl+D × 2` and `Ctrl+C`.

**Measured on two live processes (`2026-12-21`, `PID 135133` on `/dev/pts/22` and `PID 137610` on `/dev/pts/30`, confirmed via `/proc/<pid>/fd` + `org.kde.konsole.Session.getAllDisplayedText`):**

1. **Pre-trust process signature (looks identical in `/proc` to a half-torn-down session unless screen text is inspected):**
   - `0` child MCP processes (`codescout`, `session-bridge`, `researcher-mcp` are not spawned until after trust confirmation).
   - `0` `hooks-*` worker threads (`ps -L` shows `claude` main thread in `ep_poll`, `fs.watch`, `HTTP Client`, `mi-scavenger`, and `Bun Pool` / `Bun DNS`; healthy post-trust idle sessions carry `1` `hooks-<hex>` thread).
   - `<config_dir>/sessions/<pid>.json` is not written yet (so `session-bridge` does not list the session), whereas `<config_dir>/sessions/<pid>.<sha256>.key` and `/run/user/1000/cc-socks/<pid>.sock` (`fd 12`, `LISTEN`) and `anon_inode:inotify` on `<CLAUDE_CONFIG_DIR>` (`fd 13`) **are** already open.
2. **Why `Ctrl+D × 2` and `Ctrl+C` fail at this gate:**
   - `stty` on the slave PTY is `-brkint -icrnl -imaxbel iutf8 -isig -icanon -iexten -echo`. Because `-isig` disables kernel `SIGINT` and the trust dialog key handler accepts only `Enter` / `Esc` / arrow keys, pressing `Ctrl+D × 2` or `Ctrl+C` does nothing; `Enter` (on default `No, exit`), `Esc`, or external `SIGTERM` exits cleanly.
