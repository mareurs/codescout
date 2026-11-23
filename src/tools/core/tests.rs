use super::*;

#[test]
fn tool_context_has_progress_field() {
    // Compile-only test: ensures the progress field exists and has the right type.
    fn _check_progress_field_type(_ctx: &ToolContext) {
        let _p: &Option<std::sync::Arc<crate::tools::progress::ProgressReporter>> = &_ctx.progress;
    }
}

#[test]
fn parse_bool_param_handles_all_variants() {
    use serde_json::json;
    // Native JSON booleans
    assert!(parse_bool_param(&json!(true)));
    assert!(!parse_bool_param(&json!(false)));
    // String booleans (sent by Claude Code MCP client)
    assert!(parse_bool_param(&json!("true")));
    assert!(!parse_bool_param(&json!("false")));
    // Missing / null / wrong type → false
    assert!(!parse_bool_param(&json!(null)));
    assert!(!parse_bool_param(&json!(42)));
    assert!(!parse_bool_param(&json!("yes")));
}

#[test]
fn optional_bool_param_returns_none_when_absent() {
    use serde_json::json;
    assert_eq!(optional_bool_param(&json!({}), "flag"), None);
    assert_eq!(optional_bool_param(&json!({"flag": null}), "flag"), None);
}

#[test]
fn optional_bool_param_coerces_strings() {
    use serde_json::json;
    assert_eq!(optional_bool_param(&json!({"x": true}), "x"), Some(true));
    assert_eq!(optional_bool_param(&json!({"x": false}), "x"), Some(false));
    assert_eq!(optional_bool_param(&json!({"x": "true"}), "x"), Some(true));
    assert_eq!(
        optional_bool_param(&json!({"x": "false"}), "x"),
        Some(false)
    );
    assert_eq!(optional_bool_param(&json!({"x": "yes"}), "x"), None);
    assert_eq!(optional_bool_param(&json!({"x": 42}), "x"), None);
}

#[test]
fn optional_u64_param_coerces_strings() {
    use serde_json::json;
    assert_eq!(optional_u64_param(&json!({}), "n"), None);
    assert_eq!(optional_u64_param(&json!({"n": null}), "n"), None);
    assert_eq!(optional_u64_param(&json!({"n": 42}), "n"), Some(42));
    assert_eq!(optional_u64_param(&json!({"n": "42"}), "n"), Some(42));
    assert_eq!(optional_u64_param(&json!({"n": " 7 "}), "n"), Some(7));
    assert_eq!(optional_u64_param(&json!({"n": "abc"}), "n"), None);
    assert_eq!(optional_u64_param(&json!({"n": "-1"}), "n"), None);
}

#[test]
fn optional_array_param_returns_none_when_absent() {
    use serde_json::json;
    assert_eq!(optional_array_param(&json!({}), "a"), None);
    assert_eq!(optional_array_param(&json!({"a": null}), "a"), None);
}

#[test]
fn optional_array_param_native_array() {
    use serde_json::json;
    assert_eq!(
        optional_array_param(&json!({"a": [1, 2, 3]}), "a"),
        Some(vec![json!(1), json!(2), json!(3)])
    );
}

#[test]
fn optional_array_param_string_encoded_array() {
    use serde_json::json;
    // String-encoded JSON array of strings
    assert_eq!(
        optional_array_param(&json!({"a": "[\"x\",\"y\"]"}), "a"),
        Some(vec![json!("x"), json!("y")])
    );
    // String-encoded array of objects
    assert_eq!(
        optional_array_param(&json!({"a": "[{\"k\":1},{\"k\":2}]"}), "a"),
        Some(vec![json!({"k": 1}), json!({"k": 2})])
    );
    // Non-array string → None
    assert_eq!(
        optional_array_param(&json!({"a": "not an array"}), "a"),
        None
    );
    // String-encoded non-array JSON → None
    assert_eq!(optional_array_param(&json!({"a": "{}"}), "a"), None);
    // Number → None
    assert_eq!(optional_array_param(&json!({"a": 42}), "a"), None);
}

#[test]
fn recoverable_error_stores_message() {
    let e = RecoverableError::new("path not found");
    assert_eq!(e.message, "path not found");
    assert!(e.hint().is_none());
}

#[test]
fn recoverable_error_stores_hint() {
    let e = RecoverableError::with_hint("path not found", "use tree to explore");
    assert_eq!(e.message, "path not found");
    assert_eq!(e.hint(), Some("use tree to explore"));
}

#[test]
fn recoverable_error_display_shows_message() {
    // BUG-052 regression: Display now surfaces both message AND attached
    // guidance text. Previously only `self.message` was emitted, which
    // hid hint/warning/must_follow content from `to_string()` consumers.
    let e = RecoverableError::with_hint("file missing", "check the path");
    let s = e.to_string();
    assert!(s.contains("file missing"), "must keep message: {s}");
    assert!(s.contains("check the path"), "must surface hint: {s}");
}

#[test]
fn require_u64_param_accepts_integer() {
    let input = serde_json::json!({ "n": 42 });
    assert_eq!(require_u64_param(&input, "n").unwrap(), 42);
}

#[test]
fn require_u64_param_accepts_string_encoded_integer() {
    // LLMs sometimes quote integers — we must tolerate this.
    let input = serde_json::json!({ "n": "11" });
    assert_eq!(require_u64_param(&input, "n").unwrap(), 11);
}

#[test]
fn require_u64_param_rejects_non_numeric_string() {
    let input = serde_json::json!({ "n": "abc" });
    assert!(require_u64_param(&input, "n").is_err());
}

#[test]
fn require_u64_param_rejects_negative_string() {
    let input = serde_json::json!({ "n": "-5" });
    assert!(require_u64_param(&input, "n").is_err());
}

#[test]
fn require_str_param_or_hint_prefers_canonical_over_alias() {
    use serde_json::json;
    let input = json!({ "path": "canonical.rs", "file_path": "alias.rs" });
    let got = require_str_param_or_hint(&input, "path", &["file_path"], "hint").unwrap();
    assert_eq!(got, "canonical.rs");
}

#[test]
fn require_str_param_or_hint_falls_back_to_alias() {
    use serde_json::json;
    let input = json!({ "file_path": "alias.rs" });
    let got = require_str_param_or_hint(&input, "path", &["file_path"], "hint").unwrap();
    assert_eq!(got, "alias.rs");
}

#[test]
fn require_str_param_or_hint_missing_surfaces_custom_hint() {
    use serde_json::json;
    let err = require_str_param_or_hint(&json!({}), "path", &["file_path"], "call it like X")
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("call it like X"),
        "custom hint should surface: {err}"
    );
}

#[test]
fn require_str_param_or_hint_non_string_surfaces_custom_hint() {
    use serde_json::json;
    let err = require_str_param_or_hint(&json!({ "path": 42 }), "path", &[], "call it like X")
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("call it like X"),
        "custom hint should surface on type error: {err}"
    );
}

/// BL-3 Class B / `docs/issues/archive/2026-08-15-conditionally-required-params-advertised-optional.md`.
///
/// Class A put the *requirement* in the schema description. Class B is the other
/// half: when the tool refuses anyway, the refusal must teach the call rather than
/// restate the error. Roughly 13 of 34 live schema errors carried the generic
/// template, which says only what the reader already knows:
///
/// ```text
/// missing 'symbol' parameter — Add the required 'symbol' parameter to the tool call.
/// ```
///
/// The project already ruled on this principle in
/// `docs/issues/archive/2026-06-04-edit-file-old-string-miss-no-closest-match.md`:
/// a bare "not found" was a defect *because the tool was holding the content needed
/// to help*. The server knows the parameter's name, type and purpose at the moment
/// it rejects.
///
/// Runs through the real emitter, so a name that loses its hint fails here.
#[test]
fn a_missing_required_param_teaches_the_call_instead_of_restating_the_error() {
    use serde_json::json;

    for name in [
        "symbol",
        "old_string",
        "command",
        "pattern",
        "query",
        "content",
        "topic",
    ] {
        let err = crate::tools::require_str_param(&json!({}), name)
            .expect_err("an absent required param must be refused")
            .to_string();
        assert!(
            !err.contains("Add the required"),
            "{name}: the generic template restates the error instead of teaching the \
             call — got: {err}"
        );
        assert!(
            err.contains(&format!("{name}=")),
            "{name}: the hint must show a concrete call shape, e.g. `{name}=…` — got: {err}"
        );
    }
}

/// The half a shared name→hint table provably cannot cover, and the reason this
/// fix is not one table lookup.
///
/// `path` is three different things across its three `require_str_param` call
/// sites: a file awaiting approval (`approve_write`), a project **directory**
/// (`workspace(activate)`), and a library root (`library(register)`). A single
/// global hint for `path` would be confidently wrong in two of the three — worse
/// than the generic template it replaces, because it reads as authoritative.
///
/// Asserting the hints are pairwise DISTINCT is what pins that: no shared table
/// entry can satisfy this test.
#[tokio::test]
async fn one_param_name_meaning_three_things_gets_three_hints() {
    use serde_json::json;
    let ctx = bare_ctx().await;

    // `approve_write` runs `guard_worktree_write` and requires an active project
    // *before* it reads `path`, so a bare ctx never reaches the param check — it
    // fails with "No active project" instead, which would pass a laxer assertion
    // for entirely the wrong reason.
    let dir = tempfile::tempdir().unwrap();
    let rooted = rooted_ctx(dir.path()).await;
    let approve = crate::tools::approve_write::ApproveWrite
        .call(json!({}), &rooted)
        .await
        .expect_err("approve_write without `path` must be refused")
        .to_string();
    let activate = crate::tools::config::ActivateProject
        .call(json!({}), &ctx)
        .await
        .expect_err("workspace(activate) without `path` must be refused")
        .to_string();
    let register = crate::tools::library::RegisterLibrary
        .call(json!({}), &ctx)
        .await
        .expect_err("library(register) without `path` must be refused")
        .to_string();

    for (label, err) in [
        ("approve_write", &approve),
        ("activate_project", &activate),
        ("register_library", &register),
    ] {
        // Assert the refusal is the one under test. Without this the row can pass
        // on an unrelated early error — `approve_write` runs `guard_worktree_write`
        // before reading `path`, and did exactly that on the first run.
        assert!(
            err.contains("missing 'path'"),
            "{label}: expected the missing-`path` refusal, got something else: {err}"
        );
        assert!(
            !err.contains("Add the required"),
            "{label}: still emitting the generic template — got: {err}"
        );
    }

    assert_ne!(
        approve, activate,
        "approve_write wants a file, workspace(activate) wants a directory — one hint \
         cannot be right for both"
    );
    assert_ne!(
        activate, register,
        "workspace(activate) wants a project root, library(register) wants a library \
         root — one hint cannot be right for both"
    );
    assert_ne!(approve, register, "these want different things too");
}

/// Caught by live verification, not by the unit test above — which is the point.
///
/// `a_missing_required_param_teaches_the_call_…` exercises `require_str_param`, the
/// shared helper. `memory` does not always reach it: `topic` goes through a private
/// `require_topic_param` with its own hardcoded hint, so the table entry was bypassed
/// and the live server still answered:
///
/// ```text
/// missing 'topic' parameter — Add the required 'topic' parameter to the tool call.
/// ```
///
/// while `query` on the same tool already showed the new hint. A test written to the
/// mechanism cannot see a call site that skips the mechanism. This one drives the
/// real tool, so it can.
#[tokio::test]
async fn memorys_runtime_required_params_teach_the_call_through_the_real_tool() {
    use serde_json::json;
    let dir = tempfile::tempdir().unwrap();
    let ctx = rooted_ctx(dir.path()).await;

    // (action, the param omitted). All are required at runtime but absent from the
    // schema's `required` array — exactly the shape BL-3 is about, and the only one
    // reachable through a schema-validating client.
    for (action, param) in [("read", "topic"), ("recall", "query")] {
        let err = crate::tools::memory::Memory
            .call(json!({ "action": action }), &ctx)
            .await
            .expect_err("a runtime-required param must be refused when absent")
            .to_string();

        assert!(
            err.contains(&format!("missing '{param}'")),
            "action={action}: expected the missing-`{param}` refusal, got something \
             else entirely: {err}"
        );
        assert!(
            !err.contains("Add the required"),
            "action={action}: `{param}` still emits the generic template — a call site \
             that bypasses require_str_param bypasses the hint table with it: {err}"
        );
        assert!(
            err.contains(&format!("{param}=")),
            "action={action}: the hint must show a concrete call shape: {err}"
        );
    }
}

#[test]
fn require_path_param_accepts_unified_aliases() {
    use serde_json::json;
    // Symbol tools (references/edit_code/call_graph/symbol_at) route through this
    // shared helper; it must accept the same unified alias set as the file tools.
    assert_eq!(
        crate::fs::require_path_param(&json!({ "file_path": "src/x.rs" })).unwrap(),
        "src/x.rs"
    );
    assert_eq!(
        crate::fs::require_path_param(&json!({ "relative_path": "src/y.rs" })).unwrap(),
        "src/y.rs"
    );
    // Canonical `path` still wins when both are present.
    assert_eq!(
        crate::fs::require_path_param(&json!({ "path": "canon.rs", "file_path": "alias.rs" }))
            .unwrap(),
        "canon.rs"
    );
}

#[test]
fn recoverable_error_downcasts_from_anyhow() {
    let e: anyhow::Error = RecoverableError::new("test error").into();
    assert!(
        e.downcast_ref::<RecoverableError>().is_some(),
        "must be recoverable via downcast"
    );
}

#[test]
fn recoverable_error_with_warning_stores_warning_variant() {
    let e = RecoverableError::with_warning("too many results", "narrow with path=");
    assert_eq!(e.message, "too many results");
    assert!(matches!(e.guidance, Some(Guidance::Warning(ref s)) if s == "narrow with path="));
}

#[test]
fn recoverable_error_with_must_follow_stores_must_follow_variant() {
    let e = RecoverableError::with_must_follow("heading too large", "IRON LAW #6: use @file_xxx");
    assert_eq!(e.message, "heading too large");
    assert!(
        matches!(e.guidance, Some(Guidance::MustFollow(ref s)) if s == "IRON LAW #6: use @file_xxx")
    );
}

#[test]
fn recoverable_error_with_hint_still_produces_hint_variant() {
    let e = RecoverableError::with_hint("not found", "check path");
    assert!(matches!(e.guidance, Some(Guidance::Hint(ref s)) if s == "check path"));
    assert_eq!(e.hint(), Some("check path"));
}

/// `to_body` is the one renderer the MCP server and `codescout call` share: the guidance goes
/// under its variant's field name, and `extra` keys land at the top level.
// mutation: write every guidance under "hint", or skip the `extra` splice.
#[test]
fn to_body_names_the_guidance_field_by_variant_and_splices_extra() {
    use serde_json::json;
    assert_eq!(
        RecoverableError::with_hint("m", "t").to_body(),
        json!({"ok": false, "error": "m", "hint": "t"})
    );
    assert_eq!(
        RecoverableError::with_warning("m", "t").to_body(),
        json!({"ok": false, "error": "m", "warning": "t"})
    );
    assert_eq!(
        RecoverableError::with_must_follow("m", "t").to_body(),
        json!({"ok": false, "error": "m", "must_follow": "t"})
    );
    assert_eq!(
        RecoverableError::new("m").to_body(),
        json!({"ok": false, "error": "m"})
    );
    assert_eq!(
        RecoverableError::with_hint("m", "t")
            .with_extra("k", json!(1))
            .to_body(),
        json!({"ok": false, "error": "m", "hint": "t", "k": 1})
    );
}

/// BUG-052: `Display` (i.e. `to_string()`) must surface the attached
/// guidance text, not just `self.message`. Test authors and log readers
/// previously had to downcast and call `hint()`/match `guidance` to see
/// the extra context — easy to miss.
#[test]
fn display_includes_hint_text() {
    let e = RecoverableError::with_hint("not found", "check the path");
    let s = e.to_string();
    assert!(s.contains("not found"), "must keep message: {s}");
    assert!(s.contains("check the path"), "must surface hint text: {s}");
}

#[test]
fn display_includes_warning_text() {
    let e = RecoverableError::with_warning("too many results", "narrow with path=");
    let s = e.to_string();
    assert!(
        s.contains("narrow with path="),
        "must surface warning text: {s}"
    );
}

#[test]
fn display_includes_must_follow_text() {
    let e = RecoverableError::with_must_follow("heading too large", "IRON LAW #6: use @file_xxx");
    let s = e.to_string();
    assert!(
        s.contains("IRON LAW #6"),
        "must surface must_follow text: {s}"
    );
}

#[test]
fn display_no_guidance_just_message() {
    let e = RecoverableError::new("simple error");
    assert_eq!(
        e.to_string(),
        "simple error",
        "no guidance attached → Display is just the message"
    );
}

#[test]
fn recoverable_error_extra_fields_roundtrip() {
    let mut e = RecoverableError::new("heading too large");
    e.extra
        .insert("file_id".into(), serde_json::json!("@file_abc"));
    e.extra.insert(
        "section_map".into(),
        serde_json::json!([{"level": 2, "text": "## X", "line": 10}]),
    );
    assert_eq!(e.extra["file_id"], "@file_abc");
    assert_eq!(e.extra["section_map"][0]["line"], 10);
}

#[test]
fn is_regex_like_detects_alternation() {
    assert!(is_regex_like("foo|bar"));
    assert!(is_regex_like("foo|bar|baz"));
}

#[test]
fn is_regex_like_detects_wildcards() {
    assert!(is_regex_like("foo.*bar"));
    assert!(is_regex_like("foo.+bar"));
    assert!(is_regex_like("foo.?bar"));
}

#[test]
fn is_regex_like_detects_anchors() {
    assert!(is_regex_like("^main"));
    assert!(is_regex_like("name$"));
}

#[test]
fn is_regex_like_detects_character_classes_with_range() {
    assert!(is_regex_like("[A-Z]foo"));
    assert!(is_regex_like("bar[0-9]"));
}

#[test]
fn is_regex_like_detects_escape_sequences() {
    assert!(is_regex_like(r"\bword"));
    assert!(is_regex_like(r"foo\d+"));
    assert!(is_regex_like(r"\w+bar"));
    assert!(is_regex_like(r"foo\s"));
}

#[test]
fn is_regex_like_detects_grouping() {
    assert!(is_regex_like("(foo|bar)"));
    assert!(is_regex_like("some(thing)"));
}

#[test]
fn is_regex_like_rejects_plain_identifiers() {
    assert!(!is_regex_like("my_function"));
    assert!(!is_regex_like("MyStruct/method"));
    assert!(!is_regex_like("some-name"));
    assert!(!is_regex_like("CamelCase"));
    assert!(!is_regex_like("foo.bar"));
    assert!(!is_regex_like("Vec<String>"));
    assert!(!is_regex_like(""));
}

#[test]
fn is_regex_like_rejects_lone_pipe() {
    assert!(!is_regex_like("|leading"));
    assert!(!is_regex_like("trailing|"));
}

#[test]
fn is_regex_like_rejects_brackets_without_range() {
    assert!(!is_regex_like("[u8]"));
    assert!(!is_regex_like("[i32; 4]"));
}

// ---- call_content auto-buffering tests ----

async fn bare_ctx() -> ToolContext {
    ToolContext {
        agent: crate::agent::Agent::new(None).await.unwrap(),
        lsp: crate::lsp::LspManager::new_arc(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(
            crate::tools::guide_ledger::GuideLedger::mid_session(),
        )),
        workspace_override: None,
    }
}

struct EchoTool {
    result: serde_json::Value,
    user_summary: Option<String>,
}

#[async_trait::async_trait]
impl Tool for EchoTool {
    fn name(&self) -> &str {
        "echo_tool"
    }
    fn description(&self) -> &str {
        "test"
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({})
    }
    async fn call(
        &self,
        _input: serde_json::Value,
        _ctx: &ToolContext,
    ) -> anyhow::Result<serde_json::Value> {
        Ok(self.result.clone())
    }
    fn format_compact(&self, _result: &serde_json::Value) -> Option<String> {
        self.user_summary.clone()
    }
}

/// Make `root` look like a checkout with one linked worktree, the way
/// `list_git_worktrees` reads it: `.git/worktrees/<n>/gitdir` holds the
/// absolute path of the worktree's own `.git`.
fn seed_linked_worktree(root: &std::path::Path, name: &str) -> std::path::PathBuf {
    let wt_root = root.parent().unwrap().join(format!("wt-{name}"));
    std::fs::create_dir_all(&wt_root).unwrap();
    let entry = root.join(".git").join("worktrees").join(name);
    std::fs::create_dir_all(&entry).unwrap();
    std::fs::write(
        entry.join("gitdir"),
        format!("{}/.git\n", wt_root.display()),
    )
    .unwrap();
    wt_root
}

async fn echo_once(ctx: &ToolContext) -> String {
    let tool = EchoTool {
        result: serde_json::json!({"key": "value"}),
        user_summary: None,
    };
    let content = tool.call_content(serde_json::json!({}), ctx).await.unwrap();
    content[0]
        .as_text()
        .map(|t| t.text.clone())
        .unwrap_or_default()
}

// ---- the displaced-default notice must actually REACH a result before it is spent ----
//
// `Agent::displaced_default_notice` is once-per-move, so a notice that is "delivered"
// into a result shape that cannot carry it is a notice lost for good. The carrier used
// to be `inject_notice`, which writes into a JSON OBJECT only: a bare string (every
// no-echo write answers `"ok"`) or an array swallowed it, and the caller was marked
// told anyway. Measured by an Opus review of the integrated branch, 2026-10-16: after a
// subagent moved the default, the parent's unpinned `memory(action="write")` landed in
// the foreign root and answered `"ok"`, and its NEXT call carried no notice either.

/// A ctx whose agent has been moved off home by `sess-1/agent-a`, plus the foreign
/// dir that must outlive the test.
async fn displaced_ctx() -> (tempfile::TempDir, tempfile::TempDir, ToolContext) {
    let home = tempfile::tempdir().unwrap();
    let foreign = tempfile::tempdir().unwrap();
    let foreign_root = foreign.path().canonicalize().unwrap();
    let mut ctx = bare_ctx().await;
    ctx.agent = crate::agent::Agent::new(Some(home.path().canonicalize().unwrap()))
        .await
        .unwrap();
    ctx.agent
        .activate(foreign_root.clone(), Some(false))
        .await
        .unwrap();
    ctx.agent
        .note_activation(&foreign_root, Some("sess-1/agent-a"))
        .await;
    (home, foreign, ctx)
}

/// Every content block of one call, as text.
async fn call_as(ctx: &ToolContext, caller: &str, result: serde_json::Value) -> Vec<String> {
    let tool = EchoTool {
        result,
        user_summary: None,
    };
    crate::tools::session_key::scope_caller(
        Some(caller.to_string()),
        tool.call_content(serde_json::json!({}), ctx),
    )
    .await
    .unwrap()
    .iter()
    .filter_map(|c| c.as_text().map(|t| t.text.clone()))
    .collect()
}

#[tokio::test]
async fn the_displaced_notice_is_carried_by_a_bare_string_result_and_only_then_spent() {
    let (_h, _f, ctx) = displaced_ctx().await;

    let first = call_as(&ctx, "sess-1", serde_json::json!("ok")).await;
    let all = first.join("\n");
    assert!(
        all.contains("sess-1/agent-a"),
        "a bare-string result must still carry the notice: {all}"
    );
    // The answer survives: promoted to `{status: ...}`, the same one-shape promotion
    // `annotate_write_root` makes, never dropped.
    let primary: serde_json::Value = serde_json::from_str(&first[0]).unwrap();
    assert_eq!(
        primary["status"], "ok",
        "the tool's answer is kept: {primary}"
    );

    // Spent only because it was carried.
    let second = call_as(&ctx, "sess-1", serde_json::json!({"k": "v"})).await;
    assert!(
        !second.join("\n").contains("sess-1/agent-a"),
        "delivered once, not repeated: {second:?}"
    );
}

/// Shapes with no object to write a field into. The result itself must come through
/// byte-for-byte (a tool's answer is not traded for a note), and the notice must
/// still arrive and still be spent exactly once.
#[tokio::test]
async fn the_displaced_notice_reaches_results_that_are_not_objects_without_reshaping_them() {
    for result in [
        serde_json::json!([1, 2, 3]),
        serde_json::json!(42),
        serde_json::json!(null),
        serde_json::json!(true),
    ] {
        let (_h, _f, ctx) = displaced_ctx().await;
        let first = call_as(&ctx, "sess-1", result.clone()).await;
        let primary: serde_json::Value = serde_json::from_str(&first[0]).unwrap();
        assert_eq!(primary, result, "the answer must not be reshaped");
        assert!(
            first[1..].join("\n").contains("sess-1/agent-a"),
            "{result}: the notice must ride a block of its own: {first:?}"
        );
        let second = call_as(&ctx, "sess-1", result.clone()).await;
        assert_eq!(
            second.len(),
            1,
            "{result}: spent after one delivery: {second:?}"
        );
    }
}

/// A result with no object to hold the notice carries it in a block of its own, behind the
/// tool's answer. A client that lays the blocks end to end must not read it as the tail of
/// the answer's last line.
/// docs/issues/2026-10-17-injected-guide-block-is-joined-to-the-tool-text-with-no-newline.md
#[tokio::test]
async fn a_notice_block_beside_a_non_object_result_starts_on_its_own_line() {
    let (_h, _f, ctx) = displaced_ctx().await;
    let tool = EchoTool {
        result: serde_json::json!([1, 2, 3]),
        user_summary: None,
    };
    let blocks = crate::tools::session_key::scope_caller(
        Some("sess-1".to_string()),
        tool.call_content(serde_json::json!({}), &ctx),
    )
    .await
    .unwrap();
    assert!(
        blocks.len() >= 2,
        "premise: the notice must ride a block of its own, got {} block(s)",
        blocks.len()
    );
    assert!(
        crate::tools::guide_emit::seam_defects(&blocks).is_empty(),
        "{:?}",
        crate::tools::guide_emit::seam_defects(&blocks)
    );
}

/// The other half of "do not change result shapes for callers who get no notice": the
/// promotion of a bare string happens ONLY when a notice is being delivered.
#[tokio::test]
async fn a_caller_owed_no_notice_gets_its_result_shape_untouched() {
    let (_h, _f, ctx) = displaced_ctx().await;
    // The mover itself is never told, so nothing may reshape its `"ok"`.
    let out = call_as(&ctx, "sess-1/agent-a", serde_json::json!("ok")).await;
    assert_eq!(out, vec!["\"ok\"".to_string()], "no notice, no reshaping");
    let out = call_as(&ctx, "sess-1/agent-a", serde_json::json!([1, 2])).await;
    assert_eq!(out.len(), 1);
}

/// docs/issues/archive/2026-08-15-worktree-guard-covers-writes-but-not-reads.md
/// docs/issues/archive/2026-09-02-worktree-guard-refuses-writes-and-lets-unpinned-reads-through.md
///
/// `guard_worktree_write` refuses writes on these two facts; reads used to
/// resolve against the main checkout and say nothing.
///
/// **The repeat assertion below is the regression guard, and it used to assert
/// the opposite.** Until 2026-09-02 this test pinned one-shot behaviour —
/// `!second.contains(...)`, "a notice on every call is noise" — and that gate
/// made the notice silent in the only state it exists to report. The notice
/// fires early, while the agent is orienting; a `/mcp` reconnect then clears
/// `project_chosen_this_session` and recreates the ambiguity while re-arming
/// nothing, because only `GuideLedger::clear`/`rekey` restore the key and
/// `activate` — the act that restores it — is also the act that makes the
/// notice unnecessary. Measured on a live transcript: six reconnects, zero
/// notices, including a window holding an unpinned read AND a write refused for
/// worktree ambiguity. Flipping this assertion back to `!` restores that
/// silence, and no other test in the suite would notice.
#[tokio::test]
async fn a_read_says_which_tree_it_answered_from_when_worktrees_are_unchosen() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("main");
    std::fs::create_dir_all(&root).unwrap();
    let wt = seed_linked_worktree(&root, "feat");
    let ctx = rooted_ctx(&root).await;

    let first = echo_once(&ctx).await;
    assert!(
        first.contains("_workspace_notice"),
        "the first read must say which tree it resolved against, got: {first}"
    );
    // Read the notice out of the JSON rather than substring-matching the serialized
    // text: `first` is a JSON document, so on Windows every separator in a path is
    // escaped to `\\` there while `wt.display()` yields single backslashes, and the
    // check could never match. On Linux the two forms coincide, which is why this
    // passed for a year and failed on all three Windows lanes.
    let parsed: serde_json::Value = serde_json::from_str(&first)
        .unwrap_or_else(|e| panic!("echo output is JSON: {e}: {first}"));
    let notice = parsed["_workspace_notice"].as_str().unwrap_or_default();
    assert!(
        notice.contains(&wt.display().to_string()),
        "the notice must name the worktree the caller might mean, got: {notice}"
    );
    assert!(
        first.contains("workspace(action='activate'"),
        "the notice must name a call the caller can actually run, got: {first}"
    );

    let second = echo_once(&ctx).await;
    assert!(
        second.contains("_workspace_notice"),
        "the notice is gated on the CONDITION, not on novelty: while the tree is \
         still unchosen every read is still answering from a tree the caller did \
         not pick, and a one-shot spends its only shot before the caller has any \
         worktree work to do. Got: {second}"
    );
}

/// The escape that makes emitting on every call affordable, and the reason the
/// change above is not simply "more noise".
///
/// A call carrying `workspace_override` has named the tree it means — that is
/// the per-call form of the choice `activate` makes for the session — so there
/// is no default resolution to disclose and nothing the notice could tell the
/// caller that they did not just say. Without this, dropping the one-shot would
/// tax the calls that are already doing the right thing, which is the shape that
/// gets a guard disabled.
#[tokio::test]
async fn a_pinned_read_gets_no_worktree_notice_even_though_the_tree_is_unchosen() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("main");
    std::fs::create_dir_all(&root).unwrap();
    seed_linked_worktree(&root, "feat");

    // Same context the test above proves DOES emit — worktrees present, no
    // project chosen this session — differing only in the pin. That shared
    // origin is what makes this a discriminating test rather than a second
    // assertion about a quiet fixture.
    let mut ctx = rooted_ctx(&root).await;
    let unpinned = echo_once(&ctx).await;
    assert!(
        unpinned.contains("_workspace_notice"),
        "fixture check: this context must emit when unpinned, or the silence \
         asserted below proves nothing, got: {unpinned}"
    );

    ctx.workspace_override = Some(root.clone());
    let pinned = echo_once(&ctx).await;
    assert!(
        !pinned.contains("_workspace_notice"),
        "a call that named its own tree resolved nothing by default, so there is \
         no default to warn about, got: {pinned}"
    );
}

/// docs/issues/archive/2026-09-02-the-worktree-notice-is-injected-then-discarded-by-every-compact-renderer.md
///
/// **The DELIVERY half, which no other test in this file reaches.**
///
/// `a_read_says_which_tree_it_answered_from_when_worktrees_are_unchosen` and its pinned twin
/// prove the notice is *computed* and *injected*. They cannot prove it is *delivered*, and the
/// reason is a property of the fixture, not of the assertions: `EchoTool` leaves `output_form()`
/// at its `Json` default, so those tests take the **pretty-JSON** branch of `call_content` — the
/// branch that preserves an injected field, and the one that ten production tools do not take.
///
/// So the mechanism was fixed, mutation-tested at two sites, and confirmed live in a real
/// response — and was still dropped by `grep`, `tree`, `symbols`, `symbol_at`, `references`,
/// `call_graph`, `read_file`, `read_markdown`, `memory` and `library`, every one of which
/// declares `OutputForm::Text`. Each of those checks was sound about what it measured; none
/// measured this. CLAUDE.md's "mutate the PRODUCTION path" with the emphasis on *which* path:
/// the mutations hit the **decision** (does the notice fire?) and nothing reached the
/// **delivery** (does the caller receive it?).
///
/// The two halves below share one context and differ only in `output_form`, so the pairing is
/// the discriminator: a regression that drops the notice from compact output fails the second
/// assertion while the first stays green — exactly the shape that shipped.
#[tokio::test]
async fn a_compact_rendered_read_still_carries_the_worktree_notice() {
    /// A bulk-locator tool: declares `OutputForm::Text` AND a `format_compact`, which is the
    /// combination `grep`/`tree`/`symbols` ship. `EchoTool` has the second and not the first,
    /// which is precisely why it cannot see this bug.
    struct CompactEchoTool;

    #[async_trait::async_trait]
    impl Tool for CompactEchoTool {
        fn name(&self) -> &str {
            "compact_echo"
        }
        fn description(&self) -> &str {
            "test"
        }
        fn input_schema(&self) -> serde_json::Value {
            serde_json::json!({"type": "object"})
        }
        async fn call(
            &self,
            _input: serde_json::Value,
            _ctx: &ToolContext,
        ) -> anyhow::Result<serde_json::Value> {
            Ok(serde_json::json!({"matches": 3, "files": 2}))
        }
        fn format_compact(&self, result: &serde_json::Value) -> Option<String> {
            Some(format!(
                "{} matches in {} files",
                result["matches"], result["files"]
            ))
        }
        fn output_form(&self) -> OutputForm {
            OutputForm::Text
        }
    }

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("main");
    std::fs::create_dir_all(&root).unwrap();
    let wt = seed_linked_worktree(&root, "feat");
    let ctx = rooted_ctx(&root).await;

    // Control: the Json-form path. This is what the sibling tests exercise, and it stayed green
    // throughout the window in which the bug was live — which is the whole point of pairing it.
    let json_text = echo_once(&ctx).await;
    assert!(
        json_text.contains("_workspace_notice"),
        "fixture check: the JSON branch must carry the notice, or the compact assertion below \
         proves nothing about compact rendering specifically, got: {json_text}"
    );

    let compact = CompactEchoTool
        .call_content(serde_json::json!({}), &ctx)
        .await
        .unwrap();
    let text = compact[0].as_text().map(|t| t.text.clone()).unwrap();

    assert!(
        text.contains("3 matches in 2 files"),
        "the compact summary itself must survive — if this fails the tool's own answer was \
         lost, which is worse than the bug it replaces, got: {text}"
    );
    assert!(
        text.contains(&wt.display().to_string()),
        "a compact-rendered read must still name the tree it answered from; this is the \
         assertion the ten OutputForm::Text tools needed and did not have, got: {text}"
    );
    assert!(
        text.contains("workspace(action='activate'"),
        "and it must still name a call the caller can run, got: {text}"
    );
}

/// The sibling `_workspace_notice` field sits next to a plausible `stdout`
/// answer and loses attention to it — measured twice in one session in
/// docs/issues/archive/2026-08-17-worktree-reads-resolve-against-the-old-project.md.
/// `run_command`'s response is the one shape with a top-level `stdout`
/// string, so the notice must also land inside it, unmissably.
#[tokio::test]
async fn a_worktree_notice_is_prefixed_into_stdout_when_the_response_carries_one() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("main");
    std::fs::create_dir_all(&root).unwrap();
    seed_linked_worktree(&root, "feat");
    let ctx = rooted_ctx(&root).await;

    let tool = EchoTool {
        result: serde_json::json!({"stdout": "3ecb8730 some commit subject", "exit_code": 0}),
        user_summary: None,
    };
    let content = tool
        .call_content(serde_json::json!({}), &ctx)
        .await
        .unwrap();
    let text = content[0]
        .as_text()
        .map(|t| t.text.clone())
        .unwrap_or_default();

    assert!(
        text.contains("_workspace_notice"),
        "the sibling field must still be present: {text}"
    );
    let stdout_field: String = serde_json::from_str::<serde_json::Value>(&text).unwrap()["stdout"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        stdout_field.starts_with('⚠'),
        "the notice must be prefixed into stdout, not just live in a sibling field: {stdout_field}"
    );
    assert!(
        stdout_field.ends_with("3ecb8730 some commit subject"),
        "the original stdout must be preserved verbatim after the prefix: {stdout_field}"
    );
}

/// The other half of the pair: once the caller HAS chosen, the notice has
/// nothing to ask for and must not fire at all — not even once.
#[tokio::test]
async fn an_explicitly_activated_project_gets_no_worktree_notice() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("main");
    std::fs::create_dir_all(&root).unwrap();
    seed_linked_worktree(&root, "feat");
    let ctx = rooted_ctx(&root).await;
    ctx.agent.activate(root.clone(), None).await.unwrap();

    let text = echo_once(&ctx).await;
    assert!(
        !text.contains("_workspace_notice"),
        "the caller already made the choice the notice would ask for, got: {text}"
    );
}

/// The notice must not fire in the overwhelmingly common case — a repo with no
/// linked worktrees at all — or every session in every ordinary checkout pays
/// for it.
#[tokio::test]
async fn a_repo_without_worktrees_gets_no_notice() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("main");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    let ctx = rooted_ctx(&root).await;

    let text = echo_once(&ctx).await;
    assert!(
        !text.contains("_workspace_notice"),
        "no worktrees means no ambiguity to report, got: {text}"
    );
}

/// docs/issues/archive/2026-08-16-worktree-write-guard-is-dead-code-in-production.md
///
/// The discriminating case the bug named: a project resolved only through
/// `Agent::new(Some(root))` (the startup/cwd-fallback path) is NOT a choice,
/// so a write with worktrees present must be refused even though
/// `is_project_explicitly_activated` is true for that same agent.
#[tokio::test]
async fn guard_worktree_write_refuses_when_only_resolved_at_startup() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("main");
    std::fs::create_dir_all(&root).unwrap();
    seed_linked_worktree(&root, "feat");
    let ctx = rooted_ctx(&root).await;

    assert!(
        ctx.agent.is_project_explicitly_activated().await,
        "startup resolution still sets the legacy flag"
    );
    let result = guard_worktree_write(&ctx).await;
    assert!(
        result.is_err(),
        "startup resolution is not a choice; the write must be refused"
    );
}

/// The other half: once the caller has actually called `activate`, the write
/// must go through.
#[tokio::test]
async fn guard_worktree_write_allows_after_explicit_activate() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("main");
    std::fs::create_dir_all(&root).unwrap();
    seed_linked_worktree(&root, "feat");
    let ctx = rooted_ctx(&root).await;
    ctx.agent.activate(root.clone(), None).await.unwrap();

    let result = guard_worktree_write(&ctx).await;
    assert!(
        result.is_ok(),
        "the caller chose; the write must be allowed"
    );
}

/// The overwhelmingly common case — no linked worktrees at all — must never
/// start refusing writes just because `activate` was never called.
#[tokio::test]
async fn guard_worktree_write_allows_when_no_worktrees_exist() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("main");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    let ctx = rooted_ctx(&root).await;

    let result = guard_worktree_write(&ctx).await;
    assert!(
        result.is_ok(),
        "no worktrees means no ambiguity; the write must be allowed"
    );
}

/// A linked worktree whose ROOT is `<repo>.worktrees/mutation-slot-N`, the mutation-probe pool's
/// own layout. `seed_linked_worktree` cannot make one: it names its roots `wt-<name>`.
fn seed_probe_pool_slot(root: &std::path::Path, n: u32) -> std::path::PathBuf {
    let slot = root
        .parent()
        .unwrap()
        .join("main.worktrees")
        .join(format!("mutation-slot-{n}"));
    std::fs::create_dir_all(&slot).unwrap();
    let entry = root
        .join(".git")
        .join("worktrees")
        .join(format!("mutation-slot-{n}"));
    std::fs::create_dir_all(&entry).unwrap();
    std::fs::write(entry.join("gitdir"), format!("{}/.git\n", slot.display())).unwrap();
    slot
}

/// docs/issues/archive/2026-09-30-the-worktree-read-notice-still-names-list-0-as-the-tree-to-activate.md
/// (its closing "still not done": should a permanent probe pool count as linked worktrees)
///
/// The pool is permanent, so counting it armed the notice in EVERY session of this checkout and,
/// after each `/mcp` reconnect, refused every write until `activate` — with no worktree that
/// anybody works in. Asserted at the notice, not only at `list_git_worktrees`, because what
/// changes for a user is that the envelope goes quiet.
#[tokio::test]
async fn a_checkout_whose_only_worktrees_are_probe_pool_slots_gets_no_read_notice() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("main");
    std::fs::create_dir_all(&root).unwrap();
    seed_probe_pool_slot(&root, 0);
    seed_probe_pool_slot(&root, 1);
    let ctx = rooted_ctx(&root).await;

    let text = echo_once(&ctx).await;
    assert!(
        !text.contains("_workspace_notice"),
        "probe slots are tooling, not workspaces; got: {text}"
    );
}

/// The write half of the same quiet: this is the refusal that interrupted every post-reconnect
/// write ("git worktrees detected but workspace(action='activate') has not been called").
#[tokio::test]
async fn guard_worktree_write_allows_when_only_probe_pool_slots_exist() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("main");
    std::fs::create_dir_all(&root).unwrap();
    seed_probe_pool_slot(&root, 0);
    let ctx = rooted_ctx(&root).await;

    assert!(
        guard_worktree_write(&ctx).await.is_ok(),
        "only the probe pool exists, so there is no worktree to confuse a write with"
    );
}

/// The partner, and the reason the skip is not "worktrees are noise": a REAL worktree beside the
/// pool must still arm both guards, and the notice must name it without listing the slots.
#[tokio::test]
async fn a_real_worktree_beside_probe_pool_slots_still_arms_both_guards() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("main");
    std::fs::create_dir_all(&root).unwrap();
    let slot = seed_probe_pool_slot(&root, 0);
    let wt = seed_linked_worktree(&root, "feat");
    let ctx = rooted_ctx(&root).await;

    let first = echo_once(&ctx).await;
    let parsed: serde_json::Value = serde_json::from_str(&first)
        .unwrap_or_else(|e| panic!("echo output is JSON: {e}: {first}"));
    let notice = parsed["_workspace_notice"].as_str().unwrap_or_default();
    assert!(
        notice.contains(&wt.display().to_string()),
        "the real worktree must still be disclosed, got: {notice}"
    );
    assert!(
        !notice.contains(&slot.display().to_string()),
        "the pool slot must not pad the list, got: {notice}"
    );
    assert!(
        guard_worktree_write(&ctx).await.is_err(),
        "a real worktree still makes an unchosen write ambiguous"
    );
}

/// The refusal's REMEDY, which the three cases above do not touch — they assert
/// `is_err()` / `is_ok()` and nothing about what the caller is told to do.
///
/// `list_git_worktrees` pushes in `std::fs::read_dir` order with no sort, so a
/// hint naming `wt_list[0]` prescribes a path the FILESYSTEM chose. On the real
/// checkout that is another session's mutation-probe worktree, and activating it
/// makes that tree this session's HOME project — so writes land in the wrong
/// checkout and mint worktree-scoped catalog rows under `id = sha256(abs_path)`.
///
/// Asserted as a PAIR because either half alone is monotone: "names the root" is
/// satisfied by a hint that also names a worktree, and "does not name the
/// worktree" is satisfied by an empty hint. Only together do they pin the shape.
/// Deliberately about the SHAPE, not the prose — it must survive rewording and
/// red on the regression that actually happened.
///
/// docs/issues/archive/2026-09-18-the-worktree-write-block-names-an-arbitrary-worktree-as-the-remedy.md
#[tokio::test]
async fn guard_worktree_write_hint_names_the_main_repo_not_an_arbitrary_worktree() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("main");
    std::fs::create_dir_all(&root).unwrap();
    // `seed_linked_worktree` puts the tree BESIDE `root`, never under it. That is
    // load-bearing here: if the worktree were a descendant, `root`'s path would be
    // a prefix of it and the two assertions below would stop being independent.
    let wt = seed_linked_worktree(&root, "feat");
    let ctx = rooted_ctx(&root).await;
    // Compare against the CANONICAL form, which is the form the hint is built from:
    // on Windows the project root is held verbatim (`\\?\C:\...`), so the raw tempdir
    // path is never a substring of a correct hint. That redded all three windows-latest
    // lanes at f918548c. It also made the NEGATIVE assertion below vacuous there — a
    // raw `wt` can never appear in a verbatim-form hint, so it passed on any hint at
    // all. Canonicalizing both keeps the pair discriminating on every platform — the
    // house rule at `src/agent/build_check.rs` (`canonical`): canonicalize BOTH sides
    // before comparing, never one. macOS was green only by accident: its raw `/var/...`
    // tempdir is a substring of the canonical `/private/var/...` the hint carries.
    let root = std::fs::canonicalize(&root).unwrap();
    let wt = std::fs::canonicalize(&wt).unwrap();

    let err = guard_worktree_write(&ctx).await.unwrap_err();
    let rec = err
        .downcast_ref::<RecoverableError>()
        .expect("the block must stay recoverable so sibling parallel calls survive");
    let hint = rec
        .guidance
        .as_ref()
        .expect("a refusal whose whole point is naming a route must carry guidance")
        .text();

    // The hint carries the path as a JSON string literal (`activate_call`), so a Windows
    // backslash is written `\\`: compare the quoted form, which is what a caller pastes.
    assert!(
        hint.contains(&crate::util::text::json_quote(&root.display().to_string())),
        "the hint must name the main repo — the answer in essentially every case; got: {hint}"
    );
    assert!(
        !hint.contains(&crate::util::text::json_quote(&wt.display().to_string())),
        "the hint must not prescribe a worktree the caller never named; got: {hint}"
    );
}
/// The READ notice's remedy — the second site of the defect the test above pins on the
/// write guard. `worktree_read_notice` prescribed `activate` on `list[0]`, the first
/// worktree in `read_dir` order, which in a repo with a permanent mutation-probe pool is
/// a probe slot, on every unpinned call.
///
/// The assertion is on the `path="…"` ARGUMENT of the `activate` clause, not on the
/// whole message, and that is load-bearing: the notice's first sentence names `root`
/// ("Reads are resolving against …") and its list names the worktrees (the first few, when
/// there are many), so
/// "message contains root" is satisfied by the broken text and "message does not contain
/// the worktree" is false on correct text. Only the argument discriminates.
///
/// docs/issues/archive/2026-09-30-the-worktree-read-notice-still-names-list-0-as-the-tree-to-activate.md
#[tokio::test]
async fn worktree_read_notice_activate_remedy_names_the_main_repo_not_a_worktree() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("main");
    std::fs::create_dir_all(&root).unwrap();
    // BESIDE `root`, never under it — see the write-guard test above.
    let wt = seed_linked_worktree(&root, "feat");
    // `git worktree list` prints the path in the spelling it was created with, which on Windows
    // can be the 8.3 short form, while the canonical form is long (and verbatim). On macOS it is
    // the other way round (`/var` is listed as `/private/var`). Either one names the worktree.
    let wt_as_created = wt.display().to_string();
    let ctx = rooted_ctx(&root).await;
    let root = std::fs::canonicalize(&root).unwrap();
    let wt = std::fs::canonicalize(&wt).unwrap();

    let notice = worktree_read_notice(&ctx, Some(&root))
        .await
        .expect("linked worktree + no chosen project must produce the notice");

    // The list is the disclosure half and must survive: a caller who genuinely wants
    // the worktree needs it named somewhere. Guards the "fix" of deleting the list.
    assert!(
        notice.contains(&crate::util::fs::strip_verbatim(&wt).display().to_string())
            || notice.contains(&wt_as_created),
        "the worktree list is the disclosure and must stay in the notice; got: {notice}"
    );
    // The argument is a JSON string literal, read back the way the caller's parser reads it: the
    // raw text between the quotes is not the path when the path holds a `"` or a `\` (a Windows
    // separator is one).
    let (arg, _) =
        crate::util::text::json_string_after(&notice, "workspace(action='activate', path=");
    assert_eq!(
        arg,
        root.display().to_string(),
        "activate must be aimed at the main repo, not a worktree the filesystem listed first; got: {notice}"
    );
}
/// The worktree list of the read notice is capped: three sorted paths, then the count of
/// the rest. An unbounded list cost a many-worktree checkout kilobytes per unpinned call.
#[tokio::test]
async fn worktree_read_notice_names_three_sorted_worktrees_and_counts_the_rest() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("main");
    std::fs::create_dir_all(&root).unwrap();
    // Seeded out of order, so only a sort (not creation order) yields the three smallest.
    let mut wts: Vec<String> = ["w4", "w1", "w6", "w3", "w5", "w2"]
        .iter()
        .map(|n| seed_linked_worktree(&root, n).display().to_string())
        .collect();
    wts.sort();
    let ctx = rooted_ctx(&root).await;
    let notice = worktree_read_notice(&ctx, Some(&root))
        .await
        .expect("linked worktrees + no chosen project must produce the notice");

    for shown in &wts[..3] {
        assert!(
            notice.contains(shown),
            "{shown} must be named; got: {notice}"
        );
    }
    for hidden in &wts[3..] {
        assert!(
            !notice.contains(hidden),
            "{hidden} must be counted, not named; got: {notice}"
        );
    }
    let expected = format!(
        "[{}, {}, {} and 3 more; `git worktree list` names all]",
        wts[0], wts[1], wts[2]
    );
    assert!(notice.contains(&expected), "got: {notice}");
}

#[tokio::test]
async fn worktree_read_notice_with_three_or_fewer_worktrees_lists_all_without_a_count() {
    for count in 1..=3usize {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("main");
        std::fs::create_dir_all(&root).unwrap();
        let mut wts: Vec<String> = (0..count)
            .map(|i| {
                seed_linked_worktree(&root, &format!("w{i}"))
                    .display()
                    .to_string()
            })
            .collect();
        wts.sort();
        let ctx = rooted_ctx(&root).await;
        let notice = worktree_read_notice(&ctx, Some(&root)).await.unwrap();
        assert!(
            notice.contains(&format!("[{}]", wts.join(", "))),
            "{count} worktrees must all be listed, in sorted order; got: {notice}"
        );
        assert!(
            !notice.contains("more;"),
            "no count for {count}; got: {notice}"
        );
    }
}

/// The peer-serve variant is a separate `format!`; it takes the same cap.
#[tokio::test]
async fn worktree_read_notice_cap_applies_to_the_peer_serve_variant() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("main");
    std::fs::create_dir_all(&root).unwrap();
    let mut wts: Vec<String> = (1..=6)
        .map(|i| {
            seed_linked_worktree(&root, &format!("w{i}"))
                .display()
                .to_string()
        })
        .collect();
    wts.sort();
    let ctx = rooted_ctx(&root).await;
    let notice = super::types::PEER_SERVE_DISPATCH
        .scope(true, worktree_read_notice(&ctx, Some(&root)))
        .await
        .unwrap();
    assert!(
        notice.contains("fixed workspace"),
        "must be the peer-serve text; got: {notice}"
    );
    assert!(
        notice.contains(&format!(
            "[{}, {}, {} and 3 more; `git worktree list` names all]",
            wts[0], wts[1], wts[2]
        )),
        "got: {notice}"
    );
    assert!(!notice.contains(&wts[5]), "got: {notice}");
}

#[test]
fn worktree_list_for_notice_sorts_caps_and_counts() {
    use std::path::PathBuf;
    let p = |s: &str| PathBuf::from(s);
    assert_eq!(super::types::worktree_list_for_notice(&[]), "");
    assert_eq!(
        super::types::worktree_list_for_notice(&[p("/b"), p("/a")]),
        "/a, /b"
    );
    assert_eq!(
        super::types::worktree_list_for_notice(&[p("/c"), p("/a"), p("/b")]),
        "/a, /b, /c"
    );
    assert_eq!(
        super::types::worktree_list_for_notice(&[p("/d"), p("/b"), p("/e"), p("/a"), p("/c")]),
        "/a, /b, /c and 2 more; `git worktree list` names all"
    );
}

/// `activate_main_repo_call` and `activate_call` write the directory as a JSON string literal, so
/// the call a worktree notice prescribes reads back to the directory it names. Fed a `&str` that is
/// not a real directory, so it runs on every platform.
#[test]
fn the_activate_call_a_notice_prescribes_reads_back_to_the_directory() {
    for dir in [
        "/home/me/plain",
        "/home/me/sp ace",
        "/home/me/q\"uote",
        "/home/me/it's",
        "/home/me/back\\slash",
        "/home/me/tab\there",
        "/home/me/ünï€😀 日本",
        "/home/me/a\"b\\c 'd' $e `f` ü",
        "C:\\Users\\me\\work\\\"x\"",
    ] {
        for call in [
            super::guards::activate_main_repo_call(std::path::Path::new(dir)),
            super::guards::activate_call(dir),
        ] {
            let (got, rest) =
                crate::util::text::json_string_after(&call, "workspace(action='activate', path=");
            assert_eq!(got, dir, "{call}");
            assert_eq!(rest, ")", "{call}");
        }
    }
}

/// docs/issues/archive/2026-09-02-the-write-guard-refuses-a-correctly-pinned-call.md
///
/// A per-call `workspace=` pin names the write target explicitly — which is the
/// very ambiguity this guard exists to resolve — and it is the remedy
/// `get_guide("workspace-state")` prefers OVER `activate`, because activation is
/// process-wide and flipping it moves the substrate under a peer mid-task. The
/// guard read `workspace_override` only to build its refusal message, so a
/// caller who followed that advice on a write was refused, and the only
/// satisfiable remedy left was the one the docs warn against.
///
/// Driven through a real write tool rather than the guard alone, deliberately:
/// the guard is one `?` at the top of `CreateFile::call`, so an `Ok(())` in
/// isolation would not prove the pin also reaches the resolver that decides
/// WHERE the bytes land. The `.exists()` assertion on the pinned root is what
/// makes that a claim about the write and not about the guard's return value.
///
/// The unpinned half is not symmetry for its own sake: without it, a
/// `guard_worktree_write` gutted to `Ok(())` satisfies the pinned assertion —
/// the two halves are monotone in opposite directions and only the pair
/// discriminates.
#[tokio::test]
async fn create_file_pinned_to_its_tree_is_allowed_while_the_same_call_unpinned_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("main");
    std::fs::create_dir_all(&root).unwrap();
    seed_linked_worktree(&root, "feat");
    let mut ctx = rooted_ctx(&root).await;
    assert!(
        !ctx.agent.is_project_chosen_this_session().await,
        "fixture precondition: startup resolution is not a choice, so the guard \
         is armed for both halves below"
    );

    // Half 1 — nothing names a tree, so the write is refused.
    let unpinned = crate::tools::create_file::CreateFile
        .call(
            serde_json::json!({"path": "unpinned.txt", "content": "x"}),
            &ctx,
        )
        .await;
    let err = unpinned.expect_err("an unpinned write with worktrees present must be refused");
    assert!(
        err.to_string().contains("Write blocked"),
        "must be refused BY THIS GUARD, not by some later resolver — otherwise \
         half 2 proves nothing about the guard. Got: {err}"
    );
    assert!(
        !root.join("unpinned.txt").exists(),
        "a refused write must have no side effect"
    );
    assert!(
        !ctx.agent.is_project_chosen_this_session().await,
        "the refused call must not have flipped the session flag — otherwise \
         half 2 passes for the wrong reason"
    );

    // Half 2 — same context, same tool, pin naming the tree.
    ctx.workspace_override = Some(root.clone());
    crate::tools::create_file::CreateFile
        .call(
            serde_json::json!({"path": "pinned.txt", "content": "x"}),
            &ctx,
        )
        .await
        .expect("a write pinned to its own tree names the target; it must be allowed");
    assert!(
        root.join("pinned.txt").exists(),
        "the pin must resolve the write INTO the pinned tree, not merely satisfy \
         the guard"
    );
}

#[tokio::test]
async fn call_content_passthrough_small_output() {
    let ctx = bare_ctx().await;
    let result = serde_json::json!({"key": "value"});
    let tool = EchoTool {
        result: result.clone(),
        user_summary: None,
    };
    let content = tool
        .call_content(serde_json::json!({}), &ctx)
        .await
        .unwrap();
    // Small output: no buffering — content should contain the JSON
    assert_eq!(content.len(), 1, "small output should not be buffered");
    let text = content[0].as_text().map(|t| t.text.as_str()).unwrap_or("");
    assert!(text.contains("key"));
}

#[tokio::test]
async fn call_content_small_output_ignores_format_compact() {
    // Even when format_compact returns Some, call_content must return exactly
    // 1 block with pretty JSON — the compact text is NOT injected into small outputs.
    let ctx = bare_ctx().await;
    let result = serde_json::json!({"key": "value"});
    let tool = EchoTool {
        result: result.clone(),
        user_summary: Some("compact summary".to_string()),
    };
    let content = tool
        .call_content(serde_json::json!({}), &ctx)
        .await
        .unwrap();
    assert_eq!(
        content.len(),
        1,
        "small output must produce exactly 1 block, got: {:?}",
        content
    );
    let text = content[0].as_text().map(|t| t.text.as_str()).unwrap_or("");
    assert!(
        text.contains("key"),
        "block must contain the JSON key, got: {}",
        text
    );
    assert!(
        !text.contains("compact summary"),
        "compact summary must NOT appear in small-output block, got: {}",
        text
    );
}

#[tokio::test]
async fn call_content_buffers_large_output() {
    let ctx = bare_ctx().await;
    // Build a Value that serializes to >> 5_000 bytes (well above the buffer threshold)
    let big_array: Vec<serde_json::Value> = (0..500)
        .map(|i| {
            serde_json::json!({
                "index": i,
                "name": format!("symbol_{}", i),
                "file": "src/tools/symbol.rs"
            })
        })
        .collect();
    let result = serde_json::json!({ "symbols": big_array });
    let tool = EchoTool {
        result,
        user_summary: None,
    };
    let content = tool
        .call_content(serde_json::json!({}), &ctx)
        .await
        .unwrap();
    // Must return exactly 1 Content item
    assert_eq!(content.len(), 1);
    let text = content[0].as_text().map(|t| t.text.as_str()).unwrap_or("");
    // Contains a @tool_ ref handle
    assert!(text.contains("@tool_"), "expected @tool_ ref in: {}", text);
}

#[tokio::test]
async fn call_content_uses_format_compact_in_buffer_summary() {
    let ctx = bare_ctx().await;
    let big_array: Vec<serde_json::Value> = (0..500)
        .map(|i| {
            serde_json::json!({
                "index": i,
                "name": format!("symbol_{}", i)
            })
        })
        .collect();
    let result = serde_json::json!({ "symbols": big_array });
    let tool = EchoTool {
        result,
        user_summary: Some("Found 500 symbols".to_string()),
    };
    let content = tool
        .call_content(serde_json::json!({}), &ctx)
        .await
        .unwrap();
    let text = content[0].as_text().map(|t| t.text.as_str()).unwrap_or("");
    assert!(
        text.contains("Found 500 symbols"),
        "expected summary in: {}",
        text
    );
    assert!(text.contains("@tool_"), "expected ref handle in: {}", text);
}

#[tokio::test]
async fn call_content_generic_fallback_without_format_compact() {
    let ctx = bare_ctx().await;
    let big_array: Vec<serde_json::Value> = (0..500)
        .map(|i| {
            serde_json::json!({
                "index": i,
                "name": format!("symbol_{}", i)
            })
        })
        .collect();
    let result = serde_json::json!({ "symbols": big_array });
    let tool = EchoTool {
        result,
        user_summary: None,
    };
    let content = tool
        .call_content(serde_json::json!({}), &ctx)
        .await
        .unwrap();
    let text = content[0].as_text().map(|t| t.text.as_str()).unwrap_or("");
    // No format_compact → generic fallback message with byte count and ref
    assert!(
        text.contains("bytes") || text.contains("stored"),
        "expected fallback in: {}",
        text
    );
    assert!(text.contains("@tool_"), "expected ref handle in: {}", text);
}

// ---- threshold + summary-cap tests ----

#[tokio::test]
async fn call_content_buffers_at_token_threshold() {
    // Build a Value whose JSON is ~12 KB — above MAX_INLINE_TOKENS (2500 tokens ≈ 10 KB).
    let ctx = bare_ctx().await;
    let items: Vec<serde_json::Value> = (0..150)
        .map(|i| {
            serde_json::json!({
                "file": format!("src/tools/file_{}.rs", i),
                "line": i,
                "content": format!("let x_{} = some_function_call_{};\n", i, i)
            })
        })
        .collect();
    let result = serde_json::json!({ "matches": items, "total": items.len() });

    // Sanity: confirm the JSON exceeds the token-based threshold (~10 KB)
    let json_len = serde_json::to_string(&result).unwrap().len();
    assert!(
        json_len > MAX_INLINE_TOKENS * 4,
        "test data must exceed token threshold ({} bytes), got {} bytes",
        MAX_INLINE_TOKENS * 4,
        json_len
    );

    let tool = EchoTool {
        result,
        user_summary: Some("150 matches".to_string()),
    };
    let content = tool
        .call_content(serde_json::json!({}), &ctx)
        .await
        .unwrap();
    let text = content[0].as_text().map(|t| t.text.as_str()).unwrap_or("");
    assert!(
        text.contains("@tool_"),
        "output exceeding token limit must be buffered, got: {}",
        &text[..text.len().min(200)]
    );
}

#[tokio::test]
async fn call_content_does_not_buffer_under_token_limit() {
    // ~2 KB result — well under MAX_INLINE_TOKENS, must stay inline (no @tool_ ref)
    let ctx = bare_ctx().await;
    let items: Vec<serde_json::Value> = (0..30)
        .map(|i| serde_json::json!({ "file": format!("src/a_{}.rs", i), "line": i }))
        .collect();
    let result = serde_json::json!({ "matches": items });

    let json_len = serde_json::to_string(&result).unwrap().len();
    assert!(
        json_len < 5_000,
        "test data must be < 5 KB, got {} bytes",
        json_len
    );

    let tool = EchoTool {
        result,
        user_summary: Some("30 matches".to_string()),
    };
    let content = tool
        .call_content(serde_json::json!({}), &ctx)
        .await
        .unwrap();
    let text = content[0].as_text().map(|t| t.text.as_str()).unwrap_or("");
    assert!(
        !text.contains("@tool_"),
        "small output must not be buffered, got: {}",
        &text[..text.len().min(200)]
    );
}

#[tokio::test]
async fn call_content_caps_compact_summary() {
    // format_compact returns a 4 KB summary — must be truncated to ≤ 3 KB (hard max)
    let ctx = bare_ctx().await;
    let items: Vec<serde_json::Value> = (0..200)
        .map(|i| serde_json::json!({ "idx": i, "name": "x".repeat(50) }))
        .collect();
    let result = serde_json::json!({ "items": items });

    // Summary deliberately larger than hard cap
    let big_summary = format!("{}\n", "summary line ".repeat(300)); // ~3.9 KB
    assert!(
        big_summary.len() > 3_000,
        "summary must be > hard cap for this test"
    );

    let tool = EchoTool {
        result,
        user_summary: Some(big_summary),
    };
    let content = tool
        .call_content(serde_json::json!({}), &ctx)
        .await
        .unwrap();
    let text = content[0].as_text().map(|t| t.text.as_str()).unwrap_or("");

    // Output is now a JSON object — parse it to check individual fields
    let parsed: serde_json::Value =
        serde_json::from_str(text).expect("call_content must return valid JSON");
    assert!(
        parsed["output_id"]
            .as_str()
            .unwrap_or("")
            .starts_with("@tool_"),
        "must have output_id: {parsed}"
    );
    // The summary field must be capped. truncate_compact appends "\n… (truncated)"
    // (~15 bytes) after the hard-max boundary, so allow a small suffix slack.
    let summary = parsed["summary"].as_str().unwrap_or("");
    assert!(
        summary.len() <= COMPACT_SUMMARY_HARD_MAX_BYTES + 20,
        "summary must be capped; got {} bytes",
        summary.len()
    );
    assert!(
        summary.contains("truncated"),
        "must include truncation note: {}",
        &summary[..summary.len().min(200)]
    );
    // hint must be present and reference the output_id
    let hint = parsed["hint"].as_str().unwrap_or("");
    assert!(
        hint.contains("@tool_"),
        "hint must reference the output_id: {hint}"
    );
}

// ---- buffered_bytes field tests ----

#[tokio::test]
async fn overflow_envelope_carries_buffered_bytes() {
    let ctx = bare_ctx().await;
    let items: Vec<serde_json::Value> = (0..200)
        .map(|i| serde_json::json!({ "idx": i, "name": "x".repeat(50) }))
        .collect();
    let tool = EchoTool {
        result: serde_json::json!({ "items": items }),
        user_summary: None,
    };
    let content = tool
        .call_content(serde_json::json!({}), &ctx)
        .await
        .unwrap();
    let text = content[0].as_text().map(|t| t.text.as_str()).unwrap_or("");
    let parsed: serde_json::Value =
        serde_json::from_str(text).expect("overflow must return a JSON envelope");
    assert!(
        parsed["output_id"]
            .as_str()
            .unwrap_or("")
            .starts_with("@tool_"),
        "result must overflow: {parsed}"
    );
    let bytes = parsed["buffered_bytes"]
        .as_u64()
        .expect("envelope must carry buffered_bytes");
    assert!(bytes > 0, "buffered_bytes must be positive: {parsed}");
}
// ---- a result that already carries its own handle is never wrapped in a second one ----
//
// BUG-adjacent design rule, 2026-10-05: `run_command` pre-buffers its raw stream behind
// `@cmd_*` and returns a summary envelope carrying that `output_id`. When the envelope was
// itself over the inline budget, `call_content` buffered it AGAIN under `@tool_*`, so the
// caller held two handles for one result and the second was a copy of a summary it was
// never shown. The rule: a result with its own `output_id` keeps exactly that one; an
// oversized envelope is clipped to fit, behind a marker, and only an envelope that cannot be
// clipped to fit falls back to the old `@tool_*` buffering.

/// Run `result` through `EchoTool::call_content`; return the primary block's text and its
/// parse.
async fn echo_envelope(result: serde_json::Value) -> (String, serde_json::Value) {
    let ctx = bare_ctx().await;
    let tool = EchoTool {
        result,
        user_summary: None,
    };
    let content = tool
        .call_content(serde_json::json!({}), &ctx)
        .await
        .unwrap();
    let text = content[0]
        .as_text()
        .map(|t| t.text.clone())
        .unwrap_or_default();
    let parsed: serde_json::Value = serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("primary block is not JSON ({e}): {text:.200}"));
    (text, parsed)
}

/// `head`, then `n` bytes of `fill`, then `tail`: ends that can be told apart.
fn wide(head: &str, fill: char, n: usize, tail: &str) -> String {
    format!("{head}{}{tail}", fill.to_string().repeat(n))
}

#[tokio::test]
async fn a_prebuffered_oversized_envelope_is_clipped_not_rebuffered() {
    let (text, parsed) = echo_envelope(serde_json::json!({
        "output_id": "@cmd_own1",
        "exit_code": 0,
        "diagnostic": wide("HEAD", 'm', 40_000, "TAIL"),
    }))
    .await;

    assert_eq!(
        parsed["output_id"], "@cmd_own1",
        "the tool's own handle must be the only one: {text:.300}"
    );
    assert!(
        parsed.get("buffered_bytes").is_none(),
        "`buffered_bytes` belongs to the `@tool_*` envelope: {text:.300}"
    );
    assert!(!text.contains("@tool_"), "a second handle was minted");
    assert_eq!(parsed["exit_code"], 0, "a small field must survive");
    let field = parsed["diagnostic"].as_str().expect("the field is kept");
    assert!(
        field.contains("bytes shown"),
        "a cut must say so: {:.120}",
        field
    );
    assert!(field.starts_with("HEAD"), "the head of the field survives");
    assert!(field.ends_with("TAIL"), "the tail of the field survives");
    assert!(
        field.contains("@cmd_own1"),
        "the marker names the tool's own handle: {field:.0}"
    );
    assert!(
        !exceeds_inline_limit(&text),
        "the clipped envelope is {} bytes and is still over the inline limit",
        text.len()
    );
}

#[tokio::test]
async fn a_prebuffered_envelope_clips_the_largest_field_first_and_spares_the_rest() {
    // One field is far over the budget; the other two fit on their own. Only as much as
    // needed is cut, and from the largest field: clipping every field would also cut the
    // 4 KB one, which never needed it.
    let medium = wide("MID", 'q', 4_000, "END");
    let (_text, parsed) = echo_envelope(serde_json::json!({
        "output_id": "@cmd_own2",
        "big": wide("HEAD", 'b', 40_000, "TAIL"),
        "medium": medium.clone(),
        "note": "keep me",
    }))
    .await;

    assert!(parsed["big"].as_str().unwrap().contains("bytes shown"));
    assert_eq!(
        parsed["medium"].as_str().unwrap(),
        medium,
        "a field that fits must be left byte-for-byte"
    );
    assert_eq!(parsed["note"], "keep me");
}

#[tokio::test]
async fn clipping_survives_text_that_json_escaping_doubles() {
    // 20,000 double quotes serialize to 40,000 bytes: a clip measured in raw bytes alone
    // would leave this over the limit. The clip must re-measure the SERIALIZED envelope.
    let (text, parsed) = echo_envelope(serde_json::json!({
        "output_id": "@cmd_own3",
        "diagnostic": format!("<{}>", "\"".repeat(20_000)),
    }))
    .await;

    assert_eq!(parsed["output_id"], "@cmd_own3");
    assert!(parsed["diagnostic"]
        .as_str()
        .unwrap()
        .contains("bytes shown"));
    assert!(
        !exceeds_inline_limit(&text),
        "escaping defeated the clip: {} bytes",
        text.len()
    );
}

#[tokio::test]
async fn a_prebuffered_envelope_that_cannot_be_clipped_falls_back_to_a_tool_handle() {
    // 200 fields of 100 bytes each: every one is under the per-field floor, so nothing can
    // be clipped, yet the whole is far over the limit. Losing that data silently is worse
    // than the second handle, so the old `@tool_*` buffering takes it.
    let mut obj = serde_json::Map::new();
    obj.insert("output_id".into(), serde_json::json!("@cmd_own4"));
    for i in 0..200 {
        obj.insert(format!("k{i:03}"), serde_json::json!("v".repeat(100)));
    }
    let (text, parsed) = echo_envelope(serde_json::Value::Object(obj)).await;

    assert!(
        parsed["output_id"].as_str().unwrap().starts_with("@tool_"),
        "an unclippable envelope must still be buffered: {text:.200}"
    );
    assert!(parsed["buffered_bytes"].as_u64().unwrap() > 20_000);
}
#[tokio::test]
async fn a_clip_that_still_cannot_fit_hands_the_original_to_the_buffer_unclipped() {
    // One huge field plus 100 small ones that are each under the floor. Clipping the huge
    // field to its floor still leaves ~12 KB, so the envelope cannot be made to fit. What is
    // buffered must be the ORIGINAL 40 KB: handing back the half-clipped copy would store a
    // cut result behind a handle with no marker saying so, and nothing would hold the rest.
    let mut obj = serde_json::Map::new();
    obj.insert("output_id".into(), serde_json::json!("@cmd_own8"));
    obj.insert("big".into(), serde_json::json!("B".repeat(40_000)));
    for i in 0..100 {
        obj.insert(format!("k{i:03}"), serde_json::json!("v".repeat(100)));
    }
    let (text, parsed) = echo_envelope(serde_json::Value::Object(obj)).await;

    assert!(
        parsed["output_id"].as_str().unwrap().starts_with("@tool_"),
        "{text:.200}"
    );
    assert!(
        parsed["buffered_bytes"].as_u64().unwrap() > 50_000,
        "the buffer must hold the whole original, got {}",
        parsed["buffered_bytes"]
    );
}
#[tokio::test]
async fn two_control_character_fields_just_over_the_clip_floor_are_buffered_not_clipped() {
    // `PREBUFFERED_FIELD_FLOOR` is in RAW bytes, but the fit is measured on SERIALIZED bytes,
    // and `\x01` serializes to six (`\u0001`). Two fields of 1,500 are over the floor, so they
    // are clip candidates; but the floor keeps 1,000 raw bytes of each, which is 2 x 6,000
    // serialized, still over `INLINE_BYTE_BUDGET`. The clip therefore gives up and the envelope
    // takes the `@tool_*` fallback with the ORIGINAL behind it.
    //
    // This pins that behaviour as it is. Changing the floor's unit (to serialized bytes, say)
    // would make this envelope clippable and turn this test red, which is the point: that is a
    // contract change for every tool that pre-buffers, and it should be a deliberate one. The
    // guide sentence in `progressive-disclosure.md` ("or in strings the clip stops cutting at
    // 1,000 raw bytes each") describes the same edge.
    let field = "\u{1}".repeat(1_500);
    let val = serde_json::json!({
        "output_id": "@cmd_own9",
        "first": field.clone(),
        "second": field,
    });
    let serialized = val.to_string().len();
    assert!(
        serialized > 18_000,
        "fixture must serialize at six bytes per character: {serialized} B"
    );
    // Two fields kept at the 1,000-byte floor, serialized the way the fit measures them.
    let at_floor = serde_json::to_string(&"\u{1}".repeat(1_000)).unwrap().len();
    assert!(
        2 * at_floor > INLINE_BYTE_BUDGET,
        "fixture must stay over the budget even with both fields at the floor: {at_floor} B each"
    );

    assert_eq!(
        clip_prebuffered_envelope(val.clone(), false),
        val,
        "an envelope that cannot fit with every field at the floor is returned unchanged"
    );

    let ctx = bare_ctx().await;
    let tool = EchoTool {
        result: val.clone(),
        user_summary: None,
    };
    let content = tool
        .call_content(serde_json::json!({}), &ctx)
        .await
        .unwrap();
    let text = content[0]
        .as_text()
        .map(|t| t.text.clone())
        .unwrap_or_default();
    let parsed: serde_json::Value = serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("primary block is not JSON ({e}): {text:.200}"));
    let handle = parsed["output_id"].as_str().unwrap();
    assert!(
        handle.starts_with("@tool_"),
        "the unclipped envelope must be buffered under @tool_: {text:.200}"
    );
    assert!(
        parsed.get("first").is_none() && parsed.get("second").is_none(),
        "nothing was clipped inline: {text:.200}"
    );
    let stored: serde_json::Value =
        serde_json::from_str(&ctx.output_buffer.get_stream(handle).unwrap()).unwrap();
    assert_eq!(
        stored, val,
        "the buffer must hold the original, not a clipped copy"
    );
}

#[tokio::test]
async fn an_envelope_without_its_own_handle_still_buffers_under_a_tool_handle() {
    // The rule is keyed on `output_id`, not on the shape of the payload: the same oversized
    // string with no handle of its own must still go behind `@tool_*`, or it would be
    // clipped and lost with nothing holding the rest.
    let (text, parsed) = echo_envelope(serde_json::json!({
        "diagnostic": wide("HEAD", 'm', 40_000, "TAIL"),
    }))
    .await;

    assert!(
        parsed["output_id"].as_str().unwrap().starts_with("@tool_"),
        "{text:.200}"
    );
    assert!(
        parsed.get("diagnostic").is_none(),
        "nothing was clipped inline"
    );
}

#[tokio::test]
async fn a_prebuffered_envelope_within_the_budget_is_untouched() {
    let (_text, parsed) = echo_envelope(serde_json::json!({
        "output_id": "@cmd_own5",
        "stdout": wide("HEAD", 's', 3_000, "TAIL"),
    }))
    .await;

    let stdout = parsed["stdout"].as_str().unwrap();
    assert_eq!(
        stdout.len(),
        3_008,
        "a result that fits is returned as built"
    );
    assert!(!stdout.contains("bytes shown"));
}
/// A field a summarizer cut (named in the envelope's cut record) carries an `... of M bytes shown`
/// marker: it was cut from a STREAM of `M`
/// bytes. Cutting the cut text again drops that marker and writes a new one whose total is the
/// length of the already-cut text, so a 50,000 B stream read "1000 of 2065 bytes shown". The
/// backstop must not do that: it clips the OTHER fields, or, when they cannot make the envelope fit,
/// hands the original back (less the record) for the `@tool_*` buffer, which holds every byte.
#[test]
fn a_field_that_already_carries_a_marker_is_never_clipped_again() {
    let marked = format!(
        "{}\n--- stdout: 9000 of 50000 bytes shown; all of it: @cmd_own9 ---\n{}",
        "h".repeat(4_500),
        "t".repeat(4_500)
    );
    // The marked field is the LARGEST, so the old code cut it first. The other field, clipped to its
    // 1,000 B floor, still leaves the envelope over the budget: nothing can be clipped honestly.
    let val = serde_json::json!({
        "output_id": "@cmd_own9",
        "stdout": marked,
        "stderr": "e".repeat(3_000),
    });
    let mut recorded = val.clone();
    crate::tools::record_cut(&mut recorded, "stdout");
    assert!(
        exceeds_inline_limit(&val.to_string()),
        "fixture must overflow"
    );

    let out = clip_prebuffered_envelope(recorded, false);

    assert_eq!(
        out, val,
        "an envelope that fits only by re-cutting a marked field must be handed back whole"
    );
}

#[test]
fn a_marked_field_is_spared_while_an_unmarked_one_is_clipped() {
    let marked = format!(
        "{}\n--- stdout: 3000 of 50000 bytes shown; all of it: @cmd_own9 ---\n{}",
        "h".repeat(1_500),
        "t".repeat(1_500)
    );
    let mut val = serde_json::json!({
        "output_id": "@cmd_own9",
        "stdout": marked.clone(),
        "stderr": "e".repeat(20_000),
    });
    crate::tools::record_cut(&mut val, "stdout");

    let out = clip_prebuffered_envelope(val, false);

    assert!(
        out.get(crate::tools::CUT_FIELDS_KEY).is_none(),
        "the record is delivered"
    );
    assert_eq!(
        out["stdout"], marked,
        "the recorded field must be untouched"
    );
    let stderr = out["stderr"].as_str().unwrap();
    assert!(
        stderr.contains("of 20000 bytes shown"),
        "an unmarked field is clipped with its true total: {stderr:.0}"
    );
    assert!(
        !exceeds_inline_limit(&out.to_string()),
        "the envelope must fit"
    );
}

/// Every summarizer cut that writes a marker, as the summarizer returns it: its OWN envelope, cut
/// record included, with the cut field padded so it is the LARGEST and the envelope cannot fit without
/// cutting it. Nothing here writes the record; each case is `(name, field, envelope, marker text)`.
fn summarizer_marked_fields() -> Vec<(&'static str, &'static str, serde_json::Value, &'static str)>
{
    use crate::tools::command_summary::{
        summarize_build_output, summarize_generic, summarize_test_output,
    };
    let warnings: String = (0..200).map(|i| format!("warning line {i}\n")).collect();
    let lines: String = (0..300).map(|i| format!("{i}\n")).collect();
    let wide = "b".repeat(50_000);
    let failures = format!("failures:\n{}\nfailures:\n", "f".repeat(20_000));
    let build = format!("error[E0308]: x\n{}\n", "x".repeat(20_000));
    vec![
        (
            "test stderr tail",
            "stderr",
            summarize_test_output("running 0 tests\n", &warnings, 0),
            "--- stderr TAIL:",
        ),
        (
            "build stderr tail",
            "stderr",
            summarize_build_output("", &warnings, 0),
            "--- stderr TAIL:",
        ),
        (
            "generic stdout lines omitted",
            "stdout",
            summarize_generic(&lines, "", 0),
            " lines omitted ---\n",
        ),
        (
            "generic stdout bytes shown",
            "stdout",
            summarize_generic(&wide, "", 0),
            "bytes shown",
        ),
        (
            "generic stderr bytes shown",
            "stderr",
            summarize_generic("", &wide, 0),
            "bytes shown",
        ),
        (
            "test failures",
            "failures",
            summarize_test_output(&failures, "", 101),
            "bytes shown",
        ),
        (
            "build first_error",
            "first_error",
            summarize_build_output(&build, "", 101),
            "bytes shown",
        ),
    ]
}

/// A field a summarizer already cut carries a marker whose numbers describe the SOURCE; cutting it
/// again drops or doubles that marker. Every cut a summarizer makes must spare its field, through the
/// summarizer's own cut record and nothing else: the record is stripped, and the field is left whole
/// however its text reads. A summary that cut NOTHING carries no record, even when the program
/// printed a marker-shaped line into it.
#[test]
fn every_summarizer_marker_spares_its_field_from_a_second_cut() {
    for (name, field, mut envelope, marker) in summarizer_marked_fields() {
        let text = envelope[field].as_str().unwrap_or_default().to_string();
        assert!(text.contains(marker), "{name}: no marker: {text:.200}");
        assert_eq!(
            envelope[crate::tools::CUT_FIELDS_KEY],
            serde_json::json!([field]),
            "{name}: the summarizer must record exactly the field it cut"
        );
        envelope[field] = serde_json::json!(format!("{text}\n{}", "p".repeat(12_000)));
        envelope["output_id"] = serde_json::json!("@cmd_own9");
        envelope["other"] = serde_json::json!("e".repeat(3_000));
        assert!(
            exceeds_inline_limit(&envelope.to_string()),
            "{name}: fixture must overflow"
        );
        let mut expected = envelope.clone();
        expected
            .as_object_mut()
            .unwrap()
            .remove(crate::tools::CUT_FIELDS_KEY);
        assert_eq!(
            clip_prebuffered_envelope(envelope, false),
            expected,
            "{name}: a recorded field was cut a second time, or the record was delivered"
        );
    }

    // Nothing cut, nothing recorded: a short stream, and one whose lines include the markers'
    // shapes, printed by the program and within every bound.
    let printed = format!(
        "a\n--- 5 lines omitted ---\n--- stdout: 1 of 2 bytes shown; R ---\n{} 1 of 2 line(s) shown. \
         Full stderr: x ---\nb\n",
        crate::util::text::STDERR_TAIL_MARKER
    );
    for summary in [
        crate::tools::command_summary::summarize_generic(&printed, &printed, 0),
        crate::tools::command_summary::summarize_test_output(&printed, &printed, 0),
        crate::tools::command_summary::summarize_build_output(&printed, &printed, 0),
    ] {
        assert!(
            summary.get(crate::tools::CUT_FIELDS_KEY).is_none(),
            "an uncut summary carries a record: {summary}"
        );
    }
}

/// The backstop's marker must be TRUE of the field it cuts. A `@cmd_` handle holds stdout behind
/// the bare handle and stderr behind `<handle>.err`; any other field (a hint, a diagnostic, an
/// excerpt) is built by the tool and is in no buffer, so "the tool's own buffer is <handle>" sent a
/// reader to look for text that is not there. Each route the markers name is followed.
#[tokio::test]
async fn the_backstop_marker_names_where_each_cut_field_really_is() {
    let ctx = bare_ctx().await;
    let (out, err) = (wide("SO", 's', 20_000, "EO"), wide("SE", 'e', 20_000, "EE"));
    let id = ctx
        .output_buffer
        .store("cmd".into(), out.clone(), err.clone(), 1);
    let tool = EchoTool {
        result: serde_json::json!({
            "output_id": id,
            "stdout": out,
            "stderr": err,
            "hint": wide("HH", 'h', 20_000, "TT"),
        }),
        user_summary: None,
    };
    let content = tool
        .call_content(serde_json::json!({}), &ctx)
        .await
        .unwrap();
    let text = content[0]
        .as_text()
        .map(|t| t.text.clone())
        .unwrap_or_default();
    let parsed: serde_json::Value = serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("primary block is not JSON ({e}): {text:.200}"));
    assert_eq!(parsed["output_id"], serde_json::json!(id), "{text:.200}");
    assert!(!text.contains("@tool_"), "{text:.200}");

    let field = |k: &str| parsed[k].as_str().unwrap_or_default().to_string();
    let stdout_route = format!("the whole stream is {id} ---");
    let stderr_route = format!("the whole stream is {id}.err ---");
    assert!(
        field("stdout").contains(&stdout_route),
        "{:.0}",
        field("stdout")
    );
    assert!(
        field("stderr").contains(&stderr_route),
        "{:.0}",
        field("stderr")
    );
    let hint = field("hint");
    assert!(
        hint.contains("this field is built by the tool and stored nowhere")
            && !hint.contains("whole stream"),
        "an envelope-only field must not be promised a stored copy: {hint:.0}"
    );
    // Follow them.
    assert_eq!(
        ctx.output_buffer.get_stream(&id).as_deref(),
        Some(out.as_str())
    );
    assert_eq!(
        ctx.output_buffer
            .get_stream(&format!("{id}.err"))
            .as_deref(),
        Some(err.as_str())
    );

    // A handle kind with no `.err` stream is never sent there.
    let other = clip_prebuffered_envelope(
        serde_json::json!({ "output_id": "@bg_0000aaaa", "stderr": "e".repeat(20_000) }),
        false,
    );
    let cut = other["stderr"].as_str().unwrap();
    assert!(
        cut.contains("bytes shown") && !cut.contains(".err"),
        "{cut:.0}"
    );
}

#[tokio::test]
async fn an_envelope_between_the_clip_target_and_the_inline_limit_is_untouched() {
    // Clipping aims at INLINE_BYTE_BUDGET (9,000 B) but is only TRIGGERED by the inline limit
    // (10,000 B): an envelope in between already fits, so cutting it would lose bytes for
    // nothing. ~9,500 B of one field, inside the gap.
    let body = wide("HEAD", 's', 9_400, "TAIL");
    let (text, parsed) = echo_envelope(serde_json::json!({
        "output_id": "@cmd_own6",
        "stdout": body.clone(),
    }))
    .await;

    assert!(
        text.len() > INLINE_BYTE_BUDGET,
        "fixture must sit above the clip target: {} B",
        text.len()
    );
    assert!(!exceeds_inline_limit(&text), "and below the trigger");
    assert_eq!(parsed["stdout"].as_str().unwrap(), body);
}

#[test]
fn a_force_inline_tool_is_never_clipped() {
    // `force_inline` tools opt out of overflow handling: their payload is returned whole
    // however large. A handle of their own does not change that.
    let val = serde_json::json!({
        "output_id": "@cmd_own7",
        "stdout": "z".repeat(40_000),
    });
    assert_eq!(clip_prebuffered_envelope(val.clone(), true), val);
    assert_ne!(
        clip_prebuffered_envelope(val.clone(), false),
        val,
        "the same value IS clipped for a tool that did not opt out"
    );
}
/// A program can print text that LOOKS like a summarizer's marker: a whole line
/// `--- N lines omitted ---`, a line `--- <label>: N of M bytes shown; ... ---`, a stream that opens
/// with a full `--- stderr TAIL: ... ---` header, or a line naming the provenance key. None of that was
/// cut by a summarizer, so the backstop must clip the field like any other, behind its OWN marker,
/// until the envelope fits. Matching the field's text took each of the first three for "already cut"
/// and left a 16 KB field uncut, so `call_content` buffered the envelope a second time.
#[test]
fn a_program_printed_marker_line_does_not_spare_its_field_from_the_backstop() {
    let header = format!(
        "{} 3 earlier line(s) dropped; 2 of 5 line(s) shown. Full stderr: \
         read_file(\"@cmd_0000aaaa.err\") ---",
        crate::util::text::STDERR_TAIL_MARKER
    );
    let shapes = [
        (
            "bytes shown",
            "--- stdout: 5 of 100 bytes shown; all of it: output_id ---".to_string(),
        ),
        ("stderr TAIL", header),
        ("lines omitted", "--- 5 lines omitted ---".to_string()),
        (
            "record-looking",
            r#"{"_cut_fields":["stdout","stderr","failures"]}"#.to_string(),
        ),
    ];
    let lines: Vec<String> = (0..880).map(|i| format!("program line {i:04}\n")).collect();
    let (front, back) = (lines[..440].concat(), lines[440..].concat());
    let filler = lines.concat();
    let mut failures = Vec::new();
    let mut checked = 0;
    let (mut smallest, mut largest) = (usize::MAX, 0);
    for (shape, line) in &shapes {
        for (position, text) in [
            ("start", format!("{line}\n{filler}")),
            ("middle", format!("{front}{line}\n{back}")),
            ("end", format!("{filler}{line}")),
        ] {
            for stream in ["stdout", "stderr"] {
                let val = serde_json::json!({
                    "exit_code": 0,
                    "output_id": "@cmd_0000beef",
                    stream: text,
                });
                assert!(
                    exceeds_inline_limit(&val.to_string()),
                    "{shape} {position} {stream}: fixture must overflow"
                );
                let out = clip_prebuffered_envelope(val.clone(), false);
                let route = if stream == "stderr" {
                    "the whole stream is @cmd_0000beef.err ---"
                } else {
                    "the whole stream is @cmd_0000beef ---"
                };
                let field = out[stream].as_str().unwrap_or_default();
                let bytes = out.to_string().len();
                (smallest, largest) = (smallest.min(bytes), largest.max(bytes));
                if exceeds_inline_limit(&out.to_string()) || !field.contains(route) {
                    failures.push(format!(
                        "{shape} {position} {stream}: {} B in, {bytes} B out, own marker: {}",
                        val.to_string().len(),
                        field.contains(route)
                    ));
                }
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 24);
    eprintln!("program-printed markers: {checked} envelopes clipped to {smallest}..={largest} B");
    assert!(
        failures.is_empty(),
        "{} of {checked} program-printed markers spared their field: {failures:#?}",
        failures.len()
    );
}

/// The provenance key is RESERVED in every tool's top-level result: whatever sits under it is
/// removed before delivery, and only an array of field names is read as a record. A tool that put its
/// own data there would lose it, which no tool does (the name is authored only by the summarizers'
/// record writer); a non-array value spares nothing, so a field beside it is still clipped.
#[test]
fn the_cut_record_key_is_reserved_and_never_delivered() {
    // No handle, fits: the key is still removed.
    let small = serde_json::json!({"a": 1, "_cut_fields": "tool data"});
    assert_eq!(
        clip_prebuffered_envelope(small, false),
        serde_json::json!({"a": 1})
    );
    // A force_inline tool is returned as built, less the reserved key.
    let forced = serde_json::json!({"output_id": "@cmd_0000beef", "_cut_fields": ["stdout"], "stdout": "z".repeat(40_000)});
    let out = clip_prebuffered_envelope(forced, true);
    assert!(out.get("_cut_fields").is_none(), "{out:.200}");
    assert_eq!(out["stdout"].as_str().unwrap().len(), 40_000);
    // Not an array of names: no field is spared, the oversized one is clipped.
    for bogus in [
        serde_json::json!("stdout"),
        serde_json::json!({"stdout": true}),
        serde_json::json!([["stdout"]]),
    ] {
        let val = serde_json::json!({
            "output_id": "@cmd_0000beef",
            "_cut_fields": bogus,
            "stdout": "z".repeat(40_000),
        });
        let out = clip_prebuffered_envelope(val, false);
        assert!(out.get("_cut_fields").is_none(), "{bogus}: {out:.200}");
        assert!(
            !exceeds_inline_limit(&out.to_string()),
            "{bogus}: {} B",
            out.to_string().len()
        );
        assert!(out["stdout"]
            .as_str()
            .unwrap()
            .contains("the whole stream is @cmd_0000beef ---"));
    }
}
/// The record is a set of names: recording a field twice names it once, and a non-object is left alone.
#[test]
fn record_cut_names_each_field_once() {
    let mut v = serde_json::json!({"stdout": "x"});
    crate::tools::record_cut(&mut v, "stdout");
    crate::tools::record_cut(&mut v, "stderr");
    crate::tools::record_cut(&mut v, "stdout");
    assert_eq!(
        v[crate::tools::CUT_FIELDS_KEY],
        serde_json::json!(["stdout", "stderr"])
    );
    let mut s = serde_json::json!("not an object");
    crate::tools::record_cut(&mut s, "stdout");
    assert_eq!(s, serde_json::json!("not an object"));
}

// ---- truncate_compact tests ----

#[test]
fn truncate_compact_under_soft_cap_returns_verbatim() {
    let text = "line1\nline2\nline3";
    assert_eq!(truncate_compact(text, 2_000, 3_000), text);
}

#[test]
fn truncate_compact_exact_soft_cap_returns_verbatim() {
    // Exactly at the soft cap — no truncation
    let text = "x".repeat(2_000);
    assert_eq!(truncate_compact(&text, 2_000, 3_000), text);
}

#[test]
fn truncate_compact_at_line_boundary() {
    // Line 1 is 1,800 bytes; line 2 is 600 bytes → total 2,401 (> soft_max=2_000)
    // Last '\n' is at byte 1,800, which is ≤ hard_max=3_000 → truncate there
    let line1 = "a".repeat(1_800);
    let line2 = "b".repeat(600);
    let text = format!("{}\n{}", line1, line2);

    let result = truncate_compact(&text, 2_000, 3_000);

    assert!(result.starts_with(&line1), "should keep line1 intact");
    assert!(!result.contains(&line2), "should drop line2");
    assert!(
        result.contains("… (truncated)"),
        "should append truncation note"
    );
}

#[test]
fn truncate_compact_no_newlines_uses_hard_cap() {
    // Single 5,000-byte line — no '\n' → hard-cap at 3,000 bytes
    let text = "x".repeat(5_000);
    let result = truncate_compact(&text, 2_000, 3_000);

    assert!(
        result.starts_with(&"x".repeat(3_000)),
        "should keep first 3,000 bytes"
    );
    assert!(result.ends_with("… (truncated)"), "should append note");
    // Sanity check: result is not longer than hard_max + note
    assert!(result.len() <= 3_000 + 20);
}

#[test]
fn truncate_compact_preserves_text_exactly_at_hard_cap() {
    // Text is 2,500 bytes (> soft) with a single newline at position 2,400.
    // Line boundary (2,400) is between soft (2,000) and hard (3,000) — use it.
    let line1 = "a".repeat(2_400);
    let line2 = "b".repeat(99);
    let text = format!("{}\n{}", line1, line2);

    let result = truncate_compact(&text, 2_000, 3_000);

    assert!(result.starts_with(&line1), "should keep line1");
    assert!(!result.contains(&line2), "should not include line2");
    assert!(result.contains("… (truncated)"));
}

#[test]
fn truncate_compact_unicode_does_not_panic() {
    // Regression test for the read_file crash on docs/ARCHITECTURE.md.
    // Box-drawing chars (─, │, ┌, etc.) are 3 bytes each in UTF-8.
    // A hard_max that lands mid-char must NOT cause a panic.
    let box_line: String = "─".repeat(700); // 2100 bytes
    let prefix = "x".repeat(100);
    let text = format!("{}\n{}", prefix, box_line); // >2000 bytes, no newline after 101

    // Must not panic regardless of where hard_max falls inside multi-byte chars.
    let result = truncate_compact(&text, 2_000, 3_000);
    assert!(result.contains("… (truncated)"), "should be truncated");
    // Result must be valid UTF-8 (no mid-char slices)
    assert!(std::str::from_utf8(result.as_bytes()).is_ok());
}

#[test]
fn floor_char_boundary_lands_on_boundary() {
    let s = "ab─cd"; // 'a'=1, 'b'=1, '─'=3 bytes (E2 94 80), 'c'=1, 'd'=1
                     // bytes: 0='a', 1='b', 2-4='─', 5='c', 6='d'
    assert_eq!(floor_char_boundary(s, 0), 0);
    assert_eq!(floor_char_boundary(s, 2), 2); // before '─'
    assert_eq!(floor_char_boundary(s, 3), 2); // inside '─' → back to 2
    assert_eq!(floor_char_boundary(s, 4), 2); // inside '─' → back to 2
    assert_eq!(floor_char_boundary(s, 5), 5); // after '─'
    assert_eq!(floor_char_boundary(s, 6), 6);
    assert_eq!(floor_char_boundary(s, 100), s.len()); // clamp to len
}

#[test]
fn safe_truncate_avoids_mid_char_split() {
    let s = "ab\u{2500}cd"; // 'a'=1, 'b'=1, '\u{2500}'=3 bytes, 'c'=1, 'd'=1
    assert_eq!(safe_truncate(s, 0), "");
    assert_eq!(safe_truncate(s, 2), "ab");
    assert_eq!(safe_truncate(s, 3), "ab"); // inside 3-byte char → round down
    assert_eq!(safe_truncate(s, 4), "ab"); // still inside
    assert_eq!(safe_truncate(s, 5), "ab\u{2500}");
    assert_eq!(safe_truncate(s, 100), s); // clamp to len
}

// ---- elicitation tests ----

#[derive(Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
struct TestConfirm {
    confirm: bool,
}
rmcp::elicit_safe!(TestConfirm);

#[tokio::test]
async fn elicit_returns_none_when_no_peer() {
    let ctx = bare_ctx().await;
    let result = ctx.elicit::<TestConfirm>("Test?").await;
    assert!(result.is_ok());
    assert!(result.unwrap().is_none());
}

#[tokio::test]
async fn bounded_is_none_when_the_future_does_not_finish_in_time() {
    use crate::tools::core::types::bounded;
    let started = std::time::Instant::now();
    let out = bounded(
        std::time::Duration::from_millis(30),
        std::future::pending::<Option<u8>>(),
    )
    .await;
    assert!(out.is_none(), "a never-completing answer is no answer");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(5),
        "it returned at the limit, not when the future ended"
    );
}

#[tokio::test]
async fn bounded_passes_through_an_answer_that_arrives_in_time() {
    use crate::tools::core::types::bounded;
    let out = bounded(std::time::Duration::from_secs(5), async { 7u8 }).await;
    assert_eq!(out, Some(7));
}

#[tokio::test]
async fn elicit_with_timeout_returns_none_when_no_peer() {
    let ctx = bare_ctx().await;
    let result = ctx
        .elicit_with_timeout::<TestConfirm>("Test?", std::time::Duration::from_millis(30))
        .await;
    assert!(result.unwrap().is_none());
}

#[test]
fn elicit_user_declined_is_recoverable_error() {
    // UserDeclined must produce a RecoverableError (isError: false at MCP level),
    // not a plain anyhow error (isError: true). We verify this by constructing the
    // error the same way the elicit() match arm does and checking the downcast.
    let e: anyhow::Error = RecoverableError::with_hint(
        ELICIT_DECLINED_MSG,
        "Re-issue the call with a more specific argument to avoid the disambiguation prompt",
    )
    .into();
    assert!(
        e.downcast_ref::<RecoverableError>().is_some(),
        "UserDeclined must be a RecoverableError so it routes to isError:false"
    );
}

#[test]
fn elicit_user_cancelled_is_recoverable_error() {
    // UserCancelled must produce a RecoverableError (isError: false at MCP level),
    // not a plain anyhow error (isError: true).
    let e: anyhow::Error = RecoverableError::with_hint(
        ELICIT_CANCELLED_MSG,
        "Re-issue the call with a more specific argument to avoid the disambiguation prompt",
    )
    .into();
    assert!(
        e.downcast_ref::<RecoverableError>().is_some(),
        "UserCancelled must be a RecoverableError so it routes to isError:false"
    );
}

// ---- availability tests ----

mod availability_tests {
    use super::*;

    struct AlwaysTool;
    #[async_trait::async_trait]
    impl Tool for AlwaysTool {
        fn name(&self) -> &str {
            "always"
        }
        fn description(&self) -> &str {
            ""
        }
        fn input_schema(&self) -> serde_json::Value {
            serde_json::json!({})
        }
        async fn call(
            &self,
            _i: serde_json::Value,
            _c: &ToolContext,
        ) -> anyhow::Result<serde_json::Value> {
            Ok(serde_json::json!({}))
        }
    }

    #[test]
    fn default_availability_is_always() {
        let t = AlwaysTool;
        let caps = ToolCapabilities {
            has_lsp: false,
            has_embeddings: false,
            has_git_remote: false,
            has_libraries: false,
            shell_enabled: false,
            doc_over_mcp: true,
        };
        assert!(t.availability(&caps).is_available(&ToolCapabilities {
            has_lsp: false,
            has_embeddings: false,
            has_git_remote: false,
            has_libraries: false,
            shell_enabled: false,
            doc_over_mcp: true,
        }));
        assert!(matches!(t.availability(&caps), Availability::Always));
    }

    #[test]
    fn availability_gates_toggle_correctly() {
        let off = ToolCapabilities {
            has_lsp: false,
            has_embeddings: false,
            has_git_remote: false,
            has_libraries: false,
            shell_enabled: false,
            doc_over_mcp: true,
        };
        let on = ToolCapabilities {
            has_lsp: true,
            has_embeddings: true,
            has_git_remote: true,
            has_libraries: true,
            shell_enabled: true,
            doc_over_mcp: true,
        };
        assert!(!Availability::RequiresLsp.is_available(&off));
        assert!(Availability::RequiresLsp.is_available(&on));
        assert!(Availability::Always.is_available(&off));
        assert!(!Availability::RequiresShell.is_available(&off));
        assert!(Availability::RequiresShell.is_available(&on));
        assert!(
            !Availability::RequiresDocOverMcp.is_available(&ToolCapabilities {
                doc_over_mcp: false,
                ..on
            })
        );
        assert!(Availability::RequiresDocOverMcp.is_available(&on));
    }
}

async fn rooted_ctx(root: &std::path::Path) -> ToolContext {
    std::fs::create_dir_all(root.join(".codescout")).unwrap();
    ToolContext {
        agent: crate::agent::Agent::new(Some(root.to_path_buf()))
            .await
            .unwrap(),
        lsp: crate::lsp::LspManager::new_arc(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(
            crate::tools::guide_ledger::GuideLedger::mid_session(),
        )),
        workspace_override: None,
    }
}

// ---- `wrote_to`: naming the checkout an unpinned write reached ----
//
// docs/issues/archive/2026-08-27-edit-code-writes-to-session-default-not-pinned-workspace.md
//
// Measured over 195,126 tool calls: a pin-armed REFUSAL would have blocked
// 9,914 writes (30.3% of the corpus) to catch at most 18 real misroutes. So
// this annotation refuses nothing — it only says which tree an ambiguous write
// actually reached.

/// `EchoTool` is a read, and the annotation is gated on `is_write`. `name` is a
/// field because the exemption list is keyed on it.
struct WriteEchoTool {
    name: &'static str,
    result: serde_json::Value,
}

#[async_trait::async_trait]
impl Tool for WriteEchoTool {
    fn name(&self) -> &str {
        self.name
    }
    fn description(&self) -> &str {
        "test write"
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({})
    }
    fn is_write(&self, _input: &serde_json::Value) -> bool {
        true
    }
    async fn call(
        &self,
        _input: serde_json::Value,
        _ctx: &ToolContext,
    ) -> anyhow::Result<serde_json::Value> {
        Ok(self.result.clone())
    }
}

/// Drive a write through the real `call_content` path and parse its answer back.
/// Going through `call_content` rather than calling the helper directly is the
/// point: it is the wiring — the pin check, the `is_write` capture before
/// `input` is consumed, the ordering against path-stripping — that can break.
async fn write_echo(
    ctx: &ToolContext,
    name: &'static str,
    result: serde_json::Value,
) -> serde_json::Value {
    let tool = WriteEchoTool { name, result };
    let content = tool.call_content(serde_json::json!({}), ctx).await.unwrap();
    let text = content[0]
        .as_text()
        .map(|t| t.text.clone())
        .unwrap_or_default();
    serde_json::from_str(&text).expect("a write result must round-trip as JSON")
}

/// Stub tool exercising the operator-rules routing path in `call_content`.
///
/// **Historical note, kept because it is why this stub exists.** When this was
/// written, no production tool overrode `selector_key` except
/// `LibrarianAdapter` — `Memory` in particular did not — so OP-3
/// (`serves: memory.write`) could not route on a real
/// `memory(action="write", ...)` call, even though it is the rule Task 6
/// expects that call to surface. That is no longer true: `Memory` opts in as of
/// the fix to
/// docs/issues/archive/2026-08-28-triggered-operator-rules-route-nothing-in-production.md,
/// and `the_real_memory_tool_supplies_a_selector_key_for_op_3` below asserts it
/// against the real tool rather than this stand-in.
///
/// The stub is retained deliberately: it exercises the router against a
/// synthetic corpus without depending on `Memory`'s call path or its on-disk
/// state, which is what lets the routing filters be tested in isolation. Read
/// it as a test double, no longer as a paper-over. This stub
/// projects `{tool}.{action}` the same way `LibrarianAdapter::selector_key`
/// does, so the router path in `call_content` can be exercised regardless.
///
/// **Keep this stub's own `selector_key` override, even though `Tool`'s inverted
/// default (2026-09-01) now produces an identical key.** Deleting it as redundant
/// would make every router test in this file depend on the default under test, so a
/// regression to `None` would red them all and bury the one signal that names the
/// cause. Independence from the default is the property, not the projection.
struct RoutedEchoTool {
    name: &'static str,
    result: serde_json::Value,
}

#[async_trait::async_trait]
impl Tool for RoutedEchoTool {
    fn name(&self) -> &str {
        self.name
    }
    fn description(&self) -> &str {
        "test routed"
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({})
    }
    async fn call(
        &self,
        _input: serde_json::Value,
        _ctx: &ToolContext,
    ) -> anyhow::Result<serde_json::Value> {
        Ok(self.result.clone())
    }
    fn selector_key(&self, input: &serde_json::Value) -> Option<String> {
        match input.get("action").and_then(serde_json::Value::as_str) {
            Some(action) => Some(format!("{}.{}", self.name(), action)),
            None => Some(self.name().to_string()),
        }
    }
}

/// Joins every text block in a `call_content` result, in order, for substring
/// assertions that don't care which block carried the text.
fn joined_text(content: &[rmcp::model::Content]) -> String {
    content
        .iter()
        .filter_map(|c| c.as_text().map(|t| t.text.clone()))
        .collect::<Vec<_>>()
        .join("\n")
}

/// OP-3 (`triggered`, serves `memory.write`) must arrive once per session for
/// a call shape it serves, and not again on a repeat of the same shape — the
/// same once-per-session contract the guide ledger already gives topics, now
/// asserted for the `op:OP-3` key. `RoutedEchoTool` stands in for `memory` (see its
/// doc comment) so the router filters can be exercised without depending on `Memory`'s
/// call path, its on-disk state, or the trait default this file also tests. The real
/// tool has supplied a key since `2447f709`, and supplies it via the inverted default
/// as of 2026-09-01 — `crate::tools::memory::tests::a_real_memory_write_call_delivers_op_3`
/// is the end-to-end assertion against the real tool.
///
/// Also checks the delivered payload rather than just the marker (a mutation
/// emitting the `operator-rule OP-3` comment with an empty or wrong body
/// would otherwise ship green), and that a present-but-non-matching selector
/// — `memory.read`, absent from OP-3's `**Serves:**` — routes nothing.
#[tokio::test]
async fn a_triggered_operator_rule_is_delivered_once_per_session() {
    let ctx = bare_ctx().await;
    let tool = RoutedEchoTool {
        name: "memory",
        result: serde_json::json!({"ok": true}),
    };
    let input = serde_json::json!({"action": "write"});

    let first = tool.call_content(input.clone(), &ctx).await.unwrap();
    let first_text = joined_text(&first);
    assert!(
        first_text.contains("operator-rule OP-3"),
        "expected an OP-3 operator-rule block on the first memory.write call, got: {first_text}"
    );
    assert!(
        first_text.contains("codescout memory or a tracker"),
        "expected OP-3's imperative payload, not just its marker, got: {first_text}"
    );

    let second = tool.call_content(input, &ctx).await.unwrap();
    let second_text = joined_text(&second);
    assert!(
        !second_text.contains("operator-rule OP-3"),
        "OP-3 must be delivered once per session for this call shape, got a repeat: {second_text}"
    );

    // A present-but-non-matching selector: `memory.read` isn't in OP-3's
    // `**Serves:**` (`memory.write` only), so it must route nothing.
    let non_matching = serde_json::json!({"action": "read"});
    let third = tool.call_content(non_matching, &ctx).await.unwrap();
    let third_text = joined_text(&third);
    assert!(
        !third_text.contains("operator-rule "),
        "a non-matching action must not deliver any operator rule, got: {third_text}"
    );
}

/// The REAL `Memory` tool must supply a selector key, or `OP-3`
/// (`**Serves:** memory.write`) can never route on a real call.
///
/// This is the assertion `RoutedEchoTool` has been standing in for, and the
/// substitution is the whole defect: the routing tests above are green against
/// a stub *named* `"memory"` that projects `{tool}.{action}`, while the
/// production `Memory` took the trait default and returned `None`. So the suite
/// proved the router works and said nothing about whether any real call reaches
/// it — a green suite and a dead feature were consistent with each other for as
/// long as the stub was the only caller.
///
/// Mutation that must kill this: make `Tool::selector_key`'s default return `None`
/// (`src/tools/core/types.rs`), which `Shape::matches` treats as "cannot match".
///
/// *(Updated 2026-09-01. This read "delete `Memory`'s `selector_key` override". That
/// mutation no longer exists: the default was inverted to opt every tool in, and
/// `Memory`'s now-redundant override was deleted, so there is nothing left to remove.
/// A stated kill-mutation that can no longer be applied credits a test with coverage it
/// does not have — and reads entirely plausibly while doing so, which is why this moved
/// rather than being left alone.)*
#[test]
fn the_real_memory_tool_supplies_a_selector_key_for_op_3() {
    let tool = crate::tools::memory::Memory;
    assert_eq!(
        tool.selector_key(&serde_json::json!({
            "action": "write",
            "topic": "t",
            "content": "c"
        }))
        .as_deref(),
        Some("memory.write"),
        "OP-3 declares `Serves: memory.write`; without this key route() is never \
         consulted for a real memory write, however correct the rule and matcher are"
    );
}

/// `OP-4` declares `**Serves:** edit_file(path~/.claude), create_file(path~/.claude)`,
/// so both write tools must supply a selector key or `route()` is never consulted
/// for either.
///
/// Neither takes an `action`, so the key is the bare tool name — the tool-only
/// shape `Shape::matches` already supports. `route.rs` currently hands itself
/// `Some("edit_file")` as an explicitly *synthetic* selector for this reason,
/// its own comment noting the string "never actually reaches `route()` on a
/// real call".
///
/// **This does not make `OP-4` fire, and that is deliberate.** Its `path~`
/// predicate is evaluated against the tool's *response*, and write tools return
/// no path by the no-echo convention
/// (`docs/issues/archive/2026-08-28-op-4-path-predicate-can-never-fire.md`, whose own
/// mutations show that widening to `wrote_to` still does not fire while a real
/// `abs_path` does). That is a second, independent defect. This closes only the
/// routing precondition — without it, fixing the predicate would change nothing.
///
/// Mutation that must kill this: make `Tool::selector_key`'s default return `None`
/// (`src/tools/core/types.rs`), which `Shape::matches` treats as "cannot match".
/// Updated 2026-09-01 from "drop either override": both overrides were deleted as
/// redundant when the default was inverted, so neither is available to mutate.
#[test]
fn the_real_write_tools_supply_selector_keys_for_op_4() {
    let input = serde_json::json!({"path": "/home/u/.claude/settings.json"});
    assert_eq!(
        crate::tools::edit_file::EditFile
            .selector_key(&input)
            .as_deref(),
        Some("edit_file"),
        "OP-4 serves edit_file(path~/.claude); without the key route() never runs"
    );
    assert_eq!(
        crate::tools::create_file::CreateFile
            .selector_key(&input)
            .as_deref(),
        Some("create_file"),
        "OP-4 serves create_file(path~/.claude) in the same breath — covering only \
         one of the pair would leave the rule half-routable, which is harder to \
         notice than not routable at all"
    );
}

/// OP-1 is `always`-bound, so `route()` must never surface it through
/// `call_content` — `always` rules are resident in the profile, not routed
/// just-in-time.
///
/// This documents intent at the delivery layer, but it is not what proves
/// the `Binding::Triggered` filter load-bearing: OP-1 carries no
/// `**Serves:**` entries at all (Gate 6 in `operator_rules::validate`
/// forbids an `always` rule from having any), so the selector-match filter
/// inside `route_in` already excludes it on its own — deleting the binding
/// filter leaves this test green. That was observed directly, not
/// inferred: RED, run before the `op_content` block existed in
/// `call_content`, passed vacuously — nothing was emitted for any tool
/// yet, so `OP-1` was trivially absent. GREEN, run after `op_content`
/// landed, passed again, but for the different reason above rather than
/// because the binding filter was actually exercised. The mutation is
/// caught one layer down by
/// `operator_rules::route::tests::route_in_excludes_an_always_rule_even_when_its_selector_matches`,
/// which builds a synthetic `always` rule with a matching `serves` — a
/// combination `validate` forbids the real ledger from ever holding.
///
/// Reuses the same `memory.write` call as the test above so this at least
/// asserts absence in a call already known to deliver something (OP-3),
/// rather than in a call that delivers nothing at all.
#[tokio::test]
async fn an_always_operator_rule_is_never_delivered_by_the_router() {
    let ctx = bare_ctx().await;
    let tool = RoutedEchoTool {
        name: "memory",
        result: serde_json::json!({"ok": true}),
    };
    let content = tool
        .call_content(serde_json::json!({"action": "write"}), &ctx)
        .await
        .unwrap();
    let text = joined_text(&content);
    assert!(
        !text.contains("operator-rule OP-1"),
        "OP-1 is `always`-bound and must never arrive via the triggered-rule router: {text}"
    );
}

/// A worktree-bearing checkout, plus a ctx rooted at it.
async fn worktree_repo_ctx(tmp: &tempfile::TempDir) -> (std::path::PathBuf, ToolContext) {
    let root = tmp.path().join("main");
    std::fs::create_dir_all(&root).unwrap();
    seed_linked_worktree(&root, "feat");
    let ctx = rooted_ctx(&root).await;
    (root, ctx)
}

/// The leak this closes: a write that resolved against the session default
/// answered with a bare `status: ok`, indistinguishable from the calls that
/// landed in the tree the caller meant.
#[tokio::test]
async fn an_unpinned_write_names_the_checkout_it_reached() {
    let tmp = tempfile::tempdir().unwrap();
    let (_root, ctx) = worktree_repo_ctx(&tmp).await;
    let expected = ctx.agent.project_root_for(None).await.unwrap();
    let expected = expected.display().to_string();

    let val = write_echo(&ctx, "edit_code", serde_json::json!("ok")).await;

    assert_eq!(
        val.get("wrote_to").and_then(|v| v.as_str()),
        Some(expected.as_str()),
        "an unpinned write in a repo with linked worktrees must name the tree it \
         reached, absolutely; got {val}"
    );
    assert_eq!(
        val.get("status").and_then(|v| v.as_str()),
        Some("ok"),
        "promoting the bare `\"ok\"` must preserve it as `status`, not discard \
         the tool's own answer; got {val}"
    );
}

/// A write must name the **path it wrote**, not only the checkout root.
///
/// `OP-4` declares `**Serves:** edit_file(path~/.claude)`, and its predicate runs
/// through `names_path_containing`, which scans the tool's *response*. Writes answer
/// `"ok"` under the no-echo convention, promoted here to `{"status":"ok","wrote_to":…}`
/// — and `wrote_to` is the project ROOT, not the file. So the rule could never match a
/// write to `~/.claude/…`: the one field present names the wrong thing.
/// `docs/issues/archive/2026-08-28-op-4-path-predicate-can-never-fire.md` records exactly this,
/// its Mutation 1 showing that widening the scan to `wrote_to` still does not fire while
/// a response carrying a real `abs_path` does.
///
/// The path is captured from `&input` before `self.call` consumes it — the same
/// pre-consumption capture `selector` and `annotate_root` already use — and clones one
/// string rather than the input, which for `edit_file`/`create_file` carries whole file
/// bodies.
///
/// Deliberately asserts a path OUTSIDE the project root: that is `OP-4`'s actual target,
/// and it also survives the path-stripper, so the assertion cannot pass by accident on a
/// relativised value.
///
/// Mutation that must kill this: drop the `abs_path` insertion and the response carries
/// `wrote_to` alone, which is the current behaviour.
#[tokio::test]
async fn a_write_response_names_the_path_it_wrote_so_op_4_can_match() {
    let tmp = tempfile::tempdir().unwrap();
    let (_root, ctx) = worktree_repo_ctx(&tmp).await;
    let tool = WriteEchoTool {
        name: "edit_file",
        result: serde_json::json!("ok"),
    };
    // Absolute ON THIS PLATFORM, and outside the project root on both.
    //
    // The assertion below needs `abs_path` to echo this literal back, which only happens
    // when the input is already absolute. `/home/u/.claude/settings.json` is absolute on
    // POSIX and is NOT on Windows — no drive letter, no UNC — so the write resolved it
    // against the temp project root instead and the response carried no `abs_path` at
    // all. The assertion then read `None` on the three Windows lanes and wine while
    // passing on Linux and macOS (CI run 33433055755).
    //
    // "Outside the project root" is the property the test actually depends on (it is
    // OP-4's target, and it survives the path-stripper). Keep that true of both arms if
    // either literal changes.
    let target = if cfg!(windows) {
        r"C:\Users\u\.claude\settings.json"
    } else {
        "/home/u/.claude/settings.json"
    };
    let content = tool
        .call_content(serde_json::json!({ "path": target }), &ctx)
        .await
        .unwrap();
    let text = content[0]
        .as_text()
        .map(|t| t.text.clone())
        .unwrap_or_default();
    let val: serde_json::Value =
        serde_json::from_str(&text).expect("a write result must round-trip as JSON");

    assert_eq!(
        val.get("abs_path").and_then(|v| v.as_str()),
        Some(target),
        "a write must name the path it wrote, or a path~ predicate has nothing to \
         match on; got {val}"
    );
    assert_eq!(
        val.get("status").and_then(|v| v.as_str()),
        Some("ok"),
        "adding the path must not discard the tool's own answer; got {val}"
    );
}

/// `OP-4` now routes on a write response the pipeline actually produced.
///
/// This replaces `op_4s_path_predicate_cannot_fire_against_a_write_response_today`
/// in `operator_rules::route`, which pinned the defect and told its reader
/// *"when this test starts failing, that is the fix landing"*. It never failed.
/// Its fixture was a hand-written `json!({"status":"ok","wrote_to":…})` bound to a
/// variable named `observed`, so it asserted against a response no tool returns —
/// and could not notice the fix any more than it could have noticed the bug. Same
/// shape as `RoutedEchoTool` supplying the `selector_key` the real tool lacked.
///
/// So the response here is not written by hand: it comes back out of
/// `call_content`, past the path-stripper and both annotations, and is fed to
/// `route` unmodified. The selector is supplied explicitly, which is honest
/// because `the_real_write_tools_supply_selector_keys_for_op_4` proves the real
/// tool produces exactly that string — the two tests meet at a value both check.
///
/// Mutation that must kill this: drop the `abs_path` insertion in `call_content`
/// and the response falls back to `wrote_to` alone, which names the project root
/// and matches no `~/.claude` needle.
#[tokio::test]
async fn op_4_routes_on_a_write_response_the_pipeline_produced() {
    let tmp = tempfile::tempdir().unwrap();
    let (_root, ctx) = worktree_repo_ctx(&tmp).await;
    let tool = WriteEchoTool {
        name: "edit_file",
        result: serde_json::json!("ok"),
    };
    let content = tool
        .call_content(
            serde_json::json!({"path": "/home/u/.claude/settings.json"}),
            &ctx,
        )
        .await
        .unwrap();
    let text = content[0]
        .as_text()
        .map(|t| t.text.clone())
        .unwrap_or_default();
    let produced: serde_json::Value =
        serde_json::from_str(&text).expect("a write result must round-trip as JSON");

    let hit = crate::operator_rules::route::route(Some("edit_file"), &produced);
    assert!(
        hit.iter().any(|r| r.id == "OP-4"),
        "OP-4 must route on a real write response naming a ~/.claude path; \
         produced={produced}, routed={:?}",
        hit.iter().map(|r| &r.id).collect::<Vec<_>>()
    );

    // Guard the guard: a write to a path OUTSIDE ~/.claude must NOT route, or the
    // assertion above would be equally satisfied by a predicate that matches
    // everything — which is the failure mode a `path~` predicate exists to avoid.
    let elsewhere = tool
        .call_content(serde_json::json!({"path": "/home/u/work/notes.md"}), &ctx)
        .await
        .unwrap();
    let text = elsewhere[0]
        .as_text()
        .map(|t| t.text.clone())
        .unwrap_or_default();
    let other: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert!(
        !crate::operator_rules::route::route(Some("edit_file"), &other)
            .iter()
            .any(|r| r.id == "OP-4"),
        "a write outside ~/.claude must not route OP-4: {other}"
    );
}

/// `OP-4` delivered end-to-end by the REAL `EditFile`, in one call.
///
/// Closes the gap the OP-4 fix named in its own `unverified:` field and left open:
/// *"no test performs an actual `edit_file` write to a `~/.claude` path and asserts OP-4
/// arrives; what is asserted is that the pipeline produces a matching response and that the
/// real `EditFile` supplies the selector, which is two tests meeting at a value both check
/// rather than one call proving the whole."* The sibling test above is that pipeline half; this
/// is the one call.
///
/// **Two changes made this writable, and neither was available when the sibling was written.**
/// `a6b4fc35` gave write responses a path (`annotate_write_path`), and `30b6fc41` inverted
/// `Tool::selector_key`'s default — so `EditFile` supplies its own selector and `call_content`
/// runs the router itself. The sibling's explicit `route(Some("edit_file"), …)` is no longer
/// the only way to reach the router, which is what lets this assert on the delivered block
/// instead of on a value fed back in by hand.
///
/// **The negative control runs FIRST, and that order is load-bearing.** OP-4 is delivered once
/// per session (ledger key `op:OP-4`), so a non-matching call made *after* the matching one
/// would show no OP-4 block whatever the predicate did — a control that passes just as happily
/// against a match-everything predicate. Running it first is what makes its silence mean "the
/// predicate declined this path" rather than "the ledger was already spent".
///
/// **Both paths must be ABSOLUTE.** `annotate_write_path` keys by absoluteness, so a relative
/// `.claude/settings.json` is filed under `rel_path` as `.claude/settings.json` — which does
/// not contain the `/.claude` needle. Passing a relative path here would fail this test for a
/// reason that has nothing to do with routing.
///
/// **Mutation, and what it does and does not establish.** Making `annotate_write_path` insert
/// nothing kills this test — and also kills
/// `a_write_response_names_the_path_it_wrote_so_op_4_can_match` and the sibling above, so it
/// establishes that the annotation matters and NOT that this test is uniquely necessary
/// (`reconnaissance-patterns:R-164`). What this test uniquely adds is coverage of the real
/// `EditFile` body plus delivery in one call — a named gap closed, not a mutation nothing else
/// catches.
///
/// **A mutation that does NOT kill it, recorded because I predicted it would.** Forcing the key
/// to `rel_path` regardless of absoluteness leaves this test green: `names_path_containing`
/// scans `abs_path` AND `rel_path`, so an absolute path misfiled under the relative key still
/// matches the needle. Only `a_write_response_names_the_path_it_wrote_so_op_4_can_match` dies,
/// which is correct — the key choice is load-bearing for honesty, not for matching, exactly as
/// `annotate_write_path`'s own doc says ("a lie the matcher happens not to notice"). My first
/// draft of this comment named that swap as a kill-mutation; it was measured and it is not one.
#[tokio::test]
async fn a_real_edit_file_write_under_dot_claude_delivers_op_4() {
    let tmp = tempfile::tempdir().unwrap();
    // `rooted_ctx`, deliberately not `worktree_repo_ctx`: that helper seeds a linked
    // worktree, which is what its own callers are testing, and a write into an
    // ambiguous checkout is refused before it can reach the router.
    let root = tmp.path().join("main");
    std::fs::create_dir_all(&root).unwrap();
    let ctx = rooted_ctx(&root).await;

    // Negative control, FIRST — see the doc comment on why the order is load-bearing.
    // Not a `.md` file: IL-5 routes markdown to `edit_file`'s heading grammar, and the
    // refusal would fail this control for a reason unrelated to the predicate under test.
    let outside = root.join("notes.toml");
    std::fs::write(&outside, "alpha = 1\n").unwrap();
    let control = crate::tools::edit_file::EditFile
        .call_content(
            serde_json::json!({
                "path": outside.display().to_string(),
                "old_string": "alpha = 1",
                "new_string": "alpha = 2",
            }),
            &ctx,
        )
        .await
        .expect("the control write must SUCCEED, or its silence about OP-4 proves nothing");
    let control_text = joined_text(&control);
    assert!(
        !control_text.contains("operator-rule OP-4"),
        "a write outside ~/.claude must not deliver OP-4 — without this the assertion below \
         is equally satisfied by a predicate matching every path: {control_text}"
    );

    // The matching write.
    let dot_claude = root.join(".claude");
    std::fs::create_dir_all(&dot_claude).unwrap();
    let target = dot_claude.join("settings.json");
    std::fs::write(&target, "{\"model\": \"opus\"}\n").unwrap();
    let hit = crate::tools::edit_file::EditFile
        .call_content(
            serde_json::json!({
                "path": target.display().to_string(),
                "old_string": "opus",
                "new_string": "sonnet",
            }),
            &ctx,
        )
        .await
        .expect("the write must succeed — call_content's `?` would skip the router entirely");
    let text = joined_text(&hit);
    assert!(
        text.contains("operator-rule OP-4"),
        "a real edit_file write under .claude must deliver OP-4 through call_content in ONE \
         call — this is the composition the two sibling tests could not establish. Got: {text}"
    );
    // The marker is not the rule: a mutation emitting the comment with an empty or wrong body
    // would otherwise ship green. Same reasoning as
    // `a_triggered_operator_rule_is_delivered_once_per_session`.
    assert!(
        text.contains("all four profiles"),
        "the OP-4 block arrived without its imperative — marker present, rule text absent: \
         {text}"
    );
}

/// The no-echo write convention, guarded. Single-checkout repos — every test
/// tempdir, and the overwhelmingly common real case — must be byte-identical to
/// before this change. This is the test that makes the conditional shape change
/// safe to ship.
#[tokio::test]
async fn a_write_without_worktrees_keeps_the_bare_ok() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("main");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    let ctx = rooted_ctx(&root).await;

    let val = write_echo(&ctx, "edit_code", serde_json::json!("ok")).await;

    assert_eq!(
        val,
        serde_json::json!("ok"),
        "no worktrees means no ambiguity: the response shape must not change"
    );
}

/// A pinned call already named its target in the call. Annotating it would be
/// noise on exactly the calls that were never at risk.
#[tokio::test]
async fn a_pinned_write_is_not_annotated() {
    let tmp = tempfile::tempdir().unwrap();
    let (root, mut ctx) = worktree_repo_ctx(&tmp).await;
    ctx.workspace_override = Some(root);

    let val = write_echo(&ctx, "edit_code", serde_json::json!("ok")).await;

    assert_eq!(
        val,
        serde_json::json!("ok"),
        "a pinned write is unambiguous by construction; got {val}"
    );
}

/// The annotation must not cost the tool its own answer.
#[tokio::test]
async fn annotating_an_object_result_preserves_its_fields() {
    let tmp = tempfile::tempdir().unwrap();
    let (_root, ctx) = worktree_repo_ctx(&tmp).await;

    let val = write_echo(
        &ctx,
        "edit_code",
        serde_json::json!({"status": "ok", "inserted_at_line": 4}),
    )
    .await;

    assert_eq!(
        val.get("inserted_at_line").and_then(|v| v.as_u64()),
        Some(4),
        "the tool's own fields must survive annotation; got {val}"
    );
    assert!(
        val.get("wrote_to").is_some(),
        "object results must still be annotated; got {val}"
    );
}

/// `approve_write` grants a write scope; it writes no file. Naming a checkout
/// there would describe something that did not happen.
#[tokio::test]
async fn an_exempt_tool_is_not_annotated() {
    let tmp = tempfile::tempdir().unwrap();
    let (_root, ctx) = worktree_repo_ctx(&tmp).await;

    let val = write_echo(&ctx, "approve_write", serde_json::json!("ok")).await;

    // The tool's bare `"ok"` now arrives as `{status: "ok"}` because the worktree-read
    // notice is live in this repo and a bare string has nowhere to carry it (it used to
    // be swallowed silently). What this test pins is the ANNOTATION: no `wrote_to`.
    assert_eq!(val["status"], "ok", "the answer is kept: {val}");
    assert!(
        val.get("wrote_to").is_none(),
        "a tool that writes no project-relative path must not claim a checkout; got {val}"
    );
}

/// Like `EchoTool`, but its compact summary is DERIVED from the result it is
/// handed. `EchoTool::format_compact` ignores its `_result` argument and
/// returns a stored string, so it cannot detect whether the value was stripped
/// before or after the summary was built — which is exactly the ordering this
/// test exists to pin.
struct SummarizingEchoTool {
    result: serde_json::Value,
}

#[async_trait::async_trait]
impl Tool for SummarizingEchoTool {
    fn name(&self) -> &str {
        "summarizing_echo_tool"
    }
    fn description(&self) -> &str {
        "test"
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({})
    }
    async fn call(
        &self,
        _input: serde_json::Value,
        _ctx: &ToolContext,
    ) -> anyhow::Result<serde_json::Value> {
        Ok(self.result.clone())
    }
    fn format_compact(&self, result: &serde_json::Value) -> Option<String> {
        let first = result["matches"][0]["file"].as_str().unwrap_or("?");
        Some(format!("200 matches\n\nfirst: {first}"))
    }
}

#[tokio::test]
async fn call_content_relativizes_path_keys_but_not_content() {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let ctx = rooted_ctx(&root).await;
    let root_fwd = crate::util::fs::to_forward_slash(&root);

    let literal = format!("REPO = \"{root_fwd}/.worktrees/single-stage\"");
    let tool = EchoTool {
        result: serde_json::json!({
            "file": format!("{root_fwd}/src/lib.rs"),
            "content": literal,
            "project_root": root_fwd,
        }),
        user_summary: None,
    };

    let content = tool
        .call_content(serde_json::json!({}), &ctx)
        .await
        .unwrap();
    let text = content[0].as_text().map(|t| t.text.as_str()).unwrap_or("");

    assert!(
        text.contains("\"src/lib.rs\""),
        "path key must relativize: {text}"
    );
    // Substring-match against the raw rendered text won't work here: `literal`
    // contains embedded `"` characters, and JSON string encoding always
    // backslash-escapes those in the serialized text, so the raw bytes of
    // `literal` never appear verbatim in `text` even when the value is
    // perfectly preserved. Parse back and compare the Value instead — that's
    // what "byte-identical content" actually means for a JSON-carried string.
    let parsed: serde_json::Value = serde_json::from_str(text).expect("primary block must be JSON");
    assert_eq!(
        parsed["content"].as_str(),
        Some(literal.as_str()),
        "file CONTENT must survive byte-identical: {text}"
    );
    assert!(
        text.contains(&format!("\"project_root\": \"{root_fwd}\"")),
        "root-valued field must stay absolute, never \"\": {text}"
    );
}
/// A project root whose own path holds a backslash is an ordinary Linux directory. A path value
/// shown in its real spelling (`display_path`) and one still in the forward-slash spelling
/// (`to_forward_slash`) both start with a different text of that root, so both must relativize.
/// Before the second prefix existed, the real spelling stayed absolute under such a root.
#[cfg(unix)]
#[tokio::test]
async fn call_content_relativizes_a_path_under_a_root_whose_name_holds_a_backslash() {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap().join("aw\\proj");
    std::fs::create_dir_all(&root).unwrap();
    let ctx = rooted_ctx(&root).await;
    let shown = crate::util::fs::display_path(&root);
    let rewritten = crate::util::fs::to_forward_slash(&root);
    assert_ne!(shown, rewritten, "the fixture root must hold a backslash");

    let tool = EchoTool {
        result: serde_json::json!({
            "file": format!("{shown}/src/lib.rs"),
            "path": format!("{rewritten}/src/other.rs"),
        }),
        user_summary: None,
    };
    let content = tool
        .call_content(serde_json::json!({}), &ctx)
        .await
        .unwrap();
    let text = content[0].as_text().map(|t| t.text.as_str()).unwrap_or("");
    let parsed: serde_json::Value = serde_json::from_str(text).expect("primary block must be JSON");
    assert_eq!(
        parsed["file"].as_str(),
        Some("src/lib.rs"),
        "the real spelling of a path under the root must relativize: {text}"
    );
    assert_eq!(
        parsed["path"].as_str(),
        Some("src/other.rs"),
        "the forward-slash spelling must still relativize: {text}"
    );
}

#[tokio::test]
async fn call_content_buffered_summary_is_built_from_the_stripped_value() {
    // Pins the ordering invariant: strip runs BEFORE format_compact builds the
    // buffer summary. Reversed, absolute paths escape through the serialized
    // envelope — 85% of the leaks measured before this change.
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let ctx = rooted_ctx(&root).await;
    let root_fwd = crate::util::fs::to_forward_slash(&root);

    // 500, not the 200 an unstripped-size estimate would suggest: the whole
    // point of this test is that `exceeds_inline_limit` now runs on the
    // ALREADY-STRIPPED json, so the item count must be big enough to clear
    // the 10 KB threshold using short relative paths, not long absolute ones
    // (a tmp dir under a short `/tmp` mount makes 200 fall back under budget).
    let items: Vec<serde_json::Value> = (0..500)
        .map(|i| serde_json::json!({ "file": format!("{root_fwd}/src/f_{i}.rs"), "line": i }))
        .collect();
    let tool = SummarizingEchoTool {
        result: serde_json::json!({ "matches": items }),
    };

    let content = tool
        .call_content(serde_json::json!({}), &ctx)
        .await
        .unwrap();
    let text = content[0].as_text().map(|t| t.text.as_str()).unwrap_or("");

    assert!(
        text.contains("@tool_"),
        "test data must exceed the inline budget: {text}"
    );
    assert!(
        text.contains("first: src/f_0.rs"),
        "format_compact must have observed the STRIPPED value: {text}"
    );
    assert!(
        !text.contains(&format!("{root_fwd}/src/")),
        "no absolute project path may survive into the buffered envelope: {text}"
    );

    // The envelope alone isn't enough: a mutation that strips the summary but
    // leaves the *stored* @tool_* payload unstripped would pass every
    // assertion above, since the payload itself never appears in `text`. Read
    // the buffer back and check the payload directly — this is the one
    // surface the legacy `server::post_process` text-level strip never
    // covered, so it has no fallback if this wiring regresses.
    let parsed: serde_json::Value = serde_json::from_str(text).expect("envelope must be JSON");
    let output_id = parsed["output_id"]
        .as_str()
        .expect("envelope must carry output_id");
    let buffered_payload = ctx
        .output_buffer
        .get(output_id)
        .expect("output_id must resolve in the buffer")
        .stdout;
    assert!(
        !buffered_payload.contains(&format!("{root_fwd}/")),
        "the stored @tool_* payload must itself be stripped, not just the envelope: {buffered_payload}"
    );
}

#[test]
fn param_aliases_defaults_to_empty_so_a_tool_opts_in() {
    // A tool that says nothing declares no aliases: the normalizer is a no-op
    // for it, which is what makes this safe to add to the trait rather than to
    // each implementor.
    struct Bare;
    #[async_trait::async_trait]
    impl crate::tools::Tool for Bare {
        fn name(&self) -> &str {
            "bare"
        }
        fn description(&self) -> &str {
            "d"
        }
        fn input_schema(&self) -> serde_json::Value {
            serde_json::json!({"type":"object"})
        }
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

// ---- Task 3: wiring `normalize_params`/`correction_notice` into `call_content` ----
//
// .superpowers/sdd/2026-09-10-parameter-alias-collapse/task-3-brief.md,
// docs/trackers/ledgers/adr/2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and.md § Amendment 2026-09-10.

/// A tool that declares an alias, echoes what `call()` actually received, and can
/// be switched between the two OutputForms and a large payload. One fixture for
/// all three render paths so the paths are the only variable.
struct AliasEcho {
    form: OutputForm,
    big: bool,
}

#[async_trait::async_trait]
impl Tool for AliasEcho {
    fn name(&self) -> &str {
        "alias_echo"
    }
    fn description(&self) -> &str {
        "d"
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({"type":"object","properties":{"path":{"type":"string","description":"p"}}})
    }
    fn param_aliases(&self) -> crate::tools::param_alias::AliasMap {
        &[("file_path", "path")]
    }
    fn output_form(&self) -> OutputForm {
        self.form
    }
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
        _ctx: &ToolContext,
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
    let ctx = bare_ctx().await;
    let tool = AliasEcho {
        form: OutputForm::Json,
        big: false,
    };
    let out = tool
        .call_content(serde_json::json!({ "file_path": "src/x.rs" }), &ctx)
        .await
        .unwrap();
    let t = text_of(&out);
    assert!(
        t.contains("seen=\"path\"") || t.contains("\"seen\": \"path\""),
        "call() must receive `path` and no `file_path`: {t}"
    );
}

#[tokio::test]
async fn correction_reaches_the_caller_on_the_json_path() {
    let ctx = bare_ctx().await;
    let tool = AliasEcho {
        form: OutputForm::Json,
        big: false,
    };
    let out = tool
        .call_content(serde_json::json!({ "file_path": "src/x.rs" }), &ctx)
        .await
        .unwrap();
    let t = text_of(&out);
    // Exact shape, not substrings: `t.contains("file_path")` is satisfied by a
    // bare `"warning": "file_path..."` string or by `received`/`superseded_by`
    // swapped, so it survives a rename-the-key or flatten-to-string mutation.
    // Parse and assert the Ruling-9 shape by field.
    let v: serde_json::Value = serde_json::from_str(&t)
        .unwrap_or_else(|e| panic!("json path must be valid JSON: {e}: {t}"));
    assert_eq!(
        v["corrections"]["param_aliases"]["params"][0]["received"], "file_path",
        "corrections.param_aliases.params[0].received must name the alias actually sent: {t}"
    );
    assert_eq!(
        v["corrections"]["param_aliases"]["params"][0]["canonical"], "path",
        "corrections.param_aliases.params[0].canonical must name the canonical key it was rewritten to: {t}"
    );
    assert!(
        v["corrections"]["param_aliases"]["hint"].is_string(),
        "corrections.param_aliases.hint must be a string (Ruling 9: object, never a bare string or a `warning` key): {t}"
    );
}

#[tokio::test]
async fn correction_reaches_the_caller_on_the_compact_text_path() {
    // THE REGRESSION THAT ALREADY HAPPENED ONCE, to `workspace_notice`:
    // docs/issues/archive/2026-09-02-the-worktree-notice-is-injected-then-discarded-by-every-compact-renderer.md
    // `format_compact` renders only the fields the tool knows about, so a key the
    // framework added after `call()` returned is dropped unless re-attached HERE.
    let ctx = bare_ctx().await;
    let tool = AliasEcho {
        form: OutputForm::Text,
        big: false,
    };
    let out = tool
        .call_content(serde_json::json!({ "file_path": "src/x.rs" }), &ctx)
        .await
        .unwrap();
    let t = text_of(&out);
    assert!(
        t.contains("seen="),
        "the compact render must still be present: {t}"
    );
    assert!(
        t.contains("file_path"),
        "compact-text path dropped the correction — this is the 2026-09-02 bug: {t}"
    );
    // Item 3 (round 3): `t.contains("file_path")` above is presence-only and is
    // equally satisfied by dumping the serialized `{params, hint}` OBJECT into
    // the text renderer instead of the HINT STRING (`param_notice`) that
    // `types.rs` actually prefixes — a text renderer cannot carry a JSON
    // object (that's why `param_notice` and `param_corrections` are built as
    // two separate values at all), so a regression that substitutes one for
    // the other would still contain the substring "file_path" (it's nested
    // inside the serialized `params[0].received` field) and pass the
    // assertion above unnoticed.
    //
    // Rather than lean on a proxy (`!contains('{')`) alone, assert on the
    // NAME the system already gives this text: `correction_notice()`
    // (`src/tools/core/param_alias.rs`) is the pure function `types.rs` calls
    // to build `param_notice`, so recomputing its exact output here and
    // requiring it verbatim in `t` pins the WIRING — that Site B prefixes
    // that function's output and not something else.
    //
    // It is NOT strictly stronger than the proxy below, and saying so would be
    // the false-coverage direction: both sides of this assertion derive from
    // the same production function, so a reword of `correction_notice` moves
    // them in lockstep and this stays green. The two assertions are monotone in
    // OPPOSITE directions — this one is blind to a superset (the notice plus
    // surrounding JSON satisfies it), the proxy is blind to a reword — so
    // neither subsumes the other and both are required. See the block below,
    // which documents the concrete regression this one does not catch.
    let expected_notice = crate::tools::param_alias::correction_notice(
        "alias_echo",
        &[crate::tools::param_alias::Correction {
            received: "file_path".to_string(),
            canonical: "path",
            conflicted: false,
            superseded_by: None,
        }],
    )
    .expect("a correction must yield a notice");
    assert!(
        t.contains(&expected_notice),
        "Site B must carry exactly the text `correction_notice()` produces for \
         this call, not a proxy for it: expected {expected_notice:?} in {t}"
    );
    // Kept alongside the exact-text check above, not dropped: `expected_notice`
    // contains no `{`, but a regression that dumps the whole serialized
    // `corrections` object into the text renderer would still contain
    // `expected_notice` as a substring (JSON string-encodes it verbatim inside
    // quotes), so the exact-match assertion alone does NOT catch that
    // regression. This one does.
    assert!(
        !t.contains('{'),
        "Site B must carry the correction HINT STRING, not a serialized \
         corrections object — a JSON blob dumped into the text renderer would \
         still satisfy the substring check above: {t}"
    );
}

#[tokio::test]
async fn correction_reaches_the_caller_on_the_buffered_path() {
    let ctx = bare_ctx().await;
    let tool = AliasEcho {
        form: OutputForm::Json,
        big: true,
    };
    let out = tool
        .call_content(serde_json::json!({ "file_path": "src/x.rs" }), &ctx)
        .await
        .unwrap();
    let t = text_of(&out);
    assert!(t.contains("output_id"), "payload should have buffered: {t}");
    // Same exact-shape assertion as the json path (Important 1): a substring
    // check here is satisfied by a `warning` key or a flattened bare-string
    // notice, neither of which is the Ruling-9 `{params, hint}` object.
    let v: serde_json::Value = serde_json::from_str(&t)
        .unwrap_or_else(|e| panic!("buffered envelope must be valid JSON: {e}: {t}"));
    assert_eq!(
        v["corrections"]["param_aliases"]["params"][0]["received"], "file_path",
        "buffered envelope must carry the correction, not just the buffer: {t}"
    );
    assert!(
        v["corrections"]["param_aliases"]["hint"].is_string(),
        "corrections.param_aliases.hint must be a string: {t}"
    );
}

// ---- Fix round 2: the merge branch at types.rs ~:1235 had NO test at all —
// every fixture above leaves `val`'s own `corrections` key absent, so only the
// `None` arm (a flat, uncontested insert) was ever exercised. The two
// fixtures below are the only in-tree tools that BOTH declare
// `param_aliases()` AND return their own `corrections` from `call()`, which is
// what puts the `Some(object)` and `Some(non-object)` arms under test for the
// first time.

/// MANDATORY GUARD (item 1). Mirrors `find.rs`'s `{filter, hint}` shape
/// exactly — `hint` INCLUDED — because that is precisely what collides with
/// the framework's own `{params, hint}` advisory at the merge site. Without
/// this fixture a regression from the current nested merge back to a flat
/// per-key `insert` (which silently overwrites one `hint` with the other) is
/// invisible: no other test in this file gives `val` a pre-existing
/// `corrections` object to merge into.
struct AliasAndOwnObjectCorrections {
    /// LOAD-BEARING: drives `call()`'s payload past the inline budget so the SAME
    /// fixture exercises the buffered render path. Without a `big` arm the
    /// buffered path had no fixture returning its own `corrections` at all, which
    /// is exactly how the envelope came to drop it unnoticed. Setting this to
    /// `false` at every call site silently retires the buffered-path guards.
    big: bool,
}

#[async_trait::async_trait]
impl Tool for AliasAndOwnObjectCorrections {
    fn name(&self) -> &str {
        "alias_and_own_object_corrections"
    }
    fn description(&self) -> &str {
        "d"
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({"type":"object"})
    }
    fn param_aliases(&self) -> crate::tools::param_alias::AliasMap {
        &[("file_path", "path")]
    }
    async fn call(
        &self,
        input: serde_json::Value,
        _ctx: &ToolContext,
    ) -> anyhow::Result<serde_json::Value> {
        let mut out = serde_json::json!({
            "path": input["path"],
            // LOAD-BEARING: the key is `hint`, matching find.rs:1290's own
            // `{filter, hint}` shape byte-for-byte. Renaming it to anything
            // else stops exercising the collision this fixture exists for.
            "corrections": { "filter": [], "hint": "TOOL" },
        });
        if self.big {
            out["filler"] = serde_json::json!("x".repeat(15_000));
        }
        Ok(out)
    }
}

#[tokio::test]
async fn merge_preserves_both_the_tools_own_hint_and_the_framework_alias_hint() {
    let ctx = bare_ctx().await;
    let out = AliasAndOwnObjectCorrections { big: false }
        .call_content(serde_json::json!({ "file_path": "src/x.rs" }), &ctx)
        .await
        .unwrap();
    let t = text_of(&out);
    let v: serde_json::Value = serde_json::from_str(&t)
        .unwrap_or_else(|e| panic!("json path must be valid JSON: {e}: {t}"));
    assert_eq!(
        v["corrections"]["hint"], "TOOL",
        "the tool's OWN corrections.hint must survive the merge — a flat per-key \
         `insert` of the framework's `{{params, hint}}` object would silently \
         overwrite it because both shapes use the key `hint`: {t}"
    );
    assert!(
        v["corrections"]["param_aliases"]["hint"].is_string(),
        "the framework's own alias-correction advisory must ALSO reach the caller, \
         nested under a key that cannot collide with the tool's own: {t}"
    );
}

/// MANDATORY GUARD (item 2). Mirrors `update.rs:763`'s bare-ARRAY
/// `corrections` shape (`out["corrections"] = json!(corrections)`) — latent
/// in-tree today because `update.rs` itself never declares `param_aliases()`,
/// which is exactly why nothing would have caught this arm silently dropping
/// the framework's advisory.
struct AliasAndOwnArrayCorrections {
    /// LOAD-BEARING, for the same reason as the sibling fixture's field: it is
    /// what puts the non-object `corrections` arm under test on the BUFFERED
    /// path, where nothing exercised it before.
    big: bool,
}

#[async_trait::async_trait]
impl Tool for AliasAndOwnArrayCorrections {
    fn name(&self) -> &str {
        "alias_and_own_array_corrections"
    }
    fn description(&self) -> &str {
        "d"
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({"type":"object"})
    }
    fn param_aliases(&self) -> crate::tools::param_alias::AliasMap {
        &[("file_path", "path")]
    }
    async fn call(
        &self,
        input: serde_json::Value,
        _ctx: &ToolContext,
    ) -> anyhow::Result<serde_json::Value> {
        let mut out = serde_json::json!({
            "path": input["path"],
            // LOAD-BEARING: a bare array, not an object — this is what routes
            // through the `Some(_)` non-object arm (types.rs) rather than the
            // `Some(object)` arm the fixture above exercises. An object here
            // would silently stop testing item 2 while still passing.
            "corrections": ["lifted: status"],
        });
        if self.big {
            out["filler"] = serde_json::json!("x".repeat(15_000));
        }
        Ok(out)
    }
}

#[tokio::test]
async fn a_bare_array_corrections_does_not_silently_drop_the_framework_advisory() {
    let ctx = bare_ctx().await;
    let out = AliasAndOwnArrayCorrections { big: false }
        .call_content(serde_json::json!({ "file_path": "src/x.rs" }), &ctx)
        .await
        .unwrap();
    let t = text_of(&out);
    let v: serde_json::Value = serde_json::from_str(&t)
        .unwrap_or_else(|e| panic!("json path must be valid JSON: {e}: {t}"));
    assert_eq!(
        v["corrections"]["tool"][0], "lifted: status",
        "the tool's own bare-array corrections must survive being promoted to hold \
         the framework's advisory too: {t}"
    );
    assert!(
        v["corrections"]["param_aliases"]["hint"].is_string(),
        "item 2: the framework's advisory must reach the caller even when \
         `corrections` already held a non-object shape — this arm used to silently \
         drop it instead: {t}"
    );
}

/// THE DEFECT (`1e11cf9357136e0e`): the overflow envelope is rebuilt from a fixed
/// key literal, so a tool's OWN `corrections` stayed inside the buffer while the
/// framework's alias advisory was explicitly re-attached. Whether a caller learned
/// their request had been reinterpreted therefore depended on how big the ANSWER
/// was — a request-side fact gated on a result-side property.
///
/// This test drives the shape the bug was observed in, which is NOT the shape the
/// neighbouring buffered-path test drives. See its control assertion below.
#[tokio::test]
async fn the_tools_own_corrections_reaches_the_caller_on_the_buffered_path() {
    let ctx = bare_ctx().await;
    // `path`, NOT `file_path`: no alias repair fires, so `param_corrections` is
    // `None` and the framework's advisory is out of play entirely. That is the
    // production shape — `doc(action="find", rel_path=…)` lifts a top-level param
    // into the filter and reports it under its OWN `corrections` without any alias
    // repair — and it is the half the envelope used to drop.
    let out = AliasAndOwnObjectCorrections { big: true }
        .call_content(serde_json::json!({ "path": "src/x.rs" }), &ctx)
        .await
        .unwrap();
    let t = text_of(&out);
    let v: serde_json::Value = serde_json::from_str(&t)
        .unwrap_or_else(|e| panic!("buffered envelope must be valid JSON: {e}: {t}"));
    assert!(
        v["output_id"].as_str().unwrap_or("").starts_with("@tool_"),
        "the payload must actually have overflowed, or this test silently \
         re-checks the inline path that was never broken: {t}"
    );
    assert_eq!(
        v["corrections"]["hint"], "TOOL",
        "the TOOL's own corrections must ride the overflow envelope. It used to \
         stay in the buffer, reachable only by spending the second round-trip the \
         governing ADR exists to remove: {t}"
    );
    // THE CONTROL, and it is the whole point of this test rather than a garnish.
    // TWO unrelated mechanisms write the key `corrections` here: the framework's
    // param-alias advisory, which always reached this envelope, and the tool's
    // own, which did not. A test asserting the framework's half passes against
    // the UNFIXED code — the bug file records that exact substitution nearly
    // closing it wrongly. Asserting the framework's half is ABSENT means this
    // test can only be satisfied by the half that was broken.
    assert!(
        v["corrections"]["param_aliases"].is_null(),
        "no alias was used, so the framework advisory must NOT be present — if it \
         is, this test is measuring the mechanism that was never broken: {t}"
    );
}

/// The overwrite twin of the test above. Until this fix the buffered path did
/// `buffered["corrections"] = {param_aliases: …}` — a wholesale assignment — so on
/// a call where BOTH halves have something to say, carrying the tool's corrections
/// without also routing the framework's through the shared merge would trade one
/// silent drop for the other.
#[tokio::test]
async fn the_buffered_envelope_keeps_both_the_tools_own_hint_and_the_framework_alias_hint() {
    let ctx = bare_ctx().await;
    let out = AliasAndOwnObjectCorrections { big: true }
        .call_content(serde_json::json!({ "file_path": "src/x.rs" }), &ctx)
        .await
        .unwrap();
    let t = text_of(&out);
    let v: serde_json::Value = serde_json::from_str(&t)
        .unwrap_or_else(|e| panic!("buffered envelope must be valid JSON: {e}: {t}"));
    assert!(
        v["output_id"].as_str().unwrap_or("").starts_with("@tool_"),
        "the payload must actually have overflowed: {t}"
    );
    assert_eq!(
        v["corrections"]["hint"], "TOOL",
        "the tool's own corrections.hint must survive the framework's advisory \
         being attached — a wholesale `corrections = {{param_aliases}}` assignment \
         destroys it, and that is what this path used to do: {t}"
    );
    assert!(
        v["corrections"]["param_aliases"]["hint"].is_string(),
        "and the framework's advisory must still arrive at the address it has on \
         the other two render paths: {t}"
    );
}

/// The non-object arm, on the buffered path. `update.rs:763` writes a bare ARRAY
/// `corrections`, which routes through `merge_param_corrections`'s promote-to-object
/// arm rather than its insert arm. Carrying the tool's value into the envelope
/// without the shared merge would leave this arm dropping the framework's half.
#[tokio::test]
async fn a_bare_array_corrections_survives_the_buffered_path_with_the_framework_advisory() {
    let ctx = bare_ctx().await;
    let out = AliasAndOwnArrayCorrections { big: true }
        .call_content(serde_json::json!({ "file_path": "src/x.rs" }), &ctx)
        .await
        .unwrap();
    let t = text_of(&out);
    let v: serde_json::Value = serde_json::from_str(&t)
        .unwrap_or_else(|e| panic!("buffered envelope must be valid JSON: {e}: {t}"));
    assert!(
        v["output_id"].as_str().unwrap_or("").starts_with("@tool_"),
        "the payload must actually have overflowed: {t}"
    );
    assert_eq!(
        v["corrections"]["tool"][0], "lifted: status",
        "the tool's own bare-array corrections must reach the caller, promoted \
         under `tool` so the framework's advisory fits beside it: {t}"
    );
    assert!(
        v["corrections"]["param_aliases"]["hint"].is_string(),
        "and the framework's advisory must not be dropped by that promotion: {t}"
    );
}

// ---- The ERROR path (2026-09-10 bug `50ac8439bae8b9bf`, archived). Every fixture above
// returns `Ok`, so every render site exercised above sits below the `?` that used
// to swallow the advisory whole. These are the fixture-level twin of
// `src/server.rs`'s `the_dispatch_boundary_announces_the_repair_when_call_errs`:
// that gate proves the wire shape through real registered tools and
// `route_tool_error`; these pin the branch's own boundaries — the fatal-error
// carve-out, the preservation of the error's existing guidance, and the merge arm
// when the error already carries a `corrections` key of its own — none of which a
// real tool produces today.

/// A tool that declares the same alias as `AliasEcho` and whose `call()` FAILS.
/// Deliberately a sibling rather than a flag on `AliasEcho`: the two fixtures are
/// the two cells of one experiment, identical in tool name and alias so that Ok/Err
/// is the only variable — the same design the bug file's wire reproduction used,
/// and the only shape that rules out "this fixture never announces anything".
///
/// FIXTURE NOTE, load-bearing: `form` exists so both `OutputForm`s can be driven
/// even though the error path has no compact-text render — the CLAIM is that the
/// advisory's address does not depend on `output_form()`, and a fixture pinned to
/// one form cannot express it. `own_corrections` seeds `RecoverableError::extra`
/// with a `corrections` key; drop it and the merge arm in
/// `merge_param_corrections` reached from the error path loses its only exerciser.
struct AliasErr {
    form: OutputForm,
    fatal: bool,
    own_corrections: bool,
}

#[async_trait::async_trait]
impl Tool for AliasErr {
    fn name(&self) -> &str {
        "alias_err"
    }
    fn description(&self) -> &str {
        "d"
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({"type":"object","properties":{"path":{"type":"string","description":"p"}}})
    }
    fn param_aliases(&self) -> crate::tools::param_alias::AliasMap {
        &[("file_path", "path")]
    }
    fn output_form(&self) -> OutputForm {
        self.form
    }
    async fn call(
        &self,
        _input: serde_json::Value,
        _ctx: &ToolContext,
    ) -> anyhow::Result<serde_json::Value> {
        if self.fatal {
            anyhow::bail!("LSP crashed unexpectedly");
        }
        let mut e = crate::tools::RecoverableError::with_hint(
            "pattern looks like a regex (found '|')",
            "Use grep(pattern=\"...\") for regex text search",
        );
        if self.own_corrections {
            e = e.with_extra(
                "corrections",
                serde_json::json!({ "filter": [], "hint": "TOOL" }),
            );
        }
        Err(e.into())
    }
}

/// Downcast helper: the advisory rides `RecoverableError::extra`, which
/// `route_tool_error` splices into the response body at the top level. Asserting
/// here rather than through `route_tool_error` keeps these tests in the module that
/// owns the mechanism; the end-to-end wire shape is pinned in `src/server.rs`.
fn recoverable_extra(e: anyhow::Error) -> serde_json::Value {
    let rec = e
        .downcast::<crate::tools::RecoverableError>()
        .unwrap_or_else(|e| panic!("expected a RecoverableError, got: {e}"));
    serde_json::Value::Object((*rec.extra).clone())
}

#[tokio::test]
async fn the_advisory_reaches_the_caller_on_the_error_path_for_both_output_forms() {
    let ctx = bare_ctx().await;
    // Both forms assert the IDENTICAL address. That agreement is the claim: the
    // error path has no compact-text render (`route_tool_error` always emits JSON),
    // so a second carrier for `OutputForm::Text` tools would give one mechanism two
    // addresses depending on a fact the caller cannot see.
    for form in [OutputForm::Json, OutputForm::Text] {
        let tool = AliasErr {
            form,
            fatal: false,
            own_corrections: false,
        };
        let err = tool
            .call_content(serde_json::json!({ "file_path": "src/x.rs" }), &ctx)
            .await
            .expect_err("the fixture's call() must fail — otherwise this is the success path");
        // The ORIGINAL error text and its guidance must both survive: the advisory
        // is ADDITIVE. Asserting only the advisory would stay green for an
        // implementation that replaced the refusal with it, which is the opposite
        // of the bug's own finding (the refusal's remedy routes the caller straight
        // back through the un-announced alias, so both facts must arrive together).
        let msg = err.to_string();
        assert!(
            msg.contains("pattern looks like a regex"),
            "{form:?}: the original error message must survive: {msg}"
        );
        assert!(
            msg.contains("Use grep(pattern="),
            "{form:?}: the error's own Guidance must survive: {msg}"
        );
        let extra = recoverable_extra(err);
        assert_eq!(
            extra["corrections"]["param_aliases"]["params"][0]["received"], "file_path",
            "{form:?}: the error path dropped the advisory — this is the 2026-09-10 bug: {extra}"
        );
        assert_eq!(
            extra["corrections"]["param_aliases"]["params"][0]["canonical"], "path",
            "{form:?}: params[0].canonical must name the key the alias was rewritten to: {extra}"
        );
        assert!(
            extra["corrections"]["param_aliases"]["hint"].is_string(),
            "{form:?}: the Ruling-9 shape is {{params, hint}} — never a bare string: {extra}"
        );
    }
}

#[tokio::test]
async fn the_error_paths_advisory_does_not_clobber_the_errors_own_corrections() {
    // The `Some(object)` arm of `merge_param_corrections`, reached from the ERROR
    // path. LIVE, not latent, and this comment said the opposite until 2026-09-11:
    // `doc` declares aliases AND `find.rs` writes its own object-shaped
    // `corrections`, so a real `doc(action="find", query=…)` takes this arm on every
    // call — verified on the wire, the response carries `find.rs`'s `filter`/`hint`
    // and `param_aliases` beside them. The stale "no in-tree tool produces this"
    // reading is why nobody added a real-tool exerciser: a fixture guarding a latent
    // collision reads as sufficient, while the same fixture guarding a LIVE
    // production path leaves the integration untested. This test is real coverage of
    // the arm either way; what was wrong was its population, not its assertions.
    // The shared helper is what makes one guard cover both call sites rather than
    // two copies drifting apart.
    let ctx = bare_ctx().await;
    let tool = AliasErr {
        form: OutputForm::Json,
        fatal: false,
        own_corrections: true,
    };
    let err = tool
        .call_content(serde_json::json!({ "file_path": "src/x.rs" }), &ctx)
        .await
        .expect_err("the fixture's call() must fail");
    let extra = recoverable_extra(err);
    assert_eq!(
        extra["corrections"]["hint"], "TOOL",
        "the error's OWN corrections.hint must survive — a flat per-key merge \
         overwrites it with the framework's: {extra}"
    );
    assert!(
        extra["corrections"]["param_aliases"]["hint"].is_string(),
        "and the framework's advisory must still arrive alongside it: {extra}"
    );
}

#[tokio::test]
async fn a_fatal_error_is_left_untouched_and_that_is_the_documented_boundary() {
    // POSITIVE half first: the fatal error's message and TYPE are unchanged at
    // THIS layer (`call_content`'s own return value) — it is still a bare
    // `anyhow::Error` here, not converted to `RecoverableError`, which would flip
    // `isError` and stop aborting siblings. What DOES change, one layer further
    // out at `route_tool_error` (`src/server.rs`), is the wire TEXT: a `⚠ {hint}`
    // prefix, when an alias was involved — tested end-to-end there by
    // `the_dispatch_boundary_prefixes_the_repair_onto_a_fatal_error_too`, since a
    // fixture-level test at this layer has no `route_tool_error` to observe the
    // prefix through. This test's claim is narrower than its name once implied:
    // the error's IDENTITY is untouched, not that nothing downstream ever reads
    // its `AdvisedError` wrapper.
    //
    // The absence half below is monotone under removal — it would also pass if the
    // whole advisory mechanism died — so it is NOT coverage on its own. It is here
    // as a boundary marker, and it is only meaningful next to
    // `the_advisory_reaches_the_caller_on_the_error_path_for_both_output_forms`
    // above, which fails in exactly that direction. Read the pair, never this alone.
    let ctx = bare_ctx().await;
    let tool = AliasErr {
        form: OutputForm::Json,
        fatal: true,
        own_corrections: false,
    };
    let err = tool
        .call_content(serde_json::json!({ "file_path": "src/x.rs" }), &ctx)
        .await
        .expect_err("the fixture's call() must fail");
    assert_eq!(
        err.to_string(),
        "LSP crashed unexpectedly",
        "a fatal error's message must reach `route_tool_error` byte-identical — \
         `AdvisedError`'s Display delegates fully to its inner error"
    );
    assert!(
        err.downcast_ref::<crate::tools::RecoverableError>()
            .is_none(),
        "the fatal error must not have been converted into a RecoverableError to \
         carry the advisory — that would flip isError and stop aborting siblings"
    );
}

#[tokio::test]
async fn no_alias_means_no_notice_anywhere() {
    let ctx = bare_ctx().await;
    let tool = AliasEcho {
        form: OutputForm::Json,
        big: false,
    };
    let out = tool
        .call_content(serde_json::json!({ "path": "src/x.rs" }), &ctx)
        .await
        .unwrap();
    let t = text_of(&out);
    assert!(
        !t.contains("not a parameter"),
        "a clean call must not be decorated: {t}"
    );
}

/// Drives Step 6's fourth mutation (move `normalize_params` below the `write_path`
/// capture). `write_path` reads `input.get("path")` before `self.call()`; if
/// normalization ran after that capture, a `file_path`-only write would resolve no
/// `path` key and the write-path annotation would carry no filename — a hole none of
/// the correction tests above can see, because the correction itself is still
/// announced; only the annotation goes missing.
///
/// **Deviation from the task-3 brief's literal snippet**, which drives this scenario
/// through the real `crate::tools::CreateFile`. At the time this test was written, no
/// production tool overrode `param_aliases()` — that wiring was Task 4/5's job per the
/// plan's file-responsibility table
/// (`docs/superpowers/plans/2026-09-10-parameter-alias-collapse.md` line 45) — so
/// `CreateFile.param_aliases()` returned `&[]` and a `file_path` input would never have
/// reached `normalize_params` regardless of ordering, which would have made the
/// brief's literal test pass or fail for a reason unrelated to the ordering it claims
/// to check. `AliasWriteEcho` below declares the alias itself so the mutation actually
/// exercises what this test names.
///
/// Since superseded: Task 4 landed (`d5f2b736`) and `CreateFile.param_aliases()`
/// (`src/tools/create_file.rs:52`) now returns `crate::fs::PATH_PARAM_ALIAS_MAP`, so a
/// `file_path` input to the real `CreateFile` DOES reach `normalize_params` today. That
/// does not retire this fixture — a dedicated fixture that declares nothing else and
/// carries no side effects still isolates the ordering claim more cleanly than routing
/// through a real write tool's full validation path would, so `AliasWriteEcho` stays.
struct AliasWriteEcho;

#[async_trait::async_trait]
impl Tool for AliasWriteEcho {
    fn name(&self) -> &str {
        "alias_write_echo"
    }
    fn description(&self) -> &str {
        "d"
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({"type":"object"})
    }
    fn param_aliases(&self) -> crate::tools::param_alias::AliasMap {
        &[("file_path", "path")]
    }
    fn is_write(&self, _input: &serde_json::Value) -> bool {
        true
    }
    async fn call(
        &self,
        _input: serde_json::Value,
        _ctx: &ToolContext,
    ) -> anyhow::Result<serde_json::Value> {
        // LOAD-BEARING: must return a bare JSON string, not an object. This is
        // the no-echo write-result shape (`json!("ok")`, per the `conventions`
        // memory), and it exercises `annotate_write_path`'s string→object
        // promotion path specifically — a tidy-up that "simplifies" this to
        // `json!({"status": "ok"})` would still pass every assertion in
        // `normalization_precedes_the_write_path_capture` above while silently
        // dropping that promotion's only coverage in this file.
        Ok(serde_json::json!("ok"))
    }
}

#[tokio::test]
async fn normalization_precedes_the_write_path_capture() {
    let ctx = bare_ctx().await;
    let out = AliasWriteEcho
        .call_content(serde_json::json!({ "file_path": "notes.txt" }), &ctx)
        .await
        .unwrap();
    let t = text_of(&out);
    assert!(
        t.contains("notes.txt"),
        "the write-path annotation must name the file even when given as file_path: {t}"
    );
}

/// Ruling 6: two aliases racing for one canonical, with the canonical itself never
/// supplied, is genuine ambiguity rather than a rename — `superseded_by` names it.
/// `write` toggles `is_write` so one fixture drives both halves of the ADR's
/// write-asymmetry clause: writes must hard-error, reads repair-and-note.
struct AmbiguousAlias {
    write: bool,
}

#[async_trait::async_trait]
impl Tool for AmbiguousAlias {
    fn name(&self) -> &str {
        "ambiguous_alias"
    }
    fn description(&self) -> &str {
        "d"
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({"type":"object"})
    }
    fn param_aliases(&self) -> crate::tools::param_alias::AliasMap {
        &[("file_path", "path"), ("relative_path", "path")]
    }
    fn is_write(&self, _input: &serde_json::Value) -> bool {
        self.write
    }
    async fn call(
        &self,
        input: serde_json::Value,
        _ctx: &ToolContext,
    ) -> anyhow::Result<serde_json::Value> {
        Ok(serde_json::json!({ "path": input["path"] }))
    }
}

/// The write side of Ruling 6's escalation, AND (not by name until now) the
/// only guard against Ruling 6 being escalated too FAR: `AmbiguousAlias` here
/// has no third alias and no explicit-canonical input, so this is the sole
/// test that would catch `:1019`'s `.find(|c| c.superseded_by.is_some())`
/// being broadened (e.g. to also match plain `conflicted` corrections) — a
/// broadened condition would try to hard-error the read-tool sibling below
/// too, and this test's own `.expect_err(...)` masks that failure mode unless
/// the write side is the one under test. See
/// `a_read_tool_repairs_and_notes_the_same_ambiguous_input` for the read side.
#[tokio::test]
async fn a_write_tool_hard_errors_on_two_racing_aliases_with_no_canonical() {
    let ctx = bare_ctx().await;
    let tool = AmbiguousAlias { write: true };
    let err = tool
        .call_content(
            serde_json::json!({ "file_path": "a.rs", "relative_path": "b.rs" }),
            &ctx,
        )
        .await
        .expect_err("an ambiguous write target must hard-error, not silently pick a winner");
    // Must be a RecoverableError specifically, not just an anyhow error with
    // matching text: `route_tool_error` (src/server.rs:1655) downcasts by
    // EXACT TYPE, so `anyhow::bail!(...)` with identical wording would pass
    // every assertion below and still fall to the fatal branch in production,
    // aborting sibling parallel tool calls instead of returning isError:false.
    assert!(
        err.downcast_ref::<RecoverableError>().is_some(),
        "must be a RecoverableError so route_tool_error's exact-type match handles it \
         as a soft failure, not a fatal bail: {err}"
    );
    let msg = err.to_string();
    // Paired substring, not two separate `contains()` checks: the production
    // code assigns `winner_val`/`loser_val` at two adjacent lookups
    // (types.rs ~:1021-1028), and a swap between them would still leave
    // "file_path" and "a.rs" each present *somewhere* in the message —
    // `contains("file_path") && contains("a.rs")` cannot see them landing on
    // the wrong key. Asserting the exact `'key' = "value"` pairing can.
    assert!(
        msg.contains("'file_path' = \"a.rs\""),
        "must name the winning key paired with ITS OWN value, not merely mention both \
         substrings separately: {msg}"
    );
    assert!(
        msg.contains("'relative_path' = \"b.rs\""),
        "must name the losing key paired with ITS OWN value too: {msg}"
    );
    // Item 3: everything above pins the ERROR MESSAGE. The escalation's
    // GUIDANCE (`RecoverableError::with_hint(...)`, types.rs ~:1031-1041) has
    // no coverage at all — mutating `with_hint(...)` to `new(...)` drops the
    // remedy text entirely and every assertion above stays green, because
    // `Display` only appends guidance when present and neither assertion
    // above touches that span. Pin the SHAPE of the remedy, not its wording:
    // it must name BOTH escape routes, and both are things the caller can
    // actually do (resend with only the canonical key, or resend with only
    // one of the two conflicting aliases) — so asserting on them is asserting
    // on an answerable route, not just an arrival. Token-match (not raw
    // substring) so "path" inside "file_path"/"relative_path" doesn't
    // falsely count as naming the canonical route.
    fn names_token(haystack: &str, word: &str) -> bool {
        haystack
            .split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .any(|tok| tok == word)
    }
    let hint = err
        .downcast_ref::<RecoverableError>()
        .and_then(|e| e.hint())
        .expect("the ambiguous-write error must carry a Hint guidance naming the escape routes");
    assert!(
        names_token(hint, "path")
            && names_token(hint, "file_path")
            && names_token(hint, "relative_path"),
        "the hint must name the canonical key as the direct-send route AND both racing \
         aliases as the only-send-one-of route — reds under `with_hint` -> `new`, and \
         survives a rewording that keeps both routes: {hint}"
    );
}

#[tokio::test]
async fn a_read_tool_repairs_and_notes_the_same_ambiguous_input() {
    let ctx = bare_ctx().await;
    let tool = AmbiguousAlias { write: false };
    let out = tool
        .call_content(
            serde_json::json!({ "file_path": "a.rs", "relative_path": "b.rs" }),
            &ctx,
        )
        .await
        .expect("a read tool must repair-and-note, never hard-error, on the same input");
    let t = text_of(&out);
    assert!(t.contains("a.rs"), "the first alias's value must win: {t}");
    assert!(
        t.contains("relative_path"),
        "the notice must name the superseded alias: {t}"
    );
}

/// A result bigger than the pool's byte limit (lowered to the 1 MiB floor) at `call_content`'s
/// backstop: it is buffered as a marked prefix, never whole, and the envelope names how many
/// lines were kept and dropped.
#[tokio::test]
async fn an_oversized_result_is_buffered_as_a_marked_prefix_and_the_envelope_says_so() {
    let mut ctx = bare_ctx().await;
    let limit = crate::tools::output_buffer::MIN_POOL_BYTES;
    ctx.output_buffer = std::sync::Arc::new(
        crate::tools::output_buffer::OutputBuffer::with_byte_limit(20, limit),
    );
    let rows: Vec<String> = (0..120_000).map(|i| format!("row {i:06}")).collect();
    let tool = EchoTool {
        result: serde_json::json!({ "rows": rows }),
        user_summary: None,
    };
    let content = tool
        .call_content(serde_json::json!({}), &ctx)
        .await
        .unwrap();
    let text = content[0]
        .as_text()
        .map(|t| t.text.clone())
        .unwrap_or_default();
    let parsed: serde_json::Value = serde_json::from_str(&text).unwrap();
    let id = parsed["output_id"].as_str().expect("buffered");
    let t = ctx
        .output_buffer
        .get(id)
        .unwrap()
        .truncated
        .expect("the result is over the limit, so it is cut");
    let counts = format!(
        "{} of {} lines kept, {} omitted",
        t.kept_lines,
        t.total_lines,
        t.total_lines - t.kept_lines
    );
    assert!(
        parsed["output_truncated"]
            .as_array()
            .is_some_and(|a| a.iter().any(|n| n
                .as_str()
                .is_some_and(|s| s.contains(&counts) && s.contains(id)))),
        "the envelope must say what was kept and dropped: {text:.800}"
    );
    assert!(ctx.output_buffer.bytes_of(id).unwrap() <= limit / 2);
    ctx.output_buffer.assert_accounting();

    // Fix 2 (review probe RPT): the envelope of a handle that keeps lines, not JSON, names no
    // `json_path` route and counts the bytes it holds, and a `json_path` read of it is refused
    // naming the cut and a line route that works.
    let hint = parsed["hint"].as_str().unwrap();
    assert!(
        !hint.contains("json_path=") && hint.contains("start_line="),
        "the hint must name only routes the handle accepts: {hint}"
    );
    assert_eq!(
        parsed["buffered_bytes"],
        serde_json::json!(ctx.output_buffer.bytes_of(id).unwrap()),
        "buffered_bytes counts what the handle holds: {text:.600}"
    );
    let err = crate::tools::read_file::ReadFile
        .call(
            serde_json::json!({ "path": id, "json_path": "$.rows" }),
            &ctx,
        )
        .await
        .unwrap_err();
    let rec = err.downcast_ref::<RecoverableError>().expect("recoverable");
    let guidance = rec
        .guidance
        .as_ref()
        .map(|g| g.text().to_string())
        .unwrap_or_default();
    assert!(
        guidance.contains("start_line=") && guidance.contains(&counts),
        "the refusal names the line route and the cut: {} / {guidance}",
        rec.message
    );
}
