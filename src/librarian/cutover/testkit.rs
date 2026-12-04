//! Test fixtures: an old catalog ([`OldFixture`]) filled with the column values the old writers
//! wrote.

use std::path::Path;

use crate::librarian::cutover::old_rows::AugmentationRow;
use crate::librarian::derived::diff::OldCatalog;
use crate::librarian::old_fixture::{EdgeRow, EventRow, OldFixture};
use crate::librarian::preview::row::TestArtifactRowBuilder;

/// An in-memory old catalog filled by `fill`.
pub(crate) fn catalog_with(fill: impl FnOnce(&OldFixture)) -> OldFixture {
    let cat = OldFixture::new();
    fill(&cat);
    cat
}

/// The filled catalog as an [`OldCatalog`] (the connection is moved into it).
pub(crate) fn old_catalog_with(fill: impl FnOnce(&OldFixture)) -> OldCatalog {
    OldCatalog::from_connection(catalog_with(fill).conn).expect("the fixture is a readable catalog")
}

/// The filled catalog written to `dest`, a plain file with no side file (`VACUUM INTO`).
pub(crate) fn old_catalog_file(dest: &Path, fill: impl FnOnce(&OldFixture)) {
    catalog_with(fill)
        .snapshot_to_file(dest)
        .expect("the snapshot is written");
}

/// A document row at `<root>/<rel>`, with a minted slug. Returns the slug.
pub(crate) fn add_doc(cat: &OldFixture, root: &Path, id: &str, rel: &str) -> String {
    let row = TestArtifactRowBuilder::new(id)
        .with_abs_path(root.join(rel))
        .build();
    cat.upsert_artifact_and_mint_slug(&row)
        .expect("the artifact is stored");
    cat.ensure_slug(id).expect("the slug is minted")
}

/// A document row at an arbitrary absolute path (a spelling the tests choose).
pub(crate) fn add_doc_at(cat: &OldFixture, id: &str, abs_path: &str) {
    let row = TestArtifactRowBuilder::new(id)
        .with_abs_path(abs_path)
        .build();
    cat.upsert_artifact(&row).expect("the artifact is stored");
}

/// An event row of `kind` for `artifact_id`.
pub(crate) fn add_event(cat: &OldFixture, id: &str, artifact_id: &str, kind: &str, payload: &str) {
    cat.insert_event(&EventRow {
        id: id.to_owned(),
        artifact_id: artifact_id.to_owned(),
        kind: kind.to_owned(),
        payload: payload.to_owned(),
        anchor_commit: None,
        head_commit: None,
        author: None,
        created_at: 1_000,
    })
    .expect("the event is stored");
}

/// One edge from `src_event_id`.
pub(crate) fn add_edge(
    cat: &OldFixture,
    src_event_id: &str,
    rel: &str,
    dst_event_id: Option<&str>,
    dst_artifact_id: Option<&str>,
    dst_source_id: Option<&str>,
) {
    cat.insert_event_edges(&[EdgeRow {
        src_event_id: src_event_id.to_owned(),
        dst_event_id: dst_event_id.map(str::to_owned),
        dst_artifact_id: dst_artifact_id.map(str::to_owned),
        dst_source_id: dst_source_id.map(str::to_owned),
        rel: rel.to_owned(),
    }])
    .expect("the edge is stored");
}

/// An augmentation row with the given params JSON and entry collection.
pub(crate) fn add_augmentation(
    cat: &OldFixture,
    artifact_id: &str,
    params: &str,
    entry_collection: Option<&str>,
) {
    cat.upsert_augmentation(&AugmentationRow {
        artifact_id: artifact_id.to_owned(),
        prompt: "keep it current".to_owned(),
        params: params.to_owned(),
        created_at: "2026-01-01T00:00:00Z".to_owned(),
        updated_at: "2026-01-01T00:00:00Z".to_owned(),
        params_schema: None,
        append_mode: false,
        history_cap: None,
        entry_collection: entry_collection.map(str::to_owned),
    })
    .expect("the augmentation is stored");
}
