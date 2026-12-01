use anyhow::Result;
use async_trait::async_trait;
use serde_json::{json, Value};

use super::{Tool, ToolContext};

pub struct Librarian;

/// Stamps `librarian.<action>` into `audit_ctx`, so the rows the call writes carry their verb. The
/// one owner of the verb format: `Librarian::call` stamps over MCP, and a CLI command that calls a
/// tool function directly stamps from its own seam (not inside the tool, which also runs inside
/// other stamped calls). Best-effort: a failure leaves the rows with a NULL verb and logs a warning.
pub(crate) fn stamp_audit_verb(ctx: &ToolContext, action: &str) {
    if let Err(e) = ctx
        .catalog
        .lock()
        .set_audit_verb(&format!("librarian.{action}"))
    {
        tracing::warn!("audit verb stamp failed: {e}");
    }
}

/// The actions `librarian` accepts, read once from its own schema enum. Every one is also
/// advertised: unlike `doc`, `librarian` hides no action.
/// See [`super::schema_actions`] for why the enum is the source.
fn callable_actions() -> &'static [String] {
    static ACTIONS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    ACTIONS.get_or_init(|| super::schema_actions(&Librarian.input_schema()))
}

/// True when `action` is not one of the actions `librarian` advertises: `call` refuses it before
/// any dispatch arm runs, so it cannot write, and `LibrarianAdapter::is_write` says so. Without
/// that, the access gate saw an unknown verb as a write and a read-only activation answered
/// `librarian(action="frobnicate")` with "File writes are disabled".
/// See [`super::action_is_unknown`].
/// docs/issues/archive/2026-11-09-unknown-librarian-action-is-refused-as-a-read-only-write.md
pub(crate) fn is_unknown_action(action: &str) -> bool {
    super::action_is_unknown(callable_actions(), action)
}

#[async_trait]
impl Tool for Librarian {
    fn name(&self) -> &'static str {
        "librarian"
    }

    fn description(&self) -> &'static str {
        "Workspace librarian. \
         context: a topic/anchor bundle as markdown. \
         reindex: embed the derived index of an opted-in checkout and backfill its commits. status: progress of a running reindex. \
         tracker_design: archetypes and the teaching prompt; call before doc(create) for a tracker. \
         workspace_state_at: every artifact at a commit or timestamp. \
         audit_doc_refs: stale code refs in markdown (paths, symbols, line refs, links); writes an \
         `audit_issues` tracker. \
         legibility_scan: rank refactor candidates from tool-call friction and the symbol index; \
         write=true is refused. \
         link_scan: citation report (dangling, ambiguous, cross-repo, malformed; legacy forms); \
         write=true is refused. \
         doctor: catalog health report, read-only; `fix` repairs. \
         audit_log: the catalog audit trail, newest first; prune_before_ms + confirm prunes."
    }
    fn description_cap(&self) -> usize {
        1_800
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "required": ["action"],
            "properties": {
                "action": {
                    "type": "string",
                    "enum": ["context", "reindex", "status", "tracker_design", "workspace_state_at", "audit_doc_refs", "legibility_scan", "link_scan", "doctor", "audit_log"],
                    "description": "Operation to perform"
                },
                "topic": { "type": "string", "description": "context: subject for semantic/LIKE search across titles and topics" },
                "anchor_id": { "type": "string", "description": "context: artifact id to anchor the bundle (uses link graph)" },
                "max_tokens": { "type": "integer", "default": 4000, "description": "context: approximate token budget" },
                "include_archived": { "type": "boolean", "default": false, "description": "context/workspace_state_at: include archived and superseded artifacts when gathering." },
                "scope": {
                    "type": "string",
                    "enum": ["project", "repo", "umbrella", "all"],
                    "default": "project",
                    "description": "context/reindex/workspace_state_at/link_scan/doctor: scope. audit_doc_refs: project-scoped only — any other value is rejected. link_scan: project only. Defaults to the active project on every action; `reindex` alone widens to `all` when no project is active, since there is then no project to reindex."
                },
                "repo": { "type": "string", "description": "reindex: restrict to a specific workspace root" },
                "reembed": { "type": "boolean", "description": "reindex: re-embed every chunk, unchanged ones too (after enabling embeddings or switching models; otherwise unchanged chunks are never re-embedded)." },
                "intent": { "type": "string", "description": "tracker_design: free-form intent (optional)" },
                "archetype": {
                    "type": "string",
                    // Derived, never hand-copied: the response's `archetype_detail` and
                    // `next_step` both instruct the caller to pass this, so a schema that
                    // omits it (or lists stale names) makes the tool's own instructions
                    // unfollowable by any client that validates against the schema.
                    "enum": super::tracker_design::archetype_names(),
                    "description": "tracker_design: fetch ONE archetype in full — params_shape_example, params_schema_example, body_skeleton, prompt_template. Omit for the menu (name + when_to_use only). An unknown name is refused with the list of valid ones."
                },
                "commit": { "type": "string", "description": "workspace_state_at: git commit hash as time-travel cutoff. Exactly one of commit or timestamp required." },
                "timestamp": { "type": "integer", "format": "int64", "description": "workspace_state_at: unix epoch ms as cutoff. Exactly one of commit or timestamp required." },
                "kinds": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "workspace_state_at: filter by artifact kinds"
                },
                "freshness_filter": {
                    "type": "array",
                    "items": { "type": "string", "enum": ["fresh", "stale", "unknown", "superseded"] },
                    "description": "workspace_state_at: only return artifacts matching these freshness values"
                },
                "paths": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "audit_doc_refs: glob patterns to restrict scan (default: docs/**/*.md, CLAUDE.md, **/README.md). Default scan excludes docs/agents/** — pass an explicit list to include those files."
                },
                "emit_tracker": { "type": "boolean", "default": true, "description": "audit_doc_refs: create/update an audit_issues tracker artifact with results" },
                "tracker_id": { "type": "string", "description": "audit_doc_refs: existing tracker id to update (creates new if omitted)" },
                "fail_on": { "type": "string", "default": "never", "description": "audit_doc_refs: exit_code 1 when findings reach this severity (high | med | low | never)" },
                "write": { "type": "boolean", "description": "legibility_scan/link_scan: both refuse true; false = report only." },
                "offset": { "type": "integer", "description": "doctor: skip this many abs_path_outside_managed_roots rows before the window (default 0); ordered by abs_path, so pages are stable and disjoint." },
                "findings_offset": { "type": "integer", "description": "link_scan: skip N findings per array (default 0); page with findings_limit until counts.truncated is false." },
                "findings_limit": { "type": "integer", "description": "link_scan: findings per array (default 50)." },
                "fix": { "type": "string", "enum": ["prune_missing", "rehome", "repair_frontmatter_id", "mint_slugs", "export_augmentations"], "description": "doctor: repair; omit for a read-only scan. Every fix writes, is scoped to root= or the active project, and is a dry run until confirm=true. prune_missing: drop rows under a dead root (without root=, every dead root of the catalog). rehome: old_root -> new_root, ids kept. repair_frontmatter_id: set each mismatched file's `id:` to its catalog id (a file with no id is left alone). mint_slugs: fill missing slugs. export_augmentations: write each augmentation's shape (not its params) to a committed sidecar and stamp `expects_augmentation:`." },
                "root": { "type": "string", "description": "doctor: with fix=prune_missing, the dead repo root (refused if it exists); omit it to list every dead root, and confirm=true prunes them all. fix=rehome takes old_root." },
                "old_root": { "type": "string", "description": "doctor: with fix=rehome, the repo's previous absolute path (must not exist on disk)." },
                "new_root": { "type": "string", "description": "doctor: fix=rehome, absolute path the repo now lives at." },
                "tbl": { "type": "string", "description": "audit_log: filter to one audited table name (e.g. 'artifact', 'commits')." },
                "row_id": { "type": "string", "description": "audit_log: filter to one row's flattened key (e.g. an artifact id)." },
                "actor": { "type": "string", "description": "audit_log: filter to one actor string ('codescout:<session-id>', 'codescout:anonymous', or 'unknown' for an unidentified foreign writer)." },
                "op": { "type": "string", "enum": ["insert", "update", "delete"], "description": "audit_log: filter to one operation kind." },
                "since": { "type": "integer", "format": "int64", "description": "audit_log: only rows at_ms >= this epoch-ms UTC timestamp." },
                "until": { "type": "integer", "format": "int64", "description": "audit_log: only rows at_ms <= this epoch-ms UTC timestamp." },
                "limit": { "type": "integer", "description": "legibility_scan/doctor/audit_log: legibility_scan: max candidates. doctor: rows per window (default 10; page with offset). audit_log: max rows, newest first (default 50, max 500)." },
                "prune_before_ms": { "type": "integer", "format": "int64", "description": "audit_log: delete audit rows with at_ms strictly less than this epoch-ms UTC cutoff. Dry-run by default (returns would_delete); pass confirm=true to apply — the apply always leaves one self-describing marker row explaining the resulting seq gap." },
                "confirm": { "type": "boolean", "description": "doctor/audit_log: fix=prune_missing batch mode / fix=rehome / prune_before_ms: pass true to apply; omitted/false = dry-run." },
                "export": { "type": "boolean", "description": "audit_log: export unexported rows to this host's shard." }
            }
        })
    }

    async fn call(&self, ctx: &ToolContext, args: Value) -> Result<Value> {
        let action = args["action"]
            .as_str()
            .ok_or_else(|| super::action_required_error(callable_actions()))?;
        if is_unknown_action(action) {
            return Err(super::unknown_action_error(action, callable_actions()));
        }
        // Best-effort: identity enrichment must never fail a tool call; a failed
        // stamp degrades the row to verb=NULL, which audit_log surfaces honestly.
        stamp_audit_verb(ctx, action);
        // Computed before dispatch consumes `args`. A key the schema does not declare is
        // dropped by every action, so the caller must be told or `path="<one file>"` looks
        // like a file-scoped run. docs/issues/2026-10-30-librarian-reindex-link-scan-and-audit-doc-refs-accept-a-path-argument-and-run-project-wide-without-saying-so.md
        let schema = self.input_schema();
        let ignored = undeclared_keys(&args, &schema);
        let not_read = keys_for_other_actions(&args, &schema, action);
        let action = action.to_owned();
        let mut out = match action.as_str() {
            "context" => super::context::call(ctx, args).await,
            "reindex" => super::reindex::call(ctx, args).await,
            "status" => super::status::call(ctx, args).await,
            "tracker_design" => super::tracker_design::call(ctx, args).await,
            "workspace_state_at" => super::workspace_state_at::call(ctx, args).await,
            "audit_doc_refs" => super::audit_doc_refs::call(ctx, args).await,
            "legibility_scan" => super::legibility_scan::call(ctx, args).await,
            "link_scan" => super::link_scan::call(ctx, args).await,
            "doctor" => super::doctor::call(ctx, args).await,
            "audit_log" => super::audit_log::call(ctx, args).await,
            other => Err(super::unknown_action_error(other, callable_actions())),
        }?;
        if let (false, Some(obj)) = (
            ignored.is_empty() && not_read.is_empty(),
            out.as_object_mut(),
        ) {
            let mut keys: Vec<&String> = ignored.iter().chain(&not_read).collect();
            keys.sort();
            let hints: Vec<String> = [
                (!ignored.is_empty()).then(|| ignored_params_hint(&action, &ignored)),
                (!not_read.is_empty()).then(|| not_read_hint(&action, &not_read)),
            ]
            .into_iter()
            .flatten()
            .collect();
            obj.insert(
                "ignored_params".into(),
                json!({ "keys": keys, "hint": hints.join(" ") }),
            );
        }
        Ok(out)
    }
}

/// Top-level keys of `args` that `schema` does not declare, sorted.
///
/// `workspace` is exempt: the server injects it into the advertised schema of every
/// pinnable tool after `input_schema()` returns (`CodeScoutServer::inject_workspace_param`),
/// so the raw schema never lists it.
fn undeclared_keys(args: &Value, schema: &Value) -> Vec<String> {
    let (Some(given), Some(declared)) = (args.as_object(), schema["properties"].as_object()) else {
        return Vec::new();
    };
    let mut keys: Vec<String> = given
        .keys()
        .filter(|k| k.as_str() != "workspace" && !declared.contains_key(k.as_str()))
        .cloned()
        .collect();
    keys.sort();
    keys
}

/// True when `desc` names `action`. A key's description is where its actions are written
/// (`"reindex: …"`, `"context/reindex/link_scan: …"`), and prose after the label may name
/// more (`scope` names `audit_doc_refs` after the label). Substring match: a false hit only
/// exempts a key from the report, which is the safe direction.
fn names_action(desc: &str, action: &str) -> bool {
    desc.contains(action)
}

/// Declared keys of `args` that `action` does not read, sorted.
///
/// A key counts only when its description names at least one dispatched action and not this
/// one, so a key labelled for no action stays exempt. `status` takes `_args` and reads
/// nothing; every other action's reading is pinned by
/// `tests::no_action_reads_a_key_its_description_does_not_name`, which fails when a label
/// is incomplete, so this report cannot name a key the action does read.
fn keys_for_other_actions(args: &Value, schema: &Value, action: &str) -> Vec<String> {
    let (Some(given), Some(declared)) = (args.as_object(), schema["properties"].as_object()) else {
        return Vec::new();
    };
    let actions: Vec<&str> = schema["properties"]["action"]["enum"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let mut keys: Vec<String> = given
        .keys()
        .filter(|k| {
            let Some(desc) = declared
                .get(k.as_str())
                .and_then(|d| d["description"].as_str())
            else {
                return false;
            };
            k.as_str() != "action"
                && actions.iter().any(|a| names_action(desc, a))
                && !names_action(desc, action)
        })
        .cloned()
        .collect();
    keys.sort();
    keys
}

/// Say that `keys` are parameters of librarian that `action` does not read.
fn not_read_hint(action: &str, keys: &[String]) -> String {
    let list = keys
        .iter()
        .map(|k| format!("`{k}`"))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "Parameters of librarian, but not of action={action}: {list}. They were ignored; their descriptions name other actions."
    )
}

/// Say that `keys` had no effect and, for `path`, name what the action offers instead.
fn ignored_params_hint(action: &str, keys: &[String]) -> String {
    let list = keys
        .iter()
        .map(|k| format!("`{k}`"))
        .collect::<Vec<_>>()
        .join(", ");
    let mut hint = format!(
        "Not a parameter of librarian: {list}. It was ignored; action={action} ran with its declared parameters only."
    );
    if keys.iter().any(|k| k == "path") {
        hint.push_str(match action {
            "audit_doc_refs" => " To restrict the scan, pass paths=[\"<glob>\"].",
            "reindex" => {
                " reindex has no per-file scope; `repo` restricts it to one workspace root."
            }
            "link_scan" => " link_scan has no per-file scope; `scope` takes \"project\" only.",
            _ => "",
        });
    }
    hint
}

#[cfg(test)]
mod tests {
    use super::super::LibrarianRecoverableError;
    use super::*;
    use crate::librarian::catalog::Catalog;
    use crate::librarian::tools::TestToolContextBuilder;
    use std::sync::Arc;

    fn mk_ctx() -> ToolContext {
        TestToolContextBuilder::new(Catalog::open_in_memory().unwrap()).build()
    }

    /// A context that reads the derived index of a temp checkout that has opted in; the temp
    /// directory lives as long as the first element.
    fn mk_checkout_ctx() -> (tempfile::TempDir, ToolContext) {
        let (tmp, root) = crate::librarian::derived::testkit::opted_in(&[]);
        let ctx = crate::librarian::tools::testfixture::derived_ctx(
            crate::librarian::tools::testfixture::plain(&root),
            &[],
        );
        (tmp, ctx)
    }

    /// Minimum type-valid args per action, shared by both probe directions.
    fn required(action: &str) -> serde_json::Map<String, Value> {
        let mut m = serde_json::Map::new();
        // Exactly one of commit|timestamp is required for `workspace_state_at`; a well-formed
        // hash that resolves to nothing keeps the failure AFTER deserialisation, where the
        // probe can see it.
        if action == "workspace_state_at" {
            m.insert(
                "commit".into(),
                json!("0000000000000000000000000000000000000000"),
            );
        }
        m
    }

    /// Remove every `host` key. `doctor` reports the host name, and each fresh test context
    /// mints a random one (`ripper-2b775b` against `ripper-ff9c14`), so two otherwise
    /// identical `doctor` calls never compare equal.
    fn drop_host(v: &mut Value) {
        match v {
            Value::Object(o) => {
                o.remove("host");
                o.values_mut().for_each(drop_host);
            }
            Value::Array(a) => a.iter_mut().for_each(drop_host),
            _ => {}
        }
    }

    /// `merge_worktree` is not an action: the refusal names it and lists the real actions.
    #[tokio::test]
    async fn merge_worktree_is_an_unknown_action() {
        let err = Librarian
            .call(
                &mk_ctx(),
                serde_json::json!({"action": "merge_worktree", "root": "/w"}),
            )
            .await
            .unwrap_err();
        assert!(err.downcast_ref::<LibrarianRecoverableError>().is_some());
        let text = format!("{err:#}");
        assert!(text.contains("unknown action 'merge_worktree'"), "{text}");
        for real in ["context", "doctor", "audit_log"] {
            assert!(text.contains(real), "must list `{real}`: {text}");
        }
        assert!(!is_unknown_action("doctor"));
        assert!(
            is_unknown_action("merge_worktree"),
            "the schema must not advertise merge_worktree"
        );
    }

    #[tokio::test]
    async fn unknown_action_returns_recoverable_error() {
        let err = Librarian
            .call(&mk_ctx(), serde_json::json!({"action": "bogus"}))
            .await
            .unwrap_err();
        assert!(err.downcast_ref::<LibrarianRecoverableError>().is_some());
    }
    /// `is_unknown_action` is what lets `LibrarianAdapter::is_write` call an unknown verb a
    /// non-write, so it must say "known" for every advertised action (else a write loses its guard)
    /// and "unknown" for what is not advertised. Both answers list the schema's own enum: the
    /// "action required" text once left `status` out because it was a typed-out copy.
    /// docs/issues/archive/2026-11-09-unknown-librarian-action-is-refused-as-a-read-only-write.md
    #[test]
    fn an_unknown_action_is_told_apart_from_every_advertised_one_and_both_answers_list_them() {
        let advertised = crate::librarian::tools::schema_actions(&Librarian.input_schema());
        assert!(
            advertised.len() >= 10,
            "anti-vacuity floor: got {advertised:?}"
        );
        for action in &advertised {
            assert!(
                !is_unknown_action(action),
                "`{action}` is advertised, so it is not unknown: it would lose its write guard"
            );
        }
        for action in ["frobnicate", "read", "write", ""] {
            assert!(is_unknown_action(action), "`{action}` is not advertised");
        }

        let unknown = format!(
            "{:#}",
            crate::librarian::tools::unknown_action_error("frobnicate", callable_actions())
        );
        let required = format!(
            "{:#}",
            crate::librarian::tools::action_required_error(callable_actions())
        );
        assert!(unknown.contains("unknown action 'frobnicate'"), "{unknown}");
        for action in &advertised {
            assert!(
                unknown.contains(action.as_str()),
                "the unknown-action answer must list `{action}`: {unknown}"
            );
            assert!(
                required.contains(action.as_str()),
                "the action-required answer must list `{action}`: {required}"
            );
        }
    }

    /// Probe site for `librarian`, forward direction. Rationale, the `deny_unknown_fields` measurement, and the reason the
    /// probe compares two calls rather than asserting one fails all live on
    /// `crate::tools::param_probe`.
    ///
    /// **What this site contributed to the shared helper:** `librarian` labels some keys for
    /// several actions at once (`"context/reindex/workspace_state_at/link_scan: scope"`). The
    /// original `artifact`-only probe split on `:` and required an exact action match, so a
    /// slash-joined label matched nothing and was skipped *silently*. Splitting on `/` first
    /// is what reaches those keys — and `scope` is one of them, which is exactly the key in
    /// `docs/issues/archive/2026-07-05-audit-doc-refs-scope-param-ignored.md`, an `IC-15`
    /// member that was this key on this tool.
    ///
    /// Born red: it flagged `tracker_design`'s `intent` and `archetype`, which were being
    /// discarded wholesale by an `unwrap_or_default()` on the deserialisation
    /// (`docs/issues/archive/2026-09-01-tracker-design-discards-every-argument-on-one-type-error.md`).
    #[tokio::test]
    async fn every_action_labelled_schema_key_is_honored_by_that_action() {
        use crate::tools::param_probe::{assert_all_honored, assert_required_are_advertised, Spec};

        let spec = Spec {
            actions: &[
                "context",
                "reindex",
                "status",
                "tracker_design",
                "workspace_state_at",
                "audit_doc_refs",
                "legibility_scan",
                "link_scan",
                "doctor",
            ],
            accepts_any_json: &[],
            required,
        };

        assert_all_honored(
            "librarian",
            &Librarian.input_schema(),
            &spec,
            // Floor is **action/key pairs**, not keys, and measured not chosen: 34 pairs, read
            // 2026-12-01 from the sweep's own coverage line (with the floor raised past it the
            // assertion reports `covered 34`). Was 35 before `force` left `reindex`; 36 before `limit` left `link_scan` (its
            // label is `legibility_scan/doctor/audit_log` now); 39 before `merge_worktree` left the
            // schema; 30 before five prose-labelled keys were re-labelled (`write`, `root`,
            // `old_root`, `new_root`, `confirm`) and `limit` was labelled for all four actions that
            // read it; 28 on 2026-09-09, and 15 before that, a figure derived when `sweep` probed
            // only a shared key's first action — see
            // `crate::tools::param_probe::assert_all_honored` for why the margin between floor and
            // count is the number of labels that can go missing in silence.
            34,
            // Pinned from `sweep`'s own `unlabelled`, read 2026-10-10: EIGHT keys are not probed,
            // all labelled `audit_log:` while `audit_log` is NOT in `spec.actions`, on purpose.
            // This generic sweep decides "honored" by whether a call's outcome changes when the
            // key is ill-typed, and every librarian call writes an audit row, so an `audit_log`
            // response (`table_total`, `entries`) differs between ANY two calls: the comparison
            // is true whether or not the key was read. Adding the action turned the eight keys
            // green with the argument validation removed, which is a pass that cannot fail. The
            // keys are covered instead by
            // `audit_log::tests::a_wrong_typed_argument_is_refused_by_name_and_never_read_as_absent`,
            // which fails when the validation is removed. (`confirm` and `limit` are also
            // labelled `audit_log` and are swept through their other actions.)
            &[
                "actor",
                "export",
                "op",
                "prune_before_ms",
                "row_id",
                "since",
                "tbl",
                "until",
            ],
            |args| async move {
                // `doctor` reports a per-context random host id, so two fresh-context calls
                // differ whether or not the key was read: mask it (ab99663291a364a0).
                Librarian.call(&mk_ctx(), args).await.map(|mut v| {
                    drop_host(&mut v);
                    v
                })
            },
        )
        .await;

        // Reverse direction for `librarian` — see `param_probe::assert_required_are_advertised`.
        // Reuses the same `required` table rather than restating it: the point of the check is
        // that the two representations agree, so a second copy would defeat it.
        assert_required_are_advertised("librarian", &Librarian.input_schema(), &spec);
    }

    #[tokio::test]
    async fn tracker_design_routes_correctly() {
        let (_tmp, ctx) = mk_checkout_ctx();
        let v = Librarian
            .call(&ctx, serde_json::json!({"action": "tracker_design"}))
            .await
            .unwrap();
        assert!(v["archetypes"].is_array());
    }

    #[tokio::test]
    async fn dispatch_stamps_the_audit_verb() {
        let ctx = mk_ctx();
        // tracker_design is read-only; the stamp happens at dispatch regardless of verb kind
        let _ = Librarian
            .call(&ctx, serde_json::json!({"action": "tracker_design"}))
            .await;
        let verb: Option<String> = ctx
            .catalog
            .lock()
            .conn
            .query_row("SELECT verb FROM audit_ctx", [], |r| r.get(0))
            .unwrap();
        assert_eq!(verb.as_deref(), Some("librarian.tracker_design"));
    }
    /// BUG 048fc80383fc1a75: `path="<one file>"` is not a `librarian` parameter. The three
    /// actions ran project-wide and the response never said the key was dropped.
    #[tokio::test]
    async fn an_undeclared_key_is_reported_as_ignored_and_a_declared_one_is_not() {
        let (_tmp, ctx) = mk_checkout_ctx();
        let out = Librarian
            .call(
                &ctx,
                json!({"action": "tracker_design", "path": "docs/x.md", "workspace": "/w"}),
            )
            .await
            .unwrap();
        assert_eq!(
            out["ignored_params"]["keys"],
            json!(["path"]),
            "`path` is undeclared and `workspace` is injected by the server: {out}"
        );
        let clean = Librarian
            .call(&ctx, json!({"action": "tracker_design", "intent": "x"}))
            .await
            .unwrap();
        assert!(
            clean.get("ignored_params").is_none(),
            "a declared key must not be reported: {clean}"
        );
    }

    #[test]
    fn the_hint_for_path_names_what_each_action_offers_instead() {
        let keys = vec!["path".to_string()];
        assert!(ignored_params_hint("audit_doc_refs", &keys).contains("paths=["));
        assert!(ignored_params_hint("reindex", &keys).contains("`repo`"));
        assert!(ignored_params_hint("link_scan", &keys).contains("`scope`"));
        // `scope` is `project` only and `limit` is no parameter of link_scan, so the hint must
        // not say either bounds the scan.
        // mutation: say `scope` and `limit` bound the scan again.
        let link_scan = ignored_params_hint("link_scan", &keys);
        assert!(
            link_scan.contains("`scope` takes \"project\" only") && !link_scan.contains("`limit`"),
            "{link_scan}"
        );
    }

    /// `legacy_forms` is a field of the report, so the description names legacy forms once, among
    /// the findings, and says `write=true` is refused.
    // mutation: say `write=true` syncs edges again.
    #[test]
    fn the_description_names_legacy_forms_once_and_says_write_is_refused() {
        let desc = Librarian.description();
        let clause = desc
            .split("link_scan:")
            .nth(1)
            .and_then(|rest| rest.split("doctor:").next())
            .unwrap();
        assert!(
            clause.contains("legacy forms") && clause.contains("write=true is refused"),
            "{clause}"
        );
        assert_eq!(clause.matches("legacy forms").count(), 1, "{clause}");
    }

    /// BUG 27d66ed4f2d89fa4: a key the schema declares, sent to an action that does not read
    /// it, was accepted without a word. `status` reads nothing (`_args`), so every key
    /// labelled for another action is a case.
    #[tokio::test]
    async fn a_declared_key_sent_to_another_action_is_reported_as_ignored() {
        let out = Librarian
            .call(
                &mk_ctx(),
                json!({"action": "status", "reembed": true, "write": true}),
            )
            .await
            .unwrap();
        assert_eq!(
            out["ignored_params"]["keys"],
            json!(["reembed", "write"]),
            "{out}"
        );
        let hint = out["ignored_params"]["hint"].as_str().unwrap();
        assert!(hint.contains("action=status"), "{hint}");
    }

    /// `force` is no parameter of `reindex`: the schema does not list it, and a call that sends it
    /// still runs, with the key named in `ignored_params` (`reindex` itself accepts and ignores it).
    // mutation: list `force` in the schema again.
    #[test]
    fn force_is_not_in_the_schema_and_is_reported_as_ignored() {
        let schema = Librarian.input_schema();
        assert!(schema["properties"].get("force").is_none(), "{schema}");
        assert_eq!(
            undeclared_keys(&json!({"action": "reindex", "force": true}), &schema),
            vec!["force".to_string()]
        );
    }

    #[test]
    fn a_key_named_for_the_action_or_for_no_action_is_not_reported() {
        let schema = Librarian.input_schema();
        // `reembed` is labelled `reindex:`.
        assert!(keys_for_other_actions(&json!({"reembed": true}), &schema, "reindex").is_empty());
        // `scope` names `audit_doc_refs` after its label, not in it.
        assert!(
            keys_for_other_actions(&json!({"scope": "project"}), &schema, "audit_doc_refs")
                .is_empty()
        );
        // `action` and an undeclared key are not this report's business.
        assert!(keys_for_other_actions(
            &json!({"action": "status", "path": "x"}),
            &schema,
            "status"
        )
        .is_empty());
    }

    /// The guard that makes `keys_for_other_actions` safe to trust: it reports a key as
    /// ignored on the strength of a description, so a description missing an action that
    /// does read the key would turn the report into a false claim. Sends each key to every
    /// action its description does NOT name, ill-typed, and fails when the outcome changes.
    ///
    /// `audit_log` is not swept for the reason its forward probe is not: every librarian
    /// call writes an audit row, so two `audit_log` responses always differ and the
    /// comparison would pass whether or not the key was read. It reads only keys that name it
    /// (`audit_log::call`: `export`, `prune_before_ms`, `confirm`, `limit`, `tbl`, `row_id`,
    /// `actor`, `op`, `since`, `until`).
    #[tokio::test]
    async fn no_action_reads_a_key_its_description_does_not_name() {
        use crate::tools::param_probe::{ill_typed, outcome};

        let schema = Librarian.input_schema();
        let actions: Vec<&str> = schema["properties"]["action"]["enum"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .filter(|a| *a != "audit_log")
            .collect();
        let mut read = Vec::new();
        let mut checked = 0usize;
        for (key, spec) in schema["properties"].as_object().unwrap() {
            let desc = spec["description"].as_str().unwrap_or_default();
            if key == "action" || !actions.iter().any(|a| names_action(desc, a)) {
                continue;
            }
            let declared = spec["type"].as_str().unwrap_or("string");
            for action in actions.iter().filter(|a| !names_action(desc, a)) {
                let mut base = required(action);
                base.insert("action".into(), json!(action));
                let mut probe = base.clone();
                probe.insert(key.clone(), ill_typed(declared));
                let base = Librarian.call(&mk_ctx(), Value::Object(base)).await;
                let probed = Librarian.call(&mk_ctx(), Value::Object(probe)).await;
                checked += 1;
                // `ignored_params` is what this change adds, so it is the one difference
                // that must not count as a read.
                let strip = |r: &anyhow::Result<Value>| match r {
                    Ok(v) => {
                        let mut v = v.clone();
                        if let Some(o) = v.as_object_mut() {
                            o.remove("ignored_params");
                        }
                        drop_host(&mut v);
                        Ok(v)
                    }
                    Err(e) => Err(anyhow::anyhow!("{e}")),
                };
                if outcome(&strip(&base)) != outcome(&strip(&probed)) {
                    read.push(format!("{action}:{key}"));
                }
            }
        }
        assert!(
            read.is_empty(),
            "these actions read a key their description does not name, so the key is wrongly \
             reported as ignored — add the action to the key's label: {read:?}"
        );
        // Floor measured, not chosen: 208 action/key pairs, read 2026-12-01 from this sweep's
        // own count (215 on 2026-11-27, before `force` left `reindex`). A key that loses its label drops out of the sweep and the count with it.
        assert!(checked >= 208, "the sweep covered only {checked} pairs");
    }

    /// `tracker_design`'s response tells the caller, twice (`archetype_detail`
    /// and `next_step`), to call back with `archetype="<name>"`. Until
    /// 2026-08-17 the input schema did not declare that parameter at all, so
    /// any client that validates arguments against the schema could not follow
    /// the tool's own instruction — the handler accepted it, the contract
    /// denied it existed.
    ///
    /// The enum must be DERIVED from `archetype_names()`, never hand-copied: a
    /// copied list drifts the moment an archetype is added, and then the schema
    /// advertises a set the handler refuses (or hides one it accepts).
    #[test]
    fn input_schema_declares_archetype_derived_from_the_live_names() {
        let schema = Librarian.input_schema();
        let props = &schema["properties"];
        assert!(
            props["archetype"].is_object(),
            "input_schema must declare `archetype` — tracker_design's next_step \
             instructs callers to pass it. Declared properties: {:?}",
            props.as_object().map(|o| o.keys().collect::<Vec<_>>())
        );

        let declared: Vec<String> = props["archetype"]["enum"]
            .as_array()
            .expect("`archetype` must carry an enum of the valid names")
            .iter()
            .filter_map(|v| v.as_str().map(String::from))
            .collect();
        let live = crate::librarian::tools::tracker_design::archetype_names();

        assert!(!live.is_empty(), "archetype_names() returned no names");
        assert_eq!(
            declared, live,
            "the schema's `archetype` enum must equal archetype_names() exactly"
        );
    }

    #[tokio::test]
    async fn audit_doc_refs_action_routes() {
        use crate::librarian::current_project::CurrentProject;
        use crate::librarian::workspace::Root;
        use tempfile::TempDir;
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().to_path_buf();
        // Write a minimal markdown file so the scanner has something to scan.
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::write(root.join("docs/readme.md"), "# hello\n").unwrap();
        crate::librarian::tools::testfixture::opt_in_in_place(&root);
        let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_root(Root {
                name: "r".into(),
                path: root.clone(),
            })
            .with_current_project(Arc::new(CurrentProject {
                abs_path: root.clone(),
                git_root: root,
                main_root: None,
                umbrella: None,
            }))
            .build();
        let result = crate::librarian::tools::audit_doc_refs::call(&ctx, serde_json::json!({}))
            .await
            .unwrap();
        assert_eq!(result["exit_code"], 0);
        assert!(result["findings"].is_array());
    }

    #[tokio::test]
    async fn legibility_scan_action_routes() {
        let ctx = mk_ctx();
        let args = serde_json::json!({ "action": "legibility_scan", "write": false });
        // No active project in mk_ctx → RecoverableError, NOT "unknown action".
        let err = Librarian.call(&ctx, args).await.unwrap_err();
        let msg = format!("{err}");
        assert!(!msg.contains("unknown action"), "should route, got: {msg}");
    }
}
