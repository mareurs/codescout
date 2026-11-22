use anyhow::{anyhow, Result};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use super::ToolContext;
use crate::librarian::catalog::{artifact, events};

/// Intermediate result of replaying events for a single artifact up to a cutoff.
/// Returned by [`replay_state_at`] and consumed by both `artifact_state_at`
/// and `workspace_state_at`.
pub(crate) struct ReplayedState {
    pub(crate) status: Value,
    pub(crate) frontmatter: Map<String, Value>,
    /// The fields of `frontmatter` that no event up to the cutoff set. Their value is the one the
    /// artifact row holds now, so it says nothing about the cutoff: a change after the cutoff, or a
    /// change that no event recorded, is not undone in it.
    pub(crate) seeded_from_current_row: Vec<String>,
    pub(crate) freshness_at_as_of: crate::librarian::freshness::Freshness,
    pub(crate) latest_event_summary: Option<Value>,
    pub(crate) supersession_chain: Vec<String>,
}

/// Resolve a commit hash or raw timestamp to a cutoff `i64` epoch-ms value.
///
/// For commit hashes, supports prefix matching (e.g. an 8-char short SHA
/// resolves against the stored 40-char hash). Bug-tracker #8 / F-5 fix.
/// Ambiguous prefixes (matching ≥2 commits) return an explicit error
/// listing the conflicting SHAs.
pub(crate) fn resolve_cutoff_ts(
    ctx: &ToolContext,
    commit: Option<&str>,
    timestamp: Option<i64>,
) -> Result<i64> {
    if let Some(hash) = commit {
        let cat = ctx.catalog.lock();
        // Find all hashes that start with the supplied prefix. LIMIT 2 keeps
        // the ambiguity check cheap — we only need to know if there's 1 or
        // many.
        let mut stmt = cat
            .conn
            .prepare("SELECT hash, authored_at FROM commits WHERE hash LIKE ?1 || '%' LIMIT 2")?;
        let rows: Vec<(String, Option<i64>)> = stmt
            .query_map(rusqlite::params![hash], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, Option<i64>>(1)?))
            })?
            .filter_map(|r| r.ok())
            .collect();
        match rows.len() {
            0 => Err(crate::tools::RecoverableError::with_hint(
                format!("commit {hash} not indexed"),
                "Run librarian(action=\"reindex\") to index recent commits (it backfills the commits table that commit= reads), or pass `timestamp` (ms epoch) instead of `commit`.",
            )
            .into()),
            1 => rows[0]
                .1
                .ok_or_else(|| anyhow!("commit {hash} has no authored_at timestamp")),
            _ => Err(anyhow!(
                "commit prefix {hash} is ambiguous (matches at least {} and {}); \
                 use a longer prefix or the full 40-char SHA",
                rows[0].0,
                rows[1].0
            )),
        }
    } else {
        Ok(timestamp.unwrap())
    }
}

/// Replay all events for `art` up to (and including) `cutoff_ts`, returning
/// the reconstructed state and freshness-at-as-of.
///
/// Caller must hold the catalog lock and pass `&Catalog` directly.
pub(crate) fn replay_state_at(
    cat: &crate::librarian::catalog::Catalog,
    art: &crate::librarian::catalog::artifact::ArtifactRow,
    cutoff_ts: i64,
) -> Result<ReplayedState> {
    // Push the cutoff into SQL via `until` so we don't pull post-cutoff
    // events just to drop them in Rust.
    let mut filtered =
        events::timeline_for_artifact(cat, &art.id, None, Some(cutoff_ts), usize::MAX)?;
    // timeline_for_artifact returns newest-first; reverse for chronological replay.
    filtered.reverse();

    // Seed frontmatter from the current artifact row (fallback for un-patched fields).
    let mut frontmatter = crate::librarian::catalog::artifact::build_frontmatter_map(art);

    let mut latest_event_row: Option<events::EventRow> = None;
    let mut latest_reviewed_at: Option<i64> = None;
    let mut superseded = false;
    let mut superseded_by: Option<String> = None;
    // The fields an event up to the cutoff set; every other field is still the row's value.
    let mut replayed: std::collections::HashSet<String> = std::collections::HashSet::new();

    for ev in filtered {
        let p: Value = serde_json::from_str(&ev.payload).unwrap_or(Value::Null);
        match ev.kind.as_str() {
            "status_change" => {
                if let Some(s) = p.get("to").and_then(|v| v.as_str()) {
                    frontmatter.insert("status".into(), Value::String(s.into()));
                    replayed.insert("status".into());
                }
            }
            "field_patch" => {
                if let (Some(field), Some(to)) = (
                    p.get("field").and_then(|v| v.as_str()),
                    p.get("to").cloned(),
                ) {
                    frontmatter.insert(field.into(), to);
                    replayed.insert(field.into());
                }
            }
            "reviewed" => {
                latest_reviewed_at = Some(ev.created_at);
            }
            "superseded_by" => {
                // Set by the kind, not by the payload: an event with no readable target still says the
                // artifact was superseded, and nothing later undoes it.
                superseded = true;
                superseded_by = p
                    .get("target_artifact_id")
                    .and_then(|v| v.as_str())
                    .map(String::from);
            }
            _ => {}
        }
        latest_event_row = Some(ev);
    }

    let freshness_at_as_of =
        crate::librarian::freshness::compute(crate::librarian::freshness::FreshnessInputs {
            superseded,
            latest_reviewed_at,
            file_updated_at: art.file_mtime,
            topo_distance_from_head: None,
            freshness_horizon: crate::librarian::freshness::FRESHNESS_HORIZON_DEFAULT,
        });

    let supersession_chain: Vec<String> = superseded_by.into_iter().collect();
    let status_now = frontmatter.get("status").cloned().unwrap_or(Value::Null);

    let latest_event_summary = latest_event_row.as_ref().map(|e| {
        json!({
            "id": e.id,
            "kind": e.kind,
            "created_at": e.created_at,
            "head_commit": e.head_commit,
        })
    });

    Ok(ReplayedState {
        status: status_now,
        seeded_from_current_row: frontmatter
            .keys()
            .filter(|k| !replayed.contains(*k))
            .cloned()
            .collect(),
        frontmatter,
        freshness_at_as_of,
        latest_event_summary,
        supersession_chain,
    })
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
            "e.g. doc(action=\"state_at\", id=\"<16-hex>\", commit=\"<sha>\"). Supply exactly one of commit or timestamp (ms epoch) as the cutoff. Get an id from doc(action=\"find\", ...).",
        )
    })?;

    match (&a.commit, &a.timestamp) {
        (Some(_), Some(_)) | (None, None) => {
            return Err(crate::tools::RecoverableError::with_hint(
                "supply exactly one of `commit` or `timestamp`",
                "e.g. doc(action=\"state_at\", id=\"<16-hex>\", commit=\"<sha>\") or doc(action=\"state_at\", id=\"<16-hex>\", timestamp=<ms epoch>). Pass one cutoff, not both and not neither.",
            )
            .into());
        }
        _ => {}
    }

    let cutoff_ts = resolve_cutoff_ts(ctx, a.commit.as_deref(), a.timestamp)?;

    let (state, freshness_now, refusal) = {
        use rusqlite::{params, OptionalExtension};
        let cat = ctx.catalog.lock();
        let art = artifact::get(&cat, &a.artifact_id)?
            .ok_or_else(|| anyhow!("artifact not found: {}", a.artifact_id))?;
        let state = replay_state_at(&cat, &art, cutoff_ts)?;

        let superseded =
            crate::librarian::catalog::events::has_kind(&cat, &art.id, "superseded_by")?;
        let latest_reviewed_now: Option<i64> = cat
            .conn
            .query_row(
                "SELECT MAX(created_at) FROM events \
                 WHERE artifact_id=?1 AND kind='reviewed'",
                params![art.id],
                |r| r.get::<_, Option<i64>>(0),
            )
            .optional()?
            .flatten();

        let fn_now =
            crate::librarian::freshness::compute(crate::librarian::freshness::FreshnessInputs {
                superseded,
                latest_reviewed_at: latest_reviewed_now,
                file_updated_at: art.file_mtime,
                topo_distance_from_head: None,
                freshness_horizon: crate::librarian::freshness::FRESHNESS_HORIZON_DEFAULT,
            });

        let refusal = crate::librarian::read_door::listing_refusal(
            &crate::librarian::read_door::ReadDoor::new(super::managed_roots(ctx)),
            &art,
        );
        (state, fn_now, refusal)
    };

    // A row the read door refuses replays from the values a walk took from the file behind the
    // link: those are withheld (review round 2, R2-3).
    let mut state = state;
    let withheld = refusal.map(|why| {
        for k in crate::librarian::read_door::ROW_FIELDS_FROM_FILE {
            state.frontmatter.remove(*k);
        }
        state.status = Value::Null;
        let kept = &state.frontmatter;
        state
            .seeded_from_current_row
            .retain(|k| kept.contains_key(k));
        format!("{why:#}")
    });

    let mut out = json!({
        "as_of": cutoff_ts,
        "status_at_as_of": state.status,
        "frontmatter": Value::Object(state.frontmatter),
        "seeded_from_current_row": state.seeded_from_current_row,
        "freshness_at_as_of": state.freshness_at_as_of,
        "freshness_now": freshness_now,
        "freshness_changed": state.freshness_at_as_of != freshness_now,
        "latest_event_at_as_of": state.latest_event_summary,
        "supersession_chain": state.supersession_chain,
    });
    if let Some(w) = withheld {
        out["withheld"] = json!(w);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::catalog::artifact::{
        upsert as art_insert, ArtifactRow, TestArtifactRowBuilder,
    };
    use crate::librarian::catalog::commits::{upsert_many, CommitRow};
    use crate::librarian::catalog::events::{insert as ev_insert, EventRow, TestEventRowBuilder};
    use crate::librarian::tools::event_create::tests::mk_ctx;
    use tempfile::TempDir;

    fn art(id: &str) -> ArtifactRow {
        TestArtifactRowBuilder::new(id).build()
    }

    fn seed(ctx: &ToolContext, id: &str) {
        let cat = ctx.catalog.lock();
        art_insert(&cat, &art(id)).unwrap();
    }

    fn ev(artifact_id: &str, kind: &str, payload: Value, ts: i64) -> EventRow {
        TestEventRowBuilder::new(artifact_id, kind)
            .with_payload(payload.to_string())
            .with_created_at(ts)
            .build()
    }

    #[tokio::test]
    async fn replay_status_change() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        seed(&ctx, "a1");

        // Write a status_change event at ts=10
        {
            let cat = ctx.catalog.lock();
            ev_insert(
                &cat,
                &ev(
                    "a1",
                    "status_change",
                    json!({"from": "active", "to": "done"}),
                    10,
                ),
            )
            .unwrap();
        }

        // Query at ts=20 — event is visible → status should be "done"
        let result = call(&ctx, json!({"artifact_id": "a1", "timestamp": 20}))
            .await
            .unwrap();
        assert_eq!(
            result["status_at_as_of"], "done",
            "at ts=20 status should be done"
        );

        // Query at ts=5 — event not yet seen → status should be "active" (seeded)
        let result = call(&ctx, json!({"artifact_id": "a1", "timestamp": 5}))
            .await
            .unwrap();
        assert_eq!(
            result["status_at_as_of"], "active",
            "at ts=5 status should be active"
        );
    }
    /// The row is as the event left it, `done`; the cutoff is before the event. Nothing says what
    /// the status was then, so the result names it as the row's value of today.
    #[tokio::test]
    async fn a_status_changed_only_after_the_cutoff_is_named_as_taken_from_the_current_row() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        {
            let cat = ctx.catalog.lock();
            let row = TestArtifactRowBuilder::new("c1")
                .with_status("done")
                .build();
            art_insert(&cat, &row).unwrap();
            ev_insert(&cat, &ev("c1", "status_change", json!({"to": "done"}), 10)).unwrap();
        }

        let before = call(&ctx, json!({"artifact_id": "c1", "timestamp": 5}))
            .await
            .unwrap();
        let seeded = before["seeded_from_current_row"].as_array().unwrap();
        assert!(seeded.contains(&json!("status")), "{before}");

        let after = call(&ctx, json!({"artifact_id": "c1", "timestamp": 20}))
            .await
            .unwrap();
        let seeded = after["seeded_from_current_row"].as_array().unwrap();
        assert!(!seeded.contains(&json!("status")), "{after}");
        assert_eq!(after["status_at_as_of"], "done", "{after}");
    }

    /// A field an event patched by the cutoff is replayed, so it is not named; the fields no event
    /// touched are, and the field a later event patches is named at a cutoff before it.
    #[tokio::test]
    async fn only_the_fields_no_event_set_by_the_cutoff_are_named_as_seeded() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        {
            let cat = ctx.catalog.lock();
            let row = TestArtifactRowBuilder::new("c2").with_title("Now").build();
            art_insert(&cat, &row).unwrap();
            let patch = json!({"field": "title", "to": "Now"});
            ev_insert(&cat, &ev("c2", "field_patch", patch, 10)).unwrap();
        }

        let after = call(&ctx, json!({"artifact_id": "c2", "timestamp": 20}))
            .await
            .unwrap();
        let seeded: Vec<&str> = after["seeded_from_current_row"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|v| v.as_str())
            .collect();
        assert!(!seeded.contains(&"title"), "{after}");
        assert!(
            seeded.contains(&"status") && seeded.contains(&"kind"),
            "{after}"
        );

        let before = call(&ctx, json!({"artifact_id": "c2", "timestamp": 5}))
            .await
            .unwrap();
        let seeded = before["seeded_from_current_row"].as_array().unwrap();
        assert!(seeded.contains(&json!("title")), "{before}");
    }

    #[tokio::test]
    async fn superseded_by_listed_in_chain() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        seed(&ctx, "b1");

        {
            let cat = ctx.catalog.lock();
            ev_insert(
                &cat,
                &ev(
                    "b1",
                    "superseded_by",
                    json!({"target_artifact_id": "other"}),
                    5,
                ),
            )
            .unwrap();
        }

        let result = call(&ctx, json!({"artifact_id": "b1", "timestamp": 10}))
            .await
            .unwrap();
        let chain = result["supersession_chain"].as_array().unwrap();
        assert!(!chain.is_empty(), "supersession_chain should not be empty");
        assert_eq!(chain[0], "other");
    }

    /// Nothing in the event model undoes a supersession, so an event written after it (a note, a
    /// field patch) must not hide it. `freshness_at_as_of` follows the cutoff: before the
    /// supersession the artifact is not superseded, after it it is, whatever came later.
    // mutation: pass the kind of the newest event to `compute`, as the callers did; read the
    // supersession from the events after the cutoff.
    #[tokio::test]
    async fn a_later_event_does_not_hide_a_supersession() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        seed(&ctx, "c1");
        {
            let cat = ctx.catalog.lock();
            ev_insert(
                &cat,
                &ev(
                    "c1",
                    "superseded_by",
                    json!({"target_artifact_id": "other"}),
                    5,
                ),
            )
            .unwrap();
            ev_insert(&cat, &ev("c1", "note", json!({"text": "later"}), 7)).unwrap();
        }

        let after = call(&ctx, json!({"artifact_id": "c1", "timestamp": 10}))
            .await
            .unwrap();
        assert_eq!(after["freshness_at_as_of"], json!("superseded"), "{after}");
        assert_eq!(after["freshness_now"], json!("superseded"), "{after}");

        let before = call(&ctx, json!({"artifact_id": "c1", "timestamp": 3}))
            .await
            .unwrap();
        assert_ne!(
            before["freshness_at_as_of"],
            json!("superseded"),
            "{before}"
        );
        assert_eq!(before["freshness_now"], json!("superseded"), "{before}");
        assert_eq!(before["freshness_changed"], json!(true), "{before}");
    }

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
    async fn an_unindexed_commit_is_recoverable_and_names_the_real_reindex_action() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        seed(&ctx, "e1");

        let (msg, hint) = refusal(
            call(&ctx, json!({"artifact_id": "e1", "commit": "0000000"}))
                .await
                .unwrap_err(),
        );
        assert_eq!(msg, "commit 0000000 not indexed");
        assert!(
            hint.contains("librarian(action=\"reindex\")"),
            "the hint must name the real reindex action; got: {hint}"
        );
        assert!(
            !msg.contains("librarian_reindex") && !hint.contains("librarian_reindex"),
            "`librarian_reindex` is not a tool; got msg: {msg}, hint: {hint}"
        );
        assert!(
            hint.contains("timestamp"),
            "the hint must offer the cutoff that needs no index; got: {hint}"
        );
    }

    #[tokio::test]
    async fn requires_exactly_one_of_commit_timestamp() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        seed(&ctx, "c1");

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

    #[tokio::test]
    async fn commit_lookup_uses_authored_at() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        seed(&ctx, "d1");

        // Insert commit row: hash="abc", authored_at=15
        {
            let cat = ctx.catalog.lock();
            upsert_many(
                &cat,
                &[CommitRow {
                    hash: "abc".into(),
                    git_root: "/r".into(),
                    authored_at: Some(15),
                    subject: None,
                    topo_order: None,
                }],
            )
            .unwrap();

            // Event at ts=10 (before authored_at=15) — should be visible
            ev_insert(
                &cat,
                &ev(
                    "d1",
                    "status_change",
                    json!({"from": "active", "to": "done"}),
                    10,
                ),
            )
            .unwrap();

            // Event at ts=20 (after authored_at=15) — should NOT be visible
            ev_insert(
                &cat,
                &ev(
                    "d1",
                    "status_change",
                    json!({"from": "done", "to": "archived"}),
                    20,
                ),
            )
            .unwrap();
        }

        // Query at commit "abc" → authored_at=15 → only first event visible
        let result = call(&ctx, json!({"artifact_id": "d1", "commit": "abc"}))
            .await
            .unwrap();
        assert_eq!(
            result["status_at_as_of"], "done",
            "at commit abc (authored_at=15) status should be done, not archived"
        );
    }
}
