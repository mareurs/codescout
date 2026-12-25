---
kind: entry
status: fixed-verified
title: 'box edit sets fields on one entry per call: a backfill of one field on 21 entries needed a script'
closed: 2026-12-25
created: 2026-12-14
entry_kind: friction
friction_kind: other
log:
- '2026-12-14 inbox created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-17 inbox -> fixing codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
- '2026-12-25 fixing -> fixed-verified codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
session: 5096a360-12a5-4ffd-b225-3ed00704000f
severity: low
status_since: 2026-12-25
tool: box
---

**What happened (2026-12-14):** I added the field `ships` to the `context-map` collection and had to set it on its 21 entries. `codescout box <key> edit <entry> '{"fields":{"ships":"all"}}'` takes one entry. A shell loop with the JSON in double quotes and `$v` was refused by the command guard (`the JSON argument is in double quotes, so the shell runs backticks and expands $`), and its hint showed `codescout call doc` examples, not the `box edit` form. I wrote a Python script that runs the command through `subprocess` for each entry.

**Cost:** 1 refused call, 1 script, 21 invocations of the CLI.

**Why it pulls off the flow:** the declare-a-field then backfill-it job is the normal way a collection grows. Nothing in `box` sets one field on many entries, and the guard hint points at another tool.

**Fixed 2026-12-17 (the hint half only):** branch `fix/friction-wave-7`, commit 771663b35, merged into experiments at 8e12eced0. The shell gate that refuses double-quoted JSON now tells a `codescout box` call from a `codescout call` one, and a box-only call gets the `box <key> edit <entry> '{...}'` and `box <key> add` forms. Tests: `run_command_teaches_the_box_form_when_a_box_call_has_double_quoted_json`, `run_command_keeps_the_call_form_when_a_call_has_double_quoted_json`. NOT done: a way to set one field on many entries. A `--where` form or a bulk verb would be a second way to edit (IRON LAW A), so it needs a decision. Not yet re-measured with scripts/friction-probe.py.

**Ruling 2026-12-19 (approved by the operator): no bulk verb, no `--where`.** `box <key> edit <entry>` keeps one entry per call. Many entries: a shell loop with the JSON in single quotes, or `codescout py -` with `doc.update(id=..., patch={"extra": {...}})`. Both ran on a throwaway collection of 3 entries and left `box check` clean: `for k in $(codescout box m list | awk '/^20/{print $1}'); do codescout box m edit "$k" '{"fields":{"ships":"all"}}'; done` took 0.44 s in one call. Rejected: `--where` (a filter language and a second edit path, IRON LAW A), `edit <e1> <e2> ...` (parse ambiguity between entry and flag words, small gain over the loop), a `backfill` verb (a second model). Known cost: `edit` prints one git line per entry; one `git add <collection> && git commit` settles all. Not measured: 21 entries, a batched collection. Revisit when two new frictions of this kind are filed, or when agents write Python for it despite the wave 7 hint.

**Possible fix (not tried):** a `--where`/list form on `edit`, or a verb that applies one `fields` patch to every live entry of a collection; or a guard hint for `box edit` that shows the single-quoted JSON form.


## Evidence (auto)

- row 601612 · run_command · - · 2026-12-14 11:24:31.521 · the JSON argument is in double quotes, so the shell runs backticks and expands `$` in it before codescout reads it: {\"fields\":{\"ships\":\"$v\"}}" 2>&1 | — hint: Put the body after the command with 

## Now

Triage 2026-12-18: the hint half is fixed in HEAD by 771663b35 (merged 8e12eced0). The ruling is made (see above): no bulk verb. The entry stays fixing until the wave 7 hint is seen in an organic session.

## Closed

Replayed 2026-12-25 on the installed build d1ecb398c (holds 771663b35): `run_command` with `codescout box nosuch/box edit "$k" "{\"fields\":{\"ships\":\"$v\"}}"`. The refusal now shows `codescout box <key> edit <entry> '{"fields":{"name":"value"}}'`. The other half, one field on many entries, is ruled out (2026-12-19: no bulk verb, a shell loop). Revisit as that ruling says.
