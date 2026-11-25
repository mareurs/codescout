use anyhow::Result;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Value};

use super::{LibrarianRecoverableError, ToolContext};
use crate::librarian::catalog::dual_write::{TwinWhat, TwinWrite};
use crate::librarian::catalog::event_text::{splice_event, EventSource, EventText};
use crate::librarian::catalog::{event_edges, events, sources};

fn any_value_schema(_g: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({})
}

fn source_schema(_g: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "type": ["object", "null"],
        "properties": {
            "uri": {"type": "string"},
            "kind": {"type": "string"},
            "payload": {}
        },
        "required": ["uri", "kind"],
        "additionalProperties": false
    })
}

/// **`deny_unknown_fields` is safe HERE while being unavailable on the shared `doc`
/// schema — the difference is what reaches this type.** `crate::tools::param_probe`'s
/// module doc records the attribute being tried once and breaking every `doc(update)`
/// call, because that dispatcher passes the shared argument blob straight down, so
/// `action` and every sibling action's key arrive as unknown fields. `flatten_event_args`
/// (`crate::librarian::tools::artifact`) does not: it builds a fresh map from the `event`
/// object's own keys plus `artifact_id`, so a sibling's key can never reach here.
/// `augment::Args` is reached the same way, through `flatten_augment_args`, and has
/// carried the attribute all along — this closes the asymmetry, it does not open a
/// new one.
///
/// Without it the `"additionalProperties": false` that `event` declares in that schema is
/// a promise serde never reads: `event={kind, payload, athor: "me"}` recorded the event
/// and discarded the typo, against a schema that told the caller it would be refused
/// (`IC-15`, accepted-parameter-silently-dropped).
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Args {
    pub artifact_id: String,
    pub kind: String,
    #[schemars(schema_with = "any_value_schema")]
    pub payload: Value,
    #[serde(default)]
    pub anchor_commit: Option<String>,
    #[serde(default)]
    pub head_commit: Option<String>,
    #[serde(default)]
    pub parent_event_id: Option<String>,
    #[serde(default)]
    pub also_mutates: Option<Vec<String>>,
    #[serde(default)]
    pub resolves_intent_event_id: Option<String>,
    #[serde(default)]
    #[schemars(schema_with = "source_schema")]
    pub source: Option<SourceArg>,
    #[serde(default)]
    pub author: Option<String>,
}

/// Carries the attribute for the same reason as [`Args`], and is a SECOND guarded site
/// rather than a consequence of that one: `source` deserialises through this type's own
/// impl, which ignores unknown keys however strict its parent is.
///
/// The LIVE schema for this object is the hand-written `event.source` block in
/// `artifact.rs`, which says `"additionalProperties": false` to match — and
/// `every_schema_object_promising_to_refuse_unknown_keys_actually_refuses` pins that pair
/// together, in both directions. `source_schema` above is the schemars mirror feeding
/// `Args`'s derived `JsonSchema`, and is **INERT**: no `schema_for` call site exists in
/// this crate, so nothing materialises it, no test covers it, and it is kept in step by
/// hand. Do not read its agreement as coverage — do read it as the copy to update if that
/// derive is ever wired to a published surface.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SourceArg {
    pub uri: String,
    pub kind: String,
    #[serde(default)]
    #[schemars(schema_with = "any_value_schema")]
    pub payload: Option<Value>,
}

pub(crate) const ALLOWED_KINDS: &[&str] = &[
    "note",
    "reviewed",
    "status_change",
    "field_patch",
    "superseded_by",
    "external_signal",
    "intent",
    "verdict",
];

/// Per-artifact write lock registry.
///
/// `event_create::call` acquires a per-artifact-id lock that spans the
/// frontmatter mutation, parent-event lookup, and the row + edges
/// transaction. Two concurrent calls on the same artifact serialise
/// (preventing interleaved frontmatter writes and ensuring the
/// parent_event_id chain forms a line, not a fan). Calls on different
/// artifacts do not contend.
///
/// Memory grows linearly with the number of distinct artifact ids ever
/// seen in this process. Acceptable at v1 catalog sizes; revisit if the
/// catalog grows past tens of thousands of artifacts in long-lived
/// servers.
#[derive(Default)]
pub(super) struct WriteLockRegistry {
    inner: parking_lot::Mutex<
        std::collections::HashMap<String, std::sync::Arc<tokio::sync::Mutex<()>>>,
    >,
}

impl WriteLockRegistry {
    pub(super) fn lock_for(&self, artifact_id: &str) -> std::sync::Arc<tokio::sync::Mutex<()>> {
        let mut g = self.inner.lock();
        g.entry(artifact_id.to_string())
            .or_insert_with(|| std::sync::Arc::new(tokio::sync::Mutex::new(())))
            .clone()
    }
}

static WRITE_LOCKS: std::sync::OnceLock<WriteLockRegistry> = std::sync::OnceLock::new();

pub(super) fn write_locks() -> &'static WriteLockRegistry {
    WRITE_LOCKS.get_or_init(WriteLockRegistry::default)
}

/// Payload fields each event `kind` requires, as [`validate_payload`] enforces them.
///
/// Exists so `artifact_event`'s `payload` schema can *say* what it requires. That
/// description read only "create: event payload (a JSON object)" and named none of the
/// nine fields below, which is the same defect as `edit_code.body` and `artifact.patch`
/// — a param required only for certain values of another param, advertised as though it
/// were free-form. Here it is nested one level deeper: the requirement is on
/// `payload.<field>` conditional on `kind`, which flat JSON Schema `required` cannot
/// express at all.
///
/// Measured: `artifact_event` ran a 50% error rate over the 2026-07 window, and every
/// failure was a missing per-kind payload field. Those errors carry no `err_family`, so
/// the family-based sweep that found the sibling instances could not see them — TU-9 in
/// `docs/trackers/archive/2026-08-15-tool-usage-investigation.md` found them by a different route
/// and asked for exactly this.
///
/// `validate_payload` is deliberately NOT rewritten to read this table: `field_patch.to`
/// accepts any JSON value while every other field must be a string, and collapsing that
/// distinction would be a silent behaviour change. Agreement between the two is proved by
/// `every_required_payload_field_is_enforced_and_advertised`, which executes the validator
/// rather than trusting the table.
///
/// See `docs/issues/archive/2026-08-15-conditionally-required-params-advertised-optional.md`.
pub const REQUIRED_PAYLOAD_FIELDS: &[(&str, &[&str])] = &[
    ("note", &["text"]),
    ("reviewed", &[]),
    ("status_change", &["to"]),
    ("field_patch", &["field", "to"]),
    ("superseded_by", &["target_artifact_id"]),
    ("external_signal", &["source_id", "summary"]),
    ("intent", &["hypothesis"]),
    ("verdict", &["outcome"]),
];

/// Render [`REQUIRED_PAYLOAD_FIELDS`] as the requirement clause for the `payload` schema.
///
/// Generated rather than hand-written so a new event kind cannot be added to the validator
/// and silently left out of what the tool advertises.
pub fn payload_requirements_sentence() -> String {
    let with_required = REQUIRED_PAYLOAD_FIELDS
        .iter()
        .filter(|(_, fields)| !fields.is_empty())
        .map(|(kind, fields)| format!("{kind}→{}", fields.join("+")))
        .collect::<Vec<_>>()
        .join("; ");
    let no_required = REQUIRED_PAYLOAD_FIELDS
        .iter()
        .filter(|(_, fields)| fields.is_empty())
        .map(|(kind, _)| *kind)
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "REQUIRED keys depend on `kind`: {with_required}. \
         No required keys: {no_required}. \
         Omitting one is refused with `<kind>.<field> required`."
    )
}

pub(crate) fn validate_payload(kind: &str, p: &Value) -> Result<()> {
    let obj = p
        .as_object()
        .ok_or_else(|| LibrarianRecoverableError::new("payload must be object"))?;
    match kind {
        "note" => {
            obj.get("text")
                .and_then(|v| v.as_str())
                .ok_or_else(|| LibrarianRecoverableError::new("note.text required"))?;
        }
        "reviewed" => { /* both fields optional */ }
        "status_change" => {
            obj.get("to")
                .and_then(|v| v.as_str())
                .ok_or_else(|| LibrarianRecoverableError::new("status_change.to required"))?;
        }
        "field_patch" => {
            obj.get("field")
                .and_then(|v| v.as_str())
                .ok_or_else(|| LibrarianRecoverableError::new("field_patch.field required"))?;
            obj.get("to")
                .ok_or_else(|| LibrarianRecoverableError::new("field_patch.to required"))?;
        }
        "superseded_by" => {
            obj.get("target_artifact_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| {
                    LibrarianRecoverableError::new("superseded_by.target_artifact_id required")
                })?;
        }
        "external_signal" => {
            obj.get("source_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| {
                    LibrarianRecoverableError::new("external_signal.source_id required")
                })?;
            obj.get("summary").and_then(|v| v.as_str()).ok_or_else(|| {
                LibrarianRecoverableError::new("external_signal.summary required")
            })?;
        }
        "intent" => {
            obj.get("hypothesis")
                .and_then(|v| v.as_str())
                .ok_or_else(|| LibrarianRecoverableError::new("intent.hypothesis required"))?;
        }
        "verdict" => {
            let outcome = obj
                .get("outcome")
                .and_then(|v| v.as_str())
                .ok_or_else(|| LibrarianRecoverableError::new("verdict.outcome required"))?;
            if !matches!(outcome, "confirmed" | "refuted" | "partial" | "abandoned") {
                return Err(LibrarianRecoverableError::new(
                    "verdict.outcome must be confirmed|refuted|partial|abandoned",
                ));
            }
        }
        _ => unreachable!(),
    }
    Ok(())
}

fn apply_payload_to_frontmatter(
    ctx: &ToolContext,
    artifact_id: &str,
    kind: &str,
    payload: &Value,
) -> Result<()> {
    // A lifecycle entry's status, title and tags are written by `doc(action="update")` alone,
    // which also records the change in the entry's `log`; refuse before any write.
    let names_entry_field = match kind {
        "status_change" => true,
        "field_patch" => payload
            .get("field")
            .and_then(|v| v.as_str())
            .is_some_and(|f| {
                matches!(f, "status" | "title" | "tags")
                    || crate::librarian::lifecycle::write::is_reserved_name(f)
            }),
        _ => false,
    };
    if names_entry_field {
        let abs_path = {
            let cat = ctx.catalog.lock();
            crate::librarian::catalog::artifact::get(&cat, artifact_id)?.map(|row| row.abs_path)
        };
        if let Some(abs_path) = abs_path {
            if super::places_as_entry(ctx, &abs_path)? {
                return Err(super::entry_status_refusal(
                    "use doc(action=\"update\", patch={\"status\": \"<word>\"}) to change an \
                     entry's status",
                ));
            }
        }
    }
    match kind {
        "status_change" => {
            let to = payload.get("to").and_then(|v| v.as_str()).unwrap(); // already validated above
            crate::librarian::tools::update::write_field_to_frontmatter(
                ctx,
                artifact_id,
                "status",
                &Value::String(to.into()),
            )?;
        }
        "field_patch" => {
            let field = payload.get("field").and_then(|v| v.as_str()).unwrap(); // already validated above
            let to = payload.get("to").unwrap(); // already validated above
            crate::librarian::tools::update::write_field_to_frontmatter(
                ctx,
                artifact_id,
                field,
                to,
            )?;
        }
        _ => {}
    }
    Ok(())
}
// clippy 1.96 (Windows toolchain) false-positives `missing_const_for_thread_local`
// here even though the initializer already uses `const { ... }`. Scoped allow.
#[allow(clippy::missing_const_for_thread_local)]
/// Generate a monotonic ULID — guarantees strict-monotonic ordering even when
/// multiple events are created within the same millisecond. Without this,
/// `ulid::Ulid::new()` uses fresh random bits per ID, and two IDs sharing a
/// timestamp millisecond would have an unpredictable relative sort order.
/// The `Generator` increments the random portion when a same-ms collision
/// would occur, so `id_n > id_{n-1}` always holds.
pub(super) fn next_monotonic_id() -> String {
    use std::cell::RefCell;
    thread_local! {
        static GENERATOR: RefCell<ulid::Generator> = const { RefCell::new(ulid::Generator::new()) };
    }
    GENERATOR.with(|g| {
        g.borrow_mut()
            .generate()
            .expect("ulid monotonic overflow within single ms — astronomically unlikely")
            .to_string()
    })
}

/// True when `uri` is a path on THIS machine rather than a reference another reader can follow:
/// an absolute Unix path, a Windows drive or UNC path, or a `file:` URI. The event section is
/// committed text, so a machine path in it would be published with the document.
fn holds_machine_path(uri: &str) -> bool {
    let u = uri.trim();
    u.starts_with('/')
        || u.starts_with('\\')
        || u.to_ascii_lowercase().starts_with("file:")
        || matches!(u.as_bytes(), [d, b':', b'\\' | b'/', ..] if d.is_ascii_alphabetic())
}

/// A `source.uri` is written into the document's event section unchanged, so it must be a
/// reference that holds on another machine: a URL, an identifier, or a path relative to the
/// repository. The refusal does not repeat the value, which may be the very path it refuses.
fn validate_source(source: Option<&SourceArg>) -> Result<()> {
    match source {
        Some(s) if holds_machine_path(&s.uri) => Err(LibrarianRecoverableError::with_hint(
            "event.source.uri holds an absolute file path or a file: URI",
            "The uri is written into the document, which is committed. Pass a URL, an \
             identifier, or a path relative to the repository.",
        )),
        _ => Ok(()),
    }
}

/// Argument parse for `event_create` (on the flattened args): pure, no catalog or filesystem
/// access — deserialisation plus the kind and payload checks. `call` runs it first, and
/// [`preflight`] runs it alone so the worktree write guard can sit behind it.
fn parse_args(args: Value) -> Result<Args> {
    let a: Args = serde_json::from_value(args).map_err(|e| {
        super::deser_error(
            e,
            "event_create",
            "doc(action=\"event_create\") requires 'id', 'event.kind' and 'event.payload'",
            "e.g. doc(action=\"event_create\", id=\"<key>\", event={kind: \"note\", payload: {\"text\": \"...\"}}). Required payload keys depend on kind: note->text, status_change->to, field_patch->field+to, verdict->outcome.",
        )
    })?;

    if !ALLOWED_KINDS.contains(&a.kind.as_str()) {
        return Err(LibrarianRecoverableError::with_hint(
            format!("unknown event kind: {}", a.kind),
            format!("allowed: {}", ALLOWED_KINDS.join(", ")),
        ));
    }
    validate_payload(&a.kind, &a.payload)?;
    validate_source(a.source.as_ref())?;
    Ok(a)
}

/// The part of `call` that cannot write: refuses a malformed call with the tool's own error.
/// See `artifact::preflight`.
pub(crate) fn preflight(args: &Value) -> Result<()> {
    parse_args(args.clone()).map(|_| ())
}

/// The document an event's text twin goes into: its path and the bytes read from it.
struct TwinDocument {
    path: std::path::PathBuf,
    text: String,
}
/// How `event_create` names itself and its text in the error that follows a failed catalog write.
pub(super) const TWIN_WHAT: TwinWhat = TwinWhat {
    caller: "event_create",
    recorded: "event",
    added: "section",
};

/// `Some(reason)` when the document at `abs_path` is one that code or a harness reads by its
/// content, so a live event writes no text twin into it (E7a O2). Judged from the path and the
/// checkout's `book.toml` files ([`crate::librarian::cutover::code_refs::read_by_a_program`]); a
/// path under no git root and no managed root is judged by no rule.
pub(super) fn read_by_a_program_refusal(
    ctx: &ToolContext,
    abs_path: &std::path::Path,
) -> Option<&'static str> {
    let root = crate::librarian::current_project::lookup_git_root(abs_path).or_else(|| {
        super::managed_roots(ctx)
            .into_iter()
            .find(|root| abs_path.starts_with(root))
    })?;
    let rel = abs_path.strip_prefix(&root).ok()?.to_string_lossy();
    crate::librarian::cutover::code_refs::read_by_a_program(&root, &rel)
        .then_some(crate::librarian::catalog::event_text::TWIN_READ_BY_PROGRAM)
}

/// What the reasons of `event_text::shared_document_refusal` start with; the old arm's own skip
/// `not a single-writer document` (no `single_writer: true`) has no `: ` after it (E7b-1 R4).
const SHARED_DOCUMENT_PREFIX: &str = "not a single-writer document: ";

/// The refusal of `event_create` for the shared document of row `id` (E7b-1 R4), naming it by
/// `document_label`, never by its path.
fn shared_document_error(
    cat: &crate::librarian::catalog::Catalog,
    id: &str,
    reason: &str,
) -> anyhow::Error {
    let shown = crate::librarian::catalog::artifact::get(cat, id)
        .ok()
        .flatten()
        .map(|row| crate::librarian::catalog::dual_write::document_label(&row.abs_path))
        .unwrap_or_else(|| "the document".to_string());
    LibrarianRecoverableError::new(crate::librarian::catalog::event_text::refusal_on_shared(
        "event_create",
        &shown,
        reason,
    ))
}

/// The document at the write target when it takes a text twin of this event kind on the old
/// catalog's arm: a home (any document but a ledger or a collection index, and not one that code
/// or a harness reads by content) whose frontmatter has `single_writer: true`; or the reason it
/// takes no text twin. A document whose file cannot be read has its own reason, which names the cause by the
/// document's label and never by its path. The rules about the kind and the document's text are
/// `event_text::twin_home_refusal`'s, shared with the cutover. The reasons that start with
/// [`SHARED_DOCUMENT_PREFIX`] are the ones `call` refuses (E7b-1 R4); every other `Err` is a skip.
/// `landing` is the file the write will go into when the row's own path is not it: the worktree's
/// copy of a main-checkout row that is not forked yet (`worktree::write_landing`).
fn single_writer_target(
    ctx: &ToolContext,
    cat: &crate::librarian::catalog::Catalog,
    artifact_id: &str,
    kind: &str,
    landing: Option<&std::path::Path>,
) -> std::result::Result<TwinDocument, String> {
    if let Some(reason) = crate::librarian::catalog::event_text::twin_kind_refusal(kind) {
        return Err(reason.to_string());
    }
    let Ok(Some(row)) = crate::librarian::catalog::artifact::get(cat, artifact_id) else {
        return Err("the document has no row".to_string());
    };
    let path = landing.map_or(row.abs_path, std::path::Path::to_path_buf);
    if let Some(reason) = read_by_a_program_refusal(ctx, &path) {
        return Err(reason.to_string());
    }
    let text =
        match crate::librarian::read_door::ReadDoor::new(super::managed_roots(ctx)).text(&path) {
            Ok(text) => text,
            Err(e) => {
                use crate::librarian::catalog::dual_write::{document_label, without_path};
                let label = document_label(&path);
                return Err(format!(
                    "document unreadable: {}",
                    without_path(&e.to_string(), &path, &label)
                ));
            }
        };
    if let Some(reason) = crate::librarian::catalog::event_text::twin_home_refusal(&text, kind) {
        return Err(reason.to_string());
    }
    // The old catalog's arm writes a text twin only into a single-writer document, as it did
    // before E7a. Any home document takes one on the derived arm and in the cutover (R3); a file
    // that this arm leaves alone keeps its mtime, which the old catalog's freshness reads. This
    // arm goes with the old catalog in E7c: delete this condition then.
    let single_writer = matches!(
        crate::librarian::frontmatter::parse(&text),
        Ok((Some(fm), _)) if fm.extra.get("single_writer") == Some(&serde_json::Value::Bool(true))
    );
    if !single_writer {
        return Err("not a single-writer document".to_string());
    }
    Ok(TwinDocument { path, text })
}

/// The grammar form of each `also_mutates` id, or the reason the twin is skipped: a target that
/// the grammar cannot name (outside the key space, shared key, no git repository) skips the whole
/// twin, and the row stays.
fn twin_mutates_forms(
    cat: &crate::librarian::catalog::Catalog,
    doc_path: &std::path::Path,
    ids: &[String],
) -> std::result::Result<Vec<String>, String> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let Some(root) = crate::librarian::current_project::lookup_git_root(doc_path) else {
        return Err("target not nameable: the document lies in no git repository".to_string());
    };
    ids.iter()
        .map(|id| {
            crate::librarian::catalog::cite_text::grammar_form_of(&cat.conn, &root, id)
                .map_err(|e| format!("target not nameable: {e:#}"))
        })
        .collect()
}

/// The refusal of `resolves_intent_event_id` on an event that is not a `verdict`: it needs no row.
pub(super) fn refuse_resolves_on_another_kind(a: &Args) -> Result<()> {
    if a.resolves_intent_event_id.is_some() && a.kind != "verdict" {
        return Err(LibrarianRecoverableError::new(
            "resolves_intent_event_id only valid on verdict events",
        ));
    }
    Ok(())
}

/// The intent check of a verdict's `resolves_intent_event_id` `target`: an `intent` event that no
/// verdict resolves yet. Reads the events of the catalog the caller holds.
pub(super) fn refuse_unresolvable_intent(
    cat: &crate::librarian::catalog::Catalog,
    target: &str,
) -> Result<()> {
    let target_kind: Option<String> = cat
        .conn
        .query_row(
            "SELECT kind FROM events WHERE id=?1",
            rusqlite::params![target],
            |r| r.get(0),
        )
        .ok();
    match target_kind.as_deref() {
        Some("intent") => {}
        Some(k) => {
            return Err(LibrarianRecoverableError::new(format!(
                "target event {target} is kind={k}, not intent"
            )))
        }
        None => {
            return Err(LibrarianRecoverableError::new(format!(
                "target event {target} not found"
            )))
        }
    }
    if !event_edges::incoming_by_rel(cat, target, "resolves")?.is_empty() {
        return Err(LibrarianRecoverableError::new(format!(
            "intent {target} already resolved"
        )));
    }
    Ok(())
}

/// The rows one event writes in `event_create`'s one transaction: the event, a `supersedes` link,
/// the source it was triggered by, and its edges (`parent`, `triggered_by`, `mutates`, `resolves`).
pub(super) struct EventRecord {
    event: events::EventRow,
    link: Option<crate::librarian::catalog::links::LinkRow>,
    source: Option<sources::SourceRow>,
    edges: Vec<event_edges::EdgeRow>,
}

impl EventRecord {
    /// The rows of the event `id` of `a` on the row `artifact_id`, made at `now`: `parent` its
    /// parent event, `superseded` the row a `superseded_by` event links to, `mutates` the rows of
    /// its `also_mutates`.
    pub(super) fn new(
        a: &Args,
        artifact_id: &str,
        id: &str,
        now: i64,
        parent: Option<String>,
        superseded: Option<String>,
        mutates: &[String],
    ) -> Result<Self> {
        let event = events::EventRow {
            id: id.to_string(),
            artifact_id: artifact_id.to_string(),
            kind: a.kind.clone(),
            payload: serde_json::to_string(&a.payload)?,
            anchor_commit: a.anchor_commit.clone(),
            head_commit: a.head_commit.clone(),
            author: a.author.clone(),
            created_at: now,
        };
        let link = superseded.map(|dst_id| crate::librarian::catalog::links::LinkRow {
            src_id: artifact_id.to_string(),
            dst_id,
            rel: "supersedes".into(),
            created_at: now,
        });
        let edge = |dst_event_id: Option<String>,
                    dst_artifact_id: Option<String>,
                    dst_source_id: Option<String>,
                    rel: &str| event_edges::EdgeRow {
            src_event_id: id.to_string(),
            dst_event_id,
            dst_artifact_id,
            dst_source_id,
            rel: rel.into(),
        };
        let mut edges = Vec::new();
        if let Some(p) = parent {
            edges.push(edge(Some(p), None, None, "parent"));
        }
        let source = a.source.as_ref().map(|s| {
            let src_id = format!("{}:{}", s.kind, s.uri);
            edges.push(edge(None, None, Some(src_id.clone()), "triggered_by"));
            sources::SourceRow {
                id: src_id,
                uri: s.uri.clone(),
                kind: s.kind.clone(),
                payload: s.payload.as_ref().map(|p| p.to_string()),
                ingested_at: now,
            }
        });
        for art in mutates {
            edges.push(edge(None, Some(art.clone()), None, "mutates"));
        }
        if let Some(target) = a.resolves_intent_event_id.clone() {
            edges.push(edge(Some(target), None, None, "resolves"));
        }
        Ok(Self {
            event,
            link,
            source,
            edges,
        })
    }

    /// Insert the rows inside the transaction `tx` the caller holds: the source, the link, the
    /// event, its edges.
    pub(super) fn insert(&self, tx: &rusqlite::Connection) -> Result<()> {
        if let Some(s) = &self.source {
            sources::upsert_with(tx, s)?;
        }
        if let Some(l) = &self.link {
            crate::librarian::catalog::links::insert_with(tx, l)?;
        }
        events::insert_with(tx, &self.event)?;
        #[cfg(test)]
        if tests::INJECT_FAIL_AFTER_EVENT_INSERT.with(|c| {
            let v = c.get();
            c.set(false);
            v
        }) {
            anyhow::bail!("test injection: forced failure after event insert");
        }
        event_edges::insert_many_in_tx(tx, &self.edges)?;
        Ok(())
    }
}

/// The text twin of the event `id` of `a`, made at `now`, with `parent` and the grammar forms
/// `mutates` of its `also_mutates`.
pub(super) fn event_text(
    a: &Args,
    id: &str,
    now: i64,
    parent: Option<String>,
    mutates: Vec<String>,
) -> EventText {
    EventText {
        id: id.to_string(),
        kind: a.kind.clone(),
        created_at_ms: now,
        author: a.author.clone(),
        anchor_commit: a.anchor_commit.clone(),
        head_commit: a.head_commit.clone(),
        parent,
        resolves: a.resolves_intent_event_id.clone(),
        source: a.source.as_ref().map(|s| EventSource {
            kind: s.kind.clone(),
            uri: s.uri.clone(),
            payload: s.payload.clone(),
        }),
        mutates,
        payload: a.payload.clone(),
    }
}

/// The refusal of a text twin `splice_event` cannot add to the document.
pub(super) fn splice_refusal(e: anyhow::Error) -> anyhow::Error {
    LibrarianRecoverableError::new(format!(
        "event_create: the event could not be added to the document, so nothing was recorded: \
         {e:#}"
    ))
}

/// A `note`'s text as an observation of the row `artifact_id`, best effort, on the catalog the
/// caller holds.
pub(super) fn observe(
    cat: &crate::librarian::catalog::Catalog,
    a: &Args,
    artifact_id: &str,
    now: i64,
) {
    if a.kind == "note" {
        if let Some(text) = a.payload.get("text").and_then(|v| v.as_str()) {
            let obs = crate::librarian::catalog::observations::ObservationRow {
                id: None,
                artifact_id: artifact_id.to_string(),
                text: text.to_string(),
                source: a.author.clone(),
                created_at: now,
            };
            let _ = crate::librarian::catalog::observations::insert(cat, &obs);
        }
    }
}

/// The answer of `event_create`, on either arm.
pub(super) fn answer(a: &Args, id: &str, parent: Option<String>, text_twin: String) -> Value {
    json!({
        "event_id": id,
        "parent_event_id": parent,
        "anchor_commit": a.anchor_commit,
        "head_commit": a.head_commit,
        "text_twin": text_twin,
    })
}

pub async fn call(ctx: &ToolContext, args: Value) -> Result<Value> {
    let a = parse_args(args.clone())?;

    // E6b (R10, R17, R26): with the write gate open, `artifact_id` and the nested refs are the text
    // the caller typed (the door left them) and the checkout's derived index names each document; a
    // refusal there is the answer. Only a document the index does not hold (a hex id only the old
    // catalog holds) comes back here for the old arm.
    if let Some(project) = super::derived_writes_open(ctx)? {
        if let Some(out) = super::event_create_derived::call(ctx, project, &a).await? {
            return Ok(out);
        }
    }
    // The old arm resolves its own refs (R26): a hex id is only trimmed, so an id the door resolved
    // is unchanged, and a key that reached here unresolved (the gate closed since the door, a direct
    // caller) gets the old resolver's answer.
    let mut args = args;
    super::doc_ref::resolve_event_fields(ctx, &mut args)?;
    let mut a = parse_args(args)?;
    a.artifact_id = super::doc_ref::resolve_one(
        ctx,
        "id",
        &a.artifact_id,
        crate::librarian::catalog::cite_text::KeyUse::Write,
    )?;

    let a = {
        let mut cat = ctx.catalog.lock();
        // E7b-1 R4: judge the document the id names BEFORE the fork, so a refusal leaves no shadow
        // row, `worktree_fork` event, `worktree_of` link or registration. The text judged is the
        // file the note will be written into: the shadow's when it exists, else the worktree's copy
        // at the shadow's path (a first fork), else the row's own. The refusal inside the event
        // transaction below stays as the second line of defence: it fires when the file changed
        // between the two reads.
        let (judged, landing) = super::worktree::write_landing(&cat, ctx, &a.artifact_id)?;
        if let Err(reason) = single_writer_target(ctx, &cat, &judged, &a.kind, landing.as_deref()) {
            if reason.starts_with(SHARED_DOCUMENT_PREFIX) {
                return Err(shared_document_error(&cat, &judged, &reason));
            }
        }
        let artifact_id = super::worktree::resolve_write_target(&mut cat, ctx, &a.artifact_id)?;
        Args { artifact_id, ..a }
    };

    let _write_guard = write_locks().lock_for(&a.artifact_id).lock_owned().await;

    if let Some(ref target) = a.resolves_intent_event_id {
        refuse_resolves_on_another_kind(&a)?;
        refuse_unresolvable_intent(&ctx.catalog.lock(), target)?;
    }

    let now = chrono::Utc::now().timestamp_millis();
    let id = next_monotonic_id();

    let parent_id = match &a.parent_event_id {
        Some(p) => Some(p.clone()),
        None => {
            let cat = ctx.catalog.lock();
            events::latest_for_artifact(&cat, &a.artifact_id)?.map(|e| e.id)
        }
    };

    if a.kind == "status_change" || a.kind == "field_patch" {
        apply_payload_to_frontmatter(ctx, &a.artifact_id, &a.kind, &a.payload)?;
    }

    let superseded = if a.kind == "superseded_by" {
        let target_id = a
            .payload
            .get("target_artifact_id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                LibrarianRecoverableError::new("superseded_by.target_artifact_id required")
            })?;
        Some(target_id.to_string())
    } else {
        None
    };
    let mutates_ids: Vec<String> = a.also_mutates.clone().unwrap_or_default();
    let record = EventRecord::new(
        &a,
        &a.artifact_id,
        &id,
        now,
        parent_id.clone(),
        superseded,
        &mutates_ids,
    )?;

    let text_twin: String;
    {
        let cat = ctx.catalog.lock();
        let tx = cat.conn.unchecked_transaction()?;
        record.insert(&tx)?;

        // The text twin: the file is written before the commit, inside the same lock, and put
        // back when the commit fails. A rule that does not apply skips the twin and keeps the
        // row; a write that is refused or fails is an error, and the transaction drops with no
        // row recorded.
        let mut twin_file: Option<TwinWrite> = None;
        match single_writer_target(ctx, &cat, &a.artifact_id, &a.kind, None) {
            // E7b-1 R4: a shared document (a ledger, a collection index, frontmatter that does not
            // parse) has no text home for the event, so the call refuses and the transaction drops
            // with no row recorded. Every other reason is a skip.
            Err(reason) if reason.starts_with(SHARED_DOCUMENT_PREFIX) => {
                return Err(shared_document_error(&cat, &a.artifact_id, &reason));
            }
            Err(reason) => text_twin = format!("skipped: {reason}"),
            Ok(doc) => match twin_mutates_forms(&cat, &doc.path, &mutates_ids) {
                Err(reason) => text_twin = format!("skipped: {reason}"),
                Ok(mutates) => {
                    let event_text = event_text(&a, &id, now, parent_id.clone(), mutates);
                    let written = splice_event(&doc.text, &event_text).map_err(splice_refusal)?;
                    let label = crate::librarian::catalog::dual_write::document_label(&doc.path);
                    crate::librarian::util::write_catalogued_file(
                        &super::managed_roots(ctx),
                        &doc.path,
                        &written,
                    )
                    .map_err(|e| {
                        // The refusal and the io error write `path.display()` (and a link's
                        // target) into their text; a response names the document by its label.
                        let e = crate::librarian::catalog::dual_write::without_path(
                            &format!("{e:#}"),
                            &doc.path,
                            &label,
                        );
                        LibrarianRecoverableError::new(format!(
                            "event_create: cannot write {label}, so no event was recorded: {e}"
                        ))
                    })?;
                    let file = TwinWrite {
                        path: doc.path,
                        original: doc.text,
                        written,
                    };
                    if let Err(e) = crate::librarian::catalog::dual_write::record_written_file(
                        &tx,
                        &a.artifact_id,
                        &file.path.to_string_lossy(),
                        &file.written,
                    ) {
                        return Err(file.undo(&TWIN_WHAT, e));
                    }
                    text_twin = "written".to_string();
                    twin_file = Some(file);
                }
            },
        }

        if let Err(e) = tx.commit() {
            return Err(match twin_file {
                Some(file) => file.undo(&TWIN_WHAT, e),
                None => e.into(),
            });
        }

        observe(&cat, &a, &a.artifact_id, now);
    }

    Ok(answer(&a, &id, parent_id, text_twin))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::librarian::catalog::artifact::{
        upsert as art_insert, ArtifactRow, TestArtifactRowBuilder,
    };
    use crate::librarian::tools::{TestToolContextBuilder, ToolContext};
    use tempfile::TempDir;

    pub(crate) fn mk_ctx(tmp_root: std::path::PathBuf) -> ToolContext {
        use crate::librarian::workspace::Root;
        TestToolContextBuilder::new(crate::librarian::catalog::Catalog::open_in_memory().unwrap())
            .with_root(Root {
                name: "r".into(),
                path: tmp_root,
            })
            .build()
    }

    thread_local! {
        /// When set true, `call()` aborts with an error after inserting the
        /// event row but before inserting edges. Used by the transaction-rollback
        /// test below to verify atomicity. Thread-local so parallel tests
        /// running on different threads do not race on a shared flag.
        //
        // clippy 1.96+ (Windows toolchain) false-positives `missing_const_for_thread_local`
        // here even though the initializer already uses `const { ... }`. Scoped allow,
        // same false-positive as `next_monotonic_id`'s GENERATOR above.
        #[allow(clippy::missing_const_for_thread_local)]
        pub(super) static INJECT_FAIL_AFTER_EVENT_INSERT: std::cell::Cell<bool> =
            const { std::cell::Cell::new(false) };
    }

    fn art(id: &str) -> ArtifactRow {
        TestArtifactRowBuilder::new(id).build()
    }

    #[tokio::test]
    async fn note_event_round_trip() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        {
            let cat = ctx.catalog.lock();
            art_insert(&cat, &art("aaaaaaaaaaaaaaa1")).unwrap();
        }
        let result = call(
            &ctx,
            json!({
                "artifact_id": "aaaaaaaaaaaaaaa1",
                "kind": "note",
                "payload": {"text": "hi"}
            }),
        )
        .await
        .unwrap();
        let event_id = result["event_id"].as_str().unwrap();
        assert!(!event_id.is_empty());
    }

    #[tokio::test]
    async fn note_event_also_writes_observation_row() {
        use crate::librarian::catalog::observations;
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        {
            let cat = ctx.catalog.lock();
            art_insert(&cat, &art("0b5a000000000000")).unwrap();
        }

        call(
            &ctx,
            json!({
                "artifact_id": "0b5a000000000000",
                "kind": "note",
                "payload": {"text": "hello observation"}
            }),
        )
        .await
        .unwrap();

        let cat = ctx.catalog.lock();
        let obs = observations::list_for_artifact(&cat, "0b5a000000000000").unwrap();
        assert_eq!(obs.len(), 1);
        assert_eq!(obs[0].text, "hello observation");
    }

    #[tokio::test]
    async fn rejects_unknown_kind() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let err = call(
            &ctx,
            json!({
                "artifact_id": "aaaaaaaaaaaaaaa1",
                "kind": "bogus",
                "payload": {}
            }),
        )
        .await
        .unwrap_err();
        assert!(err.to_string().contains("unknown event kind"));
    }

    #[tokio::test]
    async fn verdict_resolves_intent_emits_edge() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        {
            let cat = ctx.catalog.lock();
            art_insert(&cat, &art("aaaaaaaaaaaaaaa2")).unwrap();
        }

        // Write intent event
        let intent_result = call(
            &ctx,
            json!({
                "artifact_id": "aaaaaaaaaaaaaaa2",
                "kind": "intent",
                "payload": {"hypothesis": "X causes Y"}
            }),
        )
        .await
        .unwrap();
        let intent_id = intent_result["event_id"].as_str().unwrap().to_string();

        // Write verdict resolving the intent
        let verdict_result = call(
            &ctx,
            json!({
                "artifact_id": "aaaaaaaaaaaaaaa2",
                "kind": "verdict",
                "payload": {"outcome": "confirmed"},
                "resolves_intent_event_id": intent_id
            }),
        )
        .await
        .unwrap();
        let verdict_id = verdict_result["event_id"].as_str().unwrap().to_string();

        let cat = ctx.catalog.lock();
        let edges = event_edges::outgoing(&cat, &verdict_id).unwrap();
        let resolves_edge = edges.iter().find(|e| e.rel == "resolves");
        assert!(resolves_edge.is_some());
        assert_eq!(
            resolves_edge.unwrap().dst_event_id.as_deref(),
            Some(intent_id.as_str())
        );
    }

    #[tokio::test]
    async fn cannot_resolve_intent_twice() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        {
            let cat = ctx.catalog.lock();
            art_insert(&cat, &art("aaaaaaaaaaaaaaa3")).unwrap();
        }

        // Write intent event
        let intent_result = call(
            &ctx,
            json!({
                "artifact_id": "aaaaaaaaaaaaaaa3",
                "kind": "intent",
                "payload": {"hypothesis": "P implies Q"}
            }),
        )
        .await
        .unwrap();
        let intent_id = intent_result["event_id"].as_str().unwrap().to_string();

        // First verdict — should succeed
        call(
            &ctx,
            json!({
                "artifact_id": "aaaaaaaaaaaaaaa3",
                "kind": "verdict",
                "payload": {"outcome": "refuted"},
                "resolves_intent_event_id": intent_id
            }),
        )
        .await
        .unwrap();

        // Second verdict against the same intent — should fail
        let err = call(
            &ctx,
            json!({
                "artifact_id": "aaaaaaaaaaaaaaa3",
                "kind": "verdict",
                "payload": {"outcome": "confirmed"},
                "resolves_intent_event_id": intent_id
            }),
        )
        .await
        .unwrap_err();
        assert!(err.to_string().contains("already resolved"));
    }

    #[tokio::test]
    async fn event_create_superseded_by_creates_link() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        {
            let cat = ctx.catalog.lock();
            art_insert(&cat, &art("5c00000000000000")).unwrap();
            art_insert(&cat, &art("d500000000000000")).unwrap();
        }

        call(
            &ctx,
            serde_json::json!({
                "artifact_id": "5c00000000000000",
                "kind": "superseded_by",
                "payload": {"target_artifact_id": "d500000000000000"}
            }),
        )
        .await
        .unwrap();

        // Expect an artifact_link with rel=supersedes from src-art → dst-art.
        let count: i64 = ctx
            .catalog
            .lock()
            .conn
            .query_row(
                "SELECT count(*) FROM artifact_link WHERE src_id='5c00000000000000' AND dst_id='d500000000000000' AND rel='supersedes'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            count, 1,
            "superseded_by event must create an artifact_link rel=supersedes"
        );
    }

    #[tokio::test]
    async fn unknown_kind_is_recoverable_error() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let err = call(
            &ctx,
            json!({
                "artifact_id": "aaaaaaaaaaaaaaa1",
                "kind": "bogus",
                "payload": {}
            }),
        )
        .await
        .unwrap_err();
        assert!(
            err.downcast_ref::<LibrarianRecoverableError>().is_some(),
            "expected RecoverableError, got: {err:#}"
        );
    }

    #[tokio::test]
    async fn rollback_on_failure_after_event_insert_leaves_no_orphan_row() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        {
            let cat = ctx.catalog.lock();
            art_insert(&cat, &art("a7f0000000000000")).unwrap();
        }
        INJECT_FAIL_AFTER_EVENT_INSERT.with(|c| c.set(true));
        let err = call(
            &ctx,
            json!({
                "artifact_id": "a7f0000000000000",
                "kind": "note",
                "payload": {"text": "should roll back"}
            }),
        )
        .await
        .unwrap_err();
        assert!(
            err.to_string().contains("test injection"),
            "expected injected failure, got: {err:#}"
        );
        // Event row must be rolled back — count must be zero for this artifact.
        let cat = ctx.catalog.lock();
        let count: i64 = cat
            .conn
            .query_row(
                "SELECT count(*) FROM events WHERE artifact_id='a7f0000000000000'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            count, 0,
            "expected event-row rollback after failure between event insert and edges insert"
        );
        // No edges either.
        let edge_count: i64 = cat
            .conn
            .query_row("SELECT count(*) FROM event_edges", [], |r| r.get(0))
            .unwrap();
        assert_eq!(edge_count, 0);
    }

    #[tokio::test]
    async fn intent_inputs_payload_passthrough() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        {
            let cat = ctx.catalog.lock();
            art_insert(&cat, &art("a1a0000000000000")).unwrap();
        }
        let inputs = json!([
            {"kind": "doc", "ref": "spec/foo.md"},
            {"kind": "issue", "ref": "linear://abc-123"}
        ]);
        let result = call(
            &ctx,
            json!({
                "artifact_id": "a1a0000000000000",
                "kind": "intent",
                "payload": {"hypothesis": "X works", "inputs": inputs.clone()}
            }),
        )
        .await
        .unwrap();
        let event_id = result["event_id"].as_str().unwrap().to_string();

        let cat = ctx.catalog.lock();
        let payload_str: String = cat
            .conn
            .query_row(
                "SELECT payload FROM events WHERE id=?1",
                rusqlite::params![event_id],
                |r| r.get(0),
            )
            .unwrap();
        let payload: serde_json::Value = serde_json::from_str(&payload_str).unwrap();
        assert_eq!(
            payload["inputs"], inputs,
            "intent.inputs must round-trip unchanged through events.payload"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn concurrent_calls_on_same_artifact_chain_not_fan() {
        let tmp = TempDir::new().unwrap();
        let ctx = std::sync::Arc::new(mk_ctx(tmp.path().to_path_buf()));
        {
            let cat = ctx.catalog.lock();
            art_insert(&cat, &art("c0c0000000000000")).unwrap();
        }
        let c1 = ctx.clone();
        let c2 = ctx.clone();
        let h1 = tokio::spawn(async move {
            call(
                &c1,
                json!({
                    "artifact_id": "c0c0000000000000",
                    "kind": "note",
                    "payload": {"text": "first"}
                }),
            )
            .await
            .unwrap()
        });
        let h2 = tokio::spawn(async move {
            call(
                &c2,
                json!({
                    "artifact_id": "c0c0000000000000",
                    "kind": "note",
                    "payload": {"text": "second"}
                }),
            )
            .await
            .unwrap()
        });
        let r1 = h1.await.unwrap();
        let r2 = h2.await.unwrap();

        let id1 = r1["event_id"].as_str().unwrap().to_string();
        let id2 = r2["event_id"].as_str().unwrap().to_string();
        let p1 = r1["parent_event_id"].as_str().map(|s| s.to_string());
        let p2 = r2["parent_event_id"].as_str().map(|s| s.to_string());

        // Exactly one event must have no parent (the lock-winner) and the
        // other must point to it. Without the lock, both would race
        // `latest_for_artifact` and both would return parent_event_id=None.
        match (p1.as_deref(), p2.as_deref()) {
            (None, Some(p)) => assert_eq!(p, id1, "second event must chain off first"),
            (Some(p), None) => assert_eq!(p, id2, "second event must chain off first"),
            other => panic!(
                "expected one None and one Some(other_id); got {other:?} (id1={id1}, id2={id2})"
            ),
        }

        let cat = ctx.catalog.lock();
        let count: i64 = cat
            .conn
            .query_row(
                "SELECT count(*) FROM events WHERE artifact_id='c0c0000000000000'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 2);
    }

    #[tokio::test]
    async fn field_patch_unwritable_field_errors_and_writes_no_event() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        // Write a real artifact file on disk so frontmatter ops have a target.
        let rel_path = "a-fp.md";
        std::fs::write(
            tmp.path().join(rel_path),
            "---\nid: a-fp\nrepo: r\nrel_path: a-fp.md\nkind: spec\nstatus: active\n---\n# body\n",
        )
        .unwrap();
        {
            let cat = ctx.catalog.lock();
            art_insert(
                &cat,
                &ArtifactRow {
                    abs_path: std::path::PathBuf::from(format!("/test/r/{rel_path}")),
                    ..art("af00000000000000")
                },
            )
            .unwrap();
        }
        let err = call(
            &ctx,
            json!({
                "artifact_id": "af00000000000000",
                "kind": "field_patch",
                "payload": {"field": "owners", "to": ["alice"]}
            }),
        )
        .await
        .unwrap_err();
        assert!(
            err.downcast_ref::<LibrarianRecoverableError>().is_some(),
            "expected RecoverableError, got: {err:#}"
        );
        assert!(
            err.to_string().contains("not writable"),
            "expected 'not writable' in error, got: {err:#}"
        );
        // No event row may be written when the disk write would have been a no-op.
        let cat = ctx.catalog.lock();
        let count: i64 = cat
            .conn
            .query_row(
                "SELECT count(*) FROM events WHERE artifact_id='af00000000000000'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            count, 0,
            "field_patch on unwritable field must not insert an event row"
        );
    }
    // ---- the text twin of a note, verdict, intent, reviewed or external_signal event ----

    use crate::librarian::catalog::event_text::parse_event_sections;

    const FLAGGED: &str = "---\nsingle_writer: true\n---\n\n# Notes\n\nbody\n";

    /// A real file under a fresh temp dir and an artifact row `d0c1000000000000` whose `abs_path`
    /// is that file.
    fn twin_fixture(text: &str) -> (TempDir, ToolContext, std::path::PathBuf) {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let path = tmp.path().join("notes.md");
        std::fs::write(&path, text).unwrap();
        {
            let cat = ctx.catalog.lock();
            art_insert(
                &cat,
                &TestArtifactRowBuilder::new("d0c1000000000000")
                    .with_abs_path(path.clone())
                    .build(),
            )
            .unwrap();
        }
        (tmp, ctx, path)
    }

    fn event_rows(ctx: &ToolContext, artifact_id: &str) -> i64 {
        let cat = ctx.catalog.lock();
        cat.conn
            .query_row(
                "SELECT count(*) FROM events WHERE artifact_id = ?1",
                rusqlite::params![artifact_id],
                |r| r.get(0),
            )
            .unwrap()
    }

    fn row_sha(ctx: &ToolContext, artifact_id: &str) -> String {
        let cat = ctx.catalog.lock();
        crate::librarian::catalog::artifact::get(&cat, artifact_id)
            .unwrap()
            .unwrap()
            .file_sha256
    }

    async fn note(ctx: &ToolContext, artifact_id: &str, text: &str) -> Result<Value> {
        call(
            ctx,
            json!({"artifact_id": artifact_id, "kind": "note", "payload": {"text": text}}),
        )
        .await
    }

    #[tokio::test]
    async fn a_note_on_a_single_writer_document_gets_a_section_and_a_row() {
        let (_tmp, ctx, path) = twin_fixture(FLAGGED);
        let r = note(&ctx, "d0c1000000000000", "first thought")
            .await
            .unwrap();
        assert_eq!(r["text_twin"], "written");
        let id = r["event_id"].as_str().unwrap();

        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.starts_with("---\nsingle_writer: true\n---\n"),
            "the frontmatter is untouched: {text}"
        );
        let sections = parse_event_sections(&text);
        assert_eq!(sections.len(), 1, "{text}");
        assert_eq!(sections[0].id, id);
        assert_eq!(sections[0].kind, "note");
        assert_eq!(sections[0].payload, json!({"text": "first thought"}));
        assert_eq!(event_rows(&ctx, "d0c1000000000000"), 1);
        assert_eq!(
            row_sha(&ctx, "d0c1000000000000"),
            crate::librarian::util::sha_of_bytes(text.as_bytes()),
            "the row describes the bytes the call wrote"
        );
    }

    /// The old catalog's arm reads the flag (the derived arm and the cutover do not, E7a R3): a
    /// document with no flag, a false or a string flag, no frontmatter, or a box entry gets the row
    /// and no section, as on the arm before E7a. E7c removes this arm.
    #[tokio::test]
    async fn the_old_arm_still_skips_a_document_without_the_flag() {
        for (label, text) in [
            ("no flag", "---\nkind: spec\n---\n\n# Plain\n"),
            ("flag false", "---\nsingle_writer: false\n---\n\n# Plain\n"),
            (
                "flag a string",
                "---\nsingle_writer: \"true\"\n---\n\n# Plain\n",
            ),
            ("no frontmatter", "# Plain\n"),
            (
                "box entry",
                "---\nkind: entry\nentry_kind: finding\nstatus: open\n---\n\n# Entry\n",
            ),
        ] {
            let (_tmp, ctx, path) = twin_fixture(text);
            let r = note(&ctx, "d0c1000000000000", "a thought").await.unwrap();
            assert_eq!(
                r["text_twin"], "skipped: not a single-writer document",
                "{label}"
            );
            assert_eq!(std::fs::read_to_string(&path).unwrap(), text, "{label}");
            assert_eq!(event_rows(&ctx, "d0c1000000000000"), 1, "{label}");
        }
    }

    /// E7b-1 R4: a ledger (a declared `entry_prefix`) and a collection index are shared
    /// documents: the old arm refuses the note before its row is written, naming the document and
    /// why.
    #[tokio::test]
    async fn the_old_arm_refuses_a_note_on_a_ledger() {
        for (label, text, reason) in [
            (
                "declared entry_prefix",
                "---\nentry_prefix: F\n---\n\n# Ledger\n",
                "a ledger",
            ),
            (
                "flagged entry_prefix",
                "---\nsingle_writer: true\nentry_prefix: F\n---\n\n# Ledger\n",
                "a ledger",
            ),
            (
                "collection index",
                "---\nkind: collection\n---\n\n# Index\n",
                "a collection index",
            ),
        ] {
            let (tmp, ctx, path) = twin_fixture(text);
            let err = note(&ctx, "d0c1000000000000", "a thought")
                .await
                .expect_err(label);
            let msg = format!("{err:#}");
            assert!(msg.contains(reason), "{label}: {msg}");
            assert!(
                msg.contains("notes.md"),
                "{label}: names the document: {msg}"
            );
            assert!(
                !msg.contains(&tmp.path().display().to_string()),
                "{label}: no path: {msg}"
            );
            assert_eq!(std::fs::read_to_string(&path).unwrap(), text, "{label}");
            assert_eq!(event_rows(&ctx, "d0c1000000000000"), 0, "{label}");
        }
    }

    /// A linked-worktree session whose main checkout has a row (`d0c1000000000000`) for
    /// `docs/notes.md`; the worktree holds the same text (git's checkout copy).
    fn linked_fixture(
        text: &str,
    ) -> (
        TempDir,
        ToolContext,
        std::path::PathBuf,
        std::path::PathBuf,
        std::path::PathBuf,
    ) {
        linked_fixture_with(text, Some(text))
    }

    const LEDGER_COPY: &str = "---\nsingle_writer: true\nentry_prefix: F\n---\n\n# Ledger\n";

    /// The first fork judges the file the note is written into: the worktree's copy, which is a
    /// ledger although the main checkout's file is a plain flagged document. Nothing is forked.
    #[tokio::test]
    async fn the_old_arm_refuses_a_note_when_the_worktree_copy_is_a_ledger_without_a_fork() {
        let (_tmp, ctx, main, wt, wt_file) = linked_fixture_with(FLAGGED, Some(LEDGER_COPY));

        let err = note(&ctx, "d0c1000000000000", "x")
            .await
            .expect_err("refused");
        let msg = format!("{err:#}");

        assert!(
            msg.contains("a ledger") && msg.contains("notes.md"),
            "{msg}"
        );
        assert_eq!(
            count_of(&ctx, "SELECT count(*) FROM artifact"),
            1,
            "no shadow row"
        );
        assert_eq!(
            count_of(&ctx, "SELECT count(*) FROM events"),
            0,
            "no fork event"
        );
        assert_eq!(
            count_of(&ctx, "SELECT count(*) FROM artifact_link"),
            0,
            "no worktree_of"
        );
        assert!(
            crate::librarian::catalog::worktree::get(&ctx.catalog.lock(), &wt.to_string_lossy())
                .unwrap()
                .is_none(),
            "no registration"
        );
        assert_eq!(std::fs::read_to_string(&wt_file).unwrap(), LEDGER_COPY);
        assert_eq!(
            std::fs::read_to_string(main.join("docs/notes.md")).unwrap(),
            FLAGGED
        );
    }

    /// The main checkout's file is a ledger but the worktree's copy is a plain flagged document:
    /// the note goes into the copy, so it is written.
    #[tokio::test]
    async fn the_old_arm_writes_a_note_when_only_the_main_copy_is_a_ledger() {
        let (_tmp, ctx, main, _wt, wt_file) = linked_fixture_with(LEDGER_COPY, Some(FLAGGED));

        let r = note(&ctx, "d0c1000000000000", "x").await.unwrap();

        assert_eq!(r["text_twin"], "written", "{r}");
        assert!(std::fs::read_to_string(&wt_file)
            .unwrap()
            .contains("## Events"));
        assert_eq!(
            std::fs::read_to_string(main.join("docs/notes.md")).unwrap(),
            LEDGER_COPY
        );
        assert_eq!(
            count_of(&ctx, "SELECT count(*) FROM artifact"),
            2,
            "the shadow row"
        );
    }

    /// The worktree has no copy of the file: it cannot be judged, so the note is not refused as
    /// shared; the fork happens and the twin is skipped as unreadable, as the transaction's own
    /// check sees the same missing file.
    #[tokio::test]
    async fn the_old_arm_skips_the_twin_when_the_worktree_has_no_copy() {
        let (_tmp, ctx, _main, _wt, wt_file) = linked_fixture_with(LEDGER_COPY, None);

        let r = note(&ctx, "d0c1000000000000", "x").await.unwrap();

        assert!(
            r["text_twin"]
                .as_str()
                .unwrap()
                .starts_with("skipped: document unreadable: "),
            "{r}"
        );
        assert!(!wt_file.exists());
    }

    /// A linked-worktree session whose main checkout has a row (`d0c1000000000000`) for
    /// `docs/notes.md`; the worktree holds the same text (git's checkout copy).
    fn linked_fixture_with(
        text: &str,
        wt_text: Option<&str>,
    ) -> (
        TempDir,
        ToolContext,
        std::path::PathBuf,
        std::path::PathBuf,
        std::path::PathBuf,
    ) {
        use crate::librarian::current_project::CurrentProject;
        use crate::librarian::workspace::Root;
        let tmp = TempDir::new().unwrap();
        let main = tmp.path().join("repo");
        let wt = main.join(".worktrees/feat");
        std::fs::create_dir_all(main.join("docs")).unwrap();
        std::fs::create_dir_all(wt.join("docs")).unwrap();
        std::fs::write(main.join("docs/notes.md"), text).unwrap();
        if let Some(wt_text) = wt_text {
            std::fs::write(wt.join("docs/notes.md"), wt_text).unwrap();
        }
        let ctx = TestToolContextBuilder::new(
            crate::librarian::catalog::Catalog::open_in_memory().unwrap(),
        )
        .with_root(Root {
            name: "r".into(),
            path: tmp.path().to_path_buf(),
        })
        .with_current_project(std::sync::Arc::new(CurrentProject {
            abs_path: wt.clone(),
            git_root: wt.clone(),
            main_root: Some(main.clone()),
            umbrella: None,
        }))
        .build();
        art_insert(
            &ctx.catalog.lock(),
            &TestArtifactRowBuilder::new("d0c1000000000000")
                .with_abs_path(main.join("docs/notes.md"))
                .build(),
        )
        .unwrap();
        let wt_file = wt.join("docs/notes.md");
        (tmp, ctx, main, wt, wt_file)
    }

    fn count_of(ctx: &ToolContext, sql: &str) -> i64 {
        ctx.catalog
            .lock()
            .conn
            .query_row(sql, [], |r| r.get(0))
            .unwrap()
    }

    /// E7b-1 R4 + the global constraint: a refused note in a linked worktree forks nothing: no
    /// shadow row, no `worktree_fork` event, no `worktree_of` link, no registration, no file byte.
    #[tokio::test]
    async fn the_old_arm_refuses_a_note_on_a_ledger_in_a_linked_worktree_without_a_fork() {
        let text = "---\nsingle_writer: true\nentry_prefix: F\n---\n\n# Ledger\n";
        let (_tmp, ctx, main, wt, wt_file) = linked_fixture(text);

        let err = note(&ctx, "d0c1000000000000", "x")
            .await
            .expect_err("refused");
        let msg = format!("{err:#}");

        assert!(
            msg.contains("a ledger") && msg.contains("notes.md"),
            "{msg}"
        );
        assert_eq!(
            count_of(&ctx, "SELECT count(*) FROM artifact"),
            1,
            "no shadow row"
        );
        assert_eq!(
            count_of(&ctx, "SELECT count(*) FROM events"),
            0,
            "no fork event"
        );
        assert_eq!(
            count_of(&ctx, "SELECT count(*) FROM artifact_link"),
            0,
            "no worktree_of"
        );
        assert!(
            crate::librarian::catalog::worktree::get(&ctx.catalog.lock(), &wt.to_string_lossy())
                .unwrap()
                .is_none(),
            "no registration"
        );
        assert_eq!(std::fs::read_to_string(&wt_file).unwrap(), text);
        assert_eq!(
            std::fs::read_to_string(main.join("docs/notes.md")).unwrap(),
            text
        );
    }

    /// Control: a flagged single-writer document in a linked worktree still forks and writes.
    #[tokio::test]
    async fn the_old_arm_still_forks_and_writes_a_note_on_a_plain_document_in_a_linked_worktree() {
        let (_tmp, ctx, main, _wt, wt_file) = linked_fixture(FLAGGED);

        let r = note(&ctx, "d0c1000000000000", "x").await.unwrap();

        assert_eq!(r["text_twin"], "written", "{r}");
        assert!(std::fs::read_to_string(&wt_file)
            .unwrap()
            .contains("## Events"));
        assert_eq!(
            std::fs::read_to_string(main.join("docs/notes.md")).unwrap(),
            FLAGGED
        );
        assert_eq!(
            count_of(&ctx, "SELECT count(*) FROM artifact"),
            2,
            "the shadow row"
        );
        assert_eq!(
            count_of(
                &ctx,
                "SELECT count(*) FROM events WHERE kind = 'worktree_fork'"
            ),
            1
        );
        assert_eq!(count_of(&ctx, "SELECT count(*) FROM artifact_link"), 1);
    }

    /// O2: a document that code or a harness reads by its content (a dot directory, a root
    /// `CLAUDE.md` or `AGENTS.md`, a page of an mdBook) takes no section, and the row is kept.
    /// A nested `CLAUDE.md` and a page beside the book source are not read so.
    #[tokio::test]
    async fn a_document_a_harness_reads_gets_the_row_and_no_section() {
        const SKIPPED: &str = "skipped: the document is read by code or a harness, so no event section is written into it";
        let text = "---\nsingle_writer: true\n---\n\n# Page\n\nbody\n";
        for (rel, read_by_program) in [
            ("CLAUDE.md", true),
            ("AGENTS.md", true),
            (".github/PULL_REQUEST_TEMPLATE.md", true),
            (".codescout/system-prompt.md", true),
            ("docs/manual/src/page.md", true),
            ("docs/CLAUDE.md", false),
            ("docs/manual/notes.md", false),
        ] {
            let tmp = TempDir::new().unwrap();
            let ctx = mk_ctx(tmp.path().to_path_buf());
            let book = tmp.path().join("docs/manual/book.toml");
            std::fs::create_dir_all(book.parent().unwrap()).unwrap();
            std::fs::write(&book, "[book]\ntitle = \"M\"\n").unwrap();
            let path = tmp.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            art_insert(
                &ctx.catalog.lock(),
                &TestArtifactRowBuilder::new("d0c1000000000000")
                    .with_abs_path(path.clone())
                    .build(),
            )
            .unwrap();
            let r = note(&ctx, "d0c1000000000000", "a thought").await.unwrap();
            assert_eq!(event_rows(&ctx, "d0c1000000000000"), 1, "{rel}");
            if read_by_program {
                assert_eq!(r["text_twin"], SKIPPED, "{rel}");
                assert_eq!(std::fs::read_to_string(&path).unwrap(), text, "{rel}");
            } else {
                assert_eq!(r["text_twin"], "written", "{rel}");
            }
        }
    }

    /// O2: a file that an `include_str!` of a sibling Rust file names takes no section; a markdown
    /// file no macro names takes one.
    #[tokio::test]
    async fn a_file_an_include_str_names_gets_the_row_and_no_section() {
        let text = "---\nsingle_writer: true\n---\n\n# Guide\n\nbody\n";
        for (rel, embedded) in [
            ("src/prompts/guides/embedded.md", true),
            ("src/prompts/guides/free.md", false),
        ] {
            let tmp = TempDir::new().unwrap();
            let ctx = mk_ctx(tmp.path().to_path_buf());
            let rs = tmp.path().join("src/prompts/mod.rs");
            std::fs::create_dir_all(rs.parent().unwrap()).unwrap();
            std::fs::write(
                &rs,
                "const G: &str = include_str!(\"guides/embedded.md\");\n",
            )
            .unwrap();
            let path = tmp.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            art_insert(
                &ctx.catalog.lock(),
                &TestArtifactRowBuilder::new("d0c1000000000000")
                    .with_abs_path(path.clone())
                    .build(),
            )
            .unwrap();
            let r = note(&ctx, "d0c1000000000000", "a thought").await.unwrap();
            assert_eq!(event_rows(&ctx, "d0c1000000000000"), 1, "{rel}");
            if embedded {
                assert_eq!(
                    r["text_twin"],
                    "skipped: the document is read by code or a harness, so no event section is written into it",
                    "{rel}"
                );
                assert_eq!(std::fs::read_to_string(&path).unwrap(), text, "{rel}");
            } else {
                assert_eq!(r["text_twin"], "written", "{rel}");
            }
        }
    }

    /// The old catalog writes a text twin only into a single-writer document. A tracker with no
    /// flag takes the rows alone: its file keeps its bytes and its mtime, so a review leaves it
    /// fresh (a twin written after the review would make the file newer than the review).
    #[tokio::test]
    async fn a_document_that_is_not_single_writer_keeps_its_file_and_stays_fresh() {
        let text = "---\nkind: tracker\nstatus: draft\n---\n\n# Tracker\n\nbody\n";
        let (_tmp, ctx, path) = twin_fixture(text);
        let mtime = std::fs::metadata(&path).unwrap().modified().unwrap();
        for (kind, payload) in [
            ("note", json!({"text": "a thought"})),
            ("reviewed", json!({})),
        ] {
            let r = call(
                &ctx,
                json!({"artifact_id": "d0c1000000000000", "kind": kind, "payload": payload}),
            )
            .await
            .unwrap();
            assert_eq!(
                r["text_twin"], "skipped: not a single-writer document",
                "{kind}: {r}"
            );
        }
        assert_eq!(event_rows(&ctx, "d0c1000000000000"), 2);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), mtime);
        let got = crate::librarian::tools::get::call(&ctx, json!({"id": "d0c1000000000000"}))
            .await
            .unwrap();
        assert_eq!(got["freshness"], "fresh", "{got}");
    }

    /// A target that has no row is not a document the twin could judge, and the reason says so: it
    /// is not "not a single-writer document", which names a document that was read.
    #[test]
    fn a_target_with_no_row_says_the_document_has_no_row() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let cat = ctx.catalog.lock();
        assert_eq!(
            single_writer_target(&ctx, &cat, "d0c1000000000000", "note", None)
                .err()
                .as_deref(),
            Some("the document has no row")
        );
    }

    /// A target that cannot be read has no text to judge, and saying it is "not a single-writer
    /// document" would be a wrong reason: the skip names the read failure, by the document's label
    /// and never by its path, and the row is kept. A writer that maps a read error to
    /// `not a single-writer document` fails the prefix check.
    #[tokio::test]
    async fn an_unreadable_target_skips_with_its_own_reason_and_keeps_the_row() {
        let (tmp, ctx, path) = twin_fixture(FLAGGED);
        std::fs::remove_file(&path).unwrap();
        #[cfg_attr(not(unix), allow(unused_mut))] // the unix block below is the only `push`
        let mut cases = vec!["a directory at the path", "no file at the path"];
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::write(&path, FLAGGED).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
            let readable = std::fs::read(&path).is_ok();
            std::fs::remove_file(&path).unwrap();
            // Running as a user who ignores file modes (root): a mode-000 file is still readable.
            if !readable {
                cases.push("a mode-000 file");
            }
        }
        let mut rows = 0;
        for label in cases {
            match label {
                "a directory at the path" => std::fs::create_dir(&path).unwrap(),
                #[cfg(unix)]
                "a mode-000 file" => {
                    use std::os::unix::fs::PermissionsExt;
                    std::fs::write(&path, FLAGGED).unwrap();
                    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000))
                        .unwrap();
                }
                _ => {}
            }
            let r = note(&ctx, "d0c1000000000000", "a thought").await.unwrap();
            rows += 1;
            let reason = r["text_twin"].as_str().unwrap_or_default();
            assert!(
                reason.starts_with("skipped: document unreadable: "),
                "{label}: {r}"
            );
            assert!(
                reason.contains("notes.md"),
                "{label}: names the document: {r}"
            );
            assert!(
                !reason.contains(&tmp.path().display().to_string()),
                "{label}: no path in the reason: {r}"
            );
            assert_eq!(
                event_rows(&ctx, "d0c1000000000000"),
                rows,
                "{label}: the row is kept"
            );
            // Back to no file at the path for the next case.
            match std::fs::symlink_metadata(&path) {
                Ok(m) if m.is_dir() => std::fs::remove_dir(&path).unwrap(),
                Ok(_) => std::fs::remove_file(&path).unwrap(),
                Err(_) => {}
            }
        }
    }

    #[tokio::test]
    async fn a_kind_without_a_text_twin_keeps_only_the_row() {
        let (_tmp, ctx, path) = twin_fixture(FLAGGED);
        {
            let cat = ctx.catalog.lock();
            art_insert(&cat, &art("0e00000000000000")).unwrap();
        }
        let r = call(
            &ctx,
            json!({
                "artifact_id": "d0c1000000000000", "kind": "superseded_by",
                "payload": {"target_artifact_id": "0e00000000000000"}
            }),
        )
        .await
        .unwrap();
        assert_eq!(r["text_twin"], "skipped: kind has no text twin");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), FLAGGED);
        assert_eq!(event_rows(&ctx, "d0c1000000000000"), 1);
    }

    #[tokio::test]
    async fn a_verdict_writes_a_fenced_payload_and_a_resolves_id() {
        let (_tmp, ctx, path) = twin_fixture(FLAGGED);
        let intent = call(
            &ctx,
            json!({
                "artifact_id": "d0c1000000000000", "kind": "intent",
                "payload": {"hypothesis": "X causes Y"}
            }),
        )
        .await
        .unwrap();
        assert_eq!(intent["text_twin"], "written");
        let intent_id = intent["event_id"].as_str().unwrap().to_string();
        let verdict = call(
            &ctx,
            json!({
                "artifact_id": "d0c1000000000000", "kind": "verdict",
                "payload": {"outcome": "confirmed"},
                "resolves_intent_event_id": intent_id
            }),
        )
        .await
        .unwrap();
        assert_eq!(verdict["text_twin"], "written");
        let verdict_id = verdict["event_id"].as_str().unwrap();

        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("```event-payload\n"), "{text}");
        let sections = parse_event_sections(&text);
        assert_eq!(sections.len(), 2, "{text}");
        assert_eq!(sections[0].id, intent_id);
        assert_eq!(sections[0].kind, "intent");
        assert_eq!(sections[1].id, verdict_id);
        assert_eq!(sections[1].kind, "verdict");
        assert_eq!(sections[1].payload, json!({"outcome": "confirmed"}));
        assert_eq!(sections[1].resolves.as_deref(), Some(intent_id.as_str()));
        assert_eq!(sections[1].parent.as_deref(), Some(intent_id.as_str()));
    }

    #[tokio::test]
    async fn two_notes_keep_one_events_heading_and_call_order() {
        let (_tmp, ctx, path) = twin_fixture(FLAGGED);
        let first = note(&ctx, "d0c1000000000000", "first").await.unwrap();
        let second = note(&ctx, "d0c1000000000000", "second").await.unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.matches("## Events").count(), 1, "{text}");
        let sections = parse_event_sections(&text);
        let ids: Vec<&str> = sections.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                first["event_id"].as_str().unwrap(),
                second["event_id"].as_str().unwrap()
            ],
            "{text}"
        );
        assert_eq!(sections[1].payload, json!({"text": "second"}));
        assert_eq!(
            sections[1].parent.as_deref(),
            first["event_id"].as_str(),
            "the second note chains off the first"
        );
    }

    /// The source's payload is stored in the `sources` row; the section keeps it too, or after the
    /// rows stop being read it would exist nowhere. A writer that drops `payload` from the comment
    /// fails the text check.
    #[tokio::test]
    async fn a_source_payload_is_written_into_the_section() {
        let (_tmp, ctx, path) = twin_fixture(FLAGGED);
        let r = call(
            &ctx,
            json!({
                "artifact_id": "d0c1000000000000", "kind": "note", "payload": {"text": "seen"},
                "source": {"kind": "manual", "uri": "https://example.org/a",
                           "payload": {"sha": "abc", "n": [1, 2]}}
            }),
        )
        .await
        .unwrap();
        assert_eq!(r["text_twin"], "written", "{r}");

        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains(
                r#""source":{"kind":"manual","uri":"https://example.org/a","payload":{"sha":"abc","n":[1,2]}}"#
            ),
            "{text}"
        );
        let sections = parse_event_sections(&text);
        assert_eq!(sections.len(), 1, "{text}");
        let source = sections[0]
            .source
            .as_ref()
            .expect("the section has a source");
        assert_eq!(source.kind, "manual");
        assert_eq!(source.payload, Some(json!({"sha": "abc", "n": [1, 2]})));
    }

    /// The section is committed text, so a `source.uri` that is a path on this machine is refused
    /// with nothing written, and the refusal does not repeat the path. A URL, an identifier and a
    /// repository-relative path are references another reader can follow and are kept.
    #[tokio::test]
    async fn a_source_uri_that_is_a_machine_path_is_refused_and_nothing_is_written() {
        for uri in [
            "/home/someone/notes/x.md",
            "C:\\Users\\someone\\x.md",
            "c:/Users/someone/x.md",
            "\\\\host\\share\\x.md",
            "file:///home/someone/x.md",
            "FILE:///home/someone/x.md",
        ] {
            let (_tmp, ctx, path) = twin_fixture(FLAGGED);
            let before = std::fs::read_to_string(&path).unwrap();
            let err = call(
                &ctx,
                json!({
                    "artifact_id": "d0c1000000000000", "kind": "note", "payload": {"text": "seen"},
                    "source": {"kind": "manual", "uri": uri}
                }),
            )
            .await
            .expect_err(uri);
            let recoverable = err
                .downcast_ref::<LibrarianRecoverableError>()
                .unwrap_or_else(|| panic!("{uri}: a recoverable refusal, got {err:#}"));
            let shown = format!("{recoverable:?} {err:#}");
            assert!(
                !shown.contains("someone"),
                "the refusal must not repeat the path: {shown}"
            );
            assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                before,
                "{uri}: nothing is written"
            );
        }
        for uri in [
            "https://example.org/a",
            "gh:owner/repo#12",
            "docs/notes/x.md",
            "doctor://tool-usage",
        ] {
            let (_tmp, ctx, _path) = twin_fixture(FLAGGED);
            call(
                &ctx,
                json!({
                    "artifact_id": "d0c1000000000000", "kind": "note", "payload": {"text": "seen"},
                    "source": {"kind": "manual", "uri": uri}
                }),
            )
            .await
            .unwrap_or_else(|e| panic!("{uri} is a followable reference: {e:#}"));
        }
    }
    // mutation: drop the `validate_source` call in `parse_args` → the machine-path half is red.

    #[tokio::test]
    async fn a_failed_commit_restores_the_file() {
        let (_tmp, ctx, path) = twin_fixture(FLAGGED);
        let sha_before = row_sha(&ctx, "d0c1000000000000");
        // A deferred foreign-key violation raised by the `events` INSERT: every statement and the
        // file write succeed, and only the COMMIT fails.
        ctx.catalog
            .lock()
            .conn
            .execute_batch(
                "CREATE TABLE commit_tripwire(
                     missing TEXT REFERENCES artifact(id) DEFERRABLE INITIALLY DEFERRED
                 );
                 CREATE TRIGGER commit_tripwire_trg AFTER INSERT ON events
                 BEGIN
                     INSERT INTO commit_tripwire(missing) VALUES ('no-such-artifact');
                 END;",
            )
            .unwrap();

        let err = note(&ctx, "d0c1000000000000", "never recorded")
            .await
            .unwrap_err();

        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            FLAGGED,
            "the file is back to its old bytes"
        );
        assert_eq!(event_rows(&ctx, "d0c1000000000000"), 0, "no row remains");
        assert_eq!(
            row_sha(&ctx, "d0c1000000000000"),
            sha_before,
            "the row is untouched"
        );
        let msg = format!("{err:#}");
        assert!(msg.contains("put back as it was"), "{msg}");
        assert!(
            !msg.contains(&path.display().to_string()),
            "no absolute path in the error: {msg}"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_failed_file_write_leaves_no_row() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        // The link's target lies in a directory of its own, so the target path is not covered by
        // stripping the link's own directory.
        std::fs::create_dir(tmp.path().join("sub")).unwrap();
        let real = tmp.path().join("sub/real.md");
        std::fs::write(&real, FLAGGED).unwrap();
        let link = tmp.path().join("link.md");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        {
            let cat = ctx.catalog.lock();
            art_insert(
                &cat,
                &TestArtifactRowBuilder::new("d0c1000000000000")
                    .with_abs_path(link.clone())
                    .build(),
            )
            .unwrap();
        }

        let err = note(&ctx, "d0c1000000000000", "never recorded")
            .await
            .unwrap_err();

        assert_eq!(
            event_rows(&ctx, "d0c1000000000000"),
            0,
            "no row remains: {err:#}"
        );
        assert_eq!(
            std::fs::read_to_string(&real).unwrap(),
            FLAGGED,
            "nothing was written through the link"
        );
        let hint = err
            .downcast_ref::<LibrarianRecoverableError>()
            .and_then(|e| e.hint.clone())
            .unwrap_or_default();
        let shown = format!("{err:#} {hint}");
        assert!(
            shown.contains("link.md"),
            "the error names the document: {shown}"
        );
        assert!(
            !shown.contains("partly written"),
            "a refusal writes nothing, so it claims no partial write: {shown}"
        );
        for (what, path) in [
            ("the link path", link.display().to_string()),
            ("the link's target path", real.display().to_string()),
            ("the temp-dir root", tmp.path().display().to_string()),
        ] {
            assert!(!shown.contains(&path), "the error holds {what}: {shown}");
        }
    }

    /// The read passes and the write door fails with an I/O error (the writability probe refuses a
    /// read-only document with `Permission denied`). The door replaces the document atomically, so
    /// the document keeps its bytes, the error does not say it may be cut, and no row remains.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_failed_io_write_leaves_the_document_unchanged_and_records_no_row() {
        use std::os::unix::fs::PermissionsExt;
        let (tmp, ctx, path) = twin_fixture(FLAGGED);
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o444)).unwrap();
        if std::fs::OpenOptions::new().write(true).open(&path).is_ok() {
            // Running as a user who ignores file modes (root): the write cannot be made to fail.
            return;
        }

        let err = note(&ctx, "d0c1000000000000", "never recorded")
            .await
            .unwrap_err();

        let shown = format!("{err:#}");
        assert!(
            shown.contains("event_create: cannot write notes.md, so no event was recorded"),
            "{shown}"
        );
        assert!(
            shown.contains("Permission denied"),
            "the error is the I/O error of the door, not a refusal: {shown}"
        );
        assert!(
            !shown.contains("partly written"),
            "a failed write leaves the document unchanged, so the error does not say it may be cut: {shown}"
        );
        assert!(
            !shown.contains(&tmp.path().display().to_string()),
            "no path in the error: {shown}"
        );
        assert_eq!(event_rows(&ctx, "d0c1000000000000"), 0, "no row remains");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            FLAGGED,
            "the document keeps its bytes"
        );
    }

    /// Both lower-layer errors a failed restore can carry (a missing file, a link) write the
    /// path into their text, and so can the cause; none may reach the caller.
    #[cfg(unix)]
    #[test]
    fn a_failed_restore_names_the_document_and_holds_no_path() {
        let tmp = TempDir::new().unwrap();
        let gone = tmp.path().join("gone.md");
        let real = tmp.path().join("sub");
        std::fs::create_dir(&real).unwrap();
        let real = real.join("real.md");
        std::fs::write(&real, "x").unwrap();
        let link = tmp.path().join("link.md");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        for (label, path) in [("a missing file", gone), ("a link", link)] {
            let file = TwinWrite {
                path: path.clone(),
                original: "old".into(),
                written: "new".into(),
            };
            let err = file.undo(&TWIN_WHAT, format!("boom at {}", path.display()));
            let text = format!("{err:#}");
            assert!(text.contains("may still be in it"), "{label}: {text}");
            for (what, p) in [
                ("the document path", path.display().to_string()),
                ("the link's target", real.display().to_string()),
                ("the temp-dir root", tmp.path().display().to_string()),
            ] {
                assert!(!text.contains(&p), "{label}: holds {what}: {text}");
            }
        }
    }

    #[tokio::test]
    async fn an_unreadable_insertion_point_refuses_the_call_and_records_nothing() {
        // An unclosed code fence swallows the section: the event would not read back.
        let text = format!("{FLAGGED}\n```\nunclosed\n");
        let (_tmp, ctx, path) = twin_fixture(&text);
        let err = note(&ctx, "d0c1000000000000", "never recorded")
            .await
            .unwrap_err();
        assert!(format!("{err:#}").contains("nothing was added"), "{err:#}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        assert_eq!(event_rows(&ctx, "d0c1000000000000"), 0);
    }

    /// A git root `repo/` that excludes `contrib/**` from the key space, with the flagged
    /// `docs/notes.md` (`d0c1000000000000`), a nameable `docs/target.md` (`7a00000000000000`) and
    /// an excluded `contrib/x.md` (`0d00000000000000`).
    fn repo_fixture() -> (TempDir, ToolContext, std::path::PathBuf) {
        let tmp = TempDir::new().unwrap();
        let repo = tmp.path().join("repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(repo.join(".codescout")).unwrap();
        std::fs::write(
            repo.join(".codescout/key-space.toml"),
            "exclude = [\"contrib/**\"]\n",
        )
        .unwrap();
        std::fs::create_dir_all(repo.join("docs")).unwrap();
        std::fs::create_dir_all(repo.join("contrib")).unwrap();
        let notes = repo.join("docs/notes.md");
        std::fs::write(&notes, FLAGGED).unwrap();
        std::fs::write(repo.join("docs/target.md"), "# T\n").unwrap();
        std::fs::write(repo.join("contrib/x.md"), "# X\n").unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        {
            let cat = ctx.catalog.lock();
            for (id, rel) in [
                ("d0c1000000000000", "docs/notes.md"),
                ("7a00000000000000", "docs/target.md"),
                ("0d00000000000000", "contrib/x.md"),
            ] {
                art_insert(
                    &cat,
                    &TestArtifactRowBuilder::new(id)
                        .with_abs_path(repo.join(rel))
                        .build(),
                )
                .unwrap();
            }
        }
        (tmp, ctx, notes)
    }

    async fn note_mutating(ctx: &ToolContext, targets: &[&str]) -> Result<Value> {
        call(
            ctx,
            json!({
                "artifact_id": "d0c1000000000000", "kind": "note",
                "payload": {"text": "changed things"}, "also_mutates": targets
            }),
        )
        .await
    }

    #[tokio::test]
    async fn a_mutates_target_inside_the_key_space_is_written_as_its_key() {
        let (_tmp, ctx, notes) = repo_fixture();
        let r = note_mutating(&ctx, &["7a00000000000000"]).await.unwrap();
        assert_eq!(r["text_twin"], "written");
        let text = std::fs::read_to_string(&notes).unwrap();
        assert!(text.contains("**Mutates:** [[target]]"), "{text}");
        assert!(
            !text.contains("target.md") && !text.contains("/repo/"),
            "{text}"
        );
        let sections = parse_event_sections(&text);
        assert_eq!(sections[0].mutates, ["[[target]]"]);
    }

    #[tokio::test]
    async fn a_mutates_target_outside_the_key_space_skips_the_twin_and_keeps_the_row() {
        let (_tmp, ctx, notes) = repo_fixture();
        for targets in [
            &["0d00000000000000"][..],
            &["7a00000000000000", "0d00000000000000"][..],
        ] {
            let r = note_mutating(&ctx, targets).await.unwrap();
            let twin = r["text_twin"].as_str().unwrap();
            assert!(
                twin.starts_with("skipped: target not nameable: "),
                "{targets:?}: {twin}"
            );
            assert_eq!(
                std::fs::read_to_string(&notes).unwrap(),
                FLAGGED,
                "{targets:?}: the whole twin is skipped, not half of it"
            );
            let id = r["event_id"].as_str().unwrap();
            let cat = ctx.catalog.lock();
            let edges = event_edges::outgoing(&cat, id).unwrap();
            assert_eq!(
                edges.iter().filter(|e| e.rel == "mutates").count(),
                targets.len(),
                "{targets:?}: the mutates edges stay"
            );
        }
        assert_eq!(event_rows(&ctx, "d0c1000000000000"), 2, "the rows stay");
    }
}
