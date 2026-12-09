---
kind: entry
status: done
title: The CLI help spec names two sources the code does not have in production
closed: 2026-11-23
created: 2026-11-23
entry_kind: friction
status_since: 2026-11-23
archived: 2026-11-30
---

## F-1 — The CLI help spec names two sources the code does not have in production

**Valid:** dated 2026-11-23

**Observed:** Spec `docs/specs/2026-11-23-cli-help-grammar-design.md` ([[2026-11-23-cli-help-grammar-design]]) says (1) "reuse the label parser of `advertised.rs`" and (2) mark the parameters each action requires "if that source is reachable".

**Reality (read this session):**
- `advertised.rs` has no label parser to reuse. The parse is two inline lines in the private `strip_label` (`split_once(':')`, then `split('/')`).
- The per-action required table is `artifact::tests::probe_required` (`src/librarian/tools/artifact.rs:1462`). It is `#[cfg(test)]`, and its values are probe values chosen to FAIL resolution, not a declaration. A production build cannot call it, and its maps are not "required parameters" in the help sense.
- Matched: `Cli` derives `Parser` and `CommandFactory` is imported (`Cli::command()` works); `call.rs::outcome_of` checks `--schema`, then `refuse_uncallable`, then the input, so `call help` and `call doc help` both have a hook before any project is opened; `hot-view` takes a positional `collection`, `py` takes `trailing_var_arg` `rest`, so both are leaves where the rewrite applies and `--` / `./help` are the escapes.

**Cost avoided:** a plan step "mark required params from probe_required" fails to compile outside tests; a builder hunting the "label parser" loses calls.

**Resolution:** the plan extracts a small `pub(crate)` label parser shared by `strip_label` and the help, and the help prints no required marks (it says the schema has no per-action required list).

**Index row:** | F-1 | 2026-11-23 | med | plan-drift | fixed-verified | **The CLI help spec names two sources the code does not have in production** — required params live only in a test probe table; no reusable label parser |
