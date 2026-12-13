> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 1 section after the line of dashes.

# The Context Map Box Implementation Plan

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

