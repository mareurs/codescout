# Prompt surfaces — editing guide

Read this when touching `source.md` (the single source for the `server_instructions` and `onboarding_prompt` surfaces) or `builders.rs`. This file is the **canonical home** for prompt-surface rules: which surfaces exist (§ Surfaces), that no surface carries a version (§ Versioning), the writing style guide (§ Rules), and the shared-branch slice hazard (§ Verify the slice). `CLAUDE.md` carries only a one-line pointer here; [[conventions]] (`memories/core`) § Prompt Surface Consistency has the short version.

<!-- audit-doc-refs:ignore-refs `tools/list` — the MCP method name, not a path (the repo root has a tools/ directory, so the audit would read it as a missing file) -->

**Any change to tool behavior or signatures requires a prompt-surface review** — adding/renaming tools, changing parameter semantics, new error/fallback modes, or changed response shapes. Ask: "Does the LLM need to know this to use the tool correctly?" If yes, update all surfaces in the same commit. The build-time test `server::tests::prompt_surfaces_reference_only_real_tools` catches stale tool-name mentions across the four surfaces it reads — the `server_instructions` and `onboarding_prompt` slices, the `build_system_prompt_draft()` output and `.codescout/system-prompt.md` (§ Surfaces); it does **not** read `tools/list`. `prompts::tests::claude_md_contains_no_deprecated_tool_names` guards `CLAUDE.md`. `server::tests::no_prompt_surface_names_a_removed_onboarding_parameter` reads the same surfaces and `CLAUDE.md` and refuses a flag `codescout onboard` does not accept, and the removed version and refresh names. ("Distance from change": files closer to a rename get updated, distant ones accumulate stale refs — the tests are the backstop.)

## Surfaces

This list names the surfaces. The box `context-engineering/context-map` (`codescout box context-engineering/context-map`) names who reads each one, when it arrives and what feeds it, and `check` names an entry when the code that holds its text changes.

<!-- audit-doc-refs:ignore-refs `tools/list` — the MCP method name, not a path (the repo root has a tools/ directory, so the audit would read it as a missing file) -->

- `src/prompts/source.md` — the **single editable document** for the next two surfaces. `build.rs` slices it into `OUT_DIR` at compile time; `build.rs` and the crate read the markers through one parser, `src/markdown/prompt_markers.rs` (`src/prompts/source.rs` re-exports its `extract_surface`). Edit here.
  - `server_instructions` surface — injected **once at MCP session start**, not per-request. Token cost is session-scoped, not per-call — invest in clarity over brevity.
  - `onboarding_prompt` surface — one-time onboarding of one project: the agent composes the memories `development-commands` and `gotchas`, asks the user, commits the `.gitignore` change, files the memories in the box `memories/core` it makes, and runs `codescout box`. Without the user's yes, or outside a git root, it writes them to the topic store. A `.codescout/system-prompt.md` holds only rules of the user. Multi-project workspaces use the printed steps, per-project prompt files, and synthesis file built by `src/prompts/builders.rs`; synthesis files the workspace memories in `memories/core` too, and each member keeps its 3 memories in that member's topic store.
- `build_system_prompt_draft()` in `src/prompts/builders.rs` — the system-prompt draft embedded in the workspace synthesis file (`onboarding-workspace-synthesis.md`).
- `.codescout/system-prompt.md` — the committed, `onboarding`-generated system prompt for this repo, injected into every session here at project activation. It is read from disk, so it is the one surface a compile-time `include_str!` never sees. Two gates read it: `server::tests::prompt_surfaces_reference_only_real_tools` (stale tool names) and `prompts::tests::reader_docs_contain_no_retired_call_forms` (retired call forms, via the `.codescout` root).
- `.codescout/harness.md` — the root index of the box layout. Its first paragraph is printed by every bare `codescout box` (the root view, clipped at `INDEX_HEAD_BYTES`, 600 bytes), so that paragraph is a surface with a cap; the pointer line after it names the `## ` headings of the file (`index_sections`, at most `INDEX_TOC_BYTES`, 180 bytes), so an agent reads one section by name; a project with no index gets the skeleton `src/cli/boxes/skeleton/root-index.md`. The rest of the file is read only when an agent opens it; it is an index whose sections summarise the box rules and point to `docs/conventions/box-harness-reference.md`. Four gates read it: `the_first_paragraph_of_this_repositorys_harness_index_fits_the_root_view_whole` (the cap and the three teaching phrases), `the_harness_names_every_core_verb_and_the_count` (its sections `The core verbs` and `Add a verb`), `no_agent_text_names_the_lifecycle_folders` and `instruction_surfaces_share_no_unlisted_passage`. A change to box behaviour updates it in the same commit, as for any surface.
- **A server started with `--only-tool` or `--exclude-tool`** sends these surfaces cut to the tools it serves: `src/prompts/withhold.rs` drops each unit (list item, paragraph, table row, code line) of the static slice, the status lines and every trailing block of a response that names a withheld tool. The user's custom instructions stay whole. A tool named only to forbid it (`PROHIBITIONS` in that file) does not count. Write a new line so that it names only the tools it depends on.
- Compiled guide bodies are registered in `prompts::GUIDE_TOPICS` for automatic delivery and the public `scribe` guide. The `librarian-runtime.md`, `iron-laws-detail.md` and `scripting.md` files are reference documents. See the [[get-guide|public get_guide contract]].
- **`tools/list`** — every tool's `description()` + `input_schema()`, delivered **on every request of every session**. The largest surface by an order of magnitude and the only one with a per-request cost. Budgeted — see § The tool-surface budget. **Derive its numbers, don't cite them:** `cargo test --lib tool_surface_report_lengths -- --nocapture` prints the per-tool map, and `python3 scripts/probe_tool_surface.py` prints both cuts below plus the per-parameter table.

  **There are two cuts of that total. They answer different questions, and the second is the one that tells you what to trim.**

  | cut | splits the total into | answers |
  |---|---|---|
  | by **field** | schema / desc | where the bytes sit on the wire |
  | by **authorship** | **prose** / machine | how much of it a human wrote |

  **The field cut hides the largest bucket in the surface.** `desc` is *tool* descriptions only. The parameter descriptions are serialized inside `input_schema` and land in the "schema" column, so most of the surface is prose, and the schema/desc ratio is a fact about JSON nesting rather than about where the writing is. "Descriptions" names two populations — the `desc` field, and every human-written string — so read the authorship cut before deciding what to trim.

## Segments

A **segment** is a named part of a prompt file, opened by a marker line alone on its line, `<!-- @seg iron-law-full-read -->`. It runs from the line after its marker to the line before the next `@seg`, `<!-- @end -->` or `<!-- @surface … -->` marker, or to the end of the text. The marker line is not part of the segment. A box entry, a test or a later assembler addresses one segment by name.

- **Marker and name.** The trimmed line is exactly `<!-- @seg <name> -->`; trailing spaces and a CRLF ending are allowed. The name is lowercase letters and digits, words joined by `-` (`^[a-z0-9]+(-[a-z0-9]+)*$`), says what the segment holds (`iron-law-full-read`) and not where it sits, and is unique within its file. `src/prompts/source.md` holds two surfaces, and a name is unique over the whole file, because the anchor reads the whole file.
- **Full coverage.** Line 1 of each guide in `src/prompts/guides/` and of each `source.md` surface slice is a `@seg` marker, and no `@end` or `@surface` line sits inside a guide, so every byte lies in one segment. `prompts::tests::every_segmented_text_is_covered` checks the shape and `segmented_covers_the_whole_scope` checks the list: it reads the `@surface` lines of `source.md`, the `*.md` files of `src/prompts/` and of `src/prompts/guides/`, and fails for a surface, prompt file or guide that has no segments. `README.md`, tool descriptions, `.codescout/system-prompt.md` and `shape_census.txt` are outside the scope.
- **Size.** A segment is one rule, one list item that is copied or dropped as a unit, or one block that makes sense only whole (a table, a code example with its lead-in). A heading line belongs to the segment that follows it, so the marker sits on the line before the heading.
- **No marker ships.** `build.rs` assembles each segmented file, then removes the `@seg` lines from the `source.md` slices it writes and from every other file it writes to `OUT_DIR/prompts/`; `assembled!` (`src/prompts/mod.rs`) reads those files, so the code never reads a source file. Each removed line takes its line ending with it, so the shipped bytes are the text without the marker lines. `prompts::tests::no_shipped_guide_text_holds_a_seg_marker` guards every registered guide topic, the two opening bodies, the server instructions and the onboarding prompts, and `server::tests::static_doc_sources_hold_no_prompt_marker` guards each `doc://` page; both reject any HTML comment that opens with `@seg` (the `doc://` guard also a `<!-- @box -->` line), and `no_segmented_text_holds_a_seg_near_miss` rejects a mistyped marker line (`<!--@seg a -->`, `<!-- @seg a-->`) in a segmented text. A commit that adds markers adds marker lines and nothing else: `scripts/marker-only-diff.py <file>...` fails when the diff changes any other byte.
- **Anchor.** `path.md#@<segment>` anchors one segment, in a box entry (`--anchor`) and in a spec or plan (`codescout anchors <doc> --anchor`); its hash covers the segment's text, without the marker line. A name that breaks the name rule is a bad form. A heading whose text starts with `@` cannot be anchored by name: anchor the whole file. A heading or whole-file anchor hashes the raw text, so adding or renaming a marker, the next section's `@seg` line included, drifts it: re-anchor in the same commit, and prefer `path.md#@segment` for a prompt file.
- **Examples of a marker.** A line whose trimmed text is the marker is a marker, however it is indented and inside a code fence too, so an example never takes a line of its own. Write it inline in a sentence, as above, with other text on its line.
- **Editing.** `edit_file` on a heading replace refuses a new body that drops a marker line the old body held, unless `force=true`. A run of `@seg` lines directly before a heading, with no blank line between, belongs to the section that heading opens, so a section edit neither drops nor needs the next section's marker. The `read_file heading=` reader and the anchor reader read the other way: a section ends on the line before the next heading, so a marker run above that heading belongs to the previous section there.

## Where prompt text lives

A segment whose whole body is the line `<!-- @box -->` has its text in `docs/boxes/context-engineering/composition/files/<entry-key>/<segment>.md`, one file per segment, in the folder of the `fragment` entry of `context-engineering/composition` that names it (title `<segment>: …`). `build.rs` replaces the `@box` line with that file's bytes when it assembles the prompt file, so the shipped bytes are the same as when the text sat in the source.

- **Edit the text file.** Change `files/<entry-key>/<segment>.md`, not the source: the source holds only the `@box` line. A text file ends with a newline unless its segment is the last line of its file. Then run `codescout box context-engineering/composition reaffirm <entry-key> --anchor <that file>`.
- **Supersede and drop.** When you supersede a fragment, `git mv` its text file into the new entry's folder in the same commit; when you drop one, delete its segment (the `<!-- @seg … -->` and `<!-- @box -->` lines) from the source file and `git rm` its text file in the same commit. A segment name has one text file under `files/`, and the build stops naming both paths when it finds two.
- **The gate checks.** `tests/prompt_text_in_the_box.rs` and `tests/packaged_includes.rs` fail for a line of a text file that is still in a source file (the text must leave the source), a `@box` segment with no text file, a text file whose segment is not `@box`, two text files for one segment, a segment name twice in the prompt files, and a text file that `cargo package` leaves out. `build.rs` fails for a `@box` line that is not the whole body of a segment.
- **Move a segment.** `scripts/prompt-text-to-box.py <segment>...` moves the body of each named segment into its fragment's folder, replaces the body with `<!-- @box -->`, and prints the commit and `reaffirm` commands to run next. It refuses, writing nothing, a name that is in no source file or in two, has no live fragment or two, or is already `@box`. `--dry-run` prints what it would do and writes nothing.

## Rules for editing the `server_instructions` surface

1. **Cap hard rules at 5–8.** Beyond 8 behavioral constraints, compliance on all drops. Consolidate, don't accumulate.
2. **No triple-layer repetition.** A rule in Iron Laws should NOT be restated in Anti-Patterns AND Rules. Max 2 appearances: once as a law, optionally once as a closing reminder (for the 1–2 most-violated rules only).
3. **Tables > prose** for decision-matrix content. Claude scans tables faster.
4. **End of prompt = highest compliance.** Put the most-violated rule(s) in the closing `## Rules` section — that's closest to generation.
5. **Don't document every param.** Pagination (`offset`, `limit`, `detail_level`) is
   discoverable from the tool schema. Aliases are NOT in the schema at all — there is
   exactly one advertised name per concept, and a caller who sends another is repaired
   at runtime (`src/tools/core/param_alias.rs`, per ADR 2026-07-10) and told about it
   on success: a `corrections` key for JSON-output tools, a bare `⚠`-prefixed hint
   string for the two `OutputForm::Text` tools (`read_file`, `grep`), which have no
   `corrections` key to nest it in. **On the error path too** — a
   `RecoverableError` carries the advisory at the same `corrections.param_aliases`
   address for every tool regardless of `output_form()`, because `route_tool_error`
   always emits JSON and there is no compact-text render to prefix. A plain `anyhow`
   error (`isError: true`) deliberately does not carry it; the reasoning is at
   `attach_param_corrections_to_error` in `src/tools/core/types.rs`.
   Only document params that change behavior in non-obvious ways.
6. **Prompt caching matters.** Keep section order stable between releases so the static prefix benefits from automatic caching. Don't reorganize for cosmetic reasons.
7. **You are the consumer.** When writing or reviewing prompt changes, think as the agent who will read this mid-task. Ask: "Would this have helped me find the right tool chain naturally?" Test by simulating a realistic task and checking whether the prompt guided you to the right flow. Usage data (`usage.db`) is the ground truth — if a tool has near-zero calls despite being useful, the prompt isn't surfacing it.
8. **1900-CHARACTER cap on the static slice.** The `server_instructions` slice is delivered as the MCP `initialize.instructions` field, which Claude Code silently truncates at **2048 characters**, measured at a live session's own cut point inside the rendered slice. The cap is enforced by `prompts::redesign_invariants::source_md_under_cap` with `STATIC_SLICE_CHAR_BUDGET = 1900`; the remainder funds the dynamic `## Project Status` block, and `build_server_instructions` *guarantees* the total fits by trimming that block at a line boundary with an explicit note rather than letting the client cut the Iron Laws.

   **Count characters, not bytes** — this surface is dense with em-dashes and arrows, so `String::len()` over-counts it — and never raise the number past the client's measured cut (§ *Caps follow the harness*; [[2026-11-26-bl-9-server-instructions-arrives-truncated-mid-word-dropping:BL-9]]). When the test fails with no harness change behind it, do NOT raise the cap — put action-specific guidance in the tool response, or give the guide a delivery trigger (a tool's `relevant_guide_topic()`). Keep reference-only material in documentation. A pull-only topic must be public, with a reason in `prompts::PULL_ONLY_GUIDE_TOPICS`. `server::tests::every_guide_topic_is_triggered_xor_declared_pull_only` fails the build rather than letting the omission pass, so the choice is forced but not made for you. Note the budget tension before reaching for a trigger: a triggered guide's bytes land in every session that fires it (§ *Three byte budgets*). (A marker is a line whose trimmed text is exactly the marker comment, read by `src/markdown/prompt_markers.rs`. A comment that quotes the surface or end marker inside other text on one line is prose; a line that holds only the marker is a marker, so an "EDITOR NOTE" example of one is written inline with other text on its line. § Segments.)

9. **State the current situation, with no history.** Every agent-facing surface (`server_instructions`, `onboarding_prompt`, `builders.rs`, `.codescout/system-prompt.md`, the guides in `src/prompts/guides/`, tool and parameter descriptions, refusal and hint text) says what is true now, in the fewest tokens. No "was removed", "formerly", "no longer", "used to", "since <sha>", incident dates or measurements. The agent cannot act on what a tool used to do, and every history byte is paid on every turn. History is valid in bugs, memories, trackers and ADRs. This README is contributor documentation, not an agent-facing surface. Before a commit that edits a surface, grep it for those phrases.

10. **A guide is repo-neutral.** `get_guide` serves every guide to every repo that runs codescout, so a guide holds the contract of a tool or feature and nothing that exists only in this checkout: no path under `docs/conventions/`, `docs/issues/` or `src/`, no Rust field or test name, no ledger id, no procedure for an artifact kind that one repo defines (a bug file belongs to the repo's `docs/issues/_TEMPLATE.md`). Put that text in `docs/conventions/<topic>-derivations.md`, verbatim, under the guide's own heading, and leave the rule and its trap in the guide. `no_guide_names_a_path_or_field_only_this_repo_has` and `tracker_conventions_names_no_repo_specific_artifact_kind` (`src/prompts/mod.rs`) enforce this. When a new leak turns up, add its token to the first test. `docs/trackers/` and `docs/augmentations` are server defaults, not leaks.

11. **Put an instruction that must change what an agent does in the text it has before its first step.** The best place to listen is the system prompt: `.codescout/system-prompt.md` (onboarding generates it, the server injects it into the main agent's instructions) or the project's `CLAUDE.md`. A hook payload that the agent reads before its first step (SessionStart, SubagentStart, a text sent with the first prompt) is such a place too, for an instruction that depends on state: name the step the session will really take, the command, and what the found thing decides (measured in claude-plugins, memory `where-agents-listen`). A request in tool output, which the agent meets after it has started the job, is read and not acted on. Tool output, a deny message and a hint after a call carry facts and refusals. Measured on 2026-11-24: ten open bugs to triage with real work left, a one-line pointer to the `scribe` guide, six runs per arm. No pointer: 0 of 6 forked. The line in the output of the first `codescout box` call: 0 of 6. The same line in `CLAUDE.md`: 6 of 6. In `.codescout/system-prompt.md`: 6 of 6. Every forking run read the guide and followed it. Advice in a deny message that a repeated call passes (16 runs, small jobs) changed nothing, while a refusal that blocked the call forced the fork (8 of 8). The evidence is in `docs/superpowers/specs/2026-11-24-scribe-fork-design.md`, sections "unprompted use", "the pointer in the box card" and "the pointer in the project system prompt". A pointer in a guide does not help: in the 13 runs without a pointer (arms n and c) no agent called `get_guide` for any topic. A line in the `server_instructions` slice was tried once with small jobs and the old threshold (0 of 6) and not with the count threshold; its budget is the 1900-character cap of rule 8. The workspace onboarding synthesis prompt (`build_synthesis_prompt` in `src/prompts/builders.rs`, pinned by `onboarding_prompts_have_the_system_prompt_carry_the_scribe_pointer`) writes the `scribe` pointer into a new workspace's `.codescout/system-prompt.md`. The single-project prompt writes no system prompt: the `server_instructions` slice carries the pointer.

## Caps follow the harness — when one may rise

<!-- audit-doc-refs:ignore-refs `tools/list` — the MCP method name, not a path (the repo root has a tools/ directory, so the audit would read it as a missing file) -->

**No prompt cap in this repo is a hard cap.** Each one is calibrated to what a harness needs or tolerates, and when that changes, the cap follows. Operator ruling. This section is the one home of that rule; every "do not raise" elsewhere means *do not raise it to make a red pass* and points here.

| cap | calibrated to |
|---|---|
| `STATIC_SLICE_CHAR_BUDGET` (`src/prompts/mod.rs`) | Claude Code's 2048-character cut of `initialize.instructions` (rule 8) |
| `TOOL_SURFACE_CHAR_BUDGET` (`src/server.rs`) | the per-request cache-read cost of `tools/list` |
| `CEILING` (`src/server.rs`) | the bytes a p50 session receives after its primary calls |
| `MAX_DECLARED_SECTION_BYTES` (`src/prompts/guide_index.rs`) | the size of one auto-injected guide section |
| `CLAUDE_MD_BYTE_BUDGET` (`src/prompts/mod.rs`) | the resident context every session pays on every turn |

**A cap may rise when both conditions hold:**

1. **A harness reason exists, and the commit names it.** Examples: the client's cut point moved, re-measured at a live session's own cut; a rule must stay resident because no trigger reaches the act it governs (`operator-rules` [[operator-rules:OP-3]] is that case); a harness reads the surface with a different limit.
2. **The commit that raises it records the old value, the new value, and the measurement behind the new value.** Without that record, a raise cannot be told apart from the ratchet the cap exists to stop (`prompt-surface-compaction-session-log:F-12`).

**Still forbidden: raising a cap only to make a red test pass.** Content pressure alone is not a harness reason. With no harness change behind it, answer a red one of three ways: move text out, make the edit net-neutral, or move content into a triggered `get_guide` topic (rule 8). A raised cap also stays below any external limit it protects, so the static slice never passes the client's measured cut.

After a raise, the ratchet resumes from the new value: lower the cap whenever a trim frees room.

## The tool-surface budget

<!-- audit-doc-refs:ignore-refs `tools/list` — the MCP method name, not a path (the repo root has a tools/ directory, so the audit would read it as a missing file) -->

`tools/list` is the one prompt surface with a **per-request** cost. Nearly every input read is a cache hit, so this block is re-read at cache-read rates on every request for the life of a session.

**Budget: `TOOL_SURFACE_CHAR_BUDGET` in `src/server.rs`**, enforced by `server::tests::tool_surface_under_budget`, with `tool_surface_report_lengths` as the per-tool map (`cargo test --lib tool_surface_report_lengths -- --nocapture`). Same instruction as rule 8 above: **do not raise it to pass a red — find the bytes.** A raise needs a harness reason (§ *Caps follow the harness*). Ratchet it *down* whenever a trim frees room.

Two things about it are load-bearing.

- **The budget is on the payload, not the item.** Descriptions are capped per tool (`Tool::description_cap`), but **a per-item cap does not bound a sum**: growth moves sideways into `input_schema()`, and N items may each sit at their own limit. Do not answer a breach by adding a per-tool schema cap; per-item caps are what let the sum grow.
- **Measure what `list_tools` builds.** `advertised_surface()` counts what `CodeScoutServer::advertised_mcp_tools` returns, the function `list_tools` delegates to, so the availability filter, the schema subtraction and the `inject_workspace_param()` injection, all of which happen *after* `input_schema()` returns, are in the count — the injection adds one identical `json!()` literal to every pinnable tool (`pinnable()` in `src/server.rs` is a name-based exclusion list, never overridden per tool). Summing raw `input_schema()` would measure a string nobody receives, which is the defect `production_render_fits_the_client_channel` exists to prevent on the sibling surface. Keep the helper calling `advertised_mcp_tools`, never a re-derivation of its steps, or the gate is decorative.

**Moving prose from a schema into a `get_guide` topic is not a saving by default.** Both land in the same cached prefix. A guide fired at turn K costs `X × (N−K) × cache_read + X × cache_write`, against the schema's `X × N × cache_read` — break-even at **K ≈ 12.5 turns**, and a `librarian` section auto-injects on the first `doc` or `librarian` call whose action it serves. It wins only for sessions that never trigger the guide at all.

Full derivation, the rejected alternatives, and the open routing experiment: `docs/superpowers/specs/2026-08-18-tool-surface-budget-design.md`.
## Three byte budgets, and two of the margins are invisible until you exceed them

<!-- audit-doc-refs:ignore-refs `tools/list` — the MCP method name, not a path (the repo root has a tools/ directory, so the audit would read it as a missing file) -->

Three byte budgets govern these surfaces; § *The tool-surface budget* above documents one. All
three are held near the measured total by the same *ratchet down; raise only for a harness reason* policy (§ *Caps follow the harness*), so the
slack is small and **you cannot see two of the three before you spend them** — which is the
operative reason to budget a net-neutral edit, not a claim that the margin is zero.

| what it bounds | constant | test | readable at rest? |
|---|---|---|---|
| one `serves:`-declaring guide section | `MAX_DECLARED_SECTION_BYTES`, `src/prompts/guide_index.rs` | `declared_sections_are_within_the_size_cap` | **no** |
| everything a p50 session receives after the primary call | `CEILING`, `src/server.rs` | `a_p50_session_stays_under_the_committed_emission_byte_ceiling` | **no** |
| the advertised `tools/list` payload | `TOOL_SURFACE_CHAR_BUDGET`, `src/server.rs` | `tool_surface_under_budget` | yes — `tool_surface_report_lengths` |

**Only the tool surface has an at-rest reader.** `cargo test --lib tool_surface_report_lengths --
--nocapture` prints a per-tool map and a `budget N, headroom M` line whether or not anything is
over. The other two print **nothing on success**: their totals appear only inside the panic
message, so the single way to learn those margins is to exceed them. That asymmetry is the same
shape as the rest of this section — a bound published only to whoever already tripped it.

**Derive it; never cite a margin from this file.** A figure written here goes stale with the next edit to the surface.

**The remedy is a net-neutral edit, and the sanctioned raise is the trap.**
`tool_surface_under_budget`'s message says raising the budget IS allowed when the bytes are
owed — true, and not a judgement it can make for you. Fit a new name into a shorter replacement
phrase, or swap an equal-length sentence; a name that fits for free is not owed a budget
increase.

**Two ways to mis-read a gate figure.**

- **A gate figure can be inflated by a CONCURRENT WRITE.** The guide `.md` that
  `declared_sections_are_within_the_size_cap` measures is read at runtime, and
  `tool_surface_under_budget` reads descriptions compiled from `src` files, so a peer writing
  mid-gate inflates the figure and a re-run passes with nothing fixed. **A red here is a claim
  about one instant on one tree** — re-derive at rest before acting on the number, and prefer
  the at-rest reader above where one exists.
- **And a single sample of a tree you are editing cannot support a causal story.** A net byte
  delta can hide an addition minus an already-applied trim. Settle it with a **two-state
  measurement**: revert the file to `HEAD`'s bytes, re-run, observe the baseline pass.

## The prompt surface moves with the behaviour

When a fix, feature or behaviour change lands, update every text an agent reads to learn the behaviour in the same change:

- CLI help cards (`codescout box help`, `codescout box help <verb>`);
- MCP tool descriptions and schemas;
- `get_guide` topics, skill and template text, onboarding and system-prompt text;
- error and hint messages.

Verify by running the built binary's help and comparing it with the new behaviour, not by reading the diff. A change that works but is not in the help is not shipped: an agent that reads only the help concludes the behaviour does not exist.

## Versioning — nothing to bump

No surface carries a version and none is stored per project. The `onboarding_prompt` slice is returned by each `onboarding` call as it stands in the running binary, and `server_instructions` is built at every MCP session start. A project's `.codescout/project.toml` may still hold an `onboarding_version` key from an earlier release; it is not read and the file loads. The `onboarding` memory only marks a project as onboarded.

What applies instead: when a change to the `onboarding_prompt` slice, `build_system_prompt_draft()` or the workspace prompt changes what an agent is told, update the surfaces that name it in the same change, and regenerate the fixtures (`UPDATE_PROMPT_SNAPSHOTS=1 cargo test --lib prompt_surfaces`).

**`/mcp` reconnect does NOT refresh `server_instructions` in the same conversation.** MCP delivers `instructions` once, in the `initialize` response; the host composes it into the system prompt at conversation start, and a mid-conversation `/mcp` reconnect re-runs `initialize` against the new binary for tool schemas and behavior only — the system prompt already built for this conversation is not rebuilt from it. Tool schemas refresh on each reconnect; the `instructions` text stays byte-identical to what the conversation's *first* connection served.

Practical consequence: **never claim a `server_instructions`/`onboarding_prompt` edit is live from inside the session that authored it — that session is structurally the one observer that cannot see it.** Two ways to verify instead:

- Tool code and schemas: `./scripts/rb.sh` in the same session (without a launcher, then `/mcp`), then re-probe.
- Prompt surfaces: check the fixture (`grep -c '<the new text>' tests/fixtures/prompt_surfaces/server_instructions.md` + `cargo test --lib prompt_surfaces`) — the authoritative check, and the one CI runs. To eyeball the live-injected text itself, start a genuinely **new** conversation against the rebuilt binary.

| Surface | How delivered |
|---|---|
| `server_instructions` slice of `source.md` | Loaded fresh at every MCP session start — live for the next NEW conversation's first connect (not a same-conversation `/mcp` reconnect, see the note above) |
| `onboarding_prompt` slice of `source.md` | Returned in the response of each `onboarding` call for one project |
| `build_system_prompt_draft()` in `builders.rs` | Embedded in the workspace synthesis file (`onboarding-workspace-synthesis.md`) |

## Verify the slice before committing (shared-branch hazard)

The `server_instructions` slice is under a hard **1900-character cap** (rule 8, enforced by `prompts::redesign_invariants::source_md_under_cap`), sitting below the measured 2048-char client limit. Two ways it bites:

- **Run `cargo test --lib prompt` before any prompt-surface edit is ready to commit.** If `source_md_under_cap` fails, do NOT raise the cap to pass it (a raise needs a harness reason, § *Caps follow the harness*) or bless the snapshot to match — move the content to the relevant tool response or wire it to an automatic trigger, per rule 8. Moving content into an untriggered guide deletes it from the agent's view while looking like filing.
- **On a shared branch, re-measure the slice on *current* HEAD.** A concurrent commit can grow the slice under you. `git log --oneline -1` first, then re-check the byte count before trusting any earlier measurement or running `UPDATE_PROMPT_SNAPSHOTS=1` — otherwise you bless the over-cap state into the fixture and ship a truncated slice.

## Measure before shipping — the subtract-and-measure protocol

Editing style/caps is covered above; whether a prompt-surface **change ships at all** is governed by the subtract-and-measure protocol (P-1..P-8) in `docs/research/2026-11-25-prompt-hamsa-protocol.md`; each audit is an entry of the box `prompt-hamsa`. Short form: name a locally-observed failure first; pre-register the audit entry with a numeric ship/no-ship rule; run the **base arm first** (no change) — at ceiling, don't ship; deletions instead prove the cut regresses nothing; mechanical trace checks over judges; mutation-test the checker; pin the generator model. Harness: `prompt-tdd` in `../prompt-engineering/` (template: `scenarios/fable-tidying/`).
## Research

Evidence behind these rules:

- `docs/research/2026-03-21-claude-prompt-engineering.md`
- `docs/research/2026-03-21-superpowers-prompt-patterns.md`
