---
kind: entry
status: done
title: the gate selects by PATH and the task framing assumed STATUS, so "classify them properly" would have put defect classes on six closed bugs
closed: 2026-09-11
created: 2026-09-11
entry_kind: friction
status_since: 2026-09-11
archived: 2026-11-30
---

## F-6 — the gate selects by PATH and the task framing assumed STATUS, so "classify them properly" would have put defect classes on six closed bugs

**Valid:** invariant

**Category:** self-friction

**Severity:** med

**Status:** fixed-verified

**Observed.** A merge landed 8 bug files under `docs/issues/` with no `cluster/` tag, reddening
`every_open_bug_file_declares_one_known_defect_class`. Three sessions independently described
the population as *"8 untagged open bugs"*, and the operator, given that framing, chose to
classify them properly. Reading the test rather than its failure message:

```rust
// tracked_open_bug_files()
p.strip_prefix("docs/issues/").is_some_and(|rest| {
    !rest.contains('/') && rest.ends_with(".md") && rest != "_TEMPLATE.md"
})
```

It selects by **path** — anything directly under `docs/issues/`, never reading `status:`. Six
of the eight were `status: fixed`, closed 2026-08-19, and simply never archived. Only two were
open.

**The cost of acting on the framing.** Tagging all eight would have assigned defect classes to
six closed bugs, inflating the counts that class promotion reads — the precise outcome the
test's own failure message warns against, reached by following an instruction that said
*properly*. The correct action for those six was ARCHIVING, which removes them from the gate's
population entirely and needs no class at all.

**The generalisable shape.** A gate's failure message names the members it rejected and not
the predicate that selected them. *"open bug files with a bad defect-class declaration"* is
prose; `tracked_open_bug_files()` is the definition, and the word `open` in the message means
something different from the word `open` in the frontmatter of the files it lists. Everyone
downstream — three sessions and one operator — inherited the message's vocabulary and none
checked the selector.

**What actually caught it** was not suspicion of the framing: it was that the ids would not
resolve for a catalog write, which forced reading the frontmatter, which showed `status:
fixed`. An accident of the write path, one step before six wrong tags.

**Cheap general remedy, offered not claimed:** when a gate names a population in prose, read
its selector before acting on the population — the same move § *Observer Blindness* already
prescribes for a coverage ratio, applied to a membership predicate instead of a count.

**Rests on:** `tests/issue_clusters.rs` `tracked_open_bug_files()`; the eight files'
frontmatter as merged; `e4262c97`.

**Index row:** | F-6 | 2026-09-11 | med | self-friction | fixed-verified | the gate selects by PATH and the task framing assumed STATUS, so "classify them properly" would have put defect classes on six closed bugs |
