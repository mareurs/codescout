---
kind: entry
status: inbox
title: 'box add --text FIELD SOURCE: the help says "raw text", but SOURCE is a file path, so a literal fails'
created: 2026-12-01
entry_kind: friction
friction_kind: other
log:
- '2026-12-01 inbox created codescout:anonymous'
severity: low
status_since: 2026-12-01
tool: box
---

**What happened:** `codescout box quality/frictions add --title T --text tool literal-value` refused with: `NOT DONE — cannot read the `--text` source `literal-value`: No such file or directory (os error 2)`.

**What the help says:** "--text FIELD SOURCE sets a field from raw text (not JSON; - reads stdin)". "Raw text" reads as a literal. SOURCE is a file path, or `-` for stdin.

**Worth keeping:** the help should say "SOURCE is a file path or - for stdin", in those words. A literal is the guess an agent makes first (IRON LAW 2).

## Now

2026-12-08: Reproduced the literal-value refusal and confirmed that `codescout box help add` described the input as raw text without identifying `SOURCE` as a file path. The rebuilt CLI now says `SOURCE is a file path or - for stdin`. The same clarification covers `box help edit` and the collection help card. CLI output was checked directly. The post-release recovery rate has yet to be measured with `scripts/friction-probe.py`.
