---
kind: entry
status: open
title: 'size: the JS door guard still passes seven rare shapes that the Rust shell lexer refuses'
created: 2026-12-31
entry_kind: bug
log:
- '2026-12-31 open created codescout:30b5c1e3-98a7-498f-8770-163e8df74e53'
severity: low
status_since: 2026-12-31
---

**Summary:** the door guard of the Claude Code hook (`doorDenyReason` in `codescout-companion/hooks/core/pre-tool.mjs` of claude-plugins) reads the shell with its own port of `scan_shell`. The last commits of the Rust side (eb213d01a, df7f608ee, ba1aa12c3, 66927f118) are not ported. This is a residual of [[2026-12-27-door-shell-hazard-misses-a-live-heredoc-after-a-quoted-x]].

**Seen on 2026-12-31** with the guard at claude-plugins a6a505b8, each line before `codescout box add x - <<EOF` with a live backtick. The guard passes them, `scan_shell` refuses them, `sh` expands the text:

- `x="$(echo do case a in b)" y="it's"`
- `x="$(time case a in a) echo "it's";; esac)" y="it's"`
- `x="$(case a in a) echo esac;; b) echo "it's";; esac)" y="it's"`
- `x="$(a=(case a in b))" y="it's"`
- `echo a[^"]="b`
- `a[$(echo 1)<<2]=x`
- `a[$((1))<<2]=x`

Controls on the same run: a plain live heredoc is refused, a quoted one passes.

**Impact:** low. The shapes are contrived; how often they occur was not counted. In a `run_command` call the Rust gate refuses them; a native Bash call has only the JS guard.

**Next:** in claude-plugins, port the frame state of `scan_shell` (`command_start`, `case_head`, `cases`, `array`, and a subscript as a frame) in place of the `case` regex, and add the new rows of `heredoc_bodies_are_the_ones_the_shell_reads` to `hooks/door-shell-guard.test.sh`.
