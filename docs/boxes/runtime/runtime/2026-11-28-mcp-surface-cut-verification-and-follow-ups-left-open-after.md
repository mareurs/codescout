---
kind: entry
status: open
title: 'mcp-surface-cut: verification and follow-ups left open after steps 1-2'
created: 2026-11-28
entry_kind: note
log:
- '2026-11-28 open created codescout:6abd98ad-82c2-47cb-8a70-67e2ecbdc85d'
status_since: 2026-11-28
topics:
- mcp-surface
---

Commits 39a641d81 (librarian leaves tools/list, door runs it) and b76452b24 (library becomes workspace actions libraries/register_library) are on experiments. Not run: clippy with --features local-embed (with-slot.sh refused, disk pool over budget), default-features nextest lane, doc tests, Python lane, full gate.sh. probe_tool_surface.py not re-run, so the saving (estimated ~9000 of 35182 chars) is unmeasured. Open: (1) the cut applies only where [librarian] doc_over_mcp=false (codescout); a global cut needs a default flip, undecided. (2) symbol_at and onboarding stay: symbol_at gives hover/definition no other tool gives. (3) the param-probe test for library was dropped and not ported to workspace (name/language keys). (4) stale comment mentioning library in src/tools/mod.rs ~line 40. (5) tests/test_probe_mechanism_tools_registry.py frozen snapshot still lists library. (6) Availability::RequiresLibraries and has_libraries are now unused by tools.
