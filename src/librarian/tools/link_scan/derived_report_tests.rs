//! `librarian(action="link_scan")` on a checkout that reads its derived index (E4d-R5): `write=true`
//! is refused, because the index derives every citation edge from the files and holds no row to
//! materialize; the report counts the index's `edge` kinds and the legacy forms the closed grammar
//! does not take. A repository that has not opted in keeps the old scanner, byte for byte.
//!
//! Every test builds a temp project that is its own git repository, so no read touches the
//! developer's checkout.

use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;

use crate::librarian::catalog::artifact::{ArtifactRow, TestArtifactRowBuilder};
use crate::librarian::catalog::Catalog;
use crate::librarian::derived::testkit::{committed_checkout, opted_in};
use crate::librarian::tools::testfixture::{derived_ctx, id_at, plain};
use crate::librarian::tools::{
    derived_checkout, LibrarianRecoverableError, TestToolContextBuilder, ToolContext,
};
use crate::librarian::workspace::Root;

/// The old catalog's row of `rel` under `root`, at the id E3's rule gives it.
fn row(root: &Path, rel: &str) -> ArtifactRow {
    TestArtifactRowBuilder::new(&id_at(root, rel))
        .with_abs_path(root.join(rel))
        .with_kind("tracker")
        .build()
}

/// A context over `root` that WOULD read the derived index (`with_derived_reads`), its old
/// catalog holding `rows`: on a repository that has not opted in, `derived_checkout` is `None` and
/// every read takes the old path.
fn checkout_ctx(root: &Path, rows: &[ArtifactRow]) -> ToolContext {
    let cat = Catalog::open_in_memory().unwrap();
    for r in rows {
        crate::librarian::catalog::artifact::upsert(&cat, r).unwrap();
    }
    TestToolContextBuilder::new(cat)
        .with_root(Root {
            name: "r".into(),
            path: root.to_path_buf(),
        })
        .with_current_project(Arc::new(plain(root)))
        .with_derived_reads()
        .build()
}

/// The rows the old scanner owns: `artifact_link` `cites` rows and `entry_cite` rows of
/// `origin='scan'`.
fn scanner_rows(ctx: &ToolContext) -> (i64, i64) {
    let cat = ctx.catalog.lock();
    let links: i64 = cat
        .conn
        .query_row(
            "SELECT count(*) FROM artifact_link WHERE rel = 'cites'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let cites: i64 = cat
        .conn
        .query_row(
            "SELECT count(*) FROM entry_cite WHERE origin = 'scan'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    (links, cites)
}

/// Two documents the old scanner links: `b` cites `a`'s entry `Z-1` and its 16-hex id.
fn scanned_pair(root: &Path) -> Vec<(String, String)> {
    vec![
        (
            "docs/a.md".into(),
            "# A\n\n## Z-1 — the defined entry\n\nbody\n".into(),
        ),
        (
            "docs/b.md".into(),
            format!("# B\n\nSee Z-1 and `{}`.\n", id_at(root, "docs/a.md")),
        ),
    ]
}

fn refusal(err: anyhow::Error) -> String {
    err.downcast::<LibrarianRecoverableError>()
        .unwrap_or_else(|e| panic!("a refusal must be recoverable, got: {e:#}"))
        .message
}

/// E4d-R5: on an opted-in repository `write=true` is refused with the remedy, and the old catalog
/// gains no scanner row. The control is the same two files in a repository that has not opted
/// in, where the same call writes the edge, so the absence of rows is the refusal's doing.
// mutation (required): skip the refusal; the call answers and this test reds.
#[tokio::test]
async fn link_scan_write_is_refused_on_the_derived_path_with_the_remedy_and_writes_no_row() {
    // The control first: the old path writes rows from these files.
    let tmp = tempfile::tempdir().unwrap();
    let old_root = std::fs::canonicalize(tmp.path()).unwrap().join("old");
    let pair = scanned_pair(&old_root);
    let files: Vec<(&str, &str)> = pair.iter().map(|(r, t)| (r.as_str(), t.as_str())).collect();
    committed_checkout(&old_root, &files);
    let old_ctx = checkout_ctx(
        &old_root,
        &[row(&old_root, "docs/a.md"), row(&old_root, "docs/b.md")],
    );
    assert!(
        derived_checkout(&old_ctx).unwrap().is_none(),
        "precondition"
    );
    super::call(&old_ctx, json!({"write": true})).await.unwrap();
    assert_eq!(
        scanner_rows(&old_ctx).0,
        1,
        "control: the old scanner writes the b -> a edge"
    );

    // The derived path: the same files in an opted-in repository.
    let (_tmp, root) = opted_in(&[]);
    let pair = scanned_pair(&root);
    for (rel, text) in &pair {
        std::fs::create_dir_all(root.join(rel).parent().unwrap()).unwrap();
        std::fs::write(root.join(rel), text).unwrap();
    }
    let ctx = derived_ctx(
        plain(&root),
        &[row(&root, "docs/a.md"), row(&root, "docs/b.md")],
    );

    let err = super::call(&ctx, json!({"write": true})).await.unwrap_err();

    let msg = refusal(err);
    for named in [
        "write=true",
        "derived index",
        "from the files",
        "no rows",
        "omit write",
        "[[key]]",
    ] {
        assert!(msg.contains(named), "the refusal names {named:?}: {msg}");
    }
    assert_eq!(scanner_rows(&ctx), (0, 0), "the refusal writes no row");
}

/// A document that cites through every edge kind of the build, plus the legacy forms.
const CITING: &str = "# A\n\n## L-1 — local\n\nSee [[target]] and L-1.\nUnknown [[nokey]].\n\
     Undefined [[target:Z-9]].\nShared [[same]].\nAmbiguous [[logs:F-1]].\n\
     Elsewhere [[other-repo/target]].\nMalformed [[Bad Key!]].\n\
     Legacy 0123456789abcdef, [t](target.md), [m](missing.md) and target:F-1, grammar [[target:F-1]].\n";

fn citing_fixture() -> (tempfile::TempDir, std::path::PathBuf) {
    opted_in(&[
        ("docs/a.md", CITING),
        ("docs/target.md", "# Target\n\n## F-1 — entry\n"),
        ("docs/dup/same.md", "# one\n"),
        ("docs/other/same.md", "# two\n"),
        ("logs/readme.md", "# Logs\n"),
        ("logs/x-log.md", "## F-1 — x\n"),
        ("logs/y-log.md", "## F-1 — y\n"),
    ])
}

/// One finding of the derived report: the citing document `docs/a.md` by key and path.
fn finding(line: u32, kind: &str, cited: &str) -> Value {
    json!({"key": "a", "rel_path": "docs/a.md", "line": line, "kind": kind, "cited": cited,
           "rel": "cites"})
}

/// E4d-R5: the report reads the index's `edge` kinds: dangling = `unknown_key` and
/// `undefined_token`, ambiguous = `ambiguous_token` and `key_collision`, `cross_repo`, and
/// `malformed`; `legacy_forms` counts the 16-hex id, the path link to a document of the index and
/// the `<stem>:TOKEN` the grammar does not take (not the `[[target:F-1]]` cite, not the link to a
/// missing file). The old report's writer fields are absent.
// mutation: count `ambiguous_token` as dangling; count a grammar `[[key:TOKEN]]` as a stem token;
// count a path link that names no document.
#[tokio::test]
async fn link_scan_report_on_the_derived_path_counts_dangling_from_edge_kinds() {
    let (_tmp, root) = citing_fixture();
    let ctx = derived_ctx(plain(&root), &[]);

    let out = super::call(&ctx, json!({})).await.unwrap();

    let counts = &out["counts"];
    assert_eq!(
        (
            &counts["dangling"],
            &counts["ambiguous"],
            &counts["cross_repo"],
            &counts["malformed"],
            &counts["legacy_forms"],
        ),
        (&json!(2), &json!(2), &json!(1), &json!(1), &json!(3)),
        "{out:#}"
    );
    assert_eq!(
        out["dangling"],
        json!([
            finding(6, "unknown_key", "[[nokey]]"),
            finding(7, "undefined_token", "[[target:Z-9]]")
        ]),
        "{out:#}"
    );
    assert_eq!(
        out["ambiguous"],
        json!([
            finding(8, "key_collision", "[[same]]"),
            finding(9, "ambiguous_token", "[[logs:F-1]]")
        ]),
        "{out:#}"
    );
    assert_eq!(
        out["cross_repo"],
        json!([finding(10, "cross_repo", "[[other-repo/target]]")]),
        "{out:#}"
    );
    assert_eq!(
        out["malformed"],
        json!([finding(11, "malformed", "[[Bad Key!]]")]),
        "{out:#}"
    );
    let legacy = |form: &str, raw: &str| json!({"key": "a", "rel_path": "docs/a.md", "line": 12, "form": form, "raw": raw});
    // The old catalog is empty (CI's case), so no 16-hex id is dead: it is a legacy form with no
    // known document to name (E4d-R7, Fix round 1).
    let mut hex = legacy("hex_id", "0123456789abcdef");
    hex["cite_as"] = Value::Null;
    // Final review I2: a path link and a `<stem>:TOKEN` name their grammar form too.
    let mut link = legacy("path_link", "target.md");
    link["cite_as"] = json!("[[target]]");
    let mut stem = legacy("stem_token", "target:F-1");
    stem["cite_as"] = json!("[[target:F-1]]");
    assert_eq!(
        out["legacy_forms"],
        json!({
            "hex_id": 1, "dead_id": 0, "path_link": 1, "stem_token": 1, "double_qualified": 0,
            "items": [
                hex,
                link,
                stem,
            ],
        }),
        "{out:#}"
    );
    assert_eq!(counts["dangling_dead_ids"], json!(0), "{out:#}");
    assert_eq!(out["write"], json!(false));
    for gone in ["edges_missing", "edges_stale", "prefix_conflicts"] {
        assert!(out.get(gone).is_none(), "{gone} is old-path only: {out:#}");
        assert!(
            counts.get(gone).is_none(),
            "counts.{gone} is old-path only: {out:#}"
        );
    }
}

/// A document quoting a live 16-hex id (the old catalog's row of `docs/target.md`), two dead ones
/// (one on a `**Rests on:**` line), its own id, and an unknown key. `{T}` and `{A}` are filled
/// with the ids of `docs/target.md` and `docs/a.md`.
const HEX_CITING: &str = "# A\n\nLive {T} and dead 0123456789abcdef, own {A}.\n\
     Unknown [[nokey]].\n\n**Rests on:** fedcba9876543210\n";

/// The hex fixture: `docs/a.md` ([`HEX_CITING`]) and `docs/target.md`. The text needs the root,
/// so the files are written after `opted_in` commits the `.gitignore`; the index reads the
/// working tree.
fn hex_fixture() -> (tempfile::TempDir, std::path::PathBuf) {
    let (tmp, root) = opted_in(&[]);
    let text = HEX_CITING
        .replace("{T}", &id_at(&root, "docs/target.md"))
        .replace("{A}", &id_at(&root, "docs/a.md"));
    std::fs::create_dir_all(root.join("docs")).unwrap();
    std::fs::write(root.join("docs/a.md"), text).unwrap();
    std::fs::write(root.join("docs/target.md"), "# Target\n").unwrap();
    (tmp, root)
}

/// E4d-R5 with Task 1's verdict (P1, Fix round 1): a 16-hex id is judged as `audit_doc_refs`
/// judges it. One the old catalog holds is a legacy form whose item names the grammar form to use
/// (`cite_as`, the `[[key]]` of the document the id stands for); one a non-empty catalog does not
/// hold is dead: counted apart (`legacy_forms.dead_id`) and in `counts.dangling`, as the old
/// scanner counted it (`Outcome::Dangling`), with `counts.dangling_dead_ids` naming the share, and
/// in `rests_on_unresolvable` when it is a `**Rests on:**` basis. A document's own id is neither
/// (the self-citation carve-out). With an empty catalog no id is dead.
// mutation: fold dead ids back into live ones; omit `cite_as`; drop the own-id carve-out; leave
// dead ids out of `counts.dangling`.
#[tokio::test]
async fn link_scan_reports_hex_ids_by_the_lint_verdict_live_with_their_key_dead_as_dangling() {
    let (_tmp, root) = hex_fixture();
    let ctx = derived_ctx(
        plain(&root),
        &[row(&root, "docs/a.md"), row(&root, "docs/target.md")],
    );

    let out = super::call(&ctx, json!({})).await.unwrap();

    let at = |line: u32, form: &str, raw: &str| json!({"key": "a", "rel_path": "docs/a.md", "line": line, "form": form, "raw": raw});
    let mut live = at(3, "hex_id", &id_at(&root, "docs/target.md"));
    live["cite_as"] = json!("[[target]]");
    assert_eq!(
        out["legacy_forms"],
        json!({
            "hex_id": 1, "dead_id": 2, "path_link": 0, "stem_token": 0, "double_qualified": 0,
            "items": [
                at(3, "dead_id", "0123456789abcdef"),
                live,
                at(6, "dead_id", "fedcba9876543210"),
            ],
        }),
        "{out:#}"
    );
    let counts = &out["counts"];
    assert_eq!(
        (
            &counts["dangling"],
            &counts["dangling_dead_ids"],
            &counts["rests_on_unresolvable"],
            &counts["legacy_forms"],
        ),
        (&json!(3), &json!(2), &json!(1), &json!(3)),
        "{out:#}"
    );
    let dead = |line: u32, raw: &str, rel: &str| {
        json!({"key": "a", "rel_path": "docs/a.md", "line": line, "kind": "dead_id",
               "cited": raw, "rel": rel})
    };
    assert_eq!(
        out["dangling"],
        json!([
            dead(3, "0123456789abcdef", "cites"),
            finding(4, "unknown_key", "[[nokey]]"),
            dead(6, "fedcba9876543210", "rests_on"),
        ]),
        "{out:#}"
    );
    let hint = out["hint"].as_str().unwrap_or_default();
    assert!(
        hint.contains("cite_as") && hint.contains("dead"),
        "the hint names the split: {hint}"
    );
    // E4d Task 5 (t4m12): only a NON-EMPTY catalog calls an id dead; an empty one calls none.
    // mutation: say "one it does not hold is a dead_id" again.
    assert!(hint.contains("a non-empty old catalog"), "{hint}");

    // An empty old catalog (CI's case) calls no id dead, as `audit_doc_refs` does not.
    let empty = derived_ctx(plain(&root), &[]);
    let out = super::call(&empty, json!({})).await.unwrap();
    assert_eq!(
        (
            &out["legacy_forms"]["hex_id"],
            &out["legacy_forms"]["dead_id"],
            &out["counts"]["dangling"],
            &out["counts"]["dangling_dead_ids"],
        ),
        (&json!(3), &json!(0), &json!(1), &json!(0)),
        "{out:#}"
    );
}

/// In a linked-worktree session, a document's prose carries the ids the old catalog gave the MAIN
/// checkout's files (an id is a hash of the absolute path), so a live id is named from the main
/// checkout's row as well as from the worktree's: `cite_as` is the `[[key]]` the index gives the
/// document at that path (E4d Task 4 fix 1).
// mutation: read the catalog's rows against the session's git root alone.
#[tokio::test]
async fn link_scan_in_a_linked_worktree_names_the_key_of_a_main_checkout_id() {
    let (_tmp, main, wt, project) =
        crate::librarian::derived::testkit::linked_worktree(&[("docs/target.md", "# Target\n")]);
    let id = id_at(&main, "docs/target.md");
    std::fs::write(wt.join("docs/a.md"), format!("# A\n\nSee {id}.\n")).unwrap();
    let ctx = derived_ctx(project, &[row(&main, "docs/target.md")]);

    let out = super::call(&ctx, json!({})).await.unwrap();

    assert_eq!(
        out["legacy_forms"]["items"],
        json!([{"key": "a", "rel_path": "docs/a.md", "line": 3, "form": "hex_id", "raw": id,
                "cite_as": "[[target]]"}]),
        "{out:#}"
    );
}

/// E4d-R5: the derived report reads one checkout's index, so a wider scope is refused rather than
/// answered for the checkout alone (a narrowed answer would read as a complete one).
// mutation: serve the checkout for any scope.
#[tokio::test]
async fn link_scan_on_the_derived_path_refuses_a_scope_wider_than_the_checkout() {
    let (_tmp, root) = citing_fixture();
    let ctx = derived_ctx(plain(&root), &[]);
    for scope in ["repo", "umbrella", "all"] {
        let err = super::call(&ctx, json!({"scope": scope}))
            .await
            .unwrap_err();
        let msg = refusal(err);
        assert!(
            msg.contains("scope=\"project\""),
            "{scope}: the refusal names the scope it serves: {msg}"
        );
    }
    let ok = super::call(&ctx, json!({"scope": "project"}))
        .await
        .unwrap();
    assert_eq!(ok["counts"]["dangling"], json!(2), "{ok:#}");
}

/// The old-path pin (Global Constraint 1), written and run green BEFORE Task 4's code: a
/// repository that has not opted in keeps the old scanner's report and writer. The report and the
/// write run are compared whole, the temp root written `$ROOT`.
#[tokio::test]
async fn link_scan_on_the_old_path_is_unchanged() {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap().join("old");
    let pair = scanned_pair(&root);
    let files: Vec<(&str, &str)> = pair.iter().map(|(r, t)| (r.as_str(), t.as_str())).collect();
    committed_checkout(&root, &files);
    let ctx = checkout_ctx(&root, &[row(&root, "docs/a.md"), row(&root, "docs/b.md")]);
    assert!(derived_checkout(&ctx).unwrap().is_none(), "precondition");
    let rooted = |v: &Value| {
        serde_json::to_string(v)
            .unwrap()
            .replace(&root.display().to_string(), "$ROOT")
            .replace(&id_at(&root, "docs/a.md"), "$A")
            .replace(&id_at(&root, "docs/b.md"), "$B")
    };

    let report = super::call(&ctx, json!({})).await.unwrap();
    assert_eq!(rooted(&report), OLD_REPORT, "the old report changed");
    let written = super::call(&ctx, json!({"write": true})).await.unwrap();
    assert_eq!(rooted(&written), OLD_WRITE, "the old write run changed");
    assert_eq!(
        scanner_rows(&ctx).0,
        1,
        "the old writer wrote the b -> a edge"
    );
}

const OLD_REPORT: &str = concat!(
    r#"{"scope":{"applied":"project","abs_path":"$ROOT","git_root":"$ROOT","umbrella":null},"#,
    r#""write":false,"counts":{"artifacts_scanned":2,"scan_truncated":false,"unreadable":0,"#,
    r#""citations":2,"self_cites":0,"entry_edges":{"attributed":0,"outside_any_entry":2,"#,
    r#""derived":0,"written":0,"skipped_existing":0,"pruned":0,"rests_on_derived":0,"#,
    r#""rests_on_unresolvable":0},"edges_desired":1,"edges_unchanged":0,"edges_missing":1,"#,
    r#""edges_stale":0,"edges_added":0,"edges_pruned":0,"ambiguous":0,"dangling":0,"#,
    r#""cross_repo":0,"malformed_qualifier":0,"cross_repo_file_qualified":0,"#,
    r#""prefix_conflicts":0,"prefix_conflicts_live":0,"findings_window":{"offset":0,"#,
    r#""limit":50},"truncated":{"rests_on_unresolvable":false,"ambiguous":false,"#,
    r#""dangling":false,"cross_repo":false,"malformed_qualifier":false,"#,
    r#""cross_repo_file_qualified":false}},"edges_missing":[{"src_id":"$B","dst_id":"$A","#,
    r#""src":"docs/b.md","dst":"docs/a.md"}],"edges_stale":[],"rests_on_unresolvable":[],"#,
    r#""ambiguous":[],"dangling":[],"cross_repo":[],"malformed_qualifier":[],"#,
    r#""cross_repo_file_qualified":[],"ambiguous_by_source":{},"dangling_by_source":{},"#,
    r#""cross_repo_by_source":{},"malformed_qualifier_by_source":{},"#,
    r#""cross_repo_file_qualified_by_source":{},"prefix_conflicts":[],"unreadable":[],"#,
    r#""hint":"report only — pass write=true to materialize/prune the cites edges above."}"#,
);
const OLD_WRITE: &str = concat!(
    r#"{"scope":{"applied":"project","abs_path":"$ROOT","git_root":"$ROOT","umbrella":null},"#,
    r#""write":true,"counts":{"artifacts_scanned":2,"scan_truncated":false,"unreadable":0,"#,
    r#""citations":2,"self_cites":0,"entry_edges":{"attributed":0,"outside_any_entry":2,"#,
    r#""derived":0,"written":0,"skipped_existing":0,"pruned":0,"rests_on_derived":0,"#,
    r#""rests_on_unresolvable":0},"edges_desired":1,"edges_unchanged":0,"edges_missing":1,"#,
    r#""edges_stale":0,"edges_added":1,"edges_pruned":0,"ambiguous":0,"dangling":0,"#,
    r#""cross_repo":0,"malformed_qualifier":0,"cross_repo_file_qualified":0,"#,
    r#""prefix_conflicts":0,"prefix_conflicts_live":0,"findings_window":{"offset":0,"#,
    r#""limit":50},"truncated":{"rests_on_unresolvable":false,"ambiguous":false,"#,
    r#""dangling":false,"cross_repo":false,"malformed_qualifier":false,"#,
    r#""cross_repo_file_qualified":false}},"edges_missing":[{"src_id":"$B","dst_id":"$A","#,
    r#""src":"docs/b.md","dst":"docs/a.md"}],"edges_stale":[],"rests_on_unresolvable":[],"#,
    r#""ambiguous":[],"dangling":[],"cross_repo":[],"malformed_qualifier":[],"#,
    r#""cross_repo_file_qualified":[],"ambiguous_by_source":{},"dangling_by_source":{},"#,
    r#""cross_repo_by_source":{},"malformed_qualifier_by_source":{},"#,
    r#""cross_repo_file_qualified_by_source":{},"prefix_conflicts":[],"unreadable":[],"#,
    r#""hint":"edges written as rel=\"cites\" (scanner-owned). Re-running with the SAME scope "#,
    r#"and limit adds nothing new; a wider run can add and prune more, since both ends of an "#,
    r#"edge must be scanned for it to be judged."}"#,
);

/// A ledger that `rekey_prefix` can re-key, and a document `delete` can preview.
const LEDGER: &str = "---\nkind: tracker\nentry_prefix: T\n---\n\n## T-1 — a\n\nsee T-1\n";

/// What `rekey_prefix` (apply) tells the caller to do next, and what the `delete` preview says of
/// the scan rows, over `ctx` whose checkout holds [`LEDGER`] at `docs/ledger.md` under `root`.
async fn agent_texts(ctx: &ToolContext, root: &Path) -> (String, String) {
    let id = id_at(root, "docs/ledger.md");
    let preview = crate::librarian::tools::delete::call(ctx, json!({"id": id}))
        .await
        .unwrap();
    let rekeyed = crate::librarian::tools::rekey_prefix::call(
        ctx,
        json!({"id": id, "from": "T", "to": "SRI", "force": true}),
    )
    .await
    .unwrap();
    (
        rekeyed["next_step"].as_str().unwrap().to_owned(),
        preview["recoverable"].as_str().unwrap().to_owned(),
    )
}

/// E4d-R1: on a checkout that reads its derived index, the agent texts of `rekey_prefix` and the
/// `delete` preview no longer send the caller to a write-mode `link_scan`, which is refused there;
/// a repository that has not opted in keeps both texts as they were.
// mutation: send the derived path to `link_scan(write=true)` again in either text.
#[tokio::test]
async fn the_agent_texts_on_the_derived_path_send_no_caller_to_a_write_mode_link_scan() {
    let (_tmp, root) = opted_in(&[("docs/ledger.md", LEDGER)]);
    let ctx = derived_ctx(plain(&root), &[row(&root, "docs/ledger.md")]);
    let (next_step, recoverable) = agent_texts(&ctx, &root).await;
    assert!(
        !next_step.contains("link_scan") && next_step.contains("derived index"),
        "{next_step}"
    );
    assert!(
        !recoverable.contains("link_scan") && recoverable.contains("derived index"),
        "{recoverable}"
    );

    let tmp = tempfile::tempdir().unwrap();
    let old_root = std::fs::canonicalize(tmp.path()).unwrap().join("old");
    committed_checkout(&old_root, &[("docs/ledger.md", LEDGER)]);
    let old_ctx = checkout_ctx(&old_root, &[row(&old_root, "docs/ledger.md")]);
    let (old_next, old_recoverable) = agent_texts(&old_ctx, &old_root).await;
    assert_eq!(
        old_next,
        "Citing files outside this ledger were not touched. Repoint them, then run \
         librarian(action=\"link_scan\", write=true) to re-derive the citation edges."
    );
    assert!(
        old_recoverable.contains(
            "Of the outgoing entry citations, origin='scan' rows are re-derived by a write-mode \
             link_scan; the entry_cite_out_unrebuildable ones are rebuilt by nothing"
        ),
        "{old_recoverable}"
    );
}

/// E4d Task 5: the guide text a `link_scan` call is delivered (librarian) and the one a tracker
/// `doc(link)` is delivered (tracker-conventions) say what a derived-index checkout does, read from
/// the code: `write=true` is refused there (a real call's refusal), and the reference names every
/// top-level field the derived report gives that the old report does not.
// mutation: drop the derived-index clause from either section.
#[tokio::test]
async fn the_guides_delivered_to_link_scan_and_to_a_tracker_link_say_what_the_derived_path_does() {
    use crate::prompts::guide_index::GUIDE_INDEX;
    use std::collections::BTreeSet;

    let sections = |topic: &str, sel: &str, result: Value| -> String {
        GUIDE_INDEX
            .match_sections(topic, Some(sel), &result)
            .iter()
            .map(|s| s.body)
            .collect()
    };
    let reference = sections("librarian", "librarian.link_scan", json!({}));
    let cross_linking = sections(
        "tracker-conventions",
        "doc.link",
        json!({"abs_path": "docs/trackers/x.md"}),
    );
    assert!(!reference.is_empty() && !cross_linking.is_empty());

    let (_tmp, root) = citing_fixture();
    let ctx = derived_ctx(plain(&root), &[]);
    let derived = super::call(&ctx, json!({})).await.unwrap();
    let refused = refusal(super::call(&ctx, json!({"write": true})).await.unwrap_err());
    assert!(refused.contains("write=true is refused"), "{refused}");

    let tmp = tempfile::tempdir().unwrap();
    let old_root = std::fs::canonicalize(tmp.path()).unwrap().join("old");
    committed_checkout(&old_root, &[("docs/a.md", "# A\n\nSee Z-1.\n")]);
    let old_ctx = checkout_ctx(&old_root, &[row(&old_root, "docs/a.md")]);
    assert!(
        derived_checkout(&old_ctx).unwrap().is_none(),
        "precondition"
    );
    let old = super::call(&old_ctx, json!({})).await.unwrap();

    let keys = |r: &Value| -> BTreeSet<String> { r.as_object().unwrap().keys().cloned().collect() };
    let added: Vec<String> = keys(&derived).difference(&keys(&old)).cloned().collect();
    assert!(!added.is_empty(), "{derived:#}");
    for field in &added {
        assert!(
            reference.contains(&format!("`{field}`")),
            "the reference names `{field}`, which the derived report gives:\n{reference}"
        );
    }
    let says_refused = |text: &str| {
        text.split(". ").any(|s| {
            s.contains("derived-index checkout") && s.contains("write=true") && s.contains("refuse")
        })
    };
    for (name, text) in [("reference", &reference), ("cross-linking", &cross_linking)] {
        assert!(
            says_refused(text),
            "the {name} text says write=true is refused on a derived-index checkout:\n{text}"
        );
    }
}

/// E4d Task 5 fix 1 (I2, P26): on a derived-index checkout a bare token cites only an entry of the
/// document that writes it. `L-1`, defined in `a.md`, is a `local` edge; `F-1`, defined only in
/// `target.md`, makes no edge and no finding (`Resolution::NotLocal`). The guide text a tracker
/// `doc(link)` and a tracker `doc(update_entry)` are delivered says exactly that.
// mutation: store a NotLocal bare token as an `undefined_token` edge (build.rs `edge_kind`).
#[tokio::test]
async fn a_bare_token_naming_another_documents_entry_makes_no_edge_and_the_guides_say_so() {
    use crate::prompts::guide_index::GUIDE_INDEX;

    let (_tmp, root) = opted_in(&[
        ("docs/a.md", "# A\n\n## L-1 — local\n\nSee L-1 and F-1.\n"),
        ("docs/target.md", "# Target\n\n## F-1 — entry\n"),
    ]);
    let ctx = derived_ctx(plain(&root), &[]);

    let out = super::call(&ctx, json!({})).await.unwrap();

    let counts = &out["counts"];
    assert_eq!(counts["by_kind"], json!({"local": 1}), "{out:#}");
    assert_eq!(
        (
            &counts["dangling"],
            &counts["ambiguous"],
            &counts["legacy_forms"]
        ),
        (&json!(0), &json!(0), &json!(0)),
        "{out:#}"
    );

    const CLAUSE: &str = "a bare token cites only an entry of its own document";
    let tracker = json!({"abs_path": "docs/trackers/x.md"});
    for sel in ["doc.link", "doc.update_entry"] {
        let text: String = GUIDE_INDEX
            .match_sections("tracker-conventions", Some(sel), &tracker)
            .iter()
            .map(|s| s.body)
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        assert!(
            text.contains(CLAUSE),
            "the text `{sel}` is delivered says `{CLAUSE}`:\n{text}"
        );
    }
}
/// One legacy-form item of `docs/a.md` (key `a`), with its `cite_as` where the form carries one.
fn item_of_a(line: u32, form: &str, raw: &str, cite_as: Option<Value>) -> Value {
    let mut item = json!({"key": "a", "rel_path": "docs/a.md", "line": line, "form": form,
                          "raw": raw});
    if let Some(cite_as) = cite_as {
        item["cite_as"] = cite_as;
    }
    item
}

/// Final review I1 (t4m13), the `link_scan` half: a 16-hex id of a document whose key another
/// document also holds gets `cite_as: null` (that key names neither holder alone), and the id of a
/// document whose key is its own gets that `[[key]]`. `audit_doc_refs` gives the same answer for the
/// same input (`legacy_id_tests::a_hex_id_of_a_document_whose_key_is_shared_gets_no_key_advice`).
// mutation: give `cite_as` the key whatever its holder count (drop the `holders == 1` filter).
#[tokio::test]
async fn link_scan_gives_no_cite_as_for_the_hex_id_of_a_document_whose_key_is_shared() {
    let (_tmp, root) = opted_in(&[
        ("docs/plan.md", "# Plan\n"),
        ("docs/dup/same.md", "# one\n"),
        ("docs/other/same.md", "# two\n"),
    ]);
    let plan = id_at(&root, "docs/plan.md");
    let same = id_at(&root, "docs/dup/same.md");
    std::fs::write(
        root.join("docs/a.md"),
        format!("# A\n\nShared {same}.\nUnique {plan}.\n"),
    )
    .unwrap();
    let ctx = derived_ctx(
        plain(&root),
        &[row(&root, "docs/plan.md"), row(&root, "docs/dup/same.md")],
    );

    let out = super::call(&ctx, json!({})).await.unwrap();

    assert_eq!(
        out["legacy_forms"]["items"],
        json!([
            item_of_a(3, "hex_id", &same, Some(Value::Null)),
            item_of_a(4, "hex_id", &plan, Some(json!("[[plan]]"))),
        ]),
        "{out:#}"
    );
}

/// Final review I2 (spec § grammar: "`link_scan` reports them as lint with the grammar form to
/// use"): a markdown link to a document of the index takes that document's `[[key]]`, and a
/// `<stem>:TOKEN` takes `[[key:TOKEN]]` of the one document whose file stem is `<stem>`. `cite_as`
/// is null where the key is shared or several documents have the stem, and the hint says so.
// mutation: give a path link no `cite_as`; give a shared key's document its key; give a stem that
// several documents have the key of the first.
#[tokio::test]
async fn link_scan_gives_path_links_and_stem_tokens_the_grammar_form_to_use() {
    let (_tmp, root) = opted_in(&[
        (
            "docs/a.md",
            "# A\n\nLinks [p](plan.md) and [s](dup/same.md).\nTokens plan:F-1 and same:F-2.\n",
        ),
        ("docs/plan.md", "# Plan\n\n## F-1 — one\n"),
        ("docs/dup/same.md", "# one\n\n## F-2 — two\n"),
        ("docs/other/same.md", "# two\n"),
    ]);
    let ctx = derived_ctx(plain(&root), &[]);

    let out = super::call(&ctx, json!({})).await.unwrap();

    assert_eq!(
        out["legacy_forms"]["items"],
        json!([
            item_of_a(3, "path_link", "dup/same.md", Some(Value::Null)),
            item_of_a(3, "path_link", "plan.md", Some(json!("[[plan]]"))),
            item_of_a(4, "stem_token", "plan:F-1", Some(json!("[[plan:F-1]]"))),
            item_of_a(4, "stem_token", "same:F-2", Some(Value::Null)),
        ]),
        "{out:#}"
    );
    let hint = out["hint"].as_str().unwrap_or_default();
    assert!(
        hint.contains("a null cite_as") && hint.contains("shared") && hint.contains("not unique"),
        "the hint says what a null cite_as means: {hint}"
    );
}

/// Final review I3 (t4m6): with a derived index all code is literal (the grammar parses no code,
/// spec § grammar "Escape"), so a legacy form in inline code or in a fenced block is no lint item,
/// and a dead id there is not dangling. The same forms in prose are.
// mutation: keep the inline-code hits (drop the `in_code` skip in `legacy_forms`).
#[tokio::test]
async fn link_scan_counts_no_legacy_form_written_in_code() {
    let text = "# A\n\nExample `[[target:F-1]]` and `0123456789abcdef`.\n\n```\n\
                target:F-1 and fedcba9876543210\n```\n\nReal target:F-1 and fedcba9876543210.\n";
    let (_tmp, root) = opted_in(&[
        ("docs/a.md", text),
        ("docs/target.md", "# Target\n\n## F-1 — entry\n"),
    ]);
    let ctx = derived_ctx(plain(&root), &[row(&root, "docs/target.md")]);

    let out = super::call(&ctx, json!({})).await.unwrap();

    assert_eq!(
        out["legacy_forms"]["items"],
        json!([
            item_of_a(9, "dead_id", "fedcba9876543210", None),
            item_of_a(9, "stem_token", "target:F-1", Some(json!("[[target:F-1]]"))),
        ]),
        "{out:#}"
    );
    let counts = &out["counts"];
    assert_eq!(
        (
            &counts["dangling"],
            &counts["dangling_dead_ids"],
            &counts["legacy_forms"],
        ),
        (&json!(1), &json!(1), &json!(2)),
        "{out:#}"
    );
}

/// t4m11: a dead id counts in `rests_on_unresolvable` by the rule the index gives an edge its
/// `rests_on` rel (`relation_labels` and `rel_of_label`, through `derived::build::line_rels`): a
/// continuation line of a wrapped `**Rests on:**` paragraph is part of it; a list item, a quote and
/// a prose line that only contain the text are not.
// mutation: judge the line by `contains("**Rests on:**")` again.
#[tokio::test]
async fn a_dead_id_rests_on_by_the_rule_the_index_builds_rests_on_edges_with() {
    let text = "# A\n\n**Rests on:** [[target]] and\nfedcba9876543210\n\n\
                - **Rests on:** 0123456789abcdef\n\n> **Rests on:** 1111111111111111\n\n\
                Prose **Rests on:** 2222222222222222\n";
    let (_tmp, root) = opted_in(&[("docs/a.md", text), ("docs/target.md", "# Target\n")]);
    let ctx = derived_ctx(plain(&root), &[row(&root, "docs/target.md")]);

    let out = super::call(&ctx, json!({})).await.unwrap();

    let dead = |line: u32, raw: &str, rel: &str| {
        json!({"key": "a", "rel_path": "docs/a.md", "line": line, "kind": "dead_id",
               "cited": raw, "rel": rel})
    };
    assert_eq!(
        out["dangling"],
        json!([
            dead(4, "fedcba9876543210", "rests_on"),
            dead(6, "0123456789abcdef", "cites"),
            dead(8, "1111111111111111", "cites"),
            dead(10, "2222222222222222", "cites"),
        ]),
        "{out:#}"
    );
    assert_eq!(out["counts"]["rests_on_unresolvable"], json!(1), "{out:#}");
}
/// t5m11 and O3: on a derived-index checkout a `<stem>:TOKEN` naming a file that lacks the entry
/// is a `stem_token` lint item and never dangling, and an undefined bare token is no finding; only
/// an undefined `[[key:TOKEN]]` is dangling. The guide text a tracker `doc(update_entry)` and a
/// tracker `doc(append_entry)` are delivered says "dangling" of the other two shapes only for a
/// checkout without a derived index.
// mutation: drop the "Without a derived index" routing from either sentence.
#[tokio::test]
async fn the_guides_say_dangling_of_a_stem_token_and_a_bare_token_only_without_a_derived_index() {
    use crate::prompts::guide_index::GUIDE_INDEX;

    let (_tmp, root) = opted_in(&[
        (
            "docs/a.md",
            "# A\n\nStem target:F-9, bare Z-9, grammar [[target:F-8]].\n",
        ),
        ("docs/target.md", "# Target\n\n## F-1 — entry\n"),
    ]);
    let ctx = derived_ctx(plain(&root), &[]);

    let out = super::call(&ctx, json!({})).await.unwrap();

    assert_eq!(
        out["dangling"],
        json!([finding(3, "undefined_token", "[[target:F-8]]")]),
        "{out:#}"
    );
    assert_eq!(
        out["legacy_forms"]["items"],
        json!([item_of_a(
            3,
            "stem_token",
            "target:F-9",
            Some(json!("[[target:F-9]]"))
        )]),
        "{out:#}"
    );

    let tracker = json!({"abs_path": "docs/trackers/x.md"});
    let delivered = |sel: &str| -> String {
        GUIDE_INDEX
            .match_sections("tracker-conventions", Some(sel), &tracker)
            .iter()
            .map(|s| s.body)
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    for (sel, old_path_claim, derived_claim) in [
        (
            "doc.update_entry",
            "lacking the entry is **dangling**",
            "`<stem>:TOKEN` is lint, not dangling",
        ),
        (
            "doc.append_entry",
            "undefined-but-cited id is **dangling**",
            "an undefined bare token is no finding",
        ),
    ] {
        let text = delivered(sel);
        let claims: Vec<&str> = text
            .split(". ")
            .filter(|s| s.contains(old_path_claim))
            .collect();
        assert!(
            !claims.is_empty(),
            "`{sel}` is delivered {old_path_claim:?}:\n{text}"
        );
        for claim in claims {
            assert!(
                claim.contains("Without a derived index"),
                "`{sel}`: {old_path_claim:?} is said without its path: {claim}"
            );
        }
        assert!(
            text.contains(derived_claim),
            "`{sel}` is delivered {derived_claim:?}:\n{text}"
        );
    }
}
