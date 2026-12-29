use super::*;
use crate::error::{Guidance, RecoverableError};

#[test]
fn tool_context_has_progress_field() {
    // Compile-only test: ensures the progress field exists and has the right type.
    fn _check_progress_field_type(_ctx: &ToolContext) {
        let _p: &Option<std::sync::Arc<crate::progress::ProgressReporter>> = &_ctx.progress;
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

/// An agent that copies a line number out of prose sends `"140. "`, with the sentence
/// punctuation attached. The digits have one reading. A value with anything else after
/// the digits has none and stays unread.
#[test]
fn optional_u64_param_ignores_trailing_sentence_punctuation() {
    use serde_json::json;
    for (given, want) in [
        ("140. ", Some(140)),
        ("140.", Some(140)),
        ("140,", Some(140)),
        (" 140; ", Some(140)),
        ("140:", Some(140)),
        ("1.5", None),
        ("140.x", None),
        ("l40", None),
        (".", None),
        ("", None),
    ] {
        assert_eq!(
            optional_u64_param(&json!({"n": given}), "n"),
            want,
            "{given:?}"
        );
    }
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
/// `path` is two different things across its `require_str_param` call sites: a project
/// **directory** (`workspace(activate)`) and a library root (`workspace(register_library)`).
/// A single global hint for `path` would be confidently wrong at one of the two — worse
/// than the generic template it replaces, because it reads as authoritative.
///
/// Asserting the hints are pairwise DISTINCT is what pins that: no shared table
/// entry can satisfy this test.
#[tokio::test]
async fn one_param_name_meaning_two_things_gets_two_hints() {
    use serde_json::json;
    let ctx = bare_ctx().await;

    let activate = crate::tools::config::ActivateProject
        .call(json!({}), &ctx)
        .await
        .expect_err("workspace(activate) without `path` must be refused")
        .to_string();
    let register = crate::tools::library::RegisterLibrary
        .call(json!({}), &ctx)
        .await
        .expect_err("workspace(register_library) without `path` must be refused")
        .to_string();

    for (label, err) in [
        ("activate_project", &activate),
        ("register_library", &register),
    ] {
        // Assert the refusal is the one under test. Without this the row can pass
        // on an unrelated early error.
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
        activate, register,
        "workspace(activate) wants a project root, workspace(register_library) wants a library \
         root — one hint cannot be right for both"
    );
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

#[test]
fn is_regex_like_allows_js_ts_callback_symbol_names() {
    assert!(!is_regex_like(r#"test("adds") callback"#));
    assert!(!is_regex_like("test('adds') callback"));
    assert!(!is_regex_like(r#"test.only("only one") callback"#));
    assert!(!is_regex_like("beforeEach() callback"));
    assert!(!is_regex_like("t.test(`tmpl ${1 + 1}`) callback"));
    assert!(!is_regex_like(
        r#"describe("foo.*bar|baz [a-z]+? ^$ \d") callback"#
    ));
    assert!(!is_regex_like(r#"test("a (b) c") callback"#));
    assert!(!is_regex_like(r#"test("truncated...) callback"#));
    assert!(!is_regex_like("longCalleeName... callback"));
}

#[test]
fn is_regex_like_still_catches_regex_patterns_ending_in_callback() {
    assert!(is_regex_like("(foo|bar) callback"));
    assert!(is_regex_like("foo.*bar callback"));
    assert!(is_regex_like("test(.*) callback"));
    assert!(is_regex_like("foo(bar|baz) callback"));
    assert!(is_regex_like("some(thing) callback"));
    assert!(is_regex_like(r#"foo|bar("a") callback"#));
    assert!(is_regex_like(r#"foo.*bar("a") callback"#));
    assert!(is_regex_like(r#"[a-z]("a") callback"#));
    assert!(is_regex_like(r#"^test("a") callback"#));
    assert!(is_regex_like(r#"foo..bar("a") callback"#));
    assert!(is_regex_like(r#".test("a") callback"#));
    assert!(is_regex_like(r#"test.("a") callback"#));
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
    ctx.agent.activate(foreign_root.clone()).await.unwrap();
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
    crate::session_key::scope_caller(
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
/// docs/issues/archive/2026-10-17-injected-guide-block-is-joined-to-the-tool-text-with-no-newline.md
#[tokio::test]
async fn a_notice_block_beside_a_non_object_result_starts_on_its_own_line() {
    let (_h, _f, ctx) = displaced_ctx().await;
    let tool = EchoTool {
        result: serde_json::json!([1, 2, 3]),
        user_summary: None,
    };
    let blocks = crate::session_key::scope_caller(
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

/// An unpinned write is served in the active project when a linked worktree exists: the answer
/// carries `wrote_to` (see `annotate_write_root`), so the caller learns where it landed instead of
/// being refused. Measured 2026-11-27: 218 refusals, 103 of them answered by the same call with
/// `workspace=`, 64 of those to the root the refusal named.
#[tokio::test]
async fn an_unpinned_write_is_not_refused_when_a_linked_worktree_exists() {
    use crate::tools::Tool;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("main");
    std::fs::create_dir_all(&root).unwrap();
    seed_linked_worktree(&root, "feat");
    let ctx = rooted_ctx(&root).await;

    let target = root.join("served.txt");
    let result = crate::tools::create_file::CreateFile
        .call(
            serde_json::json!({ "path": target.to_string_lossy(), "content": "payload" }),
            &ctx,
        )
        .await;
    assert!(result.is_ok(), "the write must be served: {result:?}");
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "payload");

    // A pinned call is unchanged: the pin still decides where the bytes land.
    let mut pinned_ctx = rooted_ctx(&root).await;
    pinned_ctx.workspace_override = Some(root.clone());
    crate::tools::create_file::CreateFile
        .call(
            serde_json::json!({ "path": "pinned.txt", "content": "x" }),
            &pinned_ctx,
        )
        .await
        .expect("a pinned write is served");
    assert!(root.join("pinned.txt").exists());
}

/// The same, through the other write tools: an unpinned `edit_file` is served in a repo with a
/// linked worktree, and the path aliases `relative_path` and `file` reach `create_file` and
/// `edit_file` through the real dispatch (`call_content`), which renames them before `call`.
#[tokio::test]
async fn an_unpinned_edit_and_the_path_aliases_are_served_when_a_linked_worktree_exists() {
    use crate::tools::Tool;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("main");
    std::fs::create_dir_all(&root).unwrap();
    seed_linked_worktree(&root, "feat");
    let ctx = rooted_ctx(&root).await;

    std::fs::write(root.join("a.txt"), "one two").unwrap();
    crate::tools::edit_file::EditFile
        .call_content(
            serde_json::json!({ "relative_path": "a.txt", "old_string": "two", "new_string": "2" }),
            &ctx,
        )
        .await
        .expect("an unpinned edit with the `relative_path` alias is served");
    assert_eq!(
        std::fs::read_to_string(root.join("a.txt")).unwrap(),
        "one 2"
    );

    crate::tools::create_file::CreateFile
        .call_content(
            serde_json::json!({ "file": "b.txt", "content": "made" }),
            &ctx,
        )
        .await
        .expect("an unpinned create with the `file` alias is served");
    assert_eq!(std::fs::read_to_string(root.join("b.txt")).unwrap(), "made");
}

/// `activate_call` writes the directory as a JSON string literal, so
/// the call a notice prescribes reads back to the directory it names. Fed a `&str` that is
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
        let call = super::guards::activate_call(dir);
        let (got, rest) =
            crate::util::text::json_string_after(&call, "workspace(action='activate', path=");
        assert_eq!(got, dir, "{call}");
        assert_eq!(rest, ")", "{call}");
    }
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
        };
        assert!(t.availability(&caps).is_available(&ToolCapabilities {
            has_lsp: false,
            has_embeddings: false,
            has_git_remote: false,
            has_libraries: false,
            shell_enabled: false,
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
        };
        let on = ToolCapabilities {
            has_lsp: true,
            has_embeddings: true,
            has_git_remote: true,
            has_libraries: true,
            shell_enabled: true,
        };
        assert!(!Availability::RequiresLsp.is_available(&off));
        assert!(Availability::RequiresLsp.is_available(&on));
        assert!(Availability::Always.is_available(&off));
        assert!(!Availability::RequiresShell.is_available(&off));
        assert!(Availability::RequiresShell.is_available(&on));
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

/// `activate` moves the root and writes no file of the caller's, so its answer must not carry
/// `wrote_to`: the root resolved before the call is the project being left, and for a subagent
/// it is the main agent's project.
/// `docs/boxes/quality/bugs/2026-12-03-a-subagent-s-activate-answers-wrote-to-with-the-main-agent-s.md`
#[tokio::test]
async fn an_activate_does_not_claim_a_checkout_it_wrote_to() {
    let tmp = tempfile::tempdir().unwrap();
    let (root, ctx) = worktree_repo_ctx(&tmp).await;

    let content = crate::tools::config::Workspace
        .call_content(
            serde_json::json!({ "action": "activate", "path": root.display().to_string() }),
            &ctx,
        )
        .await
        .unwrap();
    let text = content[0]
        .as_text()
        .map(|t| t.text.clone())
        .unwrap_or_default();

    assert!(
        text.starts_with(crate::tools::config::ACTIVATION_HEAD),
        "the activate answered: {text}"
    );
    assert!(
        !text.contains("wrote_to"),
        "an activate wrote nothing at the root it left: {text}"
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

/// A held write (`pending_ack`) wrote nothing, so its answer must not carry the two fields that
/// say where a write landed. On 2026-11-26 an `edit_file` outside the project root answered
/// `pending_ack` plus `wrote_to` (the project root) and `abs_path` (the file), which reads like a
/// write that succeeded: the file was unchanged. The handle stays, and so does the reason.
///
/// Mutation that must kill this: drop the `pending_ack` guard of `annotate_write_root` or of
/// `annotate_write_path`, and the matching field comes back.
/// `docs/boxes/quality/frictions/2026-11-26-editing-a-file-of-a-sibling-repository-needs-approve-write.md`
#[tokio::test]
async fn a_held_write_does_not_claim_a_checkout_or_a_path_it_did_not_write() {
    let tmp = tempfile::tempdir().unwrap();
    let (_root, ctx) = worktree_repo_ctx(&tmp).await;
    let target = if cfg!(windows) {
        r"C:\Users\u\.claude\settings.json"
    } else {
        "/home/u/.claude/settings.json"
    };
    let tool = WriteEchoTool {
        name: "edit_file",
        result: serde_json::json!({
            "pending_ack": "@ack_00000001",
            "reason": "nothing was written: the path is outside the project root",
            "hint": "edit_file(path=\"@ack_00000001\") to write it",
        }),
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
        serde_json::from_str(&text).expect("a held write result must round-trip as JSON");

    assert_eq!(
        val.get("pending_ack").and_then(|v| v.as_str()),
        Some("@ack_00000001"),
        "the handle must survive the annotations; got {val}"
    );
    assert!(
        val.get("wrote_to").is_none(),
        "a held write reached no checkout; got {val}"
    );
    assert!(
        val.get("abs_path").is_none(),
        "a held write wrote no path; got {val}"
    );
}

/// An approved write is called with `path=@ack_*`, a handle that names no file. Its answer must name
/// the file that the kept input holds: `rel_path: "@ack_…"` read like a write to a file of that name.
///
/// Mutation that must kill this: take `write_path` from `input["path"]` as it is, with no look at
/// the handle, and the answer names the handle again.
/// `docs/boxes/quality/frictions/2026-12-14-create-file-path-ack-answers-wrote-to-project-root-and-rel.md`
#[tokio::test]
async fn an_approved_write_names_the_file_of_its_handle_and_not_the_handle() {
    let tmp = tempfile::tempdir().unwrap();
    let (_root, ctx) = worktree_repo_ctx(&tmp).await;
    let (target, dir) = if cfg!(windows) {
        (r"C:\Users\u\.claude\settings.json", r"C:\Users\u\.claude")
    } else {
        ("/home/u/.claude/settings.json", "/home/u/.claude")
    };
    let handle = ctx.output_buffer.store_pending_write(
        "edit_file".to_string(),
        serde_json::json!({ "path": target }),
        std::path::PathBuf::from(dir),
    );
    let tool = WriteEchoTool {
        name: "edit_file",
        result: serde_json::json!("ok"),
    };
    let content = tool
        .call_content(serde_json::json!({ "path": handle }), &ctx)
        .await
        .unwrap();
    let text = content[0]
        .as_text()
        .map(|t| t.text.clone())
        .unwrap_or_default();
    let val: serde_json::Value = serde_json::from_str(&text).expect("the answer is JSON");

    assert_eq!(
        val.get("abs_path").and_then(|v| v.as_str()),
        Some(target),
        "the answer names the file the handle stands for; got {val}"
    );
    assert!(
        val.get("rel_path").is_none() && !text.contains("@ack_"),
        "the handle names no file; got {val}"
    );
}

#[tokio::test]
async fn create_file_ack_replay_names_the_file_it_wrote() {
    let tmp = tempfile::tempdir().unwrap();
    let (_root, ctx) = worktree_repo_ctx(&tmp).await;
    let outside = tmp.path().join("outside");
    std::fs::create_dir(&outside).unwrap();
    let target = outside.join("plan.md");
    let handle = ctx.output_buffer.store_pending_write(
        "create_file".into(),
        serde_json::json!({ "path": target, "content": "approved payload" }),
        outside,
    );

    let content = crate::tools::create_file::CreateFile
        .call_content(serde_json::json!({ "path": handle }), &ctx)
        .await
        .unwrap();
    let answer: serde_json::Value =
        serde_json::from_str(&content[0].as_text().unwrap().text).unwrap();
    assert_eq!(
        std::fs::read_to_string(&target).unwrap(),
        "approved payload"
    );
    assert_eq!(answer["status"], "ok", "{answer}");
    assert_eq!(
        answer["abs_path"],
        crate::util::fs::display_path(&target),
        "{answer}"
    );
    assert!(answer.get("rel_path").is_none(), "{answer}");
    assert!(answer.get("wrote_to").is_none(), "{answer}");
}

#[tokio::test]
async fn an_unpinned_edit_file_on_an_absolute_path_in_a_sibling_worktree_omits_wrote_to() {
    let tmp = tempfile::tempdir().unwrap();
    let (root, ctx) = worktree_repo_ctx(&tmp).await;
    let sibling_dir = tmp.path().join("feat").join("docs");
    std::fs::create_dir_all(&sibling_dir).unwrap();
    let sibling_file = sibling_dir.join("x.md");
    std::fs::write(&sibling_file, "before\n").unwrap();

    // Direct absolute path into the sibling worktree.
    let content = crate::tools::edit_file::EditFile
        .call_content(
            serde_json::json!({
                "path": sibling_file.display().to_string(),
                "old_string": "before",
                "new_string": "after",
            }),
            &ctx,
        )
        .await
        .unwrap();
    let val: serde_json::Value = serde_json::from_str(&content[0].as_text().unwrap().text).unwrap();
    assert_eq!(std::fs::read_to_string(&sibling_file).unwrap(), "after\n");
    assert_eq!(
        val.get("abs_path").and_then(serde_json::Value::as_str),
        Some(sibling_file.display().to_string().as_str()),
        "{val}"
    );
    assert!(
        val.get("wrote_to").is_none(),
        "an unpinned edit in a sibling worktree must not claim wrote_to = main root: {val}"
    );

    // Absolute path with `..` traversing out of `main` into the sibling worktree.
    let traversal = root.join("..").join("feat").join("docs").join("x.md");
    let content = crate::tools::edit_file::EditFile
        .call_content(
            serde_json::json!({
                "path": traversal.display().to_string(),
                "old_string": "after",
                "new_string": "again",
            }),
            &ctx,
        )
        .await
        .unwrap();
    let val: serde_json::Value = serde_json::from_str(&content[0].as_text().unwrap().text).unwrap();
    assert_eq!(std::fs::read_to_string(&sibling_file).unwrap(), "again\n");
    assert!(
        val.get("wrote_to").is_none(),
        "a `..` traversal into a sibling worktree must not claim wrote_to = main root: {val}"
    );

    // Positive control: an unpinned edit targeting an absolute path inside `main` keeps `wrote_to`.
    let inside_file = root.join("inside.txt");
    std::fs::write(&inside_file, "one\n").unwrap();
    let expected_root = ctx.agent.project_root_for(None).await.unwrap();
    let content = crate::tools::edit_file::EditFile
        .call_content(
            serde_json::json!({
                "path": inside_file.display().to_string(),
                "old_string": "one",
                "new_string": "two",
            }),
            &ctx,
        )
        .await
        .unwrap();
    let val: serde_json::Value = serde_json::from_str(&content[0].as_text().unwrap().text).unwrap();
    assert_eq!(std::fs::read_to_string(&inside_file).unwrap(), "two\n");
    assert_eq!(
        val.get("wrote_to").and_then(serde_json::Value::as_str),
        Some(expected_root.display().to_string().as_str()),
        "an unpinned edit inside main must keep wrote_to: {val}"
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

/// `register_library` writes the global library registry, not a file under the project
/// root. Naming a checkout there would describe something that did not happen.
#[tokio::test]
async fn an_exempt_tool_is_not_annotated() {
    let tmp = tempfile::tempdir().unwrap();
    let (_root, ctx) = worktree_repo_ctx(&tmp).await;

    let val = write_echo(&ctx, "register_library", serde_json::json!("ok")).await;

    // The tool's bare `"ok"` stays a bare string. What this test pins is the ANNOTATION: no `wrote_to`.
    assert_eq!(val, serde_json::json!("ok"), "the answer is kept: {val}");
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
// docs/boxes/knowledge/adr/2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and.md § Amendment 2026-09-10.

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
        let mut e = crate::error::RecoverableError::with_hint(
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
        .downcast::<crate::error::RecoverableError>()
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
        err.downcast_ref::<crate::error::RecoverableError>()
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

// ---- anchored-entries: a box entry anchored at a file arrives at the call that names it ----

/// A tool that answers with `{"ok": true}` and fails its first `fail_first` calls.
struct PathTool {
    fail_first: usize,
    calls: std::sync::atomic::AtomicUsize,
}

impl PathTool {
    fn new(fail_first: usize) -> Self {
        Self {
            fail_first,
            calls: std::sync::atomic::AtomicUsize::new(0),
        }
    }
}

#[async_trait::async_trait]
impl Tool for PathTool {
    fn name(&self) -> &str {
        "path_tool"
    }
    fn description(&self) -> &str {
        "test path"
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({})
    }
    async fn call(
        &self,
        _input: serde_json::Value,
        _ctx: &ToolContext,
    ) -> anyhow::Result<serde_json::Value> {
        let n = self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if n < self.fail_first {
            return Err(RecoverableError::new("path_tool: refused").into());
        }
        Ok(serde_json::json!({"ok": true}))
    }
}

const ANCHORED_E2E_HEADER: &str = "<!-- box entries anchored at src/a.rs, once per agent; \
                                   read one: codescout box <box> show <key> --full -->";

/// Writes, under `root`, the file `src/a.rs` and a box `notes` with one live entry per
/// `(key, anchor target)`, each titled `T`.
fn write_anchored_box(root: &std::path::Path, entries: &[(&str, &str)]) {
    let write = |rel: &str, text: &str| {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("src/a.rs", "fn a() {}\n");
    write(
        "docs/boxes/notes/notes/readme.md",
        "---\ntitle: K\nlifetime: ledger\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\n\
         initial_status: open\n---\n",
    );
    let hash = "c".repeat(64);
    for (key, target) in entries {
        write(
            &format!("docs/boxes/notes/notes/{key}.md"),
            &format!(
                "---\nentry_kind: note\ntitle: T\nstatus: open\nstatus_since: 2026-11-05\n\
                 created: 2026-11-05\nanchors:\n  - \"{target} sha256:{hash}\"\n---\n"
            ),
        );
    }
}

/// A project with the file `src/a.rs` and a box `notes` whose entry `e1` (title `T`) anchors
/// `src/a.rs`, and whose entries `buf`, `dir` and `srcdir` anchor `@tool_x`, `src/` and the
/// directory `src`, so that only the path rule of `call_content` keeps those three from arriving.
async fn anchored_project() -> (tempfile::TempDir, std::path::PathBuf, ToolContext) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    write_anchored_box(
        &root,
        &[
            ("e1", "src/a.rs"),
            ("buf", "@tool_x"),
            ("dir", "src/"),
            ("srcdir", "src"),
        ],
    );
    let ctx = rooted_ctx(&root).await;
    (tmp, root, ctx)
}

async fn path_call(tool: &PathTool, ctx: &ToolContext, path: &str) -> anyhow::Result<String> {
    tool.call_content(serde_json::json!({ "path": path }), ctx)
        .await
        .map(|c| joined_text(&c))
}

#[tokio::test]
async fn a_read_of_an_anchored_file_carries_the_entry_line() {
    let (_tmp, _root, ctx) = anchored_project().await;
    let tool = PathTool::new(0);
    let text = path_call(&tool, &ctx, "src/a.rs").await.unwrap();
    assert!(
        text.contains(&format!("{ANCHORED_E2E_HEADER}\n- notes/notes e1: T")),
        "{text}"
    );
    assert!(
        !text.contains("more arrive"),
        "one entry, no `+N more` line: {text}"
    );
    let again = path_call(&tool, &ctx, "src/a.rs").await.unwrap();
    assert!(
        !again.contains("box entries anchored"),
        "once per ledger: {again}"
    );
}

#[tokio::test]
async fn an_absolute_path_under_the_root_is_matched() {
    let (_tmp, root, ctx) = anchored_project().await;
    let abs = root.join("src/a.rs");
    let text = path_call(&PathTool::new(0), &ctx, &abs.to_string_lossy())
        .await
        .unwrap();
    assert!(text.contains("- notes/notes e1: T"), "{text}");
    assert!(
        text.contains(ANCHORED_E2E_HEADER),
        "the header names the relative path: {text}"
    );
}

#[tokio::test]
async fn a_dot_slash_path_is_matched() {
    let (_tmp, _root, ctx) = anchored_project().await;
    let text = path_call(&PathTool::new(0), &ctx, "./src/a.rs")
        .await
        .unwrap();
    assert!(text.contains("- notes/notes e1: T"), "{text}");
    assert!(text.contains(ANCHORED_E2E_HEADER), "{text}");
}

#[tokio::test]
async fn a_buffer_ref_a_directory_or_a_path_outside_the_root_delivers_nothing() {
    let (_tmp, _root, ctx) = anchored_project().await;
    let tool = PathTool::new(0);
    for path in [
        "@tool_x",
        "src/",
        "../a.rs",
        "src/../src/a.rs",
        "/elsewhere/src/a.rs",
    ] {
        let text = path_call(&tool, &ctx, path).await.unwrap();
        assert!(
            !text.contains("box entries anchored"),
            "{path:?} must deliver nothing: {text}"
        );
    }
    // The ledger was not spent by any of them.
    let text = path_call(&tool, &ctx, "src/a.rs").await.unwrap();
    assert!(text.contains("- notes/notes e1: T"), "{text}");
}

/// A directory path passes the path rule but is not a file, so the lookup does not run: the
/// entry `srcdir`, anchored at the directory `src`, does not arrive.
#[tokio::test]
async fn a_directory_path_delivers_nothing() {
    let (_tmp, _root, ctx) = anchored_project().await;
    let text = path_call(&PathTool::new(0), &ctx, "src").await.unwrap();
    assert!(
        !text.contains("box entries anchored"),
        "a directory must deliver nothing: {text}"
    );
    assert!(
        !ctx.guide_hints_emitted
            .lock()
            .contains("anchored:notes/notes/srcdir"),
        "a directory must stamp nothing"
    );
    // The control: a file call stamps its entry under the same spelling, so a key that drifts
    // from `anchored:<box>/<collection>/<key>` reds here instead of passing the check above.
    path_call(&PathTool::new(0), &ctx, "src/a.rs")
        .await
        .unwrap();
    assert!(
        ctx.guide_hints_emitted
            .lock()
            .contains("anchored:notes/notes/e1"),
        "a file call stamps its entry"
    );
}

/// Review focus 1: a call pinned with `workspace=` to another root matches the path, relative
/// to that root, against that root's own boxes, not the default root's.
#[tokio::test]
async fn a_pinned_call_matches_the_boxes_of_the_pinned_root() {
    let (_tmp, _root, mut ctx) = anchored_project().await;
    let pinned_tmp = tempfile::tempdir().unwrap();
    let pinned = pinned_tmp.path().canonicalize().unwrap();
    std::fs::create_dir_all(pinned.join(".codescout")).unwrap();
    write_anchored_box(&pinned, &[("pinned", "src/a.rs")]);
    ctx.workspace_override = Some(pinned.clone());
    let tool = PathTool::new(0);
    let text = path_call(&tool, &ctx, "src/a.rs").await.unwrap();
    assert!(text.contains("- notes/notes pinned: T"), "{text}");
    assert!(
        !text.contains("- notes/notes e1: T"),
        "the default root's box must not answer a pinned call: {text}"
    );
    // A fresh ledger, so the absolute spelling under the pinned root is seen on its own.
    ctx.guide_hints_emitted = std::sync::Arc::new(parking_lot::Mutex::new(
        crate::tools::guide_ledger::GuideLedger::mid_session(),
    ));
    let abs = pinned.join("src/a.rs");
    let text = path_call(&tool, &ctx, &abs.to_string_lossy())
        .await
        .unwrap();
    assert!(
        text.contains("- notes/notes pinned: T"),
        "an absolute path under the pinned root is matched: {text}"
    );
}

/// A call pinned to a workspace member matches the path against the boxes of the repository
/// that holds the member: the member has no `docs/boxes`, and an anchor is repository-relative.
#[tokio::test]
async fn a_pinned_call_to_a_workspace_member_matches_the_boxes_of_the_repository() {
    let (_tmp, _root, mut ctx) = anchored_project().await;
    let repo_tmp = tempfile::tempdir().unwrap();
    let repo = repo_tmp.path().canonicalize().unwrap();
    let member = repo.join("crates/member");
    std::fs::create_dir_all(member.join(".codescout")).unwrap();
    std::fs::create_dir_all(member.join("src")).unwrap();
    std::fs::write(member.join("src/a.rs"), "fn a() {}\n").unwrap();
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    write_anchored_box(&repo, &[("member-entry", "crates/member/src/a.rs")]);
    ctx.workspace_override = Some(member.clone());
    let tool = PathTool::new(0);
    let text = path_call(&tool, &ctx, "src/a.rs").await.unwrap();
    assert!(text.contains("- notes/notes member-entry: T"), "{text}");
    assert!(
        !text.contains("- notes/notes e1: T"),
        "the default root's box must not answer a pinned call: {text}"
    );
}

#[tokio::test]
async fn a_failed_call_delivers_nothing_and_the_next_success_does() {
    let (_tmp, _root, ctx) = anchored_project().await;
    let tool = PathTool::new(1);
    assert!(path_call(&tool, &ctx, "src/a.rs").await.is_err());
    assert!(
        !ctx.guide_hints_emitted
            .lock()
            .contains("anchored:notes/notes/e1"),
        "a failed call must not stamp the entry"
    );
    let text = path_call(&tool, &ctx, "src/a.rs").await.unwrap();
    assert!(text.contains("- notes/notes e1: T"), "{text}");
}

/// A guide ledger keyed to a principal: the path engines stamp that principal's anchored ledger
/// beside it, not the guide ledger, so a stamp is shared with the native-hook path both ways.
#[tokio::test]
async fn a_keyed_principal_stamps_its_anchored_ledger_not_the_guide_ledger() {
    use crate::tools::anchored_ledger::with_anchored_ledger;
    use crate::tools::guide_ledger::GuideLedger;
    const KEY: &str = "anchored:notes/notes/e1";
    let (_tmp, _root, mut ctx) = anchored_project().await;
    let hints = tempfile::tempdir().unwrap();
    let keyed = |principal: &str| {
        std::sync::Arc::new(parking_lot::Mutex::new(GuideLedger::load(
            principal,
            Some(hints.path().to_path_buf()),
        )))
    };
    ctx.guide_hints_emitted = keyed("s1");
    let tool = PathTool::new(0);
    let text = path_call(&tool, &ctx, "src/a.rs").await.unwrap();
    assert!(text.contains("- notes/notes e1: T"), "{text}");
    assert!(
        !ctx.guide_hints_emitted.lock().contains(KEY),
        "a keyed principal's path key must not land in its guide ledger"
    );
    assert!(
        with_anchored_ledger(hints.path(), "s1", |l| l.contains(KEY)),
        "the anchored ledger of s1 holds the stamp"
    );
    let again = path_call(&tool, &ctx, "src/a.rs").await.unwrap();
    assert!(
        !again.contains("box entries anchored"),
        "once per principal: {again}"
    );
    // Native first: a stamp another process wrote for s2 is seen by s2's MCP call.
    with_anchored_ledger(hints.path(), "s2", |l| {
        l.insert(KEY.to_string());
    });
    ctx.guide_hints_emitted = keyed("s2");
    let text = path_call(&tool, &ctx, "src/a.rs").await.unwrap();
    assert!(
        !text.contains("box entries anchored"),
        "the stamp of another process must be seen: {text}"
    );
}

// ---- anchored-entries: a spec anchored at a file arrives at the call that names it ----

const DOCS_E2E_HEADER: &str = "<!-- documents that rest on src/a.rs, once per agent. \
                               If your change alters what one states, amend it in the same commit -->";

/// Writes the spec `docs/superpowers/specs/s.md`, titled `Lifetimes` and in `status`, anchored at
/// `src/a.rs#a`.
fn write_anchored_spec(root: &std::path::Path, status: &str) {
    let path = root.join("docs/superpowers/specs/s.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        path,
        format!(
            "---\nstatus: {status}\ntitle: Lifetimes\nanchors:\n- src/a.rs#a sha256:{}\n---\n# Spec\n",
            "c".repeat(64)
        ),
    )
    .unwrap();
}

#[tokio::test]
async fn a_read_of_a_file_a_spec_is_anchored_at_carries_the_document_line() {
    let (_tmp, root, ctx) = anchored_project().await;
    write_anchored_spec(&root, "draft");
    let tool = PathTool::new(0);
    let text = path_call(&tool, &ctx, "src/a.rs").await.unwrap();
    assert!(
        text.contains(&format!(
            "\n{DOCS_E2E_HEADER}\n- docs/superpowers/specs/s.md: Lifetimes"
        )),
        "{text}"
    );
    let again = path_call(&tool, &ctx, "src/a.rs").await.unwrap();
    assert!(
        !again.contains("documents that rest on"),
        "once per ledger: {again}"
    );
}

/// A shell read of a file through `run_command` delivers what a `read_file` of it delivers: the box
/// entry and the spec anchored at it, once per ledger
/// (docs/superpowers/specs/2026-12-14-shell-source-reads-deliver-anchored-context-design.md).
#[tokio::test]
async fn a_shell_read_of_a_file_carries_its_anchored_context() {
    let (_tmp, root, mut ctx) = anchored_project().await;
    write_anchored_spec(&root, "draft");
    // The default mode: under `strict` the source gate refuses the read before it runs.
    ctx.agent = ctx
        .agent
        .with_guard_mode(crate::util::path_security::GuardMode::Permissive);
    let run = |command: &'static str| {
        let ctx = &ctx;
        async move {
            joined_text(
                &crate::tools::run_command::RunCommand
                    .call_content(serde_json::json!({ "command": command }), ctx)
                    .await
                    .unwrap(),
            )
        }
    };
    // The control: `grep` is not a shell reader of the file, so nothing is delivered.
    let control = run("grep -n fn src/a.rs").await;
    assert!(!control.contains("box entries anchored"), "{control}");
    let text = run("sed -n 1,1p src/a.rs").await;
    assert!(text.contains(ANCHORED_E2E_HEADER), "{text}");
    assert!(
        text.contains(&format!(
            "\n{DOCS_E2E_HEADER}\n- docs/superpowers/specs/s.md: Lifetimes"
        )),
        "{text}"
    );
    let again = run("cat src/a.rs").await;
    assert!(
        !again.contains("box entries anchored") && !again.contains("documents that rest on"),
        "once per ledger: {again}"
    );
}

#[tokio::test]
async fn an_archived_spec_is_not_pushed() {
    let (_tmp, root, ctx) = anchored_project().await;
    write_anchored_spec(&root, "archived");
    let tool = PathTool::new(0);
    let text = path_call(&tool, &ctx, "src/a.rs").await.unwrap();
    assert!(
        text.contains("box entries anchored at src/a.rs"),
        "the control: {text}"
    );
    assert!(!text.contains("documents that rest on"), "{text}");
}

#[tokio::test]
async fn a_box_entry_and_a_spec_at_one_file_give_two_blocks() {
    let (_tmp, root, ctx) = anchored_project().await;
    write_anchored_spec(&root, "draft");
    let tool = PathTool::new(0);
    let text = path_call(&tool, &ctx, "src/a.rs").await.unwrap();
    let boxes = text.find("box entries anchored at src/a.rs").expect(&text);
    let docs = text.find("documents that rest on src/a.rs").expect(&text);
    assert!(boxes < docs, "box entries come first: {text}");
    let again = path_call(&tool, &ctx, "src/a.rs").await.unwrap();
    assert!(
        !again.contains("box entries anchored") && !again.contains("documents that rest on"),
        "{again}"
    );
}

#[tokio::test]
async fn a_call_that_names_the_spec_itself_gets_no_document_line() {
    let (_tmp, root, ctx) = anchored_project().await;
    write_anchored_spec(&root, "draft");
    let tool = PathTool::new(0);
    let text = path_call(&tool, &ctx, "docs/superpowers/specs/s.md")
        .await
        .unwrap();
    assert!(!text.contains("documents that rest on"), "{text}");
}

// ---- anchor-teach: a write of a spec with no anchors carries the writer's line ----

/// A write tool that names its `path`: `mode` 0 succeeds, 1 fails, 2 is held for an ack.
struct DocWriteTool {
    mode: u8,
}

#[async_trait::async_trait]
impl Tool for DocWriteTool {
    fn name(&self) -> &str {
        "doc_write_tool"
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
        match self.mode {
            0 => Ok(serde_json::json!({"ok": true})),
            1 => Err(RecoverableError::new("doc_write_tool: refused").into()),
            _ => Ok(serde_json::json!({"pending_ack": "x"})),
        }
    }
}

fn teach_line(doc: &str) -> String {
    format!("codescout anchors {doc} --anchor path#symbol (or path:line)")
}

/// A project with live specs `s.md` and `t.md` (no anchors), `a.md` (one anchor), `old.md`
/// (archived) and the files `src/a.rs` and `docs/superpowers/notes/n.md`.
async fn teach_project() -> (tempfile::TempDir, ToolContext) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    // A checkout boundary: `boxes_root_of` walks up from the project root until a directory holds
    // `docs/boxes` or `.git`. Without this marker a stray `docs/boxes` in a parent of `TMPDIR`
    // becomes the anchor root, and the spec paths resolve against the wrong directory.
    std::fs::create_dir_all(root.join(".git")).unwrap();
    let write = |rel: &str, text: &str| {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    // The real hash of the target, so the document has no drift: the line stays away because of
    // its anchors, not because `stale-anchors` claimed the corpus first.
    let target = crate::librarian::lifecycle::anchor::parse_target("src/a.rs#a").unwrap();
    let hash = crate::librarian::lifecycle::anchor::hash_text(
        &crate::librarian::lifecycle::anchor::target_text("fn a() {}\n", &target).unwrap(),
    );
    write("src/a.rs", "fn a() {}\n");
    write(
        "docs/superpowers/specs/s.md",
        "---\nstatus: draft\n---\n# S\n",
    );
    write(
        "docs/superpowers/specs/t.md",
        "---\nstatus: draft\n---\n# T\n",
    );
    write(
        "docs/superpowers/specs/a.md",
        &format!("---\nstatus: draft\nanchors:\n- src/a.rs#a sha256:{hash}\n---\n# A\n"),
    );
    write(
        "docs/superpowers/specs/old.md",
        "---\nstatus: archived\n---\n# O\n",
    );
    write(
        "docs/superpowers/notes/n.md",
        "---\nstatus: draft\n---\n# N\n",
    );
    let ctx = rooted_ctx(&root).await;
    (tmp, ctx)
}

async fn teach_call(tool: &dyn Tool, ctx: &ToolContext, path: &str) -> anyhow::Result<String> {
    tool.call_content(serde_json::json!({ "path": path }), ctx)
        .await
        .map(|c| joined_text(&c))
}

#[tokio::test]
async fn a_write_of_an_unanchored_spec_teaches_once() {
    let (_tmp, ctx) = teach_project().await;
    let tool = DocWriteTool { mode: 0 };
    let doc = "docs/superpowers/specs/s.md";
    let text = teach_call(&tool, &ctx, doc).await.unwrap();
    assert!(
        text.contains("this document has no anchors, once per agent."),
        "{text}"
    );
    assert!(text.contains(&teach_line(doc)), "{text}");
    let again = teach_call(&tool, &ctx, doc).await.unwrap();
    assert!(!again.contains("this document has no anchors"), "{again}");
}

#[tokio::test]
async fn each_document_is_taught_once_per_agent() {
    let (_tmp, ctx) = teach_project().await;
    let tool = DocWriteTool { mode: 0 };
    let s = teach_call(&tool, &ctx, "docs/superpowers/specs/s.md")
        .await
        .unwrap();
    let t = teach_call(&tool, &ctx, "docs/superpowers/specs/t.md")
        .await
        .unwrap();
    let s_again = teach_call(&tool, &ctx, "docs/superpowers/specs/s.md")
        .await
        .unwrap();
    assert!(
        s.contains(&teach_line("docs/superpowers/specs/s.md")),
        "{s}"
    );
    assert!(
        t.contains(&teach_line("docs/superpowers/specs/t.md")),
        "{t}"
    );
    assert!(
        !s_again.contains("this document has no anchors"),
        "{s_again}"
    );
}

#[tokio::test]
async fn a_read_of_an_unanchored_spec_teaches_nothing() {
    let (_tmp, ctx) = teach_project().await;
    let doc = "docs/superpowers/specs/s.md";
    let read = teach_call(&PathTool::new(0), &ctx, doc).await.unwrap();
    assert!(!read.contains("this document has no anchors"), "{read}");
    // The control: the same document, written, does teach.
    let wrote = teach_call(&DocWriteTool { mode: 0 }, &ctx, doc)
        .await
        .unwrap();
    assert!(wrote.contains(&teach_line(doc)), "{wrote}");
}

#[tokio::test]
async fn a_failed_write_and_a_held_write_teach_nothing() {
    let (_tmp, ctx) = teach_project().await;
    let doc = "docs/superpowers/specs/s.md";
    let failed = teach_call(&DocWriteTool { mode: 1 }, &ctx, doc).await;
    assert!(failed.is_err(), "the failed call fails");
    let held = teach_call(&DocWriteTool { mode: 2 }, &ctx, doc)
        .await
        .unwrap();
    assert!(!held.contains("this document has no anchors"), "{held}");
    // The control: the first write that went through still teaches.
    let wrote = teach_call(&DocWriteTool { mode: 0 }, &ctx, doc)
        .await
        .unwrap();
    assert!(wrote.contains(&teach_line(doc)), "{wrote}");
}

#[tokio::test]
async fn a_write_of_an_anchored_or_archived_spec_teaches_nothing() {
    let (_tmp, ctx) = teach_project().await;
    let tool = DocWriteTool { mode: 0 };
    for doc in [
        "docs/superpowers/specs/a.md",
        "docs/superpowers/specs/old.md",
    ] {
        let text = teach_call(&tool, &ctx, doc).await.unwrap();
        assert!(
            !text.contains("this document has no anchors"),
            "{doc}: {text}"
        );
    }
    let control = teach_call(&tool, &ctx, "docs/superpowers/specs/s.md")
        .await
        .unwrap();
    assert!(
        control.contains("this document has no anchors"),
        "{control}"
    );
}

#[tokio::test]
async fn a_write_outside_the_two_folders_teaches_nothing() {
    let (_tmp, ctx) = teach_project().await;
    let tool = DocWriteTool { mode: 0 };
    for path in ["src/a.rs", "docs/superpowers/notes/n.md"] {
        let text = teach_call(&tool, &ctx, path).await.unwrap();
        assert!(
            !text.contains("this document has no anchors"),
            "{path}: {text}"
        );
    }
    let control = teach_call(&tool, &ctx, "docs/superpowers/specs/s.md")
        .await
        .unwrap();
    assert!(
        control.contains("this document has no anchors"),
        "{control}"
    );
}

/// A repository with `.git`, the member `crates/member` (file `src/a.rs`) and the spec
/// `docs/superpowers/specs/s.md` at the repository root; the spec anchors `crates/member/src/a.rs`
/// when `anchored`. Returns the repository and a context pinned to the member.
async fn member_project(anchored: bool) -> (tempfile::TempDir, std::path::PathBuf, ToolContext) {
    let repo_tmp = tempfile::tempdir().unwrap();
    let repo = repo_tmp.path().canonicalize().unwrap();
    let member = repo.join("crates/member");
    std::fs::create_dir_all(member.join(".codescout")).unwrap();
    std::fs::create_dir_all(member.join("src")).unwrap();
    std::fs::write(member.join("src/a.rs"), "fn a() {}\n").unwrap();
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    // The repository's boxes: the engine finds the repository by its `docs/boxes`.
    write_anchored_box(&repo, &[]);
    let anchors = if anchored {
        format!(
            "anchors:\n- crates/member/src/a.rs#a sha256:{}\n",
            "c".repeat(64)
        )
    } else {
        String::new()
    };
    let spec = repo.join("docs/superpowers/specs/s.md");
    std::fs::create_dir_all(spec.parent().unwrap()).unwrap();
    std::fs::write(
        spec,
        format!("---\nstatus: draft\ntitle: Lifetimes\n{anchors}---\n# Spec\n"),
    )
    .unwrap();
    let (_tmp, _root, mut ctx) = anchored_project().await;
    ctx.workspace_override = Some(member);
    (repo_tmp, repo, ctx)
}

#[tokio::test]
async fn a_call_pinned_to_a_workspace_member_pushes_the_specs_of_the_repository() {
    let (_repo_tmp, _repo, ctx) = member_project(true).await;
    let text = path_call(&PathTool::new(0), &ctx, "src/a.rs")
        .await
        .unwrap();
    assert!(
        text.contains("documents that rest on crates/member/src/a.rs"),
        "{text}"
    );
    assert!(
        text.contains("- docs/superpowers/specs/s.md: Lifetimes"),
        "{text}"
    );
}

#[tokio::test]
async fn a_write_pinned_to_a_workspace_member_teaches_a_spec_of_the_repository() {
    let (_repo_tmp, repo, ctx) = member_project(false).await;
    let doc = repo.join("docs/superpowers/specs/s.md");
    let text = teach_call(&DocWriteTool { mode: 0 }, &ctx, doc.to_str().unwrap())
        .await
        .unwrap();
    assert!(
        text.contains(&teach_line("docs/superpowers/specs/s.md")),
        "{text}"
    );
}

/// The path rule on its own, so each clause has a test that reds when it goes.
#[test]
fn the_anchored_path_rule_normalises_or_skips() {
    use crate::tools::core::types::anchored_rel_path;
    let root = std::path::Path::new("/r/p");
    assert_eq!(
        anchored_rel_path("src/a.rs", root).as_deref(),
        Some("src/a.rs")
    );
    assert_eq!(
        anchored_rel_path("./src/a.rs", root).as_deref(),
        Some("src/a.rs")
    );
    assert_eq!(
        anchored_rel_path("/r/p/src/a.rs", root).as_deref(),
        Some("src/a.rs")
    );
    assert_eq!(
        anchored_rel_path("src\\a.rs", root).as_deref(),
        Some("src/a.rs")
    );
    for skipped in [
        "@tool_x",
        "@file_abc",
        "src/",
        "../a.rs",
        "src/../a.rs",
        "/r/pq/a.rs",
        "/elsewhere/a.rs",
        "/r/p",
        "",
        ".",
    ] {
        assert_eq!(anchored_rel_path(skipped, root), None, "{skipped:?}");
    }
}

/// One file has one spelling, so the ledger key and the anchor index see one path: an empty or
/// `.` segment (`specs//s.md`, `src/./a.rs`) is dropped, as a leading `./` is.
#[test]
fn anchored_rel_path_collapses_empty_and_dot_segments() {
    use crate::tools::core::types::anchored_rel_path;
    let root = std::path::Path::new("/r/p");
    for (given, want) in [
        (
            "docs/superpowers/specs//s.md",
            "docs/superpowers/specs/s.md",
        ),
        (
            "docs//superpowers///specs/s.md",
            "docs/superpowers/specs/s.md",
        ),
        ("src/./a.rs", "src/a.rs"),
        ("/r/p/src//a.rs", "src/a.rs"),
        ("./src//./a.rs", "src/a.rs"),
    ] {
        assert_eq!(
            anchored_rel_path(given, root).as_deref(),
            Some(want),
            "{given:?}"
        );
    }
}

/// Runs `git` in `dir`, panicking with stdout/stderr on failure.
fn git_ok(dir: &std::path::Path, args: &[&str]) {
    let out = std::process::Command::new("git")
        .current_dir(dir)
        .args(args)
        .env("GIT_AUTHOR_NAME", "test")
        .env("GIT_AUTHOR_EMAIL", "test@example.com")
        .env("GIT_COMMITTER_NAME", "test")
        .env("GIT_COMMITTER_EMAIL", "test@example.com")
        .output()
        .unwrap_or_else(|e| panic!("git {args:?}: {e}"));
    assert!(
        out.status.success(),
        "git {args:?} failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
}

#[tokio::test]
async fn a_call_on_a_real_linked_worktree_path_delivers_anchored_entries() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    let main = base.join("main");
    std::fs::create_dir_all(&main).unwrap();
    git_ok(&main, &["init", "-b", "main"]);
    write_anchored_box(&main, &[("e1", "src/a.rs")]);
    git_ok(&main, &["add", "."]);
    git_ok(&main, &["commit", "-m", "init"]);
    git_ok(
        &main,
        &["worktree", "add", "-b", "wt-feat", ".worktrees/feat"],
    );
    let sibling = base.join("sib-wt");
    git_ok(
        &main,
        &["worktree", "add", "-b", "wt-sib", sibling.to_str().unwrap()],
    );

    let ctx = rooted_ctx(&main).await;
    let tool = PathTool::new(0);

    // Relative linked-worktree path from main checkout.
    let rel_wt = path_call(&tool, &ctx, ".worktrees/feat/src/a.rs")
        .await
        .unwrap();
    assert!(
        rel_wt.contains(&format!("{ANCHORED_E2E_HEADER}\n- notes/notes e1: T")),
        "relative worktree path must deliver main's anchored entry: {rel_wt}"
    );
    // Same principal reading main's copy afterwards gets no duplicate delivery.
    let after_main = path_call(&tool, &ctx, "src/a.rs").await.unwrap();
    assert!(
        !after_main.contains("box entries anchored"),
        "shared ledger must suppress duplicate delivery on main path: {after_main}"
    );

    // Absolute linked-worktree path (under .worktrees/) with a fresh ledger.
    let mut ctx_abs = rooted_ctx(&main).await;
    let abs_wt = main.join(".worktrees/feat/src/a.rs");
    let got_abs = path_call(&tool, &ctx_abs, abs_wt.to_str().unwrap())
        .await
        .unwrap();
    assert!(
        got_abs.contains(&format!("{ANCHORED_E2E_HEADER}\n- notes/notes e1: T")),
        "absolute worktree path must deliver main's anchored entry: {got_abs}"
    );

    // Absolute path in a sibling linked worktree outside the main checkout directory.
    ctx_abs.guide_hints_emitted = std::sync::Arc::new(parking_lot::Mutex::new(
        crate::tools::guide_ledger::GuideLedger::mid_session(),
    ));
    let abs_sib = sibling.join("src/a.rs");
    let got_sib = path_call(&tool, &ctx_abs, abs_sib.to_str().unwrap())
        .await
        .unwrap();
    assert!(
        got_sib.contains(&format!("{ANCHORED_E2E_HEADER}\n- notes/notes e1: T")),
        "sibling linked worktree path must deliver main's anchored entry: {got_sib}"
    );
}

/// A write tool whose `call()` creates `path` with `body` on disk, simulating `create_file`
/// creating a brand-new file inside a linked worktree that does not exist before the call.
struct CreatingWriteTool {
    root: std::path::PathBuf,
    body: String,
}

#[async_trait::async_trait]
impl Tool for CreatingWriteTool {
    fn name(&self) -> &str {
        "creating_write_tool"
    }
    fn description(&self) -> &str {
        "test create_file"
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({})
    }
    fn is_write(&self, _input: &serde_json::Value) -> bool {
        true
    }
    async fn call(
        &self,
        input: serde_json::Value,
        _ctx: &ToolContext,
    ) -> anyhow::Result<serde_json::Value> {
        let p = input["path"].as_str().unwrap();
        let target = if std::path::Path::new(p).is_absolute() {
            std::path::PathBuf::from(p)
        } else {
            self.root.join(p)
        };
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&target, &self.body)?;
        Ok(serde_json::json!({"ok": true}))
    }
}

#[tokio::test]
async fn a_worktree_only_created_file_and_worktree_drifted_spec_deliver_from_main_checkout() {
    use crate::librarian::lifecycle::anchor::{hash_text, parse_target, target_text};

    let tmp = tempfile::tempdir().unwrap();
    let main = tmp.path().canonicalize().unwrap().join("main");
    std::fs::create_dir_all(&main).unwrap();
    git_ok(&main, &["init", "-b", "main"]);
    write_anchored_box(&main, &[("wt-only", "src/only_in_wt.rs")]);
    // Write a clean anchored spec in main.
    let clean_src = "fn f() { 1 }\n";
    let hash = hash_text(&target_text(clean_src, &parse_target("src/a.rs#f").unwrap()).unwrap());
    std::fs::write(main.join("src/a.rs"), clean_src).unwrap();
    let spec_body = format!("---\nstatus: draft\nanchors:\n- src/a.rs#f sha256:{hash}\n---\n# S\n");
    let spec_rel = "docs/superpowers/specs/s.md";
    std::fs::create_dir_all(main.join("docs/superpowers/specs")).unwrap();
    std::fs::write(main.join(spec_rel), &spec_body).unwrap();
    git_ok(&main, &["add", "."]);
    git_ok(&main, &["commit", "-m", "init"]);
    git_ok(
        &main,
        &["worktree", "add", "-b", "wt-feat", ".worktrees/feat"],
    );

    let wt = main.join(".worktrees/feat");
    let ctx = rooted_ctx(&main).await;

    // 1. Newly created spec that exists ONLY in the linked worktree (never in main) teaches anchors.
    let new_spec_rel = "docs/superpowers/specs/only-in-wt.md";
    assert!(!main.join(new_spec_rel).exists());
    assert!(!wt.join(new_spec_rel).exists());
    let spec_creator = CreatingWriteTool {
        root: main.clone(),
        body: "---\nstatus: draft\n---\n# New\n".to_string(),
    };
    let taught = teach_call(
        &spec_creator,
        &ctx,
        &format!(".worktrees/feat/{new_spec_rel}"),
    )
    .await
    .unwrap();
    assert!(
        taught.contains(&teach_line(new_spec_rel)),
        "newly created worktree-only spec must teach anchors: {taught}"
    );

    // 2. Newly created code file anchored in main's box, existing ONLY in the worktree, delivers.
    assert!(!main.join("src/only_in_wt.rs").exists());
    let code_creator = CreatingWriteTool {
        root: main.clone(),
        body: "pub fn only_in_wt() {}\n".to_string(),
    };
    let created = teach_call(&code_creator, &ctx, ".worktrees/feat/src/only_in_wt.rs")
        .await
        .unwrap();
    assert!(
        created.contains("- notes/notes wt-only: T"),
        "newly created worktree-only file must match main's anchored entry: {created}"
    );

    // 3. Spec drifted ONLY in the worktree (clean in main) delivers drift when read via worktree path.
    std::fs::write(wt.join("src/a.rs"), "fn f() { 2 }\n").unwrap();
    let drifted = path_call(
        &PathTool::new(0),
        &ctx,
        &format!(".worktrees/feat/{spec_rel}"),
    )
    .await
    .unwrap();
    assert!(
        drifted.contains(DRIFT_LINE),
        "spec drifted only in linked worktree must deliver drift: {drifted}"
    );
    // Control: main's own copy is still clean.
    let ctx_clean = rooted_ctx(&main).await;
    let in_main = path_call(&PathTool::new(0), &ctx_clean, spec_rel)
        .await
        .unwrap();
    assert!(
        !in_main.contains("anchors changed since written"),
        "main's clean spec must not report drift: {in_main}"
    );
}

#[tokio::test]
async fn a_linked_worktree_with_relative_gitdir_pointer_delivers_anchored_entries() {
    let tmp = tempfile::tempdir().unwrap();
    let main = tmp.path().canonicalize().unwrap().join("main");
    std::fs::create_dir_all(main.join(".git/worktrees/rel")).unwrap();
    write_anchored_box(&main, &[("e1", "src/a.rs")]);
    let wt = main.join(".worktrees/rel");
    std::fs::create_dir_all(wt.join("src")).unwrap();
    std::fs::write(wt.join("src/a.rs"), "fn a() {}\n").unwrap();
    std::fs::write(wt.join(".git"), "gitdir: ../../.git/worktrees/rel\n").unwrap();

    let ctx = rooted_ctx(&main).await;
    let got = path_call(&PathTool::new(0), &ctx, ".worktrees/rel/src/a.rs")
        .await
        .unwrap();
    assert!(
        got.contains(&format!("{ANCHORED_E2E_HEADER}\n- notes/notes e1: T")),
        "relative gitdir worktree pointer must resolve to main: {got}"
    );
}

#[tokio::test]
async fn foreign_worktrees_submodules_nested_repos_and_dotdot_paths_do_not_falsely_match() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    let main = base.join("main");
    std::fs::create_dir_all(main.join(".git/worktrees/feat")).unwrap();
    write_anchored_box(&main, &[("e1", "src/a.rs")]);

    // Real linked worktree of `main` (for dotdot / dir / missing negative tests).
    let wt = main.join(".worktrees/feat");
    std::fs::create_dir_all(wt.join("src")).unwrap();
    std::fs::write(wt.join("src/a.rs"), "fn a() {}\n").unwrap();
    std::fs::write(
        wt.join(".git"),
        format!("gitdir: {}\n", main.join(".git/worktrees/feat").display()),
    )
    .unwrap();

    // Another repository and two linked worktrees pointing to it (one outside, one nested inside main).
    let other = base.join("other");
    std::fs::create_dir_all(other.join(".git/worktrees/ext")).unwrap();
    std::fs::create_dir_all(other.join(".git/worktrees/nested")).unwrap();
    let foreign_ext = base.join("foreign-wt");
    std::fs::create_dir_all(foreign_ext.join("src")).unwrap();
    std::fs::write(foreign_ext.join("src/a.rs"), "fn a() {}\n").unwrap();
    std::fs::write(
        foreign_ext.join(".git"),
        format!("gitdir: {}\n", other.join(".git/worktrees/ext").display()),
    )
    .unwrap();
    let foreign_nested = main.join("scratch/foreign-wt");
    std::fs::create_dir_all(foreign_nested.join("src")).unwrap();
    std::fs::write(foreign_nested.join("src/a.rs"), "fn a() {}\n").unwrap();
    std::fs::write(
        foreign_nested.join(".git"),
        format!(
            "gitdir: {}\n",
            other.join(".git/worktrees/nested").display()
        ),
    )
    .unwrap();

    // Submodule inside `main` and a linked worktree of that submodule.
    let sub = main.join("sub");
    std::fs::create_dir_all(sub.join("src")).unwrap();
    std::fs::write(sub.join("src/a.rs"), "fn a() {}\n").unwrap();
    std::fs::write(sub.join(".git"), "gitdir: ../.git/modules/sub\n").unwrap();
    let sub_wt = main.join(".worktrees/sub-wt");
    std::fs::create_dir_all(sub_wt.join("src")).unwrap();
    std::fs::write(sub_wt.join("src/a.rs"), "fn a() {}\n").unwrap();
    std::fs::write(
        sub_wt.join(".git"),
        format!(
            "gitdir: {}\n",
            main.join(".git/modules/sub/worktrees/sub-wt").display()
        ),
    )
    .unwrap();

    // Independent nested git repo inside `main`.
    let nested_repo = main.join("vendor/other");
    std::fs::create_dir_all(nested_repo.join(".git")).unwrap();
    std::fs::create_dir_all(nested_repo.join("src")).unwrap();
    std::fs::write(nested_repo.join("src/a.rs"), "fn a() {}\n").unwrap();

    let ctx = rooted_ctx(&main).await;
    let tool = PathTool::new(0);
    for bad in [
        foreign_ext.join("src/a.rs").to_string_lossy().into_owned(),
        "scratch/foreign-wt/src/a.rs".to_string(),
        "sub/src/a.rs".to_string(),
        ".worktrees/sub-wt/src/a.rs".to_string(),
        "vendor/other/src/a.rs".to_string(),
        ".worktrees/feat/src/../src/a.rs".to_string(),
        "src/../.worktrees/feat/src/a.rs".to_string(),
        ".worktrees/feat/src".to_string(),
        ".worktrees/feat/src/".to_string(),
        ".worktrees/feat/src/missing.rs".to_string(),
    ] {
        let out = path_call(&tool, &ctx, &bad).await.unwrap();
        assert!(
            !out.contains("box entries anchored"),
            "{bad:?} must NOT deliver main's src/a.rs entry: {out}"
        );
    }
    // Control: none of the rejected paths spent the ledger, so the real worktree file still delivers.
    let ok = path_call(&tool, &ctx, ".worktrees/feat/src/a.rs")
        .await
        .unwrap();
    assert!(
        ok.contains("- notes/notes e1: T"),
        "control worktree path must still deliver: {ok}"
    );
}

#[tokio::test]
async fn monorepo_member_and_subproject_boxes_resolve_linked_worktrees() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().canonicalize().unwrap();

    // 1. Workspace member in main checkout (boxes at repo root).
    let repo = base.join("repo");
    std::fs::create_dir_all(repo.join(".git/worktrees/feat")).unwrap();
    let member = repo.join("crates/member");
    std::fs::create_dir_all(member.join(".codescout")).unwrap();
    std::fs::create_dir_all(member.join("src")).unwrap();
    std::fs::write(member.join("src/a.rs"), "fn a() {}\n").unwrap();
    write_anchored_box(&repo, &[("member-entry", "crates/member/src/a.rs")]);
    let repo_wt = repo.join(".worktrees/feat");
    std::fs::create_dir_all(repo_wt.join("crates/member/src")).unwrap();
    std::fs::write(repo_wt.join("crates/member/src/a.rs"), "fn a() {}\n").unwrap();
    std::fs::write(
        repo_wt.join(".git"),
        format!("gitdir: {}\n", repo.join(".git/worktrees/feat").display()),
    )
    .unwrap();

    let mut ctx = rooted_ctx(&repo).await;
    ctx.workspace_override = Some(member.clone());
    let member_wt_file = repo_wt.join("crates/member/src/a.rs");
    let got = path_call(&PathTool::new(0), &ctx, member_wt_file.to_str().unwrap())
        .await
        .unwrap();
    assert!(
        got.contains("- notes/notes member-entry: T"),
        "workspace member call must match worktree file against repo boxes: {got}"
    );

    // 2. Monorepo where `docs/boxes` lives in subproject `app/` (not at `.git` root).
    let mono = base.join("mono");
    std::fs::create_dir_all(mono.join(".git/worktrees/feat")).unwrap();
    let app = mono.join("app");
    write_anchored_box(&app, &[("app-entry", "src/a.rs")]);
    let mono_wt = mono.join(".worktrees/feat");
    std::fs::create_dir_all(mono_wt.join("app/src")).unwrap();
    std::fs::write(mono_wt.join("app/src/a.rs"), "fn a() {}\n").unwrap();
    std::fs::create_dir_all(mono_wt.join("other/src")).unwrap();
    std::fs::write(mono_wt.join("other/src/a.rs"), "fn a() {}\n").unwrap();
    std::fs::write(
        mono_wt.join(".git"),
        format!("gitdir: {}\n", mono.join(".git/worktrees/feat").display()),
    )
    .unwrap();

    let app_ctx = rooted_ctx(&app).await;
    let tool = PathTool::new(0);
    // Sibling subproject in the worktree must NOT match `app`'s boxes.
    let other_out = path_call(
        &tool,
        &app_ctx,
        mono_wt.join("other/src/a.rs").to_str().unwrap(),
    )
    .await
    .unwrap();
    assert!(
        !other_out.contains("box entries anchored"),
        "sibling subproject in worktree must not match app boxes: {other_out}"
    );
    // Matching subproject in the worktree MUST deliver `app`'s box entry.
    let app_out = path_call(
        &tool,
        &app_ctx,
        mono_wt.join("app/src/a.rs").to_str().unwrap(),
    )
    .await
    .unwrap();
    assert!(
        app_out.contains("- notes/notes app-entry: T"),
        "matching subproject in worktree must deliver app's box entry: {app_out}"
    );
}

#[tokio::test]
async fn a_call_pinned_to_a_linked_worktree_reads_its_own_boxes_and_isolates_sibling_worktrees() {
    let tmp = tempfile::tempdir().unwrap();
    let main = tmp.path().canonicalize().unwrap().join("main");
    std::fs::create_dir_all(main.join(".git/worktrees/wt1")).unwrap();
    std::fs::create_dir_all(main.join(".git/worktrees/wt2")).unwrap();
    write_anchored_box(&main, &[("main-entry", "src/a.rs")]);

    let wt1 = main.join(".worktrees/wt1");
    std::fs::create_dir_all(wt1.join(".codescout")).unwrap();
    write_anchored_box(&wt1, &[("wt1-entry", "src/a.rs")]);
    std::fs::write(
        wt1.join(".git"),
        format!("gitdir: {}\n", main.join(".git/worktrees/wt1").display()),
    )
    .unwrap();

    let wt2 = main.join(".worktrees/wt2");
    std::fs::create_dir_all(wt2.join("src")).unwrap();
    std::fs::write(wt2.join("src/a.rs"), "fn a() {}\n").unwrap();
    std::fs::write(
        wt2.join(".git"),
        format!("gitdir: {}\n", main.join(".git/worktrees/wt2").display()),
    )
    .unwrap();

    let mut ctx = rooted_ctx(&main).await;
    ctx.workspace_override = Some(wt1.clone());
    let tool = PathTool::new(0);

    // Sibling worktree wt2 must NOT match wt1's pinned boxes.
    let other_wt = path_call(&tool, &ctx, wt2.join("src/a.rs").to_str().unwrap())
        .await
        .unwrap();
    assert!(
        !other_wt.contains("box entries anchored"),
        "a call pinned to wt1 must not deliver for wt2: {other_wt}"
    );

    // Relative path in wt1 delivers wt1's own box entry, not main's.
    let rel = path_call(&tool, &ctx, "src/a.rs").await.unwrap();
    assert!(rel.contains("- notes/notes wt1-entry: T"), "{rel}");
    assert!(!rel.contains("main-entry"), "{rel}");

    // Fresh ledger: absolute path in wt1 delivers wt1's own box entry.
    ctx.guide_hints_emitted = std::sync::Arc::new(parking_lot::Mutex::new(
        crate::tools::guide_ledger::GuideLedger::mid_session(),
    ));
    let abs = path_call(&tool, &ctx, wt1.join("src/a.rs").to_str().unwrap())
        .await
        .unwrap();
    assert!(abs.contains("- notes/notes wt1-entry: T"), "{abs}");
    assert!(!abs.contains("main-entry"), "{abs}");
}

#[test]
fn resolve_anchored_path_handles_dot_segments_double_slashes_and_symlinks() {
    use crate::tools::core::types::resolve_anchored_path;

    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    let main = base.join("main");
    std::fs::create_dir_all(main.join(".git/worktrees/feat")).unwrap();
    let wt = main.join(".worktrees/feat");
    std::fs::create_dir_all(wt.join("src")).unwrap();
    std::fs::write(wt.join("src/a.rs"), "fn a() {}\n").unwrap();
    std::fs::write(
        wt.join(".git"),
        format!("gitdir: {}\n", main.join(".git/worktrees/feat").display()),
    )
    .unwrap();

    for given in [
        ".worktrees/feat/src/a.rs",
        "./.worktrees/feat/src/a.rs",
        ".worktrees//feat/src//./a.rs",
    ] {
        let got = resolve_anchored_path(given, &main, &main);
        assert_eq!(got, Some((wt.clone(), "src/a.rs".to_string())), "{given:?}");
    }

    #[cfg(unix)]
    {
        let link = base.join("main-link");
        std::os::unix::fs::symlink(&main, &link).unwrap();
        let got_via_link = resolve_anchored_path(".worktrees/feat/src/a.rs", &link, &link);
        assert_eq!(
            got_via_link,
            Some((link.join(".worktrees/feat"), "src/a.rs".to_string())),
            "symlinked checkout root must still resolve worktree"
        );
        let got_real_from_link =
            resolve_anchored_path(wt.join("src/a.rs").to_str().unwrap(), &link, &link);
        assert_eq!(
            got_real_from_link,
            Some((wt.clone(), "src/a.rs".to_string())),
            "canonical absolute worktree path from symlinked root must resolve"
        );
    }
}

// ---- stale-anchors: a call that names a drifted spec or plan ----

const DRIFT_SPEC: &str = "docs/superpowers/specs/s.md";
const DRIFT_LINE: &str = "1 of 1 anchors changed since written: src/a.rs#f changed";

/// A project whose spec `docs/superpowers/specs/s.md` is anchored at `src/a.rs#f`, committed
/// to disk as written. With `drifted`, f's body is then rewritten. With `box_entry`, a box entry
/// is anchored at `src/a.rs` too.
async fn drift_project(
    drifted: bool,
    box_entry: bool,
) -> (tempfile::TempDir, std::path::PathBuf, ToolContext) {
    use crate::librarian::lifecycle::anchor::{hash_text, parse_target, target_text};
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let entries: &[(&str, &str)] = if box_entry {
        &[("e1", "src/a.rs")]
    } else {
        &[]
    };
    write_anchored_box(&root, entries);
    let written = "fn f() { 1 }\n";
    let hash = hash_text(&target_text(written, &parse_target("src/a.rs#f").unwrap()).unwrap());
    let spec = root.join(DRIFT_SPEC);
    std::fs::create_dir_all(spec.parent().unwrap()).unwrap();
    std::fs::write(
        &spec,
        format!("---\nstatus: draft\nanchors:\n- src/a.rs#f sha256:{hash}\n---\n# Spec\n"),
    )
    .unwrap();
    let on_disk = if drifted { "fn f() { 2 }\n" } else { written };
    std::fs::write(root.join("src/a.rs"), on_disk).unwrap();
    let ctx = rooted_ctx(&root).await;
    (tmp, root, ctx)
}

#[tokio::test]
async fn a_read_of_a_drifted_spec_carries_the_stale_anchors_line() {
    let (_tmp, _root, ctx) = drift_project(true, false).await;
    let text = path_call(&PathTool::new(0), &ctx, DRIFT_SPEC)
        .await
        .unwrap();
    assert!(text.contains(DRIFT_LINE), "{text}");
    assert!(text.contains("--reaffirm"), "{text}");
}

/// Any call that names the document carries the line, an edit of it included: the tool does not
/// matter, the `path` it names does.
#[tokio::test]
async fn an_edit_of_a_drifted_spec_carries_the_line_too() {
    let (_tmp, _root, ctx) = drift_project(true, false).await;
    let out = PathTool::new(0)
        .call_content(
            serde_json::json!({"path": DRIFT_SPEC, "old_string": "# Spec", "new_string": "# Spec!"}),
            &ctx,
        )
        .await
        .map(|c| joined_text(&c))
        .unwrap();
    assert!(out.contains(DRIFT_LINE), "{out}");
}

#[tokio::test]
async fn the_second_read_by_the_same_agent_has_no_line() {
    let (_tmp, _root, ctx) = drift_project(true, false).await;
    let tool = PathTool::new(0);
    let first = path_call(&tool, &ctx, DRIFT_SPEC).await.unwrap();
    assert!(first.contains(DRIFT_LINE), "{first}");
    let second = path_call(&tool, &ctx, DRIFT_SPEC).await.unwrap();
    assert!(
        !second.contains("anchors changed since written"),
        "{second}"
    );
}

#[tokio::test]
async fn a_read_of_a_fresh_spec_has_no_line() {
    let (_tmp, _root, ctx) = drift_project(false, false).await;
    let text = path_call(&PathTool::new(0), &ctx, DRIFT_SPEC)
        .await
        .unwrap();
    assert!(!text.contains("anchors changed since written"), "{text}");
}

#[tokio::test]
async fn a_read_of_a_drifted_spec_that_a_box_entry_anchors_carries_both_blocks() {
    let (_tmp, root, ctx) = drift_project(true, false).await;
    write_anchored_box(&root, &[("e1", DRIFT_SPEC)]);
    // The box helper rewrites `src/a.rs`; put the drifted body back, so f is changed, not gone.
    std::fs::write(root.join("src/a.rs"), "fn f() { 2 }\n").unwrap();
    let text = path_call(&PathTool::new(0), &ctx, DRIFT_SPEC)
        .await
        .unwrap();
    let box_at = text.find(&format!("box entries anchored at {DRIFT_SPEC}"));
    let stale_at = text.find(DRIFT_LINE);
    assert!(box_at.is_some(), "the entry block: {text}");
    assert!(stale_at.is_some(), "the stale-anchors block: {text}");
    assert!(
        box_at < stale_at,
        "the entry block comes first (registry order): {text}"
    );
}

#[tokio::test]
async fn a_read_of_the_code_file_still_gets_the_box_line_and_no_stale_line() {
    let (_tmp, _root, ctx) = drift_project(true, true).await;
    let text = path_call(&PathTool::new(0), &ctx, "src/a.rs")
        .await
        .unwrap();
    assert!(text.contains(ANCHORED_E2E_HEADER), "{text}");
    assert!(!text.contains("anchors changed since written"), "{text}");
}

#[test]
fn the_concept_block_sits_right_after_the_primary_block_and_leaves_it_untouched() {
    use rmcp::model::Content;
    let text = |c: &Content| {
        serde_json::to_value(c).unwrap()["text"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let primary = || Content::text("PRIMARY {\"a\": 1}");
    let notice = || Content::text("NOTICE");
    let engine = || vec![Content::text("ENGINE-1"), Content::text("ENGINE-2")];

    let with = assemble_blocks(primary(), Some("CONCEPT".into()), Some(notice()), engine());
    assert_eq!(
        with.iter().map(text).collect::<Vec<_>>(),
        [
            "PRIMARY {\"a\": 1}",
            "CONCEPT",
            "NOTICE",
            "ENGINE-1",
            "ENGINE-2"
        ]
    );

    // No attachment: exactly the blocks there were before, primary byte-identical.
    let without = assemble_blocks(primary(), None, Some(notice()), engine());
    assert_eq!(
        without.iter().map(text).collect::<Vec<_>>(),
        ["PRIMARY {\"a\": 1}", "NOTICE", "ENGINE-1", "ENGINE-2"]
    );
}

// ---- A top-level key the tool does not have: the call runs, and the response says it was not applied ----
//
// docs/boxes/quality/bugs/2026-12-13-an-mcp-tool-call-with-an-argument-the-tool-does-not-have.md
// docs/boxes/knowledge/adr/2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and.md

/// Declares `path`, takes the alias `file_path`, reads the undeclared `legacy`, and echoes the
/// keys `call()` received. One fixture for every render path, so the path is the only variable.
struct KeyEcho {
    schema: serde_json::Value,
    form: OutputForm,
    fail: bool,
}

impl KeyEcho {
    fn new(form: OutputForm) -> Self {
        Self {
            schema: serde_json::json!({
                "type": "object",
                "properties": { "path": { "type": "string", "description": "p" } }
            }),
            form,
            fail: false,
        }
    }
}

#[async_trait::async_trait]
impl Tool for KeyEcho {
    fn name(&self) -> &str {
        "key_echo"
    }
    fn description(&self) -> &str {
        "d"
    }
    fn input_schema(&self) -> serde_json::Value {
        self.schema.clone()
    }
    fn param_aliases(&self) -> crate::tools::param_alias::AliasMap {
        &[("file_path", "path")]
    }
    fn accepted_undeclared_params(&self) -> &'static [&'static str] {
        &["legacy"]
    }
    fn output_form(&self) -> OutputForm {
        self.form
    }
    // Renders ONLY `seen`, like a real tool that selects the fields it knows about, so the
    // compact-text test cannot pass on a note the framework never re-attached.
    fn format_compact(&self, result: &serde_json::Value) -> Option<String> {
        Some(format!("seen={}", result["seen"]))
    }
    async fn call(
        &self,
        input: serde_json::Value,
        _ctx: &ToolContext,
    ) -> anyhow::Result<serde_json::Value> {
        if self.fail {
            return Err(RecoverableError::with_hint("boom", "h").into());
        }
        let seen: Vec<String> = input.as_object().unwrap().keys().cloned().collect();
        Ok(serde_json::json!({ "seen": seen.join(","), "path": input["path"] }))
    }
}

const BOGUS_NOTICE: &str = "'bogus_key' is not a parameter of key_echo — not applied.";

#[tokio::test]
async fn an_unknown_key_is_named_on_the_json_path_and_the_call_still_runs() {
    let ctx = bare_ctx().await;
    let out = KeyEcho::new(OutputForm::Json)
        .call_content(
            serde_json::json!({ "path": "src/x.rs", "bogus_key": 1 }),
            &ctx,
        )
        .await
        .unwrap();
    let t = text_of(&out);
    let v: serde_json::Value = serde_json::from_str(&t)
        .unwrap_or_else(|e| panic!("json path must be valid JSON: {e}: {t}"));
    let c = &v["corrections"]["param_aliases"];
    assert_eq!(c["ignored"], serde_json::json!(["bogus_key"]), "{t}");
    assert_eq!(c["hint"], BOGUS_NOTICE, "{t}");
    assert_eq!(
        c["params"],
        serde_json::json!([]),
        "no alias was used, so `params` is empty: {t}"
    );
    assert_eq!(v["path"], "src/x.rs", "the call must still run: {t}");
}

#[tokio::test]
async fn an_unknown_key_is_named_on_the_compact_text_path() {
    // The compact renderer selects its own fields, so the note has to be re-attached as a
    // prefix: the 2026-09-02 `workspace_notice` bug, one more time.
    let ctx = bare_ctx().await;
    let out = KeyEcho::new(OutputForm::Text)
        .call_content(
            serde_json::json!({ "path": "src/x.rs", "bogus_key": 1 }),
            &ctx,
        )
        .await
        .unwrap();
    let t = text_of(&out);
    assert!(
        t.starts_with(&format!("⚠ {BOGUS_NOTICE}\n\n")),
        "the note must come before the result: {t}"
    );
    assert!(t.contains("seen="), "the compact render must remain: {t}");
    assert!(
        !t.contains('{'),
        "the text path carries the string, not the object: {t}"
    );
}

#[tokio::test]
async fn several_unknown_keys_are_named_in_sorted_order() {
    let ctx = bare_ctx().await;
    let out = KeyEcho::new(OutputForm::Json)
        .call_content(
            serde_json::json!({ "path": "x", "zeta": 1, "alpha": 2 }),
            &ctx,
        )
        .await
        .unwrap();
    let t = text_of(&out);
    let v: serde_json::Value = serde_json::from_str(&t).unwrap();
    assert_eq!(
        v["corrections"]["param_aliases"]["ignored"],
        serde_json::json!(["alpha", "zeta"]),
        "{t}"
    );
}

#[tokio::test]
async fn a_declared_key_the_pin_and_an_accepted_key_say_nothing() {
    let ctx = bare_ctx().await;
    let out = KeyEcho::new(OutputForm::Json)
        .call_content(
            // `workspace` is injected into the advertised schema after `input_schema()`
            // returns, and `legacy` is read without being declared.
            serde_json::json!({ "path": "x", "workspace": "/w", "legacy": true }),
            &ctx,
        )
        .await
        .unwrap();
    let t = text_of(&out);
    let v: serde_json::Value = serde_json::from_str(&t).unwrap();
    assert!(
        v.get("corrections").is_none(),
        "a key the tool reads must not be reported as not applied: {t}"
    );
}

#[tokio::test]
async fn a_schema_that_lists_no_properties_says_nothing() {
    // Nothing to compare with: every key would read as unknown.
    let ctx = bare_ctx().await;
    let mut tool = KeyEcho::new(OutputForm::Json);
    tool.schema = serde_json::json!({ "type": "object" });
    let out = tool
        .call_content(serde_json::json!({ "anything": 1 }), &ctx)
        .await
        .unwrap();
    let t = text_of(&out);
    let v: serde_json::Value = serde_json::from_str(&t).unwrap();
    assert!(v.get("corrections").is_none(), "{t}");
}

#[tokio::test]
async fn an_alias_and_an_unknown_key_share_one_hint() {
    let ctx = bare_ctx().await;
    let out = KeyEcho::new(OutputForm::Json)
        .call_content(
            serde_json::json!({ "file_path": "src/x.rs", "bogus_key": 1 }),
            &ctx,
        )
        .await
        .unwrap();
    let t = text_of(&out);
    let v: serde_json::Value = serde_json::from_str(&t).unwrap();
    let c = &v["corrections"]["param_aliases"];
    assert_eq!(c["params"][0]["received"], "file_path", "{t}");
    assert_eq!(c["ignored"], serde_json::json!(["bogus_key"]), "{t}");
    let hint = c["hint"].as_str().unwrap_or_default();
    assert!(
        hint.contains("corrected to 'path'") && hint.contains(BOGUS_NOTICE),
        "one hint carries both: {t}"
    );
}

#[tokio::test]
async fn an_unknown_key_is_named_on_a_failed_call_too() {
    // The calls a caller reads hardest are the ones that fail.
    let ctx = bare_ctx().await;
    let mut tool = KeyEcho::new(OutputForm::Json);
    tool.fail = true;
    let err = tool
        .call_content(
            serde_json::json!({ "path": "src/x.rs", "bogus_key": 1 }),
            &ctx,
        )
        .await
        .unwrap_err();
    let rec = err
        .downcast_ref::<RecoverableError>()
        .expect("a RecoverableError stays one");
    assert_eq!(
        rec.extra["corrections"]["param_aliases"]["ignored"],
        serde_json::json!(["bogus_key"])
    );
}

// ---- Which `output_id` counts as an overflow for the guide ----

/// Returns a small envelope that carries only the given handle.
struct HandleTool(&'static str);

#[async_trait::async_trait]
impl Tool for HandleTool {
    fn name(&self) -> &str {
        "run_command"
    }
    fn description(&self) -> &str {
        "d"
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({ "type": "object" })
    }
    fn relevant_guide_topic(&self, _result: &serde_json::Value) -> Option<&str> {
        Some("progressive-disclosure")
    }
    async fn call(
        &self,
        _input: serde_json::Value,
        _ctx: &ToolContext,
    ) -> anyhow::Result<serde_json::Value> {
        Ok(serde_json::json!({ "output_id": self.0 }))
    }
}

const OVERFLOW_GUIDE_MARKER: &str = "auto-injected get_guide('progressive-disclosure')";

#[tokio::test]
async fn a_small_envelope_with_a_buffer_handle_ships_the_overflow_guide() {
    for handle in ["@cmd_00000001", "@tool_00000001", "@file_00000001"] {
        let ctx = bare_ctx().await;
        let out = HandleTool(handle)
            .call_content(serde_json::json!({}), &ctx)
            .await
            .unwrap();
        let t = text_of(&out);
        assert!(t.contains(OVERFLOW_GUIDE_MARKER), "{handle}: {t}");
    }
}

/// A background start returns its job handle in `output_id`, but nothing overflowed. The guide
/// must wait for the first real overflow, and the start must not use up its one delivery.
#[cfg(unix)]
#[tokio::test]
async fn a_background_start_ships_no_overflow_guide_and_the_next_overflow_does() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let mut ctx = bare_ctx().await;
    ctx.agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
        .await
        .unwrap();
    let tool = crate::tools::run_command::RunCommand;

    let started = tool
        .call_content(
            serde_json::json!({ "command": "true", "run_in_background": true }),
            &ctx,
        )
        .await
        .unwrap();
    let t = text_of(&started);
    assert!(
        t.contains("@bg_"),
        "the start must return its job handle: {t}"
    );
    assert!(!t.contains(OVERFLOW_GUIDE_MARKER), "{t}");

    let big = tool
        .call_content(
            serde_json::json!({ "command": "yes filler | head -2000" }),
            &ctx,
        )
        .await
        .unwrap();
    let t = text_of(&big);
    assert!(t.contains("@cmd_"), "the second call must overflow: {t}");
    for section in ["Output budgets", "Reading a buffer"] {
        assert!(
            t.contains(&format!("{OVERFLOW_GUIDE_MARKER} § {section}")),
            "the first real overflow must ship {section:?}: {t}"
        );
    }
}
