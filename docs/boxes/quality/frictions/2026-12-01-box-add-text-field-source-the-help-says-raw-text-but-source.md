---
kind: entry
status: fixed-verified
title: 'box add --text FIELD SOURCE: the help says "raw text", but SOURCE is a file path, so a literal fails'
closed: 2026-12-18
created: 2026-12-01
entry_kind: friction
friction_kind: other
log:
- '2026-12-01 inbox created codescout:anonymous'
- '2026-12-18 inbox -> fixed-verified codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
severity: low
status_since: 2026-12-18
tool: box
---

**What happened:** `codescout box quality/frictions add --title T --text tool literal-value` refused with: `NOT DONE — cannot read the `--text` source `literal-value`: No such file or directory (os error 2)`.

**What the help says:** "--text FIELD SOURCE sets a field from raw text (not JSON; - reads stdin)". "Raw text" reads as a literal. SOURCE is a file path, or `-` for stdin.

**Worth keeping:** the help should say "SOURCE is a file path or - for stdin", in those words. A literal is the guess an agent makes first (IRON LAW 2).

## Now

2026-12-08: The help fix landed in `54d9756ff` (patch-id `dc4150d4ea94a5ca5b526113c5eea8b89b595317`). Direct checks on the rebuilt CLI covered `box help add`, `box help edit`, and the collection help card. The local `codescout` command also shows the corrected `add` help.

**Measurement:** In this checkout's `.codescout/usage.db`, from 2026-12-01 00:00:00 to 2026-12-08 19:28:27.145 UTC, select `tool_calls` with `tool_name = 'call:box'`, decoded `input_json.verb = 'add'`, and an exact `--text` argument followed by a field and source in `input_json.args`. Count rows whose `error_msg` contains `cannot read the` followed by the backtick-quoted `--text` and `source`. Split at the fix's commit time, 2026-12-08 18:51:43 UTC. The pre-commit window has 131 matching calls and three source-read errors (519558, 527692, 562391). Row 562391 was this session's deliberate reproduction. Source-read errors cover missing files as well as arguments intended as literals.

The post-commit window has two matching calls (562705, 562706), both successful. Both report dirty build `9915ff144`, whose commit does not contain `54d9756ff`. These rows give no verified exposure to the updated help. `scripts/friction-probe.py --rows door --unit call:box/quality/frictions/add --since '2026-12-08 18:51:43' --adoption --json` also returned no calls to the original reproduction's box in this window. The follow-up used the same `tool_calls` predicate from 2026-12-08 19:28:27.145 to 21:18:32.663 UTC. Four matching calls (563742, 563971, 563974, 564098) ran on clean builds whose revisions contain `54d9756ff` (`git merge-base --is-ancestor`). All four used `-` for stdin, and zero matched the source-read error. One call failed at a different step. The sample contains no file-path use and is too small to establish a recovery rate. Keep this entry in the inbox.

2026-12-11: The same `tool_calls` predicate, from the fix commit time 2026-12-08 18:51:43 UTC, counts 37 `call:box` adds with `--text`: all 37 use the stdin form `--text body -` and none has a source-read error. The pre-fix rate was 3 in 131 (2.3%), so 37 calls expect about 0.85 errors and zero does not separate the two. No call passed a literal or a file path, so the case of this friction has not recurred. Help text checked in the installed binary: `SOURCE is a file path or - for stdin`. Keep the entry in the inbox until a call passes a file path or a literal.

## Closed

Re-measured 2026-12-18: fix 54d9756ff (help text) is an ancestor of experiments and installed bb40a5ffc; 'box help add' says 'SOURCE is a file path or - for stdin'. call:box add with --text since the fix: 0 source-read errors in 577 calls (before: 3 in 131). A literal still fails by design; the refusal text does not say SOURCE is a path.
