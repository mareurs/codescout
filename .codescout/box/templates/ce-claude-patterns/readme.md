---
box: context-engineering
collection: claude-patterns
lifetime: ledger
singleton: false
summary: "how Claude surfaces build an agent's context: one pattern per entry, a quote, what codescout does"
version: 1
commit: new-entries
entry_kinds:
- pattern
- anti-pattern
- question
fields:
  source:
    type: scalar
    required: true
  surface:
    type: enum
    values:
    - tool-description
    - tool-schema
    - server-instructions
    - guide
    - response-shape
    - system-reminder
  layer:
    type: enum
    values:
    - disclosure
    - contract
    - audience
    - policy
  codescout:
    type: enum
    values:
    - has
    - partial
    - missing
    - unverified
  retrieved:
    type: scalar
  marked_by:
    type: enum
    values:
    - operator
    - session
    - none
  promoted_to:
    type: scalar
hot_cap: 12
initial_status: open
key_style: dated
owner: operator
stale_after: 90d
statuses:
  open: open
  validated: open
  promoted: terminal
  dropped: terminal
  superseded: terminal
---

# {title}

How Claude Code and its tools and MCP servers build an agent's context: tool descriptions, responses, system reminders. One pattern per entry, shown by a quote, with what codescout does about it today.

## Kinds

- **pattern**: a way of building context that a Claude surface uses and codescout may reuse.
- **anti-pattern**: a way that a Claude surface warns against, or that failed.
- **question**: what we do not know yet, and what would answer it.

## Fields

- `source`: the surface and the tool, e.g. `claude-artifacts/edit_version`, `Claude Code/Read`.
- `surface`: where the text lives: `tool-description`, `tool-schema` (a parameter's description), `server-instructions`, `guide`, `response-shape`, `system-reminder`.
- `layer`: `disclosure` (what enters the context, and when), `contract` (what a call may do), `audience` (who reads the result), `policy` (when to call at all).
- `codescout`: `has`, `partial`, `missing`, or `unverified`. Any value but `unverified` names its evidence in the body: a path, a symbol, a schema line or a command.
- `retrieved`: the date the quote was read. Tool texts change.

## When to write one

At the moment you see it. First run `codescout box context-engineering/claude-patterns find "<words>"`; if an entry fits, add your quote to its body.

## How

```
codescout box context-engineering/claude-patterns add --kind pattern --title "<the pattern as a rule>" \
  --source "<surface>/<tool>" --surface tool-description --layer contract --codescout missing \
  --retrieved YYYY-MM-DD --text body - <<'EOF'
**Valid:** dated YYYY-MM-DD

**Quote:** the exact text, copied.

**Pattern:** what it does, and why it works for an agent.

**codescout:** what codescout does today, with the evidence.
EOF
```

## Check the quotes

Quotes decay when a tool text changes. Record one client's requests with `~/agents/llm-proxy/scripts/capture_tool_schemas.py serve --dir <capture>` (keep the capture out of the repository), then run `codescout box context-engineering/claude-patterns snapshot <capture> [--since <older capture>]`. Its docstring defines the verdicts. Re-read the tool of a `changed` entry, and `supersede` it when the text moved. Write `source` as `<server>/<tool>, <tool>; <server>/<tool>` for the check.

## Statuses and the gate

- `open`: noted.
- `validated`: the operator marked it, and `marked_by` is `operator`. Only the operator's mark moves an entry here. A session never sets `validated` or `marked_by: operator` on its own.
- `promoted`: it became a rule or a change; `promoted_to` names where. A pattern codescout lacks becomes an `idea` in `knowledge/horizon` (operator, 2026-12-13): file the idea, set `promoted_to` to `knowledge/horizon/<key>`, add a `**Promoted to:** [[<key>]]` body line, then `close <entry> promoted`. Several patterns with one contract become one idea.
- `dropped`: not worth keeping; the reason says why.
- `superseded`: the tool text changed; the new entry replaces it.
