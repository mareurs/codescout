---
kind: entry
status: open
title: 'A-60: the get_guide public list and explicit dispatch agree'
created: 2026-11-27
entry_kind: audit
log:
- '2026-11-27 open created codescout:anonymous'
status_since: 2026-11-27
---

**Artifact:** Public get_guide dispatch, the automatically delivered guide bodies, and the manual page.

**Symptom:** The tool lists box and scribe but a real MCP request to the installed baseline still returned nine internal bodies by exact name. Tool descriptions and prompt bodies also disagreed about which names an agent could request.

**Gap:** The disappearance of a topic from the schema alone does not close its explicit route. Closing the route can leave action guidance unreachable if the corresponding tool response or resource gives no replacement.

**Move:** Match explicit dispatch to the public list. Keep the automatic guide routes and the Librarian MCP resource. Keep the three solely on-demand bodies as maintained reference files; use the existing narrower guidance at the point of action.

**Eval status:** Deterministic contract test. The baseline wire probe accepted public box and scribe, emitted the session opener, answered the Librarian resource read and returned nine internal bodies. The candidate must refuse every internal or retired name in the probe with a recoverable error that lists box and scribe, keep both public bodies and the opener, preserve the full Librarian resource, and pass the guide-delivery and documentation tests. Agent adherence is outside this check.

**Evidence for placement:** doc.find names scope expansion and incomplete semantic coverage; opt-in refusals say what to commit; the default destructive guide gate uses the compiled Librarian body. codescout py --help documents invoking scripts, manifest setup and its trust boundary. In retained telemetry before the preceding rollout, outside this conversation, the solely on-demand bodies had 3 successful recorded calls for librarian-runtime, 35 for iron-laws-detail and 6 for scripting; those calls establish delivery only.

**Confidence:** High for the explicit/automatic contract if the wire and delivery tests pass; unmeasured for changes in task behavior.
