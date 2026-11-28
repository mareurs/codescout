---
kind: entry
status: done
title: 'BL-47: `tags.in` returns zero while `tags.contains` finds the same row'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-47
**Task:** `tags.in` returns zero while `tags.contains` finds the same row — and the librarian guide teaches the broken form
**Status:** done
**Status note:** **done** — `9e4e2d36`, patch-id `cfac211d…`. Both engines routed through `json_each`; `nin` was the worse half, returning EVERY row incl. those holding the tag; 3 tests. Live-verified post-rebuild: same call 0 → 11 in scope
**Bug:** [[2026-08-28-tags-in-filter-returns-zero]]
**Phase:** 1

### BL-47 — `tags.in` returns zero while `tags.contains` finds the same row

**Status:** done — shipped `9e4e2d36`, live-verified, and the bug file archived 2026-08-30.
(Was `open — picked up this session`; the params row already said `done`, so body and params
disagreed until the archive pass reconciled them.)

**Valid:** dated 2026-08-29

`docs/issues/archive/2026-08-28-tags-in-filter-returns-zero.md`. A filter form the librarian guide
actively teaches returns an empty result where the sibling operator finds the row. The failure
mode is a **zero that lies** — no error, no warning, just an answer that reads as "nothing
matches". That is the ledger's most-repeated law (`reconnaissance-patterns` law C) reproduced as
a defect in the query layer itself, which is why it sorts above larger items.

**Fixed 2026-08-29 — gate green, uncommitted, and NOT yet live.** *(True when written;
superseded the same day — see the shipped/live-verified lines that close this entry. Left
standing rather than deleted, because the gap between "gate green" and "live" is exactly
what the entry goes on to argue.)*

**Root cause, at `src/librarian/filter.rs`.** The array-column branch was gated on the *op*:
`if op == LeafOp::Contains && is_array_col`. `tags`/`owners` are stored as JSON arrays, so
`in` fell through to `tags IN (?)`, comparing the column's raw JSON text (`["session-log",
"bug-fix"]`) against a scalar. Never equal.

**`nin` was the worse half, and the bug file did not name it.** `in` returned nothing — a zero
that lies. `nin` returned **everything**, including rows that DO hold the listed tag, because
`tags NOT IN (?)` is true for every row whose JSON text differs from the scalar. A silent
false-*positive* generator: `nin` is the operator `find`'s own archived-hide uses, so this was
not a hypothetical path.

**Fix.** Gate on the *column*, let the op select the shape — `EXISTS (SELECT 1 FROM
json_each(tags) WHERE value IN (…))` for `in`, `NOT EXISTS` for `nin`. Both `in` paths now share
one `in_list_params` helper, deliberately: the defect was a second `in` code path that never
learned what the first knew. The in-memory `eval` twin got the matching type-driven fix
(`Value::Array(items) => …`), mirroring its own `Contains` arm, so the two engines cannot answer
the same AST differently.

**The existing differential test could not have caught this.** `eval_matches_compile_on_fixture`
passes before and after — its table is `CREATE TABLE e (id, status, confidence, title)`, with no
array column, so it can never reach the branch. Checked before writing rather than assumed, per
`bug-fix-session-log:W-73`; that makes three fixture-unreachable instances across three
subsystems in one afternoon.

**Tests (3):** an end-to-end `in` against a real `json()` column asserting `[t1, t2]` where the
defect gives `[]`; an end-to-end `nin` asserting `[t2, t3]` where the defect gives `[t1, t2, t3]`,
which also pins the empty-tags decision (holding none of the listed tags includes holding none at
all) as a decision rather than an accident; and an `eval` parity test covering hit, miss and
complement.

**Gate:** `cargo fmt`, `cargo clippy --workspace --all-targets --features local-embed -- -D
warnings`, `cargo check --no-default-features` all clean; full `cargo test` **4798 passed, 0
failed**.

**LIVE-VERIFIED 2026-08-29, after the operator rebuilt and restarted the MCP server.** The same
call — `artifact(find, filter={"tags": {"in": ["session-log"]}})` — that returned **0** against
the pre-fix binary now returns **11 in scope**. Probed rather than inferred from the rebuild
having happened.

The before/after pair is `reconnaissance-patterns:R-89` run end to end in one entry: the code was
correct and the tests green while the serving copy still returned the defect, so "fixed" and
"live" were genuinely different states for about an hour. The honest claim for an unprobed edit
is "fixed"; only the probe upgrades it.

**Side effect worth noting:** `get_guide("librarian")` § *Filter Syntax* teaches
`{"tags": {"in": ["foo", "bar"]}}` as an example — it auto-injected into this session in the same
response as the zero-result reproduction. No doc edit is owed: the taught form is now correct by
construction.
**Shipped `9e4e2d36` on `experiments`**, patch-id
`cfac211d37020aa4815ce7e0277c15704559ea13`.
