---
kind: entry
status: fixed
title: 'size: the JS door guard still passes seven rare shapes that the Rust shell lexer refuses'
closed: 2026-12-31
created: 2026-12-31
entry_kind: bug
log:
- '2026-12-31 open created codescout:30b5c1e3-98a7-498f-8770-163e8df74e53'
- '2026-12-31 open -> fixed codescout:711c98b2-0f50-43a5-ae33-760b668bb0a0'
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

## Closed

Ported and merged on `claude-plugins/main` at `d5fa2e17` (branch `door-shell-guard-frame-state`, helper `975297b8`):
- `49e22b10` + `1e632027`: ported the `scan_shell` frame state (`commandStart`, `caseHead`, `cases`, `array`, subscript frame, redirection and escaped-`>` rules) to `readShell` in `codescout-companion/hooks/core/pre-tool.mjs`, removing `CASE_HEAD`; all 7 shapes and all 89 Rust heredoc rows pass (`door-shell-guard.test.sh` 346/346, `pre-tool.test.mjs` 439/439).
- `9f127f85` + `20f9ea9b` + `4c3ebabd`: eliminated quadratic backtick/arithmetic/door-invocation scans (`128 KB` of `(` dropped from 11.7 s to 15 ms, agreeing on 3 M random strings).
- Remaining shared lexer edge cases and recursion depth are tracked in `claude-plugins` `quality/bugs/2026-12-31-held-both-door-guard-lexers-miss-some-case-and-arithmetic` and `2026-12-31-size-the-door-guard-passes-a-command-with-about-2700-nested`.
