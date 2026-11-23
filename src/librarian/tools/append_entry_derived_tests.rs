//! The derived arm of `doc(append_entry)` (E6b Task 9: R9, R16, R21, R22, R23, O-2). On an
//! opted-in checkout a prose ledger allocates from its file alone (the body's ids and the committed
//! mark), writes the section, its index row and the mark in one file write with no catalog lock
//! held, then rows the ledger through `ensure_old_row` and writes its `entry_cite` rows; a params
//! ledger runs the old catalog's allocator on the row `ensure_old_row` gives it, in the main
//! checkout only. Cites resolve over the index where the document lives in a file. No refusal names
//! an absolute path or `reindex`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{json, Value};

use super::append_entry_derived::take_file_writes;
use super::ToolContext;
use super::{artifact::Artifact, LibrarianRecoverableError, TestToolContextBuilder, Tool};
use crate::librarian::catalog::augmentation::{self, AugmentationRow};
use crate::librarian::catalog::{artifact, Catalog};
use crate::librarian::current_project::CurrentProject;
use crate::librarian::derived::testkit::{
    committed_checkout, git, git_exit, linked_worktree, opted_in,
};
use crate::librarian::tools::testfixture::{
    break_derived_index, catalog_snapshot, derived_ctx, id_at, old_arm_legs, plain,
    BROKEN_INDEX_REFUSAL,
};
use crate::librarian::workspace::Root;

/// A prose ledger declaring `F` and `W`.
const LEDGER: &str = "docs/trackers/log.md";
/// The separator of the ledger's index table: an index row goes right after it.
const SEPARATOR: &str = "|----|-------|";
const BODY: &str =
    "| ID | Title |\n|----|-------|\n\n## Entries\n\nNewest first.\n\n## Archive\n\nOld things.\n";
const CONVENTIONS: &str = "docs/conventions.md";
const CONVENTIONS_TEXT: &str =
    "---\nkind: spec\ntitle: Conventions\nstatus: active\n---\n\n# Conventions\n";
const BETA: &str = "docs/specs/beta.md";
const BETA_TEXT: &str = "---\nkind: spec\ntitle: Beta\nstatus: draft\n---\n\n# Beta\n";
/// A params ledger declaring `T`, its entries in the collection `items`.
const TASKS: &str = "docs/trackers/tasks.md";
const SIDECAR: &str = "docs/augmentations/tasks.yaml";

/// The ledger's text: its `F` mark when given, then `body` under `# Log`.
fn ledger_text(mark: Option<u64>, body: &str) -> String {
    let mark = mark.map_or(String::new(), |m| format!("entry_high_water_F: {m}\n"));
    format!(
        "---\nkind: tracker\ntitle: Log\nstatus: active\nentry_prefix: [F, W]\n{mark}---\n\n# Log\n\n{body}"
    )
}

fn plain_ledger() -> String {
    ledger_text(None, BODY)
}

/// The params ledger's text, declaring the sidecar when `declared`.
fn tasks_text(declared: bool) -> String {
    let declaration = if declared {
        format!("expects_augmentation: {SIDECAR}\n")
    } else {
        String::new()
    };
    format!(
        "---\nkind: tracker\ntitle: Tasks\nstatus: active\nentry_prefix: T\n{declaration}---\n\n# Tasks\n\n## Archive\n"
    )
}

async fn append(ctx: &ToolContext, args: Value) -> anyhow::Result<Value> {
    let mut args = args;
    args["action"] = json!("append_entry");
    Artifact.call(ctx, args).await
}

/// A prose append with a section titled `title`, before `## Archive`.
fn section_args(title: &str) -> Value {
    json!({"id": "log", "id_prefix": "F", "title": title, "body": "It broke.",
           "anchor_heading": "## Archive"})
}

/// A params append to `tasks` with a section titled `title`.
fn params_args(title: &str) -> Value {
    json!({"id": "tasks", "id_prefix": "T", "entry_collection": "items",
           "entry": {"title": title}, "title": title, "body": "b", "anchor_heading": "## Archive"})
}

fn with_cites(mut args: Value, cites: &[&str]) -> Value {
    args["cites"] = json!(cites);
    args
}

/// The refusal text of a failed call: message and hint.
fn refusal(result: anyhow::Result<Value>) -> String {
    format!("{:#}", result.expect_err("the append must be refused"))
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

fn count(ctx: &ToolContext, table: &str) -> i64 {
    ctx.catalog
        .lock()
        .conn
        .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}

/// Every `entry_cite` row as `(src_local, dst_ref, origin)`, sorted.
fn cite_rows(ctx: &ToolContext) -> Vec<(String, String, String)> {
    let cat = ctx.catalog.lock();
    let mut stmt = cat
        .conn
        .prepare("SELECT src_local, dst_ref, origin FROM entry_cite ORDER BY src_local, dst_ref")
        .unwrap();
    stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
}

fn rows_of(pairs: &[(&str, &str)]) -> Vec<(String, String, String)> {
    pairs
        .iter()
        .map(|(local, dst)| (local.to_string(), dst.to_string(), "write".to_string()))
        .collect()
}

/// An opted-in checkout holding `files`, and a session in it whose old catalog is empty.
fn derived(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf, ToolContext) {
    let (tmp, root) = opted_in(files);
    let ctx = derived_ctx(plain(&root), &[]);
    take_file_writes();
    (tmp, root, ctx)
}

/// The `**Cites:**` line of `text`.
fn cites_line(text: &str) -> String {
    text.lines()
        .find(|line| line.starts_with("**Cites:**"))
        .unwrap_or_else(|| panic!("no cites line in:\n{text}"))
        .to_string()
}

/// An augmentation with the collection `items` holding `params`.
fn aug(id: &str, params: &str) -> AugmentationRow {
    AugmentationRow {
        artifact_id: id.into(),
        prompt: "Track tasks.".into(),
        params: params.into(),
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
    }
}

/// The row the old indexer makes for the file `rel` under `root`, with its slug.
fn index_row(cat: &Catalog, root: &Path, rel: &str) -> String {
    let reader = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_current_project(Arc::new(plain(root)))
        .build();
    let facts = super::old_row::OldRowFacts::read(&reader, &root.join(rel), rel, "repo").unwrap();
    let row = facts.new_row();
    artifact::insert_new(cat, &row).unwrap();
    artifact::ensure_slug(&cat.conn, &row.id).unwrap()
}

/// No text names `reindex` or any of `paths`.
fn assert_names_no_path(texts: &[String], paths: &[&Path]) {
    for msg in texts {
        assert!(!msg.contains("reindex"), "{msg}");
        for path in paths {
            for spelled in [
                path.display().to_string(),
                crate::util::fs::to_forward_slash(path),
            ] {
                assert!(!msg.contains(&spelled), "names a path: {msg}");
            }
        }
        assert!(!msg.contains("/tmp") && !msg.contains("/dev/shm"), "{msg}");
    }
}

/// A trigger that refuses every insert into `entry_cite`.
fn trip_cite_inserts(ctx: &ToolContext) {
    ctx.catalog
        .lock()
        .conn
        .execute_batch(
            "CREATE TRIGGER cite_tripwire BEFORE INSERT ON entry_cite
             BEGIN SELECT RAISE(ABORT, 'cite tripwire'); END;",
        )
        .unwrap();
}

/// Make the file at `path` read-only; `false` when this user can write it anyway (so a refused
/// write cannot be set up), the file then made writable again.
fn make_read_only(path: &Path) -> bool {
    let mut perms = std::fs::metadata(path).unwrap().permissions();
    perms.set_readonly(true);
    std::fs::set_permissions(path, perms).unwrap();
    if std::fs::OpenOptions::new().write(true).open(path).is_ok() {
        make_writable(path);
        return false;
    }
    true
}

#[allow(clippy::permissions_set_readonly_false)]
fn make_writable(path: &Path) {
    let mut perms = std::fs::metadata(path).unwrap().permissions();
    perms.set_readonly(false);
    std::fs::set_permissions(path, perms).unwrap();
}

/// R9, I-7: the section, its index row and the mark land in one file write, the row right after
/// the named line and the section before its anchor, stamped as the old allocator stamps it.
#[tokio::test]
async fn a_derived_append_writes_section_index_row_and_mark_in_one_file_write() {
    let (_tmp, root, ctx) = derived(&[(LEDGER, &plain_ledger())]);
    let mut args = section_args("First");
    args["index_row"] = json!("| {id} | First |");
    args["index_after_line"] = json!(SEPARATOR);

    let out = append(&ctx, args).await.unwrap();

    assert_eq!(take_file_writes(), 1, "one file write");
    assert_eq!(out["id"], json!("F-1"), "{out}");
    assert_eq!(out["section_written"], json!(true), "{out}");
    let text = read(&root.join(LEDGER));
    let today = chrono::Utc::now().format("%Y-%m-%d");
    assert_eq!(
        crate::librarian::catalog::dual_write::frontmatter_mark(&text, "F"),
        Some(1),
        "{text}"
    );
    assert!(
        text.contains(&format!("{SEPARATOR}\n| F-1 | First |\n")),
        "the row after the separator: {text}"
    );
    assert!(
        text.contains(&format!(
            "## F-1 — First\n\n**Valid:** dated {today}\n\nIt broke.\n\n## Archive"
        )),
        "the section before its anchor: {text}"
    );
    assert_eq!(
        count(&ctx, "entry_reservation"),
        0,
        "the derived arm reads and writes no reservation table"
    );
}

/// I-7: an append without a section reserves its id by the mark alone, one file write each; the
/// second sees the first's mark.
#[tokio::test]
async fn two_reserve_only_appends_get_two_ids_and_the_mark_holds_the_second() {
    let original = plain_ledger();
    let (_tmp, root, ctx) = derived(&[(LEDGER, &original)]);
    let reserve = json!({"id": "log", "id_prefix": "F"});

    let first = append(&ctx, reserve.clone()).await.unwrap();
    assert_eq!(take_file_writes(), 1);
    let second = append(&ctx, reserve).await.unwrap();
    assert_eq!(take_file_writes(), 1);

    assert_eq!(
        (&first["id"], &second["id"]),
        (&json!("F-1"), &json!("F-2"))
    );
    for out in [&first, &second] {
        assert_eq!(out["reserved"], json!(true), "{out}");
        assert_eq!(out["section_written"], json!(false), "{out}");
    }
    assert_eq!(
        read(&root.join(LEDGER)),
        crate::librarian::frontmatter::upsert_int_line(&original, "entry_high_water_F", 2).unwrap(),
        "the mark is the only change"
    );
}

/// The derived answer: the old prose answer's keys without `reserved_max` (no reservation table
/// is read) and without `artifact_id` (the key addresses the ledger), with `key` and `rel_path`.
#[tokio::test]
async fn the_derived_answer_has_body_and_frontmatter_inputs_and_no_reserved_max() {
    let (_tmp, _root, ctx) = derived(&[(
        LEDGER,
        &ledger_text(Some(5), "## F-2 — Two\n\nx\n\n## Archive\n"),
    )]);

    let out = append(&ctx, section_args("Six")).await.unwrap();

    let mut keys: Vec<&str> = out
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "body_max",
            "frontmatter_max",
            "id",
            "key",
            "next_step",
            "rel_path",
            "reserved",
            "section_written"
        ],
        "{out}"
    );
    assert_eq!(out["id"], json!("F-6"));
    assert_eq!(out["body_max"], json!(2));
    assert_eq!(out["frontmatter_max"], json!(5));
    assert_eq!(out["key"], json!("log"));
    assert_eq!(out["rel_path"], json!(LEDGER));
    assert_eq!(out["reserved"], json!(false));
    let step = out["next_step"].as_str().unwrap();
    assert!(
        step.starts_with(
            "Wrote F-6 and recorded the ledger's high-water mark, in one file write. The heading \
             is `## F-6 — <title>`"
        ),
        "the old arm's text: {step}"
    );
    assert!(
        step.contains(
            "The committed frontmatter mark (5) alone accounts for this id — it leads the live \
             body (2)."
        ) && !step.contains("reservation table"),
        "{step}"
    );
}

/// O-2: a retry whose response was lost finds its section and writes nothing: the file's bytes and
/// the old catalog stay as they are.
#[tokio::test]
async fn an_adopted_retry_writes_nothing() {
    let (_tmp, root, ctx) = derived(&[(LEDGER, &plain_ledger()), (CONVENTIONS, CONVENTIONS_TEXT)]);
    let args = with_cites(section_args("Lost"), &[CONVENTIONS]);
    let first = append(&ctx, args.clone()).await.unwrap();
    assert_eq!(first["id"], json!("F-1"));
    let bytes = std::fs::read(root.join(LEDGER)).unwrap();
    let snapshot = catalog_snapshot(&ctx, &root);
    take_file_writes();

    let retry = append(&ctx, args).await.unwrap();

    assert_eq!(retry["id"], json!("F-1"), "{retry}");
    assert_eq!(retry["adopted"], json!(true), "{retry}");
    assert!(
        retry["next_step"]
            .as_str()
            .unwrap()
            .starts_with("F-1 was already in the file"),
        "{retry}"
    );
    assert_eq!(take_file_writes(), 0, "no file write");
    assert_eq!(std::fs::read(root.join(LEDGER)).unwrap(), bytes);
    assert_eq!(catalog_snapshot(&ctx, &root), snapshot);
}

/// R17: every refusal that needs no row runs before anything is written.
#[tokio::test]
async fn the_refusals_before_any_write_leave_the_file_unchanged() {
    let (_tmp, root, ctx) = derived(&[(LEDGER, &plain_ledger()), (CONVENTIONS, CONVENTIONS_TEXT)]);
    let before = std::fs::read(root.join(LEDGER)).unwrap();
    let snapshot = catalog_snapshot(&ctx, &root);
    let mut prefix_r = section_args("x");
    prefix_r["id_prefix"] = json!("R");
    let mut uncitable = section_args("x");
    uncitable["id_prefix"] = json!("FOUR");
    let mut no_anchor = section_args("x");
    no_anchor["anchor_heading"] = json!("## Nowhere");
    let mut malformed = section_args("x");
    malformed["body"] = json!("**Valid:** dated soon\n\nx");
    let cases = [
        (
            "undeclared prefix",
            prefix_r,
            "allocate_entry_id: `R` is not declared by this ledger",
        ),
        ("uncitable prefix", uncitable, "`FOUR` cannot be cited"),
        (
            "missing anchor",
            no_anchor,
            "cannot place F-1 before `## Nowhere`",
        ),
        (
            "partial section trio",
            json!({"id": "log", "id_prefix": "F", "title": "t", "body": "b"}),
            "missing: anchor_heading",
        ),
        (
            "index_after_line alone",
            json!({"id": "log", "id_prefix": "F", "index_after_line": SEPARATOR}),
            "was passed with no `index_row`",
        ),
        ("malformed validity", malformed, "YYYY-MM-DD"),
        (
            "entry without a collection",
            json!({"id": "log", "id_prefix": "F", "entry": {"a": 1}}),
            "cannot be stored without an `entry_collection`",
        ),
        (
            "cites without a section",
            json!({"id": "log", "id_prefix": "F", "cites": [CONVENTIONS]}),
            "needs `title`, `body` and `anchor_heading` with it",
        ),
    ];
    for (label, args, wanted) in cases {
        let msg = refusal(append(&ctx, args).await);
        assert!(msg.contains(wanted), "{label}: {msg}");
        assert_eq!(
            std::fs::read(root.join(LEDGER)).unwrap(),
            before,
            "{label}: the file"
        );
        assert_eq!(take_file_writes(), 0, "{label}: no file write");
        assert_eq!(
            catalog_snapshot(&ctx, &root),
            snapshot,
            "{label}: the catalog"
        );
    }
}

/// R23: a 16-hex id of a document the index holds (here one with no old row) is cited as its key,
/// and the `entry_cite` row stores the id as given.
#[tokio::test]
async fn a_hex_cite_of_a_document_the_index_holds_renders_its_key() {
    let (_tmp, root, ctx) = derived(&[(LEDGER, &plain_ledger()), (CONVENTIONS, CONVENTIONS_TEXT)]);
    let hex = id_at(&root, CONVENTIONS);

    let out = append(&ctx, with_cites(section_args("Cited"), &[&hex]))
        .await
        .unwrap();

    assert_eq!(out["cites"], json!(["[[conventions]]"]), "{out}");
    assert!(
        read(&root.join(LEDGER)).contains("It broke.\n\n**Cites:** [[conventions]]\n\n## Archive"),
        "the cites line closes the section"
    );
    assert_eq!(cite_rows(&ctx), rows_of(&[("F-1", &hex)]));
    assert!(
        artifact::get(&ctx.catalog.lock(), &id_at(&root, LEDGER))
            .unwrap()
            .is_some(),
        "a call with cites rows the ledger through ensure_old_row"
    );
    assert!(
        artifact::get(&ctx.catalog.lock(), &hex).unwrap().is_none(),
        "the cited document gets no row"
    );
}

/// R23: an id only the old catalog holds (a document of another repository) resolves through its
/// row, rendered as the old arm renders it.
#[tokio::test]
async fn a_hex_cite_only_the_old_catalog_holds_resolves_through_its_row() {
    let (tmp, root) = opted_in(&[(LEDGER, &plain_ledger())]);
    let sibling = std::fs::canonicalize(tmp.path()).unwrap().join("sibling");
    committed_checkout(
        &sibling,
        &[
            (".codescout/repo.toml", "name = \"sibling\"\n"),
            ("docs/far.md", "# Far\n"),
        ],
    );
    let far = artifact::TestArtifactRowBuilder::new(&id_at(&sibling, "docs/far.md"))
        .with_abs_path(sibling.join("docs/far.md"))
        .build();
    let ctx = derived_ctx(plain(&root), std::slice::from_ref(&far));

    let out = append(&ctx, with_cites(section_args("Far"), &[&far.id]))
        .await
        .unwrap();

    assert_eq!(out["cites"], json!(["[[sibling/far]]"]), "{out}");
    assert_eq!(
        cites_line(&read(&root.join(LEDGER))),
        "**Cites:** [[sibling/far]]"
    );
    assert_eq!(cite_rows(&ctx), rows_of(&[("F-1", &far.id)]));
}

/// R23: a path cite is the exact path or the unique `/`-suffix of one document of the index,
/// byte-exact; its `dst_ref` is the document's old id.
#[tokio::test]
async fn a_path_cite_resolves_over_the_index_by_exact_path_or_unique_suffix() {
    let (_tmp, root, ctx) = derived(&[
        (LEDGER, &plain_ledger()),
        (CONVENTIONS, CONVENTIONS_TEXT),
        (BETA, BETA_TEXT),
    ]);

    let out = append(
        &ctx,
        with_cites(section_args("Paths"), &[CONVENTIONS, "specs/beta.md"]),
    )
    .await
    .unwrap();

    assert_eq!(
        out["cites"],
        json!(["[[conventions]]", "[[beta]]"]),
        "{out}"
    );
    let conventions = id_at(&root, CONVENTIONS);
    let beta = id_at(&root, BETA);
    let mut wanted = rows_of(&[("F-1", &conventions), ("F-1", &beta)]);
    wanted.sort();
    assert_eq!(cite_rows(&ctx), wanted);

    // Byte-exact: another case names nothing.
    let msg = refusal(
        append(
            &ctx,
            with_cites(section_args("Case"), &["docs/Conventions.md"]),
        )
        .await,
    );
    assert!(msg.contains("did not resolve"), "{msg}");
}

#[tokio::test]
async fn an_ambiguous_path_cite_is_refused_with_the_old_text() {
    let (_tmp, root, ctx) = derived(&[
        (LEDGER, &plain_ledger()),
        ("docs/a/plan.md", "# A\n"),
        ("docs/b/plan.md", "# B\n"),
    ]);
    let before = std::fs::read(root.join(LEDGER)).unwrap();

    let msg = refusal(append(&ctx, with_cites(section_args("Plan"), &["plan.md"])).await);

    assert_eq!(
        msg,
        "append_entry: cite `plan.md` is ambiguous (2 artifacts match)"
    );
    assert_eq!(std::fs::read(root.join(LEDGER)).unwrap(), before);
    assert_eq!(take_file_writes(), 0);
}

/// R23: `<slug>:<local>` resolves through the params ledger's row in the old catalog, as the old
/// arm resolves it, and is cited as `[[key:TOKEN]]`.
#[tokio::test]
async fn a_slug_local_cite_resolves_through_the_params_row_as_today() {
    let (_tmp, root, ctx) = derived(&[(LEDGER, &plain_ledger()), (TASKS, &tasks_text(false))]);
    let slug = {
        let cat = ctx.catalog.lock();
        let slug = index_row(&cat, &root, TASKS);
        augmentation::upsert(
            &cat,
            &aug(&id_at(&root, TASKS), r#"{"items":[{"id":"T-1"}]}"#),
        )
        .unwrap();
        slug
    };
    let entry = format!("{slug}:T-1");

    let out = append(&ctx, with_cites(section_args("Entry"), &[&entry]))
        .await
        .unwrap();

    assert_eq!(out["cites"], json!(["[[tasks:T-1]]"]), "{out}");
    assert_eq!(cite_rows(&ctx), rows_of(&[("F-1", &entry)]));

    let missing = format!("{slug}:T-9");
    let msg = refusal(append(&ctx, with_cites(section_args("Missing"), &[&missing])).await);
    assert_eq!(
        msg,
        format!("append_entry: cite `{missing}` — no such entry (slug or local id not found)")
    );
}

/// R23: a document of the index with no key has no citation that names it: refused by path and by
/// id, before anything is written.
#[tokio::test]
async fn a_cite_of_a_keyless_document_is_refused_before_any_write() {
    let (_tmp, root, ctx) = derived(&[(LEDGER, &plain_ledger()), ("docs/Bad_Name.md", "# Bad\n")]);
    let before = std::fs::read(root.join(LEDGER)).unwrap();
    let hex = id_at(&root, "docs/Bad_Name.md");

    for cite in ["docs/Bad_Name.md", hex.as_str()] {
        let msg = refusal(append(&ctx, with_cites(section_args("Bad"), &[cite])).await);
        assert!(
            msg.contains("cite refused: `docs/Bad_Name.md` has no key"),
            "{cite}: {msg}"
        );
        assert_eq!(std::fs::read(root.join(LEDGER)).unwrap(), before, "{cite}");
    }
    assert_eq!(take_file_writes(), 0);
    assert_eq!(count(&ctx, "artifact"), 0);
}

#[tokio::test]
async fn an_unresolvable_cite_is_refused_with_the_old_text_and_hint() {
    let (_tmp, root, ctx) = derived(&[(LEDGER, &plain_ledger())]);
    let before = std::fs::read(root.join(LEDGER)).unwrap();

    for cite in ["docs/nothing.md", "0123456789abcdef"] {
        let msg = refusal(append(&ctx, with_cites(section_args("None"), &[cite])).await);
        assert_eq!(
            msg,
            format!(
                "append_entry: cite `{cite}` did not resolve (hint: Use a 16-hex artifact id, a \
                 `<slug>:<local>` entry id, or a unique rel_path.)"
            )
        );
    }
    assert_eq!(std::fs::read(root.join(LEDGER)).unwrap(), before);
}

/// One arm of [`cites_render_as_the_old_arm_renders_them`]: an opted-in checkout whose old catalog
/// holds the row the indexer makes for each file (and for a document of a named sibling
/// repository), the params ledger augmented; the session writes through the old arm when
/// `writes_off`. Returns the temp dir, the root, the context, and the cites: the hex id of
/// `conventions`, the sibling document's id, a path suffix of `beta`, and an entry of `tasks`.
fn cite_arm(writes_off: bool) -> (tempfile::TempDir, PathBuf, ToolContext, [String; 4]) {
    let tasks = tasks_text(false);
    let files = [
        (LEDGER, plain_ledger()),
        (CONVENTIONS, CONVENTIONS_TEXT.to_string()),
        (BETA, BETA_TEXT.to_string()),
        (TASKS, tasks),
    ];
    let borrowed: Vec<(&str, &str)> = files.iter().map(|(r, t)| (*r, t.as_str())).collect();
    let (tmp, root) = opted_in(&borrowed);
    let sibling = std::fs::canonicalize(tmp.path()).unwrap().join("sibling");
    committed_checkout(
        &sibling,
        &[
            (".codescout/repo.toml", "name = \"sibling\"\n"),
            ("docs/far.md", "# Far\n"),
        ],
    );
    let cat = Catalog::open_in_memory().unwrap();
    let mut slug = String::new();
    for (rel, _) in &files {
        let s = index_row(&cat, &root, rel);
        if *rel == TASKS {
            slug = s;
        }
    }
    index_row(&cat, &sibling, "docs/far.md");
    augmentation::upsert(
        &cat,
        &aug(&id_at(&root, TASKS), r#"{"items":[{"id":"T-1"}]}"#),
    )
    .unwrap();
    let mut builder = TestToolContextBuilder::new(cat)
        .with_root(Root {
            name: "r".into(),
            path: root.clone(),
        })
        .with_current_project(Arc::new(plain(&root)))
        .with_derived_reads();
    if writes_off {
        builder = builder.with_derived_writes_off();
    }
    let ctx = builder.build();
    assert_eq!(
        super::derived_writes_open(&ctx).unwrap().is_some(),
        !writes_off,
        "precondition: the arm"
    );
    let cites = [
        id_at(&root, CONVENTIONS),
        id_at(&sibling, "docs/far.md"),
        "specs/beta.md".to_string(),
        format!("{slug}:T-1"),
    ];
    (tmp, root, ctx, cites)
}

/// R23: on a checkout whose rows are all there, each accepted cite form gives the same `**Cites:**`
/// line and the same `entry_cite.dst_ref` on both arms.
#[tokio::test]
async fn cites_render_as_the_old_arm_renders_them() {
    let mut seen = Vec::new();
    for writes_off in [true, false] {
        let (_tmp, root, ctx, cites) = cite_arm(writes_off);
        let refs: Vec<&str> = cites.iter().map(String::as_str).collect();
        let out = append(&ctx, with_cites(section_args("Cites"), &refs))
            .await
            .unwrap_or_else(|e| panic!("writes_off={writes_off}: {e:#}"));
        let line = cites_line(&read(&root.join(LEDGER)));
        // Each arm's ids are the hashes of its own paths: label them by the cite they came from.
        let label = |dst: &str| -> String {
            match dst {
                d if d == cites[0] => "<conventions hex>".to_string(),
                d if d == cites[1] => "<far hex>".to_string(),
                d if d == id_at(&root, BETA) => "<beta id>".to_string(),
                d if d == cites[3] => "<tasks entry>".to_string(),
                other => other.to_string(),
            }
        };
        let mut dst: Vec<String> = cite_rows(&ctx)
            .into_iter()
            .map(|(local, dst, origin)| format!("{local} {} {origin}", label(&dst)))
            .collect();
        dst.sort();
        seen.push((line, out["cites"].clone(), dst));
    }
    assert_eq!(
        seen[0].0,
        "**Cites:** [[conventions]], [[sibling/far]], [[beta]], [[tasks:T-1]]"
    );
    assert_eq!(seen[0], seen[1], "the old arm, then the derived arm");
}

/// R23: the `entry_cite` rows follow the file write: a write that fails leaves none, and a
/// write that lands gives the rows of the entry it defines.
#[tokio::test]
async fn entry_cite_rows_are_written_after_the_file() {
    let (_tmp, root, ctx) = derived(&[(LEDGER, &plain_ledger()), (CONVENTIONS, CONVENTIONS_TEXT)]);
    let path = root.join(LEDGER);
    let before = std::fs::read(&path).unwrap();
    let args = with_cites(section_args("Order"), &[CONVENTIONS]);

    if make_read_only(&path) {
        let msg = refusal(append(&ctx, args.clone()).await);
        assert!(msg.contains("cannot record the high-water mark"), "{msg}");
        assert!(cite_rows(&ctx).is_empty(), "no row before the file");
        assert_eq!(std::fs::read(&path).unwrap(), before);
        make_writable(&path);
    } else {
        eprintln!("the failed-write case skipped: a read-only file does not bind this user");
    }

    append(&ctx, args).await.unwrap();
    assert!(read(&path).contains("## F-1 — Order"));
    assert_eq!(
        cite_rows(&ctx),
        rows_of(&[("F-1", &id_at(&root, CONVENTIONS))])
    );
}

/// R17: a row write that fails after the file write puts the ledger back and says so; the row
/// `ensure_old_row` made stays (it names a file that exists).
#[tokio::test]
async fn a_failed_row_write_restores_the_ledger() {
    let (_tmp, root, ctx) = derived(&[(LEDGER, &plain_ledger()), (CONVENTIONS, CONVENTIONS_TEXT)]);
    trip_cite_inserts(&ctx);
    let before = std::fs::read(root.join(LEDGER)).unwrap();

    let msg = refusal(append(&ctx, with_cites(section_args("Trip"), &[CONVENTIONS])).await);

    assert_eq!(take_file_writes(), 1, "the ledger was written");
    assert_eq!(
        std::fs::read(root.join(LEDGER)).unwrap(),
        before,
        "and put back"
    );
    assert!(
        msg.contains("append_entry: the catalog write failed after ")
            && msg.contains("[[log]]")
            && msg.contains("cite tripwire")
            && msg.contains("The document was put back as it was."),
        "{msg}"
    );
    assert!(cite_rows(&ctx).is_empty());
    assert!(artifact::get(&ctx.catalog.lock(), &id_at(&root, LEDGER))
        .unwrap()
        .is_some());
}

/// M-12, R1: a broken index refuses the append and nothing is written.
#[tokio::test]
async fn a_broken_index_refuses_and_writes_nothing() {
    let (_tmp, root, ctx) = derived(&[(LEDGER, &plain_ledger())]);
    break_derived_index(&root);
    let before = std::fs::read(root.join(LEDGER)).unwrap();

    for args in [
        section_args("Broken"),
        json!({"id": "log", "id_prefix": "F"}),
    ] {
        let msg = refusal(append(&ctx, args).await);
        assert!(msg.contains(BROKEN_INDEX_REFUSAL), "{msg}");
    }
    assert_eq!(std::fs::read(root.join(LEDGER)).unwrap(), before);
    assert_eq!(take_file_writes(), 0);
    assert_eq!(count(&ctx, "artifact"), 0);
}

/// R3, R9: a linked worktree allocates from its own file; the main checkout's file is untouched.
#[tokio::test]
async fn a_worktree_ledger_allocates_from_its_own_file() {
    let (_tmp, main, wt, project) = linked_worktree(&[(LEDGER, &plain_ledger())]);
    std::fs::write(
        wt.join(LEDGER),
        ledger_text(Some(3), "## F-3 — Three\n\nx\n\n## Archive\n"),
    )
    .unwrap();
    let main_before = std::fs::read(main.join(LEDGER)).unwrap();
    let ctx = derived_ctx(project, &[]);

    let out = append(&ctx, section_args("Four")).await.unwrap();

    assert_eq!(out["id"], json!("F-4"), "{out}");
    assert_eq!(out["rel_path"], json!(LEDGER), "{out}");
    assert!(read(&wt.join(LEDGER)).contains("## F-4 — Four"));
    assert_eq!(std::fs::read(main.join(LEDGER)).unwrap(), main_before);
}

/// A cite-less append from a linked worktree to a ledger the main checkout has a row for, with
/// `args`: the main checkout's catalog stays as it was, and nothing is forked (no row at the
/// worktree path, no `worktree_fork` event, no `worktree_of` link).
async fn assert_a_worktree_append_forks_nothing(args: Value) {
    let (_tmp, main, wt, project) = linked_worktree(&[(LEDGER, &plain_ledger())]);
    let main_row = artifact::TestArtifactRowBuilder::new(&id_at(&main, LEDGER))
        .with_abs_path(main.join(LEDGER))
        .with_kind("tracker")
        .build();
    let ctx = derived_ctx(project, std::slice::from_ref(&main_row));
    let snapshot = catalog_snapshot(&ctx, &main);

    let out = append(&ctx, args.clone()).await.unwrap();

    assert_eq!(out["id"], json!("F-1"), "{args}: {out}");
    assert!(
        read(&wt.join(LEDGER)).contains("entry_high_water_F: 1"),
        "{args}"
    );
    assert_eq!(
        catalog_snapshot(&ctx, &main),
        snapshot,
        "{args}: nothing forked"
    );
    assert!(
        artifact::get(&ctx.catalog.lock(), &id_at(&wt, LEDGER))
            .unwrap()
            .is_none(),
        "{args}: no row at the worktree path"
    );
    assert_eq!(count(&ctx, "events"), 0, "{args}: no worktree_fork event");
    assert_eq!(
        count(&ctx, "artifact_link"),
        0,
        "{args}: no worktree_of link"
    );
}

/// R3, operator decision I-1: a cite-less prose append in a linked worktree writes its own file
/// and forks nothing, though the main checkout has a row for the ledger.
#[tokio::test]
async fn a_cite_less_append_in_a_worktree_forks_nothing() {
    assert_a_worktree_append_forks_nothing(section_args("Quiet")).await;
}

/// The same for a reserve-only append (I-7): the mark alone, and no fork.
#[tokio::test]
async fn a_reserve_only_append_in_a_worktree_forks_nothing() {
    assert_a_worktree_append_forks_nothing(json!({"id": "log", "id_prefix": "F"})).await;
}

/// A cite-less append to a ledger the old catalog has no row for inserts none: the catalog holds
/// no state of the call.
#[tokio::test]
async fn a_cite_less_append_to_a_ledger_with_no_row_inserts_none() {
    let (_tmp, root, ctx) = derived(&[(LEDGER, &plain_ledger())]);

    append(&ctx, section_args("Quiet")).await.unwrap();
    append(&ctx, json!({"id": "log", "id_prefix": "F"}))
        .await
        .unwrap();

    assert!(read(&root.join(LEDGER)).contains("## F-1 — Quiet"));
    assert_eq!(count(&ctx, "artifact"), 0, "no row inserted");
}

/// A cite-less append keeps a row already at the ledger's path in step with the file it wrote.
#[tokio::test]
async fn a_cite_less_append_refreshes_the_row_at_the_ledgers_path() {
    let (_tmp, root) = opted_in(&[(LEDGER, &plain_ledger())]);
    let row = artifact::TestArtifactRowBuilder::new(&id_at(&root, LEDGER))
        .with_abs_path(root.join(LEDGER))
        .with_kind("tracker")
        .with_file_sha256("stale")
        .build();
    let ctx = derived_ctx(plain(&root), std::slice::from_ref(&row));

    append(&ctx, section_args("Quiet")).await.unwrap();

    let refreshed = artifact::get(&ctx.catalog.lock(), &row.id)
        .unwrap()
        .expect("the row stays");
    assert_eq!(
        refreshed.file_sha256,
        crate::librarian::util::sha_of_bytes(&std::fs::read(root.join(LEDGER)).unwrap()),
        "the row describes the file as written"
    );
    assert_eq!(count(&ctx, "artifact"), 1);
}

/// A second linked worktree `feat2` of the main checkout `main`, and its session's project.
fn second_worktree(main: &Path) -> (PathBuf, CurrentProject) {
    let wt = main.join(".worktrees/feat2");
    git(
        main,
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            "feat2",
            wt.to_str().unwrap(),
        ],
    );
    let wt = std::fs::canonicalize(&wt).unwrap();
    let project = crate::librarian::current_project::resolve(
        &wt,
        &crate::librarian::workspace::WorkspaceConfig::default(),
    )
    .unwrap();
    (wt, project)
}

/// Commit the ledger in the checkout `root`.
fn commit_ledger(root: &Path) {
    git(root, &["add", "--", LEDGER]);
    git(
        root,
        &[
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@example.invalid",
            "commit",
            "--quiet",
            "-m",
            "entry",
        ],
    );
}

/// Two worktrees of one opted-in repository that each append one entry to the ledger, before
/// `anchors[0]` and `anchors[1]`; each commits. Returns the temp dir and the first worktree with its
/// project, after `git merge feat2` there: its exit code and output.
async fn two_worktrees_appending_at(
    body: &str,
    anchors: [&str; 2],
) -> (tempfile::TempDir, PathBuf, CurrentProject, i32, String) {
    let (tmp, main, wt1, p1) = linked_worktree(&[(LEDGER, &ledger_text(None, body))]);
    let (wt2, p2) = second_worktree(&main);
    for ((wt, project), (anchor, title)) in [(&wt1, &p1), (&wt2, &p2)]
        .into_iter()
        .zip(anchors.into_iter().zip(["From one", "From two"]))
    {
        let ctx = derived_ctx(project.clone(), &[]);
        let mut args = section_args(title);
        args["anchor_heading"] = json!(anchor);
        let out = append(&ctx, args).await.unwrap();
        assert_eq!(
            out["id"],
            json!("F-1"),
            "each worktree allocates from its own file"
        );
        commit_ledger(wt);
    }
    let (code, output) = git_exit(
        &wt1,
        &[
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@example.invalid",
            "merge",
            "--no-edit",
            "feat2",
        ],
    );
    (tmp, wt1, p1, code, output)
}

/// R22: two worktrees that allocate one id at one anchor conflict when their branches merge.
#[tokio::test]
async fn two_worktrees_that_allocate_one_id_at_one_anchor_conflict_at_merge() {
    let (_tmp, wt1, _p1, code, output) =
        two_worktrees_appending_at(BODY, ["## Archive", "## Archive"]).await;
    assert_ne!(code, 0, "the merge stops: {output}");
    assert!(
        output.contains("CONFLICT") && output.contains(LEDGER),
        "{output}"
    );
    assert!(read(&wt1.join(LEDGER)).contains("<<<<<<<"));
}

/// R22, M-5: at two anchors the two entries merge into two definers of one token, which doctor
/// reports as `entry_defined_twice`.
#[tokio::test]
async fn two_worktrees_that_allocate_one_id_at_two_anchors_merge_and_doctor_reports_entry_defined_twice(
) {
    let body = "## Recent\n\nRecent things.\n\n## Middle\n\nLine 1.\nLine 2.\nLine 3.\n\n\
                ## Archive\n\nOld things.\n";
    let (_tmp, wt1, p1, code, output) =
        two_worktrees_appending_at(body, ["## Middle", "## Archive"]).await;
    assert_eq!(code, 0, "the merge is clean: {output}");
    let text = read(&wt1.join(LEDGER));
    assert!(
        text.contains("## F-1 — From one") && text.contains("## F-1 — From two"),
        "{text}"
    );

    let ctx = derived_ctx(p1, &[]);
    let report = super::doctor::call(&ctx, json!({})).await.unwrap();
    let found: Vec<&Value> = report["violations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v["check"] == json!("entry_defined_twice"))
        .collect();
    assert_eq!(found.len(), 1, "{report:#}");
    assert!(
        found[0]["detail"].as_str().unwrap().contains("F-1"),
        "{report:#}"
    );
}

/// R21: a params append in the main checkout runs the old catalog's allocator on the row at the
/// ledger's path; the answer names the ledger by key.
#[tokio::test]
async fn a_params_append_on_the_main_checkout_runs_the_params_allocator_on_the_row_at_its_path() {
    let (_tmp, root) = opted_in(&[(TASKS, &tasks_text(false))]);
    let id = id_at(&root, TASKS);
    let row = artifact::TestArtifactRowBuilder::new(&id)
        .with_abs_path(root.join(TASKS))
        .with_kind("tracker")
        .build();
    let ctx = derived_ctx(plain(&root), std::slice::from_ref(&row));
    augmentation::upsert(&ctx.catalog.lock(), &aug(&id, r#"{"items":[]}"#)).unwrap();

    let out = append(&ctx, params_args("One")).await.unwrap();

    assert_eq!(out["id"], json!("T-1"), "{out}");
    assert_eq!(out["section_written"], json!(true), "{out}");
    assert_eq!(out["key"], json!("tasks"), "{out}");
    assert_eq!(out["rel_path"], json!(TASKS), "{out}");
    assert!(out.get("artifact_id").is_none(), "{out}");
    let params = augmentation::get(&ctx.catalog.lock(), &id)
        .unwrap()
        .unwrap()
        .params;
    assert!(params.contains(r#""id":"T-1""#), "{params}");
    assert!(read(&root.join(TASKS)).contains("## T-1 — One"));
    assert_eq!(count(&ctx, "artifact"), 1, "no other row");
}

/// R21: a declared tracker with no row gets its row and its augmentation from the committed
/// sidecar through `ensure_old_row`, and the append runs on it.
#[tokio::test]
async fn a_params_append_on_a_declared_tracker_with_no_row_gets_its_augmentation_from_ensure_old_row(
) {
    let (_tmp, root) = opted_in(&[
        (TASKS, &tasks_text(true)),
        (SIDECAR, "prompt: Track tasks.\nentry_collection: items\n"),
    ]);
    let ctx = derived_ctx(plain(&root), &[]);

    let out = append(&ctx, params_args("One")).await.unwrap();

    assert_eq!(out["id"], json!("T-1"), "{out}");
    let aug = augmentation::get(&ctx.catalog.lock(), &id_at(&root, TASKS))
        .unwrap()
        .expect("the sidecar's augmentation is on the row");
    assert_eq!(aug.prompt, "Track tasks.");
    assert!(aug.params.contains(r#""id":"T-1""#), "{}", aug.params);
}

#[tokio::test]
async fn a_params_append_without_an_augmentation_refuses_naming_rel_path_with_the_augment_hint() {
    let (tmp, root) = opted_in(&[(TASKS, &tasks_text(false))]);
    let ctx = derived_ctx(plain(&root), &[]);
    let before = std::fs::read(root.join(TASKS)).unwrap();

    let err = append(&ctx, params_args("One")).await.unwrap_err();

    let refusal = err
        .downcast::<LibrarianRecoverableError>()
        .expect("a recoverable refusal");
    assert!(
        refusal.message.contains(&format!("`{TASKS}`")),
        "{}",
        refusal.message
    );
    assert_eq!(
        refusal.hint.as_deref(),
        Some(
            "Give it one: doc(action=\"augment\", id=\"tasks\", augment={\"prompt\": \"…\", \
             \"entry_collection\": \"…\"}), or declare a committed sidecar with \
             expects_augmentation: <path>.yaml. Nothing has been written."
        )
    );
    assert_eq!(std::fs::read(root.join(TASKS)).unwrap(), before);
    assert_names_no_path(&[refusal.message], &[tmp.path(), &root]);
}

/// R16, R21: params live in the old catalog and are applied only from the main checkout.
#[tokio::test]
async fn a_params_append_in_a_worktree_refuses_naming_the_main_checkout() {
    let (_tmp, main, wt, project) = linked_worktree(&[(TASKS, &tasks_text(false))]);
    let main_id = id_at(&main, TASKS);
    let main_row = artifact::TestArtifactRowBuilder::new(&main_id)
        .with_abs_path(main.join(TASKS))
        .with_kind("tracker")
        .build();
    let ctx = derived_ctx(project, std::slice::from_ref(&main_row));
    augmentation::upsert(&ctx.catalog.lock(), &aug(&main_id, r#"{"items":[]}"#)).unwrap();
    let (main_before, wt_before) = (
        std::fs::read(main.join(TASKS)).unwrap(),
        std::fs::read(wt.join(TASKS)).unwrap(),
    );
    let snapshot = catalog_snapshot(&ctx, &main);

    let msg = refusal(append(&ctx, params_args("One")).await);

    assert_eq!(
        msg,
        format!(
            "doc(action=\"append_entry\") on `{TASKS}` from a linked worktree cannot apply a \
             params entry: it is kept in the old catalog and applied only from the main checkout \
             (hint: Run it in the main checkout. Nothing has been written.)"
        )
    );
    assert_eq!(std::fs::read(main.join(TASKS)).unwrap(), main_before);
    assert_eq!(std::fs::read(wt.join(TASKS)).unwrap(), wt_before);
    assert_eq!(catalog_snapshot(&ctx, &main), snapshot, "nothing forked");
}

/// E4a-R10: no refusal of the derived append names an absolute path or `reindex`. The cases that
/// need a symbolic link or a directory mode are in
/// [`refusals_through_links_and_modes_name_no_absolute_path`] (unix only).
#[tokio::test]
async fn refusals_name_no_absolute_path() {
    let (tmp, root, ctx) = derived(&[
        (LEDGER, &plain_ledger()),
        ("docs/a/plan.md", "# A\n"),
        ("docs/b/plan.md", "# B\n"),
        ("docs/Bad_Name.md", "# Bad\n"),
        (CONVENTIONS, CONVENTIONS_TEXT),
        (TASKS, &tasks_text(false)),
    ]);
    let mut texts = Vec::new();
    let mut prefix_r = section_args("x");
    prefix_r["id_prefix"] = json!("R");
    let mut no_anchor = section_args("x");
    no_anchor["anchor_heading"] = json!("## Nowhere");
    for args in [
        prefix_r,
        no_anchor,
        with_cites(section_args("x"), &["plan.md"]),
        with_cites(section_args("x"), &["docs/nothing.md"]),
        with_cites(section_args("x"), &["docs/Bad_Name.md"]),
        params_args("x"),
    ] {
        texts.push(refusal(append(&ctx, args).await));
    }
    // A file write that fails.
    let path = root.join(LEDGER);
    if make_read_only(&path) {
        texts.push(refusal(append(&ctx, section_args("x")).await));
        make_writable(&path);
    }
    // A row write that fails after the file write.
    trip_cite_inserts(&ctx);
    texts.push(refusal(
        append(&ctx, with_cites(section_args("x"), &[CONVENTIONS])).await,
    ));
    // A broken index.
    break_derived_index(&root);
    texts.push(refusal(append(&ctx, section_args("x")).await));
    // A params append from a worktree.
    let (wt_tmp, main, wt, project) = linked_worktree(&[(TASKS, &tasks_text(false))]);
    let wt_ctx = derived_ctx(project, &[]);
    texts.push(refusal(append(&wt_ctx, params_args("x")).await));

    assert!(texts.len() >= 9, "{texts:#?}");
    assert_names_no_path(&texts, &[tmp.path(), &root, wt_tmp.path(), &main, &wt]);
}

/// [`refusals_name_no_absolute_path`] for the cases a unix file system sets up: a ledger that is a
/// symbolic link, and a ledger whose directory this user cannot write to.
#[cfg(unix)]
#[tokio::test]
async fn refusals_through_links_and_modes_name_no_absolute_path() {
    use std::os::unix::fs::PermissionsExt;
    let (tmp, root, ctx) = derived(&[(LEDGER, &plain_ledger())]);
    let mut texts = Vec::new();

    // A ledger whose directory cannot be written: the replace needs the directory.
    let dir = root.join("docs/trackers");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    let probe = std::fs::File::create(dir.join("probe")).is_ok();
    if probe {
        let _ = std::fs::remove_file(dir.join("probe"));
        eprintln!(
            "the unwritable-directory case skipped: a directory's mode does not bind this user"
        );
    } else {
        texts.push(refusal(append(&ctx, section_args("x")).await));
    }
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();

    // A ledger that is a link to a file outside the repository.
    let outside = tmp.path().join("outside.md");
    std::fs::write(&outside, plain_ledger()).unwrap();
    std::fs::remove_file(root.join(LEDGER)).unwrap();
    std::os::unix::fs::symlink(&outside, root.join(LEDGER)).unwrap();
    texts.push(refusal(append(&ctx, section_args("x")).await));

    assert_eq!(texts.len(), if probe { 1 } else { 2 });
    assert_names_no_path(&texts, &[tmp.path(), &root, &outside]);
}

/// A checkout that has not opted in, and an opted-in one with the rollback switch set, append as
/// the old arm did: a prose entry with a cite and an index row, a reserve-only id, a params entry.
/// The two legs write alike (files and catalogs) and differ only in how the answer names the
/// ledger. A linked worktree with the switch set is refused by the old arm, as before.
#[tokio::test]
async fn a_checkout_that_has_not_opted_in_writes_exactly_as_before() {
    let ledger = plain_ledger();
    let tasks = tasks_text(false);
    let [not_opted, switch, worktree] = old_arm_legs(&[
        (LEDGER, &ledger),
        (CONVENTIONS, CONVENTIONS_TEXT),
        (TASKS, &tasks),
    ]);
    let naming = ["abs_path", "rel_path", "key", "artifact_id"];

    let mut written = Vec::new();
    let mut substance = Vec::new();
    for leg in [&not_opted, &switch] {
        let (label, root, ctx) = (leg.label, &leg.root, &leg.ctx);
        let opted = !std::ptr::eq(leg, &not_opted);
        augmentation::upsert(
            &ctx.catalog.lock(),
            &aug(&id_at(root, TASKS), r#"{"items":[]}"#),
        )
        .unwrap();
        let mut prose = with_cites(section_args("First"), &[CONVENTIONS]);
        prose["index_row"] = json!("| {id} | First |");
        prose["index_after_line"] = json!(SEPARATOR);
        let calls = [
            (prose, LEDGER, "log"),
            (json!({"id": "log", "id_prefix": "F"}), LEDGER, "log"),
            (params_args("One"), TASKS, "tasks"),
        ];
        let mut answers = Vec::new();
        for (args, rel, key) in calls {
            let out = append(ctx, args)
                .await
                .unwrap_or_else(|e| panic!("{label} {rel}: {e:#}"));
            let expected_names = if opted {
                json!({"key": key, "rel_path": rel})
            } else {
                json!({
                    "artifact_id": id_at(root, rel),
                    "abs_path": crate::util::fs::to_forward_slash(&root.join(rel)),
                    "rel_path": rel,
                })
            };
            let names: serde_json::Map<String, Value> = out
                .as_object()
                .unwrap()
                .iter()
                .filter(|(k, _)| naming.contains(&k.as_str()))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            assert_eq!(Value::Object(names), expected_names, "{label} {rel}: {out}");
            let mut rest = out.clone();
            for k in naming {
                rest.as_object_mut().unwrap().remove(k);
            }
            answers.push(rest);
        }
        assert!(
            answers[0].get("reserved_max").is_some(),
            "{label}: the old arm reports its reservation table: {}",
            answers[0]
        );
        substance.push(answers);
        written.push((
            read(&root.join(LEDGER)),
            read(&root.join(TASKS)),
            catalog_snapshot(ctx, root),
        ));
    }
    assert_eq!(substance[0], substance[1], "the two legs answer alike");
    assert_eq!(written[0], written[1], "the two legs write alike");

    let msg = refusal(append(&worktree.ctx, section_args("First")).await);
    assert!(
        msg.contains("id allocation is not supported from a worktree checkout"),
        "{msg}"
    );
}
