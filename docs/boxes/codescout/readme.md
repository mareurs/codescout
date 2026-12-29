---
kind: box
title: Codescout
summary: 'Skill and hook logs, and an agent''s own codescout tool use (not tool defects: those go to quality).'
---

# Codescout

Logs written by codescout skills and hooks, and patterns of how agents call codescout tools. A defect, regression or friction of a codescout tool itself does not go here: file it in `quality/frictions` or `quality/bugs`.

- `pika`: what an agent did wrong with codescout tools ("Should have called") and `hookify` rules from repeated misuse, never defects of the tools themselves (`quality/frictions`).
- `tool-usage-patterns`: cross-session patterns and measurements of how agents call codescout tools.
- `miner`, `recon`, `hygiene`, `prompt-hamsa`: logs written by their skills and hooks.
