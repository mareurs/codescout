---
kind: entry
status: accepted
title: A tool repairs an input with one correct reading, runs it, and notes the correction
anchors:
- src/tools/core/types.rs#Tool/call_content sha256:638921e3d7d5d4dbe7669f61ea59622e7fd26b01aebec25aba219da7bad023f2
- src/tools/core/param_alias.rs sha256:b4ce42f4e72056bc4e933daa20b135a2e21e5689324874d7d61d86d4d35d674e
- src/librarian/filter.rs#repair_inverted_leaves sha256:de33f532d587d9198249e8af826c7f9b42033f2e2174ef6e3e592e0ae823cddf
- src/fs/mod.rs#PATH_PARAM_ALIASES sha256:f1824372524cbc2d1e344c842435f6a37048a28a000de69cf825be1dd5b81a78
confidence: high
created: 2026-11-23
entry_kind: decision
log:
- '2026-11-23 accepted created codescout:85b4e250-2773-4d70-a678-6ed309250f04'
- '2026-11-23 accepted confirmed codescout:85b4e250-2773-4d70-a678-6ed309250f04'
- '2026-11-27 accepted confirmed codescout:8be1f019-5144-4ade-800f-60c84abd9d46'
- '2026-12-20 accepted confirmed codescout:1c3ea741-8189-4fcc-a66e-2d73829848bf'
- '2026-12-25 accepted confirmed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: migrated from docs/adrs/2026-07-10-repair-and-continue-input-handling.md on 2026-11-23
status_since: 2026-12-25
---

**Decision:** When a tool can infer the intended input from a malformed one deterministically (exactly one correct reading), it repairs the input, runs, returns the result and attaches an advisory note under `corrections`, instead of returning a `RecoverableError`; a `RecoverableError` with a teaching hint is kept for input that is missing, unknown or ambiguous.

**Scope:** The input boundary of the MCP tools: parameter synonyms (a path alias such as `file_path` for `path`), mechanical shape inversions (a filter leaf `{op:{field,value}}` for `{field:{op:value}}`) and coercible scalars. Writes have a higher bar than reads: an explicit write target under an alias is accepted, a guessed one is refused. Not covered: absent input ("there is no implicit current file"), an unknown field, an uncoercible value, two readings; the core validators, which stay strict behind the repair; and the command-line and Python doors, which a draft design of 2026-11-20 (`docs/superpowers/specs/2026-11-20-flexible-doors-design.md`) proposes to bring under the same law.

**Context:** Decided 2026-07-10. Every `RecoverableError` makes the agent retry, and the retry is a second full inference: the expensive part is the round trip, not the error. A `usage.db` sweep over 72 project databases (about 152k calls, 5.9% errors) showed a large share of errors were repairable shape and synonym mistakes: `file_path` for `path`, inverted filter leaves, a buffer handle under `output_id`, `file_path` on `grep`. codescout serves any MCP client with no host hooks, so the repair and its note teach every client at the moment of the mistake, with no change to the server instructions.

**Alternatives considered:**
- An error with a teaching hint everywhere (the earlier behaviour). Lost: every mistake costs a retry.
- Repair with a note everywhere, reshaping the `json!("ok")` answers of about 40 write tools to carry it. Lost: contract churn for little teaching gain; the decision is that no response is reshaped only to carry the note.
- Put the guidance in the server instructions. Lost: the note and the hints describe themselves when the mistake happens; a prompt addition is redundant weight.

**Consequences:** Now easier: fewer round trips; the agent still learns from the note; any MCP client benefits. Now harder: `corrections` is a field of the response contract on object-shaped responses, and it must be carried on every render path of `call_content`; the boundary must stay deterministic or "save a call" becomes "silently do the wrong thing"; inversion is detected in two places (the repair at the boundary and the fallback in `filter::compile`), accepted as defence in depth.

**Change scenarios absorbed:** A new synonym an agent reaches for: one entry in the tool's `param_aliases()` map (path aliases: `PATH_PARAM_ALIASES`). A new deterministic shape mistake: one repair function at that tool's boundary, with its note.

**Revisit-when:** Telemetry shows a repair that was wrong (an assumed single reading was not single): tighten the signature or go back to an error. A repaired alias call is seen whose `corrections` note did not reach the caller: that is a render-path hole, and the first step is to list the render paths again from the consumers of `param_corrections` in `src/tools/core/types.rs` and from `route_tool_error` in `src/server.rs`, not to check a remembered count.

**Evidence:** As of 2026-11-23:
- `src/tools/core/types.rs:1820-1846` (`Tool::call_content`): alias normalization is the first statement, through `normalize_params` (`src/tools/core/param_alias.rs:59`), before anything reads the input.
- `src/tools/core/types.rs:1858-1883`: a write with two aliases racing for one canonical key that was never sent is refused (the write bar); `:1891-1900` builds the advisory `{params, hint}` once.
- Render paths of the advisory in `call_content`: the error path (`attach_param_corrections_to_error`, `:1980`; defined `:840`), the buffered envelope (`:2196-2209`, which now also keeps the tool's own `corrections`), the small-output value (`:2229`, `merge_param_corrections`, defined `:740`), and the text compact render (`:2300-2325`, a hint string, no object).
- `src/librarian/filter.rs:379`: `repair_inverted_leaves`; `src/librarian/tools/find.rs:720-725,1378-1395`: the repair before compile and `response["corrections"]`.
- `src/fs/mod.rs:460`: `PATH_PARAM_ALIASES = ["file_path", "relative_path", "file"]`, still read as a fallback by `get_path_param` and `require_path_param` (`:477,494`).
- Tools that declare `param_aliases()`: `create_file`, `edit_file`, `grep`, `read_file`, `edit_code`, `references`, `symbol_at`, `call_graph`, `symbols`, and `doc` through `LibrarianAdapter` (`src/librarian/adapter.rs:464`; `doc` is now door-only per `83e5e114a`, not an MCP tool); the pairs are pinned by `EXPECTED_ALIAS_PAIR_COUNTS_BY_TOOL` (`src/server.rs:5094`).

**Confidence basis:** High on the boundary and the mechanism (verified live on 2026-07-10: an inverted filter repaired and noted; the `grep` alias scoped). Medium on where notes are cheap enough to carry, which may extend to more responses.

## Amendments

**2026-09-10: the path family notes its repairs at the chokepoint, and the aliases are no longer advertised.** The path helpers (`get_path_param`, `require_path_param`, `require_str_param_or_hint`) return `&str`, so they could repair but never report a correction: the law was half built. Alias repair moved to `Tool::call_content`, ahead of everything that reads the input, and emits `corrections` there; the per-call helpers keep their alias fallback as a second layer. The field is `corrections`, the shape `find.rs` already used, not a new `warning` field: one concept, one field name. Second, a synonym is accepted but not advertised in the schema: one name per concept, so that `required: ["path"]` is true. Twenty-three alias properties across 8 tools had pushed schemas into a top-level `anyOf`, which the Anthropic Messages API rejects, and seven tools were dropped by the client for eight days (`docs/issues/archive/2026-09-10-seven-tools-carried-an-api-illegal-top-level-anyof-and-were-dropped-client-side.md`). The same day, the advisory was nested at `corrections.param_aliases` on every object-shaped path, unconditionally: when the tool wrote its own `corrections`, an object gets a `param_aliases` key and any other shape is promoted to `{"tool": <original>, "param_aliases": <advisory>}`. The `json!("ok")` write tools that declare aliases (`create_file`, `edit_file`) do carry the note, because `annotate_write_path` already promotes their answer to an object for another reason; other `json!("ok")` tools still repair silently. Scope of the second half: the path family only; `librarian`'s `root`/`old_root` and `read_file`'s `offset`/`limit` (a second calling convention, not a rename) stay as they are.

**2026-09-11: the symbols synonyms were collapsed, and the render paths were counted again.** The amendment of 2026-09-10 left `symbols`' `name`/`query` and `name_path`/`symbol` alone. A separate change collapsed them: the four keys fed a precedence chain for the pattern, while the exact-or-substring mode came from a key-presence test, so a key that lost the race still flipped the mode (`symbols(query="Tool|Doc", symbol="x")` gave 0 matches). `query` and `name_path` became declared aliases, rewritten before `call()`; as of 2026-11-23 `symbol` is one too, so `name` is the only name key `call()` sees (`src/tools/symbol/symbols.rs:190-204`). So "no measurable ambiguity cost" alone is not a durable reason to keep a synonym. The render paths were counted again from the code: four paths, and the error path holds three outcomes of `route_tool_error` in two shapes (an object body with `corrections.param_aliases`, plain text with a `⚠` prefix). Both earlier holes were at a site the count of the time did not contain.

## Reaffirmed

2026-11-23: The anchored code changed only in a comment or a message that cited a moved `docs/adrs/` path; commit 595199368 repointed that citation to the adr box. The decision, and the code it rests on, are unchanged; the anchors are re-hashed.

2026-11-23: 2026-11-23: The anchored `Tool::call_content` changed because the worktree read notice left the composition of the workspace notice (commits e5fff6f47 and 6de0a537c, a peer's work). The code this decision names is unchanged: alias normalisation is still the first statement, `corrections` and the correction notice are still built from it, and the refusal of two aliases racing for one canonical parameter stays. The entry does not mention the worktree notice. The decision holds; the anchors are re-hashed.

2026-11-27: 2026-11-28: checked Tool::call_content in src/tools/core/types.rs at the bytes. The law holds. normalize_params runs at 1717 before anything reads the input; an unpinned write with two aliases racing for a canonical key never sent is refused at 1735; the advisory {params, hint} is built once at 1762; the four render paths exist (error 1857, buffered envelope 2111-2124, small-output merge 2176, text prefix from 2238). The line numbers in Evidence are older than the code. The changes since 2026-11-23 add write-path and workspace notices around the function and do not touch the repair law.

2026-12-20: Checked `Tool::call_content` and `param_alias.rs` at the bytes. The repair law holds: `normalize_params` is still the first statement that reads the input, and a write with two aliases racing for a canonical key never sent is still refused. New since c967ee440 (2026-12-13): after the alias repair, `undeclared_params` compares the top-level keys with the tool's schema, and `advisory` names each key the tool does not have in `corrections.param_aliases.ignored` ("'<key>' is not a parameter of <tool> — not applied."); the call still runs. Before that commit such a key was dropped with no word, and no decision covered it (bug `2026-12-13-an-mcp-tool-call-with-an-argument-the-tool-does-not-have`). So the clause that keeps a `RecoverableError` for unknown input does not apply to an undeclared top-level key: it is noted, not refused. `workspace` and the keys of `Tool::accepted_undeclared_params` are exempt.

2026-12-25: Checked `Tool::call_content` in `src/tools/core/types.rs` at the bytes after `3661a76ef` (linked-worktree anchored-path delivery via `resolve_anchored_path` and `path_facts_in`). The input-repair boundary (`normalize_params`, write alias-race refusal, `corrections.param_aliases` across all four render paths) is untouched; the decision holds.
