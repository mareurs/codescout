---
kind: collection
title: Tool usage patterns
lifetime: ledger
commit: new-entries
entry_kinds:
- observation
hot_cap: 12
initial_status: open
key_style: dated
stale_after: 30d
statuses:
  open: open
  recorded: terminal
template: issues
template_version: 1
---

# Tool usage patterns

Our internal instrumentation for codescout tool decisions, analogous to Langfuse but for tool selection quality rather than token cost. Each entry is a real tool call, or a sequence of calls, taken from a session and judged against the ideal. It feeds the Iron Law updates, the Anti-Patterns table and the revisions of the prompt surfaces. One entry per observation, titled `T-N: <summary>`.

## Verdict

- `legitimate`: the right tool. The prompt should affirm this case.
- `debatable`: a better tool exists but needs more setup. The prompt is missing guidance.
- `wrong-tool`: a structured tool clearly wins. Add the case to the anti-patterns.

Proof standard: a claim that a better tool exists is verified by running the alternative before the verdict changes. The verdict is a line of the entry (`**Verdict:**`), not a status.

## Statuses

- `open`: the observation waits for a repair or a prompt change.
- `recorded`: the observation is judged and its verdict is final. It feeds the prompt revisions.

Close an `open` entry with `codescout box tool-usage-patterns close <entry> recorded --text reason -`.

## How to add

Run `codescout box tool-usage-patterns add --title "T-<n>: <summary>" --kind observation --text body -`, with `<n>` one more than the highest `T-N` in the box, and give the entry template on stdin. `add` refuses an empty body.

## Entry template

**Tool:** the tool and the call, in code.

**Session:** the session id and its date.

**Verdict:** `legitimate`, `debatable` or `wrong-tool`. **Severity:** `low`, `medium` or `high`.

**Observed.** What the call did and what it returned, with the evidence.

**Ideal.** The call that fits, and why it wins.

**Prompt gap.** The sentence the prompt lacks, or "none".

## When to open a bug

## How an entry ends
