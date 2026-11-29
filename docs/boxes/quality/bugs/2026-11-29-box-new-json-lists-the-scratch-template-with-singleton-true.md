---
kind: entry
status: fixed
title: box new --json lists the scratch template with singleton true and no hint that box new refuses it
anchors:
- src/cli/boxes/new.rs sha256:da02fb0729eb7c03128b19039e228cb1ca298f62937f3ada017768022d575c55
closed: 2026-11-29
created: 2026-11-29
entry_kind: bug
log:
- '2026-11-29 open created codescout:b6c335ee-fe22-46c4-988b-3d13ea5b4cdd'
- '2026-11-29 edited:severity codescout:b6c335ee-fe22-46c4-988b-3d13ea5b4cdd'
- '2026-11-29 open -> landed codescout:b6c335ee-fe22-46c4-988b-3d13ea5b4cdd'
- '2026-11-29 landed -> fixed codescout:b6c335ee-fe22-46c4-988b-3d13ea5b4cdd'
severity: low
status_since: 2026-11-29
---

**Summary:** The text form of `codescout box new` says scratch is "one per session" and a line below says `codescout box scratch add --title <title>` makes it. The JSON form gives scratch only `"singleton": true`, so an agent that reads JSON tries `box new scratch ...` and meets a refusal.

**Symptom:** `codescout box new --json` prints for scratch: `{'name': 'scratch', 'lifetime': 'scratch', 'singleton': True, 'summary': ..., 'origin': 'builtin'}`. No field says `box new` refuses it or what makes the box.

**Reproduction:** `codescout box new --json` on `experiments` at 07b6f7880.

**Root cause:** `src/cli/boxes/new.rs` `list`: the JSON branch serialises each template as is. Only the text branch adds the scratch wording.

**Evidence:** The final review of the scratch box branch listed it as out of scope; the output above was run once to confirm.

**Fix:** Add one field to the scratch template object, for example `"made_by": "codescout box scratch add --title <title>"`. Keep the other templates unchanged.

**Tests added:** none yet.

**Resume:** Add the field and a test that the JSON for scratch carries it and no other template does.

## Fix provenance

- **SHA:** `ca17afcd02aac441c47ed1f48f49693d4aaa8aed` (`experiments`)
- **patch-id:** `ccbb38d3191d93391fba4b81dbee44268b420d70`

## Closed

`made_by` is in the JSON of the scratch template; test `box_new_json_says_what_makes_the_scratch_box_and_no_other_template_says_it`.
