---
id: '9badbda2ee441de1'
kind: tracker
status: active
title: Box Timeline — Session Log
entry_prefix:
- F
- W
entry_high_water_W: 1
entry_high_water_F: 2
---

# Box Timeline — Session Log

> **Purpose:** Two-sided observation log for a multi-session work stream.
> Captures frictions (F-N) and wins (W-N) that the session producing it
> wants to preserve so future sessions inherit the lesson.
>
> **How to use:** Copy this file to `docs/trackers/<topic>-session-log.md`
> in the active project on first reconnaissance pass. Append F-N / W-N
> entries with:
>
> ```
> doc(action="append_entry", id="<artifact id>", id_prefix="F",
>          anchor_heading="## Template for new entries",
>          title="<one-line title>", body="**Observed:** ...",
>          index_row="| {id} | <date> | <sev> | <cat> | open | **<title>** — … |",
>          index_after_line="<the table line your row goes AFTER>")
> ```
>
> One call, one write — **and the index row belongs in that same call.**
> The server allocates the next id, formats the heading as `## F-N —
> <title>` (the only shape `link_scan` accepts as a definition), records
> the ledger's high-water mark, stamps `**Valid:** dated <today>` unless
> your body declares a class, and writes `index_row` with `{id}` replaced
> by the id it just allocated. The indexes are the eval surface, the
> sections are the evidence.
>
> **A row needs an anchor from SOMEWHERE, and there are two sources.**
> Best, once per ledger: declare `snapshot_anchor` in this file's own
> frontmatter, naming the index table's header line verbatim —
> `doc(action="update", id=…, patch={"extra": {"snapshot_anchor": "| ID |
> Date | … |"}})`. After that, `index_row` **alone** places every row at
> the block's **TAIL**, which is where a newest-last ledger wants it, and
> nobody chooses an anchor again. Otherwise pass `index_after_line` per
> call; it WINS when both are given. They are **not** symmetric —
> `index_after_line` with no `index_row` is refused, and passing neither
> anchor with a row is refused by name.
>
> **Choosing that per-call anchor fails silently in both directions, which
> is the reason to prefer the declaration above.** It inserts after the
> **first** line equal to what you pass: a non-unique line writes your row into the wrong
> table, and a line that does not exist writes nothing at all and
> allocates no id. Neither raises an error. **Prefer the target table's
> last existing row** — unique by construction, because ids are — over
> the `|---|---|` separator, which anchors to the table's **top** and is
> repeated 9 times in one live ledger. Top is right for a newest-first
> ledger like `bug-fix-session-log.md` and wrong for the oldest-first
> ones; the corpus does not agree, so your ledger decides. A declared
> `snapshot_anchor` sidesteps this whole paragraph.
>
> **Do not hand-allocate ids, and do not pre-write index rows.** A max-id
> is a fact about an instant, and a peer session in the same checkout can
> take the number between your scan and your write. Pre-written rows are
> worse: the allocator counts an id claimed by an index row, so rows
> written ahead of their sections consume the ids they name — which is why
> codescout's `statement-validity-session-log` starts at `statement-validity-session-log:F-2`/`statement-validity-session-log:W-3`
> rather than `statement-validity-session-log:F-1`/`statement-validity-session-log:W-1` (see `statement-validity-session-log:F-3` there).
>
> **`index_row` is not a pre-written row, and that warning does not reach
> it.** The server substitutes `{id}` after allocating, in the same write
> as the section, so no instant exists at which the row names an id the
> section does not. The warning is about a row you type yourself ahead of
> the append — that one still consumes the id it names.
>
> **A copy of this file is a ledger from its first moment.** The frontmatter
> above declares `entry_prefix: [F, W]`, which is why the recipe at the top
> is accepted on a fresh copy with nothing to declare first — and, because
> a declared file is a ledger, the librarian guard refuses direct edits to
> it from the start (`edit_file` says so by name). Retitle it and edit its
> prose and index tables with `doc(action="update", id=<the copy's artifact
> id>, patch={body_edits: [...]})` once the copy is catalogued; add entries
> only with `append_entry`, never by hand.
>
> **Lifecycle:**
> - Created at the start of a multi-session work stream.
> - Appended-to across every session that touches the work.
> - Entries with `Status: open` carry forward across sessions.
> - Promotion to permanent surfaces (`docs/conventions/`, ADRs, formal bug
>   trackers) happens when the entry's `Promote-when` / `Fix idea`
>   criteria fire.
> - File archived (moved to `docs/trackers/archive/`) when the work
>   stream wraps.

---

## Index

| ID | Date | Severity | Category | Status | Title |
|----|------|---------:|----------|--------|-------|
| F-<n> | YYYY-MM-DD | low/med/high | <category> | open | <one-line title> |
| F-1 | 2026-11-22 | med | plan-prose | open | **The timeline spec stated two evidence claims that no read supported** — caught by the Opus builder check |
| F-2 | 2026-11-22 | med | architectural | mitigated | **Spec D3's anchor write path did not exist in part 2's shape** — revised to `DocDoor::set_anchors` |

## Wins Index

| ID | Date | Impact | Pattern | Counterfactual | Status |
|----|------|-------:|---------|----------------|--------|
| W-<n> | YYYY-MM-DD | low/med/high | <pattern> | <what-would-have-happened> | open |
| W-1 | 2026-11-22 | high | scout-substrate-before-design | an event-based timeline built on `event_create` would keep box decisions only in the machine-local catalog | validated |

---

## Promotion status

**Audited:** <YYYY-MM-DD>, against the target surface itself — opened and read,
not recalled.

One line per `W-N` (and any `F-N` with a `Fix idea` bound for a permanent
surface). Check the **target**, not the entry: a `Promote-when` that fired is
invisible from inside the tracker, because `Status: validated` reads as healthy
either way. Record one of:

- **already promoted, no action** — quote the promoted text verbatim and name
  where it landed, so the next reader verifies instead of re-deriving.
- **UNFIRED, carried forward** — restate the criterion and the current datapoint
  count.
- **FIRED but not yet applied** — the one that leaks. Name the exact target
  surface and the exact text to add. This is an action item, not a note; set the
  entry's `Status:` to `promotion-due` so a query can find it.

> ⚠️ **Name every instance of the target, not the target's type.** This machine
> runs three Claude Code profiles (`~/.claude`, `~/.claude-sdd`,
> `~/.claude-kat`), each with its own `CLAUDE.md`. An audit that concluded
> *"not found in the user's global CLAUDE.md"* — singular — led to a promotion
> that reached one file of three on 2026-08-18. The session that found the gap
> was running on a profile **without** the rule, and applied it only because
> another profile's copy happened to be injected as project instructions. Three
> files that should be byte-identical have an md5; compare them.

> ⚠️ **For an INSTALLED artifact the target is the SERVING copy — not the repo
> source, and not the other copies.** Measured 2026-08-20: three rules promoted
> into a plugin skill were byte-identical across all three profile caches *and*
> stale against source, because the commit never bumped the version the cache is
> keyed on. Comparing the copies to each other reads **green** there — only
> comparing each copy to the claim catches it. And the session that made the edit
> is the **least representative observer**: its own reload resolved the skill from
> the repo source, so the confirming evidence sitting in front of it was evidence
> about the wrong artifact.

> ⚠️ **Anchor on a back-citation, not a verbatim quote.** A quote goes red when the
> promoted rule is legitimately reworded — a false positive produced by the
> promotion working as intended, observed 2026-08-20 when `codescout:R-89`'s bullet was
> rewritten and the tracker's stored quote had to be edited to match. The durable
> form is the promoted text citing its own entry id —
> *"([[reconnaissance-patterns:R-1]] + [[reconnaissance-patterns-archived-entries:R-7]] in codescout's `docs/trackers/reconnaissance-patterns.md`.)"* — so
> verification is a `grep` for the id and survives every rewording. Keep the quote
> as a reading aid; do not make it the predicate.

Run this when the work stream wraps, **and** whenever a criterion fires
mid-stream — an audit that only happens at archive time is one that happens
after the lesson was needed. Prior art:
`eduplanner-ui:docs/trackers/archive/calendar-insight-panel-session-log-2026-08-18.md`, whose
audit correctly caught its own `calendar-insight-panel-session-log-2026-08-18:W-4` as fired-and-unapplied and named the exact
text to promote.

## Category conventions

Use a short kebab-case category to group similar frictions. Prior
sessions have used:

| Category | When to use |
|---|---|
| `codescout-tool` | Friction in a codescout MCP tool (`grep`, `read_file`, `edit_markdown`, etc.) |
| `subagent` | Subagent produced unexpected output or diverged from instructions |
| `plan-prose` | Plan document had drift vs reality (wrong file paths, fictional code, mismatched counts) |
| `architectural` | Discovered structural property of the system that the plan / docs didn't surface |
| `self-friction` | Predicted a friction that turned out to be a false alarm — recorded for transparency |
| `<language>-<library>` | Language- / library-specific footgun (`rust-serde`, `python-typing`) |
| `release-pipeline` | Deployment-time gap (release binary missing, MCP reload needed, etc.) |

Add a new category by writing it as a kebab-case string; no central registry needed.

---

## W-1 — Scouting the substrate before designing the box timeline found that librarian events on a box entry never reach a committed file

**Observed:** 2026-11-22, brainstorming a "timeline" for boxes, built on events, at the operator's request.

**Pattern:** before proposing an event store for boxes, read the event store that exists (`src/librarian/tools/event_create.rs`, `src/librarian/catalog/event_text.rs`, `src/librarian/tools/state_at.rs`, `src/librarian/freshness.rs`) and the box record rules (`docs/superpowers/specs/2026-11-17-box-pattern-design.md` § 7).

**Counterfactual:** the obvious design reuses `event_create` (`note`, `superseded_by`) per entry. The test `a_flagged_ledger_or_entry_document_gets_no_text` pins that an event on a document with `entry_kind` gets no text twin: the event is only a catalog row, and the catalog is machine-local and git-ignored. Box spec § 7 says "the file is the record, a commit is transport". A timeline on those events would be lost on a fresh clone and invisible to peers. `doc(link, rel=supersedes)` also refuses a lifecycle entry (`src/librarian/tools/link.rs:196`), so the second obvious path is closed too.

**Confirming data points:**

- `freshness::compute` returns `Superseded` only when the latest event is `superseded_by`; any later event hides the supersession. Same code on `integration/identity-e4-e8-20261117`.
- `replay_state_at` seeds the frontmatter from the current artifact row, so a past state shows today's value for a field no event patched.
- No tracker under `docs/trackers/` holds a `**Supersedes:**` line, although the horizon readme defines it.
- 7 entries have `entry_kind: decision`, all `status: open`; later facts are appended as dated body paragraphs, which the entry `log` does not record.

**Impact:** high

**Promote-when:** the box timeline design doc cites this entry as the reason it keeps its record in committed files.

**Status:** validated

**Valid:** dated 2026-11-22

**Rests on:** box pattern spec § 7, "the file is the record, a commit is transport".

---

## F-1 — The timeline spec stated two evidence claims that no read supported: cross-box checks already work, and all 7 decisions are open

**Observed:** 2026-11-22, the builder check (fresh Opus subagent) of `docs/superpowers/specs/2026-11-22-box-timeline-design.md`.

**Claim 1, wrong:** "`LifecycleTree::build` reads every document of the repository … so `cited_target_closed` already follows a citation into another box." The doc comment of `closed_dates` says "every input document"; I read "input" as "repository" and did not check the callers. Verified after: the one production caller of `LifecycleTree::build` is `load_collection_dir_in` (`src/librarian/lifecycle/collection.rs:316`), which passes one folder; `load_docs` and `lifecycle_findings` (`src/librarian/lifecycle/scan.rs:205`, `:252`) are called only from tests. `codescout box <key> check` says in its own scope line "a cited target in another folder is not checked" (`src/cli/boxes/check.rs:78`).

**Claim 2, wrong:** "All 7 have status `open`." I counted decisions with `grep '^entry_kind: decision'` and never read their status. Three `residuals` decisions are `done`.

**Cost if not caught:** the plan would have assumed cross-box resolution is free (the repository-wide set is 3152 tracked `.md` files, not about 100 entries) and that the 7 decisions are in force as they are, when D1 would have hidden three of them.

**Severity:** med — caught before any plan or code; a plan built on it would have needed a rework of D1, D4 and D5.

**Lesson:** a doc comment names the parameter, not the population; read the callers before writing "reads every …". Count a property by reading it, not by the filter that selected the set.

**Status:** open

**Valid:** dated 2026-11-22

## F-2 — Spec D3 said core verbs write anchors through a lifecycle write function; box core part 2 lets box functions reach a file only through DocDoor JSON, which refuses reserved names

**Observed:** 2026-11-22, the reconnaissance before writing `docs/superpowers/plans/2026-11-22-box-timeline.md`.

**Plan said:** spec D3, writer's call 1: "Only the core verbs … write it, through a lifecycle write function that takes anchor targets, not hashes".

**Reality:** on `feat/box-core-part-2-20261121`, every box function (`file_entry`, `box_close_with`, `box_now`, in `src/memory/intent/boxes.rs`) reaches a file only through `DocDoor::call(input: Value)`, a JSON `doc` call; the two implementations are `LibrarianDoor` (`src/cli/boxes/door.rs`) and the MCP memory route's `AdapterDoor`. The door refuses every reserved name as a field (`render_entry`, `write.rs:661`; `apply_fields`, `write.rs:419`), and the `patch` keys of `doc(update)` are a closed list in the advertised schema, so a new key costs tool-surface characters.

**Resolution:** `DocDoor::set_anchors(id, &[Anchor])` with a default refusal; `LibrarianDoor` implements it through an in-crate writer (`src/librarian/tools/lifecycle_anchors.rs`, plan Task 6) that reuses `ReadDoor::text_for_write` and `write_catalogued_file` as `update::call` does. No public parameter; the memory route refuses. Spec D3 and writer's call 9 updated.

**Cost if not caught:** a Task 6 implementer would have either bypassed the door with a direct file write (no catalog refresh, no link refusal) or added an undocumented `patch` key (doc-vs-code drift against the closed key list).

**Severity:** med

**Status:** mitigated

**Valid:** dated 2026-11-22

## F-N entry template

Pass this block as `append_entry`'s `body` (without the `## F-N — <title>`
line — the server writes the heading from `title`). Put the matching Index
row in the same call, as `index_row` (see *How to use* above); writing it
afterwards is the second write that call exists to remove. Do not allocate the id
yourself.

```markdown
## F-N — <one-line title>

**Observed:** <date, session task>

**When:** <what you were trying to do>

**Expected:** <what plan / docs / prior session said>

**Got:** <actual observed reality>

**Probable cause:** <one sentence>

**Workaround:** <what you did to proceed>

**Severity:** low | med | high

**Status:** open | wontfix-false-alarm | fixed-verified | mitigated | promoted-to-bug-tracker | pinned-as-eval-baseline

**Valid:** invariant | dated YYYY-MM-DD | conditional — <the event that ends it>

**Rests on:** <one durable sentence — an ADR, a decision, or the principle this
instantiates>

**Fix idea / Pointer:** <issue # in formal tracker, plan task ID, or "TBD">

---
```

## W-N entry template

Pass this block as `append_entry`'s `body`, with `id_prefix="W"` — F-N and
W-N have separate counters. A win without a **Counterfactual** is marketing
— name what would have happened without the pattern, with at least one
piece of evidence.

```markdown
## W-N — <one-line title>

**Observed:** <date, session task>

**Pattern:** <the practice that worked>

**Counterfactual:** <what would have happened without the pattern, with evidence>

**Confirming data points:** <list of session moments validating the pattern; aim for ≥2>

**Impact:** low | med | high

**Promote-when:** <criterion for graduating into permanent docs (`docs/conventions/<topic>.md`, ADR, etc.)>

**Promoted-to:** <surface + section, one per line, line-start — omit until it lands>

**Status:** validated | promotion-due | promoted-to-permanent-docs | archived

**Valid:** invariant | dated YYYY-MM-DD | conditional — <the event that ends it>

**Rests on:** <one durable sentence — an ADR, a decision, or the principle this
instantiates>

---
```

---

## Status vocabulary

Codified so the Index column means the same thing across sessions.

### Friction statuses

| Status | Meaning |
|---|---|
| `open` | Observed, not yet resolved. Default for new entries. |
| `wontfix-false-alarm` | Initial observation was wrong; documented for transparency rather than deleted. |
| `mitigated` | Workaround in place; root cause not fully resolved. |
| `fixed-verified` | Code / process fix landed AND empirically confirmed. (`fixed` alone is too weak — verification is part of the status.) |
| `promoted-to-bug-tracker` | Moved to a formal tracker (`docs/issues/*`, `docs/TODO-*`, GitHub issue). The session log keeps the pointer; the formal tracker owns the lifecycle. |
| `pinned-as-eval-baseline` | Kept verbatim as a reference point for measuring later improvements. Do NOT close — its job is to remain comparable. |

### Win statuses

| Status | Meaning |
|---|---|
| `validated` | Pattern confirmed by ≥1 counterfactual data point. Default for entries with evidence. |
| `promotion-due` | `Promote-when` has **fired** and the text is not yet on the target surface. An action item, not a resting state. Exists because `validated` cannot distinguish "criterion not yet met" from "criterion met, nobody harvested it" — and both read as healthy, which is how a lesson sits unpromoted while the failure it describes recurs. |
| `promoted-to-permanent-docs` | Moved into a `docs/conventions/` page, an ADR, a skill, or another permanent surface (a `CLAUDE.md` line only when it passes that file's residency test). Session log keeps the pointer — and, for a multi-instance target, names every instance it landed in. |
| `archived` | Pattern no longer load-bearing — either the underlying system changed or the discipline became automatic. |

---

## Template for new entries

<!-- New F-N / W-N entries land above this line. This heading is the anchor:

     doc(action="append_entry", id="<artifact id>", id_prefix="F",
              anchor_heading="## Template for new entries",
              title="<one-line title>", body="**Observed:** ...",
              index_row="| {id} | <date> | <sev> | <cat> | open | **<t>** — … |",
              index_after_line="<the table line your row goes AFTER>")

     The server allocates the id, writes `## F-N — <title>` at the ledger's
     own level, records the high-water mark, stamps `**Valid:** dated
     <today>` AND writes the index row with `{id}` filled in — one write.
     A row needs an anchor from SOMEWHERE: `index_after_line` per call, or
     a `snapshot_anchor` declared once in this file's frontmatter, after
     which `index_row` alone lands the row at the block's TAIL. Passing
     `index_after_line` with no `index_row` is refused; they are not
     symmetric. A per-call anchor must be UNIQUE (first match wins,
     silently) and decides top vs bottom — prefer the last existing row.
     Do not hand-allocate ids; do not type the row yourself ahead of the
     call. -->
