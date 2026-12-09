---
anchors:
- src/cli/boxes/readme.rs#print_once sha256:39222babdcfe84d3ff42e66af888ce7d196dd592f7fe5394617096a7e6ad3bb3
- src/cli/boxes/readme.rs#compose sha256:1f0aed9605f40ab923101cd809938d8ce815c07055ffcfcfda0bef01bd0058ae
- src/cli/boxes/readme.rs#budget_line sha256:14930f48514251557cf27fb36840b160b54ec9524e7abec9b628459a3fa4747e
- src/librarian/lifecycle/write.rs#split_sections sha256:8b76b6bc9d1e3b26237f5d7b6e730fcb72b63d3c578154744fca69accd0bf493
- src/cli/boxes/open.rs#open_box sha256:948c98154a96d6efe2f88bcedfddc3559be28fc64d9a20bac3d7951d3ebc3a62
---

# A box's readme is paid for once per session, and shared text lives once

Date: 2026-11-28. Status: approved by the operator on 2026-11-28. Size: a project.
Source: a brainstorm with the operator on 2026-11-28, after the session that cut six readmes to the
2000-byte limit (commit `42e8aa7b7`).
Rests on: the IRON LAW of `CLAUDE.md` (items 1, 4 and 5: one method, token economy, few turns) and
`docs/superpowers/specs/2026-11-21-box-core-verbs-design.md` (the core card, the readme budget).

## Intent and why

Every `codescout box <key>` call prints the box's readme. The `CLAUDE.md` rule "run `codescout box
<key>` before working in a box" makes that call common. The operator audits the cost, sees nothing
broken, and does not want to waste tokens. The operator also sees the readmes grow, wants them to
have room to grow, and does not want the same text in many places. An agent that adds text to a
readme must learn that the space is paid for on every open.

Measured on 2026-11-28 (`.codescout/usage.db`, table `tool_calls`, `tool_name='call:box'`, 7 days):

- 1003 keyed opens in 88 sessions; 750 of them repeat a box that the same session had already
  opened. At about 2000 bytes of readme each, the repeats are about 1.5 MB, about 375,000 tokens.
  Five (session, box) pairs hold about 480 of the 750 repeats; one session opened `bugs` 174 times.
- The open view of five boxes is 4857 to 5847 bytes: the header 461 to 946, the hot view 2523 to
  3067, the readme 1859 to 1963. The readme is about 36% of the view.
- 8456 bytes of readme text in 11 boxes are byte-identical to the same section of their template
  (`knowledge/adr` 1614, the three `probes` boxes 2055 + 431 + 1193, `quality/windows` 1259,
  `runtime/runtime` 1200, `codescout/recon` 704). Only `adr`, `probes`, `windows`, `runtime` and
  `recon` copy sections whole; the other `issues` boxes edited theirs.
- 4 of 18 boxes that name a template name one that does not exist: `client-frictions` (3 boxes) and
  `box` (`codescout/prompt-hamsa`). Neither the binary nor `.codescout/box/templates/` holds them.
- `add` with no body files the readme's `## Entry template` section as the body
  (`render_entry`, `src/librarian/lifecycle/write.rs`; `entry_template`, same file). 93 of the 255
  (session, box) pairs that opened a box also ran `add` in it.

## Goals

1. **A cap that leaves room, and a lesson at the point of writing.** `README_BODY_BUDGET`
   (`src/cli/boxes/check.rs`) goes from 2000 to 3000 bytes. When the readme an open prints reaches
   90% of the cap (2700 bytes), the open view prints a line above it, and `check` notes it (its JSON
   carries the number for every box):
   `readme: 2754 of 3000 bytes. Every open of this box prints these bytes once per session; keep a rule here only if the core or the template does not already say it.`
2. **Print a readme once per session.** The first open of a box in a session prints the readme. A
   repeat open prints the header and the hot view, which change during a session, and one line in
   place of the readme: `readme printed earlier in this session (N bytes, unchanged); if you have
   not read it, run codescout box <key> --full.` A readme whose text changed prints in full. A
   compaction clears the session's readme topics (Design), so the next open prints in full.
3. **Shared text lives once, in the template.** A box readme may leave out a `##` section that its
   template holds. The open view and `check` read the box as the template's sections plus the box's
   own (the rule is under Design). The three `probes` boxes, `adr`, `windows`, `runtime` and
   `recon` shed their copies.
4. **The core says what every box repeats.** `codescout box help close` states that a terminal status
   takes a reason (`--text reason -`). A readme stops saying "the entry says why".
5. **An entry in the horizon box** for the audit that this design does not build (see Non-goals).

## Non-goals

- **Hiding `## Entry template` from the open view.** Rejected on measure: it saves about 340 bytes
  per open, and the 93 pairs that add need it and would pay a second call.
- **The audit itself:** a check that finds lines repeated across readmes or from the core text, and a
  note when a template is newer than the box's stamp. Goal 5 files it as an idea.
- **Repeated rows of the hot view** (the key slug repeats the title, about 840 of 3067 bytes in
  `bugs`). The hot view is 52% of an open, but it is a different surface.
- **Box templates** (several collections in one template) and **a refusal of `close` without a
  reason.** The IRON LAW item 6 asks the core to do what the agent meant.
- **A change to `--json` output.** It stays full on every call.

## Anti-goals

- An agent that lost the readme and does not get it back. A compaction re-arms the readme topics. A
  Codex thread and a call with no session id print in full. A subagent is only mitigated, by the
  wording of the repeat line (Design, "Subagents").
- `check` and the open view measuring two different texts.
- Two ways to compose a readme. A template section is inherited or overridden, never both.
- A box that drifts from its template unseen. Goal 3 inherits the text, so a template edit reaches
  every box at once; the stamp `template_version` stays so a later audit can compare it.

## Constraints

- The IRON LAW of `CLAUDE.md`. Costs: goal 2 adds one flag (`--full`, as `show --full` does) and one
  repeat line; goal 3 adds one inheritance rule. Goal 2 is worth it because it removes 25 times the
  bytes that hiding the entry template would.
- **The ledger.** `GuideLedger::load("box-<session id>", hints_dir).insert(topic)` returns whether the
  topic is new (`first_box_call`, `src/cli/boxes/core.rs`). It is a file of its own, `box-<id>.json`
  in the hints directory, and `first_box_call` is the only code that touches it. The
  `workspace(post_compact=true)` handler (`src/tools/config/mod.rs`) clears only the server's ledger
  (`ctx.guide_hints_emitted`), so today nothing re-serves the core card after a compaction. Whether a
  `/clear` gives a new session id, and so a new file, is not verified; the builder checks it and, if
  the id stays, adds `/clear` to the re-arm step.
  `first_box_call` returns false for a Codex root id and for no id: a Codex thread and a call with no
  session id print in full.
- **No subagent signal in the CLI.** A subagent shares its parent's session id (the comment of the test
  at `src/cli/boxes/mod.rs`, "A subagent shares its parent's session id: it gets the line, not the
  card"). `Session` (`core.rs`) holds an id and the hints directory. `call:box` rows have no `agent_id`
  (0 of 6287).
- **Layering.** `src/librarian/` imports `crate::cli` only in two tests. Templates live in
  `src/cli/boxes/templates.rs`. The lifecycle reader (`read_collection_dir`,
  `src/librarian/lifecycle/collection.rs`, reads the entry template with `entry_template`) must not
  import them, so `## Entry template` is never inherited: it stays in the box file.
- **The peer design** `2026-11-27-self-contained-box-design.md` (approved) moves box verbs into the
  box folders and keeps `box new` as a copy of a template folder. This design changes what `box new`
  writes (goal 3) and touches `templates.rs`. The two designs must be built in an order that the
  peer sessions agree to; a notice goes out when this design is approved.
- The 4 missing templates (above) must not break an open or a `check`.
- Template bodies keep a limit of 2000 bytes (`the_issues_readme_body_is_at_most_2000_bytes`,
  `src/cli/boxes/templates.rs`): every box inherits them, so they stay small. A box's composed
  readme may be 3000.

## Approaches

The operator chose among these on 2026-11-28.

- **A. Hide the entry template from the open view; show it at `add`.** Saves about 340 bytes per
  open. Costs a call for 36% of the opens. Dropped: it conflicts with item 5 of the IRON LAW.
- **B. A box keeps only its own sections and inherits the rest from its template.** Removes the
  copies and the drift. Alone it changes no open, because the open view still prints the inherited
  sections. Kept, for the maintenance and as the base of goal 2.
- **B'. B, and a readme printed once per session.** Goal 2 gives the token saving. It rests on the
  ledger that the core card already uses. Picked.
- **C. Only the cap and the budget line.** Cheapest, but repeats stay. Dropped.

## Design

### The measure (goal 1)

One function returns the text that an open prints for a box: the composed readme body (goal 3), the
bytes after the frontmatter, untrimmed. The open view prints it trimmed, as today. The open view, the
`check` finding and the budget line all call that function, so they agree. `README_BODY_BUDGET`
becomes 3000; the five tests that name 2000 and 2001 in `check.rs` move to 3000 and 3001.

The line of goal 1 prints when the measure is at least 2700, directly above the readme, on the first
print only, and only for a collection readme (a box readme holds a few bytes and has no template).

`check` has three outputs. Over 3000: one finding, as today. From 2700 to 3000: one note with the
number and the lesson. Under 2700: nothing. `check --json` carries `readme_bytes` and `limit` for
every box that has a readme; `readme_over_budget` keeps its meaning.

### Once per session (goal 2)

In `open_box` and in `open_whole_box` (`src/cli/boxes/open.rs`; a whole-box open prints the box
readme the same way), before the readme is appended:

1. Take the text that the open prints and its hash (the first 8 hex digits of SHA-256 of the trimmed
   text).
2. Take the session through `Session` as `first_box_call` does. With no id, or a Codex root id, print
   in full.
3. `insert` the topic `box-readme#<project hash>/<address key>/<hash8>` in the ledger `box-<id>`. The
   project hash is the first 8 hex digits of SHA-256 of the project root path, so two projects that
   hold a same-named box with the same text do not share a topic. New: print the readme. Not new:
   print the repeat line.
4. `--full` prints the readme without reading the ledger, and records the topic.

A changed readme has a new hash, so a new topic prints it.

**Compaction.** The `post_compact` handler gets one more step, under the same condition as its
existing clear (it keeps the ledger when the last session start was not a compaction): it loads the
ledger `box-<id>` from the directory of the server's ledger and calls
`re_arm(&["box-readme"], RearmCause::PostCompact)` on it. The handler cannot do this today: the
ledger's `path` is private and `ToolContext` holds no hints directory (the server keeps it in a local
in `src/server.rs`). The smallest change is an accessor on `GuideLedger` that loads a sibling file of
the same directory; the builder decides, and a test must cover the test override
(`ServerEnv.guide_hints_dir`). `re_arm` removes every topic that is `box-readme` or starts with
`box-readme#`. The file is the link between
the CLI process and the server process; no other channel is needed. A client with no hook (no
`session_start_source`) gets the clear, so the failure mode is to print too much. My call: the same
step also re-arms the card topic `box-core`, because it is the same defect and costs 1.1 KB once.

**Subagents.** The CLI cannot tell a subagent from its parent. A subagent that opens a box its parent
opened gets the repeat line, as it gets the core line and not the card today. The repeat line is
written for that reader: it says the readme was printed earlier and gives the call that prints it
again. If entries from subagents that break a readme rule rise (the `check` findings), the next step
is a `SubagentStart` re-arm of the `box-readme` topics, through the request file that re-arms the
server's ledger (`RearmCause::SubagentRearm`). That step needs a change in the companion plugin, so it
is not part of this design.

### The inheritance rule (goal 3)

**Splitter.** One function splits a readme body into sections at `## ` lines outside a code fence. It
lives next to `entry_template` in `src/librarian/lifecycle/write.rs` and shares its `FenceState`;
`entry_template` calls it, so the repository holds one parser. A `###` line belongs to the `##`
section above it. The text before the first `##` line is the intro, and it holds the `# Title` line.

**Composition.** The composed readme is the box's body as written, then each template section whose
heading the box lacks, in the template's order. Headings compare trimmed and case-insensitive. The
box's intro and its sections keep their place and text, so a box that inherits nothing prints as
today. A box drops an inherited section by writing the heading with an empty body; the open view then
prints neither. A box that repeats a heading overrides once and keeps the repeat as written. The
template's own intro, its `# {title}` line and its frontmatter are not inherited. An inherited
section that holds `{title}` gets the box title; the builder checks whether any template section
holds a placeholder (the 7 templates read on 2026-11-28 hold `{title}` only in the title line).
`## Entry template` is never inherited (Constraints).

The composition function takes the box body and the template body and returns the text. The cli
calls it from `open` and `check`; `src/librarian/` does not call it.

A box whose template is missing composes nothing and prints its own body; `check` says
`template <name> not found` as a note. A box with no `template:` line is unchanged.

`box new` writes the box readme with the title, the frontmatter and the sections the box adds, and no
copy of the inherited sections. The migration of the existing boxes drops each section that is
byte-identical to its template's, using the same splitter (a one-off script, not a verb: nothing
would use it afterwards).

### The core sentence (goal 4)

`help close` gets one line: a terminal status takes a reason, `--text reason -`. The card stays under
its 1150-byte test (`the_card_is_at_most_1150_bytes_and_names_every_core_verb`). After it lands, the
readmes that repeat the rule lose that line.

### The horizon entry (goal 5)

One entry in `knowledge/horizon`: a box audits itself. It names the text the readme repeats from the
core, a template or a sibling box, the room it has left, and a template newer than the box's stamp.
It prints what to cut and never rewrites a readme. It is related to `heal.py` of the `adr` box
(`F7` repaired, `F6` printed) and blocked by the open entry "The door cannot rewrite anchors or set
created, so a box verb cannot heal a moved anchor or migrate…".

## Change scenarios absorbed

- A rule in a shared template is wrong. One edit reaches every box that inherits it (today: three
  edits in the `probes` boxes, and they have already drifted by up to 400 bytes).
- A readme grows. The budget line and `check` show the room before the cap is hit.
- An agent opens the same box 60 times in a session. Each repeat costs the header, the hot view and
  one line.

## What would show it is wrong

- A repeat open is followed by `--full` in more than a few percent of the cases: the agents do not
  trust the line.
- After a compaction or in a subagent the first open does not print the readme (a test must catch
  this before release).
- `check` findings about entries that break a readme rule rise after the change.
- The saving does not show: `call:box` rows log no `output_bytes` today (the column is 0), so the
  change also records the bytes of each open, which is what the first 7 days after the release are
  compared against.

## Left to the builder

- The exact parser place of `--full` on an open call; the exact wording of the repeat line.
- The order of the parts and the notice to the peer sessions. A suggested order: goal 1, goal 2 with
  the compaction step, goal 4, goal 3 with its migration, goal 5.
- The list of boxes that the migration changes (`adr`, the three `probes` boxes, `windows`,
  `runtime`, `recon` are the ones with whole identical sections on 2026-11-28).
- Recording the bytes of each open in the `call:box` usage row (`output_bytes` is 0 today). The
  first 7 days after the release are compared against the 750 repeat opens and about 1.5 MB above.

## My calls (please check)

1. The cap measures the composed readme, not the file. The budget line then says what an open
   prints.
2. The threshold 90% is the operator's; 3000 bytes is the operator's.
3. `## Entry template` is not inherited, because of the layering. About 1.5 KB of identical text
   stays duplicated at rest.
4. Template bodies keep 2000 bytes.
5. `--json` stays full.
6. The migration is a one-off script, not a verb.
7. The horizon entry is filed after this design is approved.
8. A compaction re-arms the readme topics and the card topic `box-core` through the file of the
   `box-<id>` ledger.
9. A subagent gets the repeat line, with wording for a reader who has not read the readme. The
   `SubagentStart` re-arm is a later step.
10. Once per session also applies to a whole-box open; the budget line does not.
11. The topic carries a project hash; the hash covers the trimmed text.
12. Composition appends inherited sections after the box's own text.
