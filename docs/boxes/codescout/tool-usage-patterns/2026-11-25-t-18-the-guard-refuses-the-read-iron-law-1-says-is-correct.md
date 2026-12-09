---
kind: entry
status: recorded
title: 'T-18: The guard refuses the read Iron Law 1 says is correct'
closed: 2026-11-25
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 recorded created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-18
**Tool:** read_file
**Verdict:** legitimate
**Summary:** read_file(path, start_line, end_line) on source was refused twice in one session with 'source range overlaps named symbol(s)' — on a 27-line slice of a method and a 95-line slice of a test module; force=true returned both exactly. Of 244 refusals carrying arguments (July onward): 97 small slices (<=40 lines), 84 file-head reads (start_line <= 5) of which 69 stop by line 60, 56 medium, 7 large. The head reads are unambiguous — lines 1-20 is the canonical 'show me the imports' read that Iron Law 1 names as permitted, refused because a mod or struct begins inside it, and symbols cannot substitute because it is a definition projection that does not return imports/use/package (iron-laws-detail.md:12-16). But the guard is healthy for the larger population and that is worth recording so nobody relaxes it wholesale: traced sequences show agents refused a blind line range going on to fetch the exact symbols they wanted by name. One guard, two populations — healthy for symbol-body reads, structurally wrong for non-definition text. NOTE: no **Verdict:** line in the section.
**Prompt gap:** On roughly 28% of refusals the hint's primary suggestion (symbols) is structurally incapable and force=true — the only thing that works — is offered second. The 'same-tool recovery' metric also mis-scores the healthy population as failure, because the correct answer there is a different tool.

### T-18 — The guard refuses the read Iron Law 1 says is correct

`read_file(path, start_line, end_line)` on source was refused twice in one session with *"source
range overlaps named symbol(s)"* — on a 27-line slice of a method and a 95-line slice of a test
module. `force=true` returned both exactly.

The corpus makes the shape precise. Of 244 refusals carrying arguments (July onward): 97 small
slices (≤40 lines), **84 file-head reads** (`start_line` ≤ 5) of which **69 stop by line 60**, 56
medium, 7 large. The head reads are unambiguous:

    read_file("src/librarian/catalog/mod.rs",     1, 20)   refused
    read_file("src/librarian/workspace.rs",       1, 20)   refused
    read_file("src/librarian/current_project.rs", 1, 30)   refused

Lines 1–20 is the canonical *"show me the imports"* read — named in Iron Law 1 as permitted — and
it is refused because a `mod` or struct begins inside it. For these, `symbols` **cannot**
substitute: `iron-laws-detail.md:12-16` states it is a definition projection that does not return
imports/`use`/`package`. So on ~28% of refusals the hint's primary suggestion is structurally
incapable, and `force=true` — the only thing that works — is offered second.

**But the guard is healthy for the larger population,** and that is worth recording so nobody
relaxes it wholesale. Traced sequences show agents refused a blind line range going on to fetch the
exact symbols they wanted, by name:

    ERR  read_file("src/embed/ast_chunker.rs", 2076, 2189)
      N1 symbols(name="tests/split_file_rust_populates_metadata_headers", include_body=true)  ok
      N2 symbols(name="tests/inner_method_signature_skips_doc_comments", include_body=true)   ok

That is the guard working as designed — and the "same-tool recovery" metric scores it as a failure,
because the correct answer is a *different* tool. One guard, two populations: healthy for
symbol-body reads, structurally wrong for non-definition text.
