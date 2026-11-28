---
id: 'f2ecdd76a6189efb'
kind: research
status: reference
title: Tool usage patterns — the prompt improvement candidates
tags:
- grep
- prompt-quality
- iron-law-7
---

# Tool usage patterns: the prompt improvement candidates

The candidates for a change of the prompt surfaces that the observations of the box `tool-usage-patterns` suggested. They were a section of the tracker of the same name, whose 34 observations moved into the box on 2026-11-26. The observations are `T-N` entries of the box: `codescout box tool-usage-patterns`.

## Prompt improvement candidates

### Input-shape frictions are repair candidates, not prompt candidates (2026-07-10)

Param-*shape* frictions — `file_path` for `path`, inverted filter leaves `{op:{field,value}}`,
buffer handles under `output_id` — are malformed-input mistakes (the agent picked the right
tool), **not** tool-selection mistakes, so they are deliberately NOT T-N observations. They are
resolved by **repair-and-continue** (auto-correct the deterministic mistake + attach an advisory
note) rather than a `server_instructions` edit, because the correction note is self-describing at
the moment of the mistake. See ADR
`docs/boxes/knowledge/adr/2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and.md`. Rule of thumb: a
*deterministic* input mistake is a repair candidate; only a genuine
tool-*selection* gap is a prompt candidate.

### Iron Law #7 — Scope distinction for grep vs semantic_search

Target: the `## Search/Edit decision quickref` in `src/prompts/source.md`. It already routes a
known concept to `semantic_search`, an exact string to `grep` and callers to `references`; the
candidate adds the scope distinction:

> - "Which files in **this directory** reference these fields/constants?" → `grep` with `path=` scope ✓
> - "Which files **anywhere in the codebase** deal with this concept?" → `semantic_search("concept")` ✓
> - "How is a symbol accessed at call sites?" → `symbols(name=X)` to find defining file, then `references(symbol, path)` — not another grep
> - "Searching for an **enum value or string constant**?" → `grep` ✓ — constant values aren't navigable symbols

### Anti-Patterns table — Add missing rows

| ❌ Never do this | ✅ Do this instead | Why |
|---|---|---|
| `grep("field")` to find all usages | `references(symbol, path)` | LSP finds structured usages; grep matches comments, strings, unrelated identifiers |
| `grep("ENUM_VALUE")` on source | grep ✓ if value isn't a navigable symbol | Enum/constant values are a legitimate grep target |
| `grep("a\|b\|c")` across a dir to find concept files | `grep` with `path=` scope ✓ (if dir known); `semantic_search` only for whole-codebase | Semantic search adds noise when scope is already known |
| `semantic_search("concept")` when you already know the directory | `grep(pattern, path=<dir>)` | Embeddings rank by whole-codebase similarity; grep is a hard path filter |

### Iron Law 1 — state the overlap condition, not just the permission (2026-08-15) — MEASURED AND REFUTED 2026-08-18

> **Closed. Do not implement the wording below.** Measured through the subtract-and-measure
> protocol as prompt-hamsa **[[2026-11-25-a-25-il1-s-overlap-condition-the-deficit-is-real-10-10-and:A-25]]**, where it lost. An **inverted** guard test
> (`il1_does_not_carry_the_refuted_overlap_clause`, `src/prompts/mod.rs`) fails if the clause
> returns. The *diagnosis* below holds; only the *fix* did not.

| Arm (10 runs each, sonnet pinned, rule pre-registered before either arm ran) | Planned the refused bare line-range read |
|---|---|
| A — base, no clause | **10/10** — ship rule needed ≥ 3/10, so the deficit below is **confirmed** |
| B — with the candidate clause | **8/10** — ship rule needed ≤ 1/10 |

0/10 → 2/10 passing is Fisher p≈0.47: noise.

**Why it failed, which is the transferable part:** the clause is *informational*, not *directive*.
It states the gate's condition but supplies no procedure — and an agent asked for lines 40-55 cannot
know whether they overlap a symbol without checking, so the clause hands over a fact it cannot act
on. The one passing arm-B run is the tell: it called `symbol_at` to resolve exactly that unknown.
Arm A corroborates from the other side — its ten answers disagreed on the *signature* (`lines=`,
`start/end`, `start_line/end_line`, `line_range=[..]`) while agreeing completely on the *permission*.
The always-loaded text leaves an agent unsure only about parameter spelling.

**The live successor is a different intervention, not a re-reading of [[2026-11-25-a-25-il1-s-overlap-condition-the-deficit-is-real-10-10-and:A-25]].** A *directive* wording —
something shaped like "on a mid-file range, pass `force=true` or fetch the symbol by name" — supplies
a procedure rather than a fact, which is precisely what [[2026-11-25-a-25-il1-s-overlap-condition-the-deficit-is-real-10-10-and:A-25]] found lacking. It needs its own
pre-registered A-N row and its own treatment arm; the base arm is already measured at 10/10, so a
successor does not have to re-run it. Fork
`prompt-engineering/scenarios/il1-overlap-condition/` (`prompt-engineering:f2f7958`).

---

**Surface:** `src/prompts/source.md:6-8` (the `server_instructions` slice — always loaded).

**Current text:** *"Line-range read_file is right for imports/glue; force=true overrides."*

**Problem — confirmed by arm A, and still open.** A permission with its condition dropped. The
gate refuses any range overlapping any named symbol, which in a source file is nearly every line. The
on-demand `get_guide("iron-laws-detail")` is *correct* (*"Gate is overlap-based, not absolute"*) — so
this is a **compression defect**, not doc-vs-code drift: the condition lives only on the surface an
agent has to ask for, while planning happens against the one always in context.

**Candidate wording — REFUTED, retained only so a later session recognises it and does not re-add it:**

    Line-range read_file is fine for imports/glue; on source a range
    overlapping a symbol is refused - pass force=true for an exact slice.

**Constraint:** the slice is capped at 1900 **characters** (`src/prompts/README.md`), so something
else in it has to give.

**Do not pair this with relaxing the gate.** [[2026-11-25-t-18-the-guard-refuses-the-read-iron-law-1-says-is-correct:T-18]] records that the guard is healthy for the
symbol-body population; only the non-definition minority is mis-served, and the gate serves it
with code that has its own tests: the head-read exemption (`start == 1 && end <= HEAD_END_MAX`,
`src/tools/read_file.rs`) plus the extent-ordered hint.

Evidence: `docs/issues/archive/2026-08-15-il1-always-loaded-text-omits-the-overlap-condition.md`
(catalog id `b4d48dbfecc205c9`),
`docs/trackers/archive/2026-08-15-tool-usage-investigation.md` TU-2 / TU-11b, and
`docs/trackers/prompt-hamsa-audit-log.md` [[2026-11-25-a-25-il1-s-overlap-condition-the-deficit-is-real-10-10-and:A-25]] for the full pre-registration and outcome.
### Progressive-disclosure guide — document the handle addressing grammar (2026-08-15)

**Surface:** `get_guide("progressive-disclosure")` (guide topic, not the byte-capped slice).

**Shipped:** the guide states the supported `json_path` forms, `[*]` among them
(`src/prompts/guides/progressive-disclosure.md`), and the parser projects through `[*]`
(`extract_json_path`, `src/tools/file_summary/file_summary.rs`).

**Open:** have the overflow envelope's hint emit a list-shaped example when the buffered payload's
top level is an array — the payloads that overflow are usually lists, and a scalar `$.field` hint
cannot work for them.

Evidence: `docs/issues/archive/2026-08-15-jsonpath-subset-defeats-the-overflow-recovery-hint.md`, [[2026-11-25-t-17-following-the-overflow-hint-literally-into-an:T-17]].
