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
use super::{artifact::Artifact, TestToolContextBuilder, Tool};
use crate::librarian::catalog::augmentation::{self, AugmentationRow};
use crate::librarian::catalog::{artifact, Catalog};
use crate::librarian::current_project::CurrentProject;
use crate::librarian::derived::testkit::{
    committed_checkout, git, git_exit, linked_worktree, opted_in,
};
use crate::librarian::tools::testfixture::{
    break_derived_index, catalog_snapshot, derived_ctx, id_at, plain, BROKEN_INDEX_REFUSAL,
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
        created_at: "2026-01-01T00:00:00.000Z".into(),
        updated_at: "2026-01-01T00:00:00.000Z".into(),
        params_schema: None,
        append_mode: false,
        history_cap: None,
        entry_collection: Some("items".into()),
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
/// the named line and the section before its anchor, stamped with the date.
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
        crate::librarian::text::twin_write::frontmatter_mark(&text, "F"),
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

/// The answer: `body_max` and `frontmatter_max` and no `reserved_max` (no reservation table is
/// read), no `artifact_id` (the key addresses the ledger), and `key` and `rel_path`.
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
        "the written-section text: {step}"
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
            "`entry` fields cannot be stored",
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

/// R2 (E7c-1): an id only the old catalog holds (a document of another repository) is not a cite
/// the index can name: it is refused as an id the index does not hold (never as an unresolved
/// path), and nothing is written.
#[tokio::test]
async fn a_hex_cite_only_the_old_catalog_holds_is_refused() {
    let (tmp, root) = opted_in(&[(LEDGER, &plain_ledger())]);
    let sibling = std::fs::canonicalize(tmp.path()).unwrap().join("sibling");
    committed_checkout(
        &sibling,
        &[
            (".codescout/repo.toml", "name = \"sibling\"\n"),
            ("docs/far.md", "# Far\n"),
        ],
    );
    let far = crate::librarian::preview::row::TestArtifactRowBuilder::new(&id_at(
        &sibling,
        "docs/far.md",
    ))
    .with_abs_path(sibling.join("docs/far.md"))
    .build();
    let ctx = derived_ctx(plain(&root), std::slice::from_ref(&far));

    let before = std::fs::read(root.join(LEDGER)).unwrap();

    let msg = refusal(append(&ctx, with_cites(section_args("Far"), &[&far.id])).await);

    assert_cite_refusal(&msg, &far.id);
    assert!(
        !msg.contains("cannot be written"),
        "a cite is not a write: {msg}"
    );
    assert_eq!(std::fs::read(root.join(LEDGER)).unwrap(), before);
    assert!(cite_rows(&ctx).is_empty(), "no cite row");
}

/// What every refusal of a 16-hex cite the index cannot reach says: it is led by the field, names
/// the id, and says what to cite instead, a path of this checkout (a key is not a cite form). It
/// never tells a caller who passed a 16-hex id to use one.
fn assert_cite_refusal(msg: &str, id: &str) {
    assert!(msg.contains("`cites`"), "led by the field: {msg}");
    assert!(msg.contains(id), "names the id: {msg}");
    assert!(
        msg.contains("repo-relative path"),
        "says what to cite instead: {msg}"
    );
    assert!(
        !msg.contains("Use a 16-hex"),
        "it must not tell a caller who passed a 16-hex id to use one: {msg}"
    );
    assert!(!msg.contains("did not resolve"), "{msg}");
    assert!(msg.contains("so it cannot be cited"), "{msg}");
    assert!(
        !msg.contains("workspace=") && !msg.contains("by its key"),
        "a cite is repeated in no other checkout and has no key form: {msg}"
    );
}

/// A 16-hex cite that names nothing the index holds is refused as such, whatever the old catalog
/// says of it: no row (an id nothing made), a row inside this checkout whose file the index has
/// no document for (a file the working tree never held) and a row for a file the key space keeps
/// out. Never as an unresolved path, which answers a caller who passed a 16-hex id with "use a
/// 16-hex id". Nothing is written.
#[tokio::test]
async fn a_hex_cite_the_index_cannot_reach_is_refused_and_says_what_to_cite() {
    let vendor = "contrib/vendor.md";
    let (_tmp, root) = opted_in(&[
        (".codescout/key-space.toml", "exclude = [\"contrib\"]\n"),
        (LEDGER, &plain_ledger()),
        (vendor, "# Vendor\n"),
    ]);
    let ghost =
        crate::librarian::preview::row::TestArtifactRowBuilder::new(&id_at(&root, "docs/ghost.md"))
            .with_abs_path(root.join("docs/ghost.md"))
            .build();
    let kept_out =
        crate::librarian::preview::row::TestArtifactRowBuilder::new(&id_at(&root, vendor))
            .with_abs_path(root.join(vendor))
            .build();
    let ctx = derived_ctx(plain(&root), &[ghost.clone(), kept_out.clone()]);
    let before = std::fs::read(root.join(LEDGER)).unwrap();

    for id in [ghost.id.as_str(), kept_out.id.as_str(), "0123456789abcdef"] {
        let msg = refusal(append(&ctx, with_cites(section_args("None"), &[id])).await);
        assert_cite_refusal(&msg, id);
        assert_eq!(std::fs::read(root.join(LEDGER)).unwrap(), before, "{id}");
    }
    assert!(cite_rows(&ctx).is_empty(), "no cite row");
    assert_eq!(take_file_writes(), 0);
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

/// R23: `<slug>:<local>` resolves through the params ledger's row in the old catalog and is cited
/// as `[[key:TOKEN]]`.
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

    let msg = refusal(append(&ctx, with_cites(section_args("None"), &["docs/nothing.md"])).await);

    assert_eq!(
        msg,
        "append_entry: cite `docs/nothing.md` did not resolve (hint: Use a 16-hex artifact id, a \
         `<slug>:<local>` entry id, or a unique rel_path.)"
    );
    assert_eq!(std::fs::read(root.join(LEDGER)).unwrap(), before);
}

/// An opted-in checkout whose old catalog holds the row the indexer makes for each file, the params
/// ledger augmented. Returns the temp dir, the root, the context, the slug of `tasks` and its
/// `entry_cite` source.
fn cite_checkout() -> (tempfile::TempDir, PathBuf, ToolContext, String) {
    let tasks = tasks_text(false);
    let files = [
        (LEDGER, plain_ledger()),
        (CONVENTIONS, CONVENTIONS_TEXT.to_string()),
        (BETA, BETA_TEXT.to_string()),
        (TASKS, tasks),
    ];
    let borrowed: Vec<(&str, &str)> = files.iter().map(|(r, t)| (*r, t.as_str())).collect();
    let (tmp, root) = opted_in(&borrowed);
    let cat = Catalog::open_in_memory().unwrap();
    let mut slug = String::new();
    for (rel, _) in &files {
        let s = index_row(&cat, &root, rel);
        if *rel == TASKS {
            slug = s;
        }
    }
    augmentation::upsert(
        &cat,
        &aug(&id_at(&root, TASKS), r#"{"items":[{"id":"T-1"}]}"#),
    )
    .unwrap();
    let ctx = TestToolContextBuilder::new(cat)
        .with_root(Root {
            name: "r".into(),
            path: root.clone(),
        })
        .with_current_project(Arc::new(plain(&root)))
        .build();
    assert!(
        super::derived_checkout_for_write(&ctx).is_ok(),
        "precondition: the checkout has opted in"
    );
    (tmp, root, ctx, slug)
}

/// R23: on a checkout whose rows are all there, each accepted cite form (the hex id of a document
/// of the index, a path suffix, a `<slug>:<local>` entry) gives its grammar text in the
/// `**Cites:**` line and its own `entry_cite.dst_ref`: the id as given, the document's old id, the
/// entry as given.
#[tokio::test]
async fn each_accepted_cite_form_gives_its_grammar_text_and_its_ref() {
    let (_tmp, root, ctx, slug) = cite_checkout();
    let hex = id_at(&root, CONVENTIONS);
    let entry = format!("{slug}:T-1");

    let out = append(
        &ctx,
        with_cites(section_args("Cites"), &[&hex, "specs/beta.md", &entry]),
    )
    .await
    .unwrap();

    assert_eq!(
        cites_line(&read(&root.join(LEDGER))),
        "**Cites:** [[conventions]], [[beta]], [[tasks:T-1]]"
    );
    assert_eq!(
        out["cites"],
        json!(["[[conventions]]", "[[beta]]", "[[tasks:T-1]]"])
    );
    let mut wanted = rows_of(&[("F-1", &hex), ("F-1", &id_at(&root, BETA)), ("F-1", &entry)]);
    wanted.sort();
    assert_eq!(cite_rows(&ctx), wanted);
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
    let main_row =
        crate::librarian::preview::row::TestArtifactRowBuilder::new(&id_at(&main, LEDGER))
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

/// A prose append WITH a cite in a linked worktree writes the worktree's own file, and rows the
/// ledger for its `entry_cite` row (`ensure_old_row`): a plain row at the worktree path (no shadow,
/// no `worktree_fork` event, no `worktree_of` link), and the main row and the main file are not
/// changed. The cite row hangs on the worktree's row.
/// Mutation: put a fork of the main row back into `ensure_old_row` -> a `worktree_fork` event and a
/// `worktree_of` link appear.
#[tokio::test]
async fn an_append_with_a_cite_in_a_worktree_rows_the_ledger_at_the_worktree_path() {
    let (_tmp, main, wt, project) =
        linked_worktree(&[(LEDGER, &plain_ledger()), (CONVENTIONS, CONVENTIONS_TEXT)]);
    let main_id = id_at(&main, LEDGER);
    let main_row = crate::librarian::preview::row::TestArtifactRowBuilder::new(&main_id)
        .with_abs_path(main.join(LEDGER))
        .with_kind("tracker")
        .build();
    let ctx = derived_ctx(project, std::slice::from_ref(&main_row));
    let main_file = std::fs::read(main.join(LEDGER)).unwrap();
    let main_row_before = artifact::get(&ctx.catalog.lock(), &main_id)
        .unwrap()
        .unwrap();

    let out = append(&ctx, with_cites(section_args("Cited"), &[CONVENTIONS]))
        .await
        .unwrap();

    assert_eq!(out["id"], json!("F-1"), "{out}");
    assert_eq!(out["cites"], json!(["[[conventions]]"]), "{out}");
    assert!(read(&wt.join(LEDGER)).contains("## F-1 — Cited"));
    assert_eq!(std::fs::read(main.join(LEDGER)).unwrap(), main_file);
    assert_eq!(
        count(&ctx, "artifact"),
        2,
        "the main row and the worktree's row"
    );
    assert_eq!(
        count(&ctx, "events WHERE kind = 'worktree_fork'"),
        0,
        "no worktree_fork event"
    );
    assert_eq!(
        count(&ctx, "artifact_link WHERE rel = 'worktree_of'"),
        0,
        "no worktree_of link"
    );
    assert_eq!(count(&ctx, "worktree_registration"), 0, "no registration");
    let shadow_path = wt.join(LEDGER);
    let shadow: i64 = ctx
        .catalog
        .lock()
        .conn
        .query_row(
            "SELECT count(*) FROM artifact WHERE abs_path = ?1 AND id != ?2",
            rusqlite::params![shadow_path.to_str().unwrap(), main_id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(shadow, 1, "a row at the worktree path");
    assert_eq!(
        artifact::get(&ctx.catalog.lock(), &main_id)
            .unwrap()
            .unwrap(),
        main_row_before,
        "the main row is not changed"
    );
    assert_eq!(cite_rows(&ctx).len(), 1, "{:?}", cite_rows(&ctx));
    let on_the_shadow: i64 = ctx
        .catalog
        .lock()
        .conn
        .query_row(
            "SELECT count(*) FROM entry_cite c JOIN artifact a ON a.slug = c.src_slug \
             WHERE a.abs_path = ?1",
            rusqlite::params![shadow_path.to_str().unwrap()],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(on_the_shadow, 1, "the cite row hangs on the worktree's row");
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
    let row = crate::librarian::preview::row::TestArtifactRowBuilder::new(&id_at(&root, LEDGER))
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

/// A context over `root` that reads its derived index, the old catalog holding the row the old
/// indexer makes for each of `rows`. [`derived_ctx`] insists on an opted-in checkout; the two
/// refusal tests below need one that has not opted in.
fn ctx_with_rows(root: &Path, rows: &[&str]) -> ToolContext {
    let cat = Catalog::open_in_memory().unwrap();
    for rel in rows {
        index_row(&cat, root, rel);
    }
    TestToolContextBuilder::new(cat)
        .with_root(Root {
            name: "r".into(),
            path: root.to_path_buf(),
        })
        .with_current_project(Arc::new(plain(root)))
        .build()
}

/// Every refusal of `messages` is the write guard's: its own text, the line to commit and the
/// file that takes it, and no absolute path.
fn assert_guard_refusals(messages: &[String], root: &Path) {
    assert!(!messages.is_empty());
    for msg in messages {
        assert!(msg.contains("has not opted in"), "{msg}");
        assert!(msg.contains("/.codescout/derived.db*"), "{msg}");
        assert!(msg.contains(".gitignore"), "{msg}");
        assert!(
            !msg.contains(&root.display().to_string()),
            "names an absolute path: {msg}"
        );
    }
}

/// R1 (E7c-1): an append in a checkout that has not opted in is refused with the line to commit,
/// before any change, whichever way the call names the ledger and whatever it asks (a section, a
/// reserve-only id, cites): the files' bytes and the catalog (the old rows, no `entry_cite` row)
/// are as they were. The old catalog holds a row for the ledger, so a write that ran anyway would
/// have found it.
#[tokio::test]
async fn a_write_in_a_checkout_that_has_not_opted_in_is_refused_and_changes_nothing() {
    let (ledger, tasks) = (plain_ledger(), tasks_text(false));
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
    committed_checkout(
        &root,
        &[
            (LEDGER, &ledger),
            (CONVENTIONS, CONVENTIONS_TEXT),
            (TASKS, &tasks),
        ],
    );
    let ctx = ctx_with_rows(&root, &[LEDGER, CONVENTIONS, TASKS]);
    let hex = id_at(&root, LEDGER);
    let cited = id_at(&root, CONVENTIONS);
    let files_before =
        [LEDGER, CONVENTIONS, TASKS].map(|rel| std::fs::read(root.join(rel)).unwrap());
    let catalog_before = catalog_snapshot(&ctx, &root);
    assert_eq!(count(&ctx, "artifact"), 3, "precondition: the old rows");

    let mut messages = Vec::new();
    let mut with_hex = section_args("First");
    with_hex["id"] = json!(hex);
    for args in [
        with_hex.clone(),
        json!({"id": hex, "id_prefix": "F"}),
        with_cites(with_hex, &[&cited]),
    ] {
        messages.push(refusal(append(&ctx, args).await));
    }
    // By key, into the verb, past the door.
    for args in [
        section_args("First"),
        json!({"id": "log", "id_prefix": "F"}),
        with_cites(section_args("First"), &[CONVENTIONS]),
    ] {
        messages.push(refusal(super::append_entry::call(&ctx, args).await));
    }
    assert_guard_refusals(&messages, &root);

    let files_after =
        [LEDGER, CONVENTIONS, TASKS].map(|rel| std::fs::read(root.join(rel)).unwrap());
    assert_eq!(files_after, files_before);
    assert_eq!(catalog_snapshot(&ctx, &root), catalog_before);
    assert!(cite_rows(&ctx).is_empty(), "no cite row");
    assert_eq!(take_file_writes(), 0);
}

/// A checkout whose derived catalog git ignores only through `.git/info/exclude` has not opted in
/// (the committed `.gitignore` lacks the line), although the derived index can be read there: the
/// write guard refuses it with its own text, before the resolver, which would accept it.
/// Mutation: replace `derived_checkout_for_write(ctx)?` in `append_entry::call` by
/// `ctx.current_project` -> the append succeeds.
#[tokio::test]
async fn a_checkout_that_ignores_the_index_only_through_info_exclude_is_refused_by_the_guard() {
    let ledger = plain_ledger();
    let (_tmp, root) = crate::librarian::derived::testkit::ignored_only_by_info_exclude(&[(
        LEDGER,
        ledger.as_str(),
    )]);
    let ctx = ctx_with_rows(&root, &[]);
    let file_before = std::fs::read(root.join(LEDGER)).unwrap();
    let catalog_before = catalog_snapshot(&ctx, &root);

    let mut messages = Vec::new();
    for args in [
        section_args("First"),
        json!({"id": "log", "id_prefix": "F"}),
    ] {
        messages.push(refusal(super::append_entry::call(&ctx, args).await));
    }
    assert_guard_refusals(&messages, &root);

    assert_eq!(std::fs::read(root.join(LEDGER)).unwrap(), file_before);
    assert_eq!(catalog_snapshot(&ctx, &root), catalog_before);
    assert_eq!(take_file_writes(), 0);
}

/// R1 (E7c-1): a call with no project is refused with its own text, before any change.
#[tokio::test]
async fn a_write_with_no_project_is_refused() {
    let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap()).build();

    let msg = refusal(super::append_entry::call(&ctx, section_args("First")).await);

    assert!(msg.contains("no project is active"), "{msg}");
    assert_eq!(count(&ctx, "artifact"), 0);
}

/// The cite door recognises a refusal of a hex id the index does not hold by its kind, not its
/// words: any hex kind is told to cite by path; a refusal of no kind keeps its own words and gets
/// the cite-by-path hint.
/// Mutation: ignore `kind` in the door and match nothing (the first assertion goes red).
#[test]
fn a_hex_cite_refusal_is_recognised_by_its_kind_not_its_text() {
    use super::{LibrarianRecoverableError, RefusalKind};
    let id = "0123456789abcdef";
    for kind in [RefusalKind::HexNotHeld, RefusalKind::HexNotInIndex] {
        let e = anyhow::Error::new(
            LibrarianRecoverableError {
                message: "other words".into(),
                hint: None,
                kind: None,
            }
            .with_kind(kind),
        );
        let msg = refusal(Err(super::append_entry_derived::cite_refusal(id, e)));
        assert_cite_refusal(&msg, id);
    }

    let untyped = anyhow::Error::new(LibrarianRecoverableError {
        message: "is not in this checkout's derived index".into(),
        hint: None,
        kind: None,
    });
    let msg = refusal(Err(super::append_entry_derived::cite_refusal(id, untyped)));
    assert!(
        msg.contains("is not in this checkout's derived index")
            && !msg.contains("so it cannot be cited"),
        "{msg}"
    );
}
