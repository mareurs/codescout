---
kind: entry
status: inbox
title: box promote drops the source's own field values when the target declares the same fields, and a same-day source is refused in one repo but auto-suffixed in another
created: 2026-12-15
entry_kind: friction
friction_kind: other
log:
- '2026-12-15 inbox created codescout:a5e0a5d8-272a-495c-b0fb-f7cdc17533f8'
session: a5e0a5d8-272a-495c-b0fb-f7cdc17533f8
severity: low
status_since: 2026-12-15
tool: box
---

**What happened (2026-12-15):** I moved 19 lessons from overseer `context-engineering/lessons` and `annotator/lessons` into a new `harness/lessons` by `codescout box <from> promote <entry> --to harness/lessons --kind lesson --topics <t>`. Source and target both declare `source` and `marked_by`. The new entry had neither: the first promote (`2026-12-15-change-one-thing-per-test-and-keep-the-builder-s-guess-apart`) lost `source: agent, session 783cfa51-...`, and I set it back with `edit '{"fields":{"source":...}}'`.

Second: a source filed today. In a throwaway repo (scratchpad, template folder, no `--source`) the promote filed the new entry as "<title> (from ce/lessons)" with key `...-from-ce-lessons` and a note. In overseer the same shape of call (with `--source`) refused: "the new entry takes the title of the source; give it another". Not checked which input makes the difference.

**What I did:** a Python script read `source:` and `marked_by:` from each source frontmatter and passed them as `--source`/`--marked_by`; for the 7 same-day sources it passed `--title "Harness: <title>"`, then `edit --title "<title>"` to give back the exact title (the key keeps the prefix).

**Worth keeping:** promote is a move (Iron Law F): carry every field value the target also declares, unless a `--<field>` overrides it. For a same-day source, take one behaviour in every repository; the lenient one (file it under a distinct key and say so in one line) is the one an agent expects.
