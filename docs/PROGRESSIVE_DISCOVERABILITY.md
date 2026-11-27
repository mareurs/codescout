# Progressive Discoverability — Design Guidance

**Status:** Living document. Updated as patterns are discovered or LLM behavior changes.
**Audience:** Anyone adding or modifying tools in codescout.
**Last updated:** 2026-02-28

---

## What This Document Is

This is the canonical reference for how tools in codescout should handle output sizing,
overflow, and agent guidance. Every tool that returns variable-length data must follow these
patterns. The goal: **an LLM should never receive a tool response that leaves it stuck** — every
response must either contain the answer or teach the LLM exactly how to get it.

This is not about truncation or error handling. It's about **making the tool output itself a
navigation aid** when the full result doesn't fit.

---

## Core Principle

> **Tools should never silently discard data. When a result set is too large, return a useful
> subset, tell the agent what exists beyond that subset, and show exactly how to get it.**

This has three layers, each building on the previous:

### Layer 1: Progressive Disclosure (implemented)

Two output modes control detail level:

| Mode | Default? | Behavior |
|------|----------|----------|
| **Exploring** | Yes | Compact representation, capped at N items. No bodies, minimal fields. |
| **Focused** | `detail_level: "full"` | Full detail, paginated via `offset`/`limit`. Bodies included. |

Enforced via `OutputGuard` (`src/tools/output.rs`). This is a project-wide pattern — tools call
`guard.cap_items()` or `guard.cap_files()`, not custom truncation logic.

**Pattern:** Always default to exploring. Focused mode is opt-in after the agent knows what it wants.

### Layer 2: Progressive Discoverability (this document)

When exploring mode triggers an overflow, the response doesn't just say "there's more" — it tells
the agent **where** the remaining results are and **how** to get them:

```json
{
  "symbols": [...50 items...],
  "total": 401,
  "overflow": {
    "shown": 50,
    "total": 401,
    "hint": "Showing 50 of 401. To narrow down:\n• paginate: add offset=50, limit=50\n• filter by file: add path=\"src/components/WeeklyGrid.tsx\"\n• filter by kind: add kind=\"function\"",
    "by_file": [
      {"file": "src/components/WeeklyGrid.tsx", "count": 42},
      {"file": "src/screens/HomeScreen.tsx", "count": 12}
    ]
  }
}
```

### Layer 3: Tool Selection Guidance (server instructions)

The `server_instructions.md` prompt teaches the LLM which tool to reach for based on what it
knows. This is the outermost layer — it guides *before* the tool is called, while Layers 1–2
guide *after*.

---

## Patterns

### Pattern 1: Overflow Must Be Actionable

**Every overflow hint must be a concrete, copy-paste-ready tool call example.**

Bad:
```
"hint": "Restrict with a file path or glob pattern"
```

Good:
```
"hint": "Showing 50 of 401. To narrow down:\n• paginate: add offset=50, limit=50\n• filter by file: add path=\"src/components/WeeklyGrid.tsx\"\n• filter by kind: add kind=\"function\""
```

**Why:** Claude Code processes tool output as text. A vague hint requires the LLM to infer
parameter names and valid values from memory. A concrete hint can be acted on immediately. In
testing, vague hints cause the agent to either repeat the same broad query or give up. Concrete
hints produce successful follow-up calls on the first try.

**Rule:** The hint must contain at least one parameter name with a real value from the current
result set.

### Pattern 2: Show Distribution Before Content

When results span multiple files, include a file distribution map so the agent can pick the right
file without reading all results.

```json
"by_file": [
  {"file": "src/components/WeeklyGrid.tsx", "count": 42},
  {"file": "src/screens/HomeScreen.tsx", "count": 12},
  {"file": "src/utils/grid.ts", "count": 1}
]
```

**Implementation rules:**
- **Array format**, sorted by count descending. Arrays preserve order; JSON objects don't.
- **Cap at 15 entries.** Include `by_file_overflow: N` when files are omitted.
- **Only for multi-file contexts.** Single-file tools should not include `by_file`.
- **Built from the full result set** before truncation. The agent needs to see where ALL results
  live, not just the ones that fit.
- **Internal type:** `Vec<(String, usize)>`. No `IndexMap` dependency — serialize manually in
  `overflow_json`.

### Pattern 3: Filters Reduce Before Caps Truncate

Offer filtering parameters (like `kind`) that reduce the result set at the source, before the
exploring cap truncates it. This is more efficient than pagination for the common case where the
agent wants a specific type of result.

```
symbols(name="Grid", kind="class")  →  3 results  (no overflow)
symbols(name="Grid")                →  401 results (overflow, most are variables)
```

**The kind filter must:**
- Apply inside the recursive traversal (e.g., `collect_matching`), not after.
- Skip non-matching symbols but still recurse into their children (a class may not match
  `kind="function"`, but its methods will).
- Apply in BOTH modes. `symbols` used to discard `kind` whenever the exact name-path mode was
  active, on the reasoning that a name-path already pins the symbol; that made a mode flip a
  SILENT filter drop. Redundant is not the same as wrong — apply it and there is no special case.

### Pattern 4: Caps Should Be Tight in Exploring Mode

The exploring cap should be the **smallest number that lets the agent decide whether to narrow or
paginate.** Larger caps waste tokens on results the agent won't read.

| Tool | Exploring Cap | Rationale |
|------|---------------|-----------|
| `symbols` (pattern search) | 50 results | Agent scans names + files to pick the right one |
| `symbols` (multi-file overview) | 50 files | Agent scans file list to pick where to drill |
| `symbols` (single-file overview) | 100 top-level symbols | Agent scans structure to find target |
| `search_pattern` | 200 lines | Regex matches need more context to evaluate |
| `semantic_search` | 10 chunks | Ranked results; top 10 is almost always sufficient |
| `tree` | 200 entries | Directory listings are compact |

**Why 50 for `symbols` pattern search, not 200?** The original 200 cap was set before `by_file` existed.
With `by_file`, the agent gets a complete file distribution even when only 50 symbols are returned.
The 50 shown results are for the agent to verify it's searching for the right thing; `by_file`
tells it where to look next. 200 results were never read — they were skimmed at best.

### Pattern 5: Errors Are Hints Too

`RecoverableError` (non-fatal, `isError: false`) should always include a corrective hint. This is
the same principle as overflow hints — don't just say what went wrong, say what to do instead.

Bad:
```json
{"error": "path not found"}
```

Good:
```json
{"error": "path not found: src/compnents", "hint": "Did you mean src/components? Use tree('.') to see available directories."}
```

This pattern is already established in the codebase (`RecoverableError::with_hint`). Extend it to
every recoverable failure. Which constructor to use, and when to return `anyhow::bail!` instead,
is in `docs/conventions/error-handling-derivations.md`; `get_guide("error-handling")` is the
caller's side of the same contract.

### Pattern 5a: Severity-Tagged Guidance — `hint` / `warning` / `must_follow`

Tool responses carry guidance under one of three field names. The field name
itself is the prompt: agents scanning JSON react to the key, not to prose
severity markers buried inside a generic `hint` string.

| Field | Severity | When to use |
|---|---|---|
| `hint` | take-it-or-leave-it | Optional narrowing ("you could use `json_path` to extract one field"). Agent can ignore without consequence. |
| `warning` | off-golden-path | Result is suboptimal but valid. Reconsider before proceeding ("returned 50 of 401 — narrow before paginating"). |
| `must_follow` | binding, iron-law-grade | Violating produces wrong results or wastes significant context. Cite the specific rule ("IRON LAW #6: use `@file_abc` for subsequent reads — NOT the original path"). |

The three fields are mutually exclusive — at most one appears on any response.

**When to pick `must_follow`:**

- Violating the guidance produces **wrong results** (not just suboptimal).
- The rule is already in the Iron Laws — cite it by number.
- The agent has been observed to silently drift past the `hint` register.

`must_follow` is rare by construction. If every tool response carries one, the
register loses its weight. Aim for <10% of recoverable-error responses.

**Rust API:** `RecoverableError::with_must_follow(message, text)`. Attach
structured context with `.with_extra("file_id", json!(...))`; extras are
spliced into the response body at the top level.

---

### Pattern 6: Never Exceed MCP Output Limits

Claude Code warns at 10,000 tokens and hard-caps at 25,000 tokens (configurable via
`MAX_MCP_OUTPUT_TOKENS`). A tool that regularly exceeds this is broken, even if the data is valid.

**Defenses in depth:**
1. **Exploring mode caps** (Pattern 4) — first line of defense.
2. **BODY_CAP** — `symbols` with `include_body=true` strips bodies after the first 5 results.
3. **Single-file cap** — `symbols` overview on a single file caps at 100 top-level symbols.
4. **Pagination** — focused mode (`detail_level: "full"`) returns pages of `limit` items.

If a tool can produce unbounded output, it **must** use `OutputGuard`. No exceptions.

---

### Pattern 7: A Vocabulary Field Carries Its Own Domain

A response field whose value comes from a fixed set is a **vocabulary**, and an agent cannot
query what it cannot enumerate. Two obligations follow; the second is the one that gets
skipped.

**1. Give it a type, not a string.** `audit_doc_refs`' `severity_reason` was a bare
`&'static str` set from thirteen literals scattered across two files, while `Verdict` and
`Severity` beside it were serde enums. The measured cost, twice in one session: a filter
written against a guessed `"ok"` printed **resolved** refs as problems, and a `med` cap was
attributed to `issues_drop` when `inferred_path` was doing the work.

Make it an enum with `rename_all = "snake_case"` so the wire format is unchanged, and give it
`as_str()` and `explain()` as **exhaustive matches** — then adding a variant without
describing it is a compile error. A `const ALL` array cannot give you that; the exhaustive
match is what keeps `ALL` honest.

The same argument retires `format!("{:?}", x)` as a serialization mechanism. `Debug` carries no
stability promise, so a variant rename silently changes the API and a consumer's filter
quietly matches nothing. `link_scan`'s `kind` was rendered that way; `CitationKind::as_str()`
now spells the values explicitly, with a test asserting they equal what `Debug` emitted, which
makes the swap provably behaviour-preserving.

**2. Explain it in the payload, scoped to the run.** A reason *name* says which branch fired;
it does not say whether the finding is the reader's problem. `audit_doc_refs` now returns a
legend for the reasons **present in the shown findings**:

```json
"severity_legend": {
  "historical_drop": "the citing document is a dated record (plans, research, reviews)",
  "basename_ambiguous": "the basename matches several files — ambiguous, not broken; name the path"
}
```

Four entries on a real run, not the thirteen in the enum. **That scoping is the pattern, not a
detail** — a legend listing every variant is documentation the reader must filter, and it
passes any naive "is there a legend?" test. The assertion that catches it checks that a reason
the fixture did *not* produce is **absent**.

**One shape per family, built in one place.** `link_scan` called the cited text `token` in
`ambiguous[]` and `raw` in `dangling[]` and `cross_repo[]` — the identical value, three
adjacent `json!` literals, no shared owner, and no tests on the module. A grep for one name
across a whole report answers half and looks successful. The fix was a constructor rather than
a rename, because a rename leaves the literals free to diverge again.

**The test:** can an agent enumerate the field's possible values, and tell what each one
means, **from one response**, without reading the producer? If not, the field is a private
implementation detail wearing an API's clothes. Sibling of Anti-Pattern 5 — there the tool
asserted a convention it never read; here it names a value it never defines.

See `SeverityReason` in `src/librarian/tools/audit_doc_refs/mod.rs`, `finding` in
`src/librarian/tools/link_scan/mod.rs`, and `R-104` in
`docs/trackers/reconnaissance-patterns.md` for the reader's side of the same coin.

---

### Pattern 8: Over the Inline Budget, Return a Summary and a Handle

When a result passes the inline budget, return a short summary and a **handle** to the full
result. The agent reads the handle with what it already uses on an output stream. It does not
learn a new reader.

- **Budget:** a result over 2,500 tokens (about 10 KB; `MAX_INLINE_TOKENS`) is stored server-side.
  The response carries a summary of about 2 KB (`COMPACT_SUMMARY_MAX_BYTES`) and the handle.
- **Handle kinds:** `@cmd_*` (a `run_command` output), `@tool_*` (another tool's result), `@file_*`
  (a file read) and `@bg_*` (a background job).
- **Reading it:** `grep PATTERN @cmd_abc`, `head`, `tail`, `sed -n` or `jq` on a `@cmd_*`.
  `read_file("@tool_xyz", json_path=…)` or `start_line`/`end_line` on a `@tool_*` or `@file_*`.
  The agent asks for the slice it needs and pays for that slice only.

**Rules:**

1. **The summary gives the shape, not a cut of the content:** counts, the distribution (Pattern 2)
   and the first lines. It never drops data silently (Core Principle).
2. **The hint is a call the agent can copy** (Pattern 1): it names the handle, for example
   `grep ERROR @cmd_abc`.
3. **One result keeps one handle.** A tool that already stored its output and named it
   (`output_id`) is not buffered a second time under `@tool_*`. See
   [`docs/boxes/knowledge/adr/2026-11-23-a-result-keeps-the-one-handle-its-tool-gave-it-an-oversized.md`](boxes/knowledge/adr/2026-11-23-a-result-keeps-the-one-handle-its-tool-gave-it-an-oversized.md).
4. **Do not add a reader per tool.** Agents know `grep`, `head` and `tail`. A new reading verb is a
   second way to do one job (IRON LAW 1 in `CLAUDE.md`: one method per job).

**Where no handle can exist,** the pointer is a command that prints the rest. A hook payload is the
case: Claude Code cuts a hook payload of about 10 KB or more to a 2 KB preview, and a hook cannot
create a buffer. The SessionStart hot view stops at 6,000 bytes. It names each view it left out and
says `codescout box <name>` reads it (`claude-plugins:20f96f5`, patch-id
`b8fa6fc4ad3bd363308d7d8a82b922e0c264be41`). The summary must also come first, so that it falls
inside the preview.

**Cost:** one more call when the summary does not answer. That is Iron Law 5 (few turns) paid for
Iron Law 4 (token economy). The call is cheap, because the agent names the slice it wants.

---

## Anti-Patterns

### Anti-Pattern 1: Early Exit Without Metadata

Stopping result collection early (e.g., `break` after N matches) prevents computing accurate
`total` and `by_file`. The `total` becomes a lower bound ("at least N+1"), which misleads the
agent about result set size.

**Exception:** The workspace/symbol LSP request is naturally bounded by the LSP server. No early
exit needed.

**If early exit is truly needed for performance:** At minimum, continue a lightweight counting
pass (file + kind only, no body extraction) to get accurate `total` and `by_file`.

### Anti-Pattern 2: Per-Tool Overflow Logic

Don't write custom overflow handling in each tool. Use `OutputGuard::cap_items()` and
`OutputGuard::cap_files()`. They handle both exploring and focused modes, produce consistent
`OverflowInfo`, and ensure all tools overflow the same way.

**Exception:** Single-file caps (like `symbols` overview) where the overflow hint is file-specific
and can't be generated by the generic `cap_items`. Even then, construct a proper `OverflowInfo`
and use `OutputGuard::overflow_json()` for serialization.

### Anti-Pattern 3: Returning the Same Hint for Every Tool

Each tool should construct hints relevant to **its own parameters**. `symbols` pattern hints mention
`kind` and `path`; `symbols` overview hints mention `depth` and `symbols(name=...)`;
`semantic_search` hints mention `path` filtering. Generic hints like "narrow your search" are
useless.

### Anti-Pattern 4: Pagination as the Only Narrowing Strategy

Pagination (`offset`/`limit`) is the least efficient narrowing strategy — the agent reads N items,
decides none are right, reads N more, repeat. Always offer domain-specific filters first:

1. **Filter** (`path`, `kind`, `query` refinement) — eliminates irrelevant results
2. **Scope** (`by_file` → pick a file) — narrows to the right location
3. **Pagination** (`offset`/`limit`) — last resort for scanning large result sets

The overflow hint should present these in this order.

---

### Anti-Pattern 5: Asserting a Convention the Tool Never Read

A hint that states a project convention is making a **claim**, and the tool is on the hook
for it. If the convention is derivable from data the tool already has, derive it. If it is
not derivable, say the value is a default — do not present a guess in the same voice as an
observation.

`append_entry`'s reservation hint said, for every ledger:

> Add the section, and make the heading exactly `## <id> — <title>`

The U-N ledger keeps its entries at `###`, as do its 36 existing entries, its own
augmentation prompt, and `docs/TAXONOMY.md`. An agent that followed the hint wrote a
heading matching nothing around it. The level was sitting in the body the allocator
already parses to compute `body_max` — one scan away, never taken.

The fix has two halves, and the second is the one that gets skipped:

```rust
let (heading, level_note) = match outcome.heading_level {
    Some(n) => ("#".repeat(n), " That is the level this ledger's existing entries use."),
    None    => ("##".to_string(), " That level is a DEFAULT — this ledger heads no entry yet…"),
};
```

Deriving it when possible is obvious. **Announcing the fallback as a fallback** is what
keeps the tool honest in the case where it genuinely cannot know — and that case is
indistinguishable from the derived one unless the hint says so.

The general test: read the hint as a sentence and ask *what would have to be true for this
to be wrong?* If the answer is "the project uses a different convention" and the tool never
looked, the hint is a guess wearing an instruction's clothes. Same family as Anti-Pattern 3
— a hint that does not depend on the actual result is not guidance, it is decoration.

See `U-40` in `docs/trackers/codescout-usage-frictions.md`, and
`body_entry_heading_level` in `src/librarian/catalog/augmentation.rs`.

---
## How Claude Code Processes Tool Output

Understanding the consumer is essential for designing good tool output. Key behaviors:

1. **Top-down reading.** Claude reads tool output sequentially. The first items in an array and
   the first keys in an object get the most attention. Put the most relevant data first.

2. **Token budget pressure.** Each tool call's output consumes context window. Claude Code warns
   at 10K tokens. Large outputs compress the conversation history, losing earlier context. Compact
   defaults aren't just nice — they're critical for multi-step workflows.

3. **Parallel tool calls.** Claude Code often calls multiple tools in parallel. If one returns
   `isError: true`, all sibling calls are aborted. This is why `RecoverableError` (which sets
   `isError: false`) is preferred for expected failures — it lets sibling calls complete.

4. **Hint-following behavior.** When overflow includes a concrete `hint`, Claude reliably uses
   the exact parameters suggested. When the hint is vague, Claude either guesses parameters
   (often wrong) or abandons the approach. Concrete hints have dramatically better follow-through.

5. **`by_file` as decision aid.** When the LLM sees a file distribution, it can match file paths
   against its understanding of the project (from prior `tree` calls or its conversation
   context) to pick the right file. This is faster and more reliable than scanning 50 result
   items.

---

## Human-Facing Output

The `format_for_user()` method produces output shown to the human watching Claude work in
the Claude Code terminal. This is separate from the JSON returned to the LLM.

**The rule:** If a tool fetches data, its `format_for_user()` must show at least a compact
preview of that data — not just a count.

**Why:** Counts are metadata. The human cannot tell from `"7 topics"` whether Claude found
the right topic, or from `"12 refs"` where those references are. Showing data lets the
human verify Claude is on the right track without inspecting the LLM's full conversation
context.

**What "compact preview" means:**
- Collections (topics, libraries, references): first 5–8 items, then `… +N more`
- Memory content: full content (it's already fetched; hiding it helps nobody)
- Stats tables: cap at 10 rows, sort by most-relevant metric descending
- Author breakdowns: cap at 5 entries sorted by line count descending

**Anti-pattern:** Count-only output when data is available.
```
Bad: `"7 topics"` — count with no names
Bad: `"12 refs"` — count with no locations
Good: `"7 topics\n  architecture\n  conventions\n  …"`
```

---

## Checklist for New Tools

When adding a tool that returns variable-length data:

- [ ] Use `OutputGuard::from_input(&input)` to parse `detail_level`, `offset`, `limit`
- [ ] Call `guard.cap_items()` or `guard.cap_files()` before returning
- [ ] Construct an overflow hint with concrete parameter examples using values from the actual results
- [ ] If the tool searches across files, compute `by_file` from the full result set before capping
- [ ] If the tool has domain-specific filters, mention them in the overflow hint
- [ ] Test: result under cap → no overflow block
- [ ] Test: result over cap → overflow has correct `shown`, `total`, actionable `hint`
- [ ] Test: the tool never exceeds ~25K tokens of output in any realistic scenario
- [ ] Over the inline budget (2,500 tokens), does the response give a summary and a handle that
      `grep`, `head`, `tail` or `read_file` can read? Where no handle can exist (a hook), does
      it name a command that prints the rest? (Pattern 8)
- [ ] Add the overflow→refine pattern to `server_instructions.md` if this is a new tool category
- [ ] If the tool fetches data, does `format_for_user()` preview that data (not just count it)?
- [ ] Is the preview capped (5–8 items) to avoid verbosity?
- [ ] Is there a `… +N more` trailer when items are omitted?
- [ ] Does any hint state a project convention (a heading shape, a path layout, a naming
      rule)? If so: is it **derived** from the artifact, and when it cannot be derived,
      does the hint say the value is a default? (Anti-Pattern 5)
- [ ] **Can the tool return a negative result** — `0 matches`, an empty list, `not found`?
      If so, can it name **the scope it examined** when that zero is suspicious, and does
      it stay **silent** when the zero is trustworthy? Both halves are required, and a
      warning it cannot prove is worse than none. See
      [`docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`](boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md)
      for the three established mechanisms (pre-flight predicate / audit counter / scope
      carried on an existing error) — this document owns output *sizing*, that ADR owns
      output *truthfulness*.

---

## File References

| File | Role |
|------|------|
| `src/tools/output.rs` | `OutputGuard`, `OverflowInfo`, `cap_items`, `cap_files`, `overflow_json` |
| `src/symbol/query.rs` | `collect_matching`, `matches_kind_filter` |
| `src/tools/symbol/symbols.rs` | `build_by_file` |
| `src/prompts/source.md` | LLM-facing tool guidance (sent at connection time); sliced into the `server_instructions` and `onboarding_prompt` surfaces |
| `docs/superpowers/plans/2026-02-28-progressive-discoverability-design.md` | Extended design for symbol tools |
| `docs/superpowers/plans/2026-02-28-progressive-discoverability-impl.md` | Implementation plan |

The original two-mode design doc (`2026-02-25-progressive-disclosure-design.md`) was
deleted in `f3647929`, not moved — there is no successor to point at. The two plans above
carry the design that survived.

---

## Changelog

- **2026-02-28:** Initial version. Codified from progressive discoverability design review.
  Covers overflow hints, `by_file`, kind filters, cap rationale, and Claude Code behavior model.
- **2026-11-27:** Pattern 8: over the inline budget, a summary and a handle.
