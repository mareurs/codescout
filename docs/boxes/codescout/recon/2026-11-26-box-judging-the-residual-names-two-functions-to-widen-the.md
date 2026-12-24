---
kind: entry
status: done
title: 'box-judging: the residual names two functions to widen, the code has ten kind checks and four consumers'
closed: 2026-12-24
created: 2026-11-26
entry_kind: friction
log:
- '2026-11-26 open created codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** residual `2026-11-25-deferred-minors-of-the-reaffirm-and-shared-anchor-fixes` says laws are judged once `decisions()` in `timeline/mod.rs` and `judge_box_with` take the kinds of `anchored_kinds`. The code holds more. `DocSet::is_decision` (literal `decision`, `load.rs:215`) is called from `assess`, `ended_after`, `decision_of`, `load.rs:410`, `timeline/mod.rs:454` and `timeline.rs:205, 913`; `decisions()` (`timeline/mod.rs:352`) also feeds the history of `timeline`, not only the judge. The judgment has four consumers: `check` (`check.rs:230`, lists `suspect` and `supersedes_target_live`), the hot view (`suspect_reasons`), the open view (`box_decision_counts`) and the `decisions` verb (`no box holds a decision`). `in_force` (`timeline/mod.rs:39`) tests the status names `superseded` and `dropped`, while the readme status classes call `adopted` terminal; a `done` bug would count as in force. About 34 entries of `bugs` carry anchors, so judging `bug` would flag each bug whose file changes.

**What I did:** stopped before editing; asked the operator. The operator chose to judge every anchored kind and then asked for one concept for `decision`, `law`, `gotcha` and `bug`. A short spec comes before code.

**Worth keeping:** before widening a literal kind check, list its consumers with `references` and grep the literal, and measure the population the wider rule reaches (here, anchored `bug` entries).

## Closed

The work it describes has ended. One concept for judged kinds landed. (src/cli/boxes/check.rs:324 judged_kinds)
