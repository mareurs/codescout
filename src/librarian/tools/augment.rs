use crate::librarian::tools::ToolContext;
use anyhow::Result;
use serde::Deserialize;
use serde_json::Value;

/// The keys `doc(action="augment")` accepts. The verb writes none of them (an augmentation is a
/// sidecar file), but an unknown key is still refused by name, so a typo is not read as a good call.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    id: String,
    #[serde(default)]
    prompt: Option<String>,
    #[serde(default)]
    params: Option<Value>,
    #[serde(default)]
    params_path: Option<String>,
    #[serde(default)]
    params_schema: Option<Value>,
    #[serde(default)]
    merge: bool,
    #[serde(default)]
    append_mode: Option<bool>,
    #[serde(default)]
    history_cap: Option<usize>,
    #[serde(default)]
    entry_collection: Option<String>,
}

/// Argument parse for `augment` (on the flattened args): pure, no catalog or filesystem access.
/// `call` runs it first, and [`preflight`] runs it alone so a malformed call is refused before anything resolves.
fn parse_args(args: Value) -> Result<Args> {
    serde_json::from_value(args).map_err(|e| {
        super::deser_error(
            e,
            "augment",
            "doc(action=\"augment\") requires 'id'",
            "e.g. doc(action=\"augment\", id=\"<key>\", augment={prompt: \"...\"}). Get the key from doc(action=\"find\", ...), which shows the id only where a key cannot name the document. codescout writes no augmentation: the call is refused naming the sidecar file to write.",
        )
    })
}

/// The part of `call` that cannot write: refuses a malformed call with the tool's own error.
/// See `artifact::preflight`.
pub(crate) fn preflight(args: &Value) -> Result<()> {
    parse_args(args.clone()).map(|_| ())
}

/// `doc(action="augment", id=…, augment={prompt, …})` dispatches here via
/// `artifact.rs`'s `flatten_augment_args`, which lifts the nested `augment` object
/// and carries `id`/`merge` into it — so this function still reads a flat `Args`.
pub(crate) async fn call(ctx: &ToolContext, args: Value) -> Result<Value> {
    let Args {
        id,
        params,
        params_path,
        entry_collection,
        prompt,
        params_schema,
        merge,
        append_mode,
        history_cap,
    } = parse_args(args)?;
    // The shape keys are accepted and not written: they are in `Args` for its unknown-key check.
    let _accepted_not_written = (prompt, params_schema, merge, append_mode, history_cap);

    // Above the `params_path` read and above the guard: a call that writes params is refused
    // before any file is read or any worktree forked, so a missing file gets this refusal and
    // not an I/O error.
    if params.is_some() || params_path.is_some() || entry_collection.is_some() {
        return Err(super::params_refusal::params_write_refusal(&id).into());
    }

    // `id` is the text the caller typed (the door leaves it) and the checkout's derived index names
    // the document. The resolver's refusal is the answer for a key that names none; a document it
    // resolves gets the one refusal: an augmentation is the sidecar file the document declares, and
    // codescout writes no row, file or sidecar for it (E8-1a, R1).
    let project = super::derived_checkout_for_write(ctx)?;
    let target = super::write_target::resolve_for_write(ctx, project, "id", &id).await?;
    // The sidecar the document declares, read through the read door; a file that does not read
    // declares none.
    let declared = crate::librarian::read_door::ReadDoor::new(super::managed_roots(ctx))
        .text(&target.abs_path)
        .map(|text| super::params_refusal::declared_sidecar_of(&text))
        .unwrap_or(super::params_refusal::DeclaredSidecar::None);
    Err(super::params_refusal::augment_refusal_for(&target.rel_path, &declared).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::catalog::{artifact, Catalog};
    use crate::librarian::tools::{LibrarianRecoverableError, TestToolContextBuilder};
    use serde_json::json;

    fn mk_ctx() -> ToolContext {
        let cat = Catalog::open_in_memory().unwrap();
        TestToolContextBuilder::new(cat).build()
    }

    fn seed_artifact(ctx: &ToolContext, id: &str) {
        seed_artifact_at(
            ctx,
            id,
            std::path::PathBuf::from(format!("/test/repo/{id}.md")),
        );
    }

    fn seed_artifact_at(ctx: &ToolContext, id: &str, abs_path: std::path::PathBuf) {
        let now = chrono::Utc::now().timestamp_millis();
        let cat = ctx.catalog.lock();
        artifact::upsert(
            &cat,
            &crate::librarian::preview::row::ArtifactRow {
                id: id.to_string(),
                abs_path,
                kind: "tracker".to_string(),
                status: "active".to_string(),
                title: Some("T".to_string()),
                owners: vec![],
                tags: vec![],
                topic: None,
                time_scope: None,
                source: None,
                created_at: now,
                updated_at: now,
                file_mtime: now,
                file_sha256: "x".to_string(),
                confidence: 1.0,
            },
        )
        .unwrap();
    }

    /// F1 (2026-09-02 fix round on 5da2537d): `doc.augment`'s schema promises
    /// "Unknown keys are REJECTED, not ignored" but `Args` had no
    /// `#[serde(deny_unknown_fields)]`, so a misspelled shape field (e.g.
    /// `render_tempalte`) silently deserialized as absent instead of refusing —
    /// writing a half-configured shape while reporting success. Mirrors
    /// `create::tests::create_augment_rejects_an_unknown_field`, whose
    /// `AugmentSpec` already carries the attribute.
    #[tokio::test]
    async fn rejects_an_unknown_field_instead_of_silently_dropping_it() {
        let ctx = mk_ctx();
        seed_artifact(&ctx, "fa0e000000000004");
        let err = call(
            &ctx,
            serde_json::json!({"id": "fa0e000000000004", "prompt": "p", "render_tempalte": "typo"}),
        )
        .await
        .expect_err("a misspelled shape field must be rejected, not silently dropped");
        let msg = err.to_string();
        assert!(
            msg.contains("render_tempalte") || msg.contains("unknown field"),
            "error must name the unrecognised field so the typo is findable: {msg}"
        );
    }

    // =================================================================
    // D11 — gate_check note event emission
    // =================================================================

    /// Scalars are the same class of mistake and must not fall through either.
    #[tokio::test]
    async fn params_path_scalar_is_refused() {
        let ctx = mk_ctx();
        seed_artifact(&ctx, "fa0e000000000014");
        let tmp = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(tmp.path(), "42").unwrap();
        let err = call(
            &ctx,
            json!({
                "id": "fa0e000000000014",
                "prompt": "p",
                "params_path": tmp.path().to_str().unwrap()
            }),
        )
        .await
        .unwrap_err();
        assert!(err.downcast_ref::<LibrarianRecoverableError>().is_some());
    }
}
