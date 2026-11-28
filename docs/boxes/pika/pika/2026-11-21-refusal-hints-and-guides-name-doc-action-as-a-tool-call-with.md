---
kind: entry
status: open
title: Refusal hints and guides name `doc(action=...)` as a tool call; with the tool gone, no text names `codescout call doc`
created: 2026-11-21
entry_kind: friction
status_since: 2026-11-21
---

### U-58 — Refusal hints and guides name `doc(action=...)` as a tool call; with the tool gone, no text names `codescout call doc`

**Valid:** dated 2026-11-21

**When:** 2026-11-21, session `22ef6ed8`. After `/mcp` the tool list the harness announced (20 codescout tools) does not hold `doc`.

**Pattern:** every pointer to the librarian door is written as an MCP call, and none names the shell door.

**Evidence (each read in this session):**
- `edit_file` with a `frontmatter` param on `docs/issues/2026-11-19-a-kept-ram-gate-lease-skips-slot-tend-...md`: refused, and the hint says `To change the FRONTMATTER: doc(action="update", id="1a6ad4aa9d098477", patch={status: "...", tags: [...]})`.
- `read_file` on `docs/trackers/codescout-usage-frictions.md`: refused, and the hint says `Use artifact tools instead: ... doc(action="find", rel_path=...)`.
- The auto-injected `get_guide('project-activation-bootstrap')`, Phase 0, uses `doc(action="find", kind="bug", ...)`.
- `grep -c 'codescout call doc'` over `docs/TAXONOMY.md`, `src/prompts/*.md` and `docs/conventions/*.md` gave no hit (TAXONOMY holds 23 `doc(action` forms). The door is named only in bug files and research notes, for example `docs/boxes/quality/bugs/2026-11-22-a-dropped-door-row-leaves-no-line-in-usage-dropped-rows-log.md`.

**Cost:** I told the operator that the frontmatter of bug `1a6ad4aa9d098477` could not be updated and left its `unverified` field stale, until the operator said that `codescout doc` exists. No hint offered `codescout call doc '{...}'`, `codescout call doc --schema` or `codescout doc --help`.

**Severity:** med (one blocked write; a session with no operator at hand would have stayed blocked).

**Status:** partly fixed.

**Correction, found 2026-11-21:** `.codescout/system-prompt.md` (3966 bytes) DOES say it, at lines 33, 34 and 39, with the rule that every `doc(action=...)` in a guide or memory is the door's JSON. It never reached the agent. The persistent instructions channel holds 2048 characters and the dynamic budget is a few hundred, so a custom prompt that does not fit was named in the trim note (`status trimmed: custom instructions`) and dropped. `persistent_status_segments` had promised an overflow to the response channel that no code did.

**Fixed in `335eb81a8`:** the prompt now arrives whole in the first tool response, once per activation, and a prompt that fits stays in the persistent channel only. Test `a_custom_prompt_that_does_not_fit_the_instructions_channel_arrives_in_the_response_block`, red before the change. **Live check, 2026-11-21 13:3x, after `/mcp` with a binary built after `ae5c84086`:** the whole project prompt (`.codescout/system-prompt.md`, including the rule that names `codescout call doc`) arrived in a tool response, under `## Custom Instructions`, after the status block. It rode the third call after the reconnect (a `grep`); the first two calls (`run_command`) carried no block. Why the third and not the first is not shown.

**Refusal hints fixed in `5d6f7ee55`:** one note, added where `dispatch_tool_call` assembles a refusal. When the refusal text contains `doc(action=` and `[librarian] doc_over_mcp` is false, a trailing block says that `doc` is not an MCP tool, that each `doc(action=...)` above is the same fields sent through `codescout call doc '{...}'` (inline JSON, `@file`, or `-` with a heredoc), and that `codescout call doc --schema` lists the fields. The text of the 22 forms in `src/util/librarian_guard.rs` and in `src/tools/read_file.rs` did not change. The note shows on every such refusal, not once per session, and never where `doc` is advertised. `prompts::door_note` decides it. Tests, red before the change: `a_refusal_that_names_doc_gets_the_door_note_when_doc_is_not_an_mcp_tool` (unit) and `a_refusal_that_names_doc_says_how_to_call_it_when_doc_is_not_an_mcp_tool` (a real `read_file` refusal on a ledger file). Three guards stay green: no note where `doc` is an MCP tool, none for a refusal that does not name `doc(action=`, none for text that only holds the word.

**Live check, 2026-11-21 after `/mcp` (binary built from a tree that holds `5d6f7ee55`):** a `read_file` call with `heading` on `docs/trackers/codescout-usage-frictions.md` was refused with the old hint, and a second content block followed it with the note (`doc` is not an MCP tool in this project ... `codescout call doc '{"action": ..., ...}'` ... `--schema`). The same session, before the reconnect, ran the old binary and got the hint with no note. The first tool response after the reconnect (`workspace(activate)`) carried the whole custom prompt, so the first-call question of this entry has one answer here: first.

**TAXONOMY fixed in `10873d73c`:** `docs/TAXONOMY.md` carries one blockquote under its first Note, before its first `doc(action=` form: where `doc` is not an MCP tool, send a call as `codescout call doc '{"action": ...}'`, `--schema` lists the fields, and every call on the page is written as `doc(action=...)`, which gives those fields. The 23 forms are unchanged on purpose: `every_taxonomy_append_entry_recipe_is_one_the_code_accepts` parses the append_entry recipes in the Main taxonomy table, and the notation is the field set that stays right in projects that advertise `doc`. Test `taxonomy_says_how_to_send_a_doc_call_before_its_first_doc_call` in `tests/doc_tool_refs.rs`: red when the sentence was absent, and red a second time on my own first wording, which put `doc(action=` ahead of the door. It asserts order (door before the first form), not wording.

**Still open:** the guide text (for example `get_guide('project-activation-bootstrap')`, Phase 0) and the manual, memories and conventions that write `doc(action=...)`; not counted. The guides must stay repo-neutral (`CLAUDE.md`, Bug Tracking), and they ship to projects where `doc` is an MCP tool, so the shell route cannot go in them. They rely on the mapping rule in `.codescout/system-prompt.md`, which arrives whole, and on the refusal note when a refusal names the form. A refusal whose text holds the word `doc(` with a different spelling (for example `doc (action=`) gets no note.

**Operator, 2026-11-21:** `doc` was removed from the MCP list on purpose, to surface frictions like this one and fix them test first.
