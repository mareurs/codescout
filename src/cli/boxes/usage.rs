//! The usage row of a `codescout box` run: the `input` of the `call:box` row ([`usage_input`]), the
//! result it carries and the write of the row ([`record_box_run`]). The command line is read once
//! as a [`Call`] in the parent module; the row only reports what that reading decided.

use serde_json::json;

use super::{
    asks_for_help, at, core, entry_facts, is_help_word, read, scratch, BoxArgs, Call, Evaluated,
};

/// The `input` of the `call:box` row of a run of `args`: `{"key", "verb", "args"}`, or `None` for a
/// call that has no row here. A core verb is recorded under its name with the key of the box
/// (`null` for a verb of the root box); the view of a box or of the root is `"open"`.
///
/// A help request is one row whichever way it is typed, and the row says `help` exactly when the
/// call prints help ([`asks_for_help`], the decision [`super::run_a_verb`] makes): the verb is `help`, the
/// key is the box's (`null` for `codescout box help …`), and the arguments are the verb the help is
/// of and what followed it, without the help flag. So `box <key> help show`, `box <key> show
/// --help`, `box <key> show -h` and `box help show` carry `["show"]` (the last with a `null` key).
/// A `--json` belongs to the call, not to the verb, and is never recorded, wherever it stands
/// ([`read::without_json`], the reading [`super::wants_json`] makes).
///
/// A script verb is recorded under its own name with its arguments as the box received them: a
/// `--json`, `--help` or `-h` among them is the script's own and stays. The reason of such a run is
/// the one [`super::run_a_verb`] hands back, not a part of the input.
///
/// `at` has no row here: it writes its own `native:<Tool>` row ([`at`]), one per hooked call.
pub(super) fn usage_input(args: &BoxArgs) -> Option<serde_json::Value> {
    if at::is_at(args) {
        return None;
    }
    let rest = || -> Vec<String> {
        read::without_json(&args.args, false)
            .0
            .into_iter()
            .filter(|a| !is_help_word(a))
            .collect()
    };
    // The help of a command of the binary is `help` of that command, however it is typed; a run of
    // it is the verb with what follows the key, in the arms below.
    let (key, verb, rest): (Option<&str>, &str, Vec<String>) =
        if let Some(command) = Call::of(args).help_of {
            (None, "help", vec![command.to_string()])
        } else {
            match (args.key.as_deref(), args.verb.as_deref()) {
                (None, None) if args.help => (None, "help", rest()),
                (None, None) => (None, "open", rest()),
                // `flush` is the binary's own command: no box key, and its words are its own.
                (Some("flush"), verb) => (
                    None,
                    "flush",
                    verb.map(str::to_string).into_iter().chain(rest()).collect(),
                ),
                // `codescout box help show`: the verb the help is asked for is the first argument.
                (Some("help"), verb) => (
                    None,
                    "help",
                    verb.map(str::to_string).into_iter().chain(rest()).collect(),
                ),
                // `migrate` is the binary's own command too, with no box key.
                (Some("migrate"), verb) => (
                    None,
                    "migrate",
                    verb.map(str::to_string).into_iter().chain(rest()).collect(),
                ),
                // `mv` is the binary's own command too, with no box key.
                (Some("mv"), verb) => (
                    None,
                    "mv",
                    verb.map(str::to_string).into_iter().chain(rest()).collect(),
                ),
                // `relayout` is the binary's own command too, with no box key.
                (Some("relayout"), verb) => (
                    None,
                    "relayout",
                    verb.map(str::to_string).into_iter().chain(rest()).collect(),
                ),
                // `merge-entry` is the binary's own command too, with no box key. A call typed with
                // that key is answered before this ([`super::merge_driver`]) and leaves no row.
                (Some("merge-entry"), verb) => (
                    None,
                    "merge-entry",
                    verb.map(str::to_string).into_iter().chain(rest()).collect(),
                ),
                // A root view is the verb with no box: its help is `help` of the verb, and a run is
                // the verb with what follows the key.
                (Some(view @ ("decisions" | "timeline" | "graph")), verb) => (
                    None,
                    view,
                    verb.map(str::to_string).into_iter().chain(rest()).collect(),
                ),
                // `changes` is the binary's own command too, with no box key.
                (Some("changes"), verb) => (
                    None,
                    "changes",
                    verb.map(str::to_string).into_iter().chain(rest()).collect(),
                ),
                // `target` is the binary's own command too, with no box key.
                (Some("target"), verb) => (
                    None,
                    "target",
                    verb.map(str::to_string).into_iter().chain(rest()).collect(),
                ),
                (Some("new"), verb) => (
                    None,
                    "new",
                    verb.map(str::to_string).into_iter().chain(rest()).collect(),
                ),
                (Some(key), None) if args.help => (Some(key), "help", rest()),
                (Some(key), None) => (Some(key), "open", rest()),
                (Some(key), Some(verb)) if asks_for_help(args) => (
                    Some(key),
                    "help",
                    std::iter::once(verb.to_string()).chain(rest()).collect(),
                ),
                (Some(key), Some(verb)) if core::is_core(verb) => (Some(key), verb, rest()),
                (Some(key), Some(verb)) => (Some(key), verb, args.args.clone()),
                // A verb of the root box (`as_root_verb` in `moved`): the key is empty, as it is for a
                // core verb of the root, and the verb's own arguments are as the box received them.
                (None, Some(verb)) if asks_for_help(args) => (
                    None,
                    "help",
                    std::iter::once(verb.to_string()).chain(rest()).collect(),
                ),
                (None, Some(verb)) => (None, verb, args.args.clone()),
            }
        };
    // The key-less form acts on the root ledger, and its row says it was typed without a key.
    let key = if args.root_form { None } else { key };
    let mut input = json!({
        "key": key,
        "verb": verb,
        "args": crate::usage::door::capped_args(&rest),
    });
    // Every call on the session scratch box carries one tag, so a query for `scratchpad` finds them.
    if scratch::is_scratch(args) {
        input["tag"] = json!(scratch::USAGE_TAG);
    }
    if let Some(caller) = caller_of(std::env::var(CALLER_ENV).ok().as_deref()) {
        input["caller"] = json!(caller);
    }
    Some(input)
}

/// The environment variable that names a program calling `codescout box` for itself (a hook), so
/// the row it leaves is not counted as an agent's own call. The hooks of codescout-companion set it.
const CALLER_ENV: &str = "CODESCOUT_CALLER";

/// The longest caller name a row keeps.
// cap-class: NOT_A_CAP — bounds the length of a name read from the environment; a longer name means no caller, and no result is shortened
const CALLER_MAX: usize = 64;

/// `raw` as a caller name: trimmed, at most [`CALLER_MAX`] characters, made of letters, digits and
/// `: _ . -`. Anything else is no caller (the row is an agent's), never an error: a usage row must not
/// fail a call.
fn caller_of(raw: Option<&str>) -> Option<String> {
    let name = raw?.trim();
    let plain = !name.is_empty()
        && name.chars().count() <= CALLER_MAX
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '_' | '.' | '-'));
    plain.then(|| name.to_string())
}

/// The result a run of the verb `verb` hands the usage record: exit code `code`, and `reason` for a
/// refusal. [`door::run_result`] reads every non-zero code as a failure; `check` is the exception for
/// code 1, which is the check having run and reported findings (not a failed call).
fn box_result(verb: &str, code: i32, reason: &str) -> anyhow::Result<serde_json::Value> {
    let code = if verb == "check" && code == 1 {
        0
    } else {
        code
    };
    // Git hooks can print a screen of passes before the refusal. Keep that output on
    // the terminal and leave the bounded usage reason for the failure and its details.
    if let Some((prefix, hooks)) = ["not committed: git commit refused:", "git commit refused:"]
        .into_iter()
        .find_map(|prefix| reason.strip_prefix(prefix).map(|hooks| (prefix, hooks)))
    {
        let detail = hooks
            .lines()
            .filter(|line| {
                !["Passed", "Skipped", "Skipped (no files to check)"]
                    .into_iter()
                    .any(|status| {
                        line.trim_end().strip_suffix(status).is_some_and(|padding| {
                            padding.ends_with("...") || padding.ends_with("  ")
                        })
                    })
            })
            .collect::<Vec<_>>()
            .join("\n");
        if !detail.trim().is_empty() {
            return crate::usage::door::run_result(code, &format!("{prefix} {}", detail.trim()));
        }
    }
    crate::usage::door::run_result(code, reason)
}

/// Maximum bytes kept in `output_summary.preview` of a `call:box` usage row.
// cap-class: NOT_A_CAP — bounds the preview stored in a `call:box` usage row; the caller receives the full stdout
const OUTPUT_PREVIEW_BYTES: usize = 512;
/// Maximum lines kept in `output_summary.preview` of a `call:box` usage row.
// cap-class: NOT_A_CAP — bounds the preview stored in a `call:box` usage row; the caller receives the full stdout
const OUTPUT_PREVIEW_LINES: usize = 8;
/// Maximum `note:` lines extracted into `output_summary.notes` of a `call:box` usage row.
// cap-class: NOT_A_CAP — bounds the notes stored in a `call:box` usage row; the caller receives the full stdout
const OUTPUT_NOTES_MAX: usize = 8;
/// Maximum bytes kept per `note:` line in `output_summary.notes` of a `call:box` usage row.
// cap-class: NOT_A_CAP — bounds each note stored in a `call:box` usage row; the caller receives the full stdout
const OUTPUT_NOTE_BYTES: usize = 200;

/// Clip `s` to at most `max_bytes` on a UTF-8 character boundary, appending `…` when cut.
fn clip_utf8(s: &str, max_bytes: usize) -> (String, bool) {
    if s.len() <= max_bytes {
        return (s.to_string(), false);
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    (format!("{}…", &s[..end]), true)
}

/// Strictly bounded summary of a successful `codescout box` run's stdout for `tool_calls.output_json`.
/// Never mirrors full `list`/`show` bodies: keeps the first few lines (capped by bytes) and up to
/// [`OUTPUT_NOTES_MAX`] `note:` lines (even when they trail past the preview lines).
fn bounded_output_summary(stdout: &str) -> serde_json::Value {
    let mut lines = stdout.lines();
    let head: Vec<&str> = lines.by_ref().take(OUTPUT_PREVIEW_LINES).collect();
    let more_lines = lines.next().is_some();
    let (preview, byte_cut) = clip_utf8(&head.join("\n"), OUTPUT_PREVIEW_BYTES);
    let mut summary = json!({
        "preview": preview,
        "truncated": more_lines || byte_cut,
    });
    let mut notes: Vec<String> = stdout
        .lines()
        .filter_map(|line| line.strip_prefix("note: "))
        .take(OUTPUT_NOTES_MAX)
        .map(|note| clip_utf8(note, OUTPUT_NOTE_BYTES).0)
        .collect();
    if notes.is_empty() && stdout.trim_start().starts_with('{') {
        if let Ok(serde_json::Value::Object(obj)) =
            serde_json::from_str::<serde_json::Value>(stdout.trim())
        {
            if let Some(serde_json::Value::Array(arr)) = obj.get("notes") {
                notes = arr
                    .iter()
                    .filter_map(serde_json::Value::as_str)
                    .take(OUTPUT_NOTES_MAX)
                    .map(|note| clip_utf8(note, OUTPUT_NOTE_BYTES).0)
                    .collect();
            }
        }
    }
    if !notes.is_empty() {
        summary["notes"] = json!(notes);
    }
    summary
}

/// `result` with the bytes of the run's stdout in its `output_bytes` key, which the door writes to
/// the `output_bytes` column of the row. An error stays an error: its text is the size the column
/// would hold, and the door does not record it.
#[cfg(test)]
fn with_output_bytes(
    result: anyhow::Result<serde_json::Value>,
    bytes: usize,
) -> anyhow::Result<serde_json::Value> {
    result.map(|mut value| {
        if let Some(object) = value.as_object_mut() {
            object.insert("output_bytes".to_string(), json!(bytes));
        }
        value
    })
}

/// `result` with both `output_bytes` and the strictly bounded `output_summary` for a successful
/// `call:box` row. An error stays an error (`error_msg` records the refusal/failure).
fn with_output_metadata(
    result: anyhow::Result<serde_json::Value>,
    stdout: &str,
) -> anyhow::Result<serde_json::Value> {
    result.map(|mut value| {
        if let Some(object) = value.as_object_mut() {
            object.insert("output_bytes".to_string(), json!(stdout.len()));
            object.insert("output_summary".to_string(), bounded_output_summary(stdout));
        }
        value
    })
}

/// Attach `written_paths` to a `call:box` usage row's `input` whenever the call recorded at least
/// one written repo-relative path (including exit-1 partial writes). Empty lists (read verbs,
/// refusals, scratch) leave the key omitted.
fn with_written_paths(mut input: serde_json::Value, written_paths: &[String]) -> serde_json::Value {
    if !written_paths.is_empty() {
        input["written_paths"] = json!(written_paths);
    }
    input
}

/// Write the `call:box` row of a run, after the run and before its output is printed. It never
/// changes the run: a failure to write goes to `tracing::warn!`, and no `usage.db` means no row.
/// `before` is the snapshot of the entry an editing verb was about to change
/// ([`entry_facts::before`]); the row then carries the `entry` object.
pub(super) fn record_box_run(
    args: &BoxArgs,
    done: &Evaluated,
    started_at: &str,
    elapsed: std::time::Duration,
    cc_session_id: Option<&str>,
    before: Option<&entry_facts::Snapshot>,
) {
    let (Some(mut input), Some(root)) = (usage_input(args), done.root.as_deref()) else {
        return;
    };
    if let Some(before) = before {
        input["entry"] = entry_facts::object(root, before);
    }
    input = with_written_paths(input, &done.written_paths);
    let latency_ms = i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX);
    let verb = input["verb"].as_str().unwrap_or_default();
    let result = with_output_metadata(
        box_result(verb, done.outcome.code, &done.reason),
        &done.outcome.stdout,
    );
    let client = crate::usage::door::door_client_from_env();
    if let Err(e) = crate::usage::door::record_run_with_client(
        root,
        "box",
        &input,
        started_at,
        latency_ms,
        cc_session_id,
        &result,
        Some(&client),
    ) {
        tracing::warn!("the usage record of this run was not written: {e:#}");
    }
}

#[cfg(test)]
mod tests {
    use anyhow::anyhow;

    use super::*;

    #[test]
    fn a_check_with_findings_is_a_success_and_every_other_non_zero_code_is_a_failure() {
        // The check ran and reported: exit 1 is a success row.
        assert!(box_result("check", 0, "").is_ok());
        assert!(box_result("check", 1, "").is_ok());
        // A refusal (2), and a code that `check.py` or a signal passes through, are failures.
        let refused = box_result("check", 2, "no box").unwrap_err().to_string();
        assert_eq!(refused, "exit code 2: no box");
        assert_eq!(
            box_result("check", 3, "").unwrap_err().to_string(),
            "exit code 3"
        );
        // Exit 1 of any other verb is a failure.
        for verb in ["list", "show", "find", "help", "open"] {
            assert_eq!(
                box_result(verb, 1, "why").unwrap_err().to_string(),
                "exit code 1: why",
                "{verb}"
            );
        }
        assert!(box_result("show", 0, "").is_ok());
    }

    #[test]
    fn a_box_result_names_the_bytes_the_run_printed_and_an_error_stays_an_error() {
        let ok = with_output_bytes(Ok(json!({"code": 0})), 5169).unwrap();
        assert_eq!(ok, json!({"code": 0, "output_bytes": 5169}));
        let err = with_output_bytes(Err(anyhow!("refused")), 7);
        assert_eq!(err.unwrap_err().to_string(), "refused");
    }

    // mutation: a caller is kept whatever it holds, or a plain one is dropped.
    #[test]
    fn a_caller_is_a_short_plain_name_and_anything_else_is_none() {
        assert_eq!(caller_of(Some("hook")).as_deref(), Some("hook"));
        assert_eq!(
            caller_of(Some(" hook:hot-view ")).as_deref(),
            Some("hook:hot-view")
        );
        for bad in ["", "  ", "two words", "a/b", "x\ny"] {
            assert_eq!(caller_of(Some(bad)), None, "{bad:?}");
        }
        assert_eq!(caller_of(Some(&"a".repeat(65))), None);
        assert_eq!(
            caller_of(Some(&"a".repeat(64))).as_deref(),
            Some(&*"a".repeat(64))
        );
        assert_eq!(caller_of(None), None);
    }

    #[test]
    fn bounded_output_summary_keeps_short_output_and_extracts_notes() {
        let stdout =
            "2026-12-22-example\nnote: read `--field severity=high` as `--severity high`\n";
        let summary = bounded_output_summary(stdout);
        assert_eq!(
            summary,
            json!({
                "preview": "2026-12-22-example\nnote: read `--field severity=high` as `--severity high`",
                "truncated": false,
                "notes": ["read `--field severity=high` as `--severity high`"],
            })
        );
    }

    #[test]
    fn bounded_output_summary_caps_long_output_and_keeps_trailing_notes() {
        let mut lines: Vec<String> = (0..30)
            .map(|i| format!("line-{i} {}", "é".repeat(40)))
            .collect();
        lines.push("note: trailing note kept".to_string());
        let stdout = lines.join("\n");
        let summary = bounded_output_summary(&stdout);
        assert_eq!(summary["truncated"], json!(true));
        let preview = summary["preview"].as_str().unwrap();
        assert!(
            preview.len() <= OUTPUT_PREVIEW_BYTES + '…'.len_utf8(),
            "preview len {} exceeded bound",
            preview.len()
        );
        assert!(preview.ends_with('…'), "{preview:?}");
        assert_eq!(summary["notes"], json!(["trailing note kept"]));
    }

    #[test]
    fn bounded_output_summary_extracts_notes_array_from_json_stdout_past_preview_bound() {
        let stdout = format!(
            "{}\n",
            json!({
                "done": true,
                "key": "2026-12-24-example",
                "core_card": "x".repeat(800),
                "notes": [
                    "no kind was given; filed as `residual`, the `default_kind` of box `residuals`; `--kind` names another"
                ],
            })
        );
        let summary = bounded_output_summary(&stdout);
        assert_eq!(summary["truncated"], json!(true));
        assert_eq!(
            summary["notes"],
            json!([
                "no kind was given; filed as `residual`, the `default_kind` of box `residuals`; `--kind` names another"
            ])
        );
    }

    #[test]
    fn with_written_paths_sets_array_only_when_non_empty() {
        let base = json!({"key": "quality/bugs", "verb": "edit", "args": []});
        assert!(with_written_paths(base.clone(), &[])
            .get("written_paths")
            .is_none());
        let paths = vec![
            "docs/boxes/quality/bugs/a.md".to_string(),
            "docs/boxes/quality/bugs/b.md".to_string(),
        ];
        let with = with_written_paths(base, &paths);
        assert_eq!(with["written_paths"], json!(paths));
    }
}
