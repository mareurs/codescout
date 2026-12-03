//! `doc(get)` over the checkout's derived index (E4a Task 5): identity and metadata from the
//! index, the body from the working tree, the augmentation from the committed sidecar.
//!
//! Every test builds a temp project that is its own opted-in git repository
//! (`derived::testkit::opted_in`), so a derived read never touches the developer's checkout.

use serde_json::{json, Value};
use std::path::Path;

use crate::librarian::catalog::artifact;
use crate::librarian::catalog::augmentation::{self, AugmentationRow};
use crate::librarian::catalog::events::{self, TestEventRowBuilder};
use crate::librarian::catalog::links::{self, LinkRow};
use crate::librarian::catalog::observations::{self, ObservationRow};
use crate::librarian::derived::testkit::{git, linked_worktree, opted_in};
use crate::librarian::preview::row::{ArtifactRow, TestArtifactRowBuilder};
use crate::librarian::tools::artifact::Artifact;
use crate::librarian::tools::testfixture::{derived_ctx, head_ms, id_at, plain};
use crate::librarian::tools::{LibrarianRecoverableError, Tool, ToolContext};

/// A document with every frontmatter field the head block shows.
const PLAN: &str =
    "---\nkind: spec\nstatus: active\ntitle: Plan A\n---\n# Plan A\n\ncommitted line\n";

/// An old-catalog row at `root/rel` with the id `id` and a title only the old catalog holds.
fn old_row(id: &str, root: &Path, rel: &str, title: &str) -> ArtifactRow {
    TestArtifactRowBuilder::new(id)
        .with_abs_path(root.join(rel))
        .with_title(title)
        .build()
}

/// `doc(get)` through the real dispatch (`Artifact::call`: `refuse_read_with_no_index` runs first).
async fn get(ctx: &ToolContext, args: Value) -> anyhow::Result<Value> {
    let mut args = args;
    args["action"] = json!("get");
    Artifact.call(ctx, args).await
}

async fn got(ctx: &ToolContext, args: Value) -> Value {
    get(ctx, args.clone())
        .await
        .unwrap_or_else(|e| panic!("get {args}: {e:#}"))
}

/// The message of a recoverable refusal.
fn refusal(err: anyhow::Error) -> String {
    err.downcast::<LibrarianRecoverableError>()
        .unwrap_or_else(|e| panic!("a refusal must be recoverable, got: {e:#}"))
        .message
}

#[tokio::test]
async fn a_committed_document_the_old_catalog_lacks_is_got_by_its_key() {
    let (_tmp, root) = opted_in(&[("docs/plan.md", PLAN)]);
    let ctx = derived_ctx(plain(&root), &[]);
    let at = head_ms(&root);

    for text in ["plan", "[[plan]]", " [[ plan ]] "] {
        let v = got(&ctx, json!({"id": text})).await;
        // E4c2-R3: the key `plan` names one document, so the head drops the old id.
        assert!(v.get("id").is_none(), "{text:?}: {v}");
        assert_eq!(v["key"], "plan");
        assert_eq!(v["rel_path"], "docs/plan.md", "{v}");
        assert_eq!(
            (&v["kind"], &v["status"], &v["title"]),
            (&json!("spec"), &json!("active"), &json!("Plan A"))
        );
        assert_eq!(v["owners"], json!([]));
        assert_eq!(v["tags"], json!([]));
        assert_eq!(
            v["created_at"],
            json!(at),
            "created_at is the commit's time"
        );
        assert_eq!(v["updated_at"], json!(at));
        assert!(v["augmentation"].is_null(), "no augmentation: {v}");
        assert!(v.get("uncommitted").is_none(), "a committed document: {v}");
        assert!(
            v.get("id_note").is_none(),
            "a key input has no id note: {v}"
        );
        assert!(v["preview"].is_object(), "the body was read: {v}");
    }
}

/// E4c1-R4: a derived `get` shows the document's `key` and its git-root-relative `rel_path`, also
/// for a session in a subdirectory of the checkout; a uniquely keyed one shows no `id` (E4c2-R3).
// mutation: `put` skips `rel_path`; the path is relative to the session's project directory.
#[tokio::test]
async fn get_derived_shows_key_and_rel_path_for_a_keyed_document() {
    use crate::librarian::tools::find_derived::find_derived_tests as fdt;

    let (_tmp, root) = opted_in(&[("docs/plan.md", PLAN), ("docs/deep/nested.md", PLAN)]);
    for ctx in [
        derived_ctx(plain(&root), &[]),
        derived_ctx(fdt::subdirectory(&root, "docs/deep"), &[]),
    ] {
        let v = got(&ctx, json!({"id": "plan"})).await;
        assert_eq!(v["key"], "plan", "{v}");
        assert_eq!(v["rel_path"], "docs/plan.md", "{v}");
        assert!(v.get("id").is_none(), "{v}");

        let nested = got(&ctx, json!({"id": "[[nested]]"})).await;
        assert_eq!(nested["key"], "nested", "{nested}");
        assert_eq!(nested["rel_path"], "docs/deep/nested.md", "{nested}");
    }
}

/// The key set of the JSON object `v`.
fn key_set(v: &Value) -> std::collections::BTreeSet<&str> {
    v.as_object()
        .unwrap_or_else(|| panic!("not an object: {v}"))
        .keys()
        .map(String::as_str)
        .collect()
}

/// E4c2-R3: a derived `get` of a document whose key one document holds names it by `key` and
/// `rel_path`: no `id`, no `abs_path`. The whole key set.
// mutation: `put` keeps `abs_path`; `put` keeps `id` for a uniquely keyed document.
#[tokio::test]
async fn get_derived_of_a_uniquely_keyed_document_shows_key_and_rel_path_and_no_id_or_abs_path() {
    let (_tmp, root) = opted_in(&[("docs/plan.md", PLAN)]);
    let ctx = derived_ctx(plain(&root), &[]);

    for text in ["plan", "[[plan]]"] {
        let v = got(&ctx, json!({"id": text})).await;
        assert_eq!(
            key_set(&v),
            std::collections::BTreeSet::from([
                "augmentation",
                "created_at",
                "freshness",
                "frontmatter_lines",
                "key",
                "kind",
                "latest_event",
                "owners",
                "preview",
                "provenance",
                "rel_path",
                "status",
                "tags",
                "time_scope",
                "title",
                "topic",
                "updated_at",
            ]),
            "{text}: {v}"
        );
        assert_eq!(
            (&v["key"], &v["rel_path"]),
            (&json!("plan"), &json!("docs/plan.md"))
        );
    }
}

#[tokio::test]
async fn a_working_tree_title_edit_is_shown_and_marked_uncommitted() {
    let (_tmp, root) = opted_in(&[("docs/plan.md", PLAN)]);
    let ctx = derived_ctx(plain(&root), &[]);
    let at = head_ms(&root);
    std::fs::write(
        root.join("docs/plan.md"),
        PLAN.replace("title: Plan A", "title: Plan B"),
    )
    .unwrap();

    let v = got(&ctx, json!({"id": "plan"})).await;
    assert_eq!(v["title"], "Plan B");
    assert_eq!(v["uncommitted"], json!(true));
    assert_eq!(
        v["updated_at"],
        json!(at),
        "the times come from the history cache, which an edit does not change"
    );
}

/// Review Focus 3: `doc(create)` writes a file and nothing commits it; `get` by its key, through
/// the real dispatch, finds it in the working tree.
#[tokio::test]
async fn a_document_made_by_doc_create_is_got_by_its_key_before_any_commit() {
    let (_tmp, root) = opted_in(&[]);
    let ctx = derived_ctx(plain(&root), &[]);
    let made = Artifact
        .call(
            &ctx,
            json!({"action": "create", "repo": "r", "rel_path": "docs/fresh-note.md",
                   "kind": "note", "title": "Fresh note", "body": "## Fresh\n\nnew\n"}),
        )
        .await
        .unwrap_or_else(|e| panic!("create: {e:#}"));
    assert_eq!(
        git(&root, &["rev-list", "--count", "HEAD"]).trim(),
        "1",
        "precondition: nothing was committed after the fixture"
    );

    let v = got(&ctx, json!({"id": "fresh-note"})).await;
    assert_eq!(v["key"], "fresh-note");
    assert_eq!(
        v["rel_path"], made["rel_path"],
        "the document create wrote: {v}"
    );
    assert_eq!(v["title"], "Fresh note");
    assert_eq!(v["uncommitted"], json!(true));
    assert!(
        v.get("id_note").is_none(),
        "get resolved the key itself, so the input was no hex id: {v}"
    );
    assert!(
        v["created_at"].is_null() && v["updated_at"].is_null(),
        "no history yet: {v}"
    );
}

#[tokio::test]
async fn an_unknown_key_is_refused_without_naming_reindex() {
    let (_tmp, root) = opted_in(&[("docs/plan.md", PLAN)]);
    let ctx = derived_ctx(plain(&root), &[]);

    let msg = refusal(get(&ctx, json!({"id": "nothing"})).await.unwrap_err());
    assert!(
        msg.contains("`id`")
            && msg.contains(
                "no committed or working-tree document of this checkout has the key `nothing`"
            ),
        "{msg}"
    );
    assert!(
        !msg.contains("reindex") && !msg.contains("unknown artifact id"),
        "{msg}"
    );
}

/// Review Focus 4: a worktree session reads its own checkout, not the main one.
#[tokio::test]
async fn a_worktree_session_reads_its_own_checkout() {
    let (_tmp, main, wt, project) =
        linked_worktree(&[("docs/plan.md", PLAN), ("docs/gone.md", "# Gone\n")]);
    // The old catalog as the main checkout's indexing left it.
    let rows = [
        old_row(
            &id_at(&main, "docs/plan.md"),
            &main,
            "docs/plan.md",
            "Main row",
        ),
        old_row(
            &id_at(&main, "docs/gone.md"),
            &main,
            "docs/gone.md",
            "Gone row",
        ),
    ];
    let ctx = derived_ctx(project, &rows);
    std::fs::write(
        wt.join("docs/plan.md"),
        PLAN.replace("title: Plan A", "title: Worktree"),
    )
    .unwrap();
    std::fs::remove_file(wt.join("docs/gone.md")).unwrap();

    let v = got(&ctx, json!({"id": "plan", "full": true})).await;
    assert_eq!(v["title"], "Worktree", "the worktree's title: {v}");
    assert_eq!(v["uncommitted"], json!(true));
    assert_eq!(v["rel_path"], "docs/plan.md", "{v}");
    // K3: the head names the document by its key and path, never by a 16-hex id.
    assert!(v.get("id").is_none(), "{v}");

    for text in ["gone"] {
        let msg = refusal(get(&ctx, json!({"id": text})).await.unwrap_err());
        assert!(
            msg.contains("`id`") && !msg.contains("reindex"),
            "{text}: {msg}"
        );
        assert!(
            msg.contains("this checkout"),
            "a deleted file is not served from the main checkout: {msg}"
        );
    }
}

/// Review Focus (E8-2 T2 fix round 1): a `get` and a `find` in a linked-worktree session read no
/// old catalog. The catalog's `artifact` table is dropped, so any read of it fails the call.
// mutation: build the old ids from the old catalog's worktree rows again.
#[tokio::test]
async fn a_worktree_session_get_and_find_read_no_catalog() {
    let (_tmp, main, _wt, project) = linked_worktree(&[("docs/plan.md", PLAN)]);
    let ctx = derived_ctx(
        project,
        &[old_row(
            &id_at(&main, "docs/plan.md"),
            &main,
            "docs/plan.md",
            "Main row",
        )],
    );
    ctx.catalog
        .lock()
        .conn
        .execute_batch("PRAGMA foreign_keys = OFF; DROP TABLE artifact;")
        .unwrap();

    let v = got(&ctx, json!({"id": "plan"})).await;
    assert_eq!(v["rel_path"], "docs/plan.md", "{v}");
    let found = Artifact
        .call(&ctx, json!({"action": "find", "kind": "spec"}))
        .await
        .unwrap_or_else(|e| panic!("find: {e:#}"));
    assert_eq!(found["count"], 1, "{found}");
}

#[tokio::test]
async fn old_catalog_rows_add_nothing_to_a_get() {
    let (_tmp, root) = opted_in(&[("docs/plan.md", PLAN), ("docs/other.md", "# Other\n")]);
    let old = id_at(&root, "docs/plan.md");
    let other = id_at(&root, "docs/other.md");
    let ctx = derived_ctx(
        plain(&root),
        &[
            old_row(&old, &root, "docs/plan.md", "Stale title"),
            old_row(&other, &root, "docs/other.md", "Other"),
        ],
    );
    {
        let cat = ctx.catalog.lock();
        augmentation::upsert(
            &cat,
            &AugmentationRow {
                artifact_id: old.clone(),
                prompt: "Keep updated".to_string(),
                params: "{}".to_string(),
                created_at: "2026-01-01T00:00:00.000Z".to_string(),
                updated_at: "2026-01-01T00:00:00.000Z".to_string(),
                params_schema: None,
                append_mode: false,
                history_cap: None,
                entry_collection: None,
            },
        )
        .unwrap();
        observations::insert(
            &cat,
            &ObservationRow {
                id: None,
                artifact_id: old.clone(),
                text: "a note".into(),
                source: None,
                created_at: 0,
            },
        )
        .unwrap();
        links::insert(
            &cat,
            &LinkRow {
                src_id: old.clone(),
                dst_id: other.clone(),
                rel: "implements".into(),
                created_at: 0,
            },
        )
        .unwrap();
        events::insert(
            &cat,
            &TestEventRowBuilder::new(&old, "reviewed")
                .with_created_at(5)
                .build(),
        )
        .unwrap();
    }

    let v = got(
        &ctx,
        json!({"id": "plan", "include_observations": true, "include_links": true}),
    )
    .await;
    // E4c2-R3: the head names the document by its unique key. K4, K5: no old-catalog fact is read,
    // by any id: no augmentation, no observations.
    assert!(v.get("id").is_none(), "{v}");
    assert_eq!(v["key"], "plan", "{v}");
    assert_eq!(
        v["title"], "Plan A",
        "the head is the index's, not the row's"
    );
    assert!(v["augmentation"].is_null(), "{v}");
    assert!(v.get("observations").is_none(), "{v}");
    // Links are not an old-catalog fact on the derived path (E4d-R6): they are the index's edges,
    // and the file writes none, so the catalog-only `implements` link is not shown.
    assert_eq!(v["links"], json!({"outgoing": [], "incoming": []}), "{v}");
    assert!(v["links_note"].is_string(), "{v}");
    // Events are not an old-catalog fact on the derived path (E4b2-R5): the document's file holds
    // no event section, so the old catalog's `reviewed` event is not shown.
    assert!(v["latest_event"].is_null(), "{v}");
    assert_eq!(v["freshness"], "unknown", "{v}");
}

/// A document whose committed sidecar gives a prompt and shape fields, and which has no old
/// catalog row (a fresh clone), is got with that shape: the same standing instruction `context`
/// shows.
// mutation: read the augmentation from the old catalog row only.
#[tokio::test]
async fn a_get_of_an_augmented_file_with_no_row_keeps_its_shape_fields() {
    let doc = "---\nkind: tracker\nstatus: active\ntitle: Z\n\
               expects_augmentation: docs/augmentations/z.yaml\n---\n# Z\n";
    let sidecar = "prompt: P\nentry_collection: rows\nappend_mode: true\nhistory_cap: 5\n";
    let (_tmp, root) = opted_in(&[("docs/z.md", doc), ("docs/augmentations/z.yaml", sidecar)]);
    let ctx = derived_ctx(plain(&root), &[]);

    let v = got(&ctx, json!({"id": "z"})).await;

    let aug = &v["augmentation"];
    assert_eq!(aug["prompt"], "P", "{v}");
    assert_eq!(aug["entry_collection"], "rows", "{v}");
    assert_eq!(aug["append_mode"], true, "{v}");
    assert_eq!(aug["history_cap"], 5, "{v}");
}

/// K4, K5, Review Focus: a document whose committed sidecar gives a shape is got with exactly that
/// shape, whatever an old row and an old augmentation row say; a document with an old augmentation
/// row and no sidecar has `augmentation: null`. The answer reads no observation, no commit distance
/// and no old timestamp: `provenance` carries neither `head_commit` nor `commits_behind_head`.
// mutation: merge the old row's timestamps into the block; serve the old row when no sidecar.
#[tokio::test]
async fn get_of_a_sidecar_only_document_returns_its_augmentation() {
    let doc = "---\nkind: tracker\nstatus: active\ntitle: Z\n\
               expects_augmentation: docs/augmentations/z.yaml\n---\n# Z\n";
    let sidecar = "prompt: P\nentry_collection: rows\nappend_mode: true\nhistory_cap: 5\n";
    let (_tmp, root) = opted_in(&[
        ("docs/z.md", doc),
        ("docs/augmentations/z.yaml", sidecar),
        ("docs/plan.md", PLAN),
    ]);
    let (z, plan) = (id_at(&root, "docs/z.md"), id_at(&root, "docs/plan.md"));
    let ctx = derived_ctx(
        plain(&root),
        &[
            old_row(&z, &root, "docs/z.md", "Z"),
            old_row(&plan, &root, "docs/plan.md", "Plan A"),
        ],
    );
    {
        let cat = ctx.catalog.lock();
        for id in [&z, &plan] {
            augmentation::upsert(
                &cat,
                &AugmentationRow {
                    artifact_id: id.clone(),
                    prompt: "OLD".to_string(),
                    params: "{}".to_string(),
                    created_at: "2026-01-01T00:00:00.000Z".to_string(),
                    updated_at: "2026-01-03T00:00:00.000Z".to_string(),
                    params_schema: None,
                    append_mode: false,
                    history_cap: None,
                    entry_collection: None,
                },
            )
            .unwrap();
        }
    }

    let v = got(&ctx, json!({"id": "z", "include_observations": true})).await;
    assert_eq!(
        key_set(&v["augmentation"]),
        std::collections::BTreeSet::from([
            "append_mode",
            "entry_collection",
            "history_cap",
            "params_schema",
            "prompt",
        ]),
        "{v}"
    );
    assert_eq!(v["augmentation"]["prompt"], "P", "{v}");
    assert_eq!(v["augmentation"]["entry_collection"], "rows", "{v}");
    assert!(v.get("observations").is_none(), "{v}");
    let provenance = v["provenance"].as_object().unwrap_or_else(|| panic!("{v}"));
    assert!(
        !provenance.contains_key("head_commit") && !provenance.contains_key("commits_behind_head"),
        "{v}"
    );

    let plain_doc = got(&ctx, json!({"id": "plan"})).await;
    assert!(
        plain_doc["augmentation"].is_null(),
        "an old augmentation row alone gives no augmentation: {plain_doc}"
    );
}

/// `provenance.refreshed_at_commit` is the `head_commit` of the newest `reviewed` event and nothing
/// else: an old augmentation row that still names a commit does not win over it, and a document
/// with no `reviewed` event has none.
// mutation: read the old augmentation row's commit before the reviewed event's.
#[tokio::test]
async fn provenance_comes_from_the_newest_reviewed_event_only() {
    use crate::librarian::text::event_text::{render_event_section, EventText};

    let event = |id: &str, at: i64, head: &str| EventText {
        id: id.to_owned(),
        kind: "reviewed".to_owned(),
        created_at_ms: at,
        author: None,
        anchor_commit: None,
        head_commit: Some(head.to_owned()),
        parent: None,
        resolves: None,
        source: None,
        mutates: Vec::new(),
        payload: json!({"text": id}),
    };
    let mut text = String::from("---\ntitle: Notes\n---\n# Notes\n\n## Events\n\n");
    for e in [event("r-old", 1, "c-old"), event("r-new", 2, "c-new")] {
        text.push_str(&render_event_section(&e));
    }
    let (_tmp, root) = opted_in(&[("docs/notes.md", &text), ("docs/bare.md", "# Bare\n")]);
    let old = id_at(&root, "docs/notes.md");
    let ctx = derived_ctx(plain(&root), &[]);
    {
        let cat = ctx.catalog.lock();
        artifact::upsert(&cat, &old_row(&old, &root, "docs/notes.md", "Notes")).unwrap();
        augmentation::upsert(
            &cat,
            &AugmentationRow {
                artifact_id: old.clone(),
                prompt: "Keep updated".to_string(),
                params: "{}".to_string(),
                created_at: "2026-01-01T00:00:00.000Z".to_string(),
                updated_at: "2026-01-01T00:00:00.000Z".to_string(),
                params_schema: None,
                append_mode: false,
                history_cap: None,
                entry_collection: None,
            },
        )
        .unwrap();
    }

    let v = got(&ctx, json!({"id": "notes"})).await;
    assert_eq!(v["provenance"]["refreshed_at_commit"], "c-new", "{v}");

    let bare = got(&ctx, json!({"id": "bare"})).await;
    assert!(
        bare["provenance"].get("refreshed_at_commit").is_none(),
        "{bare}"
    );
    assert!(
        bare["provenance"].get("commits_behind_head").is_none(),
        "{bare}"
    );
}

#[tokio::test]
async fn full_returns_the_working_tree_body() {
    let (_tmp, root) = opted_in(&[("docs/plan.md", PLAN)]);
    let ctx = derived_ctx(plain(&root), &[]);
    std::fs::write(
        root.join("docs/plan.md"),
        PLAN.replace("committed line", "working-tree line"),
    )
    .unwrap();

    let v = got(&ctx, json!({"id": "plan", "full": true})).await;
    let body = v["body"].as_str().unwrap();
    assert!(
        body.contains("working-tree line") && !body.contains("committed line"),
        "{body}"
    );
    let v = got(&ctx, json!({"id": "plan", "start_line": 8, "end_line": 8})).await;
    assert_eq!(v["body"], "working-tree line", "{v}");
}

/// An id from `scope=umbrella|all` (a row of another repository) is refused with the one hex
/// refusal (H1).
#[tokio::test]
async fn a_hex_id_from_an_umbrella_find_is_refused_by_a_derived_read() {
    const FAR: &str = "fedcba9876543210";
    let (tmp, root) = opted_in(&[("docs/plan.md", PLAN)]);
    let elsewhere = std::fs::canonicalize(tmp.path())
        .unwrap()
        .join("other-repo");
    std::fs::create_dir_all(elsewhere.join("docs")).unwrap();
    std::fs::write(elsewhere.join("docs/far.md"), "# Far\n\nfar body\n").unwrap();
    let row = old_row(FAR, &elsewhere, "docs/far.md", "Far");
    let derived = derived_ctx(plain(&root), std::slice::from_ref(&row));

    let err = get(&derived, json!({"id": FAR}))
        .await
        .expect_err("a row of another repository is not in this checkout's index");
    assert_eq!(
        refusal(err),
        crate::librarian::tools::doc_ref::hex_refusal("id").message
    );
}

/// E4b2-R5: `latest_event` and the freshness inputs (the newest `reviewed` event's time, and its
/// `head_commit` as the `refreshed_at_commit` of the provenance) come from the document's event
/// sections, the store `event_list` reads; the old catalog's events of the same document are not
/// looked at.
///
/// mutation: read the old catalog's `events` for the derived subject (the old `superseded_by`
/// event below makes `freshness` "superseded" and `latest_event` the old row).
#[tokio::test]
async fn get_on_a_derived_checkout_reads_latest_event_and_freshness_from_the_sections() {
    use crate::librarian::text::event_text::{render_event_section, EventText};

    // Far past the file's modification time, so a `reviewed` event after it makes it fresh.
    const FUTURE: i64 = 4_102_444_800_000;
    let event = |id: &str, kind: &str, at: i64, head: Option<&str>| EventText {
        id: id.to_owned(),
        kind: kind.to_owned(),
        created_at_ms: FUTURE + at,
        author: None,
        anchor_commit: None,
        head_commit: head.map(str::to_owned),
        parent: None,
        resolves: None,
        source: None,
        mutates: Vec::new(),
        payload: json!({"text": id}),
    };
    let mut text = String::from("---\ntitle: Notes\n---\n# Notes\n\n## Events\n\n");
    for e in [
        event("r-old", "reviewed", 0, Some("c-old")),
        event("r-new", "reviewed", 1, Some("c-new")),
        event("n1", "note", 2, None),
    ] {
        text.push_str(&render_event_section(&e));
    }
    let (_tmp, root) = opted_in(&[("docs/notes.md", &text), ("docs/bare.md", "# Bare\n")]);
    let old = id_at(&root, "docs/notes.md");
    let ctx = derived_ctx(plain(&root), &[]);
    {
        let cat = ctx.catalog.lock();
        artifact::upsert(&cat, &old_row(&old, &root, "docs/notes.md", "Notes")).unwrap();
        events::insert(
            &cat,
            &TestEventRowBuilder::new(&old, "superseded_by")
                .with_id("old-event")
                .with_created_at(FUTURE + 9)
                .build(),
        )
        .unwrap();
    }

    let v = got(&ctx, json!({"id": "notes"})).await;
    assert_eq!(
        v["latest_event"],
        json!({
            "id": "n1",
            "kind": "note",
            "created_at": FUTURE + 2,
            "head_commit": null,
        }),
        "{v}"
    );
    assert_eq!(v["freshness"], "fresh", "{v}");
    assert_eq!(
        v["provenance"]["refreshed_at_commit"], "c-new",
        "the newest reviewed event's head commit: {v}"
    );

    // A document with no event section: no event, freshness unknown.
    let bare = got(&ctx, json!({"id": "bare"})).await;
    assert!(bare["latest_event"].is_null(), "{bare}");
    assert_eq!(bare["freshness"], "unknown", "{bare}");
    assert!(
        bare["provenance"].get("refreshed_at_commit").is_none(),
        "{bare}"
    );
}

/// `superseded_by` has no event section (E4b2-R4): a superseded document says so by its status, so
/// the derived `get` reports `freshness: "superseded"` from `status: superseded`, as `state_at`
/// does (E4b2-R6). Any other status keeps the freshness the events give.
///
/// mutation: leave out the status branch (the superseded document reads "unknown"), or apply it
/// whatever the status.
#[tokio::test]
async fn get_on_a_derived_checkout_reports_superseded_freshness_when_the_status_is_superseded() {
    let (_tmp, root) = opted_in(&[
        (
            "docs/old.md",
            "---\nstatus: superseded\ntitle: Old\n---\n# Old\n",
        ),
        ("docs/live.md", PLAN),
    ]);
    let ctx = derived_ctx(plain(&root), &[]);

    let old = got(&ctx, json!({"id": "old"})).await;
    assert_eq!(old["status"], "superseded", "{old}");
    assert!(
        old["latest_event"].is_null(),
        "no superseded_by section: {old}"
    );
    assert_eq!(old["freshness"], "superseded", "{old}");

    let live = got(&ctx, json!({"id": "live"})).await;
    assert_eq!(live["status"], "active", "{live}");
    assert_eq!(live["freshness"], "unknown", "no reviewed event: {live}");
}
/// The derived `get` reads a supersession from the whole history, as the old catalog's
/// `has_kind` does: a `superseded_by` event section followed by a later `note` section keeps
/// `freshness: "superseded"` though the status is `active` and the newest event is the note.
///
/// mutation: read only the newest event's kind for the derived `superseded`; drop the event-section
/// half of `Derived::superseded` (keep only the status).
#[tokio::test]
async fn get_on_a_derived_checkout_reports_a_supersession_that_a_later_event_follows() {
    use crate::librarian::text::event_text::{render_event_section, EventText};
    let event = |id: &str, kind: &str, at: i64| EventText {
        id: id.to_owned(),
        kind: kind.to_owned(),
        created_at_ms: 1_794_637_800_000 + at * 60_000,
        author: Some("alice".to_owned()),
        anchor_commit: None,
        head_commit: None,
        parent: None,
        resolves: None,
        source: None,
        mutates: Vec::new(),
        payload: json!({"text": id}),
    };
    let mut text =
        String::from("---\nkind: spec\nstatus: active\ntitle: Old\n---\n# Old\n\n## Events\n\n");
    text.push_str(&render_event_section(&event("e1", "superseded_by", 0)));
    text.push_str(&render_event_section(&event("e2", "note", 1)));
    let (_tmp, root) = opted_in(&[("docs/old.md", &text)]);
    let ctx = derived_ctx(plain(&root), &[]);

    let old = got(&ctx, json!({"id": "old"})).await;
    assert_eq!(old["status"], "active", "{old}");
    assert_eq!(old["latest_event"]["kind"], "note", "{old}");
    assert_eq!(old["freshness"], "superseded", "{old}");
}

/// The fixture of the `get` links tests (E4d-R6): `plan` cites `other` and the entry `R-1` of
/// `ledger`; `other` and the keyless `docs/Bad_Name.md` cite `plan`. The old catalog holds a row
/// for each, and a catalog-only `implements` link from `plan` to `other`, which no file writes.
fn links_fixture() -> (tempfile::TempDir, std::path::PathBuf, Vec<ArtifactRow>) {
    let (tmp, root) = opted_in(&[
        (
            "docs/plan.md",
            "# Plan\n\nSee [[other]].\n\nAnd [[ledger:R-1]].\n",
        ),
        ("docs/other.md", "# Other\n\nBack to [[plan]].\n"),
        ("docs/ledger.md", "# Ledger\n\n## R-1 — first\n\nbody\n"),
        ("docs/Bad_Name.md", "# Bad\n\n\nCites [[plan]].\n"),
    ]);
    let rows: Vec<ArtifactRow> = [
        "docs/plan.md",
        "docs/other.md",
        "docs/ledger.md",
        "docs/Bad_Name.md",
    ]
    .iter()
    .map(|rel| old_row(&id_at(&root, rel), &root, rel, "Old"))
    .collect();
    (tmp, root, rows)
}

/// The catalog-only link of [`links_fixture`].
fn insert_catalog_link(ctx: &ToolContext, root: &Path) {
    links::insert(
        &ctx.catalog.lock(),
        &LinkRow {
            src_id: id_at(root, "docs/plan.md"),
            dst_id: id_at(root, "docs/other.md"),
            rel: "implements".into(),
            created_at: 0,
        },
    )
    .unwrap();
}

/// E4d-R6: on the derived path `links` and `entry_links` come from the index's `edge` table. Each
/// item names the document at the edge's other end by `key` and `rel_path` (`id` only where the
/// key cannot address it, here the keyless citer), with the edge's `rel`, `kind` and `line`;
/// `entry_links` keeps the entry edges and adds their `token`. The catalog-only `implements` link
/// is not shown. The whole key set of every item is compared.
// mutation: read the old catalog's links on the derived path; read outgoing edges only; drop the
// `id` of a keyless citer, or keep it on a keyed one; leave `token` out of `entry_links`.
#[tokio::test]
async fn get_links_on_the_derived_path_come_from_the_index() {
    let (_tmp, root, rows) = links_fixture();
    let ctx = derived_ctx(plain(&root), &rows);
    insert_catalog_link(&ctx, &root);

    let v = got(&ctx, json!({"id": "plan", "include_links": true})).await;

    let other = json!({"key": "other", "rel_path": "docs/other.md", "rel": "cites",
                       "kind": "file", "line": 3});
    let ledger = json!({"key": "ledger", "rel_path": "docs/ledger.md", "rel": "cites",
                        "kind": "entry", "line": 5});
    let bad = json!({"key": null,
                     "rel_path": "docs/Bad_Name.md", "rel": "cites", "kind": "file", "line": 4});
    assert_eq!(
        v["links"],
        json!({"outgoing": [other, ledger], "incoming": [bad, other]}),
        "{v}"
    );
    let mut ledger_entry = ledger.clone();
    ledger_entry["token"] = json!("R-1");
    assert_eq!(
        v["entry_links"],
        json!({"outgoing": [ledger_entry], "incoming": []}),
        "{v}"
    );

    // `links_direction` and `links_rel` narrow both lists.
    let inward = got(
        &ctx,
        json!({"id": "plan", "include_links": true, "links_direction": "in"}),
    )
    .await;
    assert_eq!(
        inward["links"],
        json!({"outgoing": [], "incoming": [bad, other]}),
        "{inward}"
    );
    let labelled = got(
        &ctx,
        json!({"id": "plan", "include_links": true, "links_rel": "depends_on"}),
    )
    .await;
    assert_eq!(
        labelled["links"],
        json!({"outgoing": [], "incoming": []}),
        "{labelled}"
    );
    let bad_direction = get(
        &ctx,
        json!({"id": "plan", "include_links": true, "links_direction": "up"}),
    )
    .await
    .unwrap_err();
    assert!(
        refusal(bad_direction).contains("invalid links_direction 'up'"),
        "the derived path refuses a bad direction as the old path does"
    );
}

/// E4d-R6: the derived `links` carry a `links_note` that names what the index does not hold until
/// the cutover writes it into files.
// mutation: drop the note; name only the scanner's forms; put the note on the old path.
#[tokio::test]
async fn get_links_carry_a_note_that_names_the_unexported_forms() {
    let (_tmp, root, rows) = links_fixture();
    let ctx = derived_ctx(plain(&root), &rows);

    let v = got(&ctx, json!({"id": "plan", "include_links": true})).await;
    let note = v["links_note"]
        .as_str()
        .unwrap_or_else(|| panic!("a links_note: {v}"));
    for named in [
        "doc(link)",
        "supersedes",
        "implements",
        "relates",
        "related",
        "peer_of",
        "worktree_of",
        "append_entry",
        "16-hex id",
        "markdown path link",
        "<stem>:TOKEN",
        "cutover",
        // Final review m4: `doc(link)` writes a relation line, which the index shows; the note
        // names the links the catalog alone holds.
        "recorded in the catalog alone",
    ] {
        assert!(note.contains(named), "the note names {named:?}: {note}");
    }
    let without = got(&ctx, json!({"id": "plan"})).await;
    assert!(
        without.get("links_note").is_none(),
        "no links asked, no note: {without}"
    );
}
