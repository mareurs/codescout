---
kind: collection
title: Rules in force
commit: new-entries
entry_kinds:
- rule
fields:
  paths:
    type: list
initial_status: active
key_style: dated
lifetime: ledger
statuses:
  active: open
  superseded: terminal
template: constitution
template_version: 1
---

# Rules in force

Rules the agent must follow, whatever the task. A hook enforces each one, so a rule here is not advice: it is phrased tightly enough that a hook can act on it without judgement.

## Rules

- A temporary rule is two lines, with no reason and no person's name: this repository is public. A rule with no end belongs in `CLAUDE.md`. At most 5 active rules.
- `**Until:**` names the end: `the operator closes this rule`, or `<date>` or `<entry key> is closed`, each followed by `, then ask the operator and keep the rule until they answer`.
- Only the operator ends a rule: `codescout box constitution close <entry> superseded --text reason -`.

## Entry template

**Rule:** <one sentence the hook can show>
**Until:** <the end>
