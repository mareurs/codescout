---
kind: box
title: Context engineering
summary: 'Learn how a harness builds the context of its agents, from Claude Code and its tools, and turn it into rules for codescout.'
---

# Context engineering

A learning sphere: one unit that learns how a harness builds the context of its agents, and turns what it learns into rules for codescout. The model is the box of the same name in the overseer repository ([[overseer/2026-12-12-a-learning-sphere-one-self-managed-box-that-captures-live]]).

## The loop

1. **Capture:** a pattern noted live, in a session, with the exact text that shows it → `claude-patterns`.
2. **Mine:** scripts distil patterns from tool descriptions and transcripts. None yet; each comes as an own verb in a `scripts/` folder.
3. **Validate:** a check of what codescout does today, at the code; the operator's mark is the last gate.
4. **Promote:** a validated pattern becomes a rule or a change; `promoted_to` names where. A pattern codescout lacks becomes an `idea` in `knowledge/horizon` (operator, 2026-12-13); several patterns with one contract become one idea.

## Collections

- `claude-patterns`: how Claude Code and the tools it carries build context: a tool description, a server instruction, a response shape, a system reminder. One pattern per entry, with codescout's status.

## Not here

The map of the texts that a codescout agent reads (`knowledge/context-map`), measured research on other harnesses (`knowledge/harnesses`), a codescout tool friction (`quality/frictions`), a decision (`knowledge/adr`).
