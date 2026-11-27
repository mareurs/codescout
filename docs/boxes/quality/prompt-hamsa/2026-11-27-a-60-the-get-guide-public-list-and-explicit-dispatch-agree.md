---
kind: entry
status: held
title: 'A-60: the get_guide public list and explicit dispatch agree'
closed: 2026-11-27
created: 2026-11-27
entry_kind: audit
log:
- '2026-11-27 open created codescout:anonymous'
- '2026-11-27 open -> held codescout:anonymous'
status_since: 2026-11-27
---

**Artifact:** Public get_guide dispatch, the automatically delivered guide bodies, and the manual page.

**Symptom:** The tool lists box and scribe but a real MCP request to the installed baseline still returned nine internal bodies by exact name. Tool descriptions and prompt bodies also disagreed about which names an agent could request.

**Gap:** The disappearance of a topic from the schema alone does not close its explicit route. Closing the route can leave action guidance unreachable if the corresponding tool response or resource gives no replacement.

**Move:** Match explicit dispatch to the public list. Keep the automatic guide routes and the Librarian MCP resource. Keep the three solely on-demand bodies as maintained reference files; use the existing narrower guidance at the point of action.

**Eval status:** Deterministic contract test. The baseline wire probe accepted public box and scribe, emitted the session opener, answered the Librarian resource read and returned nine internal bodies. The candidate must refuse every internal or retired name in the probe with a recoverable error that lists box and scribe, keep both public bodies and the opener, preserve the full Librarian resource, and pass the guide-delivery and documentation tests. Agent adherence is outside this check.

**Evidence for placement:** doc.find names scope expansion and incomplete semantic coverage; opt-in refusals say what to commit; the default destructive guide gate uses the compiled Librarian body. codescout py --help documents invoking scripts, manifest setup and its trust boundary. In retained telemetry before the preceding rollout, outside this conversation, the solely on-demand bodies had 3 successful recorded calls for librarian-runtime, 35 for iron-laws-detail and 6 for scripting; those calls establish delivery only.

**Confidence:** High for the explicit/automatic contract if the wire and delivery tests pass; unmeasured for changes in task behavior.

## Closed

Verified on feature branch feat/get-guide-public-only at 6ca63c3fd268284573e8af1c252422bb402687e7 (patch-id 50675344729c7890c02361872db1c8d17b9843cd). The installed baseline still returned nine internal bodies. The candidate, in a fresh MCP process, rejected all 12 internal or previously retired names in the probe with the recoverable public-topic hint and kept both public bodies, the schema, the automatic opener and the Librarian resource (Filter Syntax and Opted-in checkout were observed).

The candidate passed 381 targeted Rust tests, including automatic delivery, the ledger, the non-public pointer gate and the destructive hold, plus 31 doc-tool-reference integration tests and 62 Python probe tests. The targeted Markdown audit found the same two high-severity example paths in the baseline and candidate and added none. The project system prompt routes Python discovery to codescout py --help and help(doc). This evaluates the delivered contract rather than the behavior of an agent after reading it. Integration is pending.
