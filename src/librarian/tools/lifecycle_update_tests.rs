//! `doc(action="update")` on a lifecycle entry: a file that `layout::place` calls an entry is
//! updated through `update_entry`, and the catalog row follows the file.

use std::path::Path;

use chrono::{Days, NaiveDate};
use serde_json::{json, Value};
use tempfile::TempDir;

use super::ToolContext;
use crate::librarian::catalog::artifact::{self, TestArtifactRowBuilder};
use crate::librarian::frontmatter;

const README: &str = "docs/boxes/d/d/readme.md";
const ENTRY: &str = "docs/boxes/d/d/2026-11-01-pick-x.md";

/// A ledger `d`: one entry kind, two open words (`fixed` among them, a word the bug stamp of the
/// generic path reacts to), a blocked word and a terminal word, and one declared field.
const LEDGER: &str = "---\ntitle: Decisions\nlifetime: ledger\nentry_kinds: [decision]\n\
    statuses: {open: open, fixed: open, waiting: blocked, done: terminal}\n\
    initial_status: open\nfields:\n  area: {type: scalar}\nreview_every: 30d\n---\n\n# Decisions\n";

/// The frontmatter lines of an open entry, without its `kind` line.
const OPEN_FIELDS: &str =
    "entry_kind: decision\ntitle: Pick X\nstatus: open\nstatus_since: 2026-11-01\ncreated: 2026-11-01\n";

fn today() -> NaiveDate {
    chrono::Utc::now().date_naive()
}

/// An entry document: `front` is its frontmatter lines, and its body is one `## Decision`
/// section.
fn entry(front: &str) -> String {
    format!("---\n{front}---\n\n## Decision\n\nWe pick X.\n")
}

/// An open entry with `kind: entry`.
fn open_entry() -> String {
    entry(&format!("kind: entry\n{OPEN_FIELDS}"))
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap()
}

/// A context over `root` made an opted-in git checkout (the committed opt-in line, with what the
/// root holds committed), reading its derived index: the only fixture a `doc(update)` can run on
/// (E7c-1). The catalog is empty and the one root is `r`, the git root.
fn mk_ctx(root: &Path) -> ToolContext {
    use crate::librarian::derived::guard::IGNORE_LINE;
    let root = std::fs::canonicalize(root).unwrap();
    crate::librarian::derived::testkit::committed_checkout(
        &root,
        &[(".gitignore", &format!("{IGNORE_LINE}\n"))],
    );
    super::testfixture::derived_ctx(super::testfixture::plain(&root), &[])
}

/// A temp project holding the ledger readme and `files`.
fn project(files: &[(&str, &str)]) -> TempDir {
    let tmp = TempDir::new().unwrap();
    write(tmp.path(), README, LEDGER);
    for (rel, text) in files {
        write(tmp.path(), rel, text);
    }
    tmp
}

/// Write `text` at `rel` under `root` and give it a catalog row of `kind` and `status`, as a
/// reindex would. Returns the row's id.
fn seed(ctx: &ToolContext, root: &Path, rel: &str, text: &str, kind: &str, status: &str) -> String {
    write(root, rel, text);
    let abs = root.join(rel);
    let id = crate::librarian::ids::artifact_id_from_abs(&abs);
    let row = TestArtifactRowBuilder::new(&id)
        .with_abs_path(abs)
        .with_kind(kind)
        .with_status(status)
        .with_title("Pick X")
        .build();
    artifact::upsert(&ctx.catalog.lock(), &row).unwrap();
    id
}

async fn update(ctx: &ToolContext, id: &str, patch: Value) -> anyhow::Result<Value> {
    super::update::call(ctx, json!({"id": id, "patch": patch})).await
}

async fn refusal(ctx: &ToolContext, id: &str, patch: Value) -> String {
    format!("{:#}", update(ctx, id, patch).await.unwrap_err())
}

fn row(ctx: &ToolContext, id: &str) -> artifact::ArtifactRow {
    artifact::get(&ctx.catalog.lock(), id).unwrap().unwrap()
}

/// A text shown to an agent: one `<problem>; <remedy>` pair.
fn assert_one_remedy(text: &str) {
    assert_eq!(text.matches("; ").count(), 1, "one `; ` in: {text}");
}

fn has_line(text: &str, line: &str) -> bool {
    text.lines().any(|l| l == line)
}

#[tokio::test]
async fn a_status_update_sets_status_since_and_closed_through_the_tool() {
    let tmp = project(&[]);
    let ctx = mk_ctx(tmp.path());
    let id = seed(&ctx, tmp.path(), ENTRY, &open_entry(), "entry", "open");

    update(&ctx, &id, json!({"status": "done"})).await.unwrap();

    let text = read(tmp.path(), ENTRY);
    let today = today();
    assert!(has_line(&text, "status: done"), "{text}");
    assert!(has_line(&text, &format!("status_since: {today}")), "{text}");
    assert!(has_line(&text, &format!("closed: {today}")), "{text}");
    assert!(
        text.ends_with("## Decision\n\nWe pick X.\n"),
        "body kept: {text}"
    );
    assert_eq!(row(&ctx, &id).status, "done");
}

/// C2: after a status, title and tags update, the row holds what the FILE holds: the tags as
/// `update_entry` cleaned them, not as the patch sent them.
#[tokio::test]
async fn the_catalog_row_follows_the_file_after_an_entry_update() {
    let tmp = project(&[]);
    let ctx = mk_ctx(tmp.path());
    let id = seed(&ctx, tmp.path(), ENTRY, &open_entry(), "entry", "open");

    update(
        &ctx,
        &id,
        json!({"status": "done", "title": "Pick Y", "tags": [" b", "a", "b"]}),
    )
    .await
    .unwrap();

    let text = read(tmp.path(), ENTRY);
    let fm = frontmatter::parse(&text).unwrap().0.unwrap();
    assert_eq!(fm.tags, ["b", "a"], "{text}");
    let r = row(&ctx, &id);
    assert_eq!(r.status, "done");
    assert_eq!(r.title, fm.title);
    assert_eq!(r.title.as_deref(), Some("Pick Y"));
    // The derived arm refreshes the row from the index, which keeps tags sorted.
    let mut file_tags = fm.tags.clone();
    file_tags.sort();
    assert_eq!(r.tags, file_tags);
    assert_eq!(
        r.file_sha256,
        crate::librarian::util::sha_of_bytes(text.as_bytes())
    );

    let found = super::find::call(&ctx, json!({"status": "done"}))
        .await
        .unwrap();
    // The derived `find` names a document by its key (a hex id only where no key addresses it).
    let keys: Vec<&str> = found["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["key"].as_str())
        .collect();
    assert!(keys.contains(&"2026-11-01-pick-x"), "{found}");
}

/// C3: a patch with only body edits takes the generic path, which does not parse the entry.
#[tokio::test]
async fn a_body_only_edit_of_an_entry_applies() {
    let tmp = project(&[]);
    let ctx = mk_ctx(tmp.path());
    let id = seed(&ctx, tmp.path(), ENTRY, &open_entry(), "entry", "open");

    update(
        &ctx,
        &id,
        json!({"body_edits": [{"heading": "## Decision", "action": "replace", "content": "We pick Y."}]}),
    )
    .await
    .unwrap();

    let text = read(tmp.path(), ENTRY);
    assert!(text.contains("We pick Y."), "{text}");
    assert!(!text.contains("We pick X."), "{text}");
    assert!(
        text.starts_with(&format!("---\nkind: entry\n{OPEN_FIELDS}---\n")),
        "frontmatter untouched: {text}"
    );
}
/// An empty `extra` changes no frontmatter: with body edits it takes the generic path and the
/// edit lands (an empty map is not a frontmatter change to refuse as `EmptyUpdate`); alone it is
/// still refused as an update that changes nothing, and nothing is written.
#[tokio::test]
async fn an_empty_extra_with_body_edits_applies_and_alone_is_refused() {
    let tmp = project(&[]);
    let ctx = mk_ctx(tmp.path());
    let id = seed(&ctx, tmp.path(), ENTRY, &open_entry(), "entry", "open");

    update(
        &ctx,
        &id,
        json!({
            "extra": {},
            "body_edits": [{"heading": "## Decision", "action": "replace", "content": "We pick Y."}]
        }),
    )
    .await
    .unwrap();

    let text = read(tmp.path(), ENTRY);
    assert!(text.contains("We pick Y."), "{text}");
    assert!(!text.contains("We pick X."), "{text}");
    // The generic path writes the frontmatter back in its own key order; every value is kept.
    for line in OPEN_FIELDS.lines().chain(["kind: entry"]) {
        assert!(has_line(&text, line), "{line} kept: {text}");
    }

    let text = refusal(&ctx, &id, json!({"extra": {}})).await;
    assert!(text.contains("the update changes nothing"), "{text}");
    assert!(read(tmp.path(), ENTRY).contains("We pick Y."), "unchanged");
}
/// The entry route keeps the prefix guard of the generic path: a schema that declares a field
/// named `entry_prefix` lets `update_entry` accept the value, and the guard still refuses a prefix
/// no citation can address, with nothing written.
#[tokio::test]
async fn an_entry_update_claiming_an_uncitable_prefix_is_refused() {
    let ledger = LEDGER.replace(
        "  area: {type: scalar}\n",
        "  area: {type: scalar}\n  entry_prefix: {type: scalar}\n",
    );
    let tmp = TempDir::new().unwrap();
    write(tmp.path(), README, &ledger);
    let ctx = mk_ctx(tmp.path());
    let id = seed(&ctx, tmp.path(), ENTRY, &open_entry(), "entry", "open");

    let text = refusal(&ctx, &id, json!({"extra": {"entry_prefix": "dctx"}})).await;

    assert!(text.contains("cannot be cited"), "{text}");
    assert_eq!(read(tmp.path(), ENTRY), open_entry(), "nothing written");
    assert_eq!(row(&ctx, &id).status, "open");
}

/// C3: `commit_refresh` alone is a legitimate empty patch, and on an entry it must not reach
/// `update_entry`, which would refuse it as `EmptyUpdate`.
#[tokio::test]
async fn a_commit_refresh_only_update_of_an_entry_does_not_hit_empty_update() {
    let tmp = project(&[]);
    let ctx = mk_ctx(tmp.path());
    let id = seed(&ctx, tmp.path(), ENTRY, &open_entry(), "entry", "open");

    let v = super::update::call(&ctx, json!({"id": id, "commit_refresh": true}))
        .await
        .unwrap();

    assert_eq!(v["updated"], true, "{v}");
}

#[tokio::test]
async fn an_undeclared_status_is_refused_for_an_entry_and_not_for_a_tracker() {
    let tracker = "docs/trackers/notes.md";
    let tmp = project(&[]);
    let ctx = mk_ctx(tmp.path());
    let id = seed(&ctx, tmp.path(), ENTRY, &open_entry(), "entry", "open");
    let before = read(tmp.path(), ENTRY);
    let row_before = row(&ctx, &id);

    let text = refusal(&ctx, &id, json!({"status": "bogus"})).await;

    assert!(text.contains("\"bogus\" is not declared"), "{text}");
    assert_one_remedy(&text);
    assert_eq!(read(tmp.path(), ENTRY), before, "the file is untouched");
    assert_eq!(row(&ctx, &id), row_before, "the row is untouched");

    let tracker_id = seed(
        &ctx,
        tmp.path(),
        tracker,
        "---\nkind: tracker\ntitle: Notes\nstatus: active\n---\n\n# Notes\n",
        "tracker",
        "active",
    );
    update(&ctx, &tracker_id, json!({"status": "bogus"}))
        .await
        .unwrap();
    assert!(has_line(&read(tmp.path(), tracker), "status: bogus"));
    assert_eq!(row(&ctx, &tracker_id).status, "bogus");
}

/// The route is the path, never the frontmatter `kind`.
#[tokio::test]
async fn an_entry_without_kind_entry_still_takes_the_entry_path() {
    let tmp = project(&[]);
    let ctx = mk_ctx(tmp.path());
    let id = seed(&ctx, tmp.path(), ENTRY, &entry(OPEN_FIELDS), "spec", "open");

    update(&ctx, &id, json!({"status": "done"})).await.unwrap();

    let text = read(tmp.path(), ENTRY);
    let today = today();
    assert!(has_line(&text, &format!("status_since: {today}")), "{text}");
    assert!(has_line(&text, &format!("closed: {today}")), "{text}");
}

/// The bug stamp of the generic path keys on the row's kind and the status word; an entry whose
/// file says `kind: bug` is still an entry, and an open-class `fixed` takes no `closed`.
#[tokio::test]
async fn an_entry_with_kind_bug_gets_no_closed_stamp() {
    let tmp = project(&[]);
    let ctx = mk_ctx(tmp.path());
    let id = seed(
        &ctx,
        tmp.path(),
        ENTRY,
        &entry(&format!("kind: bug\n{OPEN_FIELDS}")),
        "bug",
        "open",
    );

    update(&ctx, &id, json!({"status": "fixed"})).await.unwrap();

    let text = read(tmp.path(), ENTRY);
    assert!(has_line(&text, "status: fixed"), "{text}");
    assert!(!text.contains("closed:"), "{text}");
    assert!(
        has_line(&text, &format!("status_since: {}", today())),
        "{text}"
    );
}
/// A ledger `d` of bugs, with the status words of the `issues` template that the closing checks
/// read, and the `no_fix_commit` field a box bug uses to say it has no fix commit.
const BUGS_LEDGER: &str = "---\ntitle: Bugs\nlifetime: ledger\nentry_kinds: [bug, friction]\n\
    statuses: {open: open, fixed: terminal, mitigated: terminal, wontfix: terminal}\n\
    initial_status: open\nfields:\n  no_fix_commit: {type: scalar}\n---\n\n# Bugs\n";

/// The section a closed bug needs: a SHA and a patch-id, each on its own line.
const FIX_PAIR: &str =
    "\n## Fix provenance\n\n- **SHA:** `5a72304c` (`experiments`)\n- **patch-id:** `e9f8df63b911`\n";

/// A temp project holding the readme of the bugs ledger.
fn bugs_project() -> TempDir {
    let tmp = TempDir::new().unwrap();
    write(tmp.path(), README, BUGS_LEDGER);
    tmp
}

/// A box entry of `entry_kind` in `status`, with `tail` after its body.
fn box_entry_text(entry_kind: &str, status: &str, tail: &str) -> String {
    format!(
        "---\nkind: entry\nentry_kind: {entry_kind}\ntitle: Pick X\nstatus: {status}\n\
         status_since: 2026-11-01\ncreated: 2026-11-01\n---\n\n## Decision\n\nWe pick X.\n{tail}"
    )
}

/// The fix-anchor advisory through the tool: an entry update takes its status change from
/// `update_entry`, which clears the status of the patch, so the advisory must read the status the
/// caller asked for. Calling `closing_advisory` directly cannot see that.
#[tokio::test]
async fn closing_a_box_bug_without_a_fix_anchor_returns_the_advisory_and_still_writes() {
    for status in ["fixed", "mitigated"] {
        let tmp = bugs_project();
        let ctx = mk_ctx(tmp.path());
        let id = seed(
            &ctx,
            tmp.path(),
            ENTRY,
            &box_entry_text("bug", "open", ""),
            "entry",
            "open",
        );

        let v = update(&ctx, &id, json!({"status": status})).await.unwrap();

        let adv = v["fix_anchor_advisory"].as_str().expect("advisory present");
        assert!(
            adv.contains("no fix anchor") && adv.contains("codescout box d"),
            "{status}: {adv}"
        );
        let text = read(tmp.path(), ENTRY);
        assert!(has_line(&text, &format!("status: {status}")), "{text}");
        assert_eq!(row(&ctx, &id).status, status, "the write must still happen");
    }
}

#[tokio::test]
async fn a_box_bug_closed_with_its_anchor_or_as_wontfix_or_of_another_kind_gets_no_advisory() {
    let tmp = bugs_project();
    let ctx = mk_ctx(tmp.path());
    let id = seed(
        &ctx,
        tmp.path(),
        ENTRY,
        &box_entry_text("bug", "open", ""),
        "entry",
        "open",
    );
    let v = update(&ctx, &id, json!({"status": "wontfix"}))
        .await
        .unwrap();
    assert!(v["fix_anchor_advisory"].is_null(), "wontfix: {v}");

    let id = seed(
        &ctx,
        tmp.path(),
        "docs/boxes/d/d/2026-11-02-with-pair.md",
        &box_entry_text("bug", "open", FIX_PAIR),
        "entry",
        "open",
    );
    let v = update(&ctx, &id, json!({"status": "fixed"})).await.unwrap();
    assert!(
        v["fix_anchor_advisory"].is_null(),
        "the pair is declared: {v}"
    );

    let id = seed(
        &ctx,
        tmp.path(),
        "docs/boxes/d/d/2026-11-03-no-commit.md",
        &box_entry_text("bug", "open", ""),
        "entry",
        "open",
    );
    let v = update(
        &ctx,
        &id,
        json!({"status": "fixed", "extra": {"no_fix_commit": "doc note only"}}),
    )
    .await
    .unwrap();
    assert!(v["fix_anchor_advisory"].is_null(), "no_fix_commit: {v}");

    let id = seed(
        &ctx,
        tmp.path(),
        "docs/boxes/d/d/2026-11-04-friction.md",
        &box_entry_text("friction", "open", ""),
        "entry",
        "open",
    );
    let v = update(&ctx, &id, json!({"status": "fixed"})).await.unwrap();
    assert!(
        v["fix_anchor_advisory"].is_null(),
        "another entry kind: {v}"
    );
}

/// I-1 through the tool: a stray key and an undeclared status, repaired in one call.
#[tokio::test]
async fn one_call_repairs_a_stray_key_and_a_bad_status() {
    let tmp = project(&[]);
    let ctx = mk_ctx(tmp.path());
    let broken = entry(
        "kind: entry\nentry_kind: decision\ntitle: Pick X\nstatus: bogus\n\
         status_since: 2026-11-01\ncreated: 2026-11-01\nstray: x\n",
    );
    let id = seed(&ctx, tmp.path(), ENTRY, &broken, "entry", "bogus");

    update(
        &ctx,
        &id,
        json!({"status": "open", "extra": {"stray": null}}),
    )
    .await
    .unwrap();

    let text = read(tmp.path(), ENTRY);
    assert!(has_line(&text, "status: open"), "{text}");
    assert!(
        has_line(&text, &format!("status_since: {}", today())),
        "the entry path wrote it: {text}"
    );
    assert!(!text.contains("\nstray:"), "{text}");
    assert_eq!(row(&ctx, &id).status, "open");
}

#[tokio::test]
async fn owners_topic_and_time_scope_are_refused_on_an_entry() {
    let tmp = project(&[]);
    let ctx = mk_ctx(tmp.path());
    let id = seed(&ctx, tmp.path(), ENTRY, &open_entry(), "entry", "open");
    let before = read(tmp.path(), ENTRY);

    for (name, patch) in [
        ("owners", json!({"owners": ["me"], "status": "done"})),
        ("topic", json!({"topic": "t"})),
        ("time_scope", json!({"time_scope": "2026-W46"})),
    ] {
        let text = refusal(&ctx, &id, patch).await;
        assert!(text.contains("an entry has no"), "{name}: {text}");
        assert!(text.contains(&format!("gives {name};")), "{name}: {text}");
        assert_one_remedy(&text);
        assert_eq!(read(tmp.path(), ENTRY), before, "{name}: file untouched");
    }
    let text = refusal(
        &ctx,
        &id,
        json!({"owners": ["me"], "topic": "t", "time_scope": "x"}),
    )
    .await;
    assert!(
        text.contains("owners, topic, time_scope"),
        "names every one given: {text}"
    );
    assert_eq!(row(&ctx, &id).status, "open");
}

/// `entry_kind` is fixed: a document that does not parse as an entry, and an entry whose kind the
/// readme does not declare, cannot be repaired by an update, and the refusal says so.
#[tokio::test]
async fn an_unparsed_entry_and_an_undeclared_kind_are_refused_as_not_repairable() {
    let tmp = project(&[]);
    let ctx = mk_ctx(tmp.path());
    let unparsed = entry(
        "kind: entry\nentry_kind: decision\ntitle: Pick X\nstatus: open\ncreated: 2026-11-01\n",
    );
    let id = seed(&ctx, tmp.path(), ENTRY, &unparsed, "entry", "open");

    let text = refusal(&ctx, &id, json!({"status": "done"})).await;

    assert!(text.contains("status_since"), "{text}");
    assert!(text.contains("cannot repair"), "{text}");
    assert_one_remedy(&text);
    assert_eq!(read(tmp.path(), ENTRY), unparsed, "the file is untouched");

    let other = entry(&OPEN_FIELDS.replace("decision", "other"));
    let id = seed(&ctx, tmp.path(), ENTRY, &other, "entry", "open");
    let text = refusal(&ctx, &id, json!({"title": "Pick Y"})).await;
    assert!(text.contains("entry_kind \"other\""), "{text}");
    assert!(text.contains("an update cannot change it"), "{text}");
    assert_one_remedy(&text);
    assert_eq!(read(tmp.path(), ENTRY), other, "the file is untouched");

    let id = seed(&ctx, tmp.path(), ENTRY, &open_entry(), "entry", "open");
    let text = refusal(&ctx, &id, json!({"extra": {"entry_kind": "other"}})).await;
    assert!(text.contains("entry_kind is fixed"), "{text}");
    assert_one_remedy(&text);
}

/// The frontmatter change and the body edit land in one write.
#[tokio::test]
async fn a_body_edit_and_a_status_change_in_one_call_both_apply() {
    let tmp = project(&[]);
    let ctx = mk_ctx(tmp.path());
    let id = seed(&ctx, tmp.path(), ENTRY, &open_entry(), "entry", "open");

    update(
        &ctx,
        &id,
        json!({
            "status": "done",
            "body_edits": [{"heading": "## Decision", "action": "replace", "content": "We pick Y."}]
        }),
    )
    .await
    .unwrap();

    let text = read(tmp.path(), ENTRY);
    assert!(has_line(&text, "status: done"), "{text}");
    assert!(has_line(&text, &format!("closed: {}", today())), "{text}");
    assert!(text.contains("We pick Y."), "{text}");
    assert!(!text.contains("We pick X."), "{text}");
    let r = row(&ctx, &id);
    assert_eq!(r.status, "done");
    assert_eq!(
        r.file_sha256,
        crate::librarian::util::sha_of_bytes(text.as_bytes())
    );
}

/// P-R1: an archived entry (`archived:` in its frontmatter) is not reopened in place.
#[tokio::test]
async fn reopening_an_archived_entry_is_refused_and_names_the_archived_line() {
    let tmp = project(&[]);
    let ctx = mk_ctx(tmp.path());
    let done = entry(
        "kind: entry\nentry_kind: decision\ntitle: Pick X\nstatus: done\n\
         status_since: 2026-11-02\ncreated: 2026-11-01\nclosed: 2026-11-02\narchived: 2026-11-03\n",
    );
    let id = seed(&ctx, tmp.path(), ENTRY, &done, "entry", "done");

    let text = refusal(&ctx, &id, json!({"status": "open"})).await;

    assert!(text.contains("is archived"), "{text}");
    assert!(
        text.contains("remove its `archived:` line first"),
        "names the way out of the archive: {text}"
    );
    assert_one_remedy(&text);
    assert_eq!(read(tmp.path(), ENTRY), done, "the file is untouched");
    assert_eq!(row(&ctx, &id).status, "done");

    // A write that does not reopen it still goes through.
    update(&ctx, &id, json!({"title": "Pick X again"}))
        .await
        .unwrap();
    let text = read(tmp.path(), ENTRY);
    assert!(has_line(&text, "title: Pick X again"), "{text}");
    assert!(
        has_line(&text, "archived: 2026-11-03"),
        "still archived: {text}"
    );
}

/// P-R7: the collection is loaded by its folder, so an ended collection (`ended:` on its stream
/// readme) gives its schema to its entries where it stands.
#[tokio::test]
async fn an_entry_in_an_ended_collection_is_updated_through_its_dir() {
    let readme = "docs/boxes/d/old/readme.md";
    let rel = "docs/boxes/d/old/2026-11-01-pick-x.md";
    let ended = LEDGER.replace(
        "lifetime: ledger\n",
        "lifetime: stream\nexit_when: it ships\nended: 2026-11-20\n",
    );
    let tmp = TempDir::new().unwrap();
    write(tmp.path(), readme, &ended);
    let ctx = mk_ctx(tmp.path());
    let id = seed(&ctx, tmp.path(), rel, &open_entry(), "entry", "open");

    update(&ctx, &id, json!({"status": "done"})).await.unwrap();

    let text = read(tmp.path(), rel);
    assert!(has_line(&text, &format!("closed: {}", today())), "{text}");
    let text = refusal(&ctx, &id, json!({"status": "bogus"})).await;
    assert!(text.contains("\"bogus\" is not declared"), "{text}");
}

/// P-R4: `revisit_by` through `extra`, without a status, re-dates a blocked entry and keeps its
/// status and `status_since`.
#[tokio::test]
async fn revisit_by_through_extra_redates_a_blocked_entry() {
    let tmp = project(&[]);
    let ctx = mk_ctx(tmp.path());
    let soon = today().checked_add_days(Days::new(3)).unwrap();
    let later = today().checked_add_days(Days::new(10)).unwrap();
    let blocked = entry(&format!(
        "kind: entry\nentry_kind: decision\ntitle: Pick X\nstatus: waiting\n\
         status_since: 2026-11-01\ncreated: 2026-11-01\nrevisit_by: {soon}\n"
    ));
    let id = seed(&ctx, tmp.path(), ENTRY, &blocked, "entry", "waiting");

    update(
        &ctx,
        &id,
        json!({"extra": {"revisit_by": later.to_string()}}),
    )
    .await
    .unwrap();

    let text = read(tmp.path(), ENTRY);
    assert!(has_line(&text, &format!("revisit_by: {later}")), "{text}");
    assert!(has_line(&text, "status: waiting"), "{text}");
    assert!(has_line(&text, "status_since: 2026-11-01"), "{text}");
    assert_eq!(row(&ctx, &id).status, "waiting");

    let past = today().checked_sub_days(Days::new(1)).unwrap();
    let text = refusal(
        &ctx,
        &id,
        json!({"extra": {"revisit_by": past.to_string()}}),
    )
    .await;
    assert!(text.contains("is before today"), "{text}");
    assert_one_remedy(&text);
}

/// A collection readme, a file below a box folder that places with an error, and a legacy
/// flat tracker all take the generic path: each ends byte-identical to a twin outside
/// `docs/boxes/` given the same patch, a status no schema declares included.
#[tokio::test]
async fn a_non_entry_document_takes_todays_path_unchanged() {
    let text = "---\nkind: tracker\ntitle: T\nstatus: active\n---\n\n# T\n";
    let patch = json!({
        "status": "bogus", "title": "T2", "tags": [" a", "a"], "extra": {"note": "n"}
    });
    for (n, rel) in [
        README,
        "docs/boxes/d/Bad_Key/x.md",
        "docs/trackers/legacy.md",
    ]
    .into_iter()
    .enumerate()
    {
        let tmp = project(&[]);
        let ctx = mk_ctx(tmp.path());
        let twin = format!("docs/notes/twin-{n}.md");
        let id = seed(&ctx, tmp.path(), rel, text, "tracker", "active");
        let twin_id = seed(&ctx, tmp.path(), &twin, text, "tracker", "active");

        update(&ctx, &id, patch.clone()).await.unwrap();
        update(&ctx, &twin_id, patch.clone()).await.unwrap();

        assert_eq!(read(tmp.path(), rel), read(tmp.path(), &twin), "{rel}");
        let (r, t) = (row(&ctx, &id), row(&ctx, &twin_id));
        assert_eq!(
            (r.status, r.title, r.tags),
            (t.status, t.title, t.tags),
            "{rel}"
        );
    }
}

/// Review focus 5: the schema comes from the worktree's checkout, not the main one. The main
/// readme declares `parked` and not `done`; the worktree readme the other way round.
#[tokio::test]
async fn an_update_in_a_worktree_reads_the_schema_from_the_worktree() {
    let main_ledger = LEDGER.replace("done: terminal", "parked: terminal");
    let (_tmp, main, worktree, project) =
        crate::librarian::derived::testkit::linked_worktree(&[(README, main_ledger.as_str())]);
    write(&worktree, README, LEDGER);
    write(&worktree, ENTRY, &open_entry());
    let ctx = super::testfixture::derived_ctx(project, &[]);
    // The row is the main checkout's, as a reindex there would make it; the update resolves it to
    // the worktree's own file and forks nothing.
    let id = seed(&ctx, &main, ENTRY, &open_entry(), "entry", "open");

    update(&ctx, &id, json!({"status": "done"})).await.unwrap();

    let text = read(&worktree, ENTRY);
    assert!(has_line(&text, "status: done"), "{text}");
    assert!(has_line(&text, &format!("closed: {}", today())), "{text}");
    assert_eq!(read(&main, ENTRY), open_entry(), "main is untouched");

    let text = refusal(&ctx, &id, json!({"status": "parked"})).await;
    assert!(text.contains("\"parked\" is not declared"), "{text}");
}

/// The catalog spells a Windows path `//?/C:/…` and `current_project` spells its root
/// `\\?\C:\…`; the entry route must see one below the other (the spelling mismatch of
/// `comparable_path`). Fed as plain strings, so it runs on any host.
#[test]
fn a_catalog_spelling_is_below_a_native_verbatim_root_on_windows() {
    use super::rel_path_below;
    let rel = rel_path_below(
        r"\\?\C:\Users\dev\proj",
        "//?/C:/Users/dev/proj/docs/boxes/d/d/2026-11-01-pick-x.md",
        true,
    );
    assert_eq!(rel.as_deref(), Some("docs/boxes/d/d/2026-11-01-pick-x.md"));
    assert_eq!(
        rel_path_below(
            r"C:\Users\dev\proj",
            "//?/C:/Users/dev/proj/docs/a.md",
            true
        )
        .as_deref(),
        Some("docs/a.md"),
        "one side verbatim"
    );
    assert_eq!(
        rel_path_below(
            r"C:\Users\dev\proj",
            "//?/C:/Users/dev/projx/docs/a.md",
            true
        ),
        None,
        "a component boundary, not a string prefix"
    );
}

/// On Unix the bytes are compared as they are: a `\` is a name byte, and only a trailing `/` of
/// the root is dropped.
#[test]
fn on_unix_the_path_below_a_root_keeps_its_bytes() {
    use super::rel_path_below;
    assert_eq!(
        rel_path_below("/p/", "/p/docs/a.md", false).as_deref(),
        Some("docs/a.md")
    );
    assert_eq!(rel_path_below("/p", "/pq/docs/a.md", false), None);
    assert_eq!(rel_path_below("/p", "/p", false), None);
}

/// A lifecycle file that no managed root contains is refused, never sent down the generic path
/// in silence; any other file outside every root keeps the generic path.
#[test]
fn a_lifecycle_file_below_no_managed_root_is_refused() {
    use super::root_and_rel_path;
    let roots = [std::path::PathBuf::from("/proj")];
    let outside = Path::new("/elsewhere/docs/boxes/d/d/2026-11-01-pick-x.md");
    let text = format!("{:#}", root_and_rel_path(&roots, outside).unwrap_err());
    assert!(text.contains("no managed root"), "{text}");
    assert_one_remedy(&text);
    for other in [
        "/elsewhere/docs/notes/x.md",
        "/elsewhere/docs/trackers/legacy.md",
    ] {
        assert!(
            root_and_rel_path(&roots, Path::new(other))
                .unwrap()
                .is_none(),
            "{other}"
        );
    }
    let (root, rel) = root_and_rel_path(&roots, Path::new("/proj/docs/boxes/d/d/x.md"))
        .unwrap()
        .unwrap();
    assert_eq!(root, roots[0]);
    assert_eq!(rel, "docs/boxes/d/d/x.md");
}

/// The `log` strings of an entry document; empty when it has none.
fn log_lines(text: &str) -> Vec<String> {
    let fm = frontmatter::parse(text).unwrap().0.unwrap();
    match fm.extra.get("log") {
        Some(Value::Array(items)) => items
            .iter()
            .map(|i| i.as_str().expect("a log item is a string").to_string())
            .collect(),
        Some(other) => panic!("log is not a list: {other}"),
        None => Vec::new(),
    }
}

#[tokio::test]
async fn a_status_update_appends_one_log_item_through_the_tool() {
    let tmp = project(&[]);
    let ctx = mk_ctx(tmp.path());
    let id = seed(&ctx, tmp.path(), ENTRY, &open_entry(), "entry", "open");
    update(&ctx, &id, json!({"status": "done"})).await.unwrap();
    let log = log_lines(&read(tmp.path(), ENTRY));
    assert_eq!(log.len(), 1, "{log:?}");
    assert!(
        log[0].starts_with(&format!("{} open -> done codescout:", today())),
        "{log:?}"
    );
}

#[tokio::test]
async fn a_body_overwrite_and_body_edits_keep_the_log() {
    let tmp = project(&[]);
    let ctx = mk_ctx(tmp.path());
    let id = seed(&ctx, tmp.path(), ENTRY, &open_entry(), "entry", "open");
    update(
        &ctx,
        &id,
        json!({"status": "waiting", "extra": {"revisit_by": "2099-01-01"}}),
    )
    .await
    .unwrap();
    let before = log_lines(&read(tmp.path(), ENTRY));
    assert_eq!(before.len(), 1);
    update(
        &ctx,
        &id,
        json!({"body": "## Decision\n\nWe pick Y after all, for reasons.\n"}),
    )
    .await
    .unwrap();
    assert_eq!(log_lines(&read(tmp.path(), ENTRY)), before);
    update(
        &ctx,
        &id,
        json!({"body_edits": [{"heading": "## Decision", "action": "edit",
            "old_string": "Y", "new_string": "Z"}]}),
    )
    .await
    .unwrap();
    let text = read(tmp.path(), ENTRY);
    assert!(text.contains("We pick Z after all"), "{text}");
    assert_eq!(log_lines(&text), before);
}

#[tokio::test]
async fn a_status_and_a_body_in_one_call_keep_the_new_item() {
    let tmp = project(&[]);
    let ctx = mk_ctx(tmp.path());
    let id = seed(&ctx, tmp.path(), ENTRY, &open_entry(), "entry", "open");
    update(
        &ctx,
        &id,
        json!({"status": "done", "body": "## Decision\n\nDone, with a new body text.\n"}),
    )
    .await
    .unwrap();
    let text = read(tmp.path(), ENTRY);
    let log = log_lines(&text);
    assert_eq!(log.len(), 1, "{text}");
    assert!(
        log[0].starts_with(&format!("{} open -> done codescout:", today())),
        "{log:?}"
    );
    assert!(text.contains("Done, with a new body text."), "{text}");
}

#[tokio::test]
async fn log_in_extra_is_refused_and_the_file_is_unchanged() {
    let tmp = project(&[]);
    let ctx = mk_ctx(tmp.path());
    let id = seed(&ctx, tmp.path(), ENTRY, &open_entry(), "entry", "open");
    let before = read(tmp.path(), ENTRY);
    let text = refusal(
        &ctx,
        &id,
        json!({"extra": {"log": ["2026-01-01 open created me"]}}),
    )
    .await;
    assert!(text.contains("\"log\""), "{text}");
    assert_eq!(read(tmp.path(), ENTRY), before);
}

#[tokio::test]
async fn a_null_log_in_extra_cannot_wipe_an_existing_log() {
    let tmp = project(&[]);
    let ctx = mk_ctx(tmp.path());
    let id = seed(&ctx, tmp.path(), ENTRY, &open_entry(), "entry", "open");
    update(
        &ctx,
        &id,
        json!({"status": "waiting", "extra": {"revisit_by": "2099-01-01"}}),
    )
    .await
    .unwrap();
    let before = read(tmp.path(), ENTRY);
    assert_eq!(log_lines(&before).len(), 1, "{before}");
    let text = refusal(&ctx, &id, json!({"extra": {"log": null}})).await;
    assert!(text.contains("\"log\""), "{text}");
    assert_eq!(read(tmp.path(), ENTRY), before, "the log survives");
}

#[tokio::test]
async fn a_second_same_day_reconfirmation_changes_nothing_through_the_tool() {
    let tmp = project(&[]);
    let ctx = mk_ctx(tmp.path());
    let id = seed(&ctx, tmp.path(), ENTRY, &open_entry(), "entry", "open");
    update(&ctx, &id, json!({"status": "open"})).await.unwrap();
    let once = read(tmp.path(), ENTRY);
    let log = log_lines(&once);
    assert_eq!(log.len(), 1, "{once}");
    assert!(
        log[0].starts_with(&format!("{} open confirmed codescout:", today())),
        "{log:?}"
    );
    update(&ctx, &id, json!({"status": "open"})).await.unwrap();
    assert_eq!(
        read(tmp.path(), ENTRY),
        once,
        "a second same-day reconfirmation leaves the file byte-identical"
    );
}

#[tokio::test]
async fn a_malformed_log_is_named_in_the_update_refusal() {
    let tmp = project(&[]);
    let ctx = mk_ctx(tmp.path());
    let broken = entry(&format!("kind: entry\n{OPEN_FIELDS}log: not a list\n"));
    let id = seed(&ctx, tmp.path(), ENTRY, &broken, "entry", "open");
    let text = refusal(&ctx, &id, json!({"status": "done"})).await;
    assert!(text.contains("`log` is not a list"), "{text}");
    assert_eq!(read(tmp.path(), ENTRY), broken);
}

async fn event(ctx: &ToolContext, id: &str, kind: &str, payload: Value) -> anyhow::Result<Value> {
    super::event_create::call(
        ctx,
        json!({"artifact_id": id, "kind": kind, "payload": payload}),
    )
    .await
}

const PLAIN: &str = "---\nkind: tracker\ntitle: T\nstatus: active\n---\n\n# T\n";
const PLAIN_REL: &str = "docs/notes/plain.md";

/// An entry that `doc(update)` has moved to `waiting`, so its log holds one item.
async fn waiting_entry(ctx: &ToolContext, root: &Path) -> (String, String) {
    let id = seed(ctx, root, ENTRY, &open_entry(), "entry", "open");
    update(
        ctx,
        &id,
        json!({"status": "waiting", "extra": {"revisit_by": "2099-01-01"}}),
    )
    .await
    .unwrap();
    let before = read(root, ENTRY);
    assert_eq!(log_lines(&before).len(), 1, "{before}");
    (id, before)
}

fn assert_entry_status_refusal(text: &str) {
    assert!(text.contains("doc(action=\"update\")"), "{text}");
    assert!(text.contains("also records it in the entry log"), "{text}");
    assert_one_remedy(text);
}

#[tokio::test]
async fn a_status_change_event_on_an_entry_is_refused_and_the_file_is_unchanged() {
    let tmp = project(&[]);
    let ctx = mk_ctx(tmp.path());
    let (id, before) = waiting_entry(&ctx, tmp.path()).await;
    let err = event(&ctx, &id, "status_change", json!({"to": "done"}))
        .await
        .unwrap_err();
    assert_entry_status_refusal(&format!("{err:#}"));
    let after = read(tmp.path(), ENTRY);
    assert_eq!(after, before, "byte-identical");
    assert_eq!(log_lines(&after), log_lines(&before));
}

#[tokio::test]
async fn a_field_patch_event_on_an_entrys_status_is_refused_and_the_file_is_unchanged() {
    let tmp = project(&[]);
    let ctx = mk_ctx(tmp.path());
    let (id, before) = waiting_entry(&ctx, tmp.path()).await;
    let err = event(
        &ctx,
        &id,
        "field_patch",
        json!({"field": "status", "to": "done"}),
    )
    .await
    .unwrap_err();
    assert_entry_status_refusal(&format!("{err:#}"));
    let after = read(tmp.path(), ENTRY);
    assert_eq!(after, before, "byte-identical");
    assert_eq!(log_lines(&after), log_lines(&before));
}

#[tokio::test]
async fn a_note_event_on_an_entry_still_works() {
    let tmp = project(&[]);
    let ctx = mk_ctx(tmp.path());
    let id = seed(&ctx, tmp.path(), ENTRY, &open_entry(), "entry", "open");
    event(&ctx, &id, "note", json!({"text": "a remark"}))
        .await
        .unwrap();
}

#[tokio::test]
async fn a_status_change_event_on_a_non_entry_document_still_works() {
    let tmp = project(&[]);
    let ctx = mk_ctx(tmp.path());
    let id = seed(&ctx, tmp.path(), PLAIN_REL, PLAIN, "tracker", "active");
    event(&ctx, &id, "status_change", json!({"to": "done"}))
        .await
        .unwrap();
    let text = read(tmp.path(), PLAIN_REL);
    assert!(has_line(&text, "status: done"), "{text}");
}

#[tokio::test]
async fn a_supersedes_link_onto_an_entry_is_refused_and_the_entry_is_unchanged() {
    let tmp = project(&[]);
    let ctx = mk_ctx(tmp.path());
    let src = seed(&ctx, tmp.path(), PLAIN_REL, PLAIN, "tracker", "active");
    let dst = seed(&ctx, tmp.path(), ENTRY, &open_entry(), "entry", "open");
    let (src_before, dst_before) = (read(tmp.path(), PLAIN_REL), read(tmp.path(), ENTRY));
    let err = super::link::call(
        &ctx,
        json!({"src_id": src, "dst_id": dst, "rel": "supersedes"}),
    )
    .await
    .unwrap_err();
    let text = format!("{err:#}");
    assert_entry_status_refusal(&text);
    assert!(
        text.contains("cite the successor in the entry body"),
        "{text}"
    );
    assert_eq!(
        read(tmp.path(), ENTRY),
        dst_before,
        "destination byte-identical"
    );
    assert_eq!(read(tmp.path(), PLAIN_REL), src_before, "source untouched");
}

#[tokio::test]
async fn a_supersedes_link_onto_a_non_entry_document_still_works() {
    let tmp = project(&[]);
    let ctx = mk_ctx(tmp.path());
    let src = seed(
        &ctx,
        tmp.path(),
        "docs/notes/src.md",
        PLAIN,
        "tracker",
        "active",
    );
    let dst = seed(&ctx, tmp.path(), PLAIN_REL, PLAIN, "tracker", "active");
    super::link::call(
        &ctx,
        json!({"src_id": src, "dst_id": dst, "rel": "supersedes"}),
    )
    .await
    .unwrap();
    let text = read(tmp.path(), PLAIN_REL);
    assert!(has_line(&text, "status: superseded"), "{text}");
}

// ---- the `ref` gate --------------------------------------------------------------------------

/// The ledger `d` whose field `case` is a `ref` to the collection `cases`.
const REF_LEDGER: &str = "---\ntitle: Decisions\nlifetime: ledger\nentry_kinds: [decision]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nfields:\n  area: {type: scalar}\n  case: {type: ref, to: cases}\n---\n\n# Decisions\n";
const CASES_README: &str = "docs/boxes/d/cases/readme.md";
const CASES: &str = "---\ntitle: Cases\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\n";
/// The one entry of `cases`, key `2026-11-01-a`.
const CASE_A: &str = "docs/boxes/d/cases/2026-11-01-a.md";
const CASE_A_TEXT: &str = "---\nentry_kind: f\ntitle: A\nstatus: open\nstatus_since: 2026-11-01\ncreated: 2026-11-01\n---\n";

/// The refusal of a `case` value that names no entry of `cases`: the one `RefProblem` text.
const NO_ENTRY: &str = "case: \"2026-11-09-nope\" is no entry of collection cases; give the key of an entry of cases, as `codescout box cases list` shows it";

/// [`project`] with the ledger `d` made [`REF_LEDGER`], beside `cases` and its one entry.
fn ref_project() -> TempDir {
    let tmp = project(&[(CASES_README, CASES), (CASE_A, CASE_A_TEXT)]);
    write(tmp.path(), README, REF_LEDGER);
    tmp
}

/// An open entry whose `case` names an entry `cases` does not have: a ref that became unfit.
fn stale_entry() -> String {
    entry(&format!(
        "kind: entry\n{OPEN_FIELDS}case: 2026-11-09-stale\n"
    ))
}

fn case_of(text: &str) -> Option<Value> {
    let fm = frontmatter::parse(text).unwrap().0.unwrap();
    fm.extra.get("case").cloned()
}

// mutation: drop the ref gate from `entry_update`, or run it after the file is written.
#[tokio::test]
async fn entry_update_refuses_an_unfit_ref_it_sets() {
    let tmp = ref_project();
    let ctx = mk_ctx(tmp.path());
    let id = seed(&ctx, tmp.path(), ENTRY, &open_entry(), "entry", "open");

    let text = refusal(&ctx, &id, json!({"extra": {"case": "2026-11-09-nope"}})).await;

    assert_eq!(text, NO_ENTRY);
    assert_eq!(read(tmp.path(), ENTRY), open_entry(), "nothing is written");
}

// mutation: pass the patch's own value to `update_entry` instead of the evaluated one; leave
// `understood` out of the answer of `update`.
#[tokio::test]
async fn entry_update_stores_the_bare_key_of_a_wrapped_one() {
    let tmp = ref_project();
    let ctx = mk_ctx(tmp.path());
    let id = seed(&ctx, tmp.path(), ENTRY, &open_entry(), "entry", "open");

    let v = update(&ctx, &id, json!({"extra": {"case": "[[2026-11-01-a]]"}}))
        .await
        .unwrap();

    assert_eq!(
        v["understood"],
        json!(["case: [[2026-11-01-a]] read as 2026-11-01-a"]),
        "{v}"
    );
    let text = read(tmp.path(), ENTRY);
    assert_eq!(case_of(&text), Some(json!("2026-11-01-a")), "{text}");

    // A bare key holds, and the answer says nothing more.
    let v = update(
        &ctx,
        &id,
        json!({"extra": {"case": "2026-11-01-a", "area": "x"}}),
    )
    .await
    .unwrap();
    assert!(v.get("understood").is_none(), "{v}");
}

// mutation: check every `ref` field the entry holds, not only the ones the patch sets.
#[tokio::test]
async fn entry_update_does_not_check_a_ref_it_does_not_set() {
    let tmp = ref_project();
    let ctx = mk_ctx(tmp.path());
    let id = seed(&ctx, tmp.path(), ENTRY, &stale_entry(), "entry", "open");

    update(&ctx, &id, json!({"title": "Pick Y"}))
        .await
        .unwrap_or_else(|e| panic!("a title edit: {e:#}"));
    update(&ctx, &id, json!({"status": "done"}))
        .await
        .unwrap_or_else(|e| panic!("a close: {e:#}"));

    let text = read(tmp.path(), ENTRY);
    assert!(has_line(&text, "title: Pick Y"), "{text}");
    assert!(has_line(&text, "status: done"), "{text}");
    assert_eq!(case_of(&text), Some(json!("2026-11-09-stale")), "{text}");
}

// mutation: evaluate a deleted field (`null`) as a value, or turn the delete into a write.
#[tokio::test]
async fn entry_update_deletes_a_stale_ref_without_checking_it() {
    let tmp = ref_project();
    let ctx = mk_ctx(tmp.path());
    let id = seed(&ctx, tmp.path(), ENTRY, &stale_entry(), "entry", "open");

    update(&ctx, &id, json!({"extra": {"case": null}}))
        .await
        .unwrap_or_else(|e| panic!("a delete: {e:#}"));

    let text = read(tmp.path(), ENTRY);
    assert_eq!(case_of(&text), None, "{text}");
}
