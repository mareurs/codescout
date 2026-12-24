---
kind: entry
status: dropped
title: Where the advertised-versus-callable split of doc goes, and what else reads the tool name doc
closed: 2026-12-24
created: 2026-11-18
entry_kind: experiment
log:
- '2026-11-18 exploring created codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
- '2026-12-24 exploring -> dropped codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: docs/superpowers/specs/2026-11-17-python-script-runner-design.md
status_since: 2026-12-24
when: now
---

**Question:** (1) where does the split between the advertised and the callable schema of `doc` go, and (2) what else reads the tool name `doc`, so what does it cost to take the whole tool out of the MCP list? Asked after the peer session offered the scouting of `list_tools` and `advertised_surface` (step 2 of the decision `2026-11-18-project-2-goes-in-steps-and-the-door-records-usage-first`).

**Rests on:** [[2026-11-18-what-each-doc-action-costs-in-the-mcp-tool-surface-per]] and [[2026-11-18-the-doc-tool-leaves-the-mcp-surface-and-ledger-work-goes]].

**Instrument:** reading symbols and lines (read this session, 2026-11-18), a grep of the string `"doc"` and of `doc(action` over `src/`, `scripts/` and the companion plugin, and one run of `catalog_targets` from `bundled/file-provenance.py` on a real document id.

**Result 1: where the split goes.**

- `ServerHandler::list_tools` (`src/server.rs:2795`) only calls `advertised_mcp_tools` (`src/server.rs:918`). That function is the one place that turns each tool's `input_schema()` into the wire payload: the availability filter, the `workspace` pin, the description, the annotations. A subtraction of actions and of the parameters only they read belongs in it.
- The budget test helper `advertised_surface` (`src/server.rs:5900`) does not call `advertised_mcp_tools`. It re-derives the payload, and its comment says "keep this in step with `list_tools`". The split would be a fifth step to keep in step. The remedy is for the helper to call `advertised_mcp_tools` and count what it returns, so the gate measures the payload that the wire gets. Built 2026-11-19 (`experiments` at `1ac4fdc95`): `advertised_surface` calls `advertised_mcp_tools`, and the subtraction lives in `advertised_schema` (`src/librarian/advertised.rs`). The follow-up in the companion repository: `claude-plugins` spec `docs/superpowers/specs/2026-11-19-skill-call-legality-reads-the-callable-doc-schema-design.md` (id `054a59826c4caa91`).
- `every_advertised_action_reaches_a_dispatch_arm` (`src/librarian/tools/artifact.rs:1249`) takes `Artifact.input_schema()` as its oracle and asserts at least 18 actions (an anti-vacuity floor). It stays green when the callable schema keeps 18 actions and the subtraction is applied only to the advertised copy. It goes red when someone deletes an action from the enum. So the existing test already refuses the wrong fix.
- The refusal of an unknown action (`Artifact::call`, `src/librarian/tools/artifact.rs:541`) reads that same enum through `advertised_actions` (`artifact.rs:99`). The door runs `Artifact::call` and `--schema` prints `input_schema()`, so both keep working as long as the enum stays full.

**Result 2: what reads the name `doc` in production code** (counts are matches of the string, not all of them a dependency):

- `src/librarian/adapter.rs`: `librarian_param_aliases` (`:314`, `query` and `q` to `semantic`), `librarian_call_is_write` (`:371`), `LibrarianAdapter::call` (`:476`, `doc_call_can_write`), `is_destructive` (`:548` for `move`, `:553` for `delete`, `graft`, `rekey_prefix`, `update`) and `librarian_compact_summary` (`:785`). The door uses functions of the same names (`src/cli/call.rs`: `normalize_params(.., librarian_param_aliases(tool))` and the write lock by `librarian_call_is_write`), so these must stay when the MCP adapter for `doc` goes.
- In `src/server.rs` every one of the 136 matches of `"doc"` is below `mod tests` (line 3777; the first is at 4082). The server has no production branch keyed on the name `doc`.
- The registry the door reads is `all_tools()` (`src/librarian/tools/mod.rs:664`), a function that returns `Artifact` and `Librarian`. It is not the server's tool list, so taking `doc` out of the MCP list does not take it out of the door.
- The companion plugin names `doc` in four hooks: `pre-tool-guard.mjs:324` and `subagent-guidance.mjs:96` tell agents to call `doc(action=...)`; `pre-edit-dirty-check.mjs:103` is a comment; `observation-contract.mjs:6` lists `doc` in its `TOOLS` array, and `contracts/operation-observation-v1.schema.json` has one match. Three skills teach `doc(...)` calls: `tracker-hygiene` (11 matches), `spec-drift` (6), `reconnaissance` (2, plus its references).
- The guides of this repository: `src/prompts/guides/librarian.md` (45 matches), `tracker-conventions.md` (16), `librarian-runtime.md` (10). `src/prompts/mod.rs` has 34 matches; which are tests was not sorted.

**Result 3: write attribution does not see the door (run).** `bundled/file-provenance.py` `catalog_targets` resolves the file that a `doc` write touched, and only for the tool names `mcp__codescout__doc`, `mcp__codescout__artifact` and `mcp__codescout__artifact_augment`. Run on the real id `0be9ced116d52651` (the first experiment): the call `mcp__codescout__doc` with `action: update` gave the path `docs/boxes/knowledge/horizon/2026-11-18-what-each-doc-action-costs-in-the-mcp-tool-surface-per.md`. The same write as a `run_command` with `codescout call doc` gave `[]`. The command `codescout box horizon add < file` gave `[]`. So an uncommitted ledger write made through the door or through a box has no author in that instrument. The docstring of the script already names Bash as its one blind spot. A write that a box commits carries `Session-Id` and `Codescout-Box-Run` trailers (seen in `git log`), which is another route, for committed writes only.

**What this means for the two designs:**

- *Some actions leave (sets A to C of the question):* one change in `advertised_mcp_tools`, one change in the budget helper, and no other reader of the name. The adapter functions, the door and the existing test stay as they are.
- *The whole tool leaves:* no code change is needed for the door, but the teaching moves: four hooks, three skills with their references, three guides, and the attribution scripts (`write_targets.py`, `file-provenance.py`) have to learn the door. Until they do, ledger writes by the door are written by nobody in the attribution. This is the cost that the direction entry's list of conditions does not name.

**What the instrument cannot see (not read, not run):**

- What `is_destructive` protects, and whether the door has an equivalent. The door code that was read has the write lock and the alias step and no destructive check.
- The 34 matches in `src/prompts/mod.rs`, the 10 in `src/usage/db.rs` and the 12 in `src/librarian/tools/link_scan/resolve.rs` were counted and not read. `src/librarian/classify.rs` has `kind = "doc"` in its default rules; it looks like a file kind and not the tool name, and was not read further.
- The grep covers `src/`, `scripts/` and the companion plugin on this machine. Another harness, a user's own hook or a script outside these paths is not counted.
- Nothing was built or run to subtract the actions. The size of the change in `advertised_mcp_tools` is a reading, not a measure.

## Closed

Obsolete: the `advertised_mcp_tools` / `src/librarian/advertised.rs` partial-hiding split scouted here shipped for Step 2 (`1ac4fdc95`) and was deleted in `83e5e114a` when `doc` and `librarian` became door-only in every project ([[2026-12-20-doc-and-librarian-are-door-only-in-every-project-the-staged]]); door write attribution shipped in `0a9becf4a`.
