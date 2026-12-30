---
lifetime: ledger
singleton: true
summary: "rules the agent must follow, enforced by hooks; a rule with paths denies, one without is shown"
version: 1
entry_kinds:
- rule
fields:
  paths:
    type: list
statuses:
  active: open
  superseded: terminal
initial_status: active
key_style: dated
commit: new-entries
---

# {title}

Rules the agent must follow, whatever the task. A hook enforces each one, so a rule here is not advice: it is phrased tightly enough that a hook can act on it without judgement.

## Rules

- One entry is one rule. The title names it, and the body is the rule text the hook shows.
- `paths` is a list of globs (`**/solver/**`). With `paths`, a tool call on a matching path is denied (PreToolUse). Without `paths`, the rule is shown to the agent every turn (UserPromptSubmit).
- Only an `active` entry counts. Never delete a rule: `codescout box constitution supersede <old> --title T --text body -` files the new rule and closes the old one. The new rule does not take over `paths`: give them again with `'{"fields":{"paths":[…]}}'`.
- Advice ("prefer X", "consider Y") does not belong here. Put it in a memory or a regular box.
- `codescout constitution-check [--path <path>]` is the read the hooks run: path-scoped rules for a path, or global rules without `--path`. A linked worktree gets the rules of the main checkout.

## Entry template

**Rule:** <one sentence the hook can show>

**Why:** <what went wrong without it>

**How to apply:** <when it applies, and the exception if there is one>
