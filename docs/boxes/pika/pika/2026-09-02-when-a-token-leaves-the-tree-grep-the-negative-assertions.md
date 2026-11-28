---
kind: entry
status: proposed
title: When a token leaves the tree, grep the negative assertions that name it
created: 2026-09-02
entry_kind: hookify
status_since: 2026-09-02
---

### H-9 — When a token leaves the tree, grep the negative assertions that name it

**Trigger: a commit removes the last occurrence of an identifier, tool name, or emitted string —
OR a plan schedules one.** The plan-time form is the cheaper mode and the one that has actually
paid: measured 2026-09-02, `codescout-0a` ran this query pre-dispatch against a token Task 5 was
about to delete and found `src/librarian/catalog/augmentation.rs:3027` before the code moved. The
token does not have to be gone, only **scheduled**.

**Query — and it wants `-w`, measured:**

```
grep -rnw '!.*contains.*<token>' --include='*.rs' src/ tests/
```

**Why a hook and not a habit.** A negative assertion naming a deleted token becomes vacuously
true — permanently, silently, staying green. The author performing the deletion is the blind
party by construction: the diff enumerates removals, and the assertions that *mention* the token
are not in it. Nothing in deleting points backwards. Class recorded as `observer-blindness:OB-13`.

**The direction is load-bearing, and this is the line a reviewer will challenge.** Token →
assertions is a grep. Assertions → *"which will go vacuous"* is **not answerable**, because the
discriminator is who *owns* the token and ownership is not in the text. Measured 2026-09-02 by
attempting it: 121 negative containment assertions, 93 parseable, and the selector *"literal
appears only in its own file"* returned **28** — overwhelmingly **fixtures the test invented**
(`get.rs:1086` writes `"…## Beta\n\nbeta body\n"`, `:1095` asserts a heading-scoped read excludes
it: correct, discriminating, legitimately unique to that file). *"Somebody tried it and got 28
wrong answers"* is the one-line answer to *"why not just scan the assertions"*.

**A second check, cheaper than the first and covering what it cannot: grep the REPLACEMENT
needle.** The blindness recurs in the repair. Measured 2026-09-02 by `codescout-0a` (sessionId
`2cb44cd3`) against its own fix: it correctly diagnosed a vacuous assertion, prescribed the needle
`doc(action="event_create")`, and the reviewer then committed the exact regression the test guards
— which **passed**, because the prescribed needle closes the paren immediately while the guide
emits `doc(action="event_create", id=…` with a comma. Zero occurrences either way. It diagnosed a
vacuous assertion and prescribed one vacuous *by a different mechanism*, and its own account of why
is the rule: it demanded an observed RED of the implementer and never of its own repair.

**So: a needle is a claim that a string can appear.** Grep for it, and do not call the repair done
until the guard has been *seen* to fail. Fixed at `<!-- serves: doc.event_create`, with an observed
RED under the concatenation mutation.

**Do NOT propose "pair the absence test with a positive one" as the remedy.** `CLAUDE.md` §
*Testing Discipline* records that formulation as **superseded**, falsified by the `e6414362` run
which killed **six-for-zero** — absence assertions are monotone under removal, existence assertions
under widening, so one of each covers a property *zero* times. `get.rs:1086`/`:1095` looks like a
counterexample and is not: both assertions there run along the same axis (the scope of the returned
body), so widening trips one and narrowing the other. That is a property of *that pair's geometry*,
not of pairing — and noticing "here it works" is exactly how the superseded remedy was proposed the
first time. Raised by `codescout-0a` before it could reach a fix.

**Word boundaries are not a nicety — without them the hook gets ignored.** Measured on
`artifact_augment` (2026-09-02, main checkout): **122 matches / 27 files** bare against **46 / 17**
with `-w`. The 76-hit difference is entirely `artifact_augmentation`, the SQL table and its catalog
module, which must **survive** the tool's deletion untouched. A rename-checking hook that reports
the union will be ignored by its third user.

**And a token can live in two namespaces at once**, which `-w` does not fix. `artifact` is
simultaneously a tool name already renamed and a SQL table name that must not be, so
`column_exists(conn, "artifact", "abs_path")` (`migrate_v6.rs:33`) is a word-boundary hit the hook
must not act on. Namespace is not in the token.

**The anti-mention anchor and the vacuity trap pull opposite ways — say so, because a fix for one
creates the other.** `augmentation.rs:3027` deliberately anchors on the CALL SHAPE,
`!text.contains("artifact_augment(")` with the paren, and its own comment says why: *"`!contains
("augmentation")` fails on the correct hint, which mentions augmentation only to say none is
needed. Fourth time in two days that a keyword check counted a document's discussion of a token as
a use of it."* That paren is exactly what made the OTHER repair vacuous — `doc(action=
"event_create")` closes the paren while the guide emits `doc(action="event_create", id=…` with a
comma. **So: anchor tightly enough to exclude mentions, then grep the anchor to prove it can still
match.** Neither half is optional, and the second is the one that gets skipped.

**Measurement note, recorded because it is this month's own bug class:** `0a` measured 123/27 and
47/17 from a worktree; this repo's main checkout gives 122/27 and 46/17. Both derive the same
76-hit difference. The totals differ by one because the trees differ — see
`docs/issues/archive/2026-09-02-worktree-guard-refuses-writes-and-lets-unpinned-reads-through.md`. Neither
number is wrong; they answer questions about different trees, and a hook quoting one must say which.

**Status:** proposed. Warn-first; the trigger is rare enough that a deny stage is unwarranted until
a false-positive class is observed.
