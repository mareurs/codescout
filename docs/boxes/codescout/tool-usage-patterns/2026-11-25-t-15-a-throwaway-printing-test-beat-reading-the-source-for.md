---
kind: entry
status: recorded
title: 'T-15: A throwaway printing test beat reading the source, for an internal pure function'
closed: 2026-11-25
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 recorded created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-15
**Tool:** run_command
**Verdict:** legitimate
**Session:** 2026-08-06
**Summary:** Instead of deriving what nodes_to_chunks emits from the source — which was open, short and readable — inserted a throwaway #[test] printing every chunk's line span, metadata and content and ran cargo test -- --nocapture. Two calls, then deleted. It contradicted the source-based prediction: the coalesce run's padding was a *leading* gap spanning lines 1-8 (the whole file prefix before the container, emitted because the recursion re-derives gaps against the whole source with prev_end reset to 0), a second pre-existing defect now archived as docs/issues/archive/2026-08-06-ast-chunker-recursion-duplicates-leading-gap.md. It also produced the exact assertion strings, leading whitespace intact, that seven new tests now pin.
**Prompt gap:** The rule exists but is scoped to the wrong things. The reconnaissance skill's Phase 1 says 'for tools / external APIs: read the actual response shape, not docs' and get_guide('project-activation-bootstrap') Phase 2 frames it the same way. The temptation is strongest for an *internal pure function*, precisely because the source is right there and reading it feels authoritative. Suggested widening: 'tools, APIs, and any function whose output shape you are about to assert on.' Paired with W-1 in docs/trackers/release-promotion-session-log.md.

### T-15 — A throwaway printing test beat reading the source, for an internal pure function

**Tool:** `run_command` · **Verdict:** legitimate · **Observed:** 2026-08-06.

Question: what does `nodes_to_chunks` actually emit when it decomposes a container?
Rather than derive it from the source — which was open, short, and readable — inserted a
throwaway `#[test]` printing every chunk's line span, metadata and content, and ran
`cargo test … -- --nocapture`. Two calls, then deleted.

**It contradicted the source-based prediction.** Reading the code, the coalesce run looked
padded by the container's trailing `}` gap. The dump showed the padding was a **leading**
gap spanning lines 1-8 — the entire file prefix before the container, emitted because the
recursion re-derives gaps against the whole `source` with `prev_end` reset to 0. That shape
was not predicted, and it is a second, pre-existing defect (now
`docs/issues/archive/2026-08-06-ast-chunker-recursion-duplicates-leading-gap.md`).

It also produced the exact assertion strings — `src/mystore.rs :: impl MyStore ::     pub fn build(&self)`,
leading whitespace intact — that seven new tests now pin. Guessed strings would have
needed a round-trip each to correct.

**Prompt gap.** The rule exists but is scoped to the wrong things. This skill's Phase 1 says
*"For tools / external APIs: read the actual response shape, not docs"*, and
`get_guide("project-activation-bootstrap")` Phase 2 says *"A claim about how a TOOL behaves
needs the call run once and the real output read — reading the source alone misses runtime
shape."* Both frame it around tools and external APIs. The temptation is **strongest** for an
internal pure function, precisely because the source is right there and reading it feels
authoritative. Suggested widening: *"tools, APIs, and any function whose output shape you
are about to assert on."* Paired with W-1 in
`docs/trackers/archive/release-promotion-session-log.md`.

**Valid:** dated 2026-08-06
