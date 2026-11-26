---
kind: collection
title: frictions
lifetime: ledger
commit: batched
entry_kinds:
- friction
fields:
  severity:
    type: enum
    values:
    - low
    - med
    - high
  friction_kind:
    type: enum
    values:
    - wrong-guidance
    - misleading-output
    - gate-too-strict
    - gate-too-loose
    - param-confusion
    - missing-capability
    - silent-failure
    - discoverability
    - hint-ineffective
    - latency
    - other
  tool:
    type: scalar
  fr:
    type: scalar
  session:
    type: scalar
hot_cap: 12
initial_status: inbox
key_style: dated
stale_after: 30d
statuses:
  inbox: open
  open: open
  fixing: open
  fixed-verified: terminal
  wontfix: terminal
  not-a-friction: terminal
  duplicate: terminal
---

The frictions of codescout: measured places where an agent loses calls, work or trust to a tool. File Claude Code and shared friction here. Client-specific findings go to [Codex](../codex/readme.md), [OpenCode](../../opencode/opencode/readme.md), or [Copilot](../../copilot-frictions/copilot/readme.md).

## What counts as a friction

Count is not friction: a gate that is obeyed on the next call is healthy teaching (`2026-08-15-tool-usage-investigation:TU-7`; [the gates judged healthy](../../../trackers/frictions/healthy-gates.md)). Admit an entry when one holds; say which:

- the agent repeats the same call after an error, needs three or more calls to recover, or never recovers;
- it routes around the tool (`run_command` sed, cat, grep);
- the error text is wrong or gives no hint, or the call succeeded but misled (a false zero, a truncated result);
- it passes a parameter the tool does not declare;
- the tool refuses what it should allow, or two tools disagree about one write;
- latency makes agents retry or give up.

## Rules for entries

1. Evidence or nothing: every number names its SQL or script, UTC window and corpus.
2. Cite the recovery: sample five rows or more and say what the next calls were.
3. A friction that is also a defect gets a bug file in `docs/issues/`; each cites the other.
4. A fix cites its entry in the commit message. `fixed-verified` needs a re-measurement by `scripts/friction-probe.py` with the commit SHA.

## Statuses and severity

`inbox`: one unmeasured observation, filed by `note`. `open`: admitted, has an `FR-N`, meets the rules. `fixing`: names the branch. `not-a-friction`: measured, and recovery is healthy. `wontfix` and `duplicate` (names the other key) say why. Severity is recovery cost, anchored in [the template](../../../trackers/frictions/entry-template.md).

## Verbs

- `note` attaches your session's failed calls of the last 30 minutes and lists up to three look-alikes. `--tag <t>` says where (`system`: a script or OS friction; [known tags](../../../trackers/frictions/entry-template.md)).
- `admit <key>` refuses until the body has `**Query:**`, `**Window:**`, `**Corpus:**` and `**Recovery sample:**`, laid out in the template.
