---
kind: entry
status: fixed
title: 'every_sidecar_prompt_append_entry_call_is_one_the_code_accepts fails: five sidecar prompts hold no readable call or no declaring ledger'
anchors:
- docs/augmentations/docs-trackers-structural-debt-refactor.yaml sha256:9864877724a7dd398b7e306d96adfa899c61074941e225684282b559104c8406
closed: 2026-11-29
created: 2026-11-29
entry_kind: bug
log:
- '2026-11-29 open created codescout:956feba5-1f1c-4deb-ad8f-b7a718466dd4'
- '2026-11-29 open -> fixed codescout:956feba5-1f1c-4deb-ad8f-b7a718466dd4'
status_since: 2026-11-29
---

**Summary:** The lib test `librarian::tools::append_entry::taxonomy_recipes::every_sidecar_prompt_append_entry_call_is_one_the_code_accepts` fails on `experiments` in both gate lanes. Not caused by the file-contract branch: it fails on the main checkout without it.

**Symptom:** `5 sidecar-prompt append_entry finding(s)`: two sidecars (`docs-trackers-deep-agent-context-observations.yaml`, `docs-trackers-deep-agent-workflow-observations.yaml`) mention append_entry but hold no call in a spelling the gate reads; three (`docs-trackers-structural-debt-refactor.yaml`, `docs-trackers-test-escape-hardening.yaml`, `docs-trackers-tracker-management-redesign.yaml`) hold a recipe but no artifact under docs/ declares `expects_augmentation` for them.

**Reproduction:** `scripts/with-slot.sh cargo test --lib -- taxonomy_recipes` on the main checkout at 3eb70ed6c: 91 passed, 2 failed.

**Root cause:** not investigated.

**Fix:** declare or remove each sidecar; the test says to attribute a file that is not yours with `python3 bundled/file-provenance.py <path>` first.

**Resume:** re-run the test above.

## Closed

No longer reproduces. Verified 2026-11-29 on committed code at 1b1d8ef41 in a clean detached worktree of experiments: cargo test --lib append_entry, 146 passed, 0 failed. Probably fixed by eaa72999b (patch-id 327d22b43f31); I did not bisect, so the cause is not confirmed.
