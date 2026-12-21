---
kind: entry
status: in-force
title: A prose pointer to a named section of another file is invisible to audit_doc_refs
anchors:
- src/librarian/tools/audit_doc_refs/resolver.rs sha256:de2191756933d092622c6fbff0e990f7704f8ee5b5a4db6eff077186fa62c4b4
created: 2026-11-26
entry_kind: gotcha
log:
- '2026-11-26 in-force created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
- '2026-12-21 in-force confirmed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
revisit_by: 2027-02-25
status_since: 2026-12-21
---

A reference in prose to a **named section of another file** ("the long form is the Measurement iron rule in `CLAUDE.md`") is none of the things `audit_doc_refs` checks: paths, symbols, line refs and links. It can dangle with no signal.

Measured: `docs/PROBES.md` promised "the long form, with the incident list, is the **Measurement** iron rule in `CLAUDE.md`" until 2026-08-30. No such rule existed in either `CLAUDE.md` on the machine. The project file has no *Measurement* section, and the global file has an `## Iron Rules` section with no *Measurement* rule and no incident list. The partial match was the danger: a reader who follows the pointer lands on a real `Iron Rules` section, finds nothing, and concludes they mis-remembered, which is a quieter failure than landing nowhere. The pointer sat in the page whose header says to start there before answering a question with a number, so a reader who did not follow it saw nothing wrong.

Rule: state the fact in place, or link the heading in a form the audit reads. Before you call such a pointer dangling, grep the literal word, then the heading forms.

## Reaffirmed

2026-12-21: Checked src/librarian/tools/audit_doc_refs/resolver.rs: resolve_ref still handles only FilePath, FileLine, FileSymbol, ModulePath, Link, and ArtifactId, not prose pointers to named sections.
