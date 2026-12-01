---
kind: entry
status: done
title: I cleared the proxy as a cause after checking only its response side, then blamed the API for a defect in our own request
closed: 2026-08-27
created: 2026-08-27
entry_kind: friction
status_since: 2026-08-27
archived: 2026-12-01
---

## F-37 — I cleared the proxy as a cause after checking only its response side, then blamed the API for a defect in our own request

**Observed:** 2026-08-27, testing whether Langfuse captures thinking text, so the
guide-injection study's blind spot could be closed.

**When:** After the llm-proxy streaming fix (`b01ee4c`) landed and the service
restarted. I measured, then concluded, then wrote the conclusion into three durable
documents.

**Expected:** Either thinking text appears (blind spot closes) or it does not, in
which case find out why.

**Got (measurement, accurate):** 150 Langfuse observations, 39 `thinking` blocks,
**0 with non-empty text**, signatures fully populated (524–3,988 chars). Token
accounting on one `claude-opus-5` session: 1,210 output tokens billed against 252
characters of returned text — ~95% of billed output never delivered.

**Got (conclusion, WRONG):** *"The API returns the signature, not the reasoning."*
I declared the blind spot irreducible and wrote that into
`llm-proxy:docs/issues/archive/2026-08-27-streaming-langfuse-output-drops-thinking-and-tool-use-blocks.md`,
codescout's `docs/boxes/quality/bugs/2026-11-22-guide-topics-are-atomic-nodes-in-a-graph-nobody-modelled-63.md`
and `docs/evals/2026-08-27-guide-injection-use.md`.

**Reality:** Two request-side causes, either sufficient alone, both in our own
request construction. Claude Code sends `anthropic-beta:
redact-thinking-2026-02-12` — a client-side terminal-UI choice, **not** an
Anthropic restriction — and `thinking: {"type": "adaptive"}` with no `display`
key, which several current models default to `"omitted"`. Fixed the same hour by a
concurrent session (`llm-proxy:6f3cb62`, 09:07): strip the beta token, set
`display=summarized` when the client omitted it. Post-fix, live traces carry
readable thinking on `claude-opus-5` (mean 1,188 chars) and `claude-sonnet-5` (mean
316) — and this very session's JSONL began carrying non-empty thinking blocks
within minutes, so CC's transcript redaction was downstream of the same cause.

**Probable cause — two errors, the first structural:**

1. **I eliminated a component by verifying one half of it.** A proxy has a request
   side and a response side. I read `BlockAcc::apply_delta`, confirmed it handles
   `thinking_delta`, confirmed the running binary was the fixed one, and wrote *"so
   the proxy is excluded as the cause"*. The request path — the headers it forwards,
   the `thinking` object it passes through — was never opened. Having verified
   something real and specific made the exclusion feel earned.
2. **I treated a non-discriminating figure as decisive.** The token accounting
   (~95% of billed output never returned) was presented as *"the decisive one"*. It
   proves reasoning happened and was not returned. It is **equally consistent** with
   *the model omitted the text* and *our own request asked for it to be omitted*. A
   measurement that cannot separate the hypotheses cannot choose between them, no
   matter how striking it is.

**Workaround:** All three surfaces corrected, with the superseded conclusion left
visible rather than deleted — the measurements were sound and the record of what
was believed is the useful part. The limits now read "unavailable for these
transcripts, now fixed, so a re-run can measure it" instead of "irreducible".

**Severity:** high — not for the measurement (unchanged: those transcripts genuinely
lack thinking, so `U0_UNUSED` stays an upper bound) but for the **claim of
irreducibility**, which is the kind of statement that stops anyone re-running the
study. It reached three durable documents, one in another repo, inside 40 minutes.

**Status:** fixed-verified — corrections landed in all three surfaces; post-fix
capture verified independently in Langfuse and in this session's own JSONL.

**Valid:** invariant

The specific cause is dated 2026-08-27; the reasoning error — clearing a
two-sided component after checking one side — does not decay.

**Rests on:** a proxy mediating both directions of a request, so "the proxy is
fine" is two claims, not one. Generalises to any middlebox: a gateway, an ORM, a
serializer, a CI runner.

**Kin:** `F-34` (this log) — also a conclusion true by construction rather than by
evidence. `W-25` — the third of three controller defects surfaced by someone other
than the controller, and the only one caught *after* publication.
`reconnaissance-patterns:R-104` — a negative result is evidence about the
instrument, not about the world; here the instrument was the request I never read.

**Index row:** | F-37 | I cleared the proxy as a cause after checking only its response side, then blamed the API for a defect in our own request | fixed-verified |
