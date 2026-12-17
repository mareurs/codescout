---
kind: entry
status: dropped
title: The engine key-disjointness gate computes over build-time corpora, so a session-authored corpus would be invisible to it
closed: 2026-12-17
created: 2026-09-26
entry_kind: friction
log:
- '2026-12-17 open -> dropped codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## F-15 — The engine key-disjointness gate computes over build-time corpora, so a session-authored corpus would be invisible to it

**Observed:** 2026-09-26, same assessment as the entry above: listing the costs of adding a session-scoped "watch for" corpus beside the `operator-rules` engine.

**When:** writing the recommendation's *now harder* consequences.

**Expected:** what I told the operator — that `engines_over_different_corpora_own_disjoint_key_spaces` (`src/engines/mod.rs`, tests module) "has to accommodate" a runtime corpus, i.e. that the gate would notice it and need changing.

**Got:**
- The gate iterates `live_keys()`, which is built from three compiled-in sources and nothing else: `GUIDE_INDEX.ledger_keys()`, `GUIDE_TOPICS`, and `OPERATOR_RULES` mapped through `route::ledger_key`. `OPERATOR_RULES` is a `LazyLock` over an `include_str!` of `docs/trackers/operator-rules.md` (`src/operator_rules/corpus.rs`). `Corpus` has exactly three variants: `CompiledGuides`, `OperatorLedger`, `SkillFiles`.
- Keys minted at runtime from System 2's directives would lie outside that population. The gate would therefore stay **green without ever seeing them** — vacuous for the new corpus, not red.

**Probable cause:** the test's assertion was read and its population's constructor was not.

**Instantiates:** `CLAUDE.md` § *Testing Discipline*, "ask whether the population is CLOSED" — a population fixed at build time asked to vouch for an open, session-authored one.

**Workaround:** corrected the consequence to the operator in the same session. No design document carries the wrong claim.

**Severity:** med — a design citing this gate as coverage for the new corpus would have been covered zero times while reading as guarded.

**Status:** mitigated

**Valid:** dated 2026-09-26

**Rests on:** an assertion computed over an enumeration fixed at build time cannot vouch for members minted at runtime; name the member instead.

**Fix idea / Pointer:** a runtime corpus needs a per-member structural guarantee — a reserved key namespace that its `owns_key` accepts and every other engine's refuses — tested in the shape of `no_engine_claims_a_key_from_outside_every_corpus` (same module), which already asserts that predicates can refuse a foreign key. Not by extending `live_keys()`, which cannot enumerate what does not exist at build time.

---

**Index row:** | F-15 | 2026-09-26 | med | architectural | mitigated | The engine key-disjointness gate computes over build-time corpora, so a session-authored corpus would be invisible to it |

## Closed

Swept 2026-12-17 (D16). The session-authored corpus was never built; the gate live_keys() (src/engines/mod.rs:324-340) now adds stand-in keys for the box corpus, which is the remedy in spirit.
