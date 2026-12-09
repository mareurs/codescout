---
kind: entry
status: recorded
title: 'T-30: `symbols(include_body=true)`''s rendered indentation copied straight into `edit_code`'
closed: 2026-11-25
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 recorded created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-30
**Tool:** symbols
**Verdict:** legitimate
**Summary:** Verdict recorded verbatim as 'legitimate, shape-mismatched'. Twice in one session, copied a symbol's body as shown by symbols(include_body=true) into an edit_code call reproducing it — once a doc-comment block, once a whole function body via action='replace'. Both writes succeeded and were syntactically valid Rust but carried one extra indent level relative to the file's actual bytes, caught only by cargo fmt --check immediately after and never by inspection. The failure is silent at write time, the same shape as [[2026-11-25-t-29-two-overlapping-read-file-ranges-stitched-as-if:T-29]]: a reconstruction of what a tool *displayed*, mistaken for the file's bytes. symbols is a pretty-printer (consistent, readable indentation for humans scanning many symbols at once); it was never a promise that the returned whitespace matches the source file's own. Recurring twice in one session on two different symbols argues the pattern rather than a fluke. Ideal: for a whole-symbol edit_code replace/insert that reproduces multi-line content, verify indentation against a raw byte read (read_file(..., force=true)) before writing, or treat cargo fmt as a mandatory mechanical follow-up rather than an optional gate check run later.
**Prompt gap:** symbols' include_body=true documentation ('pass include_body=true for the full source') carries no caveat that the returned indentation is a display rendering, not verified byte-identical to disk — the same class the reconnaissance skill already names generically ('a rendered read is evidence about content, not about bytes'), but symbols' own surface does not point a reader there for this specific case.

### T-30 — `symbols(include_body=true)`'s rendered indentation copied straight into `edit_code`

**Tool:** `symbols(name_path=..., include_body=true)` → `edit_code(action="replace"/"insert", body=...)` — **verdict: legitimate, shape-mismatched**

Twice in one session, copied a symbol's body as shown by `symbols(include_body=true)` into
an `edit_code` call reproducing it (once a doc-comment block, once a whole function body via
`action="replace"`). Both times the write succeeded — syntactically valid Rust — but carried
one extra indent level relative to the file's actual bytes, caught only by `cargo fmt --check`
immediately after, never by inspection.

**Why it is worth an entry:** the failure is silent at write time, same shape as [[2026-11-25-t-29-two-overlapping-read-file-ranges-stitched-as-if:T-29]] — a
reconstruction of what a tool *displayed*, mistaken for the file's bytes. `symbols` is a
pretty-printer (consistent, readable indentation for humans scanning many symbols at once);
it was never a promise that the returned whitespace matches the source file's own. Recurring
twice in one session, on two different symbols, argues the pattern rather than a fluke.

**Ideal:** for a whole-symbol `edit_code` `replace`/`insert` that reproduces multi-line
content, verify indentation against a raw byte read (`read_file(..., force=true)`) before
writing, or treat `cargo fmt` as a mandatory mechanical follow-up to any such call rather than
an optional gate check run later.

**Prompt gap:** `symbols`' `include_body=true` documentation ("pass include_body=true for the
full source") carries no caveat that the returned indentation is a display rendering, not
verified byte-identical to disk — the same class the reconnaissance skill already names
generically ("a rendered read is evidence about content, not about bytes"), but `symbols`'
own surface doesn't point a reader there for this specific case.
