//! `doc(find)` over the checkout's derived index (E4a Task 6, E4b-2 Task 8): a structured `find`
//! at scope `project` or `repo` lists the checkout's committed files and working tree, with their
//! keys, filtered as E4a-R19 rules and ordered as E4a-R9 rules, and `more_in_repo` is counted from
//! the same index (E4b2-R11); the scopes `umbrella` and `all` read the opted-in members' indexes. A
//! semantic `find` needs a derived vector store: on an opted-in checkout with one it reads the
//! derived index (E5a-R6, `find_semantic_derived`), without one it is refused for the missing
//! backend.
//!
//! Every test that reads the index builds a temp project that is its own opted-in git repository
//! (`derived::testkit::opted_in`), so a derived read never touches the developer's checkout.

use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use super::{derived_page, ArchivedCount};
use crate::librarian::catalog::artifact;
use crate::librarian::catalog::augmentation::{self, AugmentationRow};
use crate::librarian::catalog::Catalog;
use crate::librarian::current_project::CurrentProject;
use crate::librarian::derived::query;
use crate::librarian::derived::reader::open_fresh;
use crate::librarian::derived::testkit::{git, linked_worktree, opted_in};
use crate::librarian::filter::{self, FilterNode};
use crate::librarian::preview::row::{ArtifactRow, TestArtifactRowBuilder};
use crate::librarian::tools::artifact::Artifact;
use crate::librarian::tools::testfixture::{derived_ctx, head_ms, id_at, plain};
use crate::librarian::tools::{derived_checkout, TestToolContextBuilder, Tool, ToolContext};
use crate::librarian::workspace::Root;
use crate::tools::RecoverableError;

/// A committed document with every frontmatter field the items show.
pub(crate) const PLAN: &str =
    "---\nkind: spec\nstatus: active\ntitle: Plan A\n---\n# Plan A\n\ncommitted line\n";

/// A document of `kind`, `status` and `title`, with `extra` frontmatter lines (each ending in a
/// newline).
pub(crate) fn md(kind: &str, status: &str, title: &str, extra: &str) -> String {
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

/// The path of item `i` relative to `root`: its `rel_path` (a derived item, E4c1-R4; relative to
/// its own checkout's git root), else its `abs_path` with `root/` stripped (an old-catalog item,
/// which shows no `rel_path`).
pub(crate) fn rel_of(i: &Value, root: &Path) -> String {
    if let Some(rel) = i["rel_path"].as_str() {
        return rel.to_owned();
    }
    let prefix = format!("{}/", root.display());
    i["abs_path"]
        .as_str()
        .and_then(|p| p.strip_prefix(&prefix))
        .unwrap_or_else(|| panic!("{i} has no rel_path and is not under {prefix}"))
        .to_string()
}

/// The items' paths relative to `root` ([`rel_of`]), in page order.
fn rels(v: &Value, root: &Path) -> Vec<String> {
    v["items"]
        .as_array()
        .unwrap_or_else(|| panic!("no items: {v}"))
        .iter()
        .map(|i| rel_of(i, root))
        .collect()
}

/// The one item at `rel` ([`rel_of`] against `root`). A derived item names no absolute path, so
/// on a page of several checkouts `rel` must be unique on the page; two items at `rel` panic.
fn item<'a>(v: &'a Value, root: &Path, rel: &str) -> &'a Value {
    let mut at = v["items"]
        .as_array()
        .unwrap_or_else(|| panic!("no items: {v}"))
        .iter()
        .filter(|i| rel_of(i, root) == rel);
    let found = at
        .next()
        .unwrap_or_else(|| panic!("{rel} is not listed: {v}"));
    assert!(at.next().is_none(), "{rel} is listed twice: {v}");
    found
}

/// An old-catalog row at `root/rel` with the id E3's rule gives it and a title only the old
/// catalog holds.
pub(crate) fn old_row(root: &Path, rel: &str, title: &str) -> ArtifactRow {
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

/// A context for `project` whose old catalog holds `rows`, with the git root as the catalog root
/// `name`.
pub(crate) fn old_ctx(project: CurrentProject, rows: &[ArtifactRow], name: &str) -> ToolContext {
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
pub(crate) fn commit_at(root: &Path, files: &[(&str, &str)], seconds: i64) {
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
        // E4c2-R3: the keyless document keeps its old id; a uniquely keyed one is named by its key.
        let id = (rel == "docs/Bad_Name.md").then(|| json!(id_at(&root, rel)));
        assert_eq!(
            i.get("id"),
            id.as_ref(),
            "the old id where the key cannot name it: {i}"
        );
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
    assert_eq!(
        item(&v, &root, "docs/Bad_Name.md").get("key"),
        Some(&Value::Null),
        "a document without a key shows `key: null` (E4c1-R4): {v}"
    );
    assert!(
        v["hints"].get("unindexed_files").is_none(),
        "the working-tree layer covers the tree: no unindexed-file hint (E4a-R9): {v}"
    );
}

/// E4c1-R4: every derived item shows `key` and the git-root-relative `rel_path`, whichever
/// directory of the checkout the session is in.
// mutation: `put` skips `rel_path`; `rel_path` is relative to the session's project directory.
#[tokio::test]
async fn find_derived_items_always_carry_key_and_rel_path() {
    let (_tmp, root) = opted_in(&[("docs/plan.md", PLAN), ("docs/deep/nested.md", PLAN)]);
    std::fs::write(root.join("docs/fresh.md"), PLAN).unwrap();

    for (project, scope) in [
        (plain(&root), "project"),
        (subdirectory(&root, "docs/deep"), "repo"),
    ] {
        let ctx = derived_ctx(project, &[]);
        let v = found(&ctx, json!({"scope": scope})).await;
        let listed = rels(&v, &root);
        assert!(listed.contains(&"docs/deep/nested.md".to_owned()), "{v}");
        for i in v["items"].as_array().unwrap() {
            // Relative to the git root, whatever the session's directory: the file is there.
            let rel = i["rel_path"].as_str().unwrap_or_else(|| panic!("{i}"));
            assert!(
                root.join(rel).is_file(),
                "{rel} is not under the git root: {i}"
            );
            assert!(i.as_object().unwrap().contains_key("key"), "{i}");
        }
        let nested = item(&v, &root, "docs/deep/nested.md");
        assert_eq!(
            (&nested["key"], &nested["rel_path"]),
            (&json!("nested"), &json!("docs/deep/nested.md")),
            "{v}"
        );
        let fresh = item(&v, &root, "docs/fresh.md");
        assert_eq!(
            fresh["rel_path"], "docs/fresh.md",
            "an uncommitted one too: {v}"
        );
    }
}

/// E4c1-R4, Review Focus 1: a file name that gives no key shows `key: null`, not an absent key.
// mutation: omit a `None` key.
#[tokio::test]
async fn find_derived_item_of_a_document_without_a_key_has_a_null_key() {
    let (_tmp, root) = opted_in(&[("docs/plan.md", PLAN), ("docs/Bad_Name.md", "# Bad name\n")]);
    let ctx = derived_ctx(plain(&root), &[]);

    let v = found(&ctx, json!({})).await;
    let bad = item(&v, &root, "docs/Bad_Name.md");
    assert_eq!(bad.get("key"), Some(&Value::Null), "{v}");
    assert_eq!(bad["rel_path"], "docs/Bad_Name.md", "{v}");
    assert_eq!(item(&v, &root, "docs/plan.md")["key"], "plan", "{v}");
}

/// E4c1-R4: at scope `umbrella` (and `all`), an item's `rel_path` is relative to the item's own
/// checkout (its `repo`), not to the session's root or to the umbrella.
// mutation: `rel_path` at umbrella scope is relative to the session's root.
#[tokio::test]
async fn find_derived_rel_path_at_scope_umbrella_is_relative_to_the_items_repo() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let alpha = member(&base, "alpha", "alpha", &[]);
    // Its directory is not its repo name.
    let beta = member(&base, "beta-dir", "beta", &[]);
    commit_at(&alpha, &[("docs/z.md", PLAN)], LATE);
    commit_at(&beta, &[("deep/er/a.md", PLAN)], LATE);
    let ctx = umbrella_ctx(in_umbrella(&alpha), &[&alpha, &beta], &[]);

    for scope in ["umbrella", "all"] {
        let v = found(&ctx, json!({"scope": scope})).await;
        let a = item(&v, &beta, "deep/er/a.md");
        assert_eq!(
            (&a["repo"], &a["rel_path"], &a["key"]),
            (&json!("beta"), &json!("deep/er/a.md"), &json!("a")),
            "{scope}: {v}"
        );
        let z = item(&v, &alpha, "docs/z.md");
        assert_eq!(
            (&z["repo"], &z["rel_path"]),
            (&json!("alpha"), &json!("docs/z.md")),
            "{scope}: {v}"
        );
    }
}

/// The key set of the JSON object `v`.
fn key_set(v: &Value) -> BTreeSet<&str> {
    v.as_object()
        .unwrap_or_else(|| panic!("not an object: {v}"))
        .keys()
        .map(String::as_str)
        .collect()
}

/// E4c2-R3: a derived item carries `id` exactly when its key cannot address the document: (a) the
/// key is `null` (an invalid name, or a hex-shaped one `key_of` refuses), (b) another document of
/// the checkout holds the key, counted over the whole checkout and not over the scope. No derived
/// item carries `abs_path`.
// mutation: `put` keeps `abs_path`; `shared` ignores `holders`; count the holders over the scope.
#[tokio::test]
async fn find_derived_items_drop_id_only_where_the_key_addresses_the_document() {
    let (_tmp, root) = opted_in(&[
        ("docs/plan.md", PLAN),
        ("docs/agents/cursor.md", PLAN),
        ("docs/manual/src/agents/cursor.md", PLAN),
        ("docs/PROGRESSIVE_DISCOVERABILITY.md", PLAN),
        ("docs/DEADBEEFCAFE1234.md", PLAN),
    ]);
    let ctx = derived_ctx(plain(&root), &[]);

    let v = found(&ctx, json!({})).await;
    assert_eq!(v["count"], 5, "{v}");
    for i in v["items"].as_array().unwrap() {
        assert!(
            i.get("abs_path").is_none(),
            "no abs_path on the derived path: {i}"
        );
    }
    let plan = item(&v, &root, "docs/plan.md");
    assert_eq!(
        key_set(plan),
        BTreeSet::from(["key", "kind", "rel_path", "status", "title", "updated_at"]),
        "a key one document holds names it: no id: {plan}"
    );
    assert_eq!(plan["key"], "plan", "{plan}");
    for rel in ["docs/agents/cursor.md", "docs/manual/src/agents/cursor.md"] {
        let i = item(&v, &root, rel);
        assert_eq!(
            (&i["key"], &i["id"]),
            (&json!("cursor"), &json!(id_at(&root, rel))),
            "a key two documents hold keeps the id: {i}"
        );
    }
    for rel in [
        "docs/PROGRESSIVE_DISCOVERABILITY.md",
        "docs/DEADBEEFCAFE1234.md",
    ] {
        let i = item(&v, &root, rel);
        assert_eq!(
            (i.get("key"), &i["id"]),
            (Some(&Value::Null), &json!(id_at(&root, rel))),
            "a null key keeps the id: {i}"
        );
    }

    // The other holder is outside the project: the key is still shared in the checkout.
    let ctx = derived_ctx(subdirectory(&root, "docs/manual"), &[]);
    let v = found(&ctx, json!({})).await;
    assert_eq!(rels(&v, &root), ["docs/manual/src/agents/cursor.md"], "{v}");
    assert_eq!(
        v["items"][0]["id"],
        json!(id_at(&root, "docs/manual/src/agents/cursor.md")),
        "holders are counted over the checkout, not the scope: {v}"
    );
}

/// E4c2-R3 (c), Review Focus 2: at scope `umbrella` (and `all`) an item of another repository keeps
/// `id`, though its key is unique there: a key qualified by another repository addresses nothing.
// mutation: decide `foreign` by `repo.is_some()` the other way round; never mark an item foreign.
#[tokio::test]
async fn find_derived_at_scope_umbrella_keeps_id_on_items_of_another_repository() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let alpha = member(&base, "alpha", "alpha", &[("docs/a.md", PLAN)]);
    let beta = member(
        &base,
        "beta-dir",
        "beta",
        &[("docs/b.md", PLAN), ("notes/a.md", PLAN)],
    );
    let ctx = umbrella_ctx(in_umbrella(&alpha), &[&alpha, &beta], &[]);

    for scope in ["umbrella", "all"] {
        let v = found(&ctx, json!({"scope": scope})).await;
        for rel in ["docs/b.md", "notes/a.md"] {
            let i = item(&v, &beta, rel);
            assert_eq!(
                (&i["repo"], &i["id"]),
                (&json!("beta"), &json!(id_at(&beta, rel))),
                "{scope}: an item of another repository keeps its id: {v}"
            );
            assert!(i.get("abs_path").is_none(), "{scope}: {i}");
        }
    }
}

/// E4c2-R3, Review Focus 2: at scope `umbrella` an item of the session's OWN repository drops `id`
/// though it carries `repo`: foreignness is the comparison of checkout roots, not `repo`. A key
/// another repository also holds is still unique in this checkout; a key two documents of this
/// checkout hold keeps the id.
// mutation: decide `foreign` by `repo.is_some()`; count holders across all members.
#[tokio::test]
async fn find_derived_at_scope_umbrella_drops_id_on_items_of_the_sessions_own_repository() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let alpha = member(
        &base,
        "alpha",
        "alpha",
        &[
            ("docs/a.md", PLAN),
            ("docs/x/dup.md", PLAN),
            ("docs/y/dup.md", PLAN),
        ],
    );
    let beta = member(&base, "beta-dir", "beta", &[("notes/a.md", PLAN)]);
    let ctx = umbrella_ctx(in_umbrella(&alpha), &[&alpha, &beta], &[]);

    for scope in ["umbrella", "all"] {
        let v = found(&ctx, json!({"scope": scope})).await;
        let a = item(&v, &alpha, "docs/a.md");
        assert_eq!(
            key_set(a),
            BTreeSet::from([
                "key",
                "kind",
                "rel_path",
                "repo",
                "status",
                "title",
                "updated_at"
            ]),
            "{scope}: the session's own repository, `repo` set and no id: {a}"
        );
        assert_eq!(
            (&a["repo"], &a["key"]),
            (&json!("alpha"), &json!("a")),
            "{a}"
        );
        for rel in ["docs/x/dup.md", "docs/y/dup.md"] {
            assert_eq!(
                item(&v, &alpha, rel)["id"],
                json!(id_at(&alpha, rel)),
                "{scope}: shared in this checkout: {v}"
            );
        }
    }
}

/// E4c2-R3, M13: a linked-worktree session at scope `umbrella` reads its own checkout for its main
/// checkout's member, and that checkout's root is the session's: its items drop `id`; another
/// member's items keep it.
// mutation: compare the member's root with the session's main root; decide `foreign` by `repo`.
#[tokio::test]
async fn find_derived_in_a_linked_worktree_session_at_umbrella_scope_follows_the_root_comparison() {
    let (tmp, main, wt, project) = linked_worktree(&[
        (".codescout/repo.toml", "name = \"alpha\"\n"),
        ("docs/a.md", PLAN),
    ]);
    let base = base_of(&tmp);
    let beta = member(&base, "beta", "beta", &[("docs/b.md", PLAN)]);
    std::fs::write(wt.join("docs/w.md"), PLAN).unwrap();
    let project = CurrentProject {
        umbrella: Some("u".into()),
        ..project
    };
    let ctx = umbrella_ctx(project, &[&main, &beta], &[]);

    let v = found(&ctx, json!({"scope": "umbrella"})).await;
    for rel in ["docs/a.md", "docs/w.md"] {
        let i = item(&v, &wt, rel);
        assert_eq!(i["repo"], "alpha", "{v}");
        assert!(
            i.get("id").is_none() && i.get("abs_path").is_none(),
            "the session's own checkout: no id: {i}"
        );
    }
    assert_eq!(
        item(&v, &beta, "docs/b.md")["id"],
        json!(id_at(&beta, "docs/b.md")),
        "{v}"
    );
}

/// E4c2-R1: the claim hint of a derived `find` lists each unclaimed bug by the reference a
/// follow-up call takes: its `id` when the item keeps one, else its `key`.
// mutation: read `i["id"]` only (the keyed bug drops out of `unclaimed`).
#[tokio::test]
async fn find_derived_claim_hint_names_references() {
    let open = md("bug", "open", "B", "");
    let (_tmp, root) = opted_in(&[
        ("docs/one-bug.md", &open),
        ("docs/Two_Bug.md", &open),
        ("docs/held.md", &md("bug", "taken", "H", "")),
    ]);
    let ctx = derived_ctx(plain(&root), &[]);

    let v = found(&ctx, json!({"kind": "bug"})).await;
    let mut unclaimed: Vec<String> = v["hints"]["claimable"]["unclaimed"]
        .as_array()
        .unwrap_or_else(|| panic!("a claim hint: {v}"))
        .iter()
        .map(|r| r.as_str().unwrap().to_owned())
        .collect();
    unclaimed.sort();
    let mut want = vec!["one-bug".to_owned(), id_at(&root, "docs/Two_Bug.md")];
    want.sort();
    assert_eq!(unclaimed, want, "{v}");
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
    // E4c2-R3: a key one document holds names it, so the item drops the id create returned and
    // names the same document by the `rel_path` create returned.
    assert_eq!(
        fresh["rel_path"], made["rel_path"],
        "the document create wrote: {fresh}"
    );
    assert!(fresh.get("id").is_none(), "{fresh}");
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

    // An empty page with a `rel_path` filter scans no disk and so never names `reindex`.
    let empty = json!({"and": [{"rel_path": {"contains": "plans/"}}, {"kind": {"eq": "nothing"}}]});
    let named = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_root(Root {
            name: "checkout".into(),
            path: root.clone(),
        })
        .with_current_project(Arc::new(plain(&root)))
        .build();
    let v = found(&named, json!({"filter": empty})).await;
    assert_eq!(v["count"], 0, "{v}");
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
        "`more_in_repo` is counted from the same index (E4b2-R11), where a project that is its \
         git root has nothing more in its repo; `hidden_archived` is computed from the derived \
         set, where no matching document is archived: {v}"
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
/// not listed, an edited one shows the worktree's title) with the main row's old id (E4a-R8) where
/// an item shows one (a keyless document, E4c2-R3), and no overlay dedup runs (a worktree is its
/// own checkout).
#[tokio::test]
async fn a_worktree_session_lists_its_own_checkout() {
    let (_tmp, main, wt, project) = linked_worktree(&[
        ("docs/plan.md", PLAN),
        ("docs/gone.md", PLAN),
        ("docs/Keyless_Doc.md", PLAN),
    ]);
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
    assert_eq!(
        rels(&v, &wt),
        ["docs/plan.md", "docs/Keyless_Doc.md"],
        "{v}"
    );
    let plan = &v["items"][0];
    assert_eq!(plan["title"], "Worktree");
    assert_eq!(plan["uncommitted"], json!(true));
    // E4c2-R3: the key `plan` is unique in the worktree's index, so the item names the document
    // by it and drops the main row's old id (which `get` still resolves).
    assert!(plan.get("id").is_none(), "{plan}");
    assert_eq!(plan["key"], "plan", "{plan}");
    assert!(plan.get("overlay").is_none(), "{plan}");
    let keyless = &v["items"][1];
    assert_eq!(
        keyless["id"],
        json!(id_at(&main, "docs/Keyless_Doc.md")),
        "the main checkout's old id: {keyless}"
    );
}

/// A structured `find` reads the checkout's index at scope `project` and at scope `repo` (E4b2-R9,
/// E4b2-R11).
#[tokio::test]
async fn a_structured_find_reads_the_index_and_scope_repo_reads_the_whole_checkout() {
    let (_tmp, root) = opted_in(&[("docs/plan.md", PLAN)]);
    let rows = [old_row(&root, "docs/plan.md", "Old title")];
    let ctx = derived_ctx(plain(&root), &rows);

    let v = found(&ctx, json!({})).await;
    assert_eq!(v["items"][0]["title"], "Plan A", "{v}");
    assert_eq!(v["items"][0]["key"], "plan");
    let v = found(&ctx, json!({"scope": "repo"})).await;
    assert_eq!(rels(&v, &root), ["docs/plan.md"], "{v}");
    assert_eq!(
        v["items"][0]["title"], "Plan A",
        "the derived document: {v}"
    );
    assert_eq!(
        v["items"][0]["key"], "plan",
        "a derived item has its key: {v}"
    );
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
        "more_in_repo is counted from the same index (E4b2-R11), and a project that is its git \
         root has nothing more in its repo: {v}"
    );
}

/// A project that is the subdirectory `dir` of the plain checkout at `root`.
pub(crate) fn subdirectory(root: &Path, dir: &str) -> CurrentProject {
    CurrentProject {
        abs_path: root.join(dir),
        git_root: root.to_path_buf(),
        main_root: None,
        umbrella: None,
    }
}

/// E4b2-R9: `repo` is the current checkout without the subdirectory prefix. A subdirectory
/// project's `scope=repo` lists every document of the checkout from its derived index, committed
/// and uncommitted, in E4a-R9's order, with the derived titles and keys and the old ids.
// mutation: pass the project's prefix at scope `repo`; read the old catalog at scope `repo`.
#[tokio::test]
async fn find_scope_repo_lists_the_whole_checkout_not_just_the_project_subdirectory() {
    let doc = md("spec", "active", "D", "");
    let (_tmp, root) = opted_in(&[
        ("sub/docs/a.md", &doc),
        ("sub-x/b.md", &doc),
        ("top.md", &doc),
    ]);
    // The old catalog holds one row, with a title only it has.
    let ctx = derived_ctx(
        subdirectory(&root, "sub"),
        &[old_row(&root, "top.md", "Old title")],
    );
    std::fs::write(root.join("new.md"), md("note", "open", "New", "")).unwrap();

    let v = found(&ctx, json!({"scope": "repo"})).await;
    assert_eq!(
        rels(&v, &root),
        ["new.md", "sub-x/b.md", "sub/docs/a.md", "top.md"],
        "{v}"
    );
    assert_eq!(v["count"], 4, "{v}");
    assert_eq!(item(&v, &root, "new.md")["uncommitted"], json!(true));
    let top = item(&v, &root, "top.md");
    assert_eq!(
        (&top["key"], &top["title"], top.get("id")),
        (&json!("top"), &json!("D"), None),
        "the derived document, named by its unique key (E4c2-R3): {v}"
    );
    assert!(
        v["hints"].get("unindexed_files").is_none(),
        "the working-tree layer covers the tree: {v}"
    );

    // `rel_path` is relative to the git root, and a document outside the project matches.
    let v = found(
        &ctx,
        json!({"scope": "repo", "filter": {"rel_path": {"prefix": "sub-x/"}}}),
    )
    .await;
    assert_eq!(rels(&v, &root), ["sub-x/b.md"], "{v}");

    // A page of the whole checkout, and no wider rung inside it.
    let v = found(&ctx, json!({"scope": "repo", "limit": 1, "offset": 1})).await;
    assert_eq!(rels(&v, &root), ["sub-x/b.md"], "{v}");
    assert_eq!(v["hints"]["more_in_scope"], json!(2), "{v}");
    assert!(v["hints"].get("more_in_repo").is_none(), "{v}");
}

/// E4b2-R11: once a checkout reads derived at project scope, `more_in_repo` is counted from the
/// same index, so following `expand` delivers the count, whatever the filter (a `key` filter too,
/// which the old catalog cannot count) and whatever the page.
// mutation: count `more_in_repo` from the old catalog; count it with the project's prefix; count
// it against the page instead of the match set.
#[tokio::test]
async fn find_more_in_repo_at_project_scope_is_the_count_scope_repo_delivers() {
    let spec = md("spec", "active", "S", "");
    let note = md("note", "active", "N", "");
    let archived = md("spec", "archived", "Old", "");
    let (_tmp, root) = opted_in(&[
        ("sub/a.md", &spec),
        ("sub/b.md", &note),
        ("other/c.md", &spec),
        ("other/d.md", &note),
        ("other/old.md", &archived),
        ("top.md", &spec),
    ]);
    // The old catalog disagrees with the index: one row in the project, two outside it that the
    // checkout does not hold.
    let ctx = derived_ctx(
        subdirectory(&root, "sub"),
        &[
            old_row(&root, "sub/a.md", "A"),
            old_row(&root, "gone/x.md", "X"),
            old_row(&root, "gone/y.md", "Y"),
        ],
    );

    for (args, in_project, more) in [
        (json!({}), 2, Some(3)),
        (json!({"kind": "spec"}), 1, Some(2)),
        (
            json!({"filter": {"key": {"in": ["a", "c", "old"]}}}),
            1,
            Some(1),
        ),
        (json!({"include_archived": true}), 2, Some(4)),
        (json!({"filter": {"key": {"eq": "a"}}}), 1, None),
    ] {
        let p = found(&ctx, args.clone()).await;
        assert_eq!(p["count"], in_project, "{args}: {p}");
        assert_eq!(
            p["hints"].get("more_in_repo"),
            more.map(|n| json!(n)).as_ref(),
            "{args}: {p}"
        );
        let mut wide = args.clone();
        wide["scope"] = json!("repo");
        let r = found(&ctx, wide).await;
        assert_eq!(
            r["count"].as_u64().unwrap(),
            in_project + more.unwrap_or(0),
            "{args}: following the hint delivers its count: {p} then {r}"
        );
        assert_eq!(
            p["hints"]["expand"]
                .as_array()
                .is_some_and(|e| e.contains(&json!("scope=\"repo\""))),
            more.is_some(),
            "{args}: `expand` names `repo` exactly when there is more there: {p}"
        );
    }

    let v = found(&ctx, json!({"limit": 1})).await;
    assert_eq!(v["count"], 1, "{v}");
    assert_eq!(
        (&v["hints"]["more_in_scope"], &v["hints"]["more_in_repo"]),
        (&json!(1), &json!(3)),
        "`more_in_repo` is measured from the project's match set, not its page: {v}"
    );
    assert!(
        v["hints"].get("hidden_archived").is_none(),
        "the archived other/old.md is outside the project, so the project hides none: {v}"
    );
    let v = found(&ctx, json!({"scope": "repo"})).await;
    assert_eq!(
        v["hints"]["hidden_archived"],
        json!(1),
        "the checkout hides other/old.md: {v}"
    );
}

/// E4b2-R11: the derived path counts no main twins. A linked worktree's index holds its own
/// documents only, so `scope=repo` there lists the worktree's checkout once (a file deleted in the
/// worktree is gone, one added there is listed), its items named by their keys (E4c2-R3), and
/// `more_in_repo` at project scope is that count less the project's (bug `3da0c4251d56a2b9` does
/// not arise).
// mutation: count the main checkout's documents too; dedup or read the old catalog in a worktree.
#[tokio::test]
async fn find_scope_repo_in_a_linked_worktree_counts_no_main_twins() {
    let (_tmp, main, wt, project) = linked_worktree(&[
        ("sub/a.md", PLAN),
        ("other/b.md", PLAN),
        ("other/c.md", PLAN),
    ]);
    let project = CurrentProject {
        abs_path: wt.join("sub"),
        ..project
    };
    let ctx = derived_ctx(
        project,
        &[
            old_row(&main, "sub/a.md", "Main a"),
            old_row(&main, "other/b.md", "Main b"),
            old_row(&main, "other/c.md", "Main c"),
        ],
    );
    std::fs::remove_file(wt.join("other/c.md")).unwrap();
    std::fs::write(wt.join("other/d.md"), PLAN).unwrap();

    let v = found(&ctx, json!({})).await;
    assert_eq!(rels(&v, &wt), ["sub/a.md"], "{v}");
    assert_eq!(
        v["hints"]["more_in_repo"],
        json!(2),
        "the worktree's own other/b.md and other/d.md, and no main twin: {v}"
    );

    let v = found(&ctx, json!({"scope": "repo"})).await;
    assert_eq!(
        rels(&v, &wt),
        ["other/d.md", "other/b.md", "sub/a.md"],
        "{v}"
    );
    assert_eq!(v["count"], 3, "{v}");
    for rel in ["other/d.md", "other/b.md", "sub/a.md"] {
        let i = item(&v, &wt, rel);
        // E4c2-R3: each key is unique in the worktree's index, so no old id is shown.
        assert!(i.get("id").is_none(), "named by its key: {i}");
        assert!(i.get("overlay").is_none(), "{i}");
    }
    assert!(v["hints"].get("more_in_scope").is_none(), "{v}");
}

/// A checkout that is a bare repository has no working tree, so no derived index: at scope `repo`,
/// as at scope `project` (E4a), the call is refused as a non-checkout by `open_fresh`, with a text
/// that names no absolute path, never answered from the old catalog.
// mutation: fall back to the old catalog for a bare repository at scope `repo`; drop the checkout
// root check of `open_fresh`.
#[tokio::test]
async fn find_scope_repo_on_a_checkout_that_is_a_bare_repository_is_refused_as_a_non_checkout() {
    let (tmp, main) = opted_in(&[("docs/plan.md", PLAN)]);
    let base = std::fs::canonicalize(tmp.path()).unwrap();
    let bare = base.join("bare.git");
    git(
        &base,
        &[
            "clone",
            "--quiet",
            "--bare",
            &format!("file://{}", main.display()),
            bare.to_str().unwrap(),
        ],
    );
    assert!(
        git2::Repository::open(&bare).unwrap().is_bare(),
        "precondition: a bare repository"
    );
    let ctx = derived_ctx(plain(&bare), &[old_row(&bare, "docs/plan.md", "Old")]);

    for scope in ["repo", "project"] {
        let e = find(&ctx, json!({"scope": scope})).await.unwrap_err();
        assert!(
            e.downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>()
                .is_some(),
            "{scope}: a recoverable refusal: {e:#}"
        );
        let text = format!("{e:#}");
        assert!(
            text.contains("not the root of a git working tree"),
            "{scope}: refused as a non-checkout: {text}"
        );
        assert!(
            !text.contains(&*base.to_string_lossy()),
            "{scope}: the refusal names no absolute path: {text}"
        );
    }
}

/// The SQL engine over the old catalog (`catalog::find::find`) and the derived page answer one
/// fixture with the same documents where E4a-R19 intends parity, and each ruled divergence is
/// pinned on its own. The old catalog holds the same facts the index holds (one row per document,
/// built from the index), so a difference is the engines', not the data's.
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
            crate::librarian::catalog::find::find(
                &old.catalog.lock(),
                &crate::librarian::catalog::find::FindOpts {
                    filter: Some(parse(filter.clone())),
                    limit: 500,
                    offset: 0,
                },
                0,
            )
            .unwrap_or_else(|e| panic!("sql {filter}: {e:#}"))
            .into_iter()
            .map(|row| row.id)
            .collect::<BTreeSet<String>>()
        }
    };
    let index = |filter: Value| {
        let derived = &derived;
        async move {
            let page = derived_page(
                derived,
                project,
                crate::librarian::tools::scope::Scope::Project,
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

// ---------------------------------------------------------------------------------------------
// E4b-2 Task 9: scope `umbrella` (and `all`, its alias) reads the derived indexes of the
// umbrella's member checkouts, merged into one page under the fan-out deadline (E4b2-R9 to R11).
// ---------------------------------------------------------------------------------------------

/// A commit time later than any clock time a fixture commit gets (2030-03-17), so a document
/// committed at it, or a few seconds before it, is ordered by the test's times alone.
pub(crate) const LATE: i64 = 1_900_000_000;

/// The temp dir's canonical path, the parent of a test's member checkouts.
pub(crate) fn base_of(tmp: &tempfile::TempDir) -> std::path::PathBuf {
    std::fs::canonicalize(tmp.path()).unwrap()
}

/// A member checkout at `base/dir` that has opted in to the derived read, its committed
/// `.codescout/repo.toml` naming it `name`, with `files` committed too.
pub(crate) fn member(
    base: &Path,
    dir: &str,
    name: &str,
    files: &[(&str, &str)],
) -> std::path::PathBuf {
    let ignore = format!("{}\n", crate::librarian::derived::guard::IGNORE_LINE);
    let toml = format!("name = \"{name}\"\n");
    let mut all = vec![
        (".gitignore", ignore.as_str()),
        (".codescout/repo.toml", toml.as_str()),
    ];
    all.extend_from_slice(files);
    let root = base.join(dir);
    crate::librarian::derived::testkit::committed_checkout(&root, &all);
    root
}

/// A member checkout at `base/dir` named `name` that has NOT opted in: its committed
/// `.gitignore` lacks the catalog's ignore line.
pub(crate) fn member_not_opted_in(base: &Path, dir: &str, name: &str) -> std::path::PathBuf {
    let toml = format!("name = \"{name}\"\n");
    let root = base.join(dir);
    crate::librarian::derived::testkit::committed_checkout(
        &root,
        &[
            (".gitignore", "target/\n"),
            (".codescout/repo.toml", toml.as_str()),
            ("docs/plan.md", PLAN),
        ],
    );
    root
}

/// The session's project at the root of `root`, a member of the umbrella `u`.
pub(crate) fn in_umbrella(root: &Path) -> CurrentProject {
    CurrentProject {
        umbrella: Some("u".into()),
        ..plain(root)
    }
}

/// A context for `project` whose workspace declares the umbrella `u` of `members` (each also a
/// catalog root), its old catalog holding `rows`.
pub(crate) fn umbrella_ctx(
    project: CurrentProject,
    members: &[&Path],
    rows: &[ArtifactRow],
) -> ToolContext {
    umbrella_ctx_with(project, members, rows, None)
}

/// [`umbrella_ctx`] with the project's `tool_timeout_secs` set (`None`: the default).
pub(crate) fn umbrella_ctx_with(
    project: CurrentProject,
    members: &[&Path],
    rows: &[ArtifactRow],
    tool_timeout_secs: Option<u64>,
) -> ToolContext {
    let cat = Catalog::open_in_memory().unwrap();
    for row in rows {
        artifact::upsert(&cat, row).unwrap();
    }
    let mut builder = TestToolContextBuilder::new(cat)
        .with_umbrellas(vec![crate::librarian::workspace::Umbrella {
            name: "u".into(),
            members: members.iter().map(|m| m.to_path_buf()).collect(),
        }])
        .with_current_project(Arc::new(project));
    for (n, m) in members.iter().enumerate() {
        builder = builder.with_root(Root {
            name: format!("m{n}"),
            path: m.to_path_buf(),
        });
    }
    if let Some(secs) = tool_timeout_secs {
        builder = builder.with_tool_timeout_secs(secs);
    }
    builder.build()
}

/// Each derived item's `repo` (`-` when it has none) and its `rel_path` (relative to its own
/// checkout, E4c1-R4), in page order.
fn repo_paths(v: &Value) -> Vec<(String, String)> {
    v["items"]
        .as_array()
        .unwrap_or_else(|| panic!("no items: {v}"))
        .iter()
        .map(|i| {
            (
                i["repo"].as_str().unwrap_or("-").to_string(),
                i["rel_path"]
                    .as_str()
                    .unwrap_or_else(|| panic!("a derived item has a rel_path: {i}"))
                    .to_string(),
            )
        })
        .collect()
}

/// `(repo, rel)` as [`repo_paths`] lists it: a derived item names its checkout by `repo` and
/// shows no absolute path.
fn at(repo: &str, rel: &str) -> (String, String) {
    (repo.to_string(), rel.to_string())
}

/// E4b2-R9, R11: an umbrella of two opted-in checkouts lists the documents of both from their
/// derived indexes (the old catalog is empty), in E4a-R9's total order with the member's repo name
/// before `rel_path` as the last key, each item carrying `repo` and its checkout's old id.
///
/// The fixture tells the two readings of R11 apart: `alpha`'s `docs/z.md` and `beta`'s `docs/a.md`
/// share a commit time, so the repo name before `rel_path` lists `alpha/docs/z.md` first, where
/// `rel_path` before the repo name (or no repo key at all) would list `beta/docs/a.md` first.
// mutation: drop the repo-name tie-break; order the repo name after `rel_path`; reverse the merged
// order; read the old catalog at scope umbrella.
#[tokio::test]
async fn find_scope_umbrella_merges_checkouts_in_the_total_order_with_repo_on_each_item() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let alpha = member(&base, "alpha", "alpha", &[]);
    // Its directory is not its repo name: items and the order use the name.
    let beta = member(&base, "beta-dir", "beta", &[]);
    commit_at(&alpha, &[("docs/b.md", PLAN), ("docs/z.md", PLAN)], LATE);
    commit_at(&alpha, &[("docs/old.md", PLAN)], LATE - 100);
    commit_at(&beta, &[("docs/a.md", PLAN)], LATE);
    std::fs::write(beta.join("docs/u.md"), PLAN).unwrap();
    let ctx = umbrella_ctx(in_umbrella(&alpha), &[&alpha, &beta], &[]);

    let v = found(&ctx, json!({"scope": "umbrella"})).await;
    assert_eq!(
        repo_paths(&v),
        [
            at("beta", "docs/u.md"),
            at("alpha", "docs/b.md"),
            at("alpha", "docs/z.md"),
            at("beta", "docs/a.md"),
            at("alpha", "docs/old.md"),
        ],
        "{v}"
    );
    assert_eq!(v["count"], 5, "{v}");
    assert_eq!(v["scope"]["applied"], "umbrella", "{v}");
    assert_eq!(item(&v, &beta, "docs/u.md")["uncommitted"], true, "{v}");
    assert_eq!(
        item(&v, &beta, "docs/a.md")["id"],
        json!(id_at(&beta, "docs/a.md")),
        "a member's item carries its own checkout's old id: {v}"
    );
    assert!(
        item(&v, &alpha, "docs/z.md").get("id").is_none(),
        "the session's own checkout names it by its unique key (E4c2-R3): {v}"
    );
    assert_eq!(item(&v, &alpha, "docs/z.md")["key"], "z", "{v}");
    assert_eq!(
        item(&v, &alpha, "docs/z.md")["updated_at"],
        json!(LATE * 1000),
        "{v}"
    );
    for absent in [
        "partial",
        "scope_store",
        "not_opted_in",
        "checkouts_pending",
        "checkouts_failed",
        "more_in_umbrella",
        "more_in_workspace",
        "more_in_repo",
        "more_in_scope",
    ] {
        assert!(
            v.get(absent).is_none() && v["hints"].get(absent).is_none(),
            "every member answered: no `{absent}`: {v}"
        );
    }
}

/// E7e-1 R1, R5: a member that has not opted in is skipped, not read from the old catalog: the page
/// holds the documents of the opted-in members only, `hints.not_opted_in` names the member, the
/// response is not `partial`, and the old catalog's row of the skipped member is not listed.
// mutation: send the whole call to the old catalog when a member has not opted in; list the
// member's documents; drop `not_opted_in`; mark the page `partial`.
#[tokio::test]
async fn an_umbrella_find_skips_a_member_that_has_not_opted_in_and_names_it() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let alpha = member(&base, "alpha", "alpha", &[("docs/plan.md", PLAN)]);
    let beta = member(&base, "beta-dir", "beta", &[("docs/b.md", PLAN)]);
    let gamma = member_not_opted_in(&base, "gamma-dir", "gamma");
    let ctx = umbrella_ctx(
        in_umbrella(&alpha),
        &[&alpha, &beta, &gamma],
        &[old_row(&gamma, "docs/old-only.md", "Old only")],
    );

    for scope in ["umbrella", "all"] {
        let v = found(&ctx, json!({"scope": scope})).await;
        assert_eq!(
            repo_paths(&v).into_iter().collect::<BTreeSet<_>>(),
            BTreeSet::from([at("alpha", "docs/plan.md"), at("beta", "docs/b.md")]),
            "{scope}: the documents of the two opted-in members, from their derived indexes: {v}"
        );
        assert_eq!(v["count"], 2, "{scope}: {v}");
        assert_eq!(
            v["hints"]["not_opted_in"],
            json!(["gamma"]),
            "{scope}: named by its committed repo name: {v}"
        );
        assert!(
            v["hints"].get("scope_store").is_none(),
            "{scope}: the page is the derived store's: {v}"
        );
        assert!(v.get("partial").is_none(), "{scope}: {v}");
        let hint = v["hints"]["not_opted_in_hint"].as_str().unwrap_or_else(|| {
            panic!("{scope}: a git member that has not opted in carries the remedy: {v}")
        });
        assert!(
            hint.contains("`gamma`")
                && hint.contains(crate::librarian::derived::guard::IGNORE_LINE)
                && !hint.contains("git init")
                && !hint.contains('\n'),
            "{scope}: one line naming the member and the line to commit: {hint}"
        );
        assert!(
            !v["hints"].to_string().contains(&*base.to_string_lossy()),
            "{scope}: no hint names an absolute path: {v}"
        );
    }
}

/// E7e-1 R5: when no member of the scope has opted in, the call is refused with the umbrella
/// refusal: it names the scope, each member by name (a member with no git by its directory name,
/// marked), the line to commit, and says to repeat the call. It comes before the old catalog is
/// read: the catalog's tables are gone and the call still refuses, plain, `augmented` and at both
/// scopes.
// mutation: answer from the old catalog when `checkouts` is empty; refuse with the single-checkout
// text; move the refusal below the catalog reads of `find::call`.
#[tokio::test]
async fn an_umbrella_of_unopted_members_refuses() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let beta = member_not_opted_in(&base, "beta-dir", "beta");
    let gamma = member_not_opted_in(&base, "gamma-dir", "gamma");
    let notes = base.join("notes");
    std::fs::create_dir_all(&notes).unwrap();
    let ctx = umbrella_ctx(
        in_umbrella(&beta),
        &[&beta, &gamma, &notes],
        &[old_row(&gamma, "docs/old-only.md", "Old only")],
    );
    ctx.catalog
        .lock()
        .conn
        .execute_batch(
            "PRAGMA foreign_keys = OFF; DROP TABLE catalog_meta; DROP TABLE artifact_augmentation;",
        )
        .unwrap();

    for (scope, args) in [
        ("umbrella", json!({"scope": "umbrella"})),
        // `all` is aliased to the umbrella (`resolve_scope`), and the refusal says the scope it read.
        ("umbrella", json!({"scope": "all"})),
        ("umbrella", json!({"scope": "umbrella", "augmented": true})),
    ] {
        let err = find(&ctx, args.clone())
            .await
            .expect_err("an umbrella of members that have not opted in is refused");
        let message = err
            .downcast::<crate::librarian::tools::LibrarianRecoverableError>()
            .unwrap_or_else(|e| panic!("a refusal must be recoverable, got: {e:#}"))
            .message;
        assert!(
            message.contains(&format!("`{scope}` scope"))
                && message.contains("`beta`, `gamma`, `notes` (not a git repository)")
                && message.contains("derived index")
                && message.matches("git init").count() == 1
                && message.contains("repeat the call")
                && message.contains(crate::librarian::derived::guard::IGNORE_LINE)
                && !message.contains("this checkout")
                && !message.contains('\n'),
            "{args}: scope, members, remedy, on one line: {message}"
        );
        assert!(
            !message.contains(&*base.to_string_lossy()),
            "no absolute path: {message}"
        );
    }
}

/// E7e-1 I2: a member that is a non-git parent directory of the session's own opted-in checkout
/// leaves no member opted in. The refusal does not say the session's checkout has not opted in
/// (it has); it names the member as not a git repository and gives the one `git init` clause, once.
// mutation: refuse with the single-checkout text ("this checkout has not opted in").
#[tokio::test]
async fn an_umbrella_whose_only_member_is_a_non_git_parent_of_the_opted_in_checkout_names_the_parent(
) {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let alpha = member(&base, "alpha", "alpha", &[("docs/plan.md", PLAN)]);
    let parent_name = base.file_name().unwrap().to_string_lossy().into_owned();
    let ctx = umbrella_ctx(in_umbrella(&alpha), &[&base], &[]);
    assert!(
        derived_checkout(&ctx).unwrap().is_some(),
        "precondition: the session's own checkout has opted in"
    );

    let err = find(&ctx, json!({"scope": "umbrella"}))
        .await
        .expect_err("no member of the umbrella has opted in");
    let message = err
        .downcast::<crate::librarian::tools::LibrarianRecoverableError>()
        .unwrap()
        .message;
    assert!(
        message.contains(&format!("`{parent_name}` (not a git repository)"))
            && message.matches("git init").count() == 1
            && !message.contains(crate::librarian::derived::guard::IGNORE_LINE)
            && !message.contains("this checkout"),
        "{message}"
    );
    assert!(!message.contains(&*base.to_string_lossy()), "{message}");
}

/// E7e-1 R5: a member with no git repository is skipped and named by its directory name as not a
/// git repository; `not_opted_in_hint` is one line with the line to commit for the git member and
/// never advises `git init`.
// mutation: drop a no-git member from `not_opted_in`; name it by a path; never emit the hint;
// advise `git init`.
#[tokio::test]
async fn a_member_with_no_git_is_named_as_not_a_git_repository() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let alpha = member(&base, "alpha", "alpha", &[("docs/plan.md", PLAN)]);
    let beta = member_not_opted_in(&base, "beta-dir", "beta");
    let notes = base.join("notes");
    std::fs::create_dir_all(notes.join("docs")).unwrap();
    std::fs::write(notes.join("docs/n.md"), PLAN).unwrap();
    let ctx = umbrella_ctx(
        in_umbrella(&alpha),
        &[&alpha, &beta, &notes],
        &[old_row(&notes, "docs/n.md", "Notes")],
    );

    let v = found(&ctx, json!({"scope": "umbrella"})).await;
    assert_eq!(
        repo_paths(&v),
        [at("alpha", "docs/plan.md")],
        "the opted-in member only: {v}"
    );
    assert!(v["hints"].get("scope_store").is_none(), "{v}");
    assert_eq!(v["hints"]["not_opted_in"], json!(["beta", "notes"]), "{v}");
    let hint = v["hints"]["not_opted_in_hint"]
        .as_str()
        .unwrap_or_else(|| panic!("no `not_opted_in_hint`: {v}"));
    assert!(
        hint.contains("`notes` (not a git repository)")
            && hint.contains("`beta`")
            && hint.contains(crate::librarian::derived::guard::IGNORE_LINE)
            && hint.matches("git init").count() == 1
            && !hint.contains('\n'),
        "names both members, the line to commit, `git init` once, on one line: {hint}"
    );
    assert!(
        !v["hints"].to_string().contains(&*base.to_string_lossy()),
        "no hint names an absolute path: {v}"
    );
}

/// Released by [`find_with_a_pending_member_is_partial_and_names_it`] once it has its answer.
static SLOW_RELEASED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Releases [`SLOW_RELEASED`] when dropped, so a failing test does not leave a thread waiting.
struct ReleaseSlow;

impl Drop for ReleaseSlow {
    fn drop(&mut self) {
        SLOW_RELEASED.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

/// `open_fresh`, held for the member at a directory named `slow` until [`SLOW_RELEASED`] (at
/// most 20 s, so a test that fails early still ends).
fn open_slow_member(root: &Path) -> anyhow::Result<crate::librarian::derived::reader::Fresh> {
    if root.file_name() == Some(std::ffi::OsStr::new("slow")) {
        let started = std::time::Instant::now();
        while !SLOW_RELEASED.load(std::sync::atomic::Ordering::SeqCst)
            && started.elapsed() < std::time::Duration::from_secs(20)
        {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    open_fresh(root)
}

/// E4b2-R10: a member not finished by the deadline (half of `tool_timeout_secs`) is left out of
/// the page and named in `checkouts_pending`; the answer is `partial`, its count covers the
/// answering members only and says so. The REAL `read_members` runs, with an opener that holds
/// that member's open; once it is released, a retry lists every member.
// mutation: include the pending member's rows; drop `partial: true`; wait for the pending member
// without the deadline; count the pending member in `total`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn find_with_a_pending_member_is_partial_and_names_it() {
    let _release = ReleaseSlow;
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let alpha = member(&base, "alpha", "alpha", &[]);
    let slow = member(&base, "slow", "slow", &[]);
    // Fixed times, `alpha`'s the later: the merged order is the times', not the wall clock's.
    commit_at(&alpha, &[("docs/plan.md", PLAN)], LATE);
    commit_at(&slow, &[("docs/s.md", PLAN)], LATE - 10);
    open_fresh(&alpha).unwrap();
    // 4 s: a budget of 2 s, ample for the current index of `alpha`.
    let ctx = umbrella_ctx_with(in_umbrella(&alpha), &[&alpha, &slow], &[], Some(4));

    let started = std::time::Instant::now();
    let v = super::MEMBER_OPENER
        .scope(open_slow_member, find(&ctx, json!({"scope": "umbrella"})))
        .await
        .unwrap();
    assert!(
        started.elapsed() < std::time::Duration::from_secs(10),
        "the deadline was not kept: {:?}",
        started.elapsed()
    );
    assert_eq!(repo_paths(&v), [at("alpha", "docs/plan.md")], "{v}");
    assert_eq!(v["count"], 1, "{v}");
    assert_eq!(v["partial"], true, "{v}");
    assert_eq!(v["hints"]["checkouts_pending"], json!(["slow"]), "{v}");
    assert!(v["hints"].get("checkouts_failed").is_none(), "{v}");
    let hint = v["hints"]["partial_hint"].as_str().unwrap_or_default();
    assert!(
        hint.contains("1 of 2"),
        "the hint names how much of the scope answered: {v}"
    );
    assert!(v["hints"].get("more_in_scope").is_none(), "{v}");

    SLOW_RELEASED.store(true, std::sync::atomic::Ordering::SeqCst);
    let retried = std::time::Instant::now();
    loop {
        let v = found(&ctx, json!({"scope": "umbrella"})).await;
        if v.get("partial").is_none() {
            assert_eq!(
                repo_paths(&v),
                [at("alpha", "docs/plan.md"), at("slow", "docs/s.md")],
                "{v}"
            );
            break;
        }
        assert!(
            retried.elapsed() < std::time::Duration::from_secs(20),
            "the retry never answered fully: {v}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

/// E4b2-R10: a member whose open fails is named in `checkouts_failed` with its message (no
/// absolute path), the others still answer, and the answer is `partial`.
// mutation: fail the whole call on one member's failure; drop the message; drop `partial: true`.
#[tokio::test]
async fn find_with_a_failed_member_is_partial_and_names_it_with_its_message() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let alpha = member(&base, "alpha", "alpha", &[("docs/plan.md", PLAN)]);
    let beta = member(&base, "beta", "beta", &[("docs/b.md", PLAN)]);
    crate::librarian::tools::testfixture::break_derived_index(&beta);
    let ctx = umbrella_ctx(in_umbrella(&alpha), &[&alpha, &beta], &[]);

    let v = found(&ctx, json!({"scope": "umbrella"})).await;
    assert_eq!(repo_paths(&v), [at("alpha", "docs/plan.md")], "{v}");
    assert_eq!(v["partial"], true, "{v}");
    let failed = v["hints"]["checkouts_failed"]
        .as_array()
        .unwrap_or_else(|| panic!("no checkouts_failed: {v}"));
    assert_eq!(failed.len(), 1, "{v}");
    assert_eq!(failed[0]["repo"], "beta", "{v}");
    let message = failed[0]["message"].as_str().unwrap_or_default();
    assert!(
        message.contains("cannot be opened"),
        "the open's own refusal: {v}"
    );
    assert!(
        !v["hints"].to_string().contains(&*base.to_string_lossy()),
        "no hint names an absolute path: {v}"
    );
    assert!(v["hints"].get("checkouts_pending").is_none(), "{v}");
}

/// E4b2-R11: `offset` and `limit` page over the MERGED order, and `more_in_scope` counts what is
/// left of it. Each document has its own time, so the merged order interleaves the members:
/// `alpha/a1`, `beta/b1`, `alpha/a2`, `beta/b2`.
// mutation: apply `limit`/`offset` to each member before the merge; count `more_in_scope` from
// one member.
#[tokio::test]
async fn find_offset_and_limit_page_over_the_merged_order() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let alpha = member(&base, "alpha", "alpha", &[]);
    let beta = member(&base, "beta", "beta", &[]);
    commit_at(&alpha, &[("docs/a2.md", PLAN)], LATE - 30);
    commit_at(&alpha, &[("docs/a1.md", PLAN)], LATE - 10);
    commit_at(&beta, &[("docs/b2.md", PLAN)], LATE - 40);
    commit_at(&beta, &[("docs/b1.md", PLAN)], LATE - 20);
    let ctx = umbrella_ctx(in_umbrella(&alpha), &[&alpha, &beta], &[]);

    let v = found(&ctx, json!({"scope": "umbrella", "offset": 1, "limit": 2})).await;
    assert_eq!(
        repo_paths(&v),
        [at("beta", "docs/b1.md"), at("alpha", "docs/a2.md")],
        "{v}"
    );
    assert_eq!(v["hints"]["more_in_scope"], 1, "{v}");

    let v = found(&ctx, json!({"scope": "umbrella", "limit": 2})).await;
    assert_eq!(
        repo_paths(&v),
        [at("alpha", "docs/a1.md"), at("beta", "docs/b1.md")],
        "{v}"
    );
    assert_eq!(v["hints"]["more_in_scope"], 2, "{v}");
}

/// E4b2-R11: `hidden_archived` counts the archived documents of every answering member, and
/// `include_archived` lists them all.
// mutation: count `hidden_archived` from the first member only; from the last member only.
#[tokio::test]
async fn find_hidden_archived_counts_over_every_answering_member() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let archived = md("note", "archived", "Old", "");
    let alpha = member(
        &base,
        "alpha",
        "alpha",
        &[("docs/live.md", PLAN), ("docs/arch.md", &archived)],
    );
    let beta = member(
        &base,
        "beta",
        "beta",
        &[
            ("docs/x.md", &archived),
            ("docs/y.md", &archived),
            ("docs/z.md", PLAN),
        ],
    );
    let ctx = umbrella_ctx(in_umbrella(&alpha), &[&alpha, &beta], &[]);

    let v = found(&ctx, json!({"scope": "umbrella"})).await;
    assert_eq!(v["count"], 2, "{v}");
    assert_eq!(v["hints"]["hidden_archived"], 3, "{v}");

    let v = found(&ctx, json!({"scope": "umbrella", "include_archived": true})).await;
    assert_eq!(v["count"], 5, "{v}");
    assert!(v["hints"].get("hidden_archived").is_none(), "{v}");
}

/// `scope=all` is aliased to `umbrella` when the project has one, and so reads the members'
/// derived indexes; without an umbrella it is refused, exactly as before (`resolve_scope`).
// mutation: send `scope=all` to the old catalog when an umbrella is configured; read derived (or
// answer) at `scope=all` without an umbrella.
#[tokio::test]
async fn find_scope_all_aliases_umbrella_and_is_refused_without_one_as_today() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let alpha = member(&base, "alpha", "alpha", &[]);
    let beta = member(&base, "beta", "beta", &[]);
    // Fixed times, `alpha`'s the later: the merged order is the times', not the wall clock's.
    commit_at(&alpha, &[("docs/plan.md", PLAN)], LATE);
    commit_at(&beta, &[("docs/b.md", PLAN)], LATE - 10);
    let ctx = umbrella_ctx(in_umbrella(&alpha), &[&alpha, &beta], &[]);

    let v = found(&ctx, json!({"scope": "all"})).await;
    assert_eq!(v["scope"]["applied"], "umbrella", "{v}");
    assert_eq!(
        repo_paths(&v),
        [at("alpha", "docs/plan.md"), at("beta", "docs/b.md")],
        "{v}"
    );

    let ctx = umbrella_ctx(plain(&alpha), &[&alpha, &beta], &[]);
    let e = find(&ctx, json!({"scope": "all"})).await.unwrap_err();
    assert!(
        e.downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>()
            .is_some(),
        "a recoverable refusal: {e:#}"
    );
    assert!(
        format!("{e:#}").contains("scope=\"all\" requires a configured umbrella"),
        "{e:#}"
    );
}

/// E4b2-R9 and the old ids (E4a-R8): a session in a linked worktree reads its OWN checkout for its
/// main checkout's member, and that checkout's items carry the ids of the session's own rule
/// (`old_ids`: the main checkout's path), not `OldIds::for_root` of the worktree; another
/// member's items carry that member's ids. The session's documents are keyless, so their items
/// keep `id` (E4c2-R3 (a)); a keyed one drops it
/// (`find_derived_in_a_linked_worktree_session_at_umbrella_scope_follows_the_root_comparison`).
// mutation: use `OldIds::for_root` for the session's own linked-worktree checkout; read the main
// checkout instead of the worktree.
#[tokio::test]
async fn find_scope_umbrella_in_a_linked_worktree_reads_its_own_checkout_with_the_sessions_ids() {
    let (tmp, main, wt, project) = linked_worktree(&[
        (".codescout/repo.toml", "name = \"alpha\"\n"),
        ("docs/A_Doc.md", PLAN),
    ]);
    let base = base_of(&tmp);
    let beta = member(&base, "beta", "beta", &[("docs/b.md", PLAN)]);
    std::fs::write(wt.join("docs/W_Doc.md"), PLAN).unwrap();
    let project = CurrentProject {
        umbrella: Some("u".into()),
        ..project
    };
    let ctx = umbrella_ctx(project, &[&main, &beta], &[]);

    let v = found(&ctx, json!({"scope": "umbrella"})).await;
    let mut got = repo_paths(&v);
    got.sort();
    assert_eq!(
        got,
        [
            at("alpha", "docs/A_Doc.md"),
            at("alpha", "docs/W_Doc.md"),
            at("beta", "docs/b.md"),
        ],
        "the worktree's own checkout, with its uncommitted file: {v}"
    );
    for rel in ["docs/A_Doc.md", "docs/W_Doc.md"] {
        assert_eq!(
            item(&v, &wt, rel)["id"],
            json!(id_at(&main, rel)),
            "the session's own rule: the main checkout's id: {v}"
        );
    }
    assert_eq!(
        item(&v, &beta, "docs/b.md")["id"],
        json!(id_at(&beta, "docs/b.md")),
        "{v}"
    );
}

/// E4b2-R9: a member that is a subdirectory of its checkout keeps only the documents under it
/// (`Member::prefixes`), as the old filter's path prefix does; a member that is a whole checkout
/// keeps all of its.
// mutation: ignore the member's prefixes (list the whole checkout of every member).
#[tokio::test]
async fn find_scope_umbrella_keeps_only_the_documents_under_a_subdirectory_member() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let alpha = member(
        &base,
        "alpha",
        "alpha",
        &[("sub/a.md", PLAN), ("other/o.md", PLAN)],
    );
    let beta = member(&base, "beta", "beta", &[("docs/b.md", PLAN)]);
    let project = CurrentProject {
        abs_path: alpha.join("sub"),
        ..in_umbrella(&alpha)
    };
    let ctx = umbrella_ctx(project, &[&alpha.join("sub"), &beta], &[]);

    let v = found(&ctx, json!({"scope": "umbrella"})).await;
    let mut got = repo_paths(&v);
    got.sort();
    assert_eq!(
        got,
        [at("alpha", "sub/a.md"), at("beta", "docs/b.md")],
        "alpha's other/o.md is outside the member: {v}"
    );
}

// E4b-2 Task 10: the widening hints on the derived path (E4b2-R11). `more_in_umbrella` and
// `more_in_workspace` are counted from the old catalog, a store the derived path does not read;
// the derived path says `widen_to_umbrella` instead, with the number of members the call opens.
// ---------------------------------------------------------------------------------------------

/// An umbrella of three opted-in checkouts, `alpha` (the session's project, two documents), `beta`
/// and `gamma` (one each), and a context over them whose old catalog holds a row for each member
/// that the derived index lacks, and one outside the umbrella: the old catalog's counts of the
/// widening hints are 2 (`more_in_umbrella`) and 1 (`more_in_workspace`), neither of them the
/// member count.
fn three_member_umbrella(tmp: &tempfile::TempDir, project_in_umbrella: bool) -> ToolContext {
    let base = base_of(tmp);
    let alpha = member(
        &base,
        "alpha",
        "alpha",
        &[("docs/a.md", PLAN), ("docs/b.md", PLAN)],
    );
    let beta = member(&base, "beta", "beta", &[("docs/c.md", PLAN)]);
    let gamma = member(&base, "gamma", "gamma", &[("docs/d.md", PLAN)]);
    let outside = TestArtifactRowBuilder::new("outside-umbrella")
        .with_abs_path(base.join("elsewhere/x.md"))
        .with_title("Outside")
        .build();
    let rows = [
        old_row(&alpha, "docs/a.md", "Old alpha"),
        old_row(&beta, "docs/old-beta.md", "Old beta"),
        old_row(&gamma, "docs/old-gamma.md", "Old gamma"),
        outside,
    ];
    let project = if project_in_umbrella {
        in_umbrella(&alpha)
    } else {
        plain(&alpha)
    };
    umbrella_ctx(project, &[&alpha, &beta, &gamma], &rows)
}

/// The widening hints the old catalog computes.
const OLD_WIDENING_HINTS: [&str; 3] = [
    "more_in_umbrella",
    "more_in_workspace",
    "more_in_workspace_hint",
];

/// E4b2-R11: at scope `project` and `repo` the derived path counts nothing from the old catalog:
/// `more_in_umbrella`, `more_in_workspace` and its hint are absent, whatever the filter, and
/// `widen_to_umbrella` carries the number of members of the umbrella (3: neither the 2 documents
/// of the scope, nor the 4 of the umbrella, nor the 1 checkout of the repo).
/// It is absent at scope `umbrella` and `all`, which already read the umbrella, and for a project
/// with no umbrella.
// mutation: emit `more_in_umbrella` or `more_in_workspace` on the derived path again; emit
// `widen_to_umbrella` at scope `umbrella` or `all`, or with no umbrella; report the number of
// documents, or a constant, as the member count.
#[tokio::test]
async fn the_derived_path_omits_more_in_umbrella_and_more_in_workspace_and_adds_widen_to_umbrella_with_the_member_count(
) {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = three_member_umbrella(&tmp, true);

    for args in [
        json!({}),
        json!({"scope": "project"}),
        json!({"scope": "repo"}),
        // A filter that names `key` (a field of the index only) and one the old catalog can count.
        json!({"filter": {"key": {"eq": "a"}}}),
        json!({"filter": {"kind": {"eq": "spec"}}}),
    ] {
        let v = found(&ctx, args.clone()).await;
        assert_eq!(v["hints"]["scope_store"], Value::Null, "{args}: {v}");
        for absent in OLD_WIDENING_HINTS {
            assert!(
                v["hints"].get(absent).is_none(),
                "{args}: the derived path counts nothing from the old catalog: no `{absent}`: {v}"
            );
        }
        assert_eq!(
            v["hints"]["widen_to_umbrella"]["members"],
            json!(3),
            "{args}: the umbrella has three members: {v}"
        );
        let expand = v["hints"]["expand"].to_string();
        assert!(
            !expand.contains("all") && !expand.contains("umbrella"),
            "{args}: `expand` names the rungs that were counted, not this offer: {v}"
        );
    }
    let v = found(&ctx, json!({})).await;
    assert_eq!(v["count"], 2, "the derived documents of alpha: {v}");

    for scope in ["umbrella", "all"] {
        let v = found(&ctx, json!({"scope": scope})).await;
        assert_eq!(v["scope"]["applied"], "umbrella", "{v}");
        assert!(
            v["hints"].get("widen_to_umbrella").is_none(),
            "scope `{scope}` already reads the umbrella: {v}"
        );
    }

    let tmp = tempfile::tempdir().unwrap();
    let no_umbrella = three_member_umbrella(&tmp, false);
    let v = found(&no_umbrella, json!({})).await;
    assert_eq!(v["count"], 2, "{v}");
    assert!(
        v["hints"].get("widen_to_umbrella").is_none(),
        "a project with no umbrella has nothing to widen to: {v}"
    );
    for absent in OLD_WIDENING_HINTS {
        assert!(v["hints"].get(absent).is_none(), "{v}");
    }
}

/// E4b2-R11: `widen_to_umbrella` names the call to make, spelled as `expand` spells a scope, and
/// making it delivers what the count promised: in an umbrella whose members have all opted in,
/// the documents of as many members as the hint counted.
// mutation: name another scope (`repo`, `all`), or a call that does not parse as `scope="..."`;
// count something other than the umbrella's members.
#[tokio::test]
async fn widen_to_umbrella_names_the_call_to_make() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = three_member_umbrella(&tmp, true);

    let v = found(&ctx, json!({})).await;
    let call = v["hints"]["widen_to_umbrella"]["call"]
        .as_str()
        .unwrap_or_else(|| panic!("no call named: {v}"));
    assert_eq!(call, "scope=\"umbrella\"", "{v}");

    let scope = call
        .strip_prefix("scope=\"")
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap();
    let widened = found(&ctx, json!({"scope": scope})).await;
    assert_eq!(widened["scope"]["applied"], "umbrella", "{widened}");
    let repos: BTreeSet<String> = repo_paths(&widened).into_iter().map(|(r, _)| r).collect();
    assert_eq!(
        repos.len() as u64,
        v["hints"]["widen_to_umbrella"]["members"].as_u64().unwrap(),
        "the widened call lists the members the hint counted: {widened}"
    );
    assert_eq!(widened["count"], 4, "{widened}");
}

/// E4b2-R11: `widen_to_umbrella.members` is the number of members of the umbrella, as
/// `workspace.toml` lists them: a member that has not opted in and a member with no git repository
/// count like any other (4 here), whatever store the widened call would be answered from.
// mutation: count only the opted-in checkouts, or only the members that have a git repository.
#[tokio::test]
async fn widen_to_umbrella_counts_a_member_that_has_not_opted_in() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let alpha = member(&base, "alpha", "alpha", &[("docs/a.md", PLAN)]);
    let beta = member(&base, "beta", "beta", &[("docs/b.md", PLAN)]);
    let gamma = member_not_opted_in(&base, "gamma", "gamma");
    let notes = base.join("notes");
    std::fs::create_dir_all(&notes).unwrap();
    let ctx = umbrella_ctx(in_umbrella(&alpha), &[&alpha, &beta, &gamma, &notes], &[]);

    let v = found(&ctx, json!({})).await;
    assert_eq!(v["count"], 1, "{v}");
    assert_eq!(v["hints"]["widen_to_umbrella"]["members"], json!(4), "{v}");
}
/// E4b2-R11: counting the members reads no git repository but the project's own: a sibling whose
/// repository git cannot read (a corrupt `HEAD`) does not fail a project-scope call that never
/// asked for the umbrella, and it is counted (4 members here).
// mutation: count through `members_of` (it reads each member's opt-in from git, and refuses on an
// unreadable repository).
#[tokio::test]
async fn widen_to_umbrella_survives_a_sibling_repository_git_cannot_read() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let alpha = member(&base, "alpha", "alpha", &[("docs/a.md", PLAN)]);
    let beta = member(&base, "beta", "beta", &[("docs/b.md", PLAN)]);
    let gamma = member(&base, "gamma", "gamma", &[("docs/g.md", PLAN)]);
    let broken = member(&base, "broken", "broken", &[("docs/x.md", PLAN)]);
    std::fs::write(broken.join(".git/HEAD"), "not a reference\n").unwrap();
    let ctx = umbrella_ctx(in_umbrella(&alpha), &[&alpha, &beta, &gamma, &broken], &[]);

    // The fixture is broken in the way that matters: the umbrella call, which reads every member's
    // opt-in, is refused.
    let widened = find(&ctx, json!({"scope": "umbrella"})).await;
    assert!(
        widened.is_err(),
        "precondition: git cannot read the sibling's repository: {widened:?}"
    );

    let v = find(&ctx, json!({}))
        .await
        .unwrap_or_else(|e| panic!("a project-scope call must survive the sibling: {e:#}"));
    assert_eq!(v["count"], 1, "{v}");
    assert_eq!(v["hints"]["widen_to_umbrella"]["members"], json!(4), "{v}");
}

/// E4b2-R9: an umbrella call whose member git cannot read is refused (switching that member, or
/// the call, to another store would mix stores), and the refusal names the member by the name the
/// hints use, never "this checkout" (the session's own checkout reads fine) and never a path.
/// `workspace_state_at` refuses alike (its own test).
// mutation: say "this checkout" for a member; name it by its path; answer without the member.
#[tokio::test]
async fn an_umbrella_find_refusal_for_a_member_git_cannot_read_names_that_member() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let alpha = member(&base, "alpha", "alpha", &[("docs/a.md", PLAN)]);
    let broken = member(&base, "broken", "broken", &[("docs/x.md", PLAN)]);
    std::fs::write(broken.join(".git/HEAD"), "not a reference\n").unwrap();
    let ctx = umbrella_ctx(in_umbrella(&alpha), &[&alpha, &broken], &[]);

    let e = find(&ctx, json!({"scope": "umbrella"})).await.unwrap_err();
    assert!(
        e.downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>()
            .is_some(),
        "{e:#}"
    );
    let msg = format!("{e:#}");
    assert!(
        msg.starts_with("umbrella member `broken`: git cannot "),
        "{msg}"
    );
    assert!(!msg.contains("this checkout"), "{msg}");
    assert!(!msg.contains(&*base.to_string_lossy()), "{msg}");
}

// ---------------------------------------------------------------------------------------------
// E7e-5: the contracts of `find` that the old catalog's arm pinned, driven through the derived arm.
// ---------------------------------------------------------------------------------------------

/// The message of the recoverable librarian refusal `e`, with its hint when it has one.
fn librarian_refusal(e: &anyhow::Error) -> String {
    e.downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>()
        .unwrap_or_else(|| panic!("not a recoverable librarian refusal: {e:#}"));
    format!("{e:#}")
}

/// A context that reads the checkout at `root` with an embedder and no derived vector store.
fn embedder_without_store(
    root: &Path,
) -> (
    ToolContext,
    Arc<crate::librarian::embedding::test_support::CountingEmbedder>,
) {
    let embedder = crate::librarian::embedding::test_support::CountingEmbedder::new(768);
    let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_root(Root {
            name: "r".into(),
            path: root.to_path_buf(),
        })
        .with_current_project(Arc::new(plain(root)))
        .with_embedding(Arc::new(
            crate::librarian::embedding::EmbeddingService::new(embedder.clone()),
        ))
        .build();
    (ctx, embedder)
}

/// A semantic `find` in a context with an embedder and no vector store is refused for the missing
/// backend, before the query is embedded; the refusal is recoverable and names the offline backend.
// mutation: answer an empty page; embed the query before the refusal.
#[tokio::test]
async fn find_semantic_without_a_vector_store_refuses_with_the_backend_text() {
    let (_tmp, root) = opted_in(&[("docs/plan.md", PLAN)]);
    let (ctx, embedder) = embedder_without_store(&root);

    for scope in ["project", "repo"] {
        let e = find(&ctx, json!({"semantic": "plan", "scope": scope}))
            .await
            .unwrap_err();
        let text = librarian_refusal(&e);
        assert!(
            text.starts_with("artifact semantic search backend unavailable"),
            "{scope}: {text}"
        );
        assert!(text.contains("vector_backend"), "{scope}: {text}");
    }
    assert_eq!(embedder.calls(), 0, "the query is never embedded");
}

/// A semantic `find` whose checkout's vector backend cannot be reached (a derived factory whose
/// `for_checkout` fails: a lean build with Qdrant selected, Qdrant down) is the same recoverable
/// backend refusal, with the cause appended, and not a hard error that aborts sibling calls.
// mutation: let the `for_checkout` error propagate as a plain anyhow error.
#[tokio::test]
async fn find_semantic_with_an_unreachable_backend_is_the_recoverable_backend_refusal() {
    let (_tmp, root) = opted_in(&[("docs/plan.md", PLAN)]);
    let embedder = crate::librarian::embedding::test_support::CountingEmbedder::new(768);
    let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_root(Root {
            name: "r".into(),
            path: root.clone(),
        })
        .with_current_project(Arc::new(plain(&root)))
        .with_embedding(Arc::new(
            crate::librarian::embedding::EmbeddingService::new(embedder),
        ))
        .with_derived_vectors(Arc::new(
            crate::librarian::derived_vectors::test_support::UnreachableDerivedFactory,
        ))
        .build();

    for scope in ["project", "repo"] {
        let e = find(&ctx, json!({"semantic": "plan", "scope": scope}))
            .await
            .unwrap_err();
        let text = librarian_refusal(&e);
        assert!(
            text.starts_with("artifact semantic search backend unavailable"),
            "{scope}: {text}"
        );
        assert!(text.contains("vector_backend"), "{scope}: {text}");
        assert!(
            text.contains("the vector backend refused the connection"),
            "{scope}: the cause is named: {text}"
        );
    }
}

/// A context for `project` with an embedder and `factory` as its derived vector backend.
fn embedder_with_factory(
    project: CurrentProject,
    root: &Path,
    factory: Arc<dyn crate::librarian::derived_vectors::DerivedVectorsFactory>,
) -> ToolContext {
    let embedder = crate::librarian::embedding::test_support::CountingEmbedder::new(768);
    TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_root(Root {
            name: "r".into(),
            path: root.to_path_buf(),
        })
        .with_current_project(Arc::new(project))
        .with_embedding(Arc::new(
            crate::librarian::embedding::EmbeddingService::new(embedder),
        ))
        .with_derived_vectors(factory)
        .build()
}

/// The factory of a store that connects (the Qdrant derived store connects lazily) and whose every
/// query then fails with `message`.
fn knn_failing_factory(
    message: &'static str,
) -> Arc<dyn crate::librarian::derived_vectors::DerivedVectorsFactory> {
    use crate::librarian::derived_vectors::test_support::{
        InMemoryDerivedFactory, InMemoryDerivedStore,
    };
    Arc::new(InMemoryDerivedFactory::new(Arc::new(
        InMemoryDerivedStore::failing_knn(message),
    )))
}

/// A semantic `find` whose store is made but fails its query (a Qdrant that is down fails at
/// `knn`, not at `for_checkout`) is the same recoverable backend refusal, with the cause appended.
// mutation: pass a non-dimension `knn` error through `dimension_refusal` unchanged.
#[tokio::test]
async fn find_semantic_with_a_backend_that_fails_at_knn_is_the_recoverable_backend_refusal() {
    let (_tmp, root) = opted_in(&[("docs/plan.md", PLAN)]);
    let ctx = embedder_with_factory(
        plain(&root),
        &root,
        knn_failing_factory(
            "status: Unavailable, message: \"error trying to connect: tcp connect error\"",
        ),
    );

    for scope in ["project", "repo"] {
        let e = find(&ctx, json!({"semantic": "plan", "scope": scope}))
            .await
            .unwrap_err();
        let text = librarian_refusal(&e);
        assert!(
            text.starts_with("artifact semantic search backend unavailable"),
            "{scope}: {text}"
        );
        assert!(
            text.contains("tcp connect error"),
            "{scope}: the cause is named: {text}"
        );
    }
}

/// A `knn` that refuses for the vector size is still the dimension refusal that names `reindex`,
/// and not the backend refusal: the remedy differs.
// mutation: map every `knn` error to the backend refusal, dimension errors included.
#[tokio::test]
async fn find_semantic_with_a_dimension_error_at_knn_still_names_reindex() {
    let (_tmp, root) = opted_in(&[("docs/plan.md", PLAN)]);
    let ctx = embedder_with_factory(
        plain(&root),
        &root,
        knn_failing_factory("search_points: Vector dimension error: expected dim: 768, got 384"),
    );

    let e = find(&ctx, json!({"semantic": "plan"})).await.unwrap_err();

    let text = librarian_refusal(&e);
    assert!(text.contains("reindex"), "{text}");
    assert!(
        !text.starts_with("artifact semantic search backend unavailable"),
        "{text}"
    );
}

/// At scope `umbrella` and `all`, with every member's backend unreachable (a `for_checkout` that
/// fails, or a store that fails its query), a semantic `find` is the recoverable backend refusal
/// and not the first member's raw error.
// mutation: return the first member's error unmapped from `find`'s umbrella arm.
#[tokio::test]
async fn find_semantic_at_umbrella_scope_with_every_backend_unreachable_is_the_backend_refusal() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let alpha = member(&base, "alpha", "alpha", &[("docs/a.md", PLAN)]);
    let beta = member(&base, "beta", "beta", &[("docs/b.md", PLAN)]);
    let factories: [(
        &str,
        Arc<dyn crate::librarian::derived_vectors::DerivedVectorsFactory>,
    ); 2] = [
        (
            "the vector backend refused the connection",
            Arc::new(crate::librarian::derived_vectors::test_support::UnreachableDerivedFactory),
        ),
        (
            "tcp connect error",
            knn_failing_factory(
                "status: Unavailable, message: \"error trying to connect: tcp connect error\"",
            ),
        ),
    ];

    for (cause, factory) in factories {
        let mut ctx = umbrella_ctx(in_umbrella(&alpha), &[&alpha, &beta], &[]);
        ctx.embedding = Some(Arc::new(
            crate::librarian::embedding::EmbeddingService::new(
                crate::librarian::embedding::test_support::CountingEmbedder::new(768),
            ),
        ));
        ctx.derived_vectors = Some(factory);
        for scope in ["umbrella", "all"] {
            let e = find(&ctx, json!({"semantic": "plan", "scope": scope}))
                .await
                .unwrap_err();
            let text = librarian_refusal(&e);
            assert!(
                text.starts_with("artifact semantic search backend unavailable"),
                "{scope}: {text}"
            );
            assert!(text.contains(cause), "{scope}: the cause is named: {text}");
        }
    }
}

/// A semantic `find` with no embedder is a recoverable refusal naming the retry without `semantic`.
// mutation: drop the embedder check (the call reaches the store check).
#[tokio::test]
async fn semantic_without_embedder_is_recoverable() {
    let (_tmp, root) = opted_in(&[("docs/plan.md", PLAN)]);
    let ctx = derived_ctx(plain(&root), &[]);

    let e = find(&ctx, json!({"semantic": "some query"}))
        .await
        .unwrap_err();

    let text = librarian_refusal(&e);
    assert!(
        text.contains("semantic search requires an embedding service"),
        "recoverable, so the agent can retry without `semantic`: {text}"
    );
    assert!(
        text.contains("Retry without the `semantic` param"),
        "{text}"
    );
}

/// A leaf written `{op: {field, value}` is repaired into `{field: {op: value}}`, the query runs as
/// corrected, and the correction rides back so the agent learns the canonical shape.
// mutation: refuse the inverted leaf; run the query unrepaired; drop the correction note.
#[tokio::test]
async fn repairs_inverted_filter_and_notes_correction() {
    let (_tmp, root) = opted_in(&[
        ("docs/a.md", &md("spec", "active", "or-tools guide", "")),
        ("docs/b.md", &md("spec", "active", "unrelated", "")),
    ]);
    let ctx = derived_ctx(plain(&root), &[]);

    let v = found(
        &ctx,
        json!({"filter": {"contains": {"field": "title", "value": "or-tools"}}}),
    )
    .await;

    assert_eq!(
        v["count"].as_u64(),
        Some(1),
        "the repaired query matches: {v}"
    );
    assert!(v["corrections"]["filter"].is_array(), "{v}");
}

/// A top-level `rel_path` is lifted into a `contains` filter that narrows the query, and the lift
/// is reported: `eq` on a path as displayed would match nothing, and a silent lift is the same
/// defect as a silent drop. The distractor makes `count == 1` mean the filter was honoured.
// mutation: drop the top-level `rel_path`; lift it as `eq`; report no correction.
#[tokio::test]
async fn lifts_top_level_rel_path_into_a_contains_filter() {
    let doc = md("spec", "active", "D", "");
    let (_tmp, root) = opted_in(&[
        ("docs/open-issue-work-queue.md", &doc),
        ("docs/tracker-hygiene-log.md", &doc),
    ]);
    let ctx = derived_ctx(plain(&root), &[]);

    let v = found(&ctx, json!({"rel_path": "open-issue-work-queue.md"})).await;

    assert_eq!(rels(&v, &root), ["docs/open-issue-work-queue.md"], "{v}");
    assert!(
        v["corrections"]["filter"].is_array(),
        "the lift is reported: {v}"
    );
}

/// The lift ANDs into an explicit `filter` and narrows inside the AND: a caller who passes both
/// does not silently lose one.
// mutation: let the lift replace the explicit filter, or the filter replace the lift.
#[tokio::test]
async fn lifted_rel_path_combines_with_an_explicit_filter() {
    let doc = md("spec", "active", "the queue", "");
    let (_tmp, root) = opted_in(&[
        ("docs/open-issue-work-queue.md", &doc),
        ("docs/open-issue-archive.md", &doc),
    ]);
    let ctx = derived_ctx(plain(&root), &[]);

    let both = found(
        &ctx,
        json!({"rel_path": "open-issue", "filter": {"title": {"contains": "queue"}}}),
    )
    .await;
    assert_eq!(
        both["count"].as_u64(),
        Some(2),
        "both clauses apply: {both}"
    );

    let narrowed = found(
        &ctx,
        json!({"rel_path": "work-queue", "filter": {"title": {"contains": "queue"}}}),
    )
    .await;
    assert_eq!(
        rels(&narrowed, &root),
        ["docs/open-issue-work-queue.md"],
        "the rel_path clause narrows inside the AND: {narrowed}"
    );
}

/// A bug page carries the claim hint through the real call path, with the literal claim call and
/// the release call that clears every field the claim wrote; a page of another kind stays quiet.
// mutation: drop the hint from the response; drop `release_call`; claim a third `claimed_*` field.
#[tokio::test]
async fn a_bug_page_carries_the_claim_and_release_calls_through_the_real_call_path() {
    let (_tmp, root) = opted_in(&[
        (
            "docs/one-bug.md",
            &md("bug", "open", "a bug nobody holds", ""),
        ),
        ("docs/spec.md", &md("spec", "active", "S", "")),
    ]);
    let ctx = derived_ctx(plain(&root), &[]);

    let v = found(&ctx, json!({"kind": "bug"})).await;
    assert_eq!(v["count"].as_u64(), Some(1), "{v}");
    let hint = &v["hints"]["claimable"];
    assert_eq!(hint["unclaimed"][0].as_str(), Some("one-bug"), "{v}");
    let claim = hint["call"].as_str().expect("the literal claim call");
    assert!(claim.contains("\"status\": \"taken\""), "{claim}");
    let release = hint["release_call"]
        .as_str()
        .expect("the hint prints the release call, not a sentence about it");
    for want in [
        "\"claimed_by\": null",
        "\"claimed_at\": null",
        "\"status\": \"investigating\"",
    ] {
        assert!(
            release.contains(want),
            "release must contain {want}: {release}"
        );
    }
    assert_eq!(
        claim.matches("\"claimed_").count(),
        2,
        "the claim writes a `claimed_*` field the release call does not clear: {claim}"
    );

    let quiet = found(&ctx, json!({"filter": {"kind": {"eq": "spec"}}})).await;
    assert!(quiet["hints"]["claimable"].is_null(), "{quiet}");
}

/// An oversized `limit` is clamped to the cap.
// mutation: pass the limit through unclamped.
#[tokio::test]
async fn clamps_oversized_limit() {
    let (_tmp, root) = opted_in(&[("docs/plan.md", PLAN)]);
    let ctx = derived_ctx(plain(&root), &[]);

    let v = found(&ctx, json!({"limit": 10_000_000})).await;

    assert!(v["count"].as_u64().unwrap() <= crate::librarian::tools::find::MAX_LIMIT as u64);
}

/// A page that holds everything carries no `more_in_scope` and no `dropped_after_page`: a hint on
/// every query would be ignored.
// mutation: always report `more_in_scope`; always report `dropped_after_page`.
#[tokio::test]
async fn no_more_in_scope_when_page_holds_everything() {
    let (_tmp, root) = opted_in(&[("docs/plan.md", PLAN)]);
    let ctx = derived_ctx(plain(&root), &[]);

    let v = found(&ctx, json!({})).await;

    assert!(
        v["hints"]["more_in_scope"].is_null(),
        "nothing capped, so no more_in_scope signal: {v}"
    );
    assert!(
        v["hints"].get("dropped_after_page").is_none(),
        "a page that dropped nothing is silent: {v}"
    );
}

/// The `kind` and `status` shortcuts equal a filter on the field, and combine with `filter` by AND.
// mutation: OR the shortcut with the filter; ignore the shortcut.
#[tokio::test]
async fn the_kind_and_status_shortcuts_combine_with_filter_by_and() {
    let (_tmp, root) = opted_in(&[
        ("docs/spec-active.md", &md("spec", "active", "SA", "")),
        ("docs/spec-draft.md", &md("spec", "draft", "SD", "")),
        ("docs/plan-active.md", &md("plan", "active", "PA", "")),
    ]);
    let ctx = derived_ctx(plain(&root), &[]);
    let sorted = |v: &Value| {
        let mut r = rels(v, &root);
        r.sort();
        r
    };

    let by_kind = found(&ctx, json!({"kind": "spec"})).await;
    assert_eq!(
        sorted(&by_kind),
        ["docs/spec-active.md", "docs/spec-draft.md"],
        "{by_kind}"
    );
    let both = found(
        &ctx,
        json!({"kind": "spec", "filter": {"status": {"eq": "active"}}, "include_archived": true}),
    )
    .await;
    assert_eq!(sorted(&both), ["docs/spec-active.md"], "{both}");
    let by_status = found(&ctx, json!({"status": "active", "include_archived": true})).await;
    assert_eq!(
        sorted(&by_status),
        ["docs/plan-active.md", "docs/spec-active.md"],
        "{by_status}"
    );
}

/// The marker `reindex` persists after an embedding failure surfaces on the very next `find`, names
/// the fix, and clears when a clean reindex clears the marker.
// mutation: drop the `catalog_degraded` hint; keep it after the marker is zeroed.
#[tokio::test]
async fn catalog_degraded_hint_appears_after_a_persisted_embed_failure_then_clears() {
    use crate::librarian::catalog::gc;
    let (_tmp, root) = opted_in(&[("docs/plan.md", PLAN)]);
    let ctx = derived_ctx(plain(&root), &[]);
    {
        let cat = ctx.catalog.lock();
        gc::set_meta(&cat.conn, "last_reindex_embed_error_count", "2").unwrap();
    }

    let out = found(&ctx, json!({})).await;
    assert_eq!(out["hints"]["catalog_degraded"].as_u64(), Some(2), "{out}");
    assert!(
        out["hints"]["catalog_degraded_hint"]
            .as_str()
            .unwrap()
            .contains("reindex"),
        "the hint names the fix: {out}"
    );

    {
        let cat = ctx.catalog.lock();
        gc::set_meta(&cat.conn, "last_reindex_embed_error_count", "0").unwrap();
    }
    let after = found(&ctx, json!({})).await;
    assert!(after["hints"].get("catalog_degraded").is_none(), "{after}");
}

/// A structured page carries no `distance`: there is no query vector to measure against.
// mutation: report a distance on a structured page.
#[tokio::test]
async fn a_plain_filter_query_carries_no_distance() {
    let (_tmp, root) = opted_in(&[("docs/plan.md", PLAN)]);
    let ctx = derived_ctx(plain(&root), &[]);

    let v = found(&ctx, json!({"filter": {"key": {"eq": "plan"}}})).await;

    let items = v["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "{v}");
    assert!(items[0].get("distance").is_none(), "{}", items[0]);
}

/// A filtered `find` has no `catalog` summary: only a cold call carries it.
// mutation: add the catalog summary to every page.
#[tokio::test]
async fn find_with_kind_filter_omits_catalog_field() {
    let (_tmp, root) = opted_in(&[("docs/plan.md", PLAN)]);
    let ctx = derived_ctx(plain(&root), &[]);

    let v = found(&ctx, json!({"kind": "spec"})).await;

    assert!(v.get("catalog").is_none() || v["catalog"].is_null(), "{v}");
}

/// `augmented=true` with nothing augmented keeps the scope block and the catalog counts and
/// declares the zero catalog-wide: a bare zero was once read as data loss.
// mutation: short-circuit the empty-augmentation path to a bare zero.
#[tokio::test]
async fn augmented_true_with_no_augmentations_still_reports_scope_and_catalog() {
    let (_tmp, root) = opted_in(&[("docs/a.md", PLAN), ("docs/b.md", PLAN)]);
    let ctx = derived_ctx(plain(&root), &[]);

    let v = found(&ctx, json!({"augmented": true})).await;

    assert_eq!(v["count"], 0, "nothing is augmented: {v}");
    assert!(!v["scope"].is_null(), "the scope block survives: {v}");
    assert_eq!(v["catalog"]["total"], 2, "{v}");
    assert!(
        !v["hints"]["augmented_zero_is_catalog_wide"].is_null(),
        "the zero declares itself catalog-wide: {v}"
    );
}

/// `augmented=true` that matches nothing while the catalog holds augmentations says how many: the
/// count separates "excluded by this query" from "destroyed".
// mutation: drop `augmented_present_but_out_of_scope`.
#[tokio::test]
async fn augmented_zero_says_how_many_augmentations_the_catalog_holds() {
    let (_tmp, root) = opted_in(&[("docs/a.md", PLAN)]);
    let ctx = derived_ctx(plain(&root), &[old_row(&root, "docs/a.md", "A")]);
    augment(&ctx, &id_at(&root, "docs/a.md"));

    // Augmented, but excluded by the kind filter: the "not where you looked" case.
    let v = found(&ctx, json!({"augmented": true, "kind": "tracker"})).await;

    assert_eq!(v["count"], 0, "{v}");
    assert_eq!(
        v["hints"]["augmented_present_but_out_of_scope"]["augmented_in_catalog"], 1,
        "{v}"
    );
}

/// A result row surfaces the `entry_collection` of its augmentation: a collection name, `null` for
/// an augmented document with none, and no key at all for a document that is not augmented.
// mutation: drop the key; emit it on a plain row; render a missing collection as absent.
#[tokio::test]
async fn result_rows_surface_entry_collection_for_augmented_artifacts() {
    let (_tmp, root) = opted_in(&[
        ("docs/plain.md", PLAN),
        ("docs/rows.md", PLAN),
        ("docs/prose.md", PLAN),
    ]);
    let rows = ["plain", "rows", "prose"].map(|k| old_row(&root, &format!("docs/{k}.md"), k));
    let ctx = derived_ctx(plain(&root), &rows);
    {
        let cat = ctx.catalog.lock();
        for (key, collection) in [("rows", Some("findings")), ("prose", None)] {
            augmentation::upsert(
                &cat,
                &AugmentationRow {
                    artifact_id: id_at(&root, &format!("docs/{key}.md")),
                    prompt: "p".to_string(),
                    params: "{}".to_string(),
                    created_at: "2026-01-01T00:00:00.000Z".to_string(),
                    updated_at: "2026-01-01T00:00:00.000Z".to_string(),
                    params_schema: None,
                    append_mode: false,
                    history_cap: None,
                    entry_collection: collection.map(str::to_string),
                },
            )
            .unwrap();
        }
    }

    let v = found(&ctx, json!({})).await;

    let by_key = |key: &str| {
        v["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["rel_path"] == format!("docs/{key}.md"))
            .unwrap_or_else(|| panic!("{key}: {v}"))
    };
    assert_eq!(by_key("rows")["entry_collection"], json!("findings"), "{v}");
    assert_eq!(by_key("prose")["entry_collection"], json!(null), "{v}");
    assert!(by_key("plain").get("entry_collection").is_none(), "{v}");
}

/// A main checkout lists its own documents and never those of a linked worktree under it: the
/// worktree's files, its uncommitted edits included, belong to the session that works there.
// mutation: list the working tree below the checkout's root, nested worktrees included.
#[tokio::test]
async fn a_main_checkout_find_never_lists_a_linked_worktrees_documents() {
    let (_tmp, main, wt, _project) = linked_worktree(&[("docs/a.md", PLAN)]);
    std::fs::write(wt.join("docs/only-in-the-worktree.md"), PLAN).unwrap();
    let ctx = derived_ctx(plain(&main), &[]);

    let v = found(&ctx, json!({"scope": "repo"})).await;

    assert_eq!(rels(&v, &main), ["docs/a.md"], "{v}");
    assert_eq!(v["count"], 1, "{v}");
}
