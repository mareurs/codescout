---
kind: entry
status: fixed-verified
title: box promote drops the source's own field values when the target declares the same fields, and a same-day source is refused in one repo but auto-suffixed in another
closed: 2026-12-18
created: 2026-12-15
entry_kind: friction
friction_kind: other
log:
- '2026-12-15 inbox created codescout:a5e0a5d8-272a-495c-b0fb-f7cdc17533f8'
- '2026-12-17 inbox -> fixing codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
- '2026-12-18 fixing -> fixed-verified codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
session: a5e0a5d8-272a-495c-b0fb-f7cdc17533f8
severity: low
status_since: 2026-12-18
tool: box
---

**What happened (2026-12-15):** I moved 19 lessons from external consumer `context-engineering/lessons` and `annotator/lessons` into a new `harness/lessons` by `codescout box <from> promote <entry> --to harness/lessons --kind lesson --topics <t>`. Source and target both declare `source` and `marked_by`. The new entry had neither: the first promote (`2026-12-15-change-one-thing-per-test-and-keep-the-builder-s-guess-apart`) lost `source: agent, session 783cfa51-...`, and I set it back with `edit '{"fields":{"source":...}}'`.

Second: a source filed today. In a throwaway repo (scratchpad, template folder, no `--source`) the promote filed the new entry as "<title> (from ce/lessons)" with key `...-from-ce-lessons` and a note. In external consumer the same shape of call (with `--source`) refused: "the new entry takes the title of the source; give it another". Not checked which input makes the difference.

**What I did:** a Python script read `source:` and `marked_by:` from each source frontmatter and passed them as `--source`/`--marked_by`; for the 7 same-day sources it passed `--title "Harness: <title>"`, then `edit --title "<title>"` to give back the exact title (the key keeps the prefix).

**Fixed 2026-12-17 (the field half):** branch `fix/friction-wave-4`, commit f46269c30, merged into experiments at 5c23c94f8. `promote` carries the source's value of every field the target also declares, unless a `--<field>` flag sets it or the target refuses the value, and a note names the fields carried. Test: `promote_carries_the_source_values_of_the_fields_the_target_also_declares`. The same-day source (the second half) is not reproduced: `steps` already retitles a collision to `<title> (from <box>)` when no `--title` was given; which input made external consumer refuse is not checked. Not yet re-measured with scripts/friction-probe.py.

**Reproduced 2026-12-18 (the same-day half), in a sibling repository:** `codescout box promote <src> --to <new box>/<collection> --kind lesson`, with no `--title`, for 14 same-day root-ledger entries: all 14 refused, "the new entry ... has the key <k>, which <source path> already has (keys are repository-wide); give a title that makes another key". No `(from <box>)` retitle happened. One more refused with `--title`, because a promoted copy of an earlier move (status `promoted`) held the derived key. Workaround: a script passed `--title` without the topic prefix the new box carries.

**Worth keeping:** promote is a move (Iron Law F): carry every field value the target also declares, unless a `--<field>` overrides it. For a same-day source, take one behaviour in every repository; the lenient one (file it under a distinct key and say so in one line) is the one an agent expects.

## Closed

Replayed 2026-12-18 on the installed binary (target/release/codescout, which answers `did you mean` for doc read, so it holds merge ae5a0b73f) in a throwaway repository: two real collections, source entry with `source: agent`, `marked_by: ana`, `only_here: x`; target declares `source` and `marked_by`. `codescout box s promote cache --to t --marked_by bob` made an entry with `source: agent` (carried) and `marked_by: bob` (the flag wins); `only_here` was not carried. The answer says `note: carried source from the source; a --<field> <value> sets it again`. Regression: promote_carries_the_source_values_of_the_fields_the_target_also_declares.
