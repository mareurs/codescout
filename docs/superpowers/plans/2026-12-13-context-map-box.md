# The Context Map Box Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** a box collection `context-engineering/context-map` that holds one anchored `surface` entry for each text an agent reads, so `codescout box context-engineering/context-map check` names an entry when its text changes.

**Architecture:** a repository template `context-map` (copied from `adr` and `laws`) makes the collection. About 13 entries are filed by hand with `codescout box … add`. No Rust code changes. `src/prompts/README.md` § Surfaces gets one pointer line.

**Tech Stack:** codescout box CLI (`codescout box new`, `add`, `check`, `reaffirm`), Markdown, a scratch git repository for the mechanism test.

**Spec:** `docs/superpowers/specs/2026-12-13-context-map-box-design.md`

## Global Constraints

- Kind: one, `surface`. No `decision` kind (`knowledge/adr` keeps decisions).
- Collection address: `context-engineering/context-map`. Template name: `context-map`, version 1.
- Template keys (from the spec): `entry_kinds`, `anchored_kinds`, `judged_kinds` = `[surface]`; statuses `current` (open), `superseded` (terminal), `dropped` (terminal); `initial_status: current`; field `reader` (scalar, required); `commit: new-entries`; `key_style: dated`; `hot_cap: 12`; `lifetime: ledger`.
- Entry title: `<who> reads <what>, <when>`. Body: three lines, `**When:**`, `**Fed by:**`, `**Holds / Must not hold:**`.
- An anchor is a path inside the repository: `path`, `path#symbol` or `path.md#heading`. The file must be tracked, not ignored and equal to `HEAD`. A `..` or absolute path is refused.
- Anchor each const that holds text, and the function that joins them, not the whole file, wherever a symbol anchor parses.
- Text in the repository is English. Entries carry no history words ("was", "formerly").
- Commit only your own paths: `git add -- <paths> && git commit -m "<msg>" -- <paths>`. The checkout is shared and dirty with peers' work. Never `git add -A`.
- Commit messages end with `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`.
- Hook texts of `codescout-companion` are out of scope (no anchor reaches another repository).

## Review Focus

Failure modes the spec implies; the task that owns each pins it with a step.

1. A Rust `const` anchor is refused or does not flag a change of the const. Expected: it anchors, and a change of a sibling const leaves the entry clean. (Task 1 step 4; the fallback is in the same step.)
2. A file in the first batch is dirty in a peer's working tree. Expected: `add` refuses with `differs from HEAD`; pick a symbol in a clean file, or wait. Never commit the peer's change. (Task 3.)
3. Two entries need the same const (one text, two readers). Expected: filed, because the template lists `shared_anchor_kinds: [surface]`. (Task 1 step 5.)
4. An entry states a **When** or **Fed by** that the code does not do. Expected: every claim in the body carries `file:line` read in this session. (Tasks 3, 4, 5.)
5. A flagged entry has no way back to clean. Expected: `reaffirm` clears it. (Task 1 step 6.)

---

### Task 1: The template, tested in a scratch repository

**Files:**
- Create: `.codescout/box/templates/context-map/readme.md`
- Scratch (outside the repository): `$SCRATCH/cm/` where `SCRATCH=/home/marius/.cache/cc-tmp/claude-1000/s/318817998619/scratchpad`

**Interfaces:**
- Produces: the template `context-map` (loadable by `codescout box new context-map context-engineering/context-map --title "…"`), and the confirmed rule for Rust const anchors that Tasks 3-5 use.

- [ ] **Step 1: Write the template.** Frontmatter, exactly:

```yaml
---
box: knowledge
collection: context-map
lifetime: ledger
singleton: false
summary: "one entry for each text an agent reads, anchored at the code that holds it"
version: 1
entry_kinds:
- surface
anchored_kinds:
- surface
judged_kinds:
- surface
shared_anchor_kinds:
- surface
statuses:
  current: open
  superseded: terminal
  dropped: terminal
initial_status: current
fields:
  reader: {type: scalar, required: true}
commit: new-entries
key_style: dated
hot_cap: 12
---
```

  Body: `# {title}`, then four short sections. *What a surface is*: a text an agent reads, from the server instructions to a refusal message. *What goes in an entry*: the title form, `reader`, and the three body lines of the Global Constraints. *Anchors*: the rules of the Global Constraints, including the const-and-joining-function rule and that a flagged entry is re-read, then `reaffirm`ed or `supersede`d. *Not here*: a decision (`knowledge/adr`), a rule or trap (`knowledge/laws`), a byte budget (`src/prompts/README.md`). Say in one line that `shared_anchor_kinds` is on because one text may have two readers. Follow the sentence rules of `src/prompts/README.md` § Rules: current situation only.

- [ ] **Step 2: Verify the template loads.**
  Run: `codescout box new`
  Expected: a line `context-map   ledger …   one entry for each text an agent reads, anchored at the code that holds it`, and no `broken` or `unknown key` text for it. If it names an unknown key, fix the frontmatter (the allowed header keys are in `src/cli/boxes/templates.rs` `parse`).

- [ ] **Step 3: Build the scratch repository.** In `$SCRATCH/cm`: `git init`; write `src/a.rs` with `pub const A: &str = "one";` and `pub const B: &str = "two";` and `pub fn join() -> String { format!("{A}{B}") }`; copy the template to `.codescout/box/templates/context-map/readme.md`; write `.gitignore` with the line `/.codescout/derived.db*`; commit. Run `codescout box new context-map context-engineering/context-map --title "Context map"`; commit the paths it prints.

- [ ] **Step 4: Test a Rust const anchor.** In the scratch repository run:
  `codescout box context-engineering/context-map add --kind surface --title "an agent reads A, at start" --reader "every client" --anchor src/a.rs#A --text body - <<'EOF'` then the three body lines `EOF`.
  Expected: the key is printed, and the entry is committed. Then change `A` to `"uno"`, commit, and run `codescout box context-engineering/context-map check`. Expected: the entry is named (anchor changed). Revert `A`, change `B`, commit, run `check`. Expected: the entry is not named.
  **If `add` refuses `src/a.rs#A`:** record the refusal text, and in Tasks 3-5 anchor the function that reads the const (`#join` here) and the whole file only when no symbol parses. Say this in the final report.

- [ ] **Step 5: Test shared anchors.** Add a second entry with `--reader "a subagent"` and the same `--anchor src/a.rs#A`. Expected: filed, with a `related:` line, not refused. (Remove `shared_anchor_kinds` from the template and repeat to see the refusal; restore it.)

- [ ] **Step 6: Test the way back.** With `A` changed and committed, run `codescout box context-engineering/context-map reaffirm <key>` for the flagged entry. Then `check`. Expected: clean.

- [ ] **Step 7: Commit the template** from the repository root:
  `git add -- .codescout/box/templates/context-map/readme.md && git commit -m "feat(box): the context-map template, one anchored entry for each text an agent reads" -- .codescout/box/templates/context-map/readme.md`

---

### Task 2: The collection and the pointer

**Files:**
- Create: `docs/boxes/context-engineering/context-map/readme.md` (made by `box new`)
- Modify: `src/prompts/README.md` § Surfaces (one line)

**Interfaces:**
- Consumes: the template of Task 1.
- Produces: the collection `context-engineering/context-map`, empty, that Tasks 3-5 fill.

- [ ] **Step 1: Make the collection.** `codescout box new context-map context-engineering/context-map --title "Context map"`. Expected: it prints a commit line. Run that commit line, adding only the paths it names.

- [ ] **Step 2: Add the pointer.** In `src/prompts/README.md` § Surfaces, add one line after the intro of the section: the map of who reads each surface and what feeds it is the box `context-engineering/context-map` (`codescout box context-engineering/context-map`); this list names the surfaces, the box names the readers. Current-situation wording only. Do **not** edit `CLAUDE.md`: its § Prompt Surface Consistency already routes to this README, and CLAUDE.md admits only a line a session would act wrongly without (a call of this plan; the spec asked the builder to decide).

- [ ] **Step 3: Verify the guards.** Run `cargo test --lib prompts::tests` and `cargo test --lib server::tests::prompt_surfaces_reference_only_real_tools`, through `scripts/with-slot.sh`. Expected: pass. Run `codescout box context-engineering/context-map` . Expected: the collection with 0 entries, the kind `surface` and `anchors on surface`.

- [ ] **Step 4: Commit.** Commit the paths of step 1 and `src/prompts/README.md`, by path. The README must be committed before any entry anchors a file that cites it.

---

### Task 3: Entries for the texts the server sends

**Files:**
- Create: entries in `docs/boxes/context-engineering/context-map/` (`add` writes and commits each)

**Interfaces:**
- Consumes: the collection of Task 2 and the anchor rule of Task 1 step 4.

**The procedure for every entry** (it is the test: an entry without it is a guess):

1. Open the anchor with `symbols(name=…, include_body=true)` or `read_file` with a line range. Do not write from memory or from this plan.
2. Write **When** with the `file:line` of the code that delivers the text, **Fed by** with the `file:line` of what fills it, **Holds / Must not hold** from the text itself.
3. `codescout box context-engineering/context-map add --kind surface --title "…" --reader "…" --anchor … --text body - <<'EOF' … EOF`.
4. `codescout box context-engineering/context-map check`. Expected: the new entry is not named.

If `add` says `differs from HEAD` for a file (a peer's change), anchor a symbol in a clean file or skip that entry and list it in the report. Do not commit another session's change.

| # | Title (form: who reads what, when) | `reader` | Anchors (confirm each parses) |
|---|---|---|---|
| 1 | The agent reads `server_instructions`, once at MCP session start | every MCP client | `src/prompts/mod.rs#SERVER_INSTRUCTIONS`, `src/prompts/mod.rs#build_server_instructions`, the headings of the `server_instructions` slice of `src/prompts/source.md` (`Iron Laws (never X, do Y)`, `Search/Edit decision quickref`, `Deeper guidance`) |
| 2 | The onboarding agent reads `onboarding_prompt`, when it onboards a project | an agent that onboards | the headings of the `onboarding_prompt` slice of `src/prompts/source.md` (`Memories`, `Ask the user`, `What the response carries`, `Finish`), `src/prompts/builders.rs#build_system_prompt_draft` |
| 3 | The agent reads the project status block, at activation and in responses | every MCP client | `src/prompts/mod.rs#build_project_status_segments`, `src/prompts/mod.rs#build_status_response_block` |
| 4 | The agent reads an opening guide, at session start, at subagent start and after a reminder | every session, every subagent | `src/prompts/mod.rs#SESSION_OPENING_GUIDE`, `#SUBAGENT_OPENING_BODY`, `#REMINDER_OPENING_BODY`, `#GUIDE_TOPICS` |
| 5 | The agent reads the opening guides when the first call triggers them | every session | `src/prompts/guides/project-activation-bootstrap.md`, `…-reminder.md`, `…-subagent.md` |
| 6 | The agent reads a tool-use guide when a tool call triggers it | a model after a tool call | `iron-laws-detail.md`, `progressive-disclosure.md`, `symbol-navigation.md`, `workspace-state.md` in `src/prompts/guides/` |
| 7 | The agent reads a box or librarian guide when it asks for it or a call triggers it | a model that tracks work | `librarian.md`, `librarian-runtime.md`, `scribe.md`, `scripting.md`, `tracker-conventions.md` in `src/prompts/guides/` |

Entries 5-7 name the 12 guides of `src/prompts/guides/`; confirm the count with `ls src/prompts/guides | wc -l` before filing, and put any guide not in a row into the nearest row.

- [ ] **Step 1: File entries 1-7** with the procedure above.
- [ ] **Step 2: Verify.** `codescout box context-engineering/context-map list`. Expected: 7 entries, all `current`; `check` names none.

---

### Task 4: Entries for the texts a tool call sends

**Files:**
- Create: entries in `docs/boxes/context-engineering/context-map/`

**Interfaces:**
- Consumes: the procedure of Task 3.

| # | Title | `reader` | Anchors |
|---|---|---|---|
| 8 | A model reads the guide hint after a tool call, when a guide applies | a model after a tool call | the symbols of `src/tools/core/guide_emit.rs` that build the hint (find them with `symbols(path)`) |
| 9 | A model reads the activation text, after `workspace(action="activate")` | a model that activates a project | the symbols of `src/tools/config/activation_text.rs` |
| 10 | A model reads a refusal and its hint, when a call is refused | a model after a refused call | the symbol of `src/error.rs` that renders `RecoverableError` |
| 11 | Every client reads the tool descriptions and schemas, on every `tools/list` | every MCP client, every request | the symbol that builds the tool list (find it with `grep` for `input_schema` in `src/server.rs`); one entry, not one for each tool |

- [ ] **Step 1: File entries 8-11.** Entry 11 says in **Must not hold** that the byte budget lives in `src/prompts/README.md` § The tool-surface budget, and cites it; it does not repeat a number.
- [ ] **Step 2: Verify.** `list` shows 11 entries; `check` names none.

---

### Task 5: Entries for the texts of this repository, then the gate

**Files:**
- Create: entries in `docs/boxes/context-engineering/context-map/`

| # | Title | `reader` | Anchors |
|---|---|---|---|
| 12 | Every session here reads `.codescout/system-prompt.md`, at project activation | every session of this repository | `.codescout/system-prompt.md` |
| 13 | Every session of this checkout reads `CLAUDE.md`, at start | every session of this checkout | the headings `IRON LAW — build for the agent`, `Development Commands`, `Git Workflow`, `Prompt Surface Consistency` of `CLAUDE.md` |

- [ ] **Step 1: File entries 12-13.** If a heading with `—` does not parse as an anchor, anchor `CLAUDE.md` whole and say so in the body.
- [ ] **Step 2: Verify the map.** Run `codescout box context-engineering/context-map check` and `codescout box context-engineering/context-map decisions`. Expected: 13 entries, none suspect. Do not edit a shared file to test the alarm: Task 1 step 4 proved it in the scratch repository.
- [ ] **Step 3: Run the gate** in the background, then end the turn: `./scripts/gate.sh` with `run_in_background=true`. The companion hook wakes the session. Expected: the gate passes. A failure that names a file outside this change is another session's; report it, do not fix it.
- [ ] **Step 4: Final report.** List: the 13 entries (or the ones skipped, and why), the result of the Rust const test (Task 1 step 4), whether CLAUDE.md was left unchanged, and the open decision about the plugin hooks (unanchored entries or a collection in `claude-plugins`).

---

## Self-review (done)

- **Spec coverage:** template (Task 1), collection (Task 2), first batch of about 12 (Tasks 3-5, 13 entries), pointer in `src/prompts/README.md` (Task 2), Rust const test (Task 1), rules in the template body (Task 1 step 1). The hook-text step is out of scope in the spec and stays an open decision in the report.
- **Calls made beyond the spec:** `shared_anchor_kinds: [surface]` (one text, two readers); `CLAUDE.md` left unchanged; guides grouped in three entries.
- **Types and names:** the collection address, the template name, the field `reader` and the kind `surface` are the same in every task.
