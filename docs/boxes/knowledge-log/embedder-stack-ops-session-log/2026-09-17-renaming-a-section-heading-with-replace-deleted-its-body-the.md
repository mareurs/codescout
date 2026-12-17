---
kind: entry
status: done
title: Renaming a section heading with `replace` deleted its body; the shrink guard is whole-file and cannot see a single-section wipe
closed: 2026-12-17
created: 2026-09-17
entry_kind: friction
log:
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## F-10 — Renaming a section heading with `replace` deleted its body; the shrink guard is whole-file and cannot see a single-section wipe

**Valid:** dated 2026-09-17

**Observed:** Renaming a plan section's heading from `**NOT STARTED**` to
`**LANDED**` via `doc(action="update", patch={body_edits: [{heading: "<old>",
action: "replace", content: "### <new heading line>\n"}]})` **deleted the
section's 34-line body.** The file went 442 → 428 lines. No error, no warning,
no `replaced_subsections` notice — the call returned `{"updated": true}`.

**Cause:** `replace`'s `content` is the section's new body, and a body whose
FIRST LINE parses as a heading is taken as the replacement heading rather than
placed under the existing one. So content that is *only* a heading line yields a
section that is only a heading line. This is `CLAUDE.md` § *Parsers Over a
Namespace* holding exactly as written — *"content whose first line looks like a
heading deleting the heading it was replacing"* — which I had read in this same
session, three hours earlier, in the reload payload.

**Cost:** recovered from `git show HEAD:<path>` only because the section had
been committed 40 minutes earlier as part of `70ec79d5`. Had the plan been
uncommitted — the normal state of a plan being written — the 34 lines were gone,
and the catalog is not in git either.

**Why no guard fired:** the body-shrink guard compares **whole-file** totals.
A 34-line deletion inside a 442-line file is 7.7%, nowhere near the 50%
threshold, so the guard is structurally unable to see a single-section wipe. It
is an aggregate assertion about a per-member claim — § *Testing Discipline*'s
scope law, in a guard rather than a test.

**What to do instead:** there is no rename action. To change a heading, `replace`
with the new heading line **followed by the full existing body**, which means
reading the section first. `doc(get, id=…, heading=…)` then paste. The two-step
is not optional and nothing in the tool's surface says so.

**Rests on:** `doc` tool behaviour at `6d5cc540`; the shrink-guard threshold
documented in `get_guide("librarian")` § *The shrink guard*.

**Index row:** | F-10 | 2026-09-17 | high | data-loss | open | A heading-only `replace` silently wipes the section body — the shrink guard is whole-file, so a single-section wipe is 7.7% and invisible |

## Closed

Fixed in commit 2c72c6df0: a `replace` whose body is only a same-level heading now refuses to drop a non-empty section body unless `force` is set. The test `replace_with_only_a_same_level_heading_refuses_when_it_would_drop_a_body` names this entry. The installed binary refuses it (probed 2026-12-17).
