---
kind: entry
status: proposed
title: 'Name the predicate on IL3 refusals: warn on a trimmer pipe followed by a chain, and on shell reads of source files'
created: 2026-11-08
entry_kind: hookify
status_since: 2026-11-08
---

### H-15 — Name the predicate on IL3 refusals: warn on a trimmer pipe followed by a chain, and on shell reads of source files

**Valid:** dated 2026-11-08

**Evidence:** [[codescout-pika:U-53]] (`il3_pipe_to_trimmer`: 310 refusals in 2026-10-25..2026-11-08, 718 lifetime) and [[codescout-pika:U-54]] (`il3_shell_on_source`: 220, 480 lifetime). `pika_observations` ids 11 and 12. Substrate already refuses both; the model repeats them.

**Predicate (hint, pre-call):** a `run_command` input that (a) contains a bounded trimmer pipe (`| head`, `| tail`) AND a later `&&`, `;` or newline, or (b) starts with `sed -n`, `awk` or `cat` over a path ending in a source extension (`.rs`, `.py`, `.ts`, `.sh`, `.kt`, `.java`).

**Decision:** warn (a hint prepended to the call's own refusal or, when the call is allowed, to its result). No new deny: the substrate already denies both, and a second deny would add a round-trip, not a behavior change.

**Reason text (draft):** "Chained after a trim: `X | head -3 && Y` is refused as one command. Run `X` and `Y` as separate calls, or run bare and `grep` the `@cmd_*` buffer." For (b): "Source ranges: `read_file(path, start_line, end_line)`; bodies: `symbols(name, include_body=true)`."

**Why a hint and not a block:** the refusal text today teaches the call, not the predicate (see [[2026-11-25-a-24-iron-law-refusals-teach-the-call-not-the-predicate-96:A-24]], [[codescout-pika:U-48]]: 47% per-session repeat for `il3_pipe`). The point of this rule is to name the predicate ("pipe followed by a chain") on the refusal itself.

**Not a violation:** 3206 piped `run_command` successes in the window are spliced captures. Any measure must key on `err_family`, not on the presence of a pipe.

**Promote-when:** the refusal count for `il3_pipe_to_trimmer` stays above 100 per 14-day window for two further Pika audits after the hint ships. Rejected if it drops below 50 with no hint.

**Status:** warn (proposal, not shipped).
