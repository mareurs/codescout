---
id: 259132d14f2b0f00
kind: bug
status: fixed
title: 'BUG: docs/architecture/ is in neither present_tense_surfaces'' inclusion list nor its exclusion rationale'
tags:
- cluster/guard-narrower-than-its-name
claimed_at: 2026-09-06
claimed_by: 4a2f34f7-0669-487d-9ce9-39b77881642f
---

## Summary

`present_tense_surfaces()` in `tests/doc_tool_refs.rs` enumerates the doc surfaces whose tool calls
must name live tools. It walks `docs/manual/`, `src/prompts/guides/`, and seven named files.
**`docs/architecture/` is in neither the inclusion list nor the documented exclusion rationale** — it
falls through silently. `docs/architecture/augmented-artifacts.md` currently carries **10 dead-tool
call sites** in present tense, and CLAUDE.md directs readers there as authoritative.

## Symptom (Effect)

A present-tense architecture reference prescribes calls to tools that no longer exist, and the gate
named `a_documented_call_names_a_live_tool` is green.

## Reproduction

At `93fd8deb` on `tool-collapse`:

```
grep -nw 'artifact_refresh\|artifact_augment\|artifact' docs/architecture/augmented-artifacts.md
```

Live call syntax at `:213` (`artifact_refresh(action="gather", id)`) and `:253`; six
`artifact_augment(...)` forms; tool-surface lists at `:11` and `:355`; plus stale
`artifact(update, ...)`. Then read `tests/doc_tool_refs.rs:246-280` and confirm `docs/architecture/`
appears in neither the walk nor the exclusion comment.

Measured 2026-09-02 by the Opus task review of `f7b7ff33`.

## Environment

Branch `tool-collapse` at `93fd8deb`. The scope list is shared with `experiments`; the *staleness* is
branch-local, since Tasks 1–6 are what renamed and deleted the tools named in that file.

## Root cause

`present_tense_surfaces()` is an **enumerated allowlist**. Its doc-comment explains why certain
directories are excluded — `docs/issues/`, `docs/plans/`, `docs/superpowers/`, archives — on the
sound principle that a historical record *should* name the tools that existed when it was written.

`docs/architecture/` is not in that rationale. It is not deliberately excluded and not included; it
simply never came up. So the exclusion list, which exists to make the scope decisions legible,
**documents the reasoning for every directory except the one that is wrong**.

That is the sharp edge: a reader auditing coverage reads the exclusion comment, finds it thoughtful
and complete-looking, and has no prompt to ask which directories appear in *neither* list.

## Why `IC-14` and how it differs from its two siblings

The guard's name states the property — *a documented call names a live tool* — and its
implementation covers an enumerated subset. Three open bugs now share that class on three different
axes, and they are **not** re-files of each other:

| bug | what narrows | fix |
|---|---|---|
| `e6ea7afb0a815564` | a *citation filter* inside a scanned file (`!c.tool.contains('_')`) | change the filter |
| `6ed22167cef9d224` | *file type* — every scanner is markdown-scoped, prose moved into YAML | add a YAML reader |
| this one | *directory enumeration* — a markdown dir in no list | add the directory |

Same class, three mechanisms, three independent fixes. Filed separately for that reason.

## Evidence

### The file is authoritative, not incidental

`CLAUDE.md` § *Docs* points readers at `docs/architecture/` for component details. A stale call there
is read as instruction, which is the same property that makes `docs/augmentations/*.yaml` worse than
ordinary staleness — except this one is prose a human reads rather than a prompt a model consumes.

### A plain tool list is invisible even where the gate does reach

`:11` and `:355` are tool-surface *lists*, not call forms. `doc_tool_refs`' regex anchors on
`tool(param=`, so a list of bare names carries nothing to match — meaning adding the directory to the
walk would catch `:213` and `:253` but **not** `:11` or `:355`. Say so in the fix rather than
declaring the directory covered.

## Hypotheses tried

1. **Hypothesis:** `docs/architecture/` is deliberately excluded as historical, like `docs/plans/`.
   **Test:** read the exclusion rationale in `present_tense_surfaces()`.
   **Verdict:** rejected — it names four other paths and not this one.
   **Evidence:** § Root cause.

2. **Hypothesis:** this is a re-file of `6ed22167cef9d224`.
   **Test:** compared root causes — that bug's mechanism is "every scanner is markdown-scoped".
   **Verdict:** rejected. These files *are* markdown; the gap is directory enumeration, and the fixes
   do not overlap.
   **Evidence:** § Why `IC-14`.

## Fix

1. **Add `docs/architecture/` to `present_tense_surfaces()`**, and expect it to red immediately on
   `:213` and `:253` — that RED is the acceptance criterion, not a problem to route around.
2. **Repair the file's call sites** once the collapse programme's renames have settled. Doing it
   before Task 13 means doing it twice.
3. **Record what the addition does not reach** — the bare tool lists at `:11` and `:355`. A directory
   added to the walk is not the same as a file made correct, and conflating them is how this class
   keeps recurring.

**Done 2026-09-06, and item 1's acceptance criterion was UNREACHABLE by the time it was actioned.**

The plan says *"expect it to red immediately on `:213` and `:253` — that RED is the acceptance
criterion, not a problem to route around."* Both lines had been repaired by the collapse programme's
own sweep: `:213` now reads `doc(action="gather", id)` and `:253` `doc(action="gather") →`. The file
carries **28** anchored calls, every one naming a live tool. So the 10 dead call sites this bug
counted were **0** at fix time — the failure mode that fails *green*, where the change compiles, the
gate passes, the diff is clean and nothing says the fix did nothing.

**So wiring was proved by mutation, not by the suite.** Planted
`` `artifact_augment(id="x")` `` in `docs/architecture/companion-plugin.md`, ran the gate, watched
`a_documented_call_names_a_live_tool` fail naming that exact file and line, then reverted and
confirmed the revert clean. A green suite after the addition is the identical output of an addition
that never took effect.

**And the mutation run caught a real defect nobody planted** — the directory addition earning itself
on its first execution:

```
docs/architecture/augmented-artifacts.md:75
  `doc(params=` — doc has no such parameter.
```

An unclosed brace in `augment={prompt: ..., params=...)` makes the extractor read `params=` as a
top-level argument of `doc`. Line 210 of the same file already carried the correct form, so the
document disagreed with itself. Fixed in the same commit.

**Item 3 is discharged in the code, not here.** `present_tense_surfaces()`'s doc-comment now records
that the addition red on a *parameter* finding rather than the predicted *name* findings, and that a
pre-check for retired names under the directory returned none — sound, and still misleading, because
these two tests ask two different questions and a survey of one says nothing about the other. The
bug's own note stands: a directory added to the walk is not the same as a file made correct.

Item 2 needed no work; the call sites were already repaired.

Fix SHA: `1f982a34f0a2371fd92d233f4aedf576c29f5c31`
Patch-id: `c2ae9f523f258d1175f9704ff9a478cd7ff63aba`

## Tests added

None yet. Acceptance is an **observed RED**: with `docs/architecture/` in the walk and the file
unrepaired, `a_documented_call_names_a_live_tool` must fail naming `artifact_refresh`.

## Workarounds

Treat `docs/architecture/` as unverified when reading it for current tool syntax. The authoritative
surfaces are the schema and `get_guide("librarian")`.

## Resume

Add `docs/architecture/` to `present_tense_surfaces()`' walk and confirm the expected RED before
touching the prose. Then audit the rest of `docs/` for directories in neither the inclusion list nor
the exclusion rationale — this bug is one instance and the enumeration was never a closed set.

## References

- Found during the Opus task review of `f7b7ff33` (Task 6 of the tool-surface-collapse plan),
  2026-09-02, as review finding I3.
- Siblings in the same class, different mechanisms: `e6ea7afb0a815564`, `6ed22167cef9d224`.
- `docs/trackers/ledgers/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md` — a gate that is silent about a
  directory it never walked is a negative result that does not name its scope.
