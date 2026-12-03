---
anchors:
- src/librarian/tools/create.rs#call sha256:730651dd074b7a22666281ba11cdb350a101aecb59a66f93e1aecee34bc83759
- src/librarian/tools/find.rs#call sha256:376b2f73eba351a8a0e9466130b5e3f2306dc8fdaad52910ce6fc1285b3db251
- src/librarian/tools/find_derived.rs#DerivedPage/index_summary sha256:44fe7618ff373bc8185441ed026c988af463d5679b19523bf114c41f641fef34
- src/librarian/tools/artifact.rs#impl Tool for Artifact/description sha256:3c72adf27493f9065ba80ce1921cea67d36052cb0dc00fdd62f8b6db024e63e0
---

# Librarian Progressive Disclosure & Tracker Terminology

**Date:** 2026-05-03
**Status:** approved

## Goal

Close two gaps in the librarian tool surface:

1. **Cold-start orientation** — an LLM calling `artifact` for the first time has no idea how many
   artifacts exist, what kinds are in play, or that trackers are special. There is no load info.
2. **Tracker/artifact terminology** — "create a tracker for X" is natural user language, but the
   mapping to `kind=tracker` + `librarian(tracker_design)` prerequisite lives only in
   `server_instructions.md`, not in tool descriptions or response hints.

## Changes

### 1. `artifact` tool description

The description carries one sentence on trackers:

> A tracker is a kind=tracker document that may carry an augmentation (a persistent prompt); call
> librarian(tracker_design) before creating one.

**File:** `src/librarian/tools/artifact.rs`
`impl Tool for Artifact / description`

---

### 2. `doc(find)` — index summary on cold call

**Trigger:** `find` called with none of: `filter`, `semantic`, `kind`, `status`, `augmented`
set (and no top-level `rel_path`, which is lifted into the filter) — the natural "what's here?"
orientation call. `scope` does not count as a narrowing param and does not suppress the summary.

**Inject** into the response alongside the normal `items` array:

```json
"index": {
  "total": 12,
  "by_kind": { "tracker": 3, "plan": 4, "spec": 5 },
  "augmented": 3
}
```

- `total` — count of the documents of the derived index that the page's filter matches in the
  active scope (archived and superseded hidden, as on the page)
- `by_kind` — map of kind → count, scoped same as `total`
- `augmented` — count of those documents whose committed sidecar gives a prompt

**File:** `src/librarian/tools/find.rs` (`call`); the summary is
`src/librarian/tools/find_derived.rs` `DerivedPage::index_summary`.

**Why not always:** Focused finds (filtered, semantic) don't need the summary. Cold finds are
the orientation moment — that's when the summary pays off.

---

### 3. `doc(create, kind=tracker)` — hint

When `create` makes a `kind=tracker` document (`create` refuses `augment`, so it never carries
one):

- **Do not fail.** Creation proceeds normally.
- **Append to response** a `tracker_hint` that sends the caller to `librarian(tracker_design)`
  and, for a refresh prompt, to declare `expects_augmentation: <sidecar>` in the frontmatter and
  commit that file.

**File:** `src/librarian/tools/create.rs` (`call`)

---

### 4. `server_instructions.md` — augmentation + tracker 2-liner

In the "When to use artifact tools" block, after the entry-point line (currently line ~160),
add:

> Artifacts can carry **augmentation** — a persistent prompt that auto-refreshes their body as
> the codebase evolves. **Trackers** (`kind=tracker`) are the canonical augmented artifact:
> living documents for issue lists, ADR logs, experiment records, and similar multi-entry state.

**File:** `src/prompts/server_instructions.md`

---

## What does NOT change

- `tracker_design` workflow — unchanged; the hint in `create` points to it
- `librarian(context)` — unchanged; still the "orient by topic" call
- `artifact_augment` — unchanged
- `ONBOARDING_VERSION` — no bump needed; only `server_instructions.md` changes (live on next connect)

## Testing

- Unit test (`find_derived_tests.rs`): a cold call (no params) returns the `index` field; a focused call (with a filter) does not
- Unit test in `create.rs`: `kind=tracker` returns `tracker_hint`; another kind does not
- Existing tests must continue to pass unchanged
