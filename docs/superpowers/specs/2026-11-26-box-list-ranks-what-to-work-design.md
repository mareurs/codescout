---
anchors:
- src/librarian/lifecycle/ranking.rs#hint sha256:ebdcae1cc3baf5bcf8a139e4e65684fa77b38638b09a516edb7dd3e8021dbe51
- src/librarian/lifecycle/ranking.rs#rank_key sha256:1c3e51e34410012217568d60e0f439b0ffdf5382d99ceff7ff9a4ee2e92dcadc
- src/librarian/lifecycle/hot_view.rs#hot_view sha256:eee9f62bdcaff4056cf3af245ca1c2ba8a0b9941afe08455436eced7c18911b2
- src/librarian/lifecycle/listing.rs#rows sha256:5a812766aa581cdb4e17eb7296bfed30df2bc27eaccc89ad6185e7f32242fdf5
- src/memory/intent/boxes.rs#box_set sha256:8e2a55a58a09532bb57c3acb9f0e50dc018b2a7f5429d5b67fdf91e1bb70fcd1
---

# Box list ranks what to work on — design

Date: 2026-11-26. Status: draft, for the operator's approval. Builder check done; recon entries `[[2026-11-25-box-list-ranks-design-no-core-verb-moves-an-entry-between]]` and `[[2026-11-25-box-list-ranks-design-list-sorts-by-created-the-hot-view-by]]`.

## Intent

An agent picks a bug to work on from `codescout box <bugs> list` or from the hot view. Today a row holds `key`, `status` and `title`, and the order is the newest `status_since` first. The facts an agent needs to choose (how severe the bug is, whether anyone could reproduce it, whether a fix is already committed) are in frontmatter fields or only in prose, where the row does not show them. An agent then reads the entry files by hand and loses the meaning of the statuses, or it works a bug that is not worth working.

Measured case (codescout session `8fe4d13e`, profile `kat`, 2026-11-25 20:41–21:41):
- The controller ran `box bugs list`, found no severity in it, and sorted the entry files with `grep -l -E '^status: (open|investigating|taken|zombie)'` plus `severity:`. Its filter took `zombie` entries in.
- It started 7 subagents in two waves. 4 of 7 made no change: two entries were `zombie` ("NOT reproduced" on 2026-11-10 and 2026-11-11), one fix text was not in the repository, one test never reproduced. About 830 K input and cache-creation tokens. One more subagent found part of its bug already fixed on HEAD (`4bd546161`).
- At 21:41 the same log says three integrated branches left their entries open.

Measured state of codescout `quality/bugs` (2026-11-25, 83 open-class entries):
- The hot view shows 12 of 83. 11 of the 12 shown have no `severity`; 3 of the 4 `high` entries are hidden by `hot_cap`.
- 9 entries are `zombie`; 21 say "not reproduced" only in prose; 40 set `unverified`; 10 set `last_observed`; 41 have no `severity`; 3 name "fixed in <sha>" in prose and are still open.

## Goals

1. The hot view and `list` rank by what the readme declares important: a declared enum field (severity) ranks first value first.
2. Statuses the readme declares as sinks (`zombie`) rank below every other open entry, whatever their severity.
3. A non-terminal status `landed` says "a fix is committed, the entry waits for verification". It stays in the hot view and shows the hint `verify`.
4. A row shows the values of the ranking fields and the status hint, so an agent can choose from the row.
5. The facts live in fields, not prose: "not reproduced" is `status: zombie` plus `last_observed`; a committed fix is `status: landed`. The 21 + 3 existing prose cases are corrected once.
6. `edit` moves an entry to a status that is not terminal (`landed`, `zombie`, `taken`, …), so goals 3 and 5 have a verb. Today no verb does it: `edit` sets only the title and declared fields (`rewrite.rs:80-92`), `close` takes only a terminal status (`rewrite.rs:328-334`), and a hand edit of `status:` fails `check` ("the log ends at X but the status is Y", `log.rs:153-156`).
7. The lesson goes into codescout as an agent pattern.

## Non-goals

- A "since your last read" delta in `list`. Measured 2026-11-23..25 in claude-plugins: 81 reads, 15 would have carried a delta; the measured loss above came from rows, not from staleness. Kept for later.
- A `merged` status beside `landed`: the operator judged it not worth its cost.
- Status order as a ranking key. `CollectionSchema::statuses` is a `BTreeMap`, so the readme's order of statuses is not kept; only `sink` uses statuses.

## Anti-goals

- A signal guessed from prose at read time (a regex for "not reproduced" or "fixed in"). It is wrong in both directions and an agent trusts it.
- `list` and the hot view ranking in two different orders.
- `landed` leaving the hot view: an unverified fix would be forgotten.

## Constraints

- `EntryRow::fields` already holds every extra frontmatter key, so the rank needs no new read.
- `FieldType::Enum(values)` keeps the declared order (a `Vec`).
- A readme without the new keys must rank as today. Today the two orders differ: the hot view sorts by `status_since` descending (`fn hot_view`), `list` by `created` descending then key (`listing::rows`, `listing.rs:22-42`). Both stay as they are until a readme declares `rank` or `sink`.
- `listing::rows` also orders `find` and `resolve` (`read.rs:25, 528, 822`); they do not change.
- The hot view has a byte cap in the root view (`ROOT_VIEW_CAP`); a hint is one short word.

## Approaches

- **A. Show the fields the readme names, nothing else.** Generic and honest, but misses the 21 prose-only "not reproduced" entries.
- **B. A plus signals guessed from prose.** Catches them by guessing; rejected (anti-goal).
- **C. A plus a write rule: the fact goes into a field, and the old prose cases are corrected once.** Picked by the operator, with two additions of the operator: the status `landed`, and a rank by declared order where `high` severity comes first; `zombie` sinks below all active entries.

## Design

### Readme keys (collection schema)

```yaml
rank: [severity]            # enum fields, most important first; the first value of each enum ranks first
sink: [zombie]              # statuses ranked after every other hot entry
hints: {landed: verify, zombie: reproduce first}   # one short phrase shown after the row
```

- `rank` names enum fields only. A non-enum or unknown field is a schema error with the field name.
- An entry with no value for a rank field ranks after every entry that has one.
- `sink` and `hints` name declared statuses only; an unknown status is a schema error.
- All three are optional.

### Order (one function, used by the hot view and by `list`)

1. Revisit-due entries (group 0, as today), above every severity: a person set that date.
2. Entries whose status is not in `sink`, ordered by:
   1. each `rank` field in turn (declared value order, missing last);
   2. flagged (stale or suspect) before not flagged;
   3. `status_since` descending, then key ascending (as today).
3. Entries whose status is in `sink`, ordered the same way.

`hot_cap` keeps the first N of this order. `hidden_flagged` counts as today.

*Call of this design, not of the operator:* severity ranks above the stale flag, because the operator said high severity matters most. Today a flagged entry ranks first.

**`list` uses the same rank keys, not the same flags** (call of this design). When a readme declares `rank` or `sink`, `list` orders its rows by: the `rank` fields, then sink statuses last, then `created` descending and key (its current tie-break). `list` computes no stale and no suspect flag, so it pays nothing for judging decisions. Entries the hot view never ranks (blocked or deferred not due, undeclared statuses, and terminal entries under `--all`) take the same keys; a terminal entry sorts after every live one. The re-sort is local to `list` and the hot view; `listing::rows` keeps its order for `find` and `resolve`. Without `rank` and `sink`, `list` is unchanged.

### Rows

`list` live entries follow the same order (today: newest first). The text row becomes

```
<key>  <status>  <rank field values>  <title>  [— <hint>]
```

The hot view line gets the same rank values and hint, e.g. `- [[key]] title: open since 2026-11-25 · high`, `… · landed — verify`. `--json` adds `rank` (the values) and `hint`.

### Moving an entry to a status that is not terminal (operator's choice: `edit`)

- `edit <entry> {"status": "<s>"}` (and `--status <s>`) moves the entry to `<s>` when the readme declares `<s>` with a class that is not terminal. It writes the log line, as `close` does, so `check` stays green, and it sets `status_since`.
- It may come with declared fields in the same JSON (`{"status": "zombie", "fields": {"last_observed": "2026-11-11"}}`), one write. A body change stays a separate call, as today.
- A terminal status is refused: `NOT DONE — <s> is terminal; use close <entry> <s>`. An undeclared status is refused with the declared non-terminal ones listed. An entry already terminal is refused, naming its status.
- The Python API `codescout.box.edit` gets the same: `edit(entry, status=…, fields=…)` beside the old/new form.
- The help text of `edit` and the box readmes name it; no new verb.

### The status `landed`

- Template `issues`: `landed: open` in `statuses`, `sink: [zombie]`, `rank: [severity]`, `hints: {landed: verify, zombie: reproduce first}`, and `severity` values reordered to `[high, medium, low]`. Template version bumps.
- The readme text of the template defines it: "`landed`: a fix is committed (see `## Fix provenance`); verify it, then `close … fixed`."
- An agent sets it with `edit <entry> {"status": "landed"}`. That works in every box made from the template, claude-plugins included, which has no `provenance` script.
- In codescout, the box script `provenance` also sets `landed` when it writes the section on an open-class entry (a second `edit` call through the Python API), and says so in its one output line. It never touches a terminal entry. Shipping `provenance` in the template is not part of this work.
- `close <entry> fixed` from `landed` is the normal end.

### Correcting the existing boxes

- codescout `docs/boxes/quality/bugs/readme.md` and claude-plugins `docs/boxes/bugs/bugs/readme.md` take the new keys (by hand or by the template upgrade path, whichever codescout has). Both declare `severity` as `[low, medium, high]` today, so both reorder it to `[high, medium, low]`. Every current value in codescout is declared (5 high, 29 medium, 50 low).
- The 21 entries with prose "not reproduced": read one by one; where the prose says it was not reproduced, set `zombie` and `last_observed` (the date the prose names). Where the prose is about something else, leave it.
- The 3 entries with "fixed in <sha>": run `provenance` with that commit (it sets `landed`), or close them if verification is already recorded.
- Entries without `severity` stay without; they rank after the rated ones. Rating them is not part of this work.

### Agent pattern

One entry in codescout (`knowledge/laws`, kind `law`, unless the operator names another collection), title close to: "A box row shows what an agent needs to choose; the fact lives in a field, not in prose." Body: the measured case, the rule (write "not reproduced" as `zombie` + `last_observed`, a committed fix as `landed`), and the check before work ("you know a bug from memory or a summary: run `box … show <key>` first").

### Tests (codescout)

- A capped view with `rank: [severity]` keeps the `high` entries and hides newer unrated ones.
- A `high zombie` with `sink: [zombie]` ranks below a `low open`.
- A `landed` entry is hot and its line ends with `— verify`.
- With `rank: [severity]` and `sink: [zombie]`, `list` and the hot view put the same entries in the same relative order (flags aside); without them, `list` keeps `created` order and the hot view `status_since` order.
- `edit` with `status`: a non-terminal move writes the log line and `check` stays green; a terminal status is refused naming `close`; an undeclared status is refused listing the declared ones; a terminal entry is refused.
- `find` and `resolve` order is unchanged on a box with `rank`.
- A readme without `rank`/`sink`/`hints` gives today's order (existing tests stay green).
- Schema errors: `rank` on a non-enum field; `sink` or `hints` on an undeclared status.
- `provenance` on an open entry sets `landed`; on a terminal entry it leaves the status.

## Left to the builder

- Where the shared order function lives (`hot_view.rs` or `table.rs`), and the exact text of schema errors.
- How the template version bump reaches existing boxes, if codescout has an upgrade path; else a hand edit of the two readmes.
- The exact hot-view line layout within the byte cap.
