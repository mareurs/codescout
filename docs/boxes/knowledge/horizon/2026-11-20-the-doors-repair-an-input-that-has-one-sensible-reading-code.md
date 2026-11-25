---
kind: entry
status: open
title: 'The doors repair an input that has one sensible reading: code first, heuristics second, a small model last, and every repair is reported'
created: 2026-11-20
entry_kind: direction
log:
- '2026-11-20 open created codescout:15caa73b-caf8-4081-b841-361ef893c6c2'
source: conversation with the operator, 2026-11-20, session 15caa73b
status_since: 2026-11-20
when: now
---

**Claim (operator, 2026-11-20):** the doors must be flexible. A door is `codescout call doc`, a box verb, and the `memory` verbs. When an input has one sensible reading, the door takes it, does the work and says what it changed. The tool, not the agent, carries the work of getting the input right. An error reaches the agent only when the door cannot decide alone. This rule extends the intent of the memory spec (`docs/superpowers/specs/2026-11-19-memory-intent-core-design.md`, § Intent) to every door.

**How, in this order:**

1. **Deterministic code first.** Examples: coerce a scalar whose type is unambiguous (`"3"` to `3` for `limit`, `"true"` to `true` for `full`); accept a document key written with `.md` or as the repository-relative path of one catalogued file; map a known alias to its action (`read` to `get`). The rule must be one that a test can pin.
2. **Heuristics second.** Examples: the nearest live title for a box entry, a heading spelled without its `#` marks, a markdown body turned into the JSON a verb reads. A heuristic acts only when it has a single candidate above a threshold; otherwise the door refuses and names the candidates.
3. **A small model (Haiku) last**, for a case that code cannot decide: for example, which section a fact belongs in. A model guess never writes by itself. It goes back to the agent as a proposal that one call accepts, unless the operator decides otherwise for a named case.

**Every repair is reported.** The answer names what the door changed, as `doc(update)` already does under `corrections` (it lifts top-level fields into `patch`). A silent repair hides a wrong reading; a reported one can be undone in the next call.

**Rests on:** [[2026-11-18-the-doc-tool-leaves-the-mcp-surface-and-ledger-work-goes]] (its points 2, 4 and 5: guide at the moment of the call, a body through the shell, short forms for the common actions).

**Measured 2026-11-20** (release binary built 2026-11-20 16:23, `experiments` at `7dd906bb3`):

- `usage.db`, 14 days: 59 door calls, 4 failed, all from one session. **Correction (same day, same session):** an earlier text here said each of the 4 had one sensible reading. That is false. Their inputs (`"id": 5`, `"collection": 5`, an all-zero 16-hex id, `"include_links": "true"`) are deliberate wrong-type probes; only `"include_links": "true"` has one sensible reading.
- `usage.db`, 14 days, MCP `doc`: 243 of 5814 calls failed (4.2%). Type errors are a small share (6 for `doc`, 5 for `memory`, 1 for `librarian`, by a match on `invalid type`, `expected a boolean`, `expected usize`, `unknown action`, `unknown variant`). The large classes are the shape of the input: `body_edits` items without `heading` (14 calls, 10 root sessions) or without `action` (5), the action `append` (9, 2 roots), a filter leaf with two fields (7) or a non-object op (6), `closed` or `unverified` sent as `patch` fields (5 and 3), `read` for `get` (6, 3 roots). The largest class, 42 calls from 21 roots, is the worktree write block, which is a state of the session and not a shape of the input.
- `usage.db`, 2026-11-06 to 2026-11-10: 8 MCP `doc` calls with `action: "read"`, all refused as `unknown action 'read'`, from 3 root sessions.
- Seven near-miss inputs sent to the door by a script (`limit` as `"3"`, `full` as `"true"`, a key with `.md`, a key as a repository path, the action `read`, `status` at top level, a heading without `##`): 5 refused, 2 accepted. Each of the 5 has one sensible reading.
- 25 door answers read in the same session carried no `_guide_hint`; the MCP answers did. A door that repairs input must also teach, or the agent never learns the short form.

**What it costs:**

- Code: a coercion and alias layer in one place on the door's input path (both `codescout call` and the MCP adapter read the same schema), and tests for each rule. The `memory` verbs and box verbs need the same layer, so it belongs below all of them.
- A model call costs money and latency, needs credentials, and is not deterministic. It needs a budget, a timeout, an offline answer (refuse as today), and a usage row so its rate and its accept rate can be measured.
- Risk: a wrong repair writes the wrong thing. Writes therefore accept only deterministic repairs at first; heuristic and model repairs on writes start as proposals.

**What would show it is wrong:**

- After the coercion layer ships, the rate of failed door calls does not fall, measured with `codescout box residuals measure-usage`.
- The answers show repairs that the agent undoes in its next call (a wrong reading), at a rate the operator judges too high.
- Agents start to send sloppier input on purpose, so the repairs grow and the refusals do not fall.

**Not measured:** the classes above come from a group-by on the first 38 characters of `error_msg`, so one class can be split over two rows and two classes can share one. Which of the failed calls were retried with success in the next call (the cost the repair saves) was not counted.
