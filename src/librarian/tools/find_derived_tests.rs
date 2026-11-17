//! `doc(find)` over the checkout's derived index (E4a Task 6): a structured `find` at scope
//! `project` lists the checkout's committed files and working tree, with their keys, filtered as
//! E4a-R19 rules and ordered as E4a-R9 rules; `semantic`, the wider scopes and the widening hints
//! stay on the old catalog.
//!
//! Every test that reads the index builds a temp project that is its own opted-in git repository
//! (`derived::testkit::opted_in`), so a derived read never touches the developer's checkout.

use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use super::{derived_page, ArchivedCount};
use crate::librarian::catalog::artifact::{self, ArtifactRow, TestArtifactRowBuilder};
use crate::librarian::catalog::augmentation::{self, AugmentationRow};
use crate::librarian::catalog::Catalog;
use crate::librarian::current_project::CurrentProject;
use crate::librarian::derived::query;
use crate::librarian::derived::reader::open_fresh;
use crate::librarian::derived::testkit::{git, linked_worktree, opted_in};
use crate::librarian::filter::{self, FilterNode};
use crate::librarian::tools::artifact::Artifact;
use crate::librarian::tools::testfixture::{derived_ctx, head_ms, id_at, plain};
use crate::librarian::tools::{derived_checkout, TestToolContextBuilder, Tool, ToolContext};
use crate::librarian::workspace::Root;
use crate::tools::RecoverableError;

/// A committed document with every frontmatter field the items show.
const PLAN: &str =
    "---\nkind: spec\nstatus: active\ntitle: Plan A\n---\n# Plan A\n\ncommitted line\n";

/// A document of `kind`, `status` and `title`, with `extra` frontmatter lines (each ending in a
/// newline).
fn md(kind: &str, status: &str, title: &str, extra: &str) -> String {
    format!("---\nkind: {kind}\nstatus: {status}\ntitle: {title}\n{extra}---\n# {title}\n\nbody\n")
}

/// `doc(find)` through the real dispatch (`Artifact::call`).
async fn find(ctx: &ToolContext, args: Value) -> anyhow::Result<Value> {
    let mut args = args;
    args["action"] = json!("find");
    Artifact.call(ctx, args).await
}

async fn found(ctx: &ToolContext, args: Value) -> Value {
    find(ctx, args.clone())
        .await
        .unwrap_or_else(|e| panic!("find {args}: {e:#}"))
}

/// The items' paths relative to `root`, in page order.
fn rels(v: &Value, root: &Path) -> Vec<String> {
    let prefix = format!("{}/", root.display());
    v["items"]
        .as_array()
        .unwrap_or_else(|| panic!("no items: {v}"))
        .iter()
        .map(|i| {
            i["abs_path"]
                .as_str()
                .and_then(|p| p.strip_prefix(&prefix))
                .unwrap_or_else(|| panic!("{i} is not under {prefix}"))
                .to_string()
        })
        .collect()
}

/// The item at `root/rel`.
fn item<'a>(v: &'a Value, root: &Path, rel: &str) -> &'a Value {
    let abs = json!(root.join(rel).display().to_string());
    v["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["abs_path"] == abs)
        .unwrap_or_else(|| panic!("{rel} is not listed: {v}"))
}

/// An old-catalog row at `root/rel` with the id E3's rule gives it and a title only the old
/// catalog holds.
fn old_row(root: &Path, rel: &str, title: &str) -> ArtifactRow {
    TestArtifactRowBuilder::new(&id_at(root, rel))
        .with_abs_path(root.join(rel))
        .with_title(title)
        .build()
}

/// An augmentation row on the old id `id` (its artifact row must exist).
fn augment(ctx: &ToolContext, id: &str) {
    let cat = ctx.catalog.lock();
    augmentation::upsert(
        &cat,
        &AugmentationRow {
            artifact_id: id.to_string(),
            prompt: "Keep updated".to_string(),
            params: "{}".to_string(),
            last_refreshed_at: None,
            refresh_count: 0,
            created_at: "2026-01-01T00:00:00.000Z".to_string(),
            updated_at: "2026-01-01T00:00:00.000Z".to_string(),
            render_template: None,
            params_schema: None,
            append_mode: false,
            history_cap: None,
            entry_collection: None,
            refreshed_at_commit: None,
        },
    )
    .unwrap();
}

/// A context on the OLD catalog (`DerivedSource::Absent`) for `project`, its catalog holding
/// `rows`, with the git root as the catalog root `name`.
fn old_ctx(project: CurrentProject, rows: &[ArtifactRow], name: &str) -> ToolContext {
    let cat = Catalog::open_in_memory().unwrap();
    for row in rows {
        artifact::upsert(&cat, row).unwrap();
    }
    TestToolContextBuilder::new(cat)
        .with_root(Root {
            name: name.into(),
            path: project.git_root.clone(),
        })
        .with_current_project(Arc::new(project))
        .build()
}

/// The refusal `e` as text: a `RecoverableError`'s message and guidance.
fn recoverable(e: &anyhow::Error) -> String {
    format!(
        "{:?}",
        e.downcast_ref::<RecoverableError>()
            .unwrap_or_else(|| panic!("not a recoverable refusal: {e:#}"))
    )
}
/// The hint of the recoverable refusal `e`.
fn hint(e: &anyhow::Error) -> String {
    match &e
        .downcast_ref::<RecoverableError>()
        .unwrap_or_else(|| panic!("not a recoverable refusal: {e:#}"))
        .guidance
    {
        Some(crate::tools::Guidance::Hint(h)) => h.clone(),
        other => panic!("no hint: {other:?}"),
    }
}
/// The message of the recoverable refusal `e` (its `Display` carries the hint too).
fn message(e: &anyhow::Error) -> String {
    e.downcast_ref::<RecoverableError>()
        .unwrap_or_else(|| panic!("not a recoverable refusal: {e:#}"))
        .message
        .clone()
}

fn parse(v: Value) -> FilterNode {
    serde_json::from_value(v).unwrap()
}

/// Commit `files` (written into the working tree and staged) on `HEAD` at `seconds` since the
/// epoch, author and committer alike, so the commit's time is the test's and not the clock's.
fn commit_at(root: &Path, files: &[(&str, &str)], seconds: i64) {
    let repo = git2::Repository::open(root).unwrap();
    let mut index = repo.index().unwrap();
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
        index.add_path(Path::new(rel)).unwrap();
    }
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let sig = git2::Signature::new("T", "t@example.invalid", &git2::Time::new(seconds, 0)).unwrap();
    let parent = repo.head().unwrap().peel_to_commit().unwrap();
    repo.commit(Some("HEAD"), &sig, &sig, "later", &tree, &[&parent])
        .unwrap();
}

#[tokio::test]
async fn committed_documents_the_old_catalog_lacks_are_listed_with_their_keys() {
    let notes = md("note", "open", "Notes", "");
    let (_tmp, root) = opted_in(&[
        ("docs/plan.md", PLAN),
        ("docs/notes.md", &notes),
        ("docs/Bad_Name.md", "# Bad name\n"),
    ]);
    let ctx = derived_ctx(plain(&root), &[]);
    let at = head_ms(&root);

    let v = found(&ctx, json!({})).await;
    assert_eq!(
        rels(&v, &root),
        ["docs/Bad_Name.md", "docs/notes.md", "docs/plan.md"],
        "{v}"
    );
    assert_eq!(v["count"], 3);
    for rel in ["docs/Bad_Name.md", "docs/notes.md", "docs/plan.md"] {
        let i = item(&v, &root, rel);
        assert_eq!(i["id"], json!(id_at(&root, rel)), "the old id: {i}");
        assert_eq!(i["updated_at"], json!(at), "the commit's time: {i}");
        assert!(i.get("uncommitted").is_none(), "committed: {i}");
    }
    let plan = item(&v, &root, "docs/plan.md");
    assert_eq!(
        (&plan["key"], &plan["kind"], &plan["status"], &plan["title"]),
        (
            &json!("plan"),
            &json!("spec"),
            &json!("active"),
            &json!("Plan A")
        )
    );
    assert_eq!(item(&v, &root, "docs/notes.md")["key"], "notes");
    assert!(
        item(&v, &root, "docs/Bad_Name.md").get("key").is_none(),
        "a document without a key carries no `key`: {v}"
    );
    assert!(
        v["hints"].get("unindexed_files").is_none(),
        "the working-tree layer covers the tree: no unindexed-file hint (E4a-R9): {v}"
    );
}

/// Review Focus 3: a status edited in the working tree, and a document `doc(create)` wrote and
/// nothing committed, are what a status filter sees.
#[tokio::test]
async fn a_working_tree_status_edit_is_seen_by_the_filter() {
    let (_tmp, root) = opted_in(&[("docs/plan.md", PLAN)]);
    // The old catalog still says `active`.
    let ctx = derived_ctx(plain(&root), &[old_row(&root, "docs/plan.md", "Plan A")]);
    std::fs::write(
        root.join("docs/plan.md"),
        PLAN.replace("status: active", "status: done"),
    )
    .unwrap();

    let v = found(&ctx, json!({"status": "done"})).await;
    assert_eq!(rels(&v, &root), ["docs/plan.md"], "{v}");
    assert_eq!(v["items"][0]["key"], "plan");
    assert_eq!(v["items"][0]["uncommitted"], json!(true));
    let v = found(&ctx, json!({"filter": {"status": {"eq": "active"}}})).await;
    assert_eq!(v["count"], 0, "the stale status is not seen: {v}");

    let made = Artifact
        .call(
            &ctx,
            json!({"action": "create", "repo": "r", "rel_path": "docs/fresh-note.md",
                   "kind": "note", "status": "open", "title": "Fresh note",
                   "body": "## Fresh\n\nnew\n"}),
        )
        .await
        .unwrap_or_else(|e| panic!("create: {e:#}"));
    assert_eq!(
        git(&root, &["rev-list", "--count", "HEAD"]).trim(),
        "1",
        "precondition: nothing was committed after the fixture"
    );
    let v = found(&ctx, json!({"kind": "note", "status": "open"})).await;
    assert_eq!(rels(&v, &root), ["docs/fresh-note.md"], "{v}");
    let fresh = &v["items"][0];
    assert_eq!(fresh["id"], made["id"], "the id create returned: {fresh}");
    assert_eq!(fresh["key"], "fresh-note");
    assert_eq!(fresh["uncommitted"], json!(true));
    assert!(fresh["updated_at"].is_null(), "no history yet: {fresh}");
}

#[tokio::test]
async fn archived_documents_are_hidden_unless_asked_for() {
    let active = md("spec", "active", "Live", "");
    let archived = md("spec", "archived", "Old", "");
    let (_tmp, root) = opted_in(&[("docs/a.md", &active), ("docs/b.md", &archived)]);
    let ctx = derived_ctx(plain(&root), &[]);

    let v = found(&ctx, json!({})).await;
    assert_eq!(rels(&v, &root), ["docs/a.md"], "{v}");
    assert_eq!(
        v["hints"]["hidden_archived"],
        json!(1),
        "the archived document the index holds (and the old catalog lacks) is counted: {v}"
    );
    assert!(v["hints"]["include_archived_hint"].is_string(), "{v}");
    let v = found(&ctx, json!({"include_archived": true})).await;
    assert_eq!(rels(&v, &root), ["docs/a.md", "docs/b.md"], "{v}");
    assert!(v["hints"].get("hidden_archived").is_none(), "{v}");
    let v = found(&ctx, json!({"status": "archived"})).await;
    assert_eq!(rels(&v, &root), ["docs/b.md"], "{v}");
    assert!(v["hints"].get("hidden_archived").is_none(), "{v}");
    let v = found(&ctx, json!({"filter": {"status": {"in": ["archived"]}}})).await;
    assert_eq!(
        rels(&v, &root),
        ["docs/b.md"],
        "a status in the filter turns the hiding off: {v}"
    );
    assert!(v["hints"].get("hidden_archived").is_none(), "{v}");
}
/// `hidden_archived` on the derived path counts the derived documents, like `more_in_scope`:
/// a document archived by a working-tree edit is counted, an archived old row of a file that is
/// gone is not, and the count is right under a filter, a `key` filter among them.
#[tokio::test]
async fn hidden_archived_counts_the_derived_documents() {
    let live = md("spec", "active", "Live", "");
    let note = md("note", "active", "Note", "");
    let (_tmp, root) = opted_in(&[
        ("docs/a.md", &live),
        ("docs/b.md", &live),
        ("docs/n.md", &note),
    ]);
    // The old catalog: an archived row of a file that is gone.
    let mut gone = old_row(&root, "docs/gone.md", "Gone");
    gone.status = "archived".into();
    let ctx = derived_ctx(plain(&root), &[gone]);
    // Archived in the working tree only.
    std::fs::write(
        root.join("docs/b.md"),
        live.replace("status: active", "status: archived"),
    )
    .unwrap();

    let v = found(&ctx, json!({})).await;
    assert_eq!(rels(&v, &root), ["docs/a.md", "docs/n.md"], "{v}");
    assert_eq!(v["hints"]["hidden_archived"], json!(1), "{v}");
    let v = found(&ctx, json!({"kind": "spec"})).await;
    assert_eq!(rels(&v, &root), ["docs/a.md"], "{v}");
    assert_eq!(v["hints"]["hidden_archived"], json!(1), "{v}");
    let v = found(&ctx, json!({"kind": "note"})).await;
    assert!(
        v["hints"].get("hidden_archived").is_none(),
        "no archived note: {v}"
    );
    let v = found(&ctx, json!({"filter": {"key": {"in": ["a", "b"]}}})).await;
    assert_eq!(rels(&v, &root), ["docs/a.md"], "{v}");
    assert_eq!(
        v["hints"]["hidden_archived"],
        json!(1),
        "a `key` filter keeps the count: {v}"
    );
    let v = found(&ctx, json!({"filter": {"key": {"eq": "a"}}})).await;
    assert!(v["hints"].get("hidden_archived").is_none(), "{v}");
}

#[tokio::test]
async fn tags_contains_and_in_mean_membership() {
    let a = md("spec", "active", "A", "tags: [x, y]\nowners: [ann]\n");
    let b = md("spec", "active", "B", "tags: [y]\n");
    let c = md("spec", "active", "C", "");
    let (_tmp, root) = opted_in(&[("docs/a.md", &a), ("docs/b.md", &b), ("docs/c.md", &c)]);
    let ctx = derived_ctx(plain(&root), &[]);

    for (filter, want) in [
        (json!({"tags": {"contains": "x"}}), vec!["docs/a.md"]),
        (
            json!({"tags": {"in": ["y"]}}),
            vec!["docs/a.md", "docs/b.md"],
        ),
        (
            json!({"tags": {"nin": ["x"]}}),
            vec!["docs/b.md", "docs/c.md"],
        ),
        (json!({"owners": {"contains": "ann"}}), vec!["docs/a.md"]),
        (json!({"owners": {"in": ["ann", "bob"]}}), vec!["docs/a.md"]),
        (
            json!({"owners": {"nin": ["ann"]}}),
            vec!["docs/b.md", "docs/c.md"],
        ),
    ] {
        let v = found(&ctx, json!({"filter": filter})).await;
        assert_eq!(rels(&v, &root), want, "{filter}: {v}");
    }
}

#[tokio::test]
async fn rel_path_filters_match_and_a_range_op_has_the_old_message_and_the_derived_hint() {
    let doc = md("spec", "active", "D", "");
    let (_tmp, root) = opted_in(&[
        ("docs/plans/a.md", &doc),
        ("docs/b.md", &doc),
        ("notes/docs/plans/c.md", &doc),
    ]);
    let ctx = derived_ctx(plain(&root), &[]);

    let v = found(
        &ctx,
        json!({"filter": {"rel_path": {"contains": "plans/"}}}),
    )
    .await;
    assert_eq!(
        rels(&v, &root),
        ["docs/plans/a.md", "notes/docs/plans/c.md"],
        "{v}"
    );
    let v = found(&ctx, json!({"rel_path": "plans/"})).await;
    assert_eq!(
        rels(&v, &root),
        ["docs/plans/a.md", "notes/docs/plans/c.md"],
        "the top-level lift: {v}"
    );
    assert!(v["corrections"].is_object(), "the lift is reported: {v}");
    let v = found(&ctx, json!({"filter": {"rel_path": {"prefix": "docs/"}}})).await;
    assert_eq!(
        rels(&v, &root),
        ["docs/b.md", "docs/plans/a.md"],
        "a prefix is anchored at the repository root: {v}"
    );

    for range in [
        json!({"rel_path": {"gt": "a"}}),
        json!({"not": {"rel_path": {"lte": "z"}}}),
    ] {
        let e = find(&ctx, json!({"filter": range})).await.unwrap_err();
        let Err(sql) = filter::compile(&parse(range.clone())) else {
            panic!("compile accepted {range}")
        };
        assert_eq!(message(&e), message(&sql), "the old message: {range}");
        assert!(
            hint(&e).starts_with("`rel_path` is the path relative to the repository root"),
            "the hint describes the derived path's rel_path: {}",
            hint(&e)
        );
    }

    // An empty page with a `rel_path` filter scans no disk and so never names `reindex`; the
    // same call on the old catalog does (the root is named as the old scan looks it up).
    let empty = json!({"and": [{"rel_path": {"contains": "plans/"}}, {"kind": {"eq": "nothing"}}]});
    let named = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_root(Root {
            name: "checkout".into(),
            path: root.clone(),
        })
        .with_current_project(Arc::new(plain(&root)))
        .with_derived_reads()
        .build();
    let v = found(&named, json!({"filter": empty})).await;
    assert_eq!(v["count"], 0, "{v}");
    let old = old_ctx(plain(&root), &[], "checkout");
    let e = find(&old, json!({"filter": empty})).await.unwrap_err();
    assert!(
        format!("{e:#}").contains("reindex"),
        "precondition: the old path scans the disk here: {e:#}"
    );
}

#[tokio::test]
async fn an_unknown_field_is_refused_and_key_is_accepted() {
    let (_tmp, root) = opted_in(&[("docs/plan.md", PLAN), ("docs/other.md", PLAN)]);
    let ctx = derived_ctx(plain(&root), &[]);

    let unknown = json!({"nope": {"eq": 1}});
    let e = find(&ctx, json!({"filter": unknown})).await.unwrap_err();
    let Err(sql) = filter::compile(&parse(unknown)) else {
        panic!("compile accepted an unknown field")
    };
    assert_eq!(message(&e), message(&sql), "the old message");
    assert!(
        hint(&e).ends_with("\"id\", \"key\"]"),
        "the hint makes `key` discoverable: {}",
        hint(&e)
    );

    let v = found(&ctx, json!({"filter": {"key": {"eq": "plan"}}})).await;
    assert_eq!(rels(&v, &root), ["docs/plan.md"], "{v}");
    assert!(
        v["hints"].get("more_in_repo").is_none() && v["hints"].get("hidden_archived").is_none(),
        "`more_in_repo` is the old catalog's count, which is not taken against a `key` filter \
         (the old catalog has no `key`); `hidden_archived` is computed from the derived set, \
         where no matching document is archived: {v}"
    );
    let v = found(
        &ctx,
        json!({"filter": {"key": {"in": ["other", "absent"]}}, "limit": 0}),
    )
    .await;
    assert_eq!(
        v["hints"]["more_in_scope"],
        json!(1),
        "more_in_scope still counts the derived page: {v}"
    );
}
/// A filter `compile` refuses is refused on the derived path with the same recoverable error,
/// whatever the documents: here none is in scope, and the bad leaf follows a `key` leaf (so the
/// old catalog's counts, which would compile it, are not taken).
#[tokio::test]
async fn a_malformed_filter_is_refused_with_no_document_in_scope() {
    let (_tmp, root) = opted_in(&[]);
    let ctx = derived_ctx(plain(&root), &[]);
    assert_eq!(
        found(&ctx, json!({"include_archived": true})).await["count"],
        0,
        "precondition: no document in scope"
    );

    for bad in [
        json!({"topic": {"in": "a"}}),
        json!({"topic": {"in": []}}),
        json!({"title": {"prefix": 5}}),
        json!({"title": {"contains": ["x"]}}),
        json!({"topic": {"near": "a"}}),
        json!({"topic": {"eq": "a", "ne": "b"}}),
        json!({"or": []}),
    ] {
        let filter = json!({"and": [{"key": {"eq": "x"}}, bad.clone()]});
        let e = find(&ctx, json!({"filter": filter})).await.unwrap_err();
        let Err(sql) = filter::compile(&parse(bad.clone())) else {
            panic!("compile accepted {bad}")
        };
        assert_eq!(recoverable(&e), recoverable(&sql), "{bad}");
    }
}

/// E4a-R9's order: uncommitted documents first, then `updated_at` descending (a document with no
/// history after every dated one), then `rel_path` ascending; a total order, so pages of it are
/// disjoint and together are the whole.
#[tokio::test]
async fn equal_times_page_by_rel_path_and_pages_are_disjoint() {
    let doc = md("spec", "active", "D", "");
    let (_tmp, root) = opted_in(&[
        ("docs/d.md", &doc),
        ("docs/c.md", &doc),
        ("docs/b.md", &doc),
        ("docs/a.md", &doc),
        ("docs/e.md", &doc),
    ]);
    let at = head_ms(&root);
    // A later commit (2096) touches one document.
    commit_at(&root, &[("docs/z.md", &doc)], 4_000_000_000);
    // Uncommitted: an edit of a committed document (dated) and a new file (no history), whose
    // path sorts before every other.
    std::fs::write(root.join("docs/e.md"), doc.replace("title: D", "title: E")).unwrap();
    std::fs::write(root.join("docs/a-new.md"), &doc).unwrap();
    let ctx = derived_ctx(plain(&root), &[]);

    let want = [
        "docs/e.md",
        "docs/a-new.md",
        "docs/z.md",
        "docs/a.md",
        "docs/b.md",
        "docs/c.md",
        "docs/d.md",
    ];
    let whole = found(&ctx, json!({"limit": 50})).await;
    assert_eq!(rels(&whole, &root), want, "{whole}");
    assert_eq!(item(&whole, &root, "docs/e.md")["updated_at"], json!(at));
    assert!(item(&whole, &root, "docs/a-new.md")["updated_at"].is_null());
    assert_eq!(
        item(&whole, &root, "docs/z.md")["updated_at"],
        json!(4_000_000_000_000_i64)
    );

    let mut paged = Vec::new();
    for offset in [0, 2, 4, 6] {
        let v = found(&ctx, json!({"limit": 2, "offset": offset})).await;
        let page = rels(&v, &root);
        assert!(
            page.iter().all(|p| !paged.contains(p)),
            "page at {offset} overlaps an earlier page: {page:?} {paged:?}"
        );
        let more = 7usize.saturating_sub(offset + page.len());
        assert_eq!(
            v["hints"]["more_in_scope"],
            if more > 0 { json!(more) } else { Value::Null },
            "offset {offset}: {v}"
        );
        paged.extend(page);
    }
    assert_eq!(paged, want);
}

#[tokio::test]
async fn a_subdirectory_project_lists_only_its_own_documents() {
    let doc = md("spec", "active", "D", "");
    let (_tmp, root) = opted_in(&[
        ("sub/docs/a.md", &doc),
        ("sub-x/b.md", &doc),
        ("top.md", &doc),
    ]);
    let project = CurrentProject {
        abs_path: root.join("sub"),
        git_root: root.clone(),
        main_root: None,
        umbrella: None,
    };
    let ctx = derived_ctx(project, &[]);

    let v = found(&ctx, json!({})).await;
    assert_eq!(rels(&v, &root), ["sub/docs/a.md"], "{v}");
    assert_eq!(v["items"][0]["key"], "a");

    // `rel_path` stays relative to the git root in a subdirectory project (E4a-R19).
    for (filter, want) in [
        (
            json!({"rel_path": {"eq": "sub/docs/a.md"}}),
            vec!["sub/docs/a.md"],
        ),
        (
            json!({"rel_path": {"prefix": "sub/"}}),
            vec!["sub/docs/a.md"],
        ),
        (json!({"rel_path": {"eq": "docs/a.md"}}), vec![]),
        (json!({"rel_path": {"prefix": "docs/"}}), vec![]),
    ] {
        let v = found(&ctx, json!({"filter": filter})).await;
        assert_eq!(rels(&v, &root), want, "{filter}: {v}");
    }
}

/// The page is filtered by `base`, the filter before `apply_scope`: a stale worktree registration
/// in the old catalog, at a directory of this checkout, does not hide this checkout's own files.
#[tokio::test]
async fn a_stale_worktree_registration_does_not_hide_the_checkouts_own_files() {
    let doc = md("spec", "active", "D", "");
    let (_tmp, root) = opted_in(&[("docs/a.md", &doc), ("nested/b.md", &doc)]);
    let ctx = derived_ctx(plain(&root), &[]);
    {
        let cat = ctx.catalog.lock();
        let nested = crate::util::fs::RepoPath::from(root.join("nested").as_path()).into_string();
        let main = crate::util::fs::RepoPath::from(root.as_path()).into_string();
        crate::librarian::catalog::worktree::upsert_active(&cat, &nested, &main, None, 0).unwrap();
    }

    let v = found(&ctx, json!({})).await;
    assert_eq!(rels(&v, &root), ["docs/a.md", "nested/b.md"], "{v}");
}

/// Review Focus 4 for `find`: a worktree session lists its own checkout (a file deleted there is
/// not listed, an edited one shows the worktree's title) with the main row's old id (E4a-R8), and
/// no overlay dedup runs (a worktree is its own checkout).
#[tokio::test]
async fn a_worktree_session_lists_its_own_checkout() {
    let (_tmp, main, wt, project) =
        linked_worktree(&[("docs/plan.md", PLAN), ("docs/gone.md", PLAN)]);
    let ctx = derived_ctx(
        project,
        &[
            old_row(&main, "docs/plan.md", "Main row"),
            old_row(&main, "docs/gone.md", "Gone row"),
        ],
    );
    std::fs::write(
        wt.join("docs/plan.md"),
        PLAN.replace("title: Plan A", "title: Worktree"),
    )
    .unwrap();
    std::fs::remove_file(wt.join("docs/gone.md")).unwrap();

    let v = found(&ctx, json!({})).await;
    assert_eq!(rels(&v, &wt), ["docs/plan.md"], "{v}");
    let plan = &v["items"][0];
    assert_eq!(plan["title"], "Worktree");
    assert_eq!(plan["uncommitted"], json!(true));
    assert_eq!(plan["id"], json!(id_at(&main, "docs/plan.md")));
    assert!(plan.get("overlay").is_none(), "{plan}");
}

#[tokio::test]
async fn semantic_and_wider_scopes_still_read_the_old_catalog() {
    let (_tmp, root) = opted_in(&[("docs/plan.md", PLAN)]);
    let rows = [old_row(&root, "docs/plan.md", "Old title")];
    let ctx = derived_ctx(plain(&root), &rows);

    let v = found(&ctx, json!({})).await;
    assert_eq!(v["items"][0]["title"], "Plan A", "{v}");
    assert_eq!(v["items"][0]["key"], "plan");
    let v = found(&ctx, json!({"scope": "repo"})).await;
    assert_eq!(rels(&v, &root), ["docs/plan.md"], "{v}");
    assert_eq!(v["items"][0]["title"], "Old title", "the old row: {v}");
    assert!(
        v["items"][0].get("key").is_none(),
        "an old-catalog item has no key: {v}"
    );

    // `semantic` over an empty vector store: the old catalog's path answers with nothing, where
    // the derived page would list the document.
    let cat = Catalog::open_in_memory().unwrap();
    artifact::upsert(&cat, &rows[0]).unwrap();
    let store_catalog = Arc::new(parking_lot::Mutex::new(Catalog::open_in_memory().unwrap()));
    let semantic = TestToolContextBuilder::new(cat)
        .with_root(Root {
            name: "r".into(),
            path: root.clone(),
        })
        .with_current_project(Arc::new(plain(&root)))
        .with_derived_reads()
        .with_embedding(Arc::new(
            crate::librarian::embedding::EmbeddingService::new(
                crate::librarian::embedding::test_support::CountingEmbedder::new(768),
            ),
        ))
        .with_artifact_store(Arc::new(
            crate::librarian::artifact_store::SqliteVecArtifactStore::new(store_catalog),
        ))
        .build();
    assert!(derived_checkout(&semantic).unwrap().is_some());
    let v = found(&semantic, json!({"semantic": "plan"})).await;
    assert_eq!(v["count"], 0, "not routed to the derived page: {v}");
}

#[tokio::test]
async fn augmented_true_keeps_documents_with_an_old_augmentation_row() {
    let (_tmp, root) = opted_in(&[("docs/a.md", PLAN), ("docs/b.md", PLAN)]);
    let ctx = derived_ctx(plain(&root), &[old_row(&root, "docs/a.md", "A")]);
    augment(&ctx, &id_at(&root, "docs/a.md"));

    let v = found(&ctx, json!({"augmented": true})).await;
    assert_eq!(rels(&v, &root), ["docs/a.md"], "{v}");
    assert_eq!(v["items"][0]["key"], "a");
    let v = found(&ctx, json!({"augmented": false})).await;
    assert_eq!(
        rels(&v, &root),
        ["docs/b.md"],
        "a document the old catalog lacks is not augmented: {v}"
    );
}

#[tokio::test]
async fn a_cold_call_summary_counts_the_derived_documents() {
    let spec = md("spec", "active", "S", "");
    let note = md("note", "active", "N", "");
    let archived = md("spec", "archived", "Old", "");
    let (_tmp, root) = opted_in(&[
        ("docs/s1.md", &spec),
        ("docs/s2.md", &spec),
        ("docs/n.md", &note),
        ("docs/old.md", &archived),
    ]);
    // The old catalog: an augmented row of a derived document, and an augmented row of a file
    // that is gone (no document of the checkout).
    let ctx = derived_ctx(
        plain(&root),
        &[
            old_row(&root, "docs/s1.md", "S"),
            old_row(&root, "docs/gone.md", "Gone"),
        ],
    );
    augment(&ctx, &id_at(&root, "docs/s1.md"));
    augment(&ctx, &id_at(&root, "docs/gone.md"));

    let v = found(&ctx, json!({})).await;
    assert_eq!(
        v["catalog"],
        json!({"total": 3, "by_kind": {"note": 1, "spec": 2}, "augmented": 1}),
        "{v}"
    );
}

#[tokio::test]
async fn more_in_scope_counts_the_derived_total() {
    let (_tmp, root) = opted_in(&[
        ("docs/a.md", PLAN),
        ("docs/b.md", PLAN),
        ("docs/c.md", PLAN),
    ]);
    let ctx = derived_ctx(plain(&root), &[old_row(&root, "docs/a.md", "A")]);

    let v = found(&ctx, json!({"limit": 2})).await;
    assert_eq!(v["count"], 2, "{v}");
    assert_eq!(v["hints"]["more_in_scope"], json!(1), "{v}");
    assert!(
        v["hints"].get("more_in_repo").is_none(),
        "more_in_repo stays the old catalog's (1 row in the repo, 1 in the project): {v}"
    );
}

/// The old SQL path and the derived page answer one fixture with the same documents where E4a-R19
/// intends parity, and each ruled divergence is pinned on its own. The old catalog holds the same
/// facts the index holds (one row per document, built from the index), so a difference is the
/// engines', not the data's.
#[tokio::test]
async fn filters_agree_with_the_sql_path_where_parity_is_intended() {
    let plan = md(
        "spec",
        "active",
        "Plan A",
        "tags: [x, y]\nowners: [ann]\ntopic: alpha\n",
    );
    let notes = md("note", "open", "Notes", "tags: [y]\n");
    let later = md("spec", "done", "plan later", "topic: beta\n");
    let nested = md("note", "open", "Nested", "");
    let (_tmp, root) = opted_in(&[
        ("docs/plan.md", &plan),
        ("docs/notes.md", &notes),
        ("docs/later.md", &later),
        ("notes/docs/plan.md", &nested),
    ]);
    // Uncommitted, so it has no history and no times in the index.
    std::fs::write(root.join("docs/new.md"), md("note", "open", "New", "")).unwrap();

    let documents = {
        let fresh = open_fresh(&root).unwrap();
        query::documents(&fresh.conn).unwrap()
    };
    let rows: Vec<ArtifactRow> = documents
        .iter()
        .map(|d| ArtifactRow {
            id: id_at(&root, &d.rel_path),
            abs_path: root.join(&d.rel_path),
            kind: d.kind.clone(),
            status: d.status.clone(),
            title: d.title.clone(),
            owners: d.owners.clone(),
            tags: d.tags.clone(),
            topic: d.topic.clone(),
            time_scope: d.time_scope.clone(),
            source: None,
            // The old catalog always holds a time.
            created_at: d.created_at_ms.unwrap_or(1),
            updated_at: d.updated_at_ms.unwrap_or(1),
            file_mtime: 0,
            file_sha256: String::new(),
            confidence: d.confidence,
        })
        .collect();
    assert_eq!(rows.len(), 5, "precondition: five documents");
    let derived = derived_ctx(plain(&root), &rows);
    let old = old_ctx(plain(&root), &rows, "r");
    let project = derived_checkout(&derived).unwrap().unwrap();

    let ids =
        |rels: &[&str]| -> BTreeSet<String> { rels.iter().map(|r| id_at(&root, r)).collect() };
    let all = ids(&[
        "docs/plan.md",
        "docs/notes.md",
        "docs/later.md",
        "notes/docs/plan.md",
        "docs/new.md",
    ]);
    let sql = |filter: Value| {
        let old = &old;
        async move {
            let v = crate::librarian::tools::find::call(
                old,
                json!({"filter": filter, "include_archived": true, "limit": 500}),
            )
            .await
            .unwrap_or_else(|e| panic!("sql {filter}: {e:#}"));
            v["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| i["id"].as_str().unwrap().to_string())
                .collect::<BTreeSet<String>>()
        }
    };
    let index = |filter: Value| {
        let derived = &derived;
        async move {
            let page = derived_page(
                derived,
                project,
                Some(&parse(filter.clone())),
                ArchivedCount::NotHidden,
                500,
                0,
            )
            .await
            .unwrap_or_else(|e| panic!("derived {filter}: {e:#}"));
            assert_eq!(page.counts.total, page.items.len(), "{filter}");
            assert_eq!(page.counts.hidden_archived, None, "{filter}");
            page.items
                .into_iter()
                .map(|i| i.row.id)
                .collect::<BTreeSet<String>>()
        }
    };

    // Parity.
    for (filter, want) in [
        (
            json!({"kind": {"eq": "spec"}}),
            ids(&["docs/plan.md", "docs/later.md"]),
        ),
        (
            json!({"status": {"in": ["open"]}}),
            ids(&["docs/notes.md", "notes/docs/plan.md", "docs/new.md"]),
        ),
        (
            json!({"tags": {"contains": "y"}}),
            ids(&["docs/plan.md", "docs/notes.md"]),
        ),
        (json!({"tags": {"in": ["x"]}}), ids(&["docs/plan.md"])),
        (
            json!({"tags": {"nin": ["x"]}}),
            ids(&[
                "docs/notes.md",
                "docs/later.md",
                "notes/docs/plan.md",
                "docs/new.md",
            ]),
        ),
        (
            json!({"owners": {"contains": "ann"}}),
            ids(&["docs/plan.md"]),
        ),
        (json!({"owners": {"in": ["ann"]}}), ids(&["docs/plan.md"])),
        (
            json!({"title": {"contains": "PLAN"}}),
            ids(&["docs/plan.md", "docs/later.md"]),
        ),
        (
            json!({"title": {"prefix": "plan"}}),
            ids(&["docs/plan.md", "docs/later.md"]),
        ),
        (json!({"topic": {"eq": "alpha"}}), ids(&["docs/plan.md"])),
        // `ne`/`nin` over an absent key: a document without a topic matches neither, on either
        // path (SQL compares NULL; `eval` refuses a missing field).
        (json!({"topic": {"ne": "alpha"}}), ids(&["docs/later.md"])),
        (
            json!({"topic": {"nin": ["alpha"]}}),
            ids(&["docs/later.md"]),
        ),
    ] {
        let (s, d) = (sql(filter.clone()).await, index(filter.clone()).await);
        assert_eq!(s, want, "sql {filter}");
        assert_eq!(d, want, "derived {filter}");
    }

    // Divergences (E4a-R19), each with both answers.
    // `rel_path` `eq` is exact and relative: SQL's suffix match also takes a nested twin.
    let f = json!({"rel_path": {"eq": "docs/plan.md"}});
    assert_eq!(
        sql(f.clone()).await,
        ids(&["docs/plan.md", "notes/docs/plan.md"])
    );
    assert_eq!(index(f).await, ids(&["docs/plan.md"]));
    // `rel_path` `prefix` is anchored at the repository root.
    let f = json!({"rel_path": {"prefix": "docs/"}});
    assert_eq!(sql(f.clone()).await, all);
    assert_eq!(
        index(f).await,
        ids(&[
            "docs/plan.md",
            "docs/notes.md",
            "docs/later.md",
            "docs/new.md"
        ])
    );
    // `rel_path` `contains` never sees the absolute path.
    let f = json!({"rel_path": {"contains": "checkout/"}});
    assert_eq!(sql(f.clone()).await, all);
    assert_eq!(index(f).await, BTreeSet::new());
    // `not` over an absent key is true.
    let f = json!({"not": {"topic": {"eq": "alpha"}}});
    assert_eq!(sql(f.clone()).await, ids(&["docs/later.md"]));
    assert_eq!(
        index(f).await,
        ids(&[
            "docs/notes.md",
            "docs/later.md",
            "notes/docs/plan.md",
            "docs/new.md"
        ])
    );
    // A null time never matches a range.
    let f = json!({"updated_at": {"gte": 0}});
    assert_eq!(sql(f.clone()).await, all);
    let mut dated = all.clone();
    dated.remove(&id_at(&root, "docs/new.md"));
    assert_eq!(index(f).await, dated);
    // A time the document has not got is an ABSENT key, not `null`: `ne` matches nothing there
    // (a `null` would be "not equal" and match).
    let f = json!({"updated_at": {"ne": 0}});
    assert_eq!(sql(f.clone()).await, all);
    assert_eq!(index(f).await, dated);
    // A mixed-type comparison matches nothing (SQLite orders every integer before every text).
    let f = json!({"updated_at": {"lt": "z"}});
    assert_eq!(sql(f.clone()).await, all);
    assert_eq!(index(f).await, BTreeSet::new());
}
