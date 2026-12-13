---
kind: entry
status: open
title: 'Metadata first, content on request: a read without its detail argument returns the map'
codescout: has
created: 2026-12-13
entry_kind: pattern
layer: disclosure
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: none
retrieved: 2026-12-13
source: claude-artifacts/get_artifact, list_files, read_comments, guide
status_since: 2026-12-13
surface: tool-description
---

**Valid:** dated 2026-12-13

**Quote:** `get_artifact`: "Read an artifact's current state without its content". `read_comments`: "Without thread: every thread, each with its first comment only, its comment count and where it sits on the page". `guide`: "With no topic it lists the topics."

**Pattern:** progressive disclosure. The cheap call returns names, sizes and counts; the agent asks for one item by name. Each list call names the argument that opens an item.

**codescout:** has. `docs/PROGRESSIVE_DISCOVERABILITY.md` is the design rule. `read_file` on markdown returns the heading map by default (its schema: "Markdown: heading map by default; heading=/headings= for a section"); `symbols(path)` returns an overview without bodies.
