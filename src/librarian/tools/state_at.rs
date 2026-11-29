use anyhow::{anyhow, Result};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use super::derived_read::{with_subject, DocNames};
use super::doc_ref::{OldIds, ReadTarget};
use super::{LibrarianRecoverableError, ToolContext};
use crate::librarian::derived::at_commit::{self, AtCommit, Cutoff, CutoffSpec};
use crate::librarian::derived::build::{ParsedDocument, NAME_COMMITTED};
use crate::librarian::derived::query::{self, HistoryRow};
use crate::librarian::derived::reader::Fresh;
use crate::librarian::freshness::{self, Freshness, FreshnessInputs};
use crate::librarian::identity::grammar::{parse_target, Reference};
use crate::librarian::lifecycle::log::LogItem;

/// The state of one document at a cutoff, as `state_at` and `workspace_state_at` show it
/// ([`state_from_parsed`]).
pub(crate) struct ReplayedState {
    pub(crate) status: Value,
    pub(crate) frontmatter: Map<String, Value>,
    /// Always empty: the derived index replays the cutoff's own blob (or entry log), so no field
    /// is seeded from a current row. The field and its wire key stay until the response shape
    /// changes (bug `2026-11-29-scope-fallback-is-always-false-in-find-context-workspace`).
    pub(crate) seeded_from_current_row: Vec<String>,
    pub(crate) freshness_at_as_of: crate::librarian::freshness::Freshness,
    pub(crate) latest_event_summary: Option<Value>,
    pub(crate) supersession_chain: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Args {
    #[serde(alias = "id")]
    pub artifact_id: String,
    #[serde(default)]
    pub commit: Option<String>,
    #[serde(default)]
    pub timestamp: Option<i64>,
}
pub async fn call(ctx: &ToolContext, args: Value) -> Result<Value> {
    let a: Args = serde_json::from_value(args).map_err(|e| {
        super::deser_error(
            e,
            "state_at",
            "doc(action=\"state_at\") requires 'id'",
            "e.g. doc(action=\"state_at\", id=\"<key>\", commit=\"<sha>\"). Supply exactly one of commit or timestamp (ms epoch) as the cutoff. Get the key from doc(action=\"find\", ...), which shows the id only where a key cannot name the document.",
        )
    })?;

    match (&a.commit, &a.timestamp) {
        (Some(_), Some(_)) | (None, None) => {
            return Err(crate::tools::RecoverableError::with_hint(
                "supply exactly one of `commit` or `timestamp`",
                "e.g. doc(action=\"state_at\", id=\"<key>\", commit=\"<sha>\") or doc(action=\"state_at\", id=\"<key>\", timestamp=<ms epoch>). Pass one cutoff, not both and not neither.",
            )
            .into());
        }
        _ => {}
    }

    // E4b2-R3: the state is read from the document's blob at the cutoff commit (E4b2-R6 to R8).
    let (given, commit, timestamp) = (a.artifact_id.clone(), a.commit.clone(), a.timestamp);
    with_subject(ctx, &a.artifact_id, move |fresh, target, ids| {
        let spec = match (commit.as_deref(), timestamp) {
            (Some(prefix), _) => CutoffSpec::Commit(prefix),
            (None, Some(ms)) => CutoffSpec::TimestampMs(ms),
            (None, None) => anyhow::bail!("state_at reached the derived read with no cutoff"),
        };
        derived_state_at(fresh, target, ids, &given, spec)
    })
    .await
}

/// The note `status_at_as_of` carries when an entry's log decided it (E4b2-R6).
const LOG_STATUS_NOTE: &str = "the status is the last item of the entry's current log dated on or \
    before the cutoff's date; log dates are UTC days, so every item of that day counts";
/// The note `status_at_as_of` carries when an entry's log has no item that early (E4b2-R6).
const LOG_TOO_LATE_NOTE: &str = "no item of the entry's current log is dated on or before the \
    cutoff's date (log dates are UTC days): the status is the frontmatter status at the cutoff commit";
/// `freshness_note` when the history is bounded (E4b2-R8).
const BOUNDED_NOTE: &str = "history is bounded";
/// `freshness_note` when no history row of the document is at or before the cutoff (E4b2-R8).
const NO_ROW_NOTE: &str = "no history row at or before the cutoff";

/// The state of `target` at the cutoff `spec` names, over the open derived index `fresh` and the
/// checkout's repository (E4b2-R6 to R8): the document's blob at the cutoff commit, parsed (an
/// entry's log from its current blob), with `freshness_now` from the current index. A failed
/// lookup of the index is an error, never an empty answer. `given` is the id as the caller wrote
/// it, the name a refusal gives the document (never its path).
fn derived_state_at(
    fresh: &Fresh,
    target: &ReadTarget,
    ids: &OldIds,
    given: &str,
    spec: CutoffSpec<'_>,
) -> Result<Value> {
    let repo = at_commit::open_checkout(&fresh.root)?;
    let located = at_commit::resolve_located(&repo, spec)?;
    let cutoff = located.cutoff;
    let rel_path = target.rel_path.as_str();
    let short = &cutoff.commit.to_string()[..7];
    let row = query::document_at(&fresh.conn, rel_path)?
        .ok_or_else(|| anyhow!("the derived index of this checkout lost a document it resolved"))?;

    let rules = at_commit::rules_at(&repo, &cutoff)?;
    let parsed = match at_commit::document_at(&repo, &cutoff, rel_path, &rules)? {
        AtCommit::Document(parsed) => parsed,
        AtCommit::Absent if row.uncommitted && !committed_at_head(&repo, rel_path, &rules)? => {
            return Err(LibrarianRecoverableError::with_hint(
                format!(
                    "{given} is not committed at commit {short}: the document exists only in the \
                     working tree"
                ),
                "commit the document, then pass that commit or a later one; doc(action=\"get\") \
                 reads the working tree's version now",
            ));
        }
        AtCommit::Absent => {
            return Err(LibrarianRecoverableError::with_hint(
                format!(
                    "{given} has no file at its path in commit {short}: the document may have \
                     been renamed, or added after that commit (a rename is not followed)"
                ),
                "pass a later commit or timestamp, or find the document's earlier key with \
                 doc(action=\"find\")",
            ));
        }
        AtCommit::NotADocument(why) => {
            let reason = match why {
                at_commit::NOT_A_REGULAR_FILE => {
                    "its path holds no regular file there (a symlink, a directory or a submodule)"
                }
                at_commit::NOT_UTF8 => "its file there is not UTF-8",
                at_commit::OUTSIDE_KEY_SPACE => "its path is outside that commit's key space",
                other => other,
            };
            return Err(LibrarianRecoverableError::new(format!(
                "{given} is no document at commit {short}: {reason} ({why})"
            )));
        }
    };
    let entry_log = at_commit::entry_log_at(&repo, &cutoff, rel_path)?;

    let bounded = query::history_is_bounded(&fresh.conn)?;
    let rows = query::history_of(&fresh.conn, rel_path)?;
    let cutoff_pos = if bounded {
        None
    } else {
        located.position(&repo)?
    };
    let history = history_at(&rows, bounded, cutoff_pos, &cutoff);

    let keys = SupersedesKeys::new(&fresh.conn)?;
    let derived = state_from_parsed(
        &parsed,
        entry_log.as_deref(),
        &cutoff,
        &history,
        ids,
        &|form| keys.resolve(form),
        // `with_subject` resolves the subject in the session's own checkout.
        false,
    );
    keys.finish()?;
    let state = &derived.state;

    let freshness_now = freshness_now(fresh, rel_path, &row)?;
    let mut out = json!({
        "as_of": cutoff.time_ms,
        "as_of_commit": cutoff.commit.to_string(),
        "key": row.key,
        "status_at_as_of": state.status,
        "frontmatter": Value::Object(state.frontmatter.clone()),
        "freshness_at_as_of": state.freshness_at_as_of,
        "freshness_now": freshness_now,
        "freshness_changed": state.freshness_at_as_of != freshness_now,
        "latest_event_at_as_of": state.latest_event_summary,
        "supersession_chain": state.supersession_chain,
        "supersession_keys": derived.supersession_keys,
    });
    if let Some(note) = derived.freshness_note {
        out["freshness_note"] = json!(note);
    }
    if let Some(note) = derived.status_note {
        out["status_note"] = json!(note);
    }
    // E4c2-R3: the subject is named by `key`, and by its 16-hex `id` too where the key cannot
    // address it: the key is null, or another document of the checkout holds it. `with_subject`
    // resolved the subject in the session's own checkout, so it is never of another repository.
    // No `rel_path` and no `put`: a top-level path would move `doc.state_at` off the librarian
    // guide route (`names_tracker_path` reads it, E4c1-R4).
    let holders = match row.key.as_deref() {
        Some(key) => query::documents_with_key(&fresh.conn, key)?.len(),
        None => 0,
    };
    if DocNames::from_row(&row).shared(holders).needs_id {
        out["id"] = json!(target.old_id);
    }
    Ok(out)
}

/// The lookup [`state_from_parsed`] resolves a `supersedes` citation's key with, over the derived
/// index `conn`: the path of the one document of that key, `None` when none or several hold it,
/// or when the citation names a repository other than this checkout's committed name. The answer
/// is an `Option` (the shared interface of `state_from_parsed`), so the first error of a lookup is
/// kept and returned by [`SupersedesKeys::finish`] once the state is built: a failing index is a
/// refusal, never a key that does not resolve.
pub(crate) struct SupersedesKeys<'c> {
    conn: &'c rusqlite::Connection,
    name: String,
    name_source: String,
    error: std::cell::RefCell<Option<rusqlite::Error>>,
}

impl<'c> SupersedesKeys<'c> {
    pub(crate) fn new(conn: &'c rusqlite::Connection) -> Result<Self> {
        let (name, name_source) = query::checkout_name(conn)?;
        Ok(SupersedesKeys {
            conn,
            name,
            name_source,
            error: std::cell::RefCell::new(None),
        })
    }

    /// The path of the document the key `form` (`key` or `repo/key`) names.
    pub(crate) fn resolve(&self, form: &str) -> Option<String> {
        let Reference::File { repo, key } = parse_target(form) else {
            return None;
        };
        if repo.is_some_and(|q| self.name_source != NAME_COMMITTED || q.as_str() != self.name) {
            return None;
        }
        match query::documents_with_key(self.conn, key.as_str()) {
            Ok(paths) => match paths.as_slice() {
                [rel_path] => Some(rel_path.clone()),
                _ => None,
            },
            Err(e) => {
                self.error.borrow_mut().get_or_insert(e);
                None
            }
        }
    }

    /// The first error a lookup met, if any.
    pub(crate) fn finish(self) -> Result<()> {
        match self.error.into_inner() {
            Some(e) => Err(anyhow::Error::new(e).context(
                "looking up the key of a supersedes citation in the derived index failed",
            )),
            None => Ok(()),
        }
    }
}

/// Whether `HEAD`'s tree holds a document at `rel_path`: a document absent at the cutoff that
/// `HEAD` lacks too exists in the working tree only.
fn committed_at_head(
    repo: &git2::Repository,
    rel_path: &str,
    rules: &[crate::librarian::classify::CompiledRule],
) -> Result<bool> {
    // `i64::MAX` names the newest first-parent commit: `HEAD` itself.
    let head = at_commit::resolve_cutoff(repo, CutoffSpec::TimestampMs(i64::MAX))?;
    Ok(!matches!(
        at_commit::document_at(repo, &head, rel_path, rules)?,
        AtCommit::Absent
    ))
}

/// The document's freshness now on the derived path (E4b2-R5): `Superseded` when its status now is
/// `superseded`, else `freshness::compute` over the current index's event sections (a
/// `superseded_by` section anywhere in the history, the latest `reviewed`) and the file's mtime on disk, with no commit distance. `get` also passes
/// `commits_behind_head` (its provenance's distance from `HEAD`), so `get` can say `stale` where
/// this says `fresh`.
pub(crate) fn freshness_now(
    fresh: &Fresh,
    rel_path: &str,
    row: &query::DocumentRow,
) -> Result<Freshness> {
    if row.status == "superseded" {
        return Ok(Freshness::Superseded);
    }
    // A supersession is read from the whole history, as the old catalog's `has_kind` reads it: a
    // later event section does not hide a `superseded_by` one.
    let superseded = !query::events_of(
        &fresh.conn,
        rel_path,
        Some(&["superseded_by".to_owned()]),
        None,
        None,
        1,
    )?
    .is_empty();
    let reviewed = query::events_of(
        &fresh.conn,
        rel_path,
        Some(&["reviewed".to_owned()]),
        None,
        None,
        1,
    )?;
    let file_mtime = std::fs::metadata(fresh.root.join(rel_path))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as i64);
    Ok(freshness::compute(FreshnessInputs {
        superseded,
        latest_reviewed_at: reviewed.first().map(|e| e.created_at_ms),
        file_updated_at: file_mtime,
        topo_distance_from_head: None,
        freshness_horizon: freshness::FRESHNESS_HORIZON_DEFAULT,
    }))
}

/// What the history cache says about a document at a cutoff (E4b2-R8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HistoryAt {
    /// The newest row at or before the cutoff: its committer time, in milliseconds.
    Row { file_updated_at_ms: i64 },
    /// The history is bounded (`history_meta.shallow = 1`): no row is read.
    Bounded,
    /// No row of the document is at or before the cutoff.
    NoRow,
}

/// The history row a past freshness reads (E4b2-R8). `rows` are the document's `doc_history`
/// rows, whose `walk_pos` counts first-parent steps from `HEAD` (0; larger is older).
/// `cutoff_pos` is the cutoff commit's position on that line ([`at_commit::cutoff_position`]):
/// with one, the rows at or before the cutoff are those with `walk_pos >= cutoff_pos`; with none (a
/// side-branch commit) those with `committed_at_s * 1000 <= cutoff.time_ms`. The newest of them,
/// the smallest `walk_pos`, gives `file_updated_at`. A bounded history reads no row.
pub(crate) fn history_at(
    rows: &[HistoryRow],
    bounded: bool,
    cutoff_pos: Option<i64>,
    cutoff: &Cutoff,
) -> HistoryAt {
    if bounded {
        return HistoryAt::Bounded;
    }
    let at_or_before = |r: &&HistoryRow| match cutoff_pos {
        Some(pos) => r.walk_pos >= pos,
        None => r.committed_at_s.saturating_mul(1000) <= cutoff.time_ms,
    };
    match rows.iter().filter(at_or_before).min_by_key(|r| r.walk_pos) {
        Some(r) => HistoryAt::Row {
            file_updated_at_ms: r.committed_at_s.saturating_mul(1000),
        },
        None => HistoryAt::NoRow,
    }
}

/// A past state read from a document's text ([`state_from_parsed`]): the shape the old replay
/// gives, and what only the text can say.
pub(crate) struct DerivedState {
    pub(crate) state: ReplayedState,
    /// The keys of the document's `supersedes` citations, as written (`key` or `repo/key`), in
    /// citation order, each once; a key the index does not resolve is here and not in the chain.
    pub(crate) supersession_keys: Vec<String>,
    /// Why `freshness_at_as_of` is `unknown` when the history decided it.
    pub(crate) freshness_note: Option<&'static str>,
    /// Set for an entry with a log: whether the log decided the status, or held no item that early.
    pub(crate) status_note: Option<&'static str>,
}

/// The state of a document at `cutoff`, from its text at the cutoff commit (E4b2-R6): `parsed`,
/// and `entry_log`, the current log of an entry document ([`at_commit::entry_log_at`], read at
/// `HEAD`). No catalog event is replayed. `history` is [`history_at`]'s; `keys` gives the path of
/// the document a supersedes citation's key names (`None`: unresolved), whose old id `old_ids`
/// gives; `foreign` says the document's checkout is another repository than the session's.
///
/// - The chain names each superseded document that resolves by its reference
///   ([`DocNames::reference`], E4c2-R7): its key, or its old id when `foreign`.
/// - The status is that of the newest `log` item dated on or before the cutoff's UTC date (a
///   later item of one date wins), else the frontmatter status in the cutoff commit; an entry's
///   `status_note` says which.
/// - `frontmatter` holds `status`, `title`, `kind`, `tags`, `owners`, `topic` and `time_scope`,
///   from the parsed metadata, with `status` the status at the cutoff.
/// - The latest event and the freshness inputs are the event sections created at or before
///   `cutoff.time_ms`; the newest is the latest by `created_at_ms`, then lower in the file.
/// - Freshness is `superseded` when the status at the cutoff is; else `unknown` with a note when
///   the history gives no row; else `freshness::compute` with that row's time.
pub(crate) fn state_from_parsed(
    parsed: &ParsedDocument,
    entry_log: Option<&[LogItem]>,
    cutoff: &Cutoff,
    history: &HistoryAt,
    old_ids: &OldIds,
    keys: &dyn Fn(&str) -> Option<String>,
    foreign: bool,
) -> DerivedState {
    let meta = &parsed.metadata;
    let cutoff_date =
        chrono::DateTime::from_timestamp_millis(cutoff.time_ms).map(|t| t.date_naive());
    let from_log = entry_log.zip(cutoff_date).and_then(|(log, date)| {
        log.iter()
            .enumerate()
            .filter(|(_, item)| item.date <= date)
            .filter_map(|(i, item)| item.status_after().map(|status| (i, item.date, status)))
            .max_by_key(|(i, item_date, _)| (*item_date, *i))
            .map(|(_, _, status)| status.to_owned())
    });
    let decided = from_log.is_some();
    let status_note = entry_log.map(|_| {
        if decided {
            LOG_STATUS_NOTE
        } else {
            LOG_TOO_LATE_NOTE
        }
    });
    let status = from_log.unwrap_or_else(|| meta.status.clone());

    let mut frontmatter = Map::new();
    frontmatter.insert("status".into(), Value::String(status.clone()));
    if let Some(t) = &meta.title {
        frontmatter.insert("title".into(), Value::String(t.clone()));
    }
    frontmatter.insert("kind".into(), Value::String(meta.kind.clone()));
    frontmatter.insert("tags".into(), json!(meta.tags));
    frontmatter.insert("owners".into(), json!(meta.owners));
    if let Some(t) = &meta.topic {
        frontmatter.insert("topic".into(), Value::String(t.clone()));
    }
    if let Some(t) = &meta.time_scope {
        frontmatter.insert("time_scope".into(), Value::String(t.clone()));
    }

    let events: Vec<_> = parsed
        .events
        .iter()
        .filter(|e| e.created_at_ms <= cutoff.time_ms)
        .collect();
    let latest = events
        .iter()
        .max_by_key(|e| (e.created_at_ms, e.heading_line))
        .copied();
    let latest_reviewed_at = events
        .iter()
        .filter(|e| e.kind == "reviewed")
        .map(|e| e.created_at_ms)
        .max();
    let latest_event_summary = latest.map(|e| {
        json!({
            "id": e.event_id,
            "kind": e.kind,
            "created_at": e.created_at_ms,
            "head_commit": e.head_commit,
        })
    });

    let (freshness_at_as_of, freshness_note) = if status == "superseded" {
        (Freshness::Superseded, None)
    } else {
        match history {
            HistoryAt::Bounded => (Freshness::Unknown, Some(BOUNDED_NOTE)),
            HistoryAt::NoRow => (Freshness::Unknown, Some(NO_ROW_NOTE)),
            HistoryAt::Row { file_updated_at_ms } => (
                freshness::compute(FreshnessInputs {
                    // The whole history up to the cutoff, not the latest event: a later event
                    // section does not hide a `superseded_by` one.
                    superseded: events.iter().any(|e| e.kind == "superseded_by"),
                    latest_reviewed_at,
                    file_updated_at: *file_updated_at_ms,
                    topo_distance_from_head: None,
                    freshness_horizon: freshness::FRESHNESS_HORIZON_DEFAULT,
                }),
                None,
            ),
        }
    };

    let mut supersession_keys: Vec<String> = Vec::new();
    let mut bare_keys: Vec<String> = Vec::new();
    for citation in &parsed.citations {
        let Reference::File { repo, key } = &citation.reference else {
            continue;
        };
        if parsed.relation_rels.get(&citation.line).map(String::as_str) != Some(SUPERSEDES) {
            continue;
        }
        let form = match repo {
            Some(repo) => format!("{}/{}", repo.as_str(), key.as_str()),
            None => key.as_str().to_owned(),
        };
        if !supersession_keys.contains(&form) {
            supersession_keys.push(form);
            bare_keys.push(key.as_str().to_owned());
        }
    }
    // A form resolves only through a key exactly one document holds (`keys`), so its document
    // has one holder; it keeps its old id only when it belongs to another repository (E4c2-R3).
    let supersession_chain = supersession_keys
        .iter()
        .zip(bare_keys)
        .filter_map(|(form, key)| keys(form).map(|rel_path| (rel_path, key)))
        .map(|(rel_path, key)| {
            let old_id = old_ids.id_for(&rel_path);
            DocNames::new(rel_path, Some(key))
                .shared(1)
                .foreign(foreign)
                .reference(&old_id)
        })
        .collect();

    DerivedState {
        state: ReplayedState {
            status: Value::String(status),
            frontmatter,
            // The frontmatter is the file's at the cutoff commit: no field comes from a current row.
            seeded_from_current_row: Vec::new(),
            freshness_at_as_of,
            latest_event_summary,
            supersession_chain,
        },
        supersession_keys,
        freshness_note,
        status_note,
    }
}

/// The canonical rel of a `**Supersedes:**` relation paragraph (`lifecycle::relations`).
const SUPERSEDES: &str = "supersedes";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::tools::event_create::tests::mk_ctx;
    use tempfile::TempDir;

    /// The `(message, hint)` a refused call carries. Both refusals under test are input-driven,
    /// so they must arrive as `crate::tools::RecoverableError`: a bare `anyhow!` reaches the wire
    /// as a fatal `isError: true` with no corrected call, and `is_err()` cannot tell the two apart.
    /// docs/issues/archive/2026-10-06-state-at-xor-refusals-are-bare-anyhow-errors-and-one-names-a-tool-that-does-not-exist.md
    fn refusal(e: anyhow::Error) -> (String, String) {
        let r = e
            .downcast_ref::<crate::tools::RecoverableError>()
            .unwrap_or_else(|| panic!("expected a RecoverableError, got a bare error: {e}"));
        (r.message.clone(), r.hint().unwrap_or_default().to_string())
    }

    #[tokio::test]
    async fn requires_exactly_one_of_commit_timestamp() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());

        // Both supplied, then neither supplied: the same refusal, and each must be a
        // recoverable one that carries a corrected call.
        for (case, args) in [
            (
                "both",
                json!({"artifact_id": "c1", "commit": "abc", "timestamp": 5}),
            ),
            ("neither", json!({"artifact_id": "c1"})),
        ] {
            let (msg, hint) = refusal(call(&ctx, args).await.expect_err(case));
            assert_eq!(
                msg, "supply exactly one of `commit` or `timestamp`",
                "{case}: the refusal condition and its message are unchanged"
            );
            assert!(
                hint.contains("doc(action=\"state_at\""),
                "{case}: the hint must name THIS action; got: {hint}"
            );
            assert!(
                hint.contains("commit=") && hint.contains("timestamp="),
                "{case}: the hint must show both ways to supply the one cutoff; got: {hint}"
            );
        }
    }
}

/// `doc(state_at)` over the checkout's derived index (E4b-2 Task 6): the state is the document's
/// blob at the cutoff commit, parsed; the old catalog's events are not replayed.
///
/// Every test writes its own history into a temp project that is its own opted-in git
/// repository, so a derived read never touches the developer's checkout.
#[cfg(test)]
mod derived_tests {
    use super::*;
    use crate::librarian::catalog::artifact::TestArtifactRowBuilder;
    use crate::librarian::catalog::event_text::{render_event_section, EventText};
    use crate::librarian::catalog::events::TestEventRowBuilder;
    use crate::librarian::derived::build::parse_document;
    use crate::librarian::derived::guard::IGNORE_LINE;
    use crate::librarian::derived::testkit::git;
    use crate::librarian::tools::artifact::Artifact;
    use crate::librarian::tools::testfixture::{derived_ctx, id_at, plain};
    use crate::librarian::tools::Tool;
    use std::path::{Path, PathBuf};
    use tempfile::TempDir;

    /// A committer time of the fixtures, in seconds: 2023-11-14 22:13:20 UTC.
    const T0: i64 = 1_700_000_000;
    const NOTES: &str = "docs/notes.md";

    fn sig_at(seconds: i64) -> git2::Signature<'static> {
        git2::Signature::new("T", "t@example.invalid", &git2::Time::new(seconds, 0)).unwrap()
    }

    /// What one path of a fixture commit holds.
    enum Blob<'a> {
        Text(&'a str),
        #[cfg(unix)]
        Bytes(&'a [u8]),
        /// A symlink to this target.
        #[cfg(unix)]
        Link(&'a str),
    }

    /// An opted-in checkout whose history a test writes commit by commit, through the index, so
    /// the working tree and the index stay at what was last committed.
    struct History {
        tmp: TempDir,
        root: PathBuf,
        repo: git2::Repository,
    }

    impl History {
        fn new() -> Self {
            let tmp = tempfile::tempdir().unwrap();
            let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
            std::fs::create_dir_all(&root).unwrap();
            git(&root, &["init", "--quiet"]);
            git(&root, &["config", "core.autocrlf", "false"]);
            git(&root, &["config", "core.excludesFile", "/dev/null"]);
            std::fs::write(root.join(".gitignore"), format!("{IGNORE_LINE}\n")).unwrap();
            let repo = git2::Repository::open(&root).unwrap();
            History { tmp, root, repo }
        }

        /// Commit `files` (text) on top of `HEAD`, committed and authored at `at_s`; `HEAD` moves.
        fn commit(&self, at_s: i64, files: &[(&str, &str)]) -> git2::Oid {
            let blobs: Vec<(&str, Blob)> = files.iter().map(|(p, t)| (*p, Blob::Text(t))).collect();
            let parents: Vec<git2::Oid> = self.head().into_iter().collect();
            self.commit_on(at_s, at_s, &blobs, &parents, true)
        }

        fn head(&self) -> Option<git2::Oid> {
            self.repo.head().ok().and_then(|h| h.target())
        }

        /// Write `files` to the working tree and the index (the `.gitignore` that opts in too) and
        /// commit them on `parents`, committed at `at_s` and authored at `authored_s`. `HEAD`'s
        /// branch moves to the commit when `move_head` is set.
        fn commit_on(
            &self,
            at_s: i64,
            authored_s: i64,
            files: &[(&str, Blob)],
            parents: &[git2::Oid],
            move_head: bool,
        ) -> git2::Oid {
            let mut index = self.repo.index().unwrap();
            for (rel, blob) in files {
                let path = self.root.join(rel);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                if std::fs::symlink_metadata(&path).is_ok() {
                    std::fs::remove_file(&path).unwrap();
                }
                match blob {
                    Blob::Text(text) => std::fs::write(&path, text).unwrap(),
                    #[cfg(unix)]
                    Blob::Bytes(bytes) => std::fs::write(&path, bytes).unwrap(),
                    #[cfg(unix)]
                    Blob::Link(target) => std::os::unix::fs::symlink(target, &path).unwrap(),
                }
                index.add_path(Path::new(rel)).unwrap();
            }
            index.add_path(Path::new(".gitignore")).unwrap();
            index.write().unwrap();
            let tree = self.repo.find_tree(index.write_tree().unwrap()).unwrap();
            let parents: Vec<git2::Commit> = parents
                .iter()
                .map(|p| self.repo.find_commit(*p).unwrap())
                .collect();
            let parents: Vec<&git2::Commit> = parents.iter().collect();
            let oid = self
                .repo
                .commit(
                    None,
                    &sig_at(authored_s),
                    &sig_at(at_s),
                    "fixture",
                    &tree,
                    &parents,
                )
                .unwrap();
            if move_head {
                let branch = self
                    .repo
                    .find_reference("HEAD")
                    .unwrap()
                    .symbolic_target()
                    .unwrap()
                    .to_owned();
                self.repo.reference(&branch, oid, true, "fixture").unwrap();
            }
            oid
        }

        /// A context that reads this checkout's derived index, its old catalog holding no row.
        fn ctx(&self) -> ToolContext {
            derived_ctx(plain(&self.root), &[])
        }
    }

    /// A document with the frontmatter lines `fm` and the event sections `events`.
    fn text(fm: &str, events: &[EventText]) -> String {
        let mut out = format!("---\n{fm}---\n# Doc\n");
        if !events.is_empty() {
            out.push_str("\n## Events\n\n");
            for e in events {
                out.push_str(&render_event_section(e));
            }
        }
        out
    }

    fn status(status: &str) -> String {
        text(&format!("title: Notes\nstatus: {status}\n"), &[])
    }

    fn event(id: &str, kind: &str, created_at_ms: i64) -> EventText {
        EventText {
            id: id.to_owned(),
            kind: kind.to_owned(),
            created_at_ms,
            author: None,
            anchor_commit: None,
            head_commit: None,
            parent: None,
            resolves: None,
            source: None,
            mutates: Vec::new(),
            payload: json!({"text": id}),
        }
    }

    fn prefix(oid: git2::Oid) -> String {
        oid.to_string()[..10].to_owned()
    }

    /// `doc(state_at)` through the real dispatch (`refuse_read_with_no_index` runs first).
    async fn state(ctx: &ToolContext, mut args: Value) -> anyhow::Result<Value> {
        args["action"] = json!("state_at");
        Artifact.call(ctx, args).await
    }

    async fn stated(ctx: &ToolContext, args: Value) -> Value {
        state(ctx, args.clone())
            .await
            .unwrap_or_else(|e| panic!("state_at {args}: {e:#}"))
    }

    /// The message of a recoverable refusal, with its hint.
    fn refusal(err: anyhow::Error) -> String {
        let r = err
            .downcast_ref::<LibrarianRecoverableError>()
            .unwrap_or_else(|| panic!("a recoverable refusal, got: {err:#}"));
        format!("{} | {}", r.message, r.hint.as_deref().unwrap_or(""))
    }

    // mutation: read the file at HEAD (or the working tree) instead of at the cutoff commit, take
    // `frontmatter` from the old catalog's row, leave a key out of it, or give `as_of` the
    // author time.
    #[tokio::test]
    async fn state_at_by_commit_shows_the_status_the_file_had_in_that_commit() {
        let h = History::new();
        let first = "title: Notes one\nstatus: draft\ntags: [b, a]\nowners: [alice]\ntopic: t1\n";
        let first_text = text(first, &[]);
        let v1 = h.commit(T0, &[(NOTES, &first_text)]);
        let v2 = h.commit(
            T0 + 100,
            &[(NOTES, &text("title: Notes two\nstatus: active\n", &[]))],
        );
        let ctx = h.ctx();

        let v = stated(&ctx, json!({"id": "notes", "commit": prefix(v1)})).await;

        assert_eq!(v["status_at_as_of"], "draft", "{v}");
        assert_eq!(v["as_of"], T0 * 1000);
        assert_eq!(v["as_of_commit"], v1.to_string());
        let kind = parse_document(NOTES, &first_text, &[]).metadata.kind;
        assert_eq!(
            v["frontmatter"],
            json!({
                "status": "draft",
                "title": "Notes one",
                "kind": kind,
                "tags": ["a", "b"],
                "owners": ["alice"],
                "topic": "t1",
            })
        );
        for key in [
            "freshness_at_as_of",
            "freshness_now",
            "freshness_changed",
            "latest_event_at_as_of",
            "supersession_chain",
        ] {
            assert!(v.get(key).is_some(), "the old key {key}: {v}");
        }

        let now = stated(&ctx, json!({"id": "notes", "commit": prefix(v2)})).await;
        assert_eq!(now["status_at_as_of"], "active");
        assert_eq!(now["frontmatter"]["title"], "Notes two");
        assert!(now["frontmatter"].get("topic").is_none(), "{now}");

        let by_hex = stated(
            &ctx,
            json!({"id": id_at(&h.root, NOTES), "commit": prefix(v1)}),
        )
        .await;
        assert_eq!(by_hex, v, "a key and the hex id read one document");
    }

    // mutation: apply the old catalog's `field_patch` or `status_change` events over the text.
    #[tokio::test]
    async fn state_at_does_not_replay_a_field_patch_event() {
        let h = History::new();
        let v1 = h.commit(
            T0,
            &[(NOTES, &text("title: From the file\nstatus: active\n", &[]))],
        );
        let id = id_at(&h.root, NOTES);
        let row = TestArtifactRowBuilder::new(&id)
            .with_abs_path(h.root.join(NOTES))
            .build();
        let ctx = derived_ctx(plain(&h.root), std::slice::from_ref(&row));
        {
            let cat = ctx.catalog.lock();
            for (n, kind, payload) in [
                (
                    "p1",
                    "field_patch",
                    json!({"field": "title", "to": "Patched"}),
                ),
                (
                    "p2",
                    "status_change",
                    json!({"from": "active", "to": "archived"}),
                ),
            ] {
                crate::librarian::catalog::events::insert(
                    &cat,
                    &TestEventRowBuilder::new(&id, kind)
                        .with_id(n)
                        .with_payload(payload.to_string())
                        .with_created_at(1)
                        .build(),
                )
                .unwrap();
            }
            // Precondition: the old catalog holds both events, so an answer that ignores them
            // does so by reading the file, not for lack of rows.
            let held =
                crate::librarian::catalog::events::timeline_for_artifact(&cat, &id, None, None, 10)
                    .unwrap();
            assert_eq!(held.len(), 2, "{} rows", held.len());
        }

        let v = stated(&ctx, json!({"id": "notes", "commit": prefix(v1)})).await;

        assert_eq!(v["frontmatter"]["title"], "From the file", "{v}");
        assert_eq!(v["status_at_as_of"], "active");
        assert_eq!(v["frontmatter"]["status"], "active");
        assert!(
            v["latest_event_at_as_of"].is_null(),
            "no catalog event: {v}"
        );
    }

    // mutation: read the frontmatter status of an entry, take every log item whatever its date,
    // take only the items strictly before the cutoff's date, or note a status the log did not
    // decide.
    // mutation: read the log from the cutoff commit's blob (a squash leaves it short), read the
    // frontmatter status of an entry, take every log item whatever its date, take only the items
    // strictly before the cutoff's date, or give no note when the log has no item that early.
    #[tokio::test]
    async fn state_at_of_an_entry_document_reads_the_status_from_its_log_at_the_cutoff_date() {
        let h = History::new();
        const ENTRY: &str = "docs/entries/e.md";
        let entry = |status: &str, since: &str, log: &str| {
            format!(
                "---\nentry_kind: finding\ntitle: E\nstatus: {status}\nstatus_since: {since}\n\
                 created: 2023-11-13\n{log}---\n# E\n"
            )
        };
        // 2023-11-13 01:00 UTC: the entry has no log yet.
        let v0 = h.commit(
            1_699_837_200,
            &[
                (ENTRY, &entry("proposed", "2023-11-13", "")),
                (NOTES, &status("active")),
            ],
        );
        // 2023-11-15 01:00 UTC: this commit's blob holds one item; the items after it reach the
        // file only in the squashed commit below.
        let v1 = h.commit(
            1_700_010_000,
            &[(
                ENTRY,
                &entry(
                    "open",
                    "2023-11-14",
                    "log:\n- 2023-11-14 open created alice\n",
                ),
            )],
        );
        // 2023-11-16 12:00 UTC: between the items of 11-15 and 11-17.
        let v2 = h.commit(1_700_136_000, &[(NOTES, &status("still"))]);
        // 2023-11-20 01:00 UTC: the squash merge, with the whole log.
        h.commit(
            1_700_442_000,
            &[(
                ENTRY,
                &entry(
                    "closed",
                    "2023-11-17",
                    "log:\n- 2023-11-14 open created alice\n- 2023-11-15 open -> fixed bob\n\
                     - 2023-11-17 fixed -> closed carol\n",
                ),
            )],
        );
        let ctx = h.ctx();
        let read =
            |rel: &str, at: git2::Oid| json!({"id": id_at(&h.root, rel), "commit": prefix(at)});

        let at_v1 = stated(&ctx, read(ENTRY, v1)).await;
        assert_eq!(
            at_v1["status_at_as_of"], "fixed",
            "the current log's item of the cutoff's own date counts: {at_v1}"
        );
        assert_eq!(at_v1["frontmatter"]["status"], "fixed");
        assert_eq!(at_v1["status_note"], LOG_STATUS_NOTE);

        let at_v2 = stated(&ctx, read(ENTRY, v2)).await;
        assert_eq!(
            at_v2["status_at_as_of"], "fixed",
            "a date between two items: the earlier item's status: {at_v2}"
        );

        let at_v0 = stated(&ctx, read(ENTRY, v0)).await;
        assert_eq!(
            at_v0["status_at_as_of"], "proposed",
            "a cutoff before every item: the frontmatter status at the cutoff commit: {at_v0}"
        );
        assert_eq!(at_v0["status_note"], LOG_TOO_LATE_NOTE);

        let plain_doc = stated(&ctx, read(NOTES, v1)).await;
        assert_eq!(plain_doc["status_at_as_of"], "active");
        assert!(plain_doc.get("status_note").is_none(), "{plain_doc}");
    }

    // mutation: log the error of a key lookup and read the key as one that does not resolve, or
    // keep the error and never return it.
    #[tokio::test]
    async fn state_at_refuses_when_the_lookup_of_a_supersedes_key_fails() {
        let h = History::new();
        let notes = "---\ntitle: Notes\nstatus: active\n---\n# Notes\n\n## Relations\n\n\
                     **Supersedes:** [[plan]]\n";
        let v1 = h.commit(
            T0,
            &[(NOTES, notes), ("docs/plan.md", &status("superseded"))],
        );
        let ctx = h.ctx();
        let answered = stated(&ctx, json!({"id": "notes", "commit": prefix(v1)})).await;
        assert_eq!(
            answered["supersession_keys"],
            json!(["plan"]),
            "precondition"
        );

        // A view in front of `document` whose key fails to evaluate for every row but the
        // subject's: reading the subject works, looking a key up fails.
        let fresh = crate::librarian::derived::reader::open_fresh(&h.root).unwrap();
        fresh
            .conn
            .execute_batch(&format!(
                "CREATE TEMP VIEW document AS SELECT rel_path, \
                 CASE WHEN rel_path = '{NOTES}' THEN \"key\" ELSE json('not json') END AS \"key\", \
                 kind, status, title, owners, tags, topic, time_scope, confidence \
                 FROM main.document"
            ))
            .unwrap();
        assert!(
            query::documents_with_key(&fresh.conn, "plan").is_err(),
            "precondition: the lookup fails"
        );
        let project = plain(&h.root);
        let ids = super::super::doc_ref::old_ids(&ctx, &project).unwrap();
        let target = ReadTarget {
            rel_path: NOTES.to_owned(),
            old_id: id_at(&h.root, NOTES),
            hex_input: false,
        };
        let commit = prefix(v1);

        let err = derived_state_at(&fresh, &target, &ids, "notes", CutoffSpec::Commit(&commit))
            .unwrap_err();

        let refused = super::super::get_derived::refuse_unless_recoverable(err);
        let msg = refusal(refused);
        assert!(msg.contains("supersedes citation"), "{msg}");
        assert!(!msg.contains(h.root.to_str().unwrap()), "{msg}");
    }

    // mutation: compare the author time, walk every parent instead of the first, or take the
    // newest commit after the timestamp.
    #[tokio::test]
    async fn state_at_by_timestamp_uses_the_newest_first_parent_commit() {
        let h = History::new();
        let v1 = h.commit(T0, &[(NOTES, &status("draft"))]);
        // Rebased: authored long before it was committed.
        let v2 = h.commit_on(
            T0 + 100,
            T0 - 1000,
            &[(NOTES, Blob::Text(&status("active")))],
            &[v1],
            true,
        );
        let v3 = h.commit(T0 + 200, &[(NOTES, &status("done"))]);
        let side = h.commit_on(
            T0 + 250,
            T0 + 250,
            &[(NOTES, Blob::Text(&status("side")))],
            &[v3],
            false,
        );
        h.commit_on(
            T0 + 300,
            T0 + 300,
            &[(NOTES, Blob::Text(&status("merged")))],
            &[v3, side],
            true,
        );
        let ctx = h.ctx();
        let at = |s: i64| json!({"id": "notes", "timestamp": s * 1000});

        let v = stated(&ctx, at(T0 + 260)).await;
        assert_eq!(v["status_at_as_of"], "done", "not the side branch: {v}");
        assert_eq!(v["as_of"], (T0 + 200) * 1000);
        assert_eq!(v["as_of_commit"], v3.to_string());

        let v = stated(&ctx, at(T0 + 50)).await;
        assert_eq!(
            v["status_at_as_of"], "draft",
            "the committer time decides, not the author time: {v}"
        );
        assert_eq!(
            stated(&ctx, json!({"id": "notes", "commit": prefix(v2)})).await["as_of"],
            (T0 + 100) * 1000
        );

        let err = state(&ctx, at(T0 - 1)).await.unwrap_err();
        assert!(
            refusal(err).contains(&format!("{}", T0 * 1000)),
            "names the oldest commit's time"
        );
    }

    // mutation: refuse every document with a working-tree layer, call an uncommitted document
    // renamed, or name the path in the text.
    #[tokio::test]
    async fn state_at_names_a_missing_path_as_possibly_renamed_and_an_uncommitted_one_as_not_committed(
    ) {
        let h = History::new();
        let v1 = h.commit(T0, &[("docs/other.md", &status("active"))]);
        let v2 = h.commit(T0 + 100, &[(NOTES, &status("active"))]);
        std::fs::write(h.root.join("docs/fresh.md"), status("draft")).unwrap();
        let ctx = h.ctx();
        let root = h.root.to_str().unwrap().to_owned();

        let missing = refusal(
            state(&ctx, json!({"id": "notes", "commit": prefix(v1)}))
                .await
                .unwrap_err(),
        );
        assert!(missing.contains("notes"), "{missing}");
        assert!(missing.contains("renamed"), "{missing}");
        assert!(missing.contains(&v1.to_string()[..7]), "{missing}");
        assert!(
            !missing.contains(&root) && !missing.contains(NOTES),
            "{missing}"
        );

        let uncommitted = refusal(
            state(&ctx, json!({"id": "fresh", "commit": prefix(v2)}))
                .await
                .unwrap_err(),
        );
        assert!(uncommitted.contains("not committed"), "{uncommitted}");
        assert!(uncommitted.contains("fresh"), "{uncommitted}");
        assert!(!uncommitted.contains("renamed"), "{uncommitted}");
        assert!(!uncommitted.contains(&root), "{uncommitted}");

        // A committed document with working-tree edits is read at a commit that holds it, and at
        // one that does not it may have been renamed: it is committed, at HEAD.
        std::fs::write(h.root.join(NOTES), status("edited")).unwrap();
        let v = stated(&ctx, json!({"id": "notes", "commit": prefix(v2)})).await;
        assert_eq!(v["status_at_as_of"], "active", "{v}");
        let edited = refusal(
            state(&ctx, json!({"id": "notes", "commit": prefix(v1)}))
                .await
                .unwrap_err(),
        );
        assert!(
            edited.contains("renamed") && !edited.contains("not committed"),
            "{edited}"
        );
    }

    // mutation: read the target of a symlink, decode bytes lossily, or name the path.
    #[cfg(unix)]
    #[tokio::test]
    async fn state_at_refuses_a_symlink_blob_and_non_utf8() {
        let h = History::new();
        let v1 = h.commit_on(
            T0,
            T0,
            &[
                ("docs/link.md", Blob::Link("notes.md")),
                ("docs/bad.md", Blob::Bytes(&[0xff, 0xfe])),
                (NOTES, Blob::Text(&status("active"))),
            ],
            &[],
            true,
        );
        h.commit(
            T0 + 100,
            &[
                ("docs/link.md", &status("a")),
                ("docs/bad.md", &status("b")),
            ],
        );
        let ctx = h.ctx();
        let root = h.root.to_str().unwrap().to_owned();

        for (id, why) in [("link", "not a regular file"), ("bad", "not UTF-8")] {
            let msg = refusal(
                state(&ctx, json!({"id": id, "commit": prefix(v1)}))
                    .await
                    .unwrap_err(),
            );
            assert!(msg.contains(why) && msg.contains(id), "{id}: {msg}");
            assert!(!msg.contains(&root), "{msg}");
        }
    }

    // mutation: read a row of a bounded history, leave the note out, or show it on a full one;
    // let a bounded history outrank a superseded status.
    #[tokio::test]
    async fn state_at_freshness_is_unknown_with_a_note_on_a_bounded_history() {
        let h = History::new();
        h.commit(T0, &[(NOTES, &status("draft"))]);
        let reviewed = [event("r1", "reviewed", (T0 + 100) * 1000)];
        let v2 = h.commit(
            T0 + 100,
            &[
                (NOTES, &text("title: Notes\nstatus: active\n", &reviewed)),
                ("docs/old.md", &status("superseded")),
            ],
        );
        let args = json!({"id": "notes", "commit": prefix(v2)});

        let full = stated(&h.ctx(), args.clone()).await;
        assert_eq!(full["freshness_at_as_of"], "fresh", "{full}");
        assert!(full.get("freshness_note").is_none(), "{full}");

        let clone = h.tmp.path().canonicalize().unwrap().join("clone");
        let url = format!("file://{}", h.root.display());
        git(
            h.tmp.path(),
            &[
                "clone",
                "--quiet",
                "--depth",
                "1",
                &url,
                clone.to_str().unwrap(),
            ],
        );
        git(&clone, &["config", "core.autocrlf", "false"]);
        git(&clone, &["config", "core.excludesFile", "/dev/null"]);
        assert!(git2::Repository::open(&clone).unwrap().is_shallow());
        let ctx = derived_ctx(plain(&clone), &[]);

        let bounded = stated(&ctx, args).await;
        assert_eq!(bounded["freshness_at_as_of"], "unknown", "{bounded}");
        assert_eq!(bounded["freshness_note"], "history is bounded");
        assert_eq!(bounded["status_at_as_of"], "active");

        let old = stated(&ctx, json!({"id": "old", "commit": prefix(v2)})).await;
        assert_eq!(old["freshness_at_as_of"], "superseded", "{old}");
        assert!(old.get("freshness_note").is_none(), "{old}");
    }

    fn row(walk_pos: i64, committed_at_s: i64) -> HistoryRow {
        HistoryRow {
            walk_pos,
            commit_sha: format!("c{walk_pos}"),
            committed_at_s,
        }
    }

    fn cut(time_ms: i64) -> Cutoff {
        Cutoff {
            commit: git2::Oid::zero(),
            time_ms,
        }
    }

    // mutation: take the row with the largest `walk_pos`, compare `walk_pos` the other way or
    // strictly, forget the factor 1000 (in the comparison or in the value), or read a bounded
    // history.
    #[tokio::test]
    async fn state_at_freshness_uses_the_walk_position_row_and_seconds_times_1000() {
        let rows = [row(5, 50), row(0, 300), row(2, 100)];
        let row_at = |ms| HistoryAt::Row {
            file_updated_at_ms: ms,
        };
        let at = |pos, ms| history_at(&rows, false, pos, &cut(ms));
        assert_eq!(at(Some(1), 0), row_at(100_000));
        assert_eq!(at(Some(2), 0), row_at(100_000), "the cutoff's own row");
        assert_eq!(at(Some(3), 0), row_at(50_000));
        assert_eq!(at(Some(0), 0), row_at(300_000));
        assert_eq!(at(Some(6), i64::MAX), HistoryAt::NoRow);
        assert_eq!(at(None, 150_000), row_at(100_000), "the time rule");
        assert_eq!(at(None, 50_000), row_at(50_000), "at the time counts");
        assert_eq!(at(None, 49_999), HistoryAt::NoRow);
        assert_eq!(
            history_at(&rows, true, Some(0), &cut(i64::MAX)),
            HistoryAt::Bounded
        );

        // Over a real index: the cutoff commit does not touch either document.
        let h = History::new();
        let notes = [event("r", "reviewed", T0 * 1000 + 500)];
        let early = [event("r", "reviewed", T0 * 1000 - 1)];
        h.commit(
            T0,
            &[
                (NOTES, &text("title: Notes\nstatus: active\n", &notes)),
                (
                    "docs/early.md",
                    &text("title: Early\nstatus: active\n", &early),
                ),
            ],
        );
        let v2 = h.commit(T0 + 100, &[("docs/other.md", &status("active"))]);
        h.commit(
            T0 + 200,
            &[(NOTES, &text("title: Notes later\nstatus: active\n", &notes))],
        );
        let ctx = h.ctx();

        let v = stated(&ctx, json!({"id": "notes", "commit": prefix(v2)})).await;
        assert_eq!(
            v["freshness_at_as_of"], "fresh",
            "the row at T0, not the newer one: {v}"
        );
        let v = stated(&ctx, json!({"id": "early", "commit": prefix(v2)})).await;
        assert_eq!(
            v["freshness_at_as_of"], "stale",
            "T0 s is T0 * 1000 ms, after the review: {v}"
        );
    }

    // mutation: choose the row by committer time when the cutoff is on the first-parent line.
    #[tokio::test]
    async fn state_at_freshness_with_out_of_order_committer_times_follows_the_walk() {
        let h = History::new();
        let events = [
            event("r2", "reviewed", (T0 + 40) * 1000),
            event("r", "reviewed", (T0 + 200) * 1000),
        ];
        let v0 = h.commit(
            T0 + 300,
            &[(NOTES, &text("title: A\nstatus: active\n", &events))],
        );
        // Each child below is committed before its parent.
        h.commit(
            T0 + 100,
            &[(NOTES, &text("title: B\nstatus: active\n", &events))],
        );
        let v2 = h.commit(T0 + 50, &[("docs/other.md", &status("one"))]);
        h.commit(T0 + 400, &[("docs/other.md", &status("two"))]);
        let ctx = h.ctx();

        let at_v0 = stated(&ctx, json!({"id": "notes", "commit": prefix(v0)})).await;
        assert_eq!(
            at_v0["freshness_at_as_of"], "stale",
            "the row of v0 (T0 + 300), not the newer row of an earlier time: {at_v0}"
        );
        let at_v2 = stated(&ctx, json!({"id": "notes", "commit": prefix(v2)})).await;
        assert_eq!(
            at_v2["freshness_at_as_of"], "stale",
            "the row before v2 in the walk, though its time is after v2's: {at_v2}"
        );
        assert!(at_v2.get("freshness_note").is_none(), "{at_v2}");
    }
    // mutation: give a side-branch commit a position on the line, read no row by time, forget the
    // factor 1000, or note the missing row as a bounded history.
    #[tokio::test]
    async fn state_at_freshness_at_a_side_branch_commit_reads_the_row_by_committer_time() {
        let h = History::new();
        let reviewed = [event("r", "reviewed", (T0 + 550) * 1000)];
        let v0 = h.commit(
            T0 + 500,
            &[(NOTES, &text("title: Notes\nstatus: active\n", &reviewed))],
        );
        let side = |at: i64, name: &str| {
            h.commit_on(
                at,
                at,
                &[("docs/other.md", Blob::Text(&status(name)))],
                &[v0],
                false,
            )
        };
        // Committed before `v0`, whose row is then the only one and after it.
        let early = side(T0 + 50, "early");
        let late = side(T0 + 600, "late");
        let m1 = h.commit_on(
            T0 + 700,
            T0 + 700,
            &[("docs/other.md", Blob::Text(&status("m1")))],
            &[v0, early],
            true,
        );
        h.commit_on(
            T0 + 800,
            T0 + 800,
            &[("docs/other.md", Blob::Text(&status("m2")))],
            &[m1, late],
            true,
        );
        let ctx = h.ctx();

        let at_early = stated(&ctx, json!({"id": "notes", "commit": prefix(early)})).await;
        assert_eq!(at_early["freshness_at_as_of"], "unknown", "{at_early}");
        assert_eq!(
            at_early["freshness_note"], "no history row at or before the cutoff",
            "{at_early}"
        );

        let at_late = stated(&ctx, json!({"id": "notes", "commit": prefix(late)})).await;
        assert_eq!(
            at_late["freshness_at_as_of"], "fresh",
            "v0's row by its time, then the review after it: {at_late}"
        );
        assert!(at_late.get("freshness_note").is_none(), "{at_late}");
    }

    // mutation: compute the freshness first (a review makes it `fresh`), or read the status now
    // for the past one; or leave `freshness_now` to the events when the status now is superseded.
    #[tokio::test]
    async fn state_at_freshness_is_superseded_when_the_status_at_the_cutoff_is_superseded() {
        let h = History::new();
        let reviewed = [event("r", "reviewed", T0 * 1000)];
        let v1 = h.commit(
            T0,
            &[(
                NOTES,
                &text("title: Notes\nstatus: superseded\n", &reviewed),
            )],
        );
        let v2 = h.commit(
            T0 + 100,
            &[
                (NOTES, &text("title: Notes\nstatus: active\n", &reviewed)),
                ("docs/old.md", &status("superseded")),
            ],
        );
        let ctx = h.ctx();

        let v = stated(&ctx, json!({"id": "notes", "commit": prefix(v1)})).await;
        assert_eq!(v["freshness_at_as_of"], "superseded", "{v}");
        assert_ne!(v["freshness_now"], "superseded", "{v}");
        assert_eq!(v["freshness_changed"], true);

        let old = stated(&ctx, json!({"id": "old", "commit": prefix(v2)})).await;
        assert_eq!(old["freshness_now"], "superseded", "{old}");
        assert_eq!(old["freshness_changed"], false);
    }
    /// A `superseded_by` event section followed by a later `note` section supersedes the document
    /// at the cutoff and now, though its status is `active`: the derived path reads a supersession
    /// from the whole history, as the old catalog's `has_kind` does.
    // mutation: read only the latest event's kind in `past_state` or in `freshness_now`.
    #[tokio::test]
    async fn state_at_reports_a_supersession_that_a_later_event_follows() {
        let h = History::new();
        let events = [
            event("s", "superseded_by", T0 * 1000),
            event("n", "note", T0 * 1000 + 1),
        ];
        let v1 = h.commit(
            T0 + 10,
            &[(NOTES, &text("title: Notes\nstatus: active\n", &events))],
        );
        let ctx = h.ctx();

        let v = stated(&ctx, json!({"id": "notes", "commit": prefix(v1)})).await;
        assert_eq!(v["status_at_as_of"], "active", "{v}");
        assert_eq!(v["freshness_at_as_of"], "superseded", "{v}");
        assert_eq!(v["freshness_now"], "superseded", "{v}");
    }

    // mutation: take events strictly before the cutoff, or every event, or break a tie of one
    // millisecond by the earlier section.
    #[tokio::test]
    async fn state_at_latest_event_summary_ignores_events_after_the_cutoff() {
        let h = History::new();
        let mut tie = event("e2b", "note", T0 * 1000);
        tie.head_commit = Some("h2b".to_owned());
        let events = [
            event("e1", "note", T0 * 1000 - 10),
            event("e2", "reviewed", T0 * 1000),
            tie,
            event("e3", "note", T0 * 1000 + 1),
        ];
        let v1 = h.commit(
            T0,
            &[(NOTES, &text("title: Notes\nstatus: active\n", &events))],
        );
        let ctx = h.ctx();

        let v = stated(&ctx, json!({"id": "notes", "commit": prefix(v1)})).await;

        assert_eq!(
            v["latest_event_at_as_of"],
            json!({"id": "e2b", "kind": "note", "created_at": T0 * 1000, "head_commit": "h2b"}),
            "{v}"
        );
        assert_eq!(
            v["freshness_at_as_of"], "fresh",
            "the review at the cutoff counts: {v}"
        );
    }

    // E4c2-R7: the chain holds a reference per `supersedes` key that resolves: the bare key of the
    // one document that holds it, never its old id; a key that no document, several documents or
    // another repository's name hold is in `supersession_keys` only.
    // mutation: read another rel (`depends_on`) or every citation, give old ids in place of keys,
    // keep a shared key in the chain, drop a key that does not resolve from `supersession_keys`, or
    // keep a duplicate.
    #[tokio::test]
    async fn state_at_derived_supersession_chain_holds_references() {
        let h = History::new();
        let notes = "---\ntitle: Notes\nstatus: active\n---\n# Notes\n\n## Relations\n\n\
                     **Supersedes:** [[plan]] [[ghost]] [[plan]] [[elsewhere/plan]] [[same]]\n\n\
                     **Depends on:** [[other]]\n\nProse cites [[other]].\n";
        let v1 = h.commit(
            T0,
            &[
                (NOTES, notes),
                ("docs/plan.md", &status("superseded")),
                ("docs/other.md", &status("active")),
                ("docs/x/same.md", &status("superseded")),
                ("docs/y/same.md", &status("superseded")),
            ],
        );
        let ctx = h.ctx();
        {
            let cat = ctx.catalog.lock();
            let count: i64 = cat
                .conn
                .query_row("SELECT COUNT(*) FROM artifact", [], |r| r.get(0))
                .unwrap();
            assert_eq!(
                count, 0,
                "precondition: the old catalog lacks every document"
            );
        }

        let v = stated(&ctx, json!({"id": "notes", "commit": prefix(v1)})).await;

        assert_eq!(v["supersession_chain"], json!(["plan"]), "{v}");
        assert_eq!(
            v["supersession_keys"],
            json!(["plan", "ghost", "elsewhere/plan", "same"]),
            "{v}"
        );
    }

    // mutation: resolve the subject before the cutoff check, or change the refusal's text.
    #[tokio::test]
    async fn state_at_with_both_or_neither_cutoff_is_refused_as_today() {
        let h = History::new();
        h.commit(T0, &[(NOTES, &status("active"))]);
        let derived = h.ctx();
        let old = crate::librarian::tools::event_create::tests::mk_ctx(h.root.clone());

        for id in ["notes", "ghost"] {
            for args in [
                json!({"id": id, "commit": "abcd", "timestamp": 1}),
                json!({"id": id}),
            ] {
                let err = state(&derived, args.clone()).await.unwrap_err();
                let text = format!("{err:#}");
                assert!(
                    text.contains("supply exactly one of `commit` or `timestamp`"),
                    "{args}: {text}"
                );
                let mut direct = args.clone();
                let fields = direct.as_object_mut().unwrap();
                let given = fields.remove("id").unwrap();
                fields.insert("artifact_id".to_owned(), given);
                let old_text = format!("{:#}", call(&old, direct).await.unwrap_err());
                assert_eq!(text, old_text, "{args}: the refusal of today");
            }
        }
    }

    // E4c1-R4: `state_at` (it already has `key`) and `graph` nodes get NO `rel_path`: a top-level
    // path would move `doc.state_at` off the librarian guide route, and a graph node is
    // `{node_type, key, id?}` (E4c2-R7).
    // mutation: `put` DocNames into the state_at result or into a graph node.
    #[tokio::test]
    async fn state_at_and_graph_outputs_are_unchanged() {
        let h = History::new();
        let a = text("title: A\nstatus: active\n", &[]).replace("# Doc", "# Doc\n\nSee [[b]].");
        let b = text("title: B\nstatus: active\n", &[]);
        let c1 = h.commit(T0, &[("docs/a.md", &a), ("docs/b.md", &b)]);
        let ctx = h.ctx();
        let keys = |v: &Value| -> std::collections::BTreeSet<String> {
            v.as_object().unwrap().keys().cloned().collect()
        };

        let v = stated(&ctx, json!({"id": "a", "commit": prefix(c1)})).await;
        assert_eq!(
            keys(&v),
            [
                "as_of",
                "as_of_commit",
                "freshness_at_as_of",
                "freshness_changed",
                "freshness_now",
                "frontmatter",
                "key",
                "latest_event_at_as_of",
                "status_at_as_of",
                "supersession_chain",
                "supersession_keys",
            ]
            .map(String::from)
            .into(),
            "{v}"
        );
        assert_eq!(v["key"], "a", "{v}");

        let g = Artifact
            .call(&ctx, json!({"action": "graph", "id": "a", "depth": 1}))
            .await
            .unwrap();
        assert_eq!(
            keys(&g),
            ["edges", "nodes", "unresolved"].map(String::from).into(),
            "{g}"
        );
        assert_eq!(
            g["nodes"],
            json!([
                {"node_type": "artifact", "key": "a"},
                {"node_type": "artifact", "key": "b"},
            ]),
            "{g}"
        );
    }
    // P12 (E4c2-R3): the derived top level names its subject. A uniquely keyed subject carries
    // `key` and no `id`; a keyless subject (`key: null`) and one whose key another document holds
    // carry the 16-hex `id` too, since nothing else in the answer addresses them. No `rel_path`:
    // a top-level path would move `doc.state_at` off the librarian guide route (E4c1-R4, pinned
    // above).
    // mutation: never give `id`, or give it always, or count no holders of the key.
    #[tokio::test]
    async fn state_at_names_a_keyless_or_shared_key_subject_by_id() {
        let h = History::new();
        let body = status("active");
        let c1 = h.commit(
            T0,
            &[
                ("docs/a.md", body.as_str()),
                ("docs/Bad_Name.md", body.as_str()),
                ("docs/x/same.md", body.as_str()),
                ("docs/y/same.md", body.as_str()),
            ],
        );
        let ctx = h.ctx();
        let keys = |v: &Value| -> std::collections::BTreeSet<String> {
            v.as_object().unwrap().keys().cloned().collect()
        };
        let base: std::collections::BTreeSet<String> = [
            "as_of",
            "as_of_commit",
            "freshness_at_as_of",
            "freshness_changed",
            "freshness_now",
            "frontmatter",
            "key",
            "latest_event_at_as_of",
            "status_at_as_of",
            "supersession_chain",
            "supersession_keys",
        ]
        .map(String::from)
        .into();
        let with_id = |mut set: std::collections::BTreeSet<String>| {
            set.insert("id".to_owned());
            set
        };

        let unique = stated(&ctx, json!({"id": "a", "commit": prefix(c1)})).await;
        assert_eq!(keys(&unique), base, "{unique}");
        assert_eq!(unique["key"], "a", "{unique}");

        let bad = id_at(&h.root, "docs/Bad_Name.md");
        let keyless = stated(&ctx, json!({"id": bad, "commit": prefix(c1)})).await;
        assert_eq!(keys(&keyless), with_id(base.clone()), "{keyless}");
        assert_eq!(keyless["key"], Value::Null, "{keyless}");
        assert_eq!(keyless["id"], json!(bad), "{keyless}");

        let x = id_at(&h.root, "docs/x/same.md");
        let shared = stated(&ctx, json!({"id": x, "commit": prefix(c1)})).await;
        assert_eq!(keys(&shared), with_id(base.clone()), "{shared}");
        assert_eq!(shared["key"], "same", "{shared}");
        assert_eq!(shared["id"], json!(x), "{shared}");
    }
}
