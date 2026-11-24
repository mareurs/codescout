---
kind: plan
status: done
title: Parameter alias collapse — implementation plan
owners:
- marius
tags:
- tool-surface
- schema
topic: tool parameter surface
---

# Parameter Alias Collapse Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Advertise exactly one parameter name per concept across the tool surface, accept the non-canonical names at runtime, and tell the caller every time one was corrected.

**Architecture:** Each tool declares its non-canonical names via a new defaulted `Tool::param_aliases()`. `Tool::call_content` rewrites them in the input **before** anything reads it, then threads a correction notice through all three response render paths exactly as `workspace_notice` already does. Schema properties for the collapsed names are deleted; the four gates that policed alias *honesty* are replaced by five that police alias *absence and announcement*.

**Tech Stack:** Rust, `serde_json`, `async_trait`, tokio test harness.

**Spec:** `docs/superpowers/specs/2026-09-10-parameter-alias-collapse-design.md` — and, above it, the **Amendment 2026-09-10** section of `docs/trackers/ledgers/adr/2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and.md`, which is the binding authority. Read the ADR amendment first.

## Global Constraints

- **Never clone `input`.** `create_file`/`edit_file` carry whole file bodies in it; `call_content` warns about this three times. Normalization mutates in place and returns a small `Vec`.
- **Tolerance is permanent.** An alias is always accepted. No task may make one an error.
- **Register is `corrections`**, shaped `{keyed, hint}` as `src/librarian/tools/find.rs:1290` shapes it. NOT `warning` — see the ADR amendment. `Guidance`/`warning` belongs to the `RecoverableError` path, which this is definitionally not.
- **Cadence is every affected call, stateless.** No per-session suppression.
- **Canonical wins on conflict**, and the ignored key is named.
- **Gate order for every commit:** `./bundled/fmt-mine.sh`, then `cargo clippy --workspace --all-targets --features local-embed -- -D warnings`, then `cargo test --workspace --no-default-features`, then `cargo test --workspace`. Chain the two test lanes with `;`, never `&&`.
- **Every task that adds a guard must observe a RED by mutating the production path**, and record what it mutated in the commit message. An assertion's existence is not evidence.
- `TOOL_SURFACE_CHAR_BUDGET` is ratcheted **once**, in Task 8, to the exact measured total.

---

## File Structure

| file | responsibility | task |
|---|---|---|
| `src/tools/core/param_alias.rs` | **new** — the alias map type, `normalize_params`, `Correction`, and the notice string builder. One purpose, unit-testable without a server. | 1 |
| `src/tools/core/types.rs` | `Tool::param_aliases()` declaration; the three-site threading inside `call_content` | 2, 3 |
| `src/fs/mod.rs` | `PATH_PARAM_ALIAS_MAP` beside the existing `PATH_PARAM_ALIASES` | 1 |
| `src/tools/{read_file,create_file,grep}.rs`, `src/tools/edit_file/mod.rs`, `src/tools/symbol/{edit_code,references,symbol_at,call_graph/mod}.rs` | `param_aliases()` impl + schema property deletion | 4, 5 |
| `src/tools/symbol/symbols.rs`, `src/librarian/tools/librarian.rs` | **OUT OF SCOPE — no task touches these.** See the ADR amendment: `symbols` carries no top-level `required`, so the change scenario funding the path collapse is provably absent there; `librarian`'s `root` is unverified across actions. | — |
| `src/server.rs` | replace 4 gates with 5; ratchet the budget | 7, 8 |
| `src/prompts/README.md`, `src/prompts/guides/symbol-navigation.md`, `docs/manual/src/**` | coupled doc surfaces | 6, 9 |

---

## Task 1: The normalizer, standalone

**Files:**
- Create: `src/tools/core/param_alias.rs`
- Modify: `src/tools/core/mod.rs` (add `pub mod param_alias;`)
- Modify: `src/fs/mod.rs:230` (add `PATH_PARAM_ALIAS_MAP` next to `PATH_PARAM_ALIASES`)
- Test: inline `#[cfg(test)]` in `src/tools/core/param_alias.rs`

**Interfaces:**
- Produces: `pub struct Correction { pub received: String, pub canonical: &'static str, pub conflicted: bool }`; `pub type AliasMap = &'static [(&'static str, &'static str)]`; `pub fn normalize_params(input: &mut Value, aliases: AliasMap) -> Vec<Correction>`; `pub fn correction_notice(tool: &str, corrections: &[Correction]) -> Option<String>`.
- Consumes: nothing.

- [ ] **Step 1: Write the failing tests**

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const MAP: AliasMap = &[("file_path", "path"), ("relative_path", "path")];

    #[test]
    fn renames_an_alias_to_its_canonical_key() {
        let mut input = json!({ "file_path": "src/x.rs", "limit": 5 });
        let got = normalize_params(&mut input, MAP);
        assert_eq!(input["path"], json!("src/x.rs"));
        assert!(input.get("file_path").is_none(), "alias key must be removed");
        assert_eq!(input["limit"], json!(5), "unrelated keys untouched");
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].received, "file_path");
        assert_eq!(got[0].canonical, "path");
        assert!(!got[0].conflicted);
    }

    #[test]
    fn canonical_wins_and_the_conflict_is_recorded() {
        let mut input = json!({ "path": "canon.rs", "file_path": "alias.rs" });
        let got = normalize_params(&mut input, MAP);
        assert_eq!(input["path"], json!("canon.rs"), "canonical value survives");
        assert!(input.get("file_path").is_none());
        assert_eq!(got.len(), 1);
        assert!(got[0].conflicted, "must record that a value was discarded");
    }

    #[test]
    fn no_aliases_present_is_a_no_op_and_allocates_no_corrections() {
        let mut input = json!({ "path": "src/x.rs" });
        let got = normalize_params(&mut input, MAP);
        assert_eq!(input, json!({ "path": "src/x.rs" }));
        assert!(got.is_empty());
    }

    #[test]
    fn a_non_object_input_is_left_alone() {
        let mut input = json!("not an object");
        let got = normalize_params(&mut input, MAP);
        assert_eq!(input, json!("not an object"));
        assert!(got.is_empty());
    }

    #[test]
    fn notice_names_the_tool_the_key_and_the_canonical_name() {
        let c = vec![Correction {
            received: "file_path".into(),
            canonical: "path",
            conflicted: false,
        }];
        let n = correction_notice("read_file", &c).expect("a correction must yield a notice");
        assert!(n.contains("file_path"), "must name what was received: {n}");
        assert!(n.contains("read_file"), "must name the tool: {n}");
        assert!(n.contains("path"), "must name the canonical key: {n}");
    }

    #[test]
    fn notice_for_a_conflict_says_the_value_was_ignored() {
        let c = vec![Correction {
            received: "file_path".into(),
            canonical: "path",
            conflicted: true,
        }];
        let n = correction_notice("read_file", &c).unwrap();
        assert!(
            n.contains("ignored"),
            "a discarded value must be stated, not implied: {n}"
        );
    }

    #[test]
    fn no_corrections_yields_no_notice() {
        assert!(correction_notice("read_file", &[]).is_none());
    }
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test --lib param_alias 2>&1`
Expected: FAIL to compile — `param_alias` module does not exist.

- [ ] **Step 3: Write the implementation**

Create `src/tools/core/param_alias.rs`:

```rust
//! Parameter alias normalization.
//!
//! The tool surface advertises exactly ONE name per concept. Callers habitually
//! send others — `file_path` above all, because Claude Code's native `Read` uses
//! it. Those are accepted, rewritten to the canonical key before any consumer
//! reads the input, and announced on the response.
//!
//! Why the rewrite happens at the dispatch boundary rather than in each tool:
//! `call_content` reads `input` three times before `call()` runs (`selector_key`,
//! `is_write`, `write_path`), and a tool that normalized internally would leave
//! those three looking at the un-normalized shape. See the spec,
//! `docs/superpowers/specs/2026-09-10-parameter-alias-collapse-design.md`.

use serde_json::Value;

/// A non-canonical parameter name a caller sent, and what it was rewritten to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Correction {
    /// The key as received.
    pub received: String,
    /// The advertised key it was rewritten to.
    pub canonical: &'static str,
    /// True when the canonical key was ALSO supplied, so the aliased value was
    /// discarded rather than used. Reported separately because a silently
    /// dropped value is a different event from a rename.
    pub conflicted: bool,
}

/// `(received, canonical)` pairs. Declared per tool via `Tool::param_aliases`.
pub type AliasMap = &'static [(&'static str, &'static str)];

/// Rewrite every alias key in `input` to its canonical name, in place.
///
/// MUTATES rather than returning a new value: `create_file`/`edit_file` carry
/// whole file bodies in `input`, so a clone would be paid on every call.
///
/// The canonical key wins a conflict, matching `require_path_param`'s
/// long-standing preference — the alias entry is removed either way, so a
/// downstream reader can never see two spellings of one parameter.
pub fn normalize_params(input: &mut Value, aliases: AliasMap) -> Vec<Correction> {
    let Some(obj) = input.as_object_mut() else {
        return Vec::new();
    };
    let mut corrections = Vec::new();
    for (received, canonical) in aliases {
        let Some(value) = obj.remove(*received) else {
            continue;
        };
        let conflicted = obj.contains_key(*canonical);
        if !conflicted {
            obj.insert((*canonical).to_string(), value);
        }
        corrections.push(Correction {
            received: (*received).to_string(),
            canonical,
            conflicted,
        });
    }
    corrections
}

/// One-line notice for the response, or `None` when nothing was corrected.
///
/// Names the tool as well as the keys: the notice is read out of context, in a
/// response the caller may be scanning among several.
pub fn correction_notice(tool: &str, corrections: &[Correction]) -> Option<String> {
    if corrections.is_empty() {
        return None;
    }
    let parts: Vec<String> = corrections
        .iter()
        .map(|c| {
            if c.conflicted {
                format!(
                    "'{}' is not a parameter of {tool} — '{}' was also supplied and won; \
                     the '{}' value was ignored.",
                    c.received, c.canonical, c.received
                )
            } else {
                format!(
                    "'{}' is not a parameter of {tool} — corrected to '{}'. \
                     Use '{}' next time.",
                    c.received, c.canonical, c.canonical
                )
            }
        })
        .collect();
    Some(parts.join(" "))
}
```

Add to `src/tools/core/mod.rs`:

```rust
pub mod param_alias;
```

Add to `src/fs/mod.rs`, directly below the existing `PATH_PARAM_ALIASES` (line ~230):

```rust
/// The same accept-set as [`PATH_PARAM_ALIASES`], as `(received, canonical)`
/// pairs for `Tool::param_aliases`. Derived from one list by hand rather than
/// generated, because `param_aliases` must be `&'static` and a const fn cannot
/// build it; `path_aliases_and_alias_map_agree` (below) pins the two together.
pub(crate) const PATH_PARAM_ALIAS_MAP: crate::tools::param_alias::AliasMap = &[
    ("file_path", "path"),
    ("relative_path", "path"),
    ("file", "path"),
];
```

- [ ] **Step 4: Add the agreement test that stops the two lists drifting**

In `src/fs/mod.rs`'s existing `#[cfg(test)] mod tests`:

```rust
/// The alias accept-set exists twice — as names (`PATH_PARAM_ALIASES`, consumed
/// by the per-call helpers) and as pairs (`PATH_PARAM_ALIAS_MAP`, consumed by the
/// dispatch normalizer). Adding to one and not the other is silent: the helper
/// would accept a name the normalizer never renames, so `call()` would see the
/// alias key and no correction would be announced.
#[test]
fn path_aliases_and_alias_map_agree() {
    let from_map: Vec<&str> = PATH_PARAM_ALIAS_MAP.iter().map(|(a, _)| *a).collect();
    assert_eq!(
        from_map, PATH_PARAM_ALIASES,
        "PATH_PARAM_ALIAS_MAP and PATH_PARAM_ALIASES must list the same aliases \
         in the same order"
    );
    assert!(
        PATH_PARAM_ALIAS_MAP.iter().all(|(_, c)| *c == "path"),
        "every path alias must canonicalise to \"path\""
    );
}
```

- [ ] **Step 5: Run the tests to verify they pass**

Run: `cargo test --lib param_alias path_aliases_and_alias_map_agree 2>&1`
Expected: PASS, 8 tests.

- [ ] **Step 6: Observe a RED by mutating the production path**

Change `normalize_params` so a conflict still overwrites the canonical value (replace the `if !conflicted` guard with an unconditional `obj.insert`).

Run: `cargo test --lib param_alias 2>&1`
Expected: FAIL at `canonical_wins_and_the_conflict_is_recorded`. **Revert the mutation.**

Then delete `("file", "path")` from `PATH_PARAM_ALIAS_MAP`.

Run: `cargo test --lib path_aliases_and_alias_map_agree 2>&1`
Expected: FAIL naming the list mismatch. **Revert the mutation.**

- [ ] **Step 7: Run the full gate**

```bash
./bundled/fmt-mine.sh
cargo clippy --workspace --all-targets --features local-embed -- -D warnings
cargo test --workspace --no-default-features ; cargo test --workspace
```
Read both lanes' exit codes independently.

- [ ] **Step 8: Commit**

```bash
git add src/tools/core/param_alias.rs src/tools/core/mod.rs src/fs/mod.rs
git commit -F <message file>
```
Message must name the two mutations observed red in Step 6.

---

## Task 2: `Tool::param_aliases`, declared and defaulted

**Files:**
- Modify: `src/tools/core/types.rs:778` (trait body — add the method near `selector_key`)
- Test: `src/tools/core/tests.rs`

**Interfaces:**
- Consumes: `AliasMap` from Task 1.
- Produces: `fn param_aliases(&self) -> AliasMap` on `Tool`, defaulting to `&[]`.

- [ ] **Step 1: Write the failing test**

In `src/tools/core/tests.rs`:

```rust
#[test]
fn param_aliases_defaults_to_empty_so_a_tool_opts_in() {
    // A tool that says nothing declares no aliases: the normalizer is a no-op
    // for it, which is what makes this safe to add to the trait rather than to
    // each implementor.
    struct Bare;
    #[async_trait::async_trait]
    impl crate::tools::Tool for Bare {
        fn name(&self) -> &str { "bare" }
        fn description(&self) -> &str { "d" }
        fn input_schema(&self) -> serde_json::Value { serde_json::json!({"type":"object"}) }
        async fn call(
            &self,
            _input: serde_json::Value,
            _ctx: &crate::tools::ToolContext,
        ) -> anyhow::Result<serde_json::Value> {
            Ok(serde_json::json!({"status":"ok"}))
        }
    }
    assert!(Bare.param_aliases().is_empty());
}
```

- [ ] **Step 2: Run it to verify it fails**

Run: `cargo test --lib param_aliases_defaults_to_empty 2>&1`
Expected: FAIL to compile — no method `param_aliases`.

- [ ] **Step 3: Add the trait method**

In `src/tools/core/types.rs`, inside `pub trait Tool`, immediately above `fn selector_key`:

```rust
    /// Non-canonical parameter names this tool accepts, as `(received, canonical)`.
    ///
    /// Advertise ONLY the canonical name in `input_schema`. `call_content` rewrites
    /// these before anything reads the input and announces the correction on the
    /// response — so a tool declaring an alias here must NOT also declare it as a
    /// property, and `every_declared_alias_is_absent_from_the_schema` (`src/server.rs`)
    /// enforces that.
    ///
    /// Defaults to empty: a tool opts in.
    fn param_aliases(&self) -> crate::tools::param_alias::AliasMap {
        &[]
    }
```

- [ ] **Step 4: Run it to verify it passes**

Run: `cargo test --lib param_aliases_defaults_to_empty 2>&1`
Expected: PASS.

- [ ] **Step 5: Run the full gate, then commit**

```bash
git add src/tools/core/types.rs src/tools/core/tests.rs
git commit -F <message file>
```

---

## Task 3: Thread it through all three render paths

This is the task most likely to ship a silent hole. `workspace_notice` is the working
precedent in the same function — follow it site for site.

**Files:**
- Modify: `src/tools/core/types.rs:979-1185` (`Tool::call_content`)
- Test: `src/tools/core/tests.rs`

**Interfaces:**
- Consumes: `normalize_params`, `correction_notice` (Task 1); `param_aliases` (Task 2).
- Produces: no new public API. Behaviour: `call()` never sees an alias key; the response carries the notice on all three paths.

### CONTROLLER RULINGS — added after Task 1, binding on this task

Two things the plan as first written got wrong. Both are settled; do not re-decide them.

**Ruling 9 — the field's SHAPE, not just its name.** The snippets below originally wrote
`Value::String(notice)`. That is a third shape for one concept: `find.rs:1290` writes
`{filter, hint}` and `update.rs:763` writes a bare array. The advisory must be an OBJECT keyed by
what was corrected, plus its own `hint`:

```rust
// Build ONCE, after normalization, before `self.call`. Cloned into each render site.
let param_corrections: Option<Value> = (!corrections.is_empty()).then(|| {
    serde_json::json!({
        "params": corrections.iter().map(|c| serde_json::json!({
            "received": c.received,
            "canonical": c.canonical,
            "conflicted": c.conflicted,
            "superseded_by": c.superseded_by,
        })).collect::<Vec<_>>(),
        "hint": param_notice.clone().unwrap_or_default(),
    })
});
```

Sites A and C assign `param_corrections`; site B (compact text) still prefixes the **`hint`
string**, because a text renderer cannot carry an object.

**Ruling 6 — the ambiguous case must escalate for WRITES.** Task 1 shipped
`Correction::superseded_by: Option<String>`, which distinguishes *an earlier alias already
claimed this canonical* from *the caller supplied the canonical*. Two differing alias values and
no canonical (`create_file(file_path="a.rs", file="b.rs")`) is what ADR 2026-07-10 reserves
`RecoverableError` for — *"ambiguous — more than one plausible reading"* — under its
write-asymmetry clause: *"auto-accepting an explicit write target is safe; auto-guessing one must
still hard-error."* Today that call writes `a.rs`, discards `b.rs`, and says nothing, because
`json!("ok")` tools repair silently.

So in `call_content`, after normalization: if any `Correction` has `superseded_by.is_some()`
**and** `self.is_write(&input)` is true, return a `RecoverableError` naming both keys and both
values rather than proceeding. Reads keep repair-and-note. `normalize_params` itself stays
infallible — the escalation is the boundary's decision, not the rewriter's.

Add a test for each side: a write tool with two differing aliases errors; a read tool with the
same input repairs and notes.

- [ ] **Step 1: Write the three failing render-path tests plus the ordering test**

In `src/tools/core/tests.rs`. These drive `call_content`, **not** `call` — a direct
`call()` test proves nothing about this mechanism.

```rust
/// A tool that declares an alias, echoes what `call()` actually received, and can
/// be switched between the two OutputForms and a large payload. One fixture for
/// all three render paths so the paths are the only variable.
struct AliasEcho {
    form: crate::tools::core::types::OutputForm,
    big: bool,
}

#[async_trait::async_trait]
impl crate::tools::Tool for AliasEcho {
    fn name(&self) -> &str { "alias_echo" }
    fn description(&self) -> &str { "d" }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({"type":"object","properties":{"path":{"type":"string","description":"p"}}})
    }
    fn param_aliases(&self) -> crate::tools::param_alias::AliasMap {
        &[("file_path", "path")]
    }
    fn output_form(&self) -> crate::tools::core::types::OutputForm { self.form }
    // FIXTURE NOTE: the compact form deliberately renders ONLY `seen` — it models a
    // real tool that selects the fields it knows about. If this ever echoes the whole
    // value, the compact-text test stops discriminating and would pass on a framework
    // key it never re-attached.
    fn format_compact(&self, result: &serde_json::Value) -> Option<String> {
        Some(format!("seen={}", result["seen"]))
    }
    async fn call(
        &self,
        input: serde_json::Value,
        _ctx: &crate::tools::ToolContext,
    ) -> anyhow::Result<serde_json::Value> {
        let seen: Vec<String> = input.as_object().unwrap().keys().cloned().collect();
        let mut out = serde_json::json!({ "seen": seen.join(","), "path": input["path"] });
        if self.big {
            out["filler"] = serde_json::json!("x".repeat(15_000));
        }
        Ok(out)
    }
}

fn text_of(blocks: &[rmcp::model::Content]) -> String {
    blocks
        .iter()
        .filter_map(|b| b.as_text().map(|t| t.text.clone()))
        .collect::<Vec<_>>()
        .join("\n")
}

#[tokio::test]
async fn call_sees_the_canonical_key_never_the_alias() {
    let (_dir, ctx) = make_ctx().await;
    let tool = AliasEcho { form: crate::tools::core::types::OutputForm::Json, big: false };
    let out = tool
        .call_content(serde_json::json!({ "file_path": "src/x.rs" }), &ctx)
        .await
        .unwrap();
    let t = text_of(&out);
    assert!(t.contains("seen=\"path\"") || t.contains("\"seen\": \"path\""),
        "call() must receive `path` and no `file_path`: {t}");
}

#[tokio::test]
async fn correction_reaches_the_caller_on_the_json_path() {
    let (_dir, ctx) = make_ctx().await;
    let tool = AliasEcho { form: crate::tools::core::types::OutputForm::Json, big: false };
    let out = tool
        .call_content(serde_json::json!({ "file_path": "src/x.rs" }), &ctx)
        .await
        .unwrap();
    let t = text_of(&out);
    assert!(t.contains("file_path") && t.contains("alias_echo"),
        "json path must carry the correction: {t}");
}

#[tokio::test]
async fn correction_reaches_the_caller_on_the_compact_text_path() {
    // THE REGRESSION THAT ALREADY HAPPENED ONCE, to `workspace_notice`:
    // docs/issues/archive/2026-09-02-the-worktree-notice-is-injected-then-discarded-by-every-compact-renderer.md
    // `format_compact` renders only the fields the tool knows about, so a key the
    // framework added after `call()` returned is dropped unless re-attached HERE.
    let (_dir, ctx) = make_ctx().await;
    let tool = AliasEcho { form: crate::tools::core::types::OutputForm::Text, big: false };
    let out = tool
        .call_content(serde_json::json!({ "file_path": "src/x.rs" }), &ctx)
        .await
        .unwrap();
    let t = text_of(&out);
    assert!(t.contains("seen=") , "the compact render must still be present: {t}");
    assert!(t.contains("file_path"),
        "compact-text path dropped the correction — this is the 2026-09-02 bug: {t}");
}

#[tokio::test]
async fn correction_reaches_the_caller_on_the_buffered_path() {
    let (_dir, ctx) = make_ctx().await;
    let tool = AliasEcho { form: crate::tools::core::types::OutputForm::Json, big: true };
    let out = tool
        .call_content(serde_json::json!({ "file_path": "src/x.rs" }), &ctx)
        .await
        .unwrap();
    let t = text_of(&out);
    assert!(t.contains("output_id"), "payload should have buffered: {t}");
    assert!(t.contains("file_path"),
        "the returned envelope must carry the correction, not just the buffer: {t}");
}

#[tokio::test]
async fn no_alias_means_no_notice_anywhere() {
    let (_dir, ctx) = make_ctx().await;
    let tool = AliasEcho { form: crate::tools::core::types::OutputForm::Json, big: false };
    let out = tool
        .call_content(serde_json::json!({ "path": "src/x.rs" }), &ctx)
        .await
        .unwrap();
    let t = text_of(&out);
    assert!(!t.contains("not a parameter"),
        "a clean call must not be decorated: {t}");
}
```

**Note for the implementer:** `make_ctx()` is the existing helper in
`src/tools/core/tests.rs` used by the `call_content_*` tests. Read one of them
(e.g. `call_content_buffers_large_output`) and reuse whatever it uses verbatim — do
not invent a new fixture. If the helper has a different name, use the existing one.

- [ ] **Step 2: Run them to verify they fail**

Run: `cargo test --lib correction_reaches call_sees_the_canonical 2>&1`
Expected: FAIL — `call_sees_the_canonical_key_never_the_alias` shows `seen=file_path`, and all three `correction_reaches_*` show no correction.

- [ ] **Step 3: Normalize at the top of `call_content`**

In `src/tools/core/types.rs`, make `input` mutable and normalize as the **first**
statement of `call_content`, above the `selector` capture. Note the type path is
`crate::tools::param_alias::…` — `mod core` is private, reachable only via `pub use core::*`
(established in Task 1; the form this plan originally used, with a `core::` segment between
`tools::` and `param_alias::`, does not compile).

**Do NOT delete the `#[allow(dead_code)]` on `PATH_PARAM_ALIAS_MAP` (`src/fs/mod.rs:236`) —
REPLACE it** with the attribute below. An earlier draft of this step said *delete*, on the false
premise that Task 3 wires the constant. It does not: Task 3 wires `self.param_aliases()`, whose
default is `&[]`, and the first non-test consumer of `PATH_PARAM_ALIAS_MAP` arrives in **Task 4**.
Deleting here leaves the const dead and uncovered, which reds
`cargo clippy … -D warnings` with `constant PATH_PARAM_ALIAS_MAP is never used` for every session
on the shared checkout until Task 4 lands — observed 2026-09-10 by a peer running the gate
against this task's working tree.

```rust
#[cfg_attr(not(test), expect(dead_code, reason = "consumed by Tasks 4-5, where the \
    path-taking tools return it from Tool::param_aliases; Task 3 only wires the trait \
    method, whose default is empty. The cfg_attr is load-bearing: a bare #[expect] reds \
    `unfulfilled_lint_expectations` in the lib-TEST compilation, where the agreement test \
    genuinely uses the const."))]
```

**Why this form rather than `allow`.** In `cfg(test)` the attribute is absent, the agreement test
uses the const, nothing fires. In `cfg(not(test))` it is `expect`, so it stays silent while the
item is dead **and reds the moment Task 4 adds a consumer** — `unfulfilled_lint_expectations`,
fatal under `-D warnings`. The suppression cannot become a stale lie quietly, which is what
Task 1's review meant by *"removing the allow is a policy, not a mechanism"*. A **bare**
`#[expect]` is genuinely unavailable — it reds the lib-test compilation, which Task 1's review
verified by probe — but the `cfg_attr`-gated form is not, and it ships in-tree:
`src/librarian/catalog/audit/host.rs:14-20` documents the pattern, why per-item rather than a
file-scoped `#![allow]`, and that those attributes were *deleted, not widened, once
`unfulfilled_lint_expectations` confirmed each item had become live*.

```rust
    async fn call_content(&self, mut input: Value, ctx: &ToolContext) -> Result<Vec<Content>> {
        // FIRST, before anything reads `input`. Three consumers below
        // (`selector_key`, `is_write`, `write_path`) inspect it pre-`call()`, and
        // `write_path` reads the literal key "path" — so a `file_path` call loses its
        // write-path annotation entirely if this runs later. Mutates in place: never
        // clone `input`, which for create_file/edit_file holds a whole file body.
        let corrections =
            crate::tools::param_alias::normalize_params(&mut input, self.param_aliases());
        let param_notice =
            crate::tools::param_alias::correction_notice(self.name(), &corrections);
        let selector = self.selector_key(&input);
```

- [ ] **Step 4: Thread the notice through the three render paths**

Site A — the buffered envelope. After the existing `workspace_notice` injection:

```rust
            if let Some(notice) = &workspace_notice {
                inject_notice(&mut buffered, notice);
            }
            if let Some(c) = &param_corrections {
                buffered["corrections"] = c.clone();
            }
```

Site B — the compact-text branch. Extend the existing prefix so both notices reach
the channel that is actually read. **This site uses `param_notice` (the hint STRING), not
`param_corrections` (the object)** — a text renderer cannot carry an object, which is why
both values are built:

```rust
                    Content::text({
                        let mut prefix = String::new();
                        if let Some(notice) = &workspace_notice {
                            prefix.push_str(&format!("⚠ {notice}\n\n"));
                        }
                        if let Some(n) = &param_notice {
                            prefix.push_str(&format!("⚠ {n}\n\n"));
                        }
                        format!("{prefix}{text}")
                    })
```

Site C — the small-output value, before the form branch:

```rust
            if let Some(notice) = &workspace_notice {
                inject_notice(&mut val, notice);
            }
            if let Some(c) = &param_corrections {
                if let Some(obj) = val.as_object_mut() {
                    obj.insert("corrections".to_string(), c.clone());
                }
            }
```

- [ ] **Step 5: Run the tests to verify they pass**

Run: `cargo test --lib correction_reaches call_sees_the_canonical no_alias_means_no_notice 2>&1`
Expected: PASS, 5 tests.

- [ ] **Step 6: Observe a RED for each of the three sites, separately**

Delete Site A → expect only `correction_reaches_the_caller_on_the_buffered_path` to fail. Revert.
Delete Site B → expect only `..._on_the_compact_text_path` to fail. Revert.
Delete Site C → expect only `..._on_the_json_path` to fail. Revert.

Then move the `normalize_params` call to directly below the `write_path` capture.
Expected: `call_sees_the_canonical_key_never_the_alias` still passes (it inspects
`call()`), which is the point — add this instead, then revert the move:

```rust
#[tokio::test]
async fn normalization_precedes_the_write_path_capture() {
    // `write_path` reads the literal key "path" before `call()`. If normalization runs
    // after it, a `file_path` write silently loses its path annotation — a hole no
    // correction test can see, because the correction is still announced.
    let (_dir, ctx) = make_ctx().await;
    let out = crate::tools::CreateFile
        .call_content(
            serde_json::json!({ "file_path": "notes.txt", "content": "hi" }),
            &ctx,
        )
        .await
        .unwrap();
    let t = text_of(&out);
    assert!(t.contains("notes.txt"),
        "the write-path annotation must name the file even when given as file_path: {t}");
}
```

**If all three site deletions red the same test, the tests are not independent — stop and fix them before proceeding.**

- [ ] **Step 7: Run the full gate, then commit**

Message must list which test each of the four mutations reddened.

---

## Task 4: Collapse the four file tools

**Files:**
- Modify: `src/tools/read_file.rs:37-57`, `src/tools/create_file.rs:36-47`, `src/tools/edit_file/mod.rs:390-401`, `src/tools/grep.rs:39-45`
- Test: `src/server.rs` (the per-alias gate arrives in Task 7; this task is covered by Task 3's mechanism plus the surface report)

**Interfaces:**
- Consumes: `param_aliases` (Task 2), `PATH_PARAM_ALIAS_MAP` (Task 1).
- Produces: nothing new.

- [ ] **Step 1: For each of the four tools, delete the alias properties and add the declaration**

**First, delete the suppression on `PATH_PARAM_ALIAS_MAP` (`src/fs/mod.rs:236`).** This task adds
its first non-test consumers, so the `#[cfg_attr(not(test), expect(dead_code, …))]` Task 3 left
there becomes unfulfilled — and because it is `expect` rather than `allow`, clippy reds with
`this lint expectation is unfulfilled` until you remove it. **You do not have to remember this
step: the build fails if you skip it.** That is the entire reason Task 3 uses `expect` rather
than `allow`, and it is the property CLAUDE.md § *Observer Blindness* asks for — a check that
runs when nobody is worried.

`read_file` — delete the `file_path`, `relative_path`, `file`, `output_id` properties **and
the FIXTURE NOTE comment above them** (it documents a gate that no longer exists after Task
7). Then add:

```rust
    fn param_aliases(&self) -> crate::tools::param_alias::AliasMap {
        // `output_id`/`file_id` join the path family: `path` already accepts
        // `@tool_*`/`@cmd_*`/`@file_*` handles via `strip_buffer_ref_quotes`, so these
        // were renames of `path`, never a separate capability.
        &[
            ("file_path", "path"),
            ("relative_path", "path"),
            ("file", "path"),
            ("output_id", "path"),
            ("file_id", "path"),
        ]
    }
```

`create_file`, `edit_file`, `grep` — delete their alias properties and FIXTURE NOTE
comments, then add to each:

```rust
    fn param_aliases(&self) -> crate::tools::param_alias::AliasMap {
        crate::fs::PATH_PARAM_ALIAS_MAP
    }
```

- [ ] **Step 2: Simplify `read_file`'s own fallback chain**

`src/tools/read_file.rs:79-96` hand-rolls the alias walk including `output_id` and
`file_id`. Leave the chain in place (Global Constraints: direct-`call()` tests depend on
it) but update its comment to say it is now a redundant second layer, naming
`param_alias.rs` as the first.

- [ ] **Step 3: Run the tests**

Run: `cargo test --workspace 2>&1`
Expected: **exactly ONE test fails** —
`server::tests::required_names_no_key_that_has_a_declared_alias`, panicking at
**`src/server.rs:2893`** on `EXPECTED_ALIAS_COUNTS_BY_TOOL`'s **first** row:
`read_file: expected 4 "Alias for " property description(s), found 0`, `left: 0
right: 4`. Confirmed verbatim in both lanes, 2026-09-10.
**This is the expected intermediate state**; Task 7 deletes that gate. Every other
test must pass. If anything else fails, stop.

Cite `:2893` — the `assert_eq!` — when matching your run against this step. The
table itself is defined 99 lines LOWER, at `:2992`, because Rust module items are
order-independent and the `const` sits below the test that reads it. Two correct
readers holding `:2893` and `:2992` are describing the panic site and the data
site, not disagreeing.

**Do not read the single failure as a narrow blast radius, and do not go looking for
three more reds.** This task falsifies **four rows** of that table — read_file 4,
create_file 3, edit_file 3, grep 1 — but the rows live inside **one** test, and its
`assert_eq!` runs inside a loop over the table, so it panics on `read_file` and the
other three are **unobservable** until that row is gone. `1 failed` is therefore
evidence about the loop's first iteration, not about how many tools this task
touched. Rows are not tests; do not restate the count as a number of gates.

Two neighbouring gates stay GREEN, and neither green is evidence:

- `path_requiring_tools_never_name_path_or_an_alias_in_required` **cannot** fail from
  this change in either direction — deleting an alias property can only shrink the
  offender set it scans.
- `tool_surface_under_budget` asserts `total <= TOOL_SURFACE_CHAR_BUDGET`, and this
  task only *removes* characters, so it passes with fresh headroom whether or not the
  collapse is correct. Task 8 ratchets it to the new measured total.

- [ ] **Step 4: Commit**

Commit with the gates red, stating in the message that Task 7 replaces them and that no other test regressed. This is the one deliberately-red commit in the plan; do not skip the statement.

---

## Task 5: Collapse the four symbol tools

**Files:**
- Modify: `src/tools/symbol/edit_code.rs:116-134`, `src/tools/symbol/references.rs:233-245`, `src/tools/symbol/symbol_at.rs:359-371`, `src/tools/symbol/call_graph/mod.rs:377-387`

**Interfaces:** as Task 4.

- [ ] **Step 1: Delete the alias properties and FIXTURE NOTE comments from all four**

- [ ] **Step 2: Add the declaration to `references`, `symbol_at`, `call_graph`**

```rust
    fn param_aliases(&self) -> crate::tools::param_alias::AliasMap {
        crate::fs::PATH_PARAM_ALIAS_MAP
    }
```

- [ ] **Step 3: `edit_code` also folds its two inline-documented aliases**

Delete the trailing `Alias: \`name_path\` … is accepted.` sentence from `symbol`'s
description and the `Alias: \`content\` …` sentence from `body`'s, then:

```rust
    fn param_aliases(&self) -> crate::tools::param_alias::AliasMap {
        &[
            ("file_path", "path"),
            ("relative_path", "path"),
            ("file", "path"),
            ("name_path", "symbol"),
            ("content", "body"),
        ]
    }
```

- [ ] **Step 4: Check `edit_code`'s `call()` for its own alias handling**

`edit_code` reads `name_path` and `content` itself. Find those reads
(`grep(pattern="name_path|\"content\"", path="src/tools/symbol/edit_code.rs")`) and leave
them, per Global Constraints. Add a comment naming `param_alias.rs` as the primary layer.

- [ ] **Step 5: Run the tests**

Run: `cargo test --workspace 2>&1`
Expected: same four gates still red from Task 4; nothing else new.

- [ ] **Step 6: Commit**

---

## Task 6: The coupled doc surfaces the collapse falsifies

**Scope narrowed 2026-09-10.** This task originally collapsed `symbols` and `librarian` too.
Both are now out of scope per the ADR amendment — `symbols` carries no top-level `required`
(`src/tools/symbol/symbols.rs:134-160`) so the change scenario funding the path collapse is
provably absent there, and `librarian`'s `root` is unverified across `merge_worktree`/`doctor`.
**No code changes remain in this task.** What remains is the doc surfaces the path collapse
falsifies, and they must not be deferred: shipped separately, our own documentation teaches a
name that now gets corrected on every call it recommends.

**Files:**
- Modify: `src/prompts/README.md` (the rule at line ~33)
- Modify: `docs/manual/src/concepts/tool-selection.md`, `docs/manual/src/tools/symbol-navigation.md`, `docs/manual/src/concepts/output-modes.md`, `docs/manual/src/concepts/progressive-disclosure.md`

**Interfaces:** none — documentation only.

- [ ] **Step 1: Rewrite the `src/prompts/README.md` rule**

The sentence "aliases (`file_path`, `limit`) are discoverable from the tool schema" is now
false — after this collapse an alias is in no schema at all. Replace item 5 with:

```markdown
5. **Don't document every param.** Pagination (`offset`, `limit`, `detail_level`) is
   discoverable from the tool schema. Aliases are NOT in the schema at all — there is
   exactly one advertised name per concept, and a caller who sends another is repaired
   at runtime with a `corrections` note naming the right one
   (`src/tools/core/param_alias.rs`, per ADR 2026-07-10). Only document params that
   change behavior in non-obvious ways.
```

- [ ] **Step 2: Replace `relative_path` with `path` in the manual examples**

Run `grep(pattern="relative_path", glob="docs/manual/**")` to get the live list, then replace
each occurrence in a JSON example or parameter table with `path`. Leave
`docs/manual/src/tools/api-redesign.md` alone — it is a historical rename table, and rewriting
history to satisfy a linter is the thing that section exists to record.

**Do NOT touch `src/prompts/guides/symbol-navigation.md`.** It teaches
`symbols(name_path=…)`, `symbols` is out of scope, and that name still works unchanged.

- [ ] **Step 3: Verify no live citation of a collapsed name remains**

```
grep(pattern="relative_path|\"file\"[[:space:]]*:", glob="docs/manual/**")
```
Expected: no hits in a call example. Then `librarian(action="audit_doc_refs")` and confirm no
new `high` findings.

- [ ] **Step 4: Commit** — all doc surfaces in ONE commit.
---

## Task 7: Replace the four vacuous gates

The old gates find offenders by parsing `"Alias for "` descriptions. With the properties
gone they have nothing to scan and **pass by finding nothing** — an absence assertion is
monotone under removal. They must be replaced, not edited.

**Files:**
- Modify: `src/server.rs` — delete `required_names_no_key_that_has_a_declared_alias`, `path_requiring_tools_never_name_path_or_an_alias_in_required`, `alias_offender_detection_catches_a_synthetic_offender`, `parse_declared_aliases`, `find_alias_offenders`, `schema_required_names`, `EXPECTED_ALIAS_COUNTS_BY_TOOL`, `TOOLS_REQUIRING_PATH_VIA_ALIASES`. **Keep `no_tool_schema_declares_a_top_level_combinator` untouched.**

- [ ] **Step 1: Write the five replacement gates**

```rust
    /// No property may describe itself as an alias, because no property IS one any
    /// more — `Tool::param_aliases` holds the accept-set and the schema advertises
    /// exactly one name per concept. Reds if a collapsed alias is reintroduced as a
    /// property, which is the regression this collapse invites.
    ///
    /// Scoped to the two prose forms the corpus actually used (`"Alias for "`,
    /// `"(alias of "`). `read_file`'s `offset`/`limit` say "Native-Read-style alias"
    /// and are deliberately NOT matched: they are a second calling convention, not a
    /// rename, and remain advertised on purpose.
    #[tokio::test]
    async fn no_schema_property_declares_itself_an_alias() {
        let (_dir, server) = make_server().await;
        let mut offenders = Vec::new();
        for t in &server.tools {
            let schema = t.input_schema();
            let Some(props) = schema.get("properties").and_then(|p| p.as_object()) else {
                continue;
            };
            for (name, def) in props {
                let Some(d) = def.get("description").and_then(|v| v.as_str()) else {
                    continue;
                };
                if d.starts_with("Alias for ") || d.contains("(alias of ") {
                    offenders.push(format!(
                        "{}.{name}: description declares an alias — move it to \
                         param_aliases() and delete the property",
                        t.name()
                    ));
                }
            }
        }
        assert!(
            server.tools.len() >= 15,
            "truncated registry: {} tools",
            server.tools.len()
        );
        assert!(offenders.is_empty(), "{}", offenders.join("\n  "));
    }

    /// The honesty gate, inverted. A name in `param_aliases()` must NOT also be a
    /// property: advertising it re-creates the ambiguity the collapse removed, and
    /// makes `required` unstateable again — which is what produced the API-illegal
    /// top-level `anyOf` (see `no_tool_schema_declares_a_top_level_combinator`).
    #[tokio::test]
    async fn every_declared_alias_is_absent_from_the_schema() {
        let (_dir, server) = make_server().await;
        let mut offenders = Vec::new();
        let mut checked = 0usize;
        for t in &server.tools {
            let schema = t.input_schema();
            let props = schema.get("properties").and_then(|p| p.as_object());
            for (received, canonical) in t.param_aliases() {
                checked += 1;
                if props.is_some_and(|p| p.contains_key(*received)) {
                    offenders.push(format!(
                        "{}: {received:?} is both a declared alias and an advertised \
                         property; delete the property",
                        t.name()
                    ));
                }
                if !props.is_some_and(|p| p.contains_key(*canonical)) {
                    offenders.push(format!(
                        "{}: alias {received:?} canonicalises to {canonical:?}, which is \
                         not an advertised property — the rewrite would produce a key no \
                         caller can discover",
                        t.name()
                    ));
                }
            }
        }
        assert!(
            checked >= 20,
            "expected the collapsed alias population, saw {checked} — this sweep is \
             vacuous if the declarations went missing"
        );
        assert!(offenders.is_empty(), "{}", offenders.join("\n  "));
    }

    /// PER ALIAS, not per tool: an aggregate cannot verify a per-member claim. Drives
    /// the real dispatch path, because a direct `call()` bypasses the normalizer and
    /// would prove nothing.
    #[tokio::test]
    async fn every_declared_alias_is_normalized_and_announced() {
        let (_dir, server) = make_server().await;
        let mut checked = 0usize;
        for t in &server.tools {
            for (received, canonical) in t.param_aliases() {
                checked += 1;
                let mut input = serde_json::json!({});
                input[*received] = serde_json::json!("probe-value");
                let corrections = crate::tools::param_alias::normalize_params(
                    &mut input,
                    t.param_aliases(),
                );
                assert!(
                    input.get(*received).is_none(),
                    "{}: {received:?} survived normalization",
                    t.name()
                );
                assert_eq!(
                    input[*canonical],
                    serde_json::json!("probe-value"),
                    "{}: {received:?} did not land on {canonical:?}",
                    t.name()
                );
                let notice = crate::tools::param_alias::correction_notice(
                    t.name(),
                    &corrections,
                )
                .unwrap_or_else(|| panic!("{}: {received:?} produced no notice", t.name()));
                assert!(
                    notice.contains(received) && notice.contains(t.name()),
                    "{}: notice must name the key and the tool: {notice}",
                    t.name()
                );
            }
        }
        assert!(checked >= 20, "vacuous: only {checked} aliases seen");
    }

    /// `call_content` is where normalization happens, so a tool that OVERRIDES it opts
    /// out of the mechanism entirely — silently. `Onboarding` is the only override in
    /// the tree (`src/tools/onboarding.rs`). This gate is a hand-list because the trait
    /// gives no way to ask "did you override this"; keeping the list short is the point.
    #[tokio::test]
    async fn call_content_overriders_declare_no_aliases() {
        const OVERRIDES_CALL_CONTENT: &[&str] = &["onboarding"];
        let (_dir, server) = make_server().await;
        let mut seen = 0usize;
        for t in &server.tools {
            if !OVERRIDES_CALL_CONTENT.contains(&t.name()) {
                continue;
            }
            seen += 1;
            assert!(
                t.param_aliases().is_empty(),
                "{} overrides call_content AND declares aliases, so its aliases are \
                 never normalized or announced. Either drop the override or normalize \
                 inside it.",
                t.name()
            );
        }
        assert_eq!(
            seen,
            OVERRIDES_CALL_CONTENT.len(),
            "OVERRIDES_CALL_CONTENT names a tool that is not registered; re-derive it \
             with grep(pattern=\"fn call_content\", glob=\"src/**/*.rs\")"
        );
    }
```

- [ ] **Step 2: Delete the four old gates and their now-unused helpers**

Delete the items listed under **Files**. `cargo clippy` will name anything left unused.

- [ ] **Step 3: Run the tests**

Run: `cargo test --workspace 2>&1`
Expected: PASS. The Task 4/5 red is now resolved.

- [ ] **Step 3a: Add a fifth gate — `read_file`'s two extra alias pairs**

Added after Task 4's review. `ReadFile::param_aliases()` is a THIRD copy of the path
accept-set and deliberately does not return `crate::fs::PATH_PARAM_ALIAS_MAP`: it adds
`("output_id", "path")` and `("file_id", "path")`, which that constant does not carry.
`path_aliases_and_alias_map_agree` pins the other two copies against each other and
cannot see this one, and **none of the four gates above catches its narrowing** —
`every_declared_alias_is_absent_from_the_schema`'s non-vacuity floor is `checked >= 20`
against a live population of 26, so dropping two pairs stays green.

What a narrowing costs, measured: `read_file(output_id=…, heading=…)` starts refusing
with "missing required parameter 'path'" (the `call()` fallback resolves the alias into
a local and never writes `input["path"]`, so `markdown::read` re-resolves from `path` +
`PATH_PARAM_ALIASES` only), and a plain `read_file(output_id="@tool_x")` silently loses
its `corrections` advisory while still succeeding. `output_id` is the highest-traffic
alias in the corpus, so the silent branch is the common one.

Assert that `ReadFile.param_aliases()` contains both `("output_id", "path")` and
`("file_id", "path")` — two lines, in `src/server.rs` beside the other four gates. The
fixture-line annotation on `read_file.rs:57` states the same fact in prose; this is the
half that reds.

- [ ] **Step 4: Observe a RED for each new gate**

| mutation | must red |
|---|---|
| re-add `"file_path": {"type":"string","description":"Alias for path"}` to `create_file` | `no_schema_property_declares_itself_an_alias` **and** `every_declared_alias_is_absent_from_the_schema` |
| change `edit_code`'s `("content","body")` to `("content","bodyy")` | `every_declared_alias_is_absent_from_the_schema` (canonical not advertised) |
| make `normalize_params` return `Vec::new()` early | `every_declared_alias_is_normalized_and_announced` |
| add `("x","path")` to `Onboarding::param_aliases` | `call_content_overriders_declare_no_aliases` |
| replace `ReadFile::param_aliases()`'s array with `crate::fs::PATH_PARAM_ALIAS_MAP` | the Step 3a gate |

Revert each. Record all five in the commit message.

- [ ] **Step 5: Run the full gate, then commit**

---

## Task 8: Ratchet the surface budget

**Files:**
- Modify: `src/server.rs` (`TOOL_SURFACE_CHAR_BUDGET` and its log comment)

- [ ] **Step 1: Measure**

Run: `cargo test --lib tool_surface_report_lengths -- --nocapture 2>&1`
Read the `TOTAL (N tools)` line. **Use that number; do not compute or estimate one.**

- [ ] **Step 2: Set the constant to the exact measured total and add a log entry**

Follow the existing entries' form: state what the bytes bought, or in this case what was
removed and why it was not padding. Note that ~26 duplicate properties went and that the
saving is removed rather than banked, per the constant's own rule.

- [ ] **Step 3: Verify**

Run: `cargo test --lib tool_surface_under_budget tool_surface_report_lengths -- --nocapture 2>&1`
Expected: PASS with `headroom 0`.

- [ ] **Step 4: Commit**

---

## Task 9: Verify the real wire, and record the outcome

A green suite is not evidence that the served surface changed — the gates read
`input_schema()`, not `tools/list`.

**Files:**
- Create: `docs/issues/` entry only if a defect is found. Otherwise no file changes.

- [ ] **Step 1: Build and probe the live surface**

```bash
cargo rb
```
Then run a `tools/list` probe against the built binary with a project active and assert, in
the returned JSON: zero properties named `file_path`/`relative_path`/`file`/`output_id`, and
zero top-level `anyOf`/`oneOf`/`allOf`. **`name`/`name_path`/`root` must still be present** —
`symbols` and `librarian` are out of scope, and their absence would mean scope leaked.

- [ ] **Step 2: Exercise one corrected call end to end**

Reconnect (`/mcp`) and call `read_file(file_path="Cargo.toml", toml_key="package")`.
Expected: the file content **and** a `corrections` note naming `file_path` and `path`.

- [ ] **Step 3: Exercise the compact-text path specifically**

Call `grep(pattern="^name =", file_path="Cargo.toml")` — `grep` is `OutputForm::Text` and
carries the `file_path` alias, so this is the render path that regressed for
`workspace_notice`.
Expected: the match lines **and** a `⚠` line naming `file_path` → `path`. Confirm it on the
wire, not only in a test: before this change the identical call returns the matches with no
advisory at all (measured 2026-09-10), so the difference is observable.

- [ ] **Step 4: Append the outcome to the session log**

Append a `W-N` win (or `F-N` friction if anything above failed) to the project's
session-log tracker via `doc(action="append_entry")`, citing the measured budget delta and
the three wire probes. Consult `docs/TAXONOMY.md` for the exact call and artifact id.

- [ ] **Step 5: Final full gate, then commit**

---

## Execution Record — completed 2026-09-11

All nine tasks executed 2026-09-10/11 via `superpowers:subagent-driven-development`, verified on
the live wire, and shipped to `origin/experiments`.

**The checkboxes below are NOT ticked, deliberately, and that is the honest state rather than an
oversight.** Steps were executed by dispatched subagents whose completion evidence is the commit
diff, the observed RED, and the four-number gate counts in each task's report — not a tick. Back-
filling 49 boxes now would assert per-step completion nobody re-verified, converting a record into
a claim. Read the commits below as the execution record; read the boxes as the plan's original
shape.

### What shipped

| commit | patch-id | what |
|---|---|---|
| `13859878` | — | five measured alias/schema gaps repaired |
| `d5a1fea2` | — | `Scope::parse` refuses unrecognized values instead of silently defaulting to `Project` |
| `8b396343` | `d2cdcc3c…` | `symbols` four name params → two, mode resolved with the pattern |
| `4d78c48a` | `8899f54a…` | a declared alias may never name a parameter in `required`, plus the gate |
| `295a928e` | `7432ae74…` | the advisory announced on the ERROR path too |
| `70c5e02a` | — | `count-with-members.sh` (intervention `I-10`, routed from `bug-fix-session-log:F-133`) |

Tasks 1–8 (the normalizer, `Tool::param_aliases`, the render paths, the file and symbol tool
collapses, the coupled doc surfaces, the gate replacement, the budget ratchet) landed across
earlier commits on `experiments`.

### Four places reality contradicted this plan, each verified rather than assumed

1. **"All three render paths" was wrong — there are four.** The Architecture paragraph above, the
   governing ADR's Consequences, and three separate task reviews all enumerated three. Every
   advisory consumption site sits below the `?` on `self.call(input, ctx).await`, so an `Err`
   returns before the advisory is attached. Filed as `50ac8439bae8b9bf`, fixed at `295a928e`,
   archived as `50ac8439bae8b9bf`. **The enumeration itself was the blind spot** — every review
   checked that three were covered and none asked whether three was the right number. Its residue
   is still open as `de47783b45cb4d09`: the fix closes the path for `RecoverableError` and not for
   a plain `anyhow` error, which is the same sentence failing on the other of two error types.

2. **`symbols` was explicitly out of scope and was collapsed anyway.** Self-Review below records
   *"`symbols` and `librarian` appear in no task"*, and Task 9 Step 1 asserted their params were
   still present so scope could not leak silently — that guard worked as designed. The collapse
   happened later, under a separate operator directive, and fixed a verified defect the plan never
   knew about: `is_name_path` read key PRESENCE while `pattern` resolved by PRECEDENCE, so a key
   that lost the race still flipped the match mode, suppressed the regex refusal, and discarded
   `kind`. A second live defect surfaced with it — the mirrored LSP predicate was unconditionally
   the substring branch, so exact name-path lookups never reached the project-wide path at all.

3. **The `required`/alias contract was not in the plan and is a real hole.** A client validates
   `required` BEFORE the server normalizes, so any parameter that is the canonical of a declared
   alias must not appear in `required` — otherwise a validating client rejects exactly the calls
   the alias exists to repair. Two live violations: `edit_code` (`symbol`, aliased from
   `name_path`) and `grep` (`pattern`, aliased from both `query` and `regex`). Fixed and pinned by
   `no_declared_alias_canonicalises_to_a_required_param`.

4. **`required` is not client-enforced here, and an earlier note in this work stream said it was.**
   Verified on the wire: `grep(path="Cargo.toml")` with no `pattern` reaches the server and returns
   a server-side `RecoverableError`. So the `scope` `oneOf` bought documentation rather than
   refusal, which is why the real fix went into `Scope::parse` (`d5a1fea2`) rather than the schema.

### Open, each with a stated reason rather than neglect

- `de47783b45cb4d09` — the advisory still does not reach a plain `anyhow` error. `route_tool_error`'s
  narrowness there is a deliberate security property (an error oracle over HTTP leaks filesystem
  layout); `Context` prepends over the tool's own message and `format!` drops the `.source()` chain.
- `1e11cf9357136e0e` — the buffered envelope drops a tool's OWN `corrections`, so whether a caller
  learns their request was reinterpreted depends on how big the answer was.
- `cb19a7d83a727403` — the smoke scripts call `get_symbols_overview`, registered nowhere, five times
  each; a no-name `symbols` call returns a directory listing rather than failing, so
  `assert_symbols_found` went green against scenery.

### Not owed

This run has **no deferred-minors doc and never owed one.** The `sdd-ruling-log-2026-11-24` ruling *"Preserve
the run's deferred minors in a committed doc before the workspace is deleted"* belongs to the
**get-guide-section-grain** run (2026-08-27), not to this one — checked against that log's own run
headings. A whole-branch review of this work therefore starts from the diff, not from a list.

## Self-Review

**Spec coverage.** Goals: one advertised name → Tasks 4, 5. Always accepted → Task 1 (`normalize_params` never errors) + the retained per-call fallbacks (Task 4 Step 2, Task 5 Step 4). Announced on every shape → Task 3. Structurally impossible to forget → Task 3 (one boundary) + Task 7 gate 3 (per alias) + gate 4 (the override hole). Non-goals: `offset`/`limit`, `symbols` and `librarian` appear in no task, and Task 9 Step 1 asserts their params are still present so scope cannot leak silently; no task makes an alias an error. Design §1 → Task 2; §2 → Task 3 Step 3; §3 → Task 3 Steps 4/6; §4 → Task 4 Step 2, Task 5 Step 4; §5 → Task 5 Step 3. Inventory rows all mapped (`grep` → Task 4; `symbols`/`librarian` explicitly unmapped). Gate replacement → Task 7. Coupled surfaces → Task 6. Budget → Task 8. Testing → Tasks 1/3/7 plus Task 9 for the wire.

**Authority consistency.** The advisory field is `corrections` in every task that writes it (Task 1's `correction_notice`, Task 3's three sites, Task 6's README text, Task 9's two probes). `warning` appears in this plan only where it names the rejected alternative. If a task ever writes `warning`, it contradicts `docs/trackers/ledgers/adr/2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and.md` and is wrong regardless of what this plan says.

**Placeholder scan.** No TBD/TODO. Every code step carries real code. The two places that say "read the existing helper and reuse it verbatim" (Task 3 Step 1's `make_ctx`, Task 5 Step 4's `grep`) are deliberate: inventing a fixture name that does not exist would be worse than naming the lookup, and both name the exact command to run.

**Type consistency.** `AliasMap`, `Correction { received, canonical, conflicted }`, `normalize_params(&mut Value, AliasMap) -> Vec<Correction>`, `correction_notice(&str, &[Correction]) -> Option<String>` are used identically in Tasks 1, 3 and 7. `param_aliases()` returns `AliasMap` everywhere. `PATH_PARAM_ALIAS_MAP` is `pub(crate)` in `src/fs/mod.rs` and referenced as `crate::fs::PATH_PARAM_ALIAS_MAP` in Tasks 4, 5, 6.

**One risk the plan carries deliberately.** Task 4 commits with four gates red, resolved in Task 7. The alternative — deleting the gates before the properties — leaves the tree with no alias policing at all for two tasks. A stated red is better than a silent gap, and Task 4 Step 4 requires the commit message to say so.
