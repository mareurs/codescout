---
kind: box
title: System
summary: 'The memory of codescout as a running system: the scripts that read its state, and how to debug and measure it.'
---

# System

The memory of codescout as a running system: what its stores, servers and sessions say, the scripts that read that state, and how to debug and measure it. It is kept apart from the development of this repository, which lives in the five default boxes. The model is the box of the same name in the overseer repository ([[overseer/2026-12-12-a-system-box-the-memory-of-the-overseer-itself-how-it-works]]).

## What goes where

- **`system/recipes`:** a script that answers one question about codescout as it runs: what a tool costs, what a store holds, what the servers do.
- **`system/debug`:** a script, query or procedure that answered a debugging or measurement question, and the pitfalls of such a measurement.
- **Not here:** a bug or a gap (`quality`), a decision (`knowledge/adr`), a probe of a box (`<box>/probes`), a plan or what a step left open (`runtime`).

No part of codescout reads this box on its own yet. A reader comes when a part needs a lesson from it, as a short digest, never the whole box.
