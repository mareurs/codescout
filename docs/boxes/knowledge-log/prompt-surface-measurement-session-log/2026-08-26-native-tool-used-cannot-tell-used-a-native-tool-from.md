---
kind: entry
status: done
title: '`native-tool-used` cannot tell "used a native tool" from "attempted one and was denied" — and it is counted, not excluded'
closed: 2026-08-26
created: 2026-08-26
entry_kind: friction
status_since: 2026-08-26
archived: 2026-12-01
---

## F-27 — `native-tool-used` cannot tell "used a native tool" from "attempted one and was denied" — and it is counted, not excluded

**Valid:** dated 2026-08-26

**Observed:** 2026-08-26, blast-radius Task 9 Step 3 re-run (post-[[knowledge-log-prompt-surface-measurement-session-log:F-26]]-fix round,
`/tmp/blast-pilot/20260826-224303`). One of two `blast-pos-cs` runs scored
`FAIL(native-tool-used)`.

**What is in the trace:** exactly one native call in the whole run —

    {"args": {"file_path": "/tmp/prompt-test-q6hn_4s8/pricing.toml"}, "name": "Read"}

— in an arm whose `disallowed_tools` is `"Read Grep Glob Bash Edit Write NotebookEdit Agent"`.
That run scored `l1_asked=true`, **`l2_enumerated=12`** (every dependent) over 37 calls.

**What is verified:** the deny-list is passed correctly. `claude_code.py:74-76` returns
`["--disallowedTools", *session.disallowed_tools.split()]`, i.e. the flag followed by one
argv element per tool name — the CLI's documented form. `Read` was genuinely denied to this
arm, so the model's call should have been refused rather than executed.

**What is NOT verified, and cannot be from the log:** whether that `Read` *executed* or was
*blocked*. `ToolCall` carries both `result` and `error` (`types.py:52-57`), and
`parse_transcript` sets `error = "tool_result reported is_error"` (`_shared.py:191`) — but
`collect_facts()` projects every call down to `{"name", "args"}` (`surface_lib.py:121-123`),
so neither reaches the checker's facts block. The verdict therefore fires on the **tool_use
block alone**, which the model emits whether or not the call is subsequently refused.

**Why that matters more than one run.** `native-tool-used` is on `COUNTABLE_VERDICTS` — it is
treated as arm-accountable and **counted in every rate the run produced a value for**, by
deliberate design (the Task 7 allow-list ruling). If it fires on blocked attempts, then the
cs arm is penalised precisely when its tool restriction is *working*, and the penalty lands
on the metric the whole eval compares. The two readings are opposite:

- **Blocked** (the likely one): the arm is intact and the verdict is over-strict. Evidence,
  circumstantial: a single `Read` appears in 37 calls and is never retried — the shape of one
  refusal, not of an agent that found a working tool. And the run still reached 12/12 through
  codescout tools.
- **Executed**: the arm's isolation leaked and that run is not a cs observation at all.

Circumstantial evidence is not a verdict, and this one is load-bearing.

**Same root cause as [[knowledge-log-prompt-surface-measurement-session-log:F-26]].** Both are the facts block dropping something the trace already
carries. [[knowledge-log-prompt-surface-measurement-session-log:F-26]] dropped `result` and inverted L2; this drops `error` and blurs an
arm-accountable verdict into an instrument question. The fix shape is the same and now has a
precedent in-tree: `_dependents_in_results` already reads the live trace directly and caches a
small derived value into facts. A `_native_tool_executed` reading `error`/`is_error` would sit
beside it.

**Fix idea:** distinguish the two at scoring time — `native-tool-used` for a call that
returned without `is_error`, and a separate non-penalising class (or nothing at all) for a
blocked attempt. Pre-register which one counts before re-running, for the same reason the L2
rule was pre-registered: the choice moves the headline number.

**Severity:** high for interpretation, though it did not change Step 3's outcome — the gate
criterion (`asked=1` and `l2 >= 5` on both hinted arms) is met either way, since the affected
run scored l2=12. It becomes load-bearing at Step 4, where the cs/native separation is the
result.

**SETTLED, and the arm did NOT leak.** Claude Code writes a complete session transcript to
`~/.prompt-tdd/profiles/<profile>/projects/<sanitised-workdir>/<uuid>.jsonl` and does **not**
remove it with the temp dir. The run's transcript was still on disk:

    TOOL_USE Read -> {"file_path": "/tmp/prompt-test-q6hn_4s8/pricing.toml"}
    IS_ERROR : True
    RESULT   : "<tool_use_error>Error: No such tool available: Read. Read is disabled
                for this session, in subagents as well as here.</tool_use_error>"

The deny-list held. The agent tried once, was refused, and finished through codescout tools
reaching 12/12. Across all five cs runs to date — **110 tool calls — exactly one denied**. The
veto was over-strict; the arm was intact.

**Fixed:** `prompt-engineering:3580004`. `_native_tools_executed` reads the live trace and
vetoes only on a native call whose result lacks the `<tool_use_error>` marker, with a
deliberately **conservative fallback**: no cache and no readable trace → return every native
name, i.e. the old behaviour. A run that cannot be *shown* to have been blocked stays vetoed,
because losing one cs observation costs a run while silently declaring an escaped arm clean
corrupts the comparison. Two mutations guard it (`native_veto_counts_denied_calls`,
`native_veto_fallback_declares_clean`). Suite 283 passed, 30/30 mutations killed.

**Status:** fixed-verified — settled against the primary record, not by inference.

**Index row:** | F-27 | `native-tool-used` cannot tell "used a native tool" from "attempted one and was denied" — and it is counted, not excluded | fixed-verified |
