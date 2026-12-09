---
kind: collection
title: Copilot frictions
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
hot_cap: 12
rank:
- "-severity"
initial_status: inbox
key_style: dated
lifetime: ledger
stale_after: 30d
statuses:
  inbox: open
  open: open
  fixing: open
  fixed-verified: terminal
  wontfix: terminal
  not-a-friction: terminal
  duplicate: terminal
template: client-frictions
template_version: 1
---

# Copilot frictions

File codescout, plugin, hook and skill friction specific to GitHub Copilot. Record the client surface and version, the exact observation or reproduction, and the recovery or impact. Search for an existing entry before filing. Use the core `add` verb to file an observation in the inbox.

The general codescout frictions collection holds Claude Code and shared findings.
