use anyhow::Result;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Value};

use super::{LibrarianRecoverableError, ToolContext};
use crate::librarian::catalog::dual_write::TwinWhat;
use crate::librarian::catalog::event_text::{EventSource, EventText};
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
/// [`preflight`] runs it alone so a malformed call is refused before anything resolves.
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

/// The answer of `event_create`.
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
    let a = parse_args(args)?;

    // `artifact_id` and the nested refs are the text the caller typed (the door leaves them) and
    // the checkout's derived index names each document. A refusal of the guard or of the resolver
    // is the answer, returned before any row, fork or byte changes (E7c-1, R1, R2).
    let project = super::derived_checkout_for_write(ctx)?;
    super::event_create_derived::call(ctx, project, &a).await
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    #[cfg(unix)]
    use crate::librarian::catalog::dual_write::TwinWrite;
    use crate::librarian::tools::{TestToolContextBuilder, ToolContext};
    use tempfile::TempDir;

    /// A context with one catalog root `r` at `tmp_root` and no project: a fixture for the readers
    /// of events, whose rows the tests insert themselves. A write needs a checkout that opted in
    /// (`derived_ctx`).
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
        /// When set true, `EventRecord::insert` aborts with an error after inserting the event row
        /// but before inserting edges. Used by the transaction-rollback test to verify atomicity.
        /// Thread-local so parallel tests running on different threads do not race on a shared flag.
        //
        // clippy 1.96+ (Windows toolchain) false-positives `missing_const_for_thread_local`
        // here even though the initializer already uses `const { ... }`. Scoped allow,
        // same false-positive as `next_monotonic_id`'s GENERATOR above.
        #[allow(clippy::missing_const_for_thread_local)]
        pub(crate) static INJECT_FAIL_AFTER_EVENT_INSERT: std::cell::Cell<bool> =
            const { std::cell::Cell::new(false) };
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
}
