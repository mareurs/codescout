---
kind: entry
status: duplicate
title: 'box scratch add/close: 21 refusals in 3 days pass the text inline after --text; the reworded message still costs each a second call'
closed: 2026-12-18
created: 2026-12-18
entry_kind: friction
friction_kind: other
log:
- '2026-12-18 inbox created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
- '2026-12-18 inbox -> duplicate codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
session: ed4fc7b4-ee55-4681-b51b-c8fc01684e32
severity: low
status_since: 2026-12-18
tool: box
---

**Measured:** `call:box` rows with key `scratch` in the `.codescout/usage.db` of 5 projects on one machine, from 2026-12-15 10:00 UTC to 2026-12-18 10:00 UTC, whose `error_msg` holds `needs a field and a source` or `not the field`. 77 rows; 5 are a deliberate probe (`live probe of edad6f292`) and are left out. The 72 others fall in three shapes of `input_json.args`:

| Shape | Calls | Sessions | Verbs |
|---|---|---|---|
| inline text: `--text "<the reason or body>"` | 21 | 14, in 4 projects | add 11, close 10 |
| no field: `--text -` | 9 | 7 | add 5, close 4 |
| body field on close: `--text body -` | 42 | 4 | close 41, `--session` 1 |

The body-on-close shape is one burst: one session sent 39 closes in 4 s (13:10:24 to 13:10:28 UTC on 2026-12-17), all refused, then sent 41 closes in the right form 5 s later, all done. The refusal named the fix, so that cost one turn. A usage report's change detector reads this burst as "rose" at one build and "fell" at the next; it is one mistake, not a regression.

**The open case is the inline shape.** 2026-11-26-box-close-a-wrong-text-form-says-not-a-key-of-close-and was closed fixed-verified by 83de0ec42 with a better message, and its closing note said: "an agent that writes the text inline still pays the second call." That is what the rows show: 21 second calls in 3 days, in 14 sessions. The guess is not random: `frictions note` takes a literal `--body "..."`, while `scratch add` and every `close` take only `--text FIELD SOURCE`, so an agent that learned one verb fails on the other. The session-start scratch pointer of codescout-companion (`hooks/scratch-pointer.mjs`) shows `scratch add --kind ... --title T` with no body flag and no close form at all, so nothing shows the agent the form before its first call.

**Suggested fix (one way, not two):** either (a) every box write verb takes the literal form that `frictions note` takes (`--body "..."` for add, `--reason "..."` for close), or (b) `frictions note` drops `--body` and the scratch pointer text shows `--text body -` and `close <entry> done --text reason -`. Measure the inline shape again one week after the fix, with the predicate above.

## Closed

One case of FR-19 (2026-12-18-box-verbs-do-not-share-one-vocabulary-292-grammar-refusals): box verbs do not share one vocabulary. The case is listed there and its count is in the FR-19 query; a fix and its re-measure go through FR-19.
