---
kind: entry
status: in-progress
title: 'SRI-17: Both shell gates evaluate a per-command predicate over the whole command string'
created: 2026-11-25
entry_kind: task
log:
- '2026-11-25 in-progress created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** SRI-17
**Notes:** Bug: docs/issues/2026-09-01-source-gate-refuses-the-whole-compound-command.md. BOTH gates share it (verified by probe C: `echo x; find . | head` refused with the echo never running). The pipe gate already names the offending clause; the source gate emits only 'shell access to source files is blocked'. ONE shared splitter, not two - CLAUDE.md's four-shell-gate heredoc tell says a fifth parser is how that count reached four. Refuse everything, but name what to remove.
**Status:** in-progress
**Task:** Both shell gates evaluate a per-command predicate over the whole command string, so one clause refuses every clause beside it

## SRI-17 — Both shell gates evaluate a per-command predicate over the whole command string

**Status:** in-progress — partially fixed 2026-09-11 — `check_source_file_access` now decomposes and names
the offending clause; `is_dangerous_command` still evaluates over the whole string (left as a
residual, different mechanism).
**Valid:** dated 2026-09-01
**Bug:** `docs/issues/archive/2026-09-01-source-gate-refuses-the-whole-compound-command.md`

**Why:** one offending clause in a `;`- or `&&`-separated command refuses every unrelated
clause beside it. Verified by three probes: `echo x; wc -l Cargo.toml` runs;
`echo x; wc -l Cargo.toml; grep -c fn src/main.rs` refuses wholesale; and
`echo x; find . -name '*.toml' | head -2` refuses with the `echo` never running — so the
**pipe** gate shares the defect, not just the source-file one. Fired four times in one
session on measurement commands.

The two gates differ in the half that matters for repair: the pipe gate **names the
offending clause** verbatim in its message; the source gate emits only `"shell access to
source files is blocked"`. So the offending clause is demonstrably in hand at refusal time,
and the pipe gate is the model for the message fix.

**Shape:** split on top-level separators and evaluate both predicates per resulting command;
refuse the whole command still — partial execution of a refused command is a worse contract
— but name the clause to remove. **One shared splitter, not two**: CLAUDE.md § *Parsers Over
a Namespace* records four independent shell gates in this process each separately
mis-parsing a heredoc, and a fifth parser is how that count reached four. Whatever splits
the string owes the usual escape answer — a `;` inside quotes or a heredoc body is not a
separator.

**Acceptance:** the three probes as a table test, the two refusal rows asserting on the
**named clause** rather than merely on refusal. Keep the `allowed` row — it is the
discriminator that stops a refuse-everything gate from satisfying both refusal rows.

**Fifth firing, 2026-09-01, and it raises the severity rather than the count.** The refused
command was:

    git status --short && grep -c 'fn selector_key' src/librarian/adapter.rs && git log -3 …

One `grep` clause on a source file refused the whole thing, so `git status` and `git log`
never ran. This entry currently characterises the population as *"measurement commands"*,
which reads as low-stakes; this instance was a **peer-collision check under time pressure** —
I was establishing whether a peer's index had captured my uncommitted work before warning
them, and the two clauses the gate discarded were the ones carrying the answer. The
substantive clause was the innocent one and the offending clause was the afterthought, which
is the inverse of what the "measurement command" framing suggests.

So the cost is not only a wasted round-trip: it is a wasted round-trip **on the class of
command where latency is the whole point**. CLAUDE.md § *Reaching a Peer Session* prescribes
checking tree state before peer routing is load-bearing, and this gate taxes exactly that
check, because a peer-coordination probe naturally mixes `git` plumbing (bounded, allowed)
with a source-file content read (refused). **Acceptance addition:** one probe row of the
`git … && grep … src/*.rs` shape, asserting the refusal names the `grep` clause — the
existing three probes are all single-purpose and none mixes an allowed `git` clause with a
refused source read, so none of them exhibits the discarded-innocent-clause cost this row
would pin.
