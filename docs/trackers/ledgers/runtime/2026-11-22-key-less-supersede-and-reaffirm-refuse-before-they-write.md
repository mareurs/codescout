---
kind: entry
status: done
title: 'Key-less supersede and reaffirm refuse before they write, because the runtime template has no superseded status: add it, or keep the two verbs out of the key-less move'
closed: 2026-11-22
created: 2026-11-22
entry_kind: question
log:
- '2026-11-22 open created codescout:a9feb838-baf7-46d9-b01c-80a39ee1f6d5'
- '2026-11-22 open -> done codescout:a9feb838-baf7-46d9-b01c-80a39ee1f6d5'
status_since: 2026-11-22
topics:
- default-box
---

`root_form` (src/cli/boxes/root.rs) moves every core verb that is not a reserved key to `runtime`. Since `supersede` and `reaffirm` became core verbs, `codescout box supersede ...` without a key acts on `runtime`. The `runtime` template (src/cli/boxes/templates/runtime.md) declares the kind `decision` but no status `superseded: terminal`, so `supersede` refuses before it writes anything. Nothing is lost.

**Options:** (1) add `superseded: terminal` to the template; this changes the approved D4 schema of the spec. (2) Keep `supersede` and `reaffirm` out of the key-less move, as `decisions` and `timeline` are. (3) Leave it; the refusal is clean.

**Needs:** the operator's design call. Not verified here: what `reaffirm` needs of a box.

## Closed

The runtime template now declares `superseded: terminal` (commit 748a60c04), so key-less `supersede` works. Key-less `reaffirm` was never blocked: it refuses only an entry that is not a decision. The test `keyless_supersede_replaces_a_decision_of_runtime_and_reaffirm_keeps_one` covers both.
