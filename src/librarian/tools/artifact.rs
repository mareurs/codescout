use anyhow::Result;
use async_trait::async_trait;
use serde_json::{json, Value};

use super::{LibrarianRecoverableError, Tool, ToolContext};

/// The `id` of a call to an action that is flattened before it parses its `Args`, so serde never
/// sees the top-level `id`. A missing `id` (or a `null` one) is refused with the action's own
/// `requires 'id'` lead. An `id` that is present but not a string is refused through
/// `deser_error`, like every other wrongly typed parameter: `doc(action="x"): invalid type: …`.
/// Telling the two apart matters because `requires 'id'` sent to a caller whose call carries an
/// `id` makes the caller audit a parameter that is only mistyped.
/// docs/issues/2026-11-20-a-wrongly-typed-doc-parameter-is-refused-under-a-message-that-says-the-action-requires-id.md
fn flatten_id<'a>(args: &'a Value, action: &str, requires: &str, hint: &str) -> Result<&'a str> {
    match args.get("id") {
        Some(Value::String(id)) => Ok(id),
        None | Some(Value::Null) => Err(LibrarianRecoverableError::with_hint(requires, hint)),
        Some(other) => Err(match serde_json::from_value::<String>(other.clone()) {
            Err(e) => super::deser_error(e, action, requires, hint),
            // Not reachable: `other` is not a string. Refuse as missing rather than panic.
            Ok(_) => LibrarianRecoverableError::with_hint(requires, hint),
        }),
    }
}

/// `event_create` arrives as `{id, event: {kind, payload, …}}` so the event kind never
/// shares a key with the document `kind`. `event_create::Args` is flat and reads
/// `artifact_id`; lift the object and carry the id under that name.
fn flatten_event_args(args: &Value) -> Result<Value> {
    let id = flatten_id(
        args,
        "event_create",
        "doc(action=\"event_create\") requires 'id'",
        "e.g. doc(action=\"event_create\", id=\"<key>\", event={kind: \"note\", payload: {text: \"…\"}})",
    )?;
    let mut flat = match args.get("event") {
        Some(Value::Object(m)) => m.clone(),
        _ => {
            return Err(LibrarianRecoverableError::with_hint(
                "doc(action=\"event_create\") requires an `event` object",
                "event={kind: <note|reviewed|status_change|field_patch|superseded_by|external_signal|intent|verdict>, payload: {…}}",
            ))
        }
    };
    flat.insert("artifact_id".into(), json!(id));
    Ok(Value::Object(flat))
}

/// `augment` arrives as `{id, merge?, augment: {prompt, params, …}}` so the
/// augmentation's own fields never collide with the document's top-level
/// fields (e.g. both would otherwise fight over `params`). `augment::Args` is
/// flat and reads `id` + `merge` alongside the augmentation fields; lift the
/// nested object and carry `id`/`merge` into it.
fn flatten_augment_args(args: &Value) -> Result<Value> {
    let id = flatten_id(
        args,
        "augment",
        "doc(action=\"augment\") requires 'id'",
        "e.g. doc(action=\"augment\", id=\"<key>\", augment={prompt: \"…\"})",
    )?;
    let mut flat = match args.get("augment") {
        Some(Value::Object(m)) => m.clone(),
        _ => {
            return Err(LibrarianRecoverableError::with_hint(
                "doc(action=\"augment\") requires an `augment` object",
                "augment={prompt: \"…\", params: {…}, …}",
            ))
        }
    };
    flat.insert("id".into(), json!(id));
    if let Some(merge) = args.get("merge") {
        flat.insert("merge".into(), merge.clone());
    }
    Ok(Value::Object(flat))
}

/// `event_list` says `id`; `timeline::Args` reads `artifact_id`. Copy, don't rename the
/// module's field — internals keep their names.
fn id_as_artifact_id(args: &Value) -> Value {
    let mut a = args.clone();
    if let (Some(id), Some(obj)) = (args.get("id").cloned(), a.as_object_mut()) {
        obj.entry("artifact_id").or_insert(id);
    }
    a
}

/// Refuse a malformed WRITE call with its own corrected-call error, before anything can write.
///
/// `LibrarianAdapter::call` runs the worktree write guard for every call that can write, and it
/// runs THIS first, so a call that fails argument validation gets the tool's validation error
/// ("requires 'id' and 'new_rel_path'", with its `e.g.` hint) instead of "Write blocked". Such a
/// call cannot write: each arm below is the same pure parse `call` begins with, and `call`
/// refuses at that parse on exactly the inputs this refuses on.
///
/// Read actions and unknown actions return `Ok(())`: they are not guarded, and an unknown action
/// is answered by `call`'s own fallback arm.
///
/// docs/issues/archive/2026-10-06-the-worktree-write-guard-keys-on-the-doc-action-name-and-refuses-previews-and-malformed-calls.md
pub(crate) fn preflight(args: &Value) -> Result<()> {
    match args["action"].as_str() {
        Some("create") => super::create::preflight(args),
        Some("update") => super::update::preflight(args),
        Some("move") => super::mv::preflight(args),
        Some("delete") => super::delete::preflight(args),
        Some("graft") => super::graft::preflight(args),
        Some("link") => super::link::preflight(args),
        Some("append_entry") => super::append_entry::preflight(args),
        Some("update_entry") => super::update_entry::preflight(args),
        Some("rekey_prefix") => super::rekey_prefix::preflight(args),
        Some("event_create") => super::event_create::preflight(&flatten_event_args(args)?),
        Some("augment") => super::augment::preflight(&flatten_augment_args(args)?),
        _ => Ok(()),
    }
}

/// The full list of actions `doc` accepts, read once from its own schema enum: the door, the
/// MCP call path and `codescout py` all accept every one of them.
/// See [`super::schema_actions`] for why the enum is the source.
pub(crate) fn callable_actions() -> &'static [String] {
    static ACTIONS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    ACTIONS.get_or_init(|| super::schema_actions(&Artifact.input_schema()))
}

/// True when `action` is not one of the actions `doc` accepts: `call` refuses it before any
/// dispatch arm runs, so it cannot write, and `LibrarianAdapter::is_write` says so.
/// See [`super::action_is_unknown`].
/// docs/issues/archive/2026-11-08-unknown-doc-action-is-refused-as-a-read-only-write.md
pub(crate) fn is_unknown_action(action: &str) -> bool {
    super::action_is_unknown(callable_actions(), action)
}

/// The answer to an action `doc` does not accept.
fn unknown_action_error(action: &str) -> anyhow::Error {
    super::unknown_action_error(action, callable_actions())
}

/// Refuse `dry_run=true`, which `doc` does not implement and would otherwise drop.
///
/// `doc`'s root object is lenient about undeclared keys on purpose: the dispatcher hands one
/// argument blob to every action, so the root type cannot be `deny_unknown_fields` (see
/// `every_schema_object_promising_to_refuse_unknown_keys_actually_refuses`). Most dropped keys
/// are harmless. This one is not: `dry_run` is a real parameter of
/// `librarian(action="merge_worktree")`, a caller who knows it has every reason to send it, and
/// on `doc(action="update")` it was ignored and the write happened. Same shape as `grep`'s
/// `refuse_native_keys_that_change_the_result`: refuse the one named key whose silent drop makes
/// the caller believe something that is false.
///
/// Only `true` is refused: `false` asks for what `doc` does anyway. Bug
/// `b284cd70c19eee0f`.
fn refuse_dry_run(action: &str, args: &Value) -> Result<()> {
    let asked = match args.get("dry_run") {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => s.eq_ignore_ascii_case("true"),
        _ => false,
    };
    if !asked {
        return Ok(());
    }
    Err(LibrarianRecoverableError::with_hint(
        format!("'dry_run' is not a parameter of doc — doc(action=\"{action}\") was not run"),
        "doc has no dry-run mode. `delete`, `graft` and `rekey_prefix` preview by default and apply \
         only with force=true; `move` applies at once; `update` applies at once and refuses a body \
         shrink of more than half unless force=true. To preview an update, read the target with \
         doc(action=\"get\") first. Nothing was changed.",
    ))
}

/// The artifact a `doc` write acts on, for the writes whose RESULT says nothing about where
/// they wrote. `None` for every other call.
///
/// Why a result needs to say it: `LibrarianAdapter::relevant_guide_topic` chooses the guide
/// from the RESULT, and chooses `tracker-conventions` only when the result names a path under
/// `docs/issues/` or `docs/trackers/`. `append_entry`, `update_entry`, `augment` and `link`
/// answer `{id, ...}` or the bare `"ok"` and nothing else, so a write to a tracker never
/// reached the guide section written for it (`serves: doc.append_entry(path~docs/trackers/)`
/// and its kin could not be chosen). `move` is not here: it already returns
/// `old_abs_path`/`new_abs_path`, which `names_path_containing` reads.
///
/// **`update` is NOT here, deliberately, and neither is any status change.** An `update` that
/// changes `status` was named in the first cut of this routing and measured to delay the
/// anti-wipe warnings: the engine ships ONE topic per call and stops at the first that ships
/// something (`emit_guide_sections`), so a bug close, then a tracker archive, then a body
/// edit delivered `librarian` § *Choosing a mode* / § *The shrink guard* only AFTER the third
/// call had run; and in the anonymous tier (no session identity, so the destructive gate
/// holds nothing) a forced status update ran unheld and the next forced wholesale
/// `patch.body` ran without the warning. Safety outranks reachability, so every `update`
/// keeps routing to `librarian` and the sections only a status change needs stay waived.
///
/// **A `link` names the row whose FILE it wrote.** A plain link writes only a catalog edge on
/// its source (so: the source, through the worktree overlay like every other write). A
/// `supersedes` link writes the DESTINATION's frontmatter (`status: superseded`,
/// `link.rs`), and that is the file that changed, so that is the one named. Both ends go
/// through the worktree overlay: `link::call` resolves the destination with
/// `resolve_write_target` before writing it, so from a worktree session the file written (and
/// named) is the destination's shadow.
///
/// docs/trackers/ledgers/bugs/2026-11-22-tracker-conventions-sections-that-a-write-needs-are-declared.md
struct NamedTarget {
    /// The id the caller passed; `name_the_target` resolves it through the worktree overlay
    /// (`peek_write_target`) before naming it.
    id: String,
}

fn write_target_id(ctx: &ToolContext, action: &str, args: &Value) -> Option<NamedTarget> {
    let key = match action {
        "append_entry" | "update_entry" | "augment" => "id",
        "link"
            if args
                .get("rel")
                .and_then(Value::as_str)
                .is_some_and(crate::librarian::catalog::link_text::is_superseding) =>
        {
            "dst_id"
        }
        "link" => "src_id",
        _ => return None,
    };
    // E6b-R26: with the write gate open, an action that has a derived arm names its own result,
    // and its `id` is the text the caller typed, which the overlay cannot resolve.
    if super::doc_ref::DERIVED_WRITE_ACTIONS.contains(&action)
        && matches!(super::derived_writes_open(ctx), Ok(Some(_)))
    {
        return None;
    }
    args.get(key)
        .and_then(Value::as_str)
        .map(|id| NamedTarget { id: id.to_string() })
}

/// Put the path of the artifact a write LANDED ON on its result, so the guide router can read
/// it. `target` is the id the caller passed; the path named is the one
/// [`super::worktree::peek_write_target`] says the write reached, which
/// in a worktree session is the overlay shadow, not the main-checkout file the caller's id
/// points at (naming the latter would send an agent to read a file the write never touched).
///
/// A bare string answer (`augment`, `link` answer `"ok"`) is promoted to `{"status": ...}` to
/// hold the path, the same promotion `annotate_write_path` makes for every other write
/// (`docs/trackers/ledgers/adr/2026-11-23-a-write-response-names-the-path-it-wrote.md`, amended 2026-10-17).
/// Only when the id resolves and the result names no path of its own: a failed lookup leaves
/// the result exactly as the tool returned it. The path is named twice, `abs_path` and the
/// path relative to the first managed root that holds the file (`root_and_rel_path`), which in
/// an ordinary session is the git root (omitted when no managed root holds the file). On the
/// derived path it is named by `key` and `rel_path` instead, with the 16-hex `id` where the key
/// cannot address the file, and a ledger `artifact_id` follows the reference rule
/// (`super::written_names`, E4c2-R3, R6).
///
/// The catalog lock is taken again here, after the write. A `merge_worktree` or abandon that
/// lands in that window makes the result name the main row's path, or none: cosmetic, the
/// answer is advisory and routing does not depend on which of the two it names.
fn name_the_target(ctx: &ToolContext, target: Option<&NamedTarget>, mut out: Value) -> Value {
    let Some(target) = target else { return out };
    let landed = {
        let cat = ctx.catalog.lock();
        let Ok(landed_id) = super::worktree::peek_write_target(&cat, ctx, &target.id) else {
            return out;
        };
        match crate::librarian::catalog::artifact::get(&cat, &landed_id) {
            Ok(Some(row)) => (landed_id, row.abs_path),
            _ => return out,
        }
    };
    let (landed_id, landed) = landed;
    if let Some(status) = out.as_str() {
        out = json!({ "status": status });
    }
    let Some(obj) = out.as_object_mut() else {
        return out;
    };
    // A worktree session's write to a main-checkout id lands on the overlay shadow, a row with
    // another id: say which id the caller passed, so the id some answers carry
    // (`artifact_id`, `id`) is not read as the one that was asked for.
    if landed_id != target.id && !obj.contains_key("requested_id") {
        obj.insert("requested_id".to_string(), json!(target.id));
    }
    let names_no_path = !(obj.contains_key("abs_path") || obj.contains_key("rel_path"));
    // On the derived path the file is named by `key` and `rel_path`, never `abs_path`, and the
    // ledger `artifact_id` (`append_entry`, `update_entry`) goes where the key addresses the file
    // (E4c2-R3, R6). The `id` of an `append_entry` answer is the entry token and stays. A
    // `supersedes` link has already named its destination, the file it wrote, in `superseded`:
    // those names are taken, so the key's holders are counted once per write.
    if names_no_path || obj.contains_key("artifact_id") {
        if let Some(project) = super::derived_checkout_for_result(ctx) {
            let names = names_of_superseded(obj)
                .or_else(|| super::written_names(ctx, project, &landed, false));
            if let Some(names) = names {
                if names_no_path {
                    obj.insert("key".to_string(), json!(names.key));
                    obj.insert("rel_path".to_string(), json!(names.rel_path));
                    // Where the key cannot address the file, the answer names it by its
                    // 16-hex id too; a ledger `artifact_id` already does, and an entry
                    // token holds `id` (E4c2-R3).
                    if names.needs_id && !obj.contains_key("artifact_id") && !obj.contains_key("id")
                    {
                        obj.insert("id".to_string(), json!(landed_id));
                    }
                }
                if !names.needs_id {
                    obj.remove("artifact_id");
                }
                return out;
            }
        }
    }
    if names_no_path {
        obj.insert(
            "abs_path".to_string(),
            json!(crate::util::fs::to_forward_slash(&landed)),
        );
        // Beside it, the path below the first managed root that holds the file (E4c1-R3, R5), so
        // a result keeps a location once `abs_path` goes. A path no managed root holds has none
        // to give.
        if let Some((_, rel)) = super::written_location(ctx, &landed) {
            obj.insert("rel_path".to_string(), json!(rel));
        }
    }
    out
}

/// The names a `supersedes` link's answer already gives the destination it wrote, in its
/// `superseded` object (`link::call` applies the reference rule there): its `key`, its `rel_path`,
/// and whether it kept `id`. `None` for any other answer, or one whose `superseded` names no
/// `rel_path` (the old path).
fn names_of_superseded(
    obj: &serde_json::Map<String, Value>,
) -> Option<super::derived_read::DocNames> {
    let superseded = obj.get("superseded")?.as_object()?;
    let rel_path = superseded.get("rel_path")?.as_str()?.to_owned();
    Some(super::derived_read::DocNames {
        key: superseded
            .get("key")
            .and_then(Value::as_str)
            .map(str::to_owned),
        rel_path,
        needs_id: superseded.contains_key("id"),
    })
}

pub struct Artifact;

#[async_trait]
impl Tool for Artifact {
    fn name(&self) -> &'static str {
        "doc"
    }

    fn description(&self) -> &'static str {
        "Document catalog: find/get/create/update/move/delete markdown documents (specs, plans, ADRs, trackers, bug files) with YAML frontmatter, plus their events, augmentations and entries. Defaults: scope=project; archived/superseded hidden unless the filter constrains status; kind/status shortcuts AND with filter. Trackers are kind=tracker documents that may carry an augmentation (persistent prompt + params) — call librarian(tracker_design) before creating one. Entries: append_entry assigns the next PREFIX-N id atomically: a params row with entry_collection, prose without. Both write the `## PREFIX-N — title` section from anchor_heading+title+body, required with entry_collection. update_entry patches ONE row in place; patch={params:…} would replace the whole array (RFC 7396). rekey_prefix renames a PREFIX-N namespace (params ids, schema pattern, headings, citation rows), dry-run by default. Events: event_create appends an immutable record (kind inside the `event` object); event_list reads them newest-first. augment attaches or replaces the augmentation — merge=false (default) overwrites it wholesale, so fields you omit silently reset, merge=true patches only what you pass; gather collects refresh context without writing (write back with update, commit_refresh=true); list_stale lists augmentations older than threshold_hours. graph walks links; link adds a manual rel; graft folds one row's history into another; state_at shows a document as of a commit or timestamp."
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
                    "enum": ["find", "get", "create", "update", "move", "delete", "graft", "link", "graph", "state_at", "append_entry", "update_entry", "rekey_prefix", "event_create", "event_list", "augment", "gather", "list_stale"],
                    "description": "Operation to perform. get = read a document."
                },
                "filter": {
                    "type": "object",
                    "description": "find: filter AST. Compose with {\"and\":[...]}, {\"or\":[...]}, {\"not\":{...}}. Leaf format: {\"field_name\": {\"op\": value}}, e.g. {\"rel_path\": {\"contains\": \"docs/trackers\"}}, {\"kind\": {\"eq\": \"spec\"}}, {\"tags\": {\"in\": [\"foo\",\"bar\"]}}. Ops: eq ne in nin gt lt gte lte contains prefix. contains = substring (strings) / membership (tags, owners); prefix = starts-with. rel_path is repo-relative (docs/trackers, not /abs/path); its gt/lt/gte/lte are refused."
                },
                "kind": {
                    "type": "string",
                    "description": "find: shortcut eq-filter on kind. create: artifact kind (spec/plan/adr/tracker/...)"
                },
                "status": {
                    "type": "string",
                    "description": "find: shortcut eq-filter on status (disables archived-hide). create/update: set status."
                },
                "topic": {
                    "type": "string",
                    "description": "create/update: semantic topic used by librarian(action=\"context\") grouping. NOT filterable via find."
                },
                "time_scope": {
                    "type": "string",
                    "description": "create/update: temporal scope tag written to frontmatter + catalog (e.g. '2026-W25', a date, or 'dated_snapshot'). Filterable via find."
                },
                "extra": {
                    "type": "object",
                    "description": "create/update: custom frontmatter keys (e.g. {\"origin_session_id\":\"abc\",\"branch\":\"x\"}). Written verbatim to YAML and round-trip-safe across updates; surfaced by get as `extra`. NOT catalog-indexed — NOT filterable via find. On update, each key is upserted; a null value deletes it; omitted keys are preserved."
                },
                "semantic": {
                    "type": "string",
                    "description": "find: natural-language query for semantic search (requires embedder). Hits are CHUNK-grain: each item carries `matched` (line range, enclosing entry token, bounded snippet), so a hit names the entry that matched, not the file's head. Up to 2 chunks per artifact, so ONE DOCUMENT CAN APPEAR TWICE with different `matched` spans; `hints.cap_suppressed` counts the rest."
                },
                "scope": {
                    "type": "string",
                    "enum": ["project", "repo", "umbrella", "all"],
                    "default": "project",
                    "description": "find/list_stale: project (default), repo, umbrella, or all."
                },
                "augmented": {
                    "type": "boolean",
                    "description": "find: filter to augmented (true) or non-augmented (false) artifacts"
                },
                "include_archived": {
                    "type": "boolean",
                    "default": false,
                    "description": "find: include archived and superseded rows, which the default scope hides."
                },
                "limit": {
                    "type": "integer",
                    "default": 50,
                    "maximum": 500,
                    "description": "find: max rows (default 50, max 500). event_list: max events (default 50). list_stale: max documents (default 10, max 50)."
                },
                "offset": {
                    "type": "integer",
                    "default": 0,
                    "maximum": 100000,
                    "description": "find: rows to skip for paging (default 0)."
                },
                "id": {
                    "type": "string",
                    "description": "get/update/move/delete/graph/state_at/append_entry/update_entry/rekey_prefix/event_create/event_list/gather/augment: key, [[key]] or 16-hex id. No path: find(rel_path=…) returns it."
                },
                "threshold_hours": {
                    "type": "integer",
                    "default": 24,
                    "description": "list_stale: hours since last refresh to count as stale (default 24)."
                },
                "include_links": { "type": "boolean", "default": false, "description": "get: include link edges" },
                "links_direction": {
                    "type": "string",
                    "enum": ["out", "in", "both"],
                    "description": "get: filter links by direction (default: both)"
                },
                "links_rel": { "type": "string", "description": "get: filter links to this rel type" },
                "include_observations": {
                    "type": "boolean",
                    "default": false,
                    "description": "get: include observation rows recorded against the document (default false)."
                },
                "full": { "type": "boolean", "default": false, "description": "get: include full body" },
                "heading": { "type": "string", "description": "get: fetch one section by heading" },
                "occurrence": { "type": "integer", "minimum": 1, "description": "get: 1-indexed selector when `heading` matches several sections. Omitted, an ambiguous heading returns body_meta.heading_ambiguous naming each match's line." },
                "headings": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "get: fetch multiple sections by heading"
                },
                "entry_filter": {
                    "type": "object",
                    "description": "get: filter AST (same shape as find's `filter`) applied to a collection readme's entries, or to the params rows its augmentation's entry_collection names; returns matches as `entries` + `entry_total`. e.g. {\"and\":[{\"status\":{\"eq\":\"open\"}}]}"
                },
                "start_line": { "type": "integer", "description": "get: 1-indexed FILE line to start at" },
                "end_line": { "type": "integer", "description": "get: 1-indexed inclusive FILE end line" },
                "new_rel_path": { "type": "string", "description": "move: destination path relative to repo root (e.g. 'docs/archive/foo.md'). Parent directories are created automatically. Fails if destination already exists. NOTE: a move MINTS A NEW ID (id = sha256(abs_path)); the artifact's events, links, observations and augmentation are grafted onto it and the old row is dropped. The response carries `id` (new), `previous_id`, `id_changed` and `history_grafted` — read the new id from there, re-point the listed citations, and never reuse a cached id across a move." },
                "rel_path": { "type": "string", "description": "create: relative path for new file, e.g. 'docs/plans/my-plan.md' — relative to repo root, and NOT including the repo name (use the `repo` field for that). Also accepted on find as a shorthand, where it is lifted to filter={\"rel_path\": {\"contains\": <value>}} and the lift is reported under `corrections`." },
                "collection": { "type": "string", "description": "create: a lifecycle collection's key; makes an entry in it (kind = entry kind, no rel_path)" },
                "repo": { "type": "string", "description": "create: workspace root name (git repo basename). Omit to infer from active project — rel_path is then treated as project-relative and the subdir prefix is prepended automatically." },
                "title": { "type": "string", "description": "create: artifact title. append_entry: the new entry's title — with `body` + `anchor_heading`, the server writes the section itself." },
                "body": { "type": "string", "description": "create: markdown body. append_entry: the new entry's section body — see `anchor_heading`." },
                "owners": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "create/update: owner list"
                },
                "tags": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "create/update: tag list"
                },
                "augment": {
                    "type": "object",
                    "description": "augment: attach or replace a persistent prompt + params on any artifact (merge=false, default) or patch only the fields you provide (merge=true — see the top-level `merge` property). create: attach the augmentation atomically, so a tracker needs no follow-up call. Fields below are augment's own — see that action's own field descriptions for what each means. Unknown keys are REJECTED, not ignored — a typo here fails loudly rather than silently dropping the field.",
                    "properties": {
                        "prompt": {
                            "type": "string",
                            "description": "Required when merge=false (create/replace). Not required when merge=true — a merge call may patch only params/render_template/etc. and leave the existing prompt untouched. Persistent instruction: what to maintain and how to format it."
                        },
                        "params": {
                            "type": "object",
                            "description": "The data params payload on the augmentation row. On merge=false (default — create/replace), fully replaces existing params. On merge=true, RFC 7396 merge-patched into existing params. NOT gather config — gather behavior is controlled by gather_from/format/max_tokens fields written into the params payload itself by callers that need them."
                        },
                        "params_path": {
                            "type": "string",
                            "description": "Filesystem path to a JSON file holding the params payload, read server-side (absolute path recommended). Mutually exclusive with params. Use when params are too large to pass inline (≳9 KB) — see get_guide(\"librarian\") § Augmentation Lifecycle."
                        },
                        "render_template": {
                            "type": "string",
                            "description": "Optional MiniJinja template projecting `params` into a markdown snippet rendered into librarian_context output. Decouples live state from prose body."
                        },
                        "params_schema": {
                            "type": "object",
                            "description": "Optional JSON Schema validating params on every merge. Initial params are also validated."
                        },
                        "entry_collection": {
                            "type": "string",
                            "description": "Names the params array whose objects are this tracker's filterable entry rows (e.g. \"failures\"). Enables doc(get, entry_filter=...)."
                        },
                        "append_mode": {
                            "type": "boolean",
                            "default": false,
                            "description": "When true, artifact_update prepends a new dated section instead of replacing the body. Prompt should instruct the LLM to write only the new delta block."
                        },
                        "history_cap": {
                            "type": "integer",
                            "minimum": 1,
                            "description": "Max number of dated ## YYYY-MM-DD sections to retain. Oldest sections beyond cap are dropped on each append."
                        }
                    },
                    "additionalProperties": false
                },
                "merge": {
                    "type": "boolean",
                    "description": "augment: when true, patch only the fields you provide onto the existing augmentation: params is RFC 7396 merge-patched, any sibling field you pass is overlaid, omitted fields are preserved. prompt is not required. Requires an existing augmentation."
                },
                "patch": {
                    "type": "object",
                    "description": "update: the fields to change. Accepted keys: status, title, owners, tags, topic, time_scope, extra, body, body_edits, params (any other key returns RecoverableError). Top-level status/title/owners/tags/topic/time_scope/extra are lifted into patch automatically and reported under `corrections`; an update that changes nothing is refused. Body editing — three modes: (1) `body_edits: [{heading, action, content?|old_string+new_string?, at?, occurrence?, replace_all?, include_subsections?}]` for surgical per-section edits — edit_file's heading items, including its action semantics and occurrence rule — every item needs `heading` (no text-only items); applied atomically, RECOMMENDED for tracker maintenance; `heading` also takes `\"^\"` for the PREAMBLE (action `edit` only); (2) `body` for total overwrite, gated by the 50% shrink guard unless `force=true` is passed at top level; (3) frontmatter-only changes via status/title/owners/tags/topic/time_scope. `body` and `body_edits` are mutually exclusive. `params` is RFC 7396 merge-patched into the augmentation params — arrays are REPLACED whole, so use update_entry to change one row. A body mutation records a `field_patch` event (payload.field=body) unless the checkout opted in."
                },
                "force": {
                    "type": "boolean",
                    "default": false,
                    "description": "update/delete/graft/rekey_prefix: apply rather than preview. update — bypass the body-shrink guard, required when a body write would cut the file by >50% in bytes or lines; see get_guide(\"librarian\") § Body Editing Surfaces. delete, graft and rekey_prefix are DRY RUNS by default and return what WOULD change: delete cascades to the augmentation, events, links and observations (catalog-only — the file is git-restorable, these are not), graft DELETES from_id, and rekey_prefix rewrites the ledger's markdown as well as its catalog rows. Default false."
                },
                "commit_refresh": {
                    "type": "boolean",
                    "description": "update: atomically record a completed refresh cycle"
                },
                "src_id": { "type": "string", "description": "link: source key or id" },
                "dst_id": { "type": "string", "description": "link: destination key or id" },
                "from_id": { "type": "string", "description": "graft: id of the row whose history is folded in. This row is DELETED by the call — its events, links, observations and augmentation move to `into_id` first." },
                "into_id": { "type": "string", "description": "graft: id of the surviving row that absorbs `from_id`'s history. Both ids are REQUIRED; graft is refused if either is unknown or the two are equal." },
                "rel": { "type": "string", "description": "link: relation type (supersedes, implements, ...)" },
                "depth": {
                    "type": "integer",
                    "minimum": 1,
                    "maximum": 3,
                    "description": "graph: BFS depth (1–3)"
                },
                "rels": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "graph: filter edges to these rel types"
                },
                "include_events": {
                    "type": "boolean",
                    "default": false,
                    "description": "graph: also walk event and source nodes via event_edges"
                },
                "commit": { "type": "string", "description": "state_at: git commit hash as time-travel cutoff" },
                "timestamp": {
                    "type": "integer",
                    "format": "int64",
                    "description": "state_at: unix epoch ms as time-travel cutoff"
                },
                "entry_collection": {
                    "type": "string",
                    "description": "append_entry/update_entry: the augmentation's entry_collection array to write into (must match the artifact's declared entry_collection). append_entry writes the params row and the `## PREFIX-N — <title>` section together, so `title`, `body` and `anchor_heading` are required. OMIT it for a PROSE ledger (entries live only as body sections): pass the same three to have the section written, or none to only reserve the id. Required for update_entry."
                },
                "entry_id": {
                    "type": "string",
                    "description": "update_entry: the id of the entry to patch (e.g. 'T-7'), or the `key` of a row with no `id`. An unknown one is refused with the list that exists, never a silent no-op."
                },
                "fields": {
                    "type": "object",
                    "description": "update_entry: fields to set on that one entry, merged shallowly; a null value deletes the key. Every other entry, and every field this patch does not name, is left untouched. NOTE the asymmetry with append_entry, which takes `entry` (a whole new row) — this action takes `fields` (the subset to change); passing `entry` here is refused rather than silently ignored. An empty patch is refused too. `id` is rejected — entry ids key entry_cite rows, so re-keying one HERE would strand its citations. Use `rekey_prefix`, which moves the citations with the id."
                },
                "from": {
                    "type": "string",
                    "description": "rekey_prefix: the prefix to move away from, e.g. 'T'. Only exact <from>-<digits> tokens move; 'TX-1' under from='T' is a different namespace."
                },
                "to": {
                    "type": "string",
                    "description": "rekey_prefix: the new prefix, e.g. 'SRI'. Must be free and 1-3 uppercase letters (the token grammar is [A-Z]{1,3}-\\d+); either failure is refused."
                },
                "id_prefix": {
                    "type": "string",
                    "description": "append_entry: id prefix — the assigned id is `<id_prefix>-<next integer>`, computed from the live max across the params entries, the ids the body already claims (headings / index rows) and the frontmatter high-water mark, so a body that ran ahead of params cannot be reissued. 1-3 uppercase letters, else refused. Response carries a `warning` when params lags the body."
                },
                "entry": {
                    "type": "object",
                    "description": "append_entry: the new entry's fields, excluding `id` — the server assigns and overwrites `id`"
                },
                "cites": {
                    "type": "array",
                    "items": {"type": "string"},
                    "description": "append_entry: citations (16-hex id, `<slug>:<local>`, or unique rel_path), each written into the entry as grammar text and recorded as an edge. Unresolvable, ambiguous or shared-key refs abort the call; refs into another repository need its committed name."
                },
                "anchor_heading": {
                    "type": "string",
                    "description": "append_entry: pass with `title` + `body` (all three or none; a partial set is refused naming what is missing; a params call needs all three) and the server writes `## <ID> — <title>` itself, before this heading, in the same write that records the high-water mark. Must name a heading that exists verbatim; a bad anchor writes nothing at all. Why prefer it over reserving an id: get_guide(\"tracker-conventions\") § Entry ids."
                },
                "index_row": { "type": "string", "description": "append_entry: index-table row, written in the SAME file write as the section; `{id}` becomes the allocated id. Needs an anchor: `index_after_line` per call, or a `snapshot_anchor` declared on the artifact — then pass this alone and the row lands at the block's TAIL. Neither is refused by name." },
                "index_after_line": { "type": "string", "description": "append_entry: line to insert `index_row` after — FIRST match, whitespace-trimmed, so a non-unique line places the row in the WRONG table. A line that does not exist writes nothing and allocates no id. Optional when `snapshot_anchor` is declared, and wins over it. Refused without `index_row`." },
                "event": {
                    "type": "object",
                    "description": "event_create: the event to append — an immutable record anchored to git, distinct from a field patch. `kind` lives inside this object so it never shares a key with the document `kind`.",
                    "required": ["kind", "payload"],
                    "additionalProperties": false,
                    "properties": {
                        "kind": {
                            "type": "string",
                            "enum": super::event_create::ALLOWED_KINDS,
                            "description": "event kind"
                        },
                        "payload": {
                            "type": "object",
                            "description": format!("event payload (a JSON object). {}", super::event_create::payload_requirements_sentence())
                        },
                        "author": { "type": "string", "description": "event author" },
                        "anchor_commit": { "type": "string", "description": "git commit to anchor the event to" },
                        "head_commit": { "type": "string", "description": "HEAD commit at write time — pass it explicitly when the task produces no commit of its own" },
                        "parent_event_id": { "type": "string", "description": "parent event id for threading" },
                        "resolves_intent_event_id": { "type": "string", "description": "intent event id this verdict resolves" },
                        "also_mutates": { "type": "array", "items": { "type": "string" }, "description": "additional documents mutated by this event, each a key or 16-hex id" },
                        "source": {
                            "type": "object",
                            "description": "external signal source",
                            "properties": { "uri": { "type": "string" }, "kind": { "type": "string" }, "payload": {} },
                            "required": ["uri", "kind"],
                            "additionalProperties": false
                        }
                    }
                },
                "kinds": { "type": "array", "items": { "type": "string" }, "description": "event_list: filter to these event kinds" },
                "since": { "type": "integer", "format": "int64", "description": "event_list: return events after this ms epoch" },
                "until": { "type": "integer", "format": "int64", "description": "event_list: return events before this ms epoch" }
            }
        })
    }

    async fn call(&self, ctx: &ToolContext, mut args: Value) -> Result<Value> {
        let action = args["action"]
            .as_str()
            .ok_or_else(|| super::action_required_error(callable_actions()))?
            .to_string();
        let action = action.as_str();
        if is_unknown_action(action) {
            return Err(unknown_action_error(action));
        }
        // Before anything is stamped or dispatched: a refused call must leave no trace.
        refuse_dry_run(action, &args)?;
        // A key (`conventions`, `[[conventions]]`) in the `id`/`src_id`/`dst_id` the action reads
        // becomes the document's id here, so `write_target_id`, the flatteners and every verb below
        // read ids only. Before the audit stamp, so a refused key leaves no trace; the catalog lock
        // is not held past it.
        super::doc_ref::resolve_doc_refs(ctx, &mut args)?;
        // E6b-R22, R27: every document write of an opted-in checkout, on both arms, holds the
        // checkout write lock of its git root for the rest of the call, after the route's project
        // lock and before the catalog. A read takes none, and so does a write whose opt-in cannot
        // be read. No `doc` verb calls this from inside another, so it is never taken twice.
        let _checkout = if crate::librarian::adapter::librarian_call_is_write("doc", &args) {
            match super::derived_checkout(ctx) {
                Ok(Some(project)) => Some(
                    crate::agent::acquire_checkout_lock(
                        &project.git_root,
                        std::time::Duration::from_secs(ctx.write_lock_timeout_secs),
                        &format!("doc.{action}"),
                    )
                    .await?,
                ),
                _ => None,
            }
        } else {
            None
        };
        // Best-effort: identity enrichment must never fail a tool call; a failed
        // stamp degrades the row to verb=NULL, which audit_log surfaces honestly.
        if let Err(e) = ctx.catalog.lock().set_audit_verb(&format!("doc.{action}")) {
            tracing::warn!("audit verb stamp failed: {e}");
        }
        // Taken before `args` moves into an arm: which artifact will this call write?
        let target = write_target_id(ctx, action, &args);
        let out = match action {
            "find" => super::find::call(ctx, args).await,
            "get" => super::get::call(ctx, args).await,
            "create" => super::create::call(ctx, args).await,
            "update" => super::update::call(ctx, args).await,
            "move" => super::mv::call(ctx, args).await,
            "delete" => super::delete::call(ctx, args).await,
            "graft" => super::graft::call(ctx, args).await,
            "link" => super::link::call(ctx, args).await,
            "graph" => super::graph::call(ctx, args).await,
            "state_at" => super::state_at::call(ctx, args).await,
            "append_entry" => super::append_entry::call(ctx, args).await,
            "update_entry" => super::update_entry::call(ctx, args).await,
            "rekey_prefix" => super::rekey_prefix::call(ctx, args).await,
            "event_create" => super::event_create::call(ctx, flatten_event_args(&args)?).await,
            "event_list" => super::timeline::call(ctx, id_as_artifact_id(&args)).await,
            "augment" => super::augment::call(ctx, flatten_augment_args(&args)?).await,
            "gather" => super::refresh::call(ctx, args).await,
            "list_stale" => super::refresh_stale::call(ctx, args).await,
            other => Err(unknown_action_error(other)),
        };
        out.map(|v| name_the_target(ctx, target.as_ref(), v))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::librarian::catalog::Catalog;
    use crate::librarian::tools::TestToolContextBuilder;

    fn mk_ctx() -> ToolContext {
        TestToolContextBuilder::new(Catalog::open_in_memory().unwrap()).build()
    }

    /// The path a write names is the file it LANDED ON, not the one the caller's id points at.
    ///
    /// In a worktree session a write to a main-checkout artifact lands on its overlay shadow:
    /// `resolve_write_target` forks it and the write goes there. The first cut of
    /// `name_the_target` read `args["id"]` before dispatch, so every one of these answered
    /// `{"abs_path": "/repo/docs/trackers/t.md"}` — the MAIN file, which the write never
    /// touched — while the row that changed sat at `/repo/.worktrees/feat/docs/trackers/t.md`.
    /// An agent reading that path would look at the wrong file or conclude its write was lost.
    ///
    /// One case per action, each on a FRESH context so no earlier write has already forked the
    /// shadow (the first write must name the shadow it is about to create, not the main file
    /// the shadow did not yet exist for); a non-worktree control per action proves the same
    /// code still names the artifact itself. `append_entry` has no case here: it writes the
    /// entry into the ledger's markdown, so a case needs a real file this fixture's `/repo/...`
    /// paths lack, and a worktree session cannot allocate an id at all.
    /// Mutation sites: `write_target_id` keys,
    /// `name_the_target`'s `peek_write_target` call.
    /// docs/trackers/ledgers/bugs/2026-11-22-tracker-conventions-sections-that-a-write-needs-are-declared.md
    #[tokio::test]
    async fn a_write_names_the_row_it_landed_on_in_a_worktree_session_and_the_artifact_otherwise() {
        use crate::librarian::catalog::artifact::{upsert, TestArtifactRowBuilder};
        use crate::librarian::tools::worktree::test_support::{seed_main_tracker, wt_ctx};
        const MAIN: &str = "/repo/docs/trackers/t.md";
        const SHADOW: &str = "/repo/.worktrees/feat/docs/trackers/t.md";

        type BuildArgs = fn(&str, &str) -> Value;
        let cases: [(&str, BuildArgs); 3] = [
            ("update_entry", |id, _| {
                json!({"action": "update_entry", "id": id, "entry_collection": "items",
                       "entry_id": "F-1", "fields": {"t": "b"}})
            }),
            ("augment", |id, _| {
                json!({"action": "augment", "id": id, "merge": true,
                       "augment": {"params": {"note": "x"}}})
            }),
            (
                "link",
                |id, dst| json!({"action": "link", "src_id": id, "dst_id": dst, "rel": "implements"}),
            ),
        ];
        for (action, build) in cases {
            for worktree in [true, false] {
                let ctx = if worktree {
                    wt_ctx(Catalog::open_in_memory().unwrap())
                } else {
                    mk_ctx()
                };
                let (id, dst) = {
                    let cat = ctx.catalog.lock();
                    let id = if worktree {
                        seed_main_tracker(&cat)
                    } else {
                        // The same tracker, in a session that is not a worktree.
                        let id =
                            crate::librarian::ids::artifact_id_from_abs(std::path::Path::new(MAIN));
                        upsert(
                            &cat,
                            &TestArtifactRowBuilder::new(&id)
                                .with_abs_path(MAIN)
                                .with_kind("tracker")
                                .build(),
                        )
                        .unwrap();
                        crate::librarian::catalog::augmentation::upsert(
                            &cat,
                            &crate::librarian::catalog::augmentation::AugmentationRow {
                                artifact_id: id.clone(),
                                prompt: "p".into(),
                                params: r#"{"items":[{"id":"F-1","t":"a"}],"note":"base"}"#.into(),
                                last_refreshed_at: None,
                                refresh_count: 0,
                                created_at: "2026-01-01T00:00:00.000Z".into(),
                                updated_at: "2026-01-01T00:00:00.000Z".into(),
                                render_template: None,
                                params_schema: None,
                                append_mode: false,
                                history_cap: None,
                                entry_collection: Some("items".into()),
                                refreshed_at_commit: None,
                            },
                        )
                        .unwrap();
                        id
                    };
                    let dst = crate::librarian::ids::artifact_id_from_abs(std::path::Path::new(
                        "/repo/docs/specs/other.md",
                    ));
                    upsert(
                        &cat,
                        &TestArtifactRowBuilder::new(&dst)
                            .with_abs_path("/repo/docs/specs/other.md")
                            .with_kind("spec")
                            .build(),
                    )
                    .unwrap();
                    (id, dst)
                };
                let out = Artifact
                    .call(&ctx, build(&id, &dst))
                    .await
                    .unwrap_or_else(|e| panic!("{action} (worktree={worktree}) failed: {e:#}"));
                let named = out["abs_path"].as_str().unwrap_or_else(|| {
                    panic!("{action} (worktree={worktree}) names no path: {out}")
                });
                let want = if worktree { SHADOW } else { MAIN };
                assert_eq!(
                    named, want,
                    "{action} (worktree={worktree}) must name the file it landed on, got {out}"
                );
            }
        }
    }

    // ---- the checkout write lock (E6b-R22, R27) ----

    const LOCKED_REL: &str = "docs/alpha.md";
    const LOCKED_TEXT: &str =
        "---\nkind: spec\ntitle: Alpha\nstatus: draft\n---\n\n# Alpha\n\ncontent\n";

    /// The old catalog's row of `LOCKED_REL` under `root`, so the old arm can write it.
    fn locked_row(root: &std::path::Path) -> crate::librarian::catalog::artifact::ArtifactRow {
        crate::librarian::catalog::artifact::TestArtifactRowBuilder::new(
            &crate::librarian::tools::testfixture::id_at(root, LOCKED_REL),
        )
        .with_abs_path(root.join(LOCKED_REL))
        .with_kind("spec")
        .with_status("draft")
        .build()
    }

    /// The checkout lock of `root`, held by another open of `checkout.lock`, as another process
    /// holds it.
    async fn hold_checkout_lock(root: &std::path::Path) -> crate::agent::WriteGuard {
        crate::agent::acquire_checkout_lock(
            root,
            std::time::Duration::from_secs(1),
            "codescout:test-holder",
        )
        .await
        .unwrap_or_else(|e| panic!("the test takes the free lock: {}", e.message))
    }

    fn update_args(root: &std::path::Path) -> Value {
        json!({"action": "update",
               "id": crate::librarian::tools::testfixture::id_at(root, LOCKED_REL),
               "patch": {"status": "fixed"}})
    }

    /// Both arms of an opted-in checkout write under the checkout lock: a `doc(update)` waits while
    /// another open of `checkout.lock` holds it, writes nothing before the release, and frees it
    /// when the call ends.
    #[tokio::test]
    async fn a_doc_write_on_an_opted_in_checkout_holds_the_checkout_lock() {
        use crate::librarian::derived::testkit::opted_in;
        use crate::librarian::tools::testfixture::{derived_ctx, plain};

        for writes_off in [false, true] {
            let (_tmp, root) = opted_in(&[(LOCKED_REL, LOCKED_TEXT)]);
            let mut ctx = derived_ctx(plain(&root), &[locked_row(&root)]);
            ctx.derived_writes_off = writes_off;
            ctx.write_lock_timeout_secs = 10;
            let held = hold_checkout_lock(&root).await;

            let started = std::time::Instant::now();
            let file = root.join(LOCKED_REL);
            let (out, before_release) = tokio::join!(Artifact.call(&ctx, update_args(&root)), {
                let file = file.clone();
                async move {
                    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                    let text = std::fs::read_to_string(&file).unwrap();
                    drop(held);
                    text
                }
            });

            out.unwrap_or_else(|e| panic!("writes off {writes_off}: {e:#}"));
            assert!(
                !before_release.contains("status: fixed"),
                "writes off {writes_off}: nothing is written while the lock is held"
            );
            assert!(
                started.elapsed() >= std::time::Duration::from_millis(500),
                "writes off {writes_off}: the call waited for the release"
            );
            assert!(std::fs::read_to_string(&file)
                .unwrap()
                .contains("status: fixed"));
            assert!(
                crate::agent::acquire_checkout_lock(
                    &root,
                    std::time::Duration::from_millis(100),
                    "codescout:after"
                )
                .await
                .is_ok(),
                "writes off {writes_off}: the call released the lock"
            );
        }
    }

    #[tokio::test]
    async fn a_doc_write_on_a_checkout_that_has_not_opted_in_takes_no_checkout_lock() {
        use crate::librarian::derived::testkit::committed_checkout;
        use crate::librarian::tools::testfixture::plain;

        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
        committed_checkout(&root, &[(LOCKED_REL, LOCKED_TEXT)]);
        let cat = Catalog::open_in_memory().unwrap();
        crate::librarian::catalog::artifact::upsert(&cat, &locked_row(&root)).unwrap();
        let ctx = TestToolContextBuilder::new(cat)
            .with_current_project(std::sync::Arc::new(plain(&root)))
            .with_derived_reads()
            .with_write_lock_timeout_secs(1)
            .build();
        let _held = hold_checkout_lock(&root).await;

        let started = std::time::Instant::now();
        Artifact.call(&ctx, update_args(&root)).await.unwrap();

        assert!(
            started.elapsed() < std::time::Duration::from_millis(900),
            "the write did not wait for the checkout lock"
        );
        assert!(std::fs::read_to_string(root.join(LOCKED_REL))
            .unwrap()
            .contains("status: fixed"));
    }

    #[tokio::test]
    async fn a_doc_read_takes_no_checkout_lock() {
        use crate::librarian::derived::testkit::opted_in;
        use crate::librarian::tools::testfixture::{derived_ctx, plain};

        let (_tmp, root) = opted_in(&[(LOCKED_REL, LOCKED_TEXT)]);
        let mut ctx = derived_ctx(plain(&root), &[]);
        ctx.write_lock_timeout_secs = 1;
        let _held = hold_checkout_lock(&root).await;

        let started = std::time::Instant::now();
        let out = Artifact
            .call(&ctx, json!({"action": "get", "id": "alpha"}))
            .await
            .unwrap();

        assert_eq!(out["key"], json!("alpha"), "{out}");
        assert!(started.elapsed() < std::time::Duration::from_millis(900));
    }

    /// The wait is the project's `security.write_lock_timeout_secs`, read where the CLI builds its
    /// context: with 1 s in the fixture's `project.toml`, a write refuses after about a second
    /// with the checkout lock's full text and writes nothing.
    #[tokio::test]
    async fn a_doc_write_waits_for_the_checkout_lock_and_refuses_after_the_projects_timeout() {
        use crate::librarian::derived::testkit::opted_in;

        let (tmp, root) = opted_in(&[(LOCKED_REL, LOCKED_TEXT)]);
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        std::fs::write(
            root.join(".codescout/project.toml"),
            "[project]\nname = \"t\"\n\n[security]\nwrite_lock_timeout_secs = 1\n",
        )
        .unwrap();
        let base = std::fs::canonicalize(tmp.path()).unwrap();
        std::fs::write(base.join("workspace.toml"), "").unwrap();
        let env = crate::librarian::LibrarianEnv {
            workspace: Some(base.join("workspace.toml")),
            db: Some(base.join("catalog.db")),
            cwd: Some(root.clone()),
            ..Default::default()
        };
        let ctx = crate::cli::open_ctx_with(&env).await.unwrap();
        assert_eq!(
            ctx.write_lock_timeout_secs, 1,
            "precondition: the project's value"
        );
        let before = std::fs::read(root.join(LOCKED_REL)).unwrap();
        let _held = hold_checkout_lock(&root).await;

        let started = std::time::Instant::now();
        let err = Artifact
            .call(
                &ctx,
                json!({"action": "update", "id": "alpha", "patch": {"status": "fixed"}}),
            )
            .await
            .expect_err("the held lock refuses the write");
        let waited = started.elapsed();

        let refusal = err
            .downcast_ref::<crate::tools::RecoverableError>()
            .unwrap_or_else(|| panic!("a recoverable refusal: {err:#}"));
        assert_eq!(
            refusal.message,
            "checkout lock held by codescout:test-holder"
        );
        assert_eq!(
            refusal.hint(),
            Some(
                "Another codescout process is writing a document of this checkout; it holds \
                 this lock for the length of one doc write. Retry."
            )
        );
        assert!(
            waited >= std::time::Duration::from_millis(900)
                && waited < std::time::Duration::from_secs(4),
            "waited {waited:?}: the project's 1 s, not the default 5 s"
        );
        assert_eq!(std::fs::read(root.join(LOCKED_REL)).unwrap(), before);
    }

    /// `update` names nothing, whether the status arrives as `patch.status` or as the
    /// top-level shortcut `doc(update, id, status=…)`, which `update::call` lifts into the
    /// patch. Routing a status change to `tracker-conventions` delayed librarian's anti-wipe
    /// sections (see `write_target_id`). Both spellings are asserted because they are two
    /// SITES of one rule: a mutation of the top-level one survived all of `guide_hint_tests`
    /// when only the other was driven. (Driven end to end, against real files, in
    /// `guide_hint_tests::a_status_update_keeps_the_librarians_anti_wipe_sections_first`.)
    #[test]
    fn an_update_that_changes_status_names_no_path_in_either_spelling() {
        let id = "b00000000000000a";
        let ctx = mk_ctx();
        for args in [
            json!({"id": id, "patch": {"status": "investigating"}}),
            json!({"id": id, "status": "open"}),
            json!({"id": id, "patch": {"title": "t"}}),
        ] {
            assert!(write_target_id(&ctx, "update", &args).is_none(), "{args}");
        }
        // And the actions that ARE named still are, so the control above is not vacuous.
        let named = |action: &str, args: Value| write_target_id(&ctx, action, &args).map(|t| t.id);
        assert_eq!(
            named("append_entry", json!({"id": id})),
            Some(id.to_string())
        );
        // A link names the row whose FILE it wrote: the source for a plain edge, the
        // destination for `supersedes`.
        assert_eq!(
            named(
                "link",
                json!({"src_id": id, "dst_id": "d", "rel": "implements"})
            ),
            Some(id.to_string())
        );
        assert_eq!(
            named(
                "link",
                json!({"src_id": id, "dst_id": "d", "rel": "supersedes"})
            ),
            Some("d".to_string())
        );
        // Any spelling the link writer treats as `supersedes` names the destination too; one it
        // does not take as `supersedes` (`Super sedes` is the rel `super_sedes`) names the source.
        // mutation: `write_target_id` compares the rel to `"supersedes"` exactly.
        for (rel, want) in [
            ("Supersedes", "d"),
            ("SUPERSEDES", "d"),
            ("Super sedes", id),
        ] {
            assert_eq!(
                named("link", json!({"src_id": id, "dst_id": "d", "rel": rel})),
                Some(want.to_string()),
                "rel {rel:?}"
            );
        }
    }

    /// E6b-R26: with the write gate open, an action with a derived arm (since E6b Task 11 every action
    /// `write_target_id` names: `append_entry`, `update_entry`, `augment`, `link`) names no target, so
    /// `name_the_target` does not re-resolve the text the caller typed; the derived arm names its own
    /// result. With the gate closed each is named as before.
    #[test]
    fn an_action_with_a_derived_arm_names_no_target_while_the_write_gate_is_open() {
        use crate::librarian::tools::testfixture::{derived_ctx, plain};
        let (_tmp, root) =
            crate::librarian::derived::testkit::opted_in(&[("docs/log.md", "# L\n")]);
        let open = derived_ctx(plain(&root), &[]);
        let closed = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_current_project(std::sync::Arc::new(plain(&root)))
            .with_derived_reads()
            .with_derived_writes_off()
            .build();
        let args = json!({"id": "log", "src_id": "log", "dst_id": "log", "rel": "implements"});
        for action in ["append_entry", "update_entry", "augment", "link"] {
            assert!(write_target_id(&open, action, &args).is_none(), "{action}");
            assert_eq!(
                write_target_id(&closed, action, &args).map(|t| t.id),
                Some("log".to_string()),
                "{action}"
            );
        }
    }

    /// A `link` names the row whose FILE it wrote, one case per rel kind, in and out of a worktree
    /// session. A plain edge (`implements`) writes only a catalog row on its source, so the source
    /// is named (through the overlay, like every write). A `supersedes` link writes the
    /// DESTINATION's frontmatter, so the destination is named, and the file on disk is checked to
    /// be the one that changed, so the assertion is about the write and not about a key choice.
    /// Out of a worktree session both resolve to the artifacts themselves; in one, both rels name
    /// the overlay shadow of the row they wrote (`link::call` resolves the destination of a
    /// `supersedes` through the overlay before writing it). A mutant keying every link on `src_id`
    /// survived 2,448 tests before this existed, because every supersedes test called `link::call`
    /// directly.
    #[tokio::test]
    async fn a_link_names_the_row_whose_file_it_wrote_for_each_rel_in_and_out_of_a_worktree() {
        use crate::librarian::catalog::artifact::{upsert, TestArtifactRowBuilder};
        use crate::librarian::current_project::CurrentProject;
        use std::sync::Arc;
        for rel in ["implements", "supersedes"] {
            for worktree in [true, false] {
                let dir = tempfile::tempdir().unwrap();
                let repo = dir.path().join("repo");
                let wt = repo.join(".worktrees/feat");
                std::fs::create_dir_all(repo.join("docs/specs")).unwrap();
                let dst_path = repo.join("docs/specs/other.md");
                std::fs::write(&dst_path, "---\nstatus: draft\n---\nbody\n").unwrap();
                // In a real worktree the shadow path holds git's checkout copy of the main file.
                let shadow_dst_path = wt.join("docs/specs/other.md");
                std::fs::create_dir_all(shadow_dst_path.parent().unwrap()).unwrap();
                std::fs::write(&shadow_dst_path, "---\nstatus: draft\n---\nbody\n").unwrap();
                let src_path = repo.join("docs/trackers/t.md");

                let mut builder = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap());
                if worktree {
                    builder = builder.with_current_project(Arc::new(CurrentProject {
                        abs_path: wt.clone(),
                        git_root: wt.clone(),
                        main_root: Some(repo.clone()),
                        umbrella: None,
                    }));
                }
                let ctx = builder.build();
                let src = crate::librarian::ids::artifact_id_from_abs(&src_path);
                let dst = crate::librarian::ids::artifact_id_from_abs(&dst_path);
                {
                    let cat = ctx.catalog.lock();
                    for (id, path, kind) in
                        [(&src, &src_path, "tracker"), (&dst, &dst_path, "spec")]
                    {
                        upsert(
                            &cat,
                            &TestArtifactRowBuilder::new(id)
                                .with_abs_path(path.to_str().unwrap())
                                .with_kind(kind)
                                .build(),
                        )
                        .unwrap();
                    }
                }
                let out = Artifact
                    .call(
                        &ctx,
                        json!({"action": "link", "src_id": src, "dst_id": dst, "rel": rel}),
                    )
                    .await
                    .unwrap_or_else(|e| panic!("link {rel} (worktree={worktree}) failed: {e:#}"));
                let named = out["abs_path"]
                    .as_str()
                    .unwrap_or_else(|| {
                        panic!("link {rel} (worktree={worktree}) names no path: {out}")
                    })
                    .to_string();
                let fwd = |p: &std::path::Path| crate::util::fs::to_forward_slash(p);
                let want = match (rel, worktree) {
                    ("supersedes", true) => fwd(&shadow_dst_path),
                    ("supersedes", false) => fwd(&dst_path),
                    ("implements", true) => fwd(&wt.join("docs/trackers/t.md")),
                    _ => fwd(&src_path),
                };
                assert_eq!(
                    named, want,
                    "link {rel} (worktree={worktree}) must name the file it wrote, got {out}"
                );
                if rel == "supersedes" {
                    // The file named is the file that changed, and only that one.
                    let changed = if worktree {
                        &shadow_dst_path
                    } else {
                        &dst_path
                    };
                    let written = std::fs::read_to_string(changed).unwrap();
                    assert!(
                        written.contains("superseded"),
                        "premise: the supersedes link rewrote the destination file, got {written:?}"
                    );
                    if worktree {
                        let main = std::fs::read_to_string(&dst_path).unwrap();
                        assert!(
                            !main.contains("superseded"),
                            "the main checkout's file must not be written, got {main:?}"
                        );
                    }
                }
            }
        }
    }

    #[tokio::test]
    async fn unknown_action_returns_recoverable_error() {
        let err = Artifact
            .call(&mk_ctx(), serde_json::json!({"action": "bogus"}))
            .await
            .unwrap_err();
        assert!(
            err.downcast_ref::<LibrarianRecoverableError>().is_some(),
            "expected RecoverableError, got: {err}"
        );
    }
    /// A context with a real root, so a test can create a document, send a call that must be
    /// refused, and read the file back.
    fn rooted_ctx(root: std::path::PathBuf) -> ToolContext {
        TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_root(crate::librarian::workspace::Root {
                name: "r".into(),
                path: root,
            })
            .build()
    }

    /// `dry_run` is a parameter of `librarian(merge_worktree)`, not of `doc`. `doc` dropped it, so
    /// `doc(action="update", dry_run=true, ...)` wrote the file while the caller believed it was
    /// previewing. The refusal must come before the write: the file stays byte-identical, and a
    /// test that only checked the response would pass on the old behaviour. Bug
    /// `b284cd70c19eee0f`.
    #[tokio::test]
    async fn dry_run_true_on_update_is_refused_and_leaves_the_file_unchanged() {
        let tmp = tempfile::TempDir::new().unwrap();
        let ctx = rooted_ctx(tmp.path().to_path_buf());
        let made = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "probe.md",
                "kind": "note", "title": "probe", "body": "## Probe\n\noriginal\n"
            }),
        )
        .await
        .unwrap();
        let id = made["id"].as_str().unwrap().to_string();
        let path = tmp.path().join("probe.md");
        let before = std::fs::read_to_string(&path).unwrap();

        for asked in [
            serde_json::json!(true),
            serde_json::json!("true"),
            serde_json::json!("TRUE"),
        ] {
            let err = Artifact
                .call(
                    &ctx,
                    serde_json::json!({
                        "action": "update", "dry_run": asked, "id": id,
                        "patch": {"body_edits": [
                            {"action": "replace", "heading": "## Probe", "content": "CHANGED"}
                        ]}
                    }),
                )
                .await
                .expect_err("dry_run on update must be refused");
            let rec = err
                .downcast_ref::<LibrarianRecoverableError>()
                .expect("a recoverable refusal, not a plain failure");
            assert!(
                rec.message.contains("'dry_run' is not a parameter of doc"),
                "unexpected message for {asked}: {}",
                rec.message
            );
            assert!(
                rec.hint
                    .as_deref()
                    .unwrap_or("")
                    .contains("Nothing was changed"),
                "the hint must say nothing was changed: {:?}",
                rec.hint
            );
            assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                before,
                "a refused update changed the file (dry_run {asked})"
            );
        }
    }

    /// The check sits before the action `match`, so it holds for every action, reads included:
    /// `doc` has no dry-run mode anywhere, and one rule is easier to state than a per-action list.
    #[tokio::test]
    async fn dry_run_true_is_refused_before_any_action_runs() {
        let ctx = mk_ctx();
        for action in [
            "find",
            "get",
            "update",
            "move",
            "delete",
            "graft",
            "append_entry",
        ] {
            let err = Artifact
                .call(&ctx, serde_json::json!({"action": action, "dry_run": true}))
                .await
                .expect_err("dry_run must be refused before the action is dispatched");
            let rec = err
                .downcast_ref::<LibrarianRecoverableError>()
                .expect("a recoverable refusal");
            assert!(
                rec.message.contains("'dry_run' is not a parameter of doc"),
                "{action}: {}",
                rec.message
            );
        }
    }

    /// Only `true` is refused: `false` asks for what `doc` does anyway, and refusing it would
    /// break a caller that sends the flag defensively.
    #[tokio::test]
    async fn dry_run_false_is_not_refused() {
        let tmp = tempfile::TempDir::new().unwrap();
        let ctx = rooted_ctx(tmp.path().to_path_buf());
        let made = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "probe.md",
                "kind": "note", "title": "probe", "body": "## Probe\n\noriginal\n"
            }),
        )
        .await
        .unwrap();
        let id = made["id"].as_str().unwrap().to_string();
        Artifact
            .call(
                &ctx,
                serde_json::json!({
                    "action": "update", "dry_run": false, "id": id,
                    "patch": {"body_edits": [
                        {"action": "replace", "heading": "## Probe", "content": "CHANGED"}
                    ]}
                }),
            )
            .await
            .expect("dry_run=false must not be refused");
        let after = std::fs::read_to_string(tmp.path().join("probe.md")).unwrap();
        assert!(
            after.contains("CHANGED"),
            "the update must have applied: {after}"
        );
    }

    #[tokio::test]
    async fn list_stale_action_routes_correctly() {
        let v = Artifact
            .call(
                &mk_ctx(),
                serde_json::json!({"action": "list_stale", "scope": "all"}),
            )
            .await
            .unwrap();
        assert!(v.is_array() || v["items"].is_array());
    }
    /// `gather` dispatches to `super::refresh::call`. A nonexistent id still proves routing:
    /// `refresh::call` fails past deserialization with "no augmentation for artifact" — a
    /// message distinct from the `"unknown action"` fallback this test exists to rule out.
    #[tokio::test]
    async fn gather_action_routes_correctly() {
        let err = Artifact
            .call(
                &mk_ctx(),
                serde_json::json!({"action": "gather", "id": PROBE_NO_SUCH_ID}),
            )
            .await
            .unwrap_err();
        let msg = err.to_string();
        assert!(
            msg.contains("no augmentation for artifact"),
            "expected routing to reach refresh::call's augmentation lookup, got: {msg}"
        );
    }

    #[tokio::test]
    async fn dispatch_stamps_the_audit_verb() {
        let ctx = mk_ctx();
        // find is read-only; the stamp happens at dispatch regardless of verb kind
        let _ = Artifact
            .call(&ctx, serde_json::json!({"action": "find"}))
            .await;
        let verb: Option<String> = ctx
            .catalog
            .lock()
            .conn
            .query_row("SELECT verb FROM audit_ctx", [], |r| r.get(0))
            .unwrap();
        assert_eq!(verb.as_deref(), Some("doc.find"));
    }

    #[tokio::test]
    async fn missing_action_returns_recoverable_error() {
        let err = Artifact
            .call(&mk_ctx(), serde_json::json!({}))
            .await
            .unwrap_err();
        assert!(
            err.downcast_ref::<LibrarianRecoverableError>().is_some(),
            "expected RecoverableError, got: {err}"
        );
    }

    #[tokio::test]
    async fn update_action_passes_through_dispatcher_without_unknown_field_error() {
        // Regression: deny_unknown_fields on update::Args rejects the outer
        // dispatcher's `action` field, which breaks every doc(update) call through
        // the Tool surface. Unit tests of update::call directly miss this because
        // they pass args without `action`. Going through Artifact.call exercises the
        // dispatcher pass-through. The id is a 16-hex id no row has: a key would be
        // refused by the key resolver before update::call runs, and so would pass
        // whatever update::Args does with `action`.
        // See docs/issues/archive/2026-05-25-augmented-artifact-body-overwrite.md.
        let err = Artifact
            .call(
                &mk_ctx(),
                serde_json::json!({
                    "action": "update",
                    "id": "0123456789abcdef",
                    "patch": {"title": "X"},
                }),
            )
            .await
            .expect_err("update on an unknown id should error");
        let msg = err.to_string();
        assert!(
            !msg.contains("unknown field `action`"),
            "outer dispatcher's `action` must pass through to update::call; got: {msg}"
        );
        assert!(
            msg.contains("unknown id"),
            "expected update::call's unknown-id error after the dispatcher passes; got: {msg}"
        );
    }

    #[tokio::test]
    async fn find_action_routes_correctly() {
        let v = Artifact
            .call(&mk_ctx(), serde_json::json!({"action": "find"}))
            .await
            .unwrap();
        assert!(v["count"].is_number());
    }

    #[test]
    fn input_schema_has_no_phantom_update_fields() {
        // owner/activeForm/addBlocks/addBlockedBy were copy-pasted from the
        // harness's unrelated TaskUpdate tool schema and never had any backing
        // implementation in update.rs — see
        // docs/issues/archive/2026-07-13-artifact-update-phantom-schema-fields.md.
        let schema = Artifact.input_schema();
        let props = &schema["properties"];
        for phantom in ["owner", "activeForm", "addBlocks", "addBlockedBy"] {
            assert!(
                props.get(phantom).is_none(),
                "schema documents `{phantom}` but update.rs has no field backing it"
            );
        }
    }
    /// Regression for the bug where the `id` param's routing prefix listed eleven actions
    /// and omitted `augment`, even though `doc(action="augment", id=…)` is the documented call
    /// form in CLAUDE.md and `get_guide("librarian")`. The prose routing prefix is the only
    /// machine- or agent-readable statement of which actions accept a param, so an omission
    /// here silently misleads a reader deciding whether `augment` takes an `id`.
    /// docs/issues/archive/2026-09-03-doc-id-param-routing-omits-the-augment-action.md
    #[test]
    fn id_param_routing_names_augment() {
        let schema = Artifact.input_schema();
        let id_desc = schema["properties"]["id"]["description"]
            .as_str()
            .expect("id param must have a description");
        assert!(
            id_desc.contains("augment"),
            "the `id` param's routing prefix must name `augment` — it requires an id and \
             the prefix is the only place that says so: {id_desc}"
        );

        let augment_desc = schema["properties"]["augment"]["description"]
            .as_str()
            .expect("augment param must have a description");
        assert!(
            augment_desc.starts_with("augment") || augment_desc.starts_with("action=\"augment\""),
            "the `augment` param's own description must open with its own routing token \
             rather than leading with an unrelated action's, or a reader has no reason to \
             expect it needs `id`: {augment_desc}"
        );
    }
    /// `id`, `src_id` and `dst_id` accept a key (`conventions`, `[[conventions]]`) as well as a
    /// 16-hex id (`doc_ref`), and the schema is the only text every session reads. A
    /// description that still said "id (16-hex)" alone would tell an agent a key is refused.
    #[test]
    fn doc_schema_names_the_key_forms() {
        let schema = Artifact.input_schema();
        let desc = |name: &str| -> String {
            schema["properties"][name]["description"]
                .as_str()
                .unwrap_or_else(|| panic!("`{name}` must have a description"))
                .to_string()
        };
        let id = desc("id");
        for needle in ["[[key]]", "16-hex"] {
            assert!(
                id.contains(needle),
                "`id` description must name {needle}: {id}"
            );
        }
        for name in ["src_id", "dst_id"] {
            let d = desc(name);
            assert!(
                d.contains("key"),
                "`{name}` description must name a key: {d}"
            );
        }
        // E4c2-R8: `event.also_mutates` takes a key too.
        let also_mutates = schema["properties"]["event"]["properties"]["also_mutates"]
            ["description"]
            .as_str()
            .expect("`event.also_mutates` must have a description");
        assert!(
            also_mutates.contains("key"),
            "`event.also_mutates` description must name a key: {also_mutates}"
        );
    }

    /// Probe site for `doc`, forward direction. The rationale that used to live here — why two calls are compared rather
    /// than one asserted to fail, why `deny_unknown_fields` is unavailable (measured: adding
    /// it once broke every `doc(update)` call), and what the `accepts_any_json` escape
    /// admits — now lives on `crate::tools::param_probe`, shared with `librarian` and
    /// `artifact_event`. Task 6 folded the standalone `artifact_refresh` tool's probe
    /// coverage (`gather`, `list_stale`) into this one.
    ///
    /// Required params are type-valid dummies chosen to **fail resolution**: a nonexistent
    /// id, an escaping `rel_path`. That failure is the point — it is reached *after*
    /// deserialisation, so a deserialisation error is visibly different from it. `create` in
    /// particular must not succeed, or its own second call would hit "already exists" and
    /// differ for the wrong reason.
    #[tokio::test]
    async fn every_action_labelled_schema_key_is_honored_by_that_action() {
        use crate::tools::param_probe::assert_all_honored;

        // Floor is **action/key pairs**, not keys, and measured not chosen: 100 pairs over
        // the 18 actions, read 2026-11-14 from `sweep`'s own `checked`: `create`'s
        // `collection` adds one to the 99 read 2026-09-17. 99 was 95 over 17
        // actions (2026-09-11); `rekey_prefix` adds exactly four — `id`, `from`, `to`,
        // `force` — and 95 + 4 reconciles, which is the check that the new action's labels
        // are all being swept rather than silently skipped. The 80 before that was a correct
        // reading of a sweep that walked one level; recursion added the 15 nested pairs it
        // could reach — `event`'s 9 described children and `augment`'s 8 less the two
        // `Option<Value>` keys declared blind in `probe_spec`. Set AT the measurement: the
        // gap between floor and count is how many labels can go missing silently, so a
        // deliberate schema shrink moves this number.
        assert_all_honored(
            "doc",
            &Artifact.input_schema(),
            &probe_spec(),
            100,
            // Pinned from `sweep`'s own `unlabelled`, read 2026-10-05: nothing is skipped for want
            // of a label here, so a key that loses its `<action>:` prefix reds this call.
            &[],
            |args| async move { Artifact.call(&mk_ctx(), args).await },
        )
        .await;
    }

    const PROBE_NO_SUCH_ID: &str = "0000000000000000";

    /// Every action the callable schema ACCEPTS must reach a dispatch arm: the whole `action`
    /// enum, not the shorter list `list_tools` advertises.
    ///
    /// **Nothing else in this repo checks that, in either direction.** The enum in
    /// `input_schema` and the `match` in `call` are two hand-maintained lists of the same set,
    /// and the failure is silent both ways: an enum entry with no arm falls to the
    /// `other =>` fallback and is a runtime-only error with a fully green suite, while an arm
    /// with no enum entry works and is undiscoverable. `PROBE_ACTIONS` does not cover it —
    /// that is a THIRD hand-maintained list, so it agrees with whichever of the other two it
    /// was last edited beside.
    ///
    /// The oracle is deliberately the SCHEMA rather than a literal here: a list written in
    /// this test would be a fourth copy, and a guard satisfiable by editing itself guards
    /// nothing. Drift of exactly this shape was live in this file — the
    /// `"action required — one of: …"` message omitted `delete` for an unknown period,
    /// because nothing compares it to anything.
    ///
    /// Asserting on the ERROR TEXT rather than on success is what lets this run without a
    /// populated catalog: every action is called with no arguments beyond `action`, so each
    /// legitimately fails. The claim is only that it failed for its OWN reason rather than by
    /// falling through.
    #[tokio::test]
    async fn every_advertised_action_reaches_a_dispatch_arm() {
        let schema = Artifact.input_schema();
        let actions: Vec<String> = schema["properties"]["action"]["enum"]
            .as_array()
            .expect("the action enum is this test's oracle — if that shape moved, fix this")
            .iter()
            .map(|v| v.as_str().expect("enum entries are strings").to_string())
            .collect();
        assert!(
            actions.len() >= 18,
            "anti-vacuity floor: the callable set should not shrink; got {}",
            actions.len()
        );

        let mut fell_through = Vec::new();
        for action in &actions {
            if let Err(e) = Artifact.call(&mk_ctx(), json!({"action": action})).await {
                if e.to_string().contains("unknown action") {
                    fell_through.push(action.clone());
                }
            }
        }
        assert!(
            fell_through.is_empty(),
            "in the callable enum but not dispatched — these fall to the `other =>` arm at runtime \
             while the whole suite stays green: {fell_through:?}"
        );
    }
    /// `is_unknown_action` is what lets `LibrarianAdapter::is_write` call an unknown verb a non-write,
    /// so it must say "known" for every callable action (else a write loses its guard) and
    /// "unknown" for what is not callable. The answer to an unknown action lists the schema's
    /// own enum, so the text cannot drift from the schema as a typed-out copy once did.
    /// docs/issues/archive/2026-11-08-unknown-doc-action-is-refused-as-a-read-only-write.md
    #[test]
    fn an_unknown_action_is_told_apart_from_every_advertised_one_and_the_answer_lists_them() {
        let schema = Artifact.input_schema();
        let callable: Vec<&str> = schema["properties"]["action"]["enum"]
            .as_array()
            .expect("the action enum is this test's oracle — if that shape moved, fix this")
            .iter()
            .map(|v| v.as_str().expect("enum entries are strings"))
            .collect();
        assert!(callable.len() >= 18, "anti-vacuity floor: got {callable:?}");
        for action in &callable {
            assert!(
                !is_unknown_action(action),
                "`{action}` is callable, so it is not unknown: it would lose its write guard"
            );
        }
        for action in ["read", "write", "frobnicate", ""] {
            assert!(is_unknown_action(action), "`{action}` is not callable");
        }

        let text = format!("{:#}", unknown_action_error("read"));
        assert!(text.contains("unknown action 'read'"), "{text}");
        for action in &callable {
            assert!(
                text.contains(action),
                "the answer must list `{action}`: {text}"
            );
        }
    }

    /// A string where the schema says boolean is refused with an error that names a type, so the
    /// caller can see which kind of value was wrong.
    #[tokio::test]
    async fn a_string_where_a_boolean_is_expected_is_refused_naming_the_type() {
        let ctx = mk_ctx();
        let err = Artifact
            .call(
                &ctx,
                json!({
                    "action": "get",
                    "id": "0123456789abcdef",
                    "include_links": "true"
                }),
            )
            .await
            .unwrap_err();
        let s = err.to_string().to_lowercase();
        assert!(
            s.contains(r#"invalid type: string "true", expected a boolean"#),
            "expected the type error to name the string and the boolean, got: {s}"
        );
        assert!(
            !s.contains("requires"),
            "a wrong type is not a missing parameter, so the lead must not say `requires`: {s}"
        );
    }

    /// `augment` and `event_create` are flattened before they parse their `Args`, so their `id`
    /// never reaches serde. A non-string `id` must still be refused as a wrong type, with serde's
    /// own account of the value, and a missing or `null` one as a missing parameter.
    /// docs/trackers/streams/residuals/2026-11-20-a-non-string-id-on-augment-and-event-create-and-create-s.md
    #[tokio::test]
    async fn a_non_string_id_on_a_flattened_action_is_refused_as_a_wrong_type() {
        let ctx = mk_ctx();
        let cases = [
            ("augment", "augment", json!({"prompt": "p"})),
            (
                "event_create",
                "event",
                json!({"kind": "note", "payload": {"text": "t"}}),
            ),
        ];
        for (action, key, nested) in cases {
            let with_id = |id: Option<Value>| {
                let mut args = json!({ "action": action, key: nested.clone() });
                if let Some(id) = id {
                    args["id"] = id;
                }
                args
            };

            // A value that arrived and is not a string: the wrong-type lead, no `requires`.
            let err = Artifact
                .call(&ctx, with_id(Some(json!(5))))
                .await
                .unwrap_err();
            let r = err
                .downcast_ref::<crate::tools::RecoverableError>()
                .unwrap_or_else(|| panic!("{action}: not the host RecoverableError: {err}"));
            let msg = r.to_string();
            assert!(
                msg.starts_with(&format!(
                    "doc(action=\"{action}\"): invalid type: integer `5`, expected a string"
                )),
                "{action}: {msg}"
            );
            assert!(!msg.contains("requires"), "{action}: {msg}");
            let hint = r.hint().unwrap_or_default();
            assert!(hint.contains("wrong type"), "{action}: {hint}");
            assert!(
                hint.contains("e.g."),
                "{action}: the corrected call: {hint}"
            );

            // No `id`, and a `null` one, are still missing parameters.
            for (what, id) in [("missing", None), ("null", Some(Value::Null))] {
                let err = Artifact.call(&ctx, with_id(id)).await.unwrap_err();
                assert!(
                    err.to_string()
                        .contains(&format!("doc(action=\"{action}\") requires 'id'")),
                    "{action}, {what} id: {err}"
                );
            }
        }
    }

    const PROBE_ACTIONS: [&str; 18] = [
        "find",
        "get",
        "create",
        "update",
        "move",
        "delete",
        "graft",
        "link",
        "graph",
        "state_at",
        "append_entry",
        "update_entry",
        "rekey_prefix",
        "event_create",
        "event_list",
        "augment",
        "gather",
        "list_stale",
    ];

    /// The minimum type-valid args each action needs to get *past* deserialisation.
    ///
    /// **Every value here is chosen to fail resolution, and that is the load-bearing
    /// detail**: a nonexistent id, an escaping `rel_path`. The failure must be reached
    /// *after* deserialisation so `sweep` can tell it apart from a deser error. `create`
    /// in particular must not succeed, or its second call would hit "already exists" and
    /// differ for the wrong reason. Swap any of these for a value that resolves and the
    /// probe keeps passing while comparing the wrong two outcomes.
    ///
    /// This table is read by two tests pulling in opposite directions —
    /// `every_action_labelled_schema_key_is_honored_by_that_action` (schema→action) and
    /// `every_required_param_is_advertised` (action→schema). It is deliberately the
    /// single copy: it was previously inlined in the forward test, where it recorded
    /// `graft`'s `from_id`/`into_id` while the schema advertised neither, and supplying
    /// them out-of-band is exactly what let that defect pass.
    pub(crate) fn probe_required(action: &str) -> serde_json::Map<String, Value> {
        let mut m = serde_json::Map::new();
        match action {
            "get" | "graph" | "delete" => {
                m.insert("id".into(), json!(PROBE_NO_SUCH_ID));
            }
            "update" => {
                m.insert("id".into(), json!(PROBE_NO_SUCH_ID));
                m.insert("patch".into(), json!({}));
            }
            "move" => {
                m.insert("id".into(), json!(PROBE_NO_SUCH_ID));
                m.insert("new_rel_path".into(), json!("docs/nope.md"));
            }
            "graft" => {
                m.insert("from_id".into(), json!(PROBE_NO_SUCH_ID));
                m.insert("into_id".into(), json!("1111111111111111"));
            }
            "append_entry" => {
                m.insert("id".into(), json!(PROBE_NO_SUCH_ID));
                m.insert("id_prefix".into(), json!("ZZ"));
            }
            "update_entry" => {
                m.insert("id".into(), json!(PROBE_NO_SUCH_ID));
                m.insert("entry_collection".into(), json!("nope"));
                m.insert("entry_id".into(), json!("ZZ-1"));
                m.insert("fields".into(), json!({}));
            }
            // Must fail AFTER deserialisation, like every arm here: the id resolves to
            // nothing, so `rekey_prefix` reaches its unknown-artifact path rather than a
            // deser error. `from`/`to` differ so the same-prefix refusal does not own the
            // input first — a case only exercises the guard it NAMES if every other guard
            // admits it.
            "rekey_prefix" => {
                m.insert("id".into(), json!(PROBE_NO_SUCH_ID));
                m.insert("from".into(), json!("ZZ"));
                m.insert("to".into(), json!("YY"));
            }
            "link" => {
                m.insert("src_id".into(), json!(PROBE_NO_SUCH_ID));
                m.insert("dst_id".into(), json!("1111111111111111"));
                m.insert("rel".into(), json!("cites"));
            }
            "state_at" => {
                m.insert("id".into(), json!(PROBE_NO_SUCH_ID));
            }
            "event_list" => {
                m.insert("id".into(), json!(PROBE_NO_SUCH_ID));
            }
            "event_create" => {
                m.insert("id".into(), json!(PROBE_NO_SUCH_ID));
                m.insert(
                    "event".into(),
                    json!({"kind": "note", "payload": {"text": "probe"}}),
                );
            }
            "augment" => {
                m.insert("id".into(), json!(PROBE_NO_SUCH_ID));
                m.insert("augment".into(), json!({"prompt": "probe"}));
            }
            "gather" => {
                m.insert("id".into(), json!(PROBE_NO_SUCH_ID));
            }
            "create" => {
                m.insert("kind".into(), json!("bug"));
                m.insert("title".into(), json!("probe"));
                // Escaping path: refused before anything is written, so the baseline is
                // stable and no file is created.
                m.insert("rel_path".into(), json!("../probe-must-not-exist.md"));
            }
            _ => {}
        }
        m
    }

    fn probe_spec() -> crate::tools::param_probe::Spec<'static> {
        crate::tools::param_probe::Spec {
            actions: &PROBE_ACTIONS,
            // Both are `Option<Value>` on `augment::Args`, so **no value is ill-typed for
            // them** — the probe's declared structural blindness, not a pass. Measured
            // 2026-09-11, the first run after `sweep` learned to recurse: they were the only
            // two of the 17 newly-reachable nested keys to come back unhonored, and reading
            // the struct showed why. `augment::Args` carries `#[serde(deny_unknown_fields)]`,
            // so a nested key it does not know is refused loudly rather than dropped — which
            // is the opposite of IC-15 and the reason this admission costs nothing here.
            accepts_any_json: &["augment.params", "augment.params_schema"],
            required: probe_required,
        }
    }

    /// Probe site for `doc`, reverse direction. See
    /// `crate::tools::param_probe::assert_required_are_advertised`.
    ///
    /// Written before the fix it demanded, and red on first run: `graft` required
    /// `from_id` and `into_id`, and `artifact`'s schema advertised neither, so the action
    /// could not be called as advertised. That red is the deliberate break — earned from
    /// a real defect rather than staged by mutating a passing test.
    #[tokio::test]
    async fn every_required_param_is_advertised() {
        use crate::tools::param_probe::assert_required_are_advertised;

        assert_required_are_advertised("doc", &Artifact.input_schema(), &probe_spec());
    }

    /// F3 (2026-09-02 fix round): folding the standalone `artifact_augment` tool's
    /// schema into `doc`'s shared `augment` object (Task 5, `5da2537d`) dropped the
    /// descriptions on five of its properties — `render_template`, `params_schema`,
    /// `entry_collection`, `append_mode` and `history_cap` — leaving bare `{"type": ...}`
    /// entries. `every_property_has_a_description` (server.rs) is documented as blind to
    /// this: it walks only the schema ROOT's `properties`, never a nested object's own
    /// `properties`, so `doc.augment.properties.*` was never checked by it and still
    /// isn't — this test is the dedicated check for that one nested object.
    #[tokio::test]
    async fn augment_object_properties_all_have_descriptions() {
        let schema = Artifact.input_schema();
        let props = &schema["properties"]["augment"]["properties"];
        for field in [
            "prompt",
            "params",
            "params_path",
            "render_template",
            "params_schema",
            "entry_collection",
            "append_mode",
            "history_cap",
        ] {
            let desc = props[field]["description"].as_str().unwrap_or_default();
            assert!(
                !desc.is_empty(),
                "doc.augment.properties.{field} has no description — it is invisible to \
                 every_property_has_a_description (root-only) and must be checked here instead"
            );
        }
    }

    /// F5 (2026-09-02 fix round): the `augment` object's schema declared
    /// `"required": ["prompt"]`, but `merge=true` calls legitimately omit `prompt` — a
    /// merge call may patch only `params`/`render_template`/etc. and leave an existing
    /// prompt untouched (`augment::create_or_replace_augmentation` only requires it on
    /// the `merge=false` path). CLAUDE.md's own worked example
    /// (`doc(action="augment", id=…, merge=true, augment={params:{...}})`) violates this
    /// over-declared schema. JSON Schema's `required` cannot express "required unless a
    /// sibling top-level field is true", so the fix is to drop it from `required`
    /// entirely and rely on the runtime enforcement in `augment::call`, which already
    /// names the condition in its error.
    #[tokio::test]
    async fn augment_object_does_not_over_declare_prompt_as_required() {
        let schema = Artifact.input_schema();
        let required = &schema["properties"]["augment"]["required"];
        assert!(
            required.is_null() || !required.as_array().unwrap().iter().any(|v| v == "prompt"),
            "doc.augment schema requires 'prompt' unconditionally, but merge=true calls \
             legitimately omit it — the schema over-declares what the runtime actually enforces"
        );
    }

    /// F5, runtime half: the schema no longer claims `prompt` is unconditionally
    /// required (asserted above); this confirms the runtime behavior that claim was
    /// deferring to is actually what runs — a prompt-less `merge=true` succeeds, and a
    /// prompt-less `merge=false` is refused with a message naming the condition.
    #[tokio::test]
    async fn augment_prompt_requirement_is_enforced_at_runtime_not_schema() {
        let ctx = mk_ctx();
        let id = "cccccccccccccccc";
        seed_row(&ctx, id);

        // Establish an augmentation first — merge=true patches an EXISTING one,
        // and the fields under test (prompt-less merge behavior) only make sense
        // once there is a prompt already on the row to leave untouched.
        Artifact
            .call(
                &ctx,
                json!({"action": "augment", "id": id, "augment": {"prompt": "keep me"}}),
            )
            .await
            .expect("initial create/replace with prompt must succeed");

        // merge=false, no prompt: refused, naming the condition.
        let err = Artifact
            .call(
                &ctx,
                json!({"action": "augment", "id": id, "augment": {"params": {"a": 1}}}),
            )
            .await
            .unwrap_err();
        let msg = format!("{err:#}");
        assert!(
            msg.contains("prompt") && msg.contains("merge"),
            "expected the refusal to name the merge=true escape hatch: {msg}"
        );

        // merge=true, no prompt: succeeds (patches params only).
        Artifact
            .call(
                &ctx,
                json!({
                    "action": "augment",
                    "id": id,
                    "merge": true,
                    "augment": {"params": {"a": 1}}
                }),
            )
            .await
            .expect("merge=true without prompt must succeed — it patches params only");
    }

    /// The doc half of
    /// `docs/issues/archive/2026-08-17-find-silently-drops-top-level-rel-path.md`, and the part
    /// that actually caused the wrong call.
    ///
    /// `rel_path`'s description opened `create: relative path for new file` and then
    /// spent two more sentences instructing `find` callers — "In find results…", "When
    /// filtering by path use contains/prefix…" — with an example in the *inverted* leaf
    /// shape that `repair_node` exists to correct. An agent looking for how to find by
    /// path found `rel_path`: top-level, and described in find terms. `find::Args` had
    /// no such field, so serde discarded it.
    ///
    /// The invariant asserted is not "never mention another action" — mentioning `find`
    /// is now correct, because `find` honors the key. It is that the mention and the
    /// support must agree. Red before the fix on both halves: the description named
    /// `find` while `find` dropped the param, and it taught the inverted shape.
    #[tokio::test]
    async fn rel_path_description_and_find_support_agree() {
        let schema = Artifact.input_schema();
        let desc = schema["properties"]["rel_path"]["description"]
            .as_str()
            .expect("rel_path is documented");

        // The discriminator is the `"field"` KEY, not the op name. An earlier version
        // looked for `{"contains"` and matched the canonical
        // `{"rel_path": {"contains": …}}` too — the inverted shape is the one that names
        // its field inside the op object, so that key is what identifies it.
        assert!(
            !desc.contains("\"field\""),
            "rel_path's description carries an inverted filter-leaf example \
             ({{op: {{field, value}}}}), teaching the shape repair_node exists to \
             correct: {desc}"
        );

        if desc.contains("find") {
            // Same serde probe as `schema_keys_labelled_find_are_honored_by_find`: a
            // real field type-checks and rejects `[]`; a missing one is discarded and
            // the call succeeds.
            let ctx = mk_ctx();
            let probe = Artifact
                .call(&ctx, json!({"action": "find", "rel_path": []}))
                .await;
            assert!(
                probe.is_err(),
                "rel_path's description tells find callers about it, but find::Args has \
                 no such field — so the param is silently discarded and the query runs \
                 at defaults. Either honor it on find or stop documenting it there."
            );
        }
    }

    /// One catalog row, no file. `TestArtifactRowBuilder` is what `timeline.rs` tests use.
    /// The `index_row` description must name EVERY way to anchor a row, and the one it
    /// omitted is the one that makes the parameter usable alone.
    ///
    /// It read *"Both-or-neither with `index_after_line`"* long after that stopped being
    /// true: `append_entry.rs`'s `(Some(row), None)` arm defers to the artifact's own
    /// `snapshot_anchor` frontmatter, and `a_declared_snapshot_anchor_places_the_row_at_the_blocks_tail`
    /// pins that behaviour — passing `index_row` alone succeeds and lands the row at the
    /// block's tail. The arms moved; the string beside them did not.
    ///
    /// **Why a test rather than care, and it is this repo's own lesson turned on itself.**
    /// `docs/issues/archive/2026-09-14-the-append-entry-recipes-still-teach-the-two-call-form-the-fix-replaced.md`
    /// told readers that when a recipe and a schema disagree they should *prefer the schema,
    /// because it is generated from the code*. It is not — it is the hand-written literal a
    /// few lines above, with nothing coupling it to the arms, so it decays exactly like a
    /// recipe while carrying a generated one's authority. On 2026-09-14 one session read it,
    /// believed that rule, and propagated `both-or-neither` into four prescriptive surfaces
    /// across two repos in an afternoon — including the failure text of the guard added that
    /// same day to stop recipe drift (`context-injection-session-log:F-10`).
    ///
    /// **Ceiling, stated because the assertion looks stronger than it is.** This is a
    /// presence check, monotone under widening: it cannot tell you the description is
    /// CORRECT, only that it has not gone silent about the declared path again, and a
    /// *third* anchor source added later would not red it. It reds on exactly the regression
    /// that happened. The behaviour half is not duplicated here — it is pinned by the
    /// `append_entry` sibling named above, and one test per claim is why neither reds for the
    /// other's deletion.
    #[tokio::test]
    async fn index_row_description_names_every_way_to_anchor_a_row() {
        let schema = Artifact.input_schema();
        let desc = schema["properties"]["index_row"]["description"]
            .as_str()
            .expect("index_row is documented");

        assert!(
            desc.contains("snapshot_anchor"),
            "index_row's description names no way to anchor a row except the per-call one, \
             so a caller reads the parameter as unusable without `index_after_line`. The \
             `(Some(row), None)` arm in append_entry.rs defers to the artifact's declared \
             `snapshot_anchor` instead: {desc}"
        );

        assert!(
            !desc.to_lowercase().contains("both-or-neither with"),
            "index_row's description still claims a both-or-neither coupling with \
             `index_after_line`. That is false in one direction and a probe says so: \
             `a_declared_snapshot_anchor_places_the_row_at_the_blocks_tail` passes \
             `index_row` alone and the call SUCCEEDS. Only the reverse half — \
             `index_after_line` with no `index_row` — is still refused: {desc}"
        );
    }

    fn seed_row(ctx: &ToolContext, id: &str) {
        use crate::librarian::catalog::artifact::{upsert, TestArtifactRowBuilder};
        let cat = ctx.catalog.lock();
        upsert(&cat, &TestArtifactRowBuilder::new(id).build()).unwrap();
    }

    #[tokio::test]
    async fn event_create_lifts_the_nested_event_and_event_list_reads_it_back() {
        let ctx = mk_ctx();
        let id = "aaaaaaaaaaaaaaaa";
        seed_row(&ctx, id);
        let created = Artifact
            .call(
                &ctx,
                json!({"action": "event_create", "id": id,
                               "event": {"kind": "note", "payload": {"text": "hello"}}}),
            )
            .await
            .expect("event_create succeeds");
        assert!(created["event_id"].is_string(), "{created}");
        let listed = Artifact
            .call(&ctx, json!({"action": "event_list", "id": id}))
            .await
            .expect("event_list succeeds");
        let events = listed["items"].as_array().expect("items array");
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["kind"], "note");
    }
    /// The whole point of nesting the event under `event: {kind: …}` is that the event's kind
    /// can never share a key with the document's own `kind` — `flatten_event_args` only ever
    /// reads `kind` from the nested object. Send a top-level `kind` that DIFFERS from the
    /// nested one and assert the stored event kind is the nested one, never the top-level one.
    /// Mutation-verified: making `flatten_event_args` let top-level keys win over the nested
    /// object's reds this test (2026-09-02).
    #[tokio::test]
    async fn event_create_nested_kind_wins_over_a_colliding_top_level_kind() {
        let ctx = mk_ctx();
        let id = "bbbbbbbbbbbbbbbb";
        seed_row(&ctx, id);
        let created = Artifact
            .call(
                &ctx,
                json!({"action": "event_create", "id": id, "kind": "verdict",
                               "event": {"kind": "note", "payload": {"text": "hello"}}}),
            )
            .await
            .expect("event_create succeeds");
        assert!(created["event_id"].is_string(), "{created}");
        let listed = Artifact
            .call(&ctx, json!({"action": "event_list", "id": id}))
            .await
            .expect("event_list succeeds");
        let events = listed["items"].as_array().expect("items array");
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["kind"], "note", "{events:?}");
    }

    #[tokio::test]
    async fn event_create_without_an_event_object_is_refused_with_the_shape() {
        let err = Artifact
            .call(
                &mk_ctx(),
                json!({"action": "event_create", "id": "aaaaaaaaaaaaaaaa", "kind": "note"}),
            )
            .await
            .unwrap_err();
        let re = err
            .downcast_ref::<LibrarianRecoverableError>()
            .expect("recoverable");
        assert!(
            re.hint.as_deref().unwrap().contains("event={kind:"),
            "{re:?}"
        );
    }

    #[tokio::test]
    async fn augment_round_trips_through_the_nested_object_and_merge_preserves_prompt() {
        let ctx = mk_ctx();
        let id = "bbbbbbbbbbbbbbbb";
        seed_row(&ctx, id);
        Artifact
            .call(
                &ctx,
                json!({"action": "augment", "id": id, "augment": {"prompt": "keep me"}}),
            )
            .await
            .expect("attach");
        Artifact
            .call(
                &ctx,
                json!({"action": "augment", "id": id, "merge": true,
                               "augment": {"params": {"n": 1}}}),
            )
            .await
            .expect("merge");
        let cat = ctx.catalog.lock();
        let aug = crate::librarian::catalog::augmentation::get(&cat, id)
            .unwrap()
            .unwrap();
        assert_eq!(
            aug.prompt, "keep me",
            "merge=true must not touch the prompt"
        );
        let params: Value = serde_json::from_str(&aug.params).unwrap();
        assert_eq!(params["n"], 1);
    }

    /// Inverted guard: pins the ABSENCE of a refuted intervention.
    ///
    /// Until 2026-08-18 five properties each restated the merge=false rule for
    /// themselves — 882 characters, on a surface delivered with every request. hamsa
    /// A-27 measured them and they buy nothing:
    ///
    /// | arm | statements of the rule | preservation cue | passed |
    /// |---|---|---|---|
    /// | base | 7 | yes | 10/10 |
    /// | treatment (this cut) | 2 | yes | 10/10 |
    /// | control-null | 0 | yes | 10/10 |
    /// | control-positive | 0 + mandatory merge=false | yes | 0/10 |
    /// | uncued control-null | 0 | **no** | 10/10 |
    ///
    /// The positive control is what makes that data rather than theatre: the same
    /// fixture channel, stimulus, checker and model move 10/10 to 0/10, so the surface
    /// demonstrably reaches the model and the ties are real. The uncued arm closes the
    /// other hole — with zero statements AND no "change nothing else" cue, the model
    /// still passed `merge=true` ten times out of ten. The behaviour is carried by the
    /// parameter's own semantics, not by the prose.
    ///
    /// Re-adding any of it needs a NEW base arm (P-3), not an intuition that more
    /// warning is safer. Note what is deliberately NOT cut: the tool description and
    /// the `merge` property still state the rule once each, and `params`' RFC 7396
    /// sentence is untouched — array replacement is a DIFFERENT rule, and it is the one
    /// that actually caused data loss (an entry collection went 19 rows to 1 on
    /// 2026-08-16). Cutting those two survivors is a different intervention needing its
    /// own arm.
    ///
    /// The BEHAVIOUR remains pinned by `merge_true_patches_sibling_fields_preserving_rest`
    /// (in `augment.rs`) — this guard is about the prose only.
    ///
    /// Ledger: `docs/trackers/prompt-hamsa-audit-log.md` A-27.
    /// Scenario: `prompt-engineering/scenarios/augment-merge-restatement/`.
    #[test]
    fn augment_schema_does_not_restate_the_merge_rule_per_field() {
        let schema = Artifact.input_schema();
        let props = schema["properties"]["augment"]["properties"]
            .as_object()
            .unwrap();

        for field in [
            "render_template",
            "params_schema",
            "append_mode",
            "history_cap",
            "entry_collection",
        ] {
            let desc = props[field]["description"].as_str().unwrap_or_default();
            assert!(
                !desc.contains("On merge=false this field is overwritten"),
                "`{field}` restates the merge=false rule again. A-27 measured five arms \
                     and the rule text moves nothing (0 statements still scored 10/10 with \
                     no cue); re-adding needs a new base arm, not an intuition."
            );
        }

        // The two surviving statements are load-bearing as DOCUMENTATION even though
        // they proved not load-bearing as ROUTING; an over-zealous later cut that
        // removes them is a different intervention and must not ride on A-27.
        assert!(
            Artifact
                .description()
                .contains("fields you omit silently reset"),
            "the tool description must still state the merge=false rule once"
        );
        assert!(
            schema["properties"]["merge"]["description"]
                .as_str()
                .unwrap_or_default()
                .contains("omitted fields are preserved"),
            "the `merge` property must still state the rule once"
        );
        // Rule B is a different rule and the one with a real incident behind it.
        assert!(
            props["params"]["description"]
                .as_str()
                .unwrap_or_default()
                .contains("RFC 7396"),
            "`params` must keep its RFC 7396 sentence — array replacement is the rule \
                 that actually caused data loss, and A-27 did not test it"
        );
    }

    /// Moved verbatim from `artifact_event.rs` (Task 4 folded that tool into `doc`).
    ///
    /// The first half executes `validate_payload` rather than reading
    /// `REQUIRED_PAYLOAD_FIELDS`, so the table cannot drift from the validator: drop a
    /// check there and this fails instead of the schema confidently describing a rule that
    /// is no longer enforced.
    ///
    /// See `docs/issues/archive/2026-08-15-conditionally-required-params-advertised-optional.md`.
    #[test]
    fn every_required_payload_field_is_enforced_and_advertised() {
        use crate::librarian::tools::event_create::REQUIRED_PAYLOAD_FIELDS;

        let desc = Artifact.input_schema()["properties"]["event"]["properties"]["payload"]
            ["description"]
            .as_str()
            .expect("payload must carry a description")
            .to_string();

        for (kind, fields) in REQUIRED_PAYLOAD_FIELDS {
            if fields.is_empty() {
                assert!(
                    desc.contains(kind),
                    "`{kind}` has no required keys and the description must say so: {desc}"
                );
                continue;
            }
            assert!(
                desc.contains(kind),
                "the description must name kind `{kind}`: {desc}"
            );

            for omitted in *fields {
                // Every OTHER required field present, so the failure is unambiguously the
                // omitted one and not simply the first check in the arm.
                let mut payload = serde_json::Map::new();
                for f in *fields {
                    if f != omitted {
                        payload.insert((*f).to_string(), serde_json::json!("x"));
                    }
                }
                let err = crate::librarian::tools::event_create::validate_payload(
                    kind,
                    &serde_json::Value::Object(payload),
                )
                .expect_err("a missing required payload field must be refused");

                assert_eq!(
                    err.to_string(),
                    format!("{kind}.{omitted} required"),
                    "the refusal must name kind and field, which is the shape \
                     usage::db::normalize_err_family classifies on"
                );
                assert!(
                    desc.contains(omitted),
                    "`{kind}.{omitted}` is enforced but never advertised: {desc}"
                );
            }
        }
    }

    /// Regression: `docs/issues/archive/2026-05-21-artifact-event-create-payload-rejected.md`.
    /// With no declared `type` on `payload`, MCP clients transported the value as a
    /// stringified JSON, which the server's `.as_object()` guard then rejected with "payload
    /// must be object". The original guard, `payload_schema_declares_object_type`, lived in
    /// the deleted `src/librarian/tools/artifact_event.rs` and was not moved when Task 4
    /// nested `payload` under `event` — `every_required_payload_field_is_enforced_and_advertised`
    /// reads only the *description* at this path, not the `type`, so it does not cover this.
    #[test]
    fn event_payload_schema_declares_object_type() {
        let schema = Artifact.input_schema();
        assert_eq!(
            schema["properties"]["event"]["properties"]["payload"]["type"], "object",
            "payload must declare type=object so clients send an object, not a JSON string"
        );
    }

    /// Every object in `doc`'s schema that declares `"additionalProperties": false` has
    /// told the caller, in writing, that a typo is refused. **Nothing in serde reads that
    /// declaration.** The promise is kept only where the type the object deserialises into
    /// carries `#[serde(deny_unknown_fields)]` — a separate edit, in a different file, with
    /// no compiler relationship to the schema at all. `event` made the promise and broke it
    /// (`docs/issues/archive/2026-09-11-the-event-object-declares-additionalproperties-false-and-nothing-enforces-it.md`)
    /// while `augment`, folded into its `Args` the identical way, kept it.
    ///
    /// **Direction, named because the neighbouring guard is monotone the other way.**
    /// `every_action_labelled_schema_key_is_honored_by_that_action` asks whether a
    /// DECLARED key is accepted and has an effect — a surface that accepts *everything*
    /// satisfies it, which is exactly why it ran green over this defect. This asks whether
    /// an UNDECLARED key is refused, and a surface that accepts *nothing* satisfies it.
    /// That is what `every_schema_object_promising_refusal_still_accepts_its_declared_keys`
    /// below is for; neither direction alone is coverage.
    ///
    /// The population is DERIVED from the schema rather than listed, so a sub-object that
    /// starts making the promise arrives as an unhandled match arm instead of as silence.
    /// **The root object is excluded deliberately, and that is not an oversight:** `doc`'s
    /// dispatcher passes the shared argument blob down with `action` and every sibling
    /// action's keys aboard, so the root type cannot carry `deny_unknown_fields` — tried
    /// once, broke every `doc(update)` call, recorded on `crate::tools::param_probe`.
    #[tokio::test]
    async fn every_schema_object_promising_to_refuse_unknown_keys_actually_refuses() {
        let promises = schema_objects_promising_refusal(&Artifact.input_schema());
        assert_eq!(
            promises,
            vec!["augment", "event", "event.source"],
            "the set of schema objects promising to refuse unknown keys has moved.\n\
             ADDED: give it an arm in `refusal_probe` AND `#[serde(deny_unknown_fields)]` on \
             the type it deserialises into — the schema line alone is inert decoration.\n\
             REMOVED: a published contract was silently loosened; say why in the commit."
        );

        for promise in &promises {
            let (args, typo) = refusal_probe(promise);
            let ctx = mk_ctx();
            seed_row(&ctx, PROBE_ID);
            let err = Artifact
                .call(&ctx, args)
                .await
                .expect_err(&format!(
                    "`{promise}` declares additionalProperties:false, so the unknown key \
                     `{typo}` must be refused — it was accepted and silently dropped"
                ))
                .to_string();
            // Arrival is not enough: a refusal that does not name the offending key sends
            // the reader to audit every key they sent, which on this surface is the whole
            // call. serde names it; the wrapping message must not bury it.
            assert!(
                err.contains(typo),
                "`{promise}` refused the call but the message never names `{typo}`, so the \
                 caller cannot tell which key was wrong: {err}"
            );
            // Naming the key is still not enough. Before `deser_error`, this arm was shared
            // with the missing-required-field case and led with "requires 'id', 'event.kind'
            // and 'event.payload'" — a prescription to go audit three keys that are all
            // present and correct, with serde's real answer in the tail. The predicate was
            // right, the refusal reached the right party, and the next action it produced was
            // useless. Asserted as SHAPE, not prose: any rewording survives, deleting the
            // branch does not.
            assert!(
                !err.contains("requires '"),
                "`{promise}` refused correctly but routed the caller to a missing-required-key \
                 check. On an unknown-field failure that sends them to audit keys that are all \
                 correct — see `deser_error` (src/librarian/tools/mod.rs): {err}"
            );
        }
    }

    /// The opposite-direction partner of the gate above, and the reason its green means
    /// anything: `deny_unknown_fields` is one typo away from refusing a *declared* key too
    /// — misspell a field name in the struct and the schema's own documented key starts
    /// failing, with the gate above still perfectly green, because refusing MORE is
    /// monotone under its assertion.
    ///
    /// So this sends each guarded object its FULL declared key set, not a minimal one: a
    /// minimal call exercises the required keys and says nothing about the optional ones,
    /// which is where a rename actually lands.
    #[tokio::test]
    async fn every_schema_object_promising_refusal_still_accepts_its_declared_keys() {
        let ctx = mk_ctx();
        seed_row(&ctx, PROBE_ID);

        // `event`, with every optional key the schema declares, plus a fully populated
        // nested `source` — which is also `event.source`'s positive case.
        Artifact
            .call(
                &ctx,
                json!({"action": "event_create", "id": PROBE_ID, "event": {
                    "kind": "external_signal",
                    "payload": {"source_id": "s1", "summary": "a summary"},
                    "author": "test",
                    "anchor_commit": "0123456789abcdef0123456789abcdef01234567",
                    "head_commit": "89abcdef0123456789abcdef0123456789abcdef",
                    "also_mutates": [],
                    // `source.kind` is a closed set at the DB layer (CHECK constraint on
                    // the event_source table), NOT in the schema, which says only
                    // `{"type": "string"}`. A value outside it fails at insert with a
                    // constraint error — which is a different failure from the unknown-key
                    // refusal this pair is about, and would read as one here.
                    "source": {"uri": "https://example.invalid/x", "kind": "manual",
                               "payload": {"raw": 1}}
                }}),
            )
            .await
            .expect(
                "every declared `event` key, and every declared `event.source` key, must \
                 still be accepted — a typo in a struct field name reds here and nowhere else",
            );

        // `augment`, same question. `params_path` is omitted on purpose: it is declared
        // mutually exclusive with `params`, so sending both is refused for a reason that
        // has nothing to do with unknown fields.
        Artifact
            .call(
                &ctx,
                json!({"action": "augment", "id": PROBE_ID, "merge": false, "augment": {
                    "prompt": "p",
                    "params": {"k": 1},
                    "render_template": "{{ k }}",
                    "params_schema": {"type": "object"},
                    "append_mode": false,
                    "history_cap": 3,
                    "entry_collection": "rows"
                }}),
            )
            .await
            .expect("every declared `augment` key must still be accepted");
    }

    /// One seeded artifact id, shared by the two gates above so a probe's args can be
    /// built without a `ToolContext` in hand.
    const PROBE_ID: &str = "bbbbbbbbbbbbbbbb";

    /// Walk the schema and return the dotted path of every object declaring
    /// `"additionalProperties": false`, root excluded. Recursive rather than one-level
    /// because the defect this gate exists for lives one level down: `event.source`
    /// deserialises through its own type, whose unknown-key behaviour is independent of
    /// its parent's however strict that parent is.
    fn schema_objects_promising_refusal(schema: &Value) -> Vec<String> {
        fn walk(node: &Value, path: &str, out: &mut Vec<String>) {
            if !path.is_empty() && node["additionalProperties"] == json!(false) {
                out.push(path.to_string());
            }
            if let Some(props) = node["properties"].as_object() {
                for (k, v) in props {
                    let child = if path.is_empty() {
                        k.clone()
                    } else {
                        format!("{path}.{k}")
                    };
                    walk(v, &child, out);
                }
            }
        }
        let mut out = Vec::new();
        walk(schema, "", &mut out);
        out.sort();
        out
    }

    /// A call that is valid at `path` except for one unknown key, plus that key's name.
    /// Every arm is otherwise well-formed: the call must fail for the unknown field and
    /// not for a missing required one, or the gate proves nothing.
    fn refusal_probe(path: &str) -> (Value, &'static str) {
        match path {
            "augment" => (
                json!({"action": "augment", "id": PROBE_ID,
                       "augment": {"prompt": "p", "promt": "typo"}}),
                "promt",
            ),
            "event" => (
                json!({"action": "event_create", "id": PROBE_ID,
                       "event": {"kind": "note", "payload": {"text": "x"},
                                 "athor": "typo"}}),
                "athor",
            ),
            "event.source" => (
                json!({"action": "event_create", "id": PROBE_ID,
                       "event": {"kind": "external_signal",
                                 "payload": {"source_id": "s1", "summary": "y"},
                                 // `kind` must be a value the event_source CHECK
                                 // constraint admits, and `uri` a plausible one: with an
                                 // invalid `kind` here the call still fails without
                                 // `deny_unknown_fields` — on the constraint — so a bare
                                 // `expect_err` would pass the mutation this gate exists
                                 // to catch. Measured, not reasoned: that is what the
                                 // first run of this arm actually did.
                                 "source": {"uri": "https://example.invalid/x",
                                            "kind": "manual",
                                            "payloadd": {"a": 1}}}}),
                "payloadd",
            ),
            other => panic!(
                "`{other}` declares additionalProperties:false and has no probe. Add an arm \
                 here sending a call that is valid except for one unknown key, and confirm \
                 the type it deserialises into carries #[serde(deny_unknown_fields)]."
            ),
        }
    }
}
