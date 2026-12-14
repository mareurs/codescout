---
kind: entry
status: dropped
title: codex-hook-content-trust-20261107
closed: 2026-12-13
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-13 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-13
---

**Moved from the topic `codex-hook-content-trust-20261107` on 2026-12-14.**

2026-11-07, this host /home/marius/.codex only (uppercase .Codex/-sdd/-kat absent). Reproduced Codex 0.167.0 plugin hook error via app-server hook/completed: `plugin contents changed; hook approval required`. Before repair activation+pwd probe: 18 hook completions, 17 failed / 1 global completed. 27 plugin hooks (5 buddy 0.11.14, 22 codescout-companion 1.21.0) listed modified; all declaration hashes still matched, content approvals stale (explicit or legacy .hook-trust baseline). User authorized repair: updated only trusted_content_hash for those 27 records in ~/.codex/config.toml; preserved declaration hashes and all other settings, backup config.toml.before-hook-trust-20261107. After identical probe: 18/18 completed; fresh post-execution list: all 28 trusted. Do NOT store composite hooks/list currentHash wholesale as trusted_hash: it is declaration/content display; approvals are separate fields. Do NOT infer runtime hook behavior from /home/marius/work/claude/codex checkout without checking version: checkout was Oct11, installed CLI 0.167 Nov7. Exact upstream rust-v0.167.0 hooks/src/engine/plugin_trust.rs verifies content at command execution, discovery schedules plugin hooks with deferred verification. codex exec --json probes returned successful turns but did not expose the failures; app-server hook/completed notifications did. Root historical file change not identified from hashes; do not blame Nov7 12:01:37 0.166->0.167 upgrade (upstream plugin_trust/fingerprint implementations inspected at both tags were identical). Full corrected report and before/after JSONL evidence under /tmp/codex-hooks-diagnosis-20261107.txt (temporary artifacts may disappear). No plugin source changes or trust bypass.

Update 2026-11-09: the same error came back after two skill files changed inside ~/.codex/plugins/cache (22 companion hooks failed until content approvals were renewed); trust is bound to the whole plugin root, so any edit there cancels it. A new user gets no hooks at all until they approve them. Measurements, the source facts and the small cs-hint-codex plugin built for this: memory research/hint-visibility-channels-20261109 and claude-plugins docs/superpowers/specs/2026-11-09-cs-hint-codex-bundle-design.md.

## Closed

Archived 2026-12-14 at the operator's word. An incident record of one host on 2026-11-07 (Codex 0.167.0; it is 0.177.3 now). Its lasting facts (trust is bound to the whole plugin root; a new user gets no hooks until they approve them) are in the entries that came from research/hint-visibility-channels-20261109.
