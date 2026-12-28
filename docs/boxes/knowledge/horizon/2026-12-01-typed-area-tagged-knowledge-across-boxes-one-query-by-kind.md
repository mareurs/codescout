---
kind: entry
status: adopted
title: 'Typed, area-tagged knowledge across boxes: one query by kind, tag and meaning over every box, tags that are declared and carried by promote, and a verb to move or freeze a collection'
closed: 2026-12-28
created: 2026-12-01
entry_kind: idea
log:
- '2026-12-01 open created codescout:46818b49-32a9-4f9e-bb0f-b1836ac08020'
- '2026-12-28 open -> adopted codescout:943dc9ff-948c-463a-98de-8b5947a7b15b'
source: report-poc box reorganization, 2026-12-01 (tested in a throwaway clone)
status_since: 2026-12-28
when: next
---

**Valid:** dated 2026-12-01

## The use I want

An agent starts a task in the retrieval area. Before it designs anything it asks three questions, each one call, no box key:

```
codescout box find --kind decision --tag retrieval            # what was decided, and does it still hold
codescout box find --kind bug --tag retrieval --status open   # what is known to be wrong
codescout box find --meaning "why the xlsx lane is off" --kind decision,lesson
```

The answer lists entries from every box, each with its box, kind, status and, for a decision, whether it is fresh, suspect or unanchored. The agent does not need to know that the retrieval findings of 2026 sit in three session logs. It finds them by what they are (a decision, a bug, a lesson) and where they apply (an area tag), not by the work stream that happened to record them.

A box is then a question an agent can name (`adr`: what did we decide; `bugs`: what is wrong; `research`: what did we measure), not the log of a past work stream.

## What exists today (tested 2026-12-01, throwaway clone of report-poc, 22 boxes)

- `box find [text] --tag T` with no key spans every live box. Good.
- `box list --tag T` with no key reads the root ledger only: "no entry carries a tag" while two entries carry it.
- `box find --meaning` refuses without a key ("searches one box").
- There is no `--kind` filter on `find` or `list`.
- A tag is set on `add` only. `edit` refuses it ("`tags` is not a key of `edit`"). `promote` has no tag option, so a harvested entry loses the area.
- A tag is free text created by its first use. A typo ("retreival") splits an area silently. A box declares fields as enums but cannot declare its tags.
- `end` refuses a ledger and a box of several collections. A ledger that has become history cannot be retired, only left in the hot view.
- No verb moves a collection to another box. `migrate` handles the old `docs/trackers` layout only. Skills file into fixed addresses (`recon/recon`), so a move also breaks them.

## What I would add, in the order I would use it

1. **One query verb with filters, across boxes by default.** `find` and `list` take `--kind`, `--tag`, `--status`, `--meaning` together, and with no key they cover every live box. `--meaning` over all boxes may need one index per repository; say so if it costs.
2. **Tags that are declared and carried.** The root readme (or `key-space.toml`) declares `tags: [retrieval, readiness, generation, ...]`. `add` refuses an undeclared tag and prints the list, as it does for an enum field. `edit --tag T --untag T` and `promote --tag T` exist; `promote` copies the source tags by default.
3. **`box mv <box>/<collection> --to <box>`.** It moves the folder and the state, rewrites `[[key]]` and paths in tracked text (the rule `migrate` already uses), and prints the git line. A `--dry-run` lists the rewrites. Keys of the moved collection change, so it names the count of citations it touched.
4. **Roles instead of addresses for skills.** A skill files into the role `recon`, and `.codescout/box/roles.toml` maps the role to an address (`codescout/recon`). A project then groups tool boxes under `codescout` without changing a skill. See bug `2026-12-01-skill-owned-boxes-recon-hygiene-pika-frictions-are-created` in `quality/bugs`.
5. **`box <key> freeze`.** It marks a ledger or a collection as history: `add` refuses with the pointer text the operator gave, existing entries stay searchable, and the collection leaves the hot view and the root list (`--all` still shows it). It works on a box of several collections.
6. **`box check` judges layout.** Findings that fire today on none: a tool-owned collection outside `codescout`; a type box that is empty while another box holds entries of that kind (here `adr` has none and `box decisions` reports "no box holds a decision" while the session logs hold decisions typed `finding`); a collection whose summary is the template placeholder ("The log of one work stream"); two collections whose summaries overlap.

## Cost

Items 1 and 2 are small: they extend verbs that exist. Item 3 reuses the rewrite of `migrate`. Item 4 touches every skill that files an entry. Items 5 and 6 are new verbs. The `--meaning` over all boxes is the one that may need new indexing.

## What would show it wrong

- The call recorder shows agents still open a box by name and read the whole readme before they search by kind. Then the filters are not used and the fix is the readme, not the query.
- Tags drift anyway: two weeks after the vocabulary is declared, more than a tenth of entries carry none. Then the area is the wrong axis and the type alone has to carry.
- A project with a dozen entries per type finds the box list shorter but no faster. Then this serves large repositories only.

## First user

report-poc: 23 collections, about 274 live entries, 254 session-log findings typed only `finding`. Its reorganization (type-first boxes, harvest by `promote`, one `codescout` box) is designed in `docs/superpowers/specs/2026-12-01-box-reorganization-design.md` of that repository and is limited by items 2, 3 and 5.

## Closed

The query this entry asked for exists. Read in the installed binary on 2026-12-28, by item: (1) `box find` with no key takes `--kind`, `--tag`, `--status` and `--meaning` over every live box; (2) `entry_tags` declares the tags, `edit` takes `--tag` and `--untag`, `promote` keeps them; (3) `box mv` moves a collection and repoints its citations; (4) `.codescout/box/roles.toml` maps a role to an address; (6) `box check` reports layout notes ([[2026-12-09-box-default-layout-design]]).

Item 5, `freeze`, is not built and stays in [[2026-12-07-box-v2-is-deferred-kind-traits-leaf-and-composite-boxes]]. Not measured: whether agents use the filters.
