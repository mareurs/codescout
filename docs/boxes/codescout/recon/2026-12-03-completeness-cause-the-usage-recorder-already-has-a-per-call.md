---
kind: entry
status: done
title: 'completeness-cause: the usage recorder already has a per-call task-local sink pattern, so a cause column needs no parse of compact text'
closed: 2026-12-24
created: 2026-12-03
entry_kind: win
log:
- '2026-12-03 open created codescout:ddccdd88-2ad4-409e-9e57-2df95033b000'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** The plan was to read `completeness_warning` in `result_facts` (src/usage/mod.rs:600). That fails for the tools that matter: symbols, references, call_graph, grep, tree and symbol_at are all `OutputForm::Text`, so the first delivered block is compact text and `result_facts` parses JSON only for `run_command`. Only edit_code (default `OutputForm::Json`) delivers the key. `record_content` (src/usage/mod.rs:126) already scopes three task-local sinks per call (DELIVERY_SINK, OBSERVED_SINK, ATTRIBUTION_SINK), each starting at `None`, drained inside the scope, NULL when never written, with a "does not leak into the next call" test each.

**What I did:** Chose a fourth sink of that shape for the cause, not a text parse and not a new key in the agent-facing result (no extra bytes for the agent).

**Worth keeping:** Before adding a field a recorder cannot see, grep the recorder for an existing side channel. Counterfactual: parsing the compact text for "not evidence" would have broken on the first wording change and would have counted grep rows that quote the phrase from source.

## Closed

The work it describes has ended. The fourth sink landed. (src/usage/mod.rs:181 completeness_cause::CAUSE_SINK)
