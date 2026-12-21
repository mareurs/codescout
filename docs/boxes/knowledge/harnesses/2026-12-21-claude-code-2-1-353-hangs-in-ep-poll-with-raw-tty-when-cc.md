---
kind: entry
status: live
title: Claude Code 2.1.353 hangs in ep_poll with raw TTY when cc-socks listener and config-dir inotify outlive TUI teardown
created: 2026-12-21
entry_kind: finding
evidence: primary
harnesses:
- claude-code
log:
- '2026-12-21 live created codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
retrieved: 2026-12-21
source: local /proc inspection of Claude Code 2.1.353 PIDs 135133 and 137610
status_since: 2026-12-21
---

**Valid:** dated 2026-12-21

**Finding:** In Claude Code `2.1.353` (`/home/marius/.local/share/claude/versions/2.1.353`, Bun runtime on Linux x86_64), a CLI process whose TUI / `hooks-*` worker and MCP children have stopped (or never completed attach on `--resume`) can remain stuck indefinitely in `ep_poll` with its terminal still in raw mode (`-isig -icanon -iexten -echo`), ignoring both `Ctrl+D × 2` and `Ctrl+C`.

**Measured on two live processes (`2026-12-21`, `PID 135133` on `/dev/pts/22` and `PID 137610` on `/dev/pts/30`):**

1. **Registry and children state:**
   - `0` child MCP processes (`codescout`, `session-bridge`, `researcher-mcp` absent).
   - `0` `hooks-*` worker threads (`ps -L` showed only `claude` main thread in `ep_poll`, `fs.watch` in `wait_woken`, `HTTP Client`, `mi-scavenger`, and idle `Bun Pool` / `Bun DNS` threads; healthy idle sessions on the same binary carry `1` `hooks-<hex>` thread and `1` `<config_dir>/sessions/<pid>.json`).
   - `<config_dir>/sessions/<pid>.json` was absent (so `session-bridge` no longer listed either PID), while `<config_dir>/sessions/<pid>.<sha256>.key` remained on disk.
2. **Exact open handles preventing event-loop exit (`/proc/<pid>/fd` + `ss -apn` + `/proc/<pid>/fdinfo/13`):**
   - `fd 12`: UNIX domain stream socket `/run/user/1000/cc-socks/<pid>.sock` still bound in `LISTEN` state (Claude Code's native peer-messaging socket was neither closed nor `.unref()`'d).
   - `fd 13`: `anon_inode:inotify` watching `<CLAUDE_CONFIG_DIR>` (`inode 2273951`, `/home/marius/.claude-kat`).
3. **Why keyboard exit fails:**
   - `stty -F /dev/pts/22` and `/dev/pts/30` reported `-brkint -icrnl -imaxbel iutf8 -isig -icanon -iexten -echo`. Because `-isig` disables kernel `SIGINT`/`SIGQUIT` generation and no TUI input loop is reading stdin anymore, `Ctrl+C` and `Ctrl+D × 2` do nothing.
   - Sending external `SIGTERM` (`kill -TERM 135133 137610`) exited both processes immediately.
4. **Trigger context:**
   - Both hung instances had been launched via `claude --resume` from a parent Claude Code session without unsetting `CLAUDECODE=1`, `CLAUDE_CODE_SESSION_ID`, `CLAUDE_CODE_MESSAGING_SOCKET`, `CLAUDE_CODE_MESSAGING_TOKEN`, `CLAUDE_PROJECT_DIR`, `CLAUDE_CODE_CHILD_NOTES_DIR`, `CLAUDE_CODE_LAUNCHED_BY_SESSION_IDS`, and inherited `CODESCOUT_PROVENANCE_*_FD=14/15`.
