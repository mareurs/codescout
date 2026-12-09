---
kind: entry
status: held
title: 'A-58: librarian guidance uses the public box topic and names the augmentation sidecar'
closed: 2026-11-27
created: 2026-11-27
entry_kind: audit
log:
- '2026-11-27 open created codescout:anonymous'
- '2026-11-27 open -> held codescout:anonymous'
status_since: 2026-11-27
---

**Artifact:** `src/prompts/guides/librarian.md`.

**Symptom:** The authoring surface directs callers to internal guide names. The box-first design limits public discovery to `box` and `scribe`.

**Gap:** The librarian preamble points outside the public guide list. The augment section forwards the storage rule even though a successful augment response lacks the sidecar path.

**Move:** Route box help and citations to `get_guide("box")`. State the declared-sidecar rule in the existing augment section. Remove the runtime pointer section. Leave detailed operational material at its existing reference.

**Prediction:** Ship this slice if both real MCP delivery probes pass, existing CLI, reachability and byte-budget checks pass, and the exposed librarian guide carries zero private exact-fetch commands.

| Observed response | Preamble route | Augment storage guidance |
|---|---|---|
| Treatment works | Public `box` | Use the artifact's declared sidecar and commit it |
| Treatment fails | Route absent or wrong public topic | Storage rule absent or wrong |
| Treatment absent | Private `tracker-conventions` | Private `librarian-runtime` pointer |

**Eval status:** Drafted. Deterministic MCP response and CLI regression checks. Agent compliance is unobserved.

**Confidence:** High for the response contract.

## Closed

The base run failed both MCP delivery checks. The preamble sent callers to tracker-conventions and the augment section sent callers to librarian-runtime instead of naming the sidecar. On 981898da3 the same probes passed. The complete targeted run passed 168 Rust tests, including the CLI guide route and emission ceilings, and 35 Python probe tests. The only exact get_guide call in librarian.md names box. This result measures the delivered text. Agent compliance is unobserved.
