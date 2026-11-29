//! doctor over several checkouts (E4d Task 3c): the corpus of each scope class, each member
//! served from its own store (`summary.served`), the key checks per checkout, a pending and a
//! failed member, the exposure corpus across the umbrella, and `cross_root_cites` from the
//! derived `cross_repo` edges. Every test goes through `call`, so what it asserts is the report.

use super::*;
use crate::librarian::catalog::artifact::TestArtifactRowBuilder;
use crate::librarian::derived::guard::IGNORE_LINE;
use crate::librarian::derived::reader::{open_fresh, Fresh};
use crate::librarian::derived::testkit::{committed_checkout, git, linked_worktree};
use crate::librarian::tools::doc_ref::OldIds;
use crate::librarian::tools::find_derived::find_derived_tests::{
    base_of, in_umbrella, member, member_not_opted_in, umbrella_ctx, umbrella_ctx_with,
};
use crate::librarian::tools::testfixture::{derived_ctx, plain, BROKEN_INDEX_REFUSAL};

/// A document whose fence is never closed: `unterminated_fence` names it, so each member's
/// documents show up in the report one row each.
const FENCE: &str = "---\nkind: spec\nstatus: active\ntitle: F\n---\n# F\n\n```\nnever closed\n";

/// A plain document (no finding of its own), for the key checks.
const KEY_DOC: &str = "---\nkind: spec\nstatus: active\ntitle: T\n---\n# T\n";

/// A document: frontmatter (`kind`, `status`, `title`, plus `extra` lines) and a body.
fn doc(kind: &str, status: &str, title: &str, extra: &str, body: &str) -> String {
    format!("---\nkind: {kind}\nstatus: {status}\ntitle: {title}\n{extra}---\n# {title}\n\n{body}")
}

/// The rows of `report` whose check is `check`.
fn rows<'a>(report: &'a Value, check: &str) -> Vec<&'a Value> {
    report["violations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v["check"] == check)
        .collect()
}

/// `(checkout, path)` of each row of `check`, sorted: `-` for a row of the session's own
/// checkout (no `checkout` field).
fn located(report: &Value, check: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = rows(report, check)
        .iter()
        .map(|v| {
            (
                v["checkout"].as_str().unwrap_or("-").to_string(),
                v["path"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    out.sort();
    out
}

/// `summary.served` as `(member, source)` pairs, in order.
fn served_of(report: &Value) -> Vec<(String, String)> {
    report["summary"]["served"]
        .as_array()
        .unwrap_or_else(|| panic!("summary.served must be a list: {}", report["summary"]))
        .iter()
        .map(|e| {
            (
                e["member"].as_str().unwrap().to_string(),
                e["source"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

/// `summary.not_run` as `(check, scope, reason)`, in order.
fn not_run_of(report: &Value) -> Vec<(String, String, String)> {
    report["summary"]["not_run"]
        .as_array()
        .unwrap_or_else(|| panic!("summary.not_run must be a list: {}", report["summary"]))
        .iter()
        .map(|e| {
            (
                e["check"].as_str().unwrap().to_string(),
                e["scope"].as_str().unwrap().to_string(),
                e["reason"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
    items
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

/// Write `files` in the checkout at `root` and commit exactly them (never `add -A`: a linked
/// worktree inside the checkout would be added as an embedded repository).
fn commit_in(root: &Path, files: &[(&str, &str)]) {
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let mut add = vec!["add", "--"];
    add.extend(files.iter().map(|(rel, _)| *rel));
    git(root, &add);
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
            "more",
        ],
    );
}

/// E4d-R4, `scope=project`: the report covers the session's checkout; the umbrella's members
/// are read too (the exposure corpus is not narrowed, Ruling 17) and say so in `served`, but a
/// member's own findings are not the project's.
// mutation: report the sibling's rows at `scope=project`; leave the sibling out of `served`.
#[tokio::test]
async fn doctor_scope_project_corpus_is_the_sessions_checkout() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let alpha = member(&base, "alpha", "alpha", &[("docs/notes/fence.md", FENCE)]);
    let sib = member(&base, "sib", "sib", &[("docs/notes/sib-fence.md", FENCE)]);
    let ctx = umbrella_ctx(in_umbrella(&alpha), &[&alpha, &sib], &[], true);

    let report = call(&ctx, json!({"scope": "project"})).await.unwrap();

    assert_eq!(
        located(&report, "unterminated_fence"),
        pairs(&[("-", "docs/notes/fence.md")]),
        "{report:#}"
    );
    assert_eq!(
        served_of(&report),
        pairs(&[("alpha", "derived"), ("sib", "derived")])
    );
}

/// E4d-R4, `scope=repo`: every checkout of the session's repository, each from its own index:
/// the session's linked worktree, the main checkout, and a second linked worktree outside the
/// main checkout (which the roots of the old repo scope do not hold). A document only the far
/// worktree holds is reported, named by that checkout.
// mutation: leave the repository's other worktrees out of the corpus; admit them by the roots only.
#[tokio::test]
async fn doctor_scope_repo_corpus_is_every_checkout_of_the_repository() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let main = base.join("main");
    let ignore = format!("{IGNORE_LINE}\n.worktrees/\n");
    committed_checkout(
        &main,
        &[
            (".gitignore", ignore.as_str()),
            (".codescout/repo.toml", "name = \"repo\"\n"),
            ("docs/notes/shared.md", FENCE),
        ],
    );
    let feat = main.join(".worktrees/feat");
    let far = base.join("far");
    for (branch, path) in [("feat", &feat), ("far", &far)] {
        git(
            &main,
            &[
                "worktree",
                "add",
                "--quiet",
                "-b",
                branch,
                path.to_str().unwrap(),
            ],
        );
    }
    commit_in(&far, &[("docs/notes/far-only.md", FENCE)]);
    let feat = std::fs::canonicalize(&feat).unwrap();
    let project = crate::librarian::current_project::resolve(
        &feat,
        &crate::librarian::workspace::WorkspaceConfig::default(),
    )
    .unwrap();
    assert_eq!(project.main_root.as_deref(), Some(main.as_path()));
    let ctx = derived_ctx(project, &[]);

    let report = call(&ctx, json!({"scope": "repo"})).await.unwrap();

    assert_eq!(
        located(&report, "unterminated_fence"),
        pairs(&[
            ("-", "docs/notes/shared.md"),
            ("repo (far)", "docs/notes/far-only.md"),
            ("repo (far)", "docs/notes/shared.md"),
            ("repo (main checkout)", "docs/notes/shared.md"),
        ]),
        "{report:#}"
    );
    assert_eq!(
        served_of(&report),
        pairs(&[
            ("repo", "derived"),
            ("repo (main checkout)", "derived"),
            ("repo (far)", "derived"),
        ])
    );
}

/// E4d-R4, `scope=umbrella`: the fan-out over every member, each member's rows named by its
/// checkout and keeping the old id (a key of another repository does not address the document).
// mutation: drop the sibling's rows at `scope=umbrella`; name them without `checkout`.
#[tokio::test]
async fn doctor_scope_umbrella_corpus_is_every_member() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let alpha = member(&base, "alpha", "alpha", &[("docs/notes/fence.md", FENCE)]);
    let sib = member(&base, "sib", "sib", &[("docs/notes/sib-fence.md", FENCE)]);
    let ctx = umbrella_ctx(in_umbrella(&alpha), &[&alpha, &sib], &[], true);

    let report = call(&ctx, json!({"scope": "umbrella"})).await.unwrap();

    assert_eq!(
        located(&report, "unterminated_fence"),
        pairs(&[
            ("-", "docs/notes/fence.md"),
            ("sib", "docs/notes/sib-fence.md")
        ]),
        "{report:#}"
    );
    let sib_row = rows(&report, "unterminated_fence")
        .into_iter()
        .find(|v| v["checkout"] == "sib")
        .unwrap();
    assert_eq!(sib_row["key"], "sib-fence");
    assert_eq!(
        sib_row["artifact_id"],
        OldIds::for_root(&sib)
            .id_for("docs/notes/sib-fence.md")
            .as_str()
    );
    assert_eq!(
        served_of(&report),
        pairs(&[("alpha", "derived"), ("sib", "derived")])
    );
}

/// E4d-R4 for a linked-worktree session (ruling P16): `scope=project` is the worktree and the
/// main checkout, as the old project scope is, and the main checkout is read from its own index:
/// a document committed only there is reported, named by it.
// mutation: drop the main checkout from a worktree session's corpus.
#[tokio::test]
async fn doctor_in_a_linked_worktree_scope_project_corpus_adds_the_main_checkout() {
    let (_tmp, main, _wt, project) = linked_worktree(&[("docs/notes/fence.md", FENCE)]);
    commit_in(&main, &[("docs/notes/main-only.md", FENCE)]);
    let ctx = derived_ctx(project, &[]);

    let report = call(&ctx, json!({})).await.unwrap();

    assert_eq!(
        located(&report, "unterminated_fence"),
        pairs(&[
            ("-", "docs/notes/fence.md"),
            ("checkout", "docs/notes/fence.md"),
            ("checkout", "docs/notes/main-only.md"),
        ]),
        "{report:#}"
    );
    assert_eq!(
        served_of(&report),
        pairs(&[("feat", "derived"), ("checkout", "derived")])
    );
}
/// t3cm3: in a worktree session the worktree copy and the main copy of a home have one old id
/// (both are the hash of the main checkout's path while the worktree has no catalog row), so a
/// `TRACKED` home named by hex is judged in the citing record's own checkout. Here the home is
/// open in the main checkout and closed in the worktree: the main copy of the record is silent,
/// the worktree's is reported.
// mutation: look the old id up in every member, the session's first (ignore `doc.member`).
#[tokio::test]
async fn a_tracked_home_named_by_hex_is_judged_in_the_citing_records_own_checkout() {
    const HOME: &str = "docs/plans/home.md";
    const BUG: &str = "docs/issues/2026-02-01-tracked.md";
    let open = doc("plan", "active", "Home", "", "Work.\n");
    let (_tmp, main, wt, project) = linked_worktree(&[(HOME, open.as_str())]);
    let id = OldIds::for_root(&main).id_for(HOME);
    let bug = doc(
        "bug",
        "fixed",
        "Tracked",
        &format!("unverified: \"TRACKED {id}\"\n"),
        "Body.\n",
    );
    commit_in(&main, &[(BUG, bug.as_str())]);
    std::fs::create_dir_all(wt.join("docs/issues")).unwrap();
    std::fs::write(wt.join(BUG), &bug).unwrap();
    std::fs::write(wt.join(HOME), doc("plan", "done", "Home", "", "Done.\n")).unwrap();
    let ctx = derived_ctx(project, &[]);

    let report = call(&ctx, json!({})).await.unwrap();

    assert_eq!(
        located(&report, "terminal_status_with_caveat"),
        pairs(&[("-", BUG)]),
        "{report:#}"
    );
    let row = rows(&report, "terminal_status_with_caveat")[0];
    assert!(
        row["detail"].as_str().is_some_and(|d| d.contains("`done`")),
        "the worktree's record is judged against the worktree's home: {row:#}"
    );
}

/// E4d-R16: a member that has opted in is served from its index (an old-catalog row of it is
/// replaced, and its index-only document is reported by key and checkout), and a member that has
/// not is `not_opted_in` in `served` (E7e-1; its row keeps the old naming in the scans that still
/// read the old catalog). The call does not fall back whole, as `find` does.
// mutation: send the whole call to the old catalog when one member has not opted in; leave the
// old-catalog member out of `served`; keep the opted-in member's catalog row beside its document.
#[tokio::test]
async fn doctor_umbrella_serves_each_member_from_its_own_store_and_says_so() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let alpha = member(&base, "alpha", "alpha", &[("docs/notes/fence.md", FENCE)]);
    let dsib = member(&base, "dsib", "dsib", &[("docs/notes/d-fence.md", FENCE)]);
    let osib = member_not_opted_in(&base, "osib", "osib");
    std::fs::create_dir_all(osib.join("docs/notes")).unwrap();
    std::fs::write(osib.join("docs/notes/o-fence.md"), FENCE).unwrap();
    let catalog = [
        TestArtifactRowBuilder::new("00000000000000c1")
            .with_abs_path(osib.join("docs/notes/o-fence.md"))
            .build(),
        TestArtifactRowBuilder::new("00000000000000d1")
            .with_abs_path(dsib.join("docs/notes/d-fence.md"))
            .build(),
    ];
    let ctx = umbrella_ctx(in_umbrella(&alpha), &[&alpha, &dsib, &osib], &catalog, true);

    let report = call(&ctx, json!({"scope": "umbrella"})).await.unwrap();

    assert_eq!(
        served_of(&report),
        pairs(&[
            ("alpha", "derived"),
            ("dsib", "derived"),
            ("osib", "not_opted_in")
        ])
    );
    let o_fence = osib.join("docs/notes/o-fence.md").display().to_string();
    // E7e-1: the old row of `osib` (an unterminated fence on disk) is read by no check.
    assert_eq!(
        located(&report, "unterminated_fence"),
        pairs(&[
            ("-", "docs/notes/fence.md"),
            ("dsib", "docs/notes/d-fence.md"),
        ]),
        "{report:#}"
    );
    let fences = rows(&report, "unterminated_fence");
    assert!(
        fences
            .iter()
            .all(|v| v["path"] != o_fence.as_str() && v["artifact_id"] != "00000000000000c1"),
        "no finding is read from the old row of a member that has not opted in: {fences:?}"
    );
    assert!(
        !report.to_string().contains("00000000000000c1"),
        "{report:#}"
    );
    assert!(
        fences
            .iter()
            .all(|v| v["artifact_id"] != "00000000000000d1"),
        "the opted-in member's catalog row is replaced by its document: {fences:?}"
    );
}

/// `open_fresh`, held three seconds for a member whose directory is `slow`: past a 1 s fan-out
/// budget, so that member is pending. The thread finishes on its own after the test.
fn open_slowly(root: &Path) -> anyhow::Result<Fresh> {
    if root.file_name() == Some(std::ffi::OsStr::new("slow")) {
        std::thread::sleep(std::time::Duration::from_secs(3));
    }
    open_fresh(root)
}

/// E4d-R14/R16 with real failures: a member whose `derived.db` is not a database, one whose git
/// config does not parse (its opt-in cannot be read, ruling P16), and one still opening at the
/// deadline. The report exists; each is served from the old catalog and named `failed` or
/// `pending` in `served`, and its key checks are in `not_run` under its name, for a reason that
/// names no path; the session's own checkout is still read and its key checks ran.
// mutation: refuse the whole call when one member's opt-in cannot be read (`members_of`); serve a
// failed member silently, with no `served` entry; drop its `not_run` entries.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn doctor_umbrella_reports_a_pending_and_a_failed_member() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let alpha = member(&base, "alpha", "alpha", &[("docs/notes/fence.md", FENCE)]);
    let broken = member(&base, "broken", "broken", &[]);
    crate::librarian::tools::testfixture::break_derived_index(&broken);
    let badgit = member(&base, "badgit", "badgit", &[]);
    std::fs::write(
        badgit.join(".git/config"),
        "[core\n\trepositoryformatversion = x\n",
    )
    .unwrap();
    let slow = member(&base, "slow", "slow", &[]);
    open_fresh(&alpha).unwrap();
    // 2 s: a fan-out budget of 1 s.
    let ctx = umbrella_ctx_with(
        in_umbrella(&alpha),
        &[&alpha, &broken, &badgit, &slow],
        &[],
        true,
        Some(2),
    );

    let report = crate::librarian::tools::find_derived::MEMBER_OPENER
        .scope(open_slowly, call(&ctx, json!({"scope": "umbrella"})))
        .await
        .expect("a member that cannot be read must not refuse the report");

    assert_eq!(
        served_of(&report),
        pairs(&[
            ("alpha", "derived"),
            ("broken", "failed"),
            ("badgit", "failed"),
            ("slow", "pending"),
        ])
    );
    let not_run = not_run_of(&report);
    let scopes: Vec<(&str, &str)> = not_run
        .iter()
        .map(|(c, s, _)| (c.as_str(), s.as_str()))
        .collect();
    assert_eq!(
        scopes,
        [
            ("duplicate_key", "broken"),
            ("invalid_key", "broken"),
            ("duplicate_key", "badgit"),
            ("invalid_key", "badgit"),
            ("duplicate_key", "slow"),
            ("invalid_key", "slow"),
        ]
    );
    let base_text = base.to_string_lossy().into_owned();
    for (_, scope, reason) in &not_run {
        assert!(!reason.is_empty(), "{scope}: a reason");
        assert!(!reason.contains(&base_text), "{scope}: no path: {reason}");
    }
    assert!(not_run[0].2.contains(BROKEN_INDEX_REFUSAL), "{not_run:?}");
    assert!(not_run[4].2.contains("fan-out deadline"), "{not_run:?}");
    let by_check = report["summary"]["by_check"].as_object().unwrap();
    assert_eq!(by_check["duplicate_key"], 0, "ran on alpha: {by_check:?}");
    assert_eq!(
        located(&report, "unterminated_fence"),
        pairs(&[("-", "docs/notes/fence.md")])
    );
}

/// E7e-5 Task 4 (operator decision 5): a member whose index is pending or failed is named in
/// `served` with its state, gets no row check, and its rows are never read from the old catalog.
/// The umbrella is three members: `alpha` (opted in), `badgit` (its opt-in cannot be read: failed)
/// and `slow` (still opening at the fan-out deadline: pending). The old catalog is poisoned for the
/// two: each has a row of a file that is gone (`missing_file` if its rows were checked) and a row
/// of a file with an unclosed fence (`unterminated_fence` if its documents were read from the old
/// catalog). Neither may reach the report; `alpha`'s own gone row and its derived fence document
/// still do (an unreadable opt-in keeps `alpha`'s old rows maintained, so its row checks run).
// mutation: serve a pending or failed member from the old catalog again (leave its root out of
// `unserved`); drop it from `served`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn doctor_names_a_pending_and_a_failed_member_and_reads_none_of_their_rows() {
    use super::derived_tests::ROW_UPKEEP_CHECKS;
    use crate::librarian::catalog::artifact::upsert;
    use crate::librarian::tools::row_upkeep::old_rows_maintained;

    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let fence = [("docs/notes/fence.md", FENCE)];
    let alpha = member(&base, "alpha", "alpha", &fence);
    let badgit = member(&base, "badgit", "badgit", &fence);
    std::fs::write(
        badgit.join(".git/config"),
        "[core\n\trepositoryformatversion = x\n",
    )
    .unwrap();
    let slow = member(&base, "slow", "slow", &fence);
    open_fresh(&alpha).unwrap();
    // 2 s: a fan-out budget of 1 s.
    let ctx = umbrella_ctx_with(
        in_umbrella(&alpha),
        &[&alpha, &badgit, &slow],
        &[],
        true,
        Some(2),
    );
    let file_row = |id: &str, root: &Path, rel: &str| {
        TestArtifactRowBuilder::new(id)
            .with_abs_path(root.join(rel))
            .with_kind("spec")
            .with_status("active")
            .build()
    };
    {
        let cat = ctx.catalog.lock();
        for (root, gone, fenced) in [
            (&alpha, "f0000000000000a1", "f0000000000000a2"),
            (&badgit, "f0000000000000b1", "f0000000000000b2"),
            (&slow, "f0000000000000c1", "f0000000000000c2"),
        ] {
            upsert(&cat, &gone_row(gone, root, "docs/gone.md")).unwrap();
            if root != &alpha {
                upsert(&cat, &file_row(fenced, root, "docs/notes/fence.md")).unwrap();
            }
        }
    }
    assert!(
        old_rows_maintained(&ctx, &alpha),
        "precondition: alpha keeps its old rows, so its row checks run"
    );

    let report = crate::librarian::tools::find_derived::MEMBER_OPENER
        .scope(open_slowly, call(&ctx, json!({"scope": "umbrella"})))
        .await
        .expect("a member that cannot be read must not refuse the report");

    assert_eq!(
        served_of(&report),
        pairs(&[
            ("alpha", "derived"),
            ("badgit", "failed"),
            ("slow", "pending")
        ])
    );
    let missing = rows(&report, "missing_file");
    assert_eq!(
        missing.len(),
        1,
        "only the opted-in member's gone row: {missing:?}"
    );
    assert_eq!(missing[0]["artifact_id"], "f0000000000000a1");
    assert_eq!(
        located(&report, "unterminated_fence"),
        pairs(&[("-", "docs/notes/fence.md")]),
        "{:#}",
        report["violations"]
    );
    let text = report["violations"].to_string();
    for poisoned in ["b1", "b2", "c1", "c2"] {
        assert!(
            !text.contains(&format!("f0000000000000{poisoned}")),
            "a row of a pending or failed member was read: {text}"
        );
    }
    assert!(
        rows(&report, "unterminated_fence")
            .iter()
            .chain(missing.iter())
            .all(|v| v.get("checkout").is_none()),
        "no finding is about badgit or slow: {text}"
    );
    let by_check = report["summary"]["by_check"].as_object().unwrap();
    for check in ROW_UPKEEP_CHECKS {
        assert!(
            by_check.contains_key(check),
            "alpha's row checks ran: {check}: {by_check:?}"
        );
    }
}

/// E4d Task 5 fix 1 (I1, P25): a checkout of the scope that has not opted in is named by
/// `summary.served` as `not_opted_in` (E7e-1) and is NOT in `summary.not_run`, though the key
/// checks did not run on it; they ran on the derived member, so they are `by_check` keys. The one
/// remedy line names it. `not_run` lists only a `pending` or `failed` checkout
/// (`doctor_umbrella_reports_a_pending_and_a_failed_member`). The guide a doctor call is delivered
/// says exactly that.
// mutation: list a `not_opted_in` checkout of the scope in `not_run` too (population.rs).
#[tokio::test]
async fn a_checkout_that_has_not_opted_in_is_in_served_and_not_in_not_run() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let alpha = member(
        &base,
        "alpha",
        "alpha",
        &[("docs/a/dup.md", KEY_DOC), ("docs/b/dup.md", KEY_DOC)],
    );
    let osib = member_not_opted_in(&base, "osib", "osib");
    let ctx = umbrella_ctx(in_umbrella(&alpha), &[&alpha, &osib], &[], true);

    let report = call(&ctx, json!({"scope": "umbrella"})).await.unwrap();

    assert_eq!(
        served_of(&report),
        pairs(&[("alpha", "derived"), ("osib", "not_opted_in")])
    );
    let remedy = report["summary"]["not_opted_in_remedy"].as_str().unwrap();
    assert!(
        remedy.contains("`osib`") && !remedy.contains("`alpha`") && !remedy.contains('\n'),
        "{remedy}"
    );
    assert!(not_run_of(&report).is_empty(), "{:#}", report["summary"]);
    assert_eq!(report["summary"]["by_check"]["duplicate_key"], 2);
    assert_eq!(report["summary"]["by_check"]["invalid_key"], 0);

    let guide: String = crate::prompts::guide_index::GUIDE_INDEX
        .match_sections("librarian", Some("librarian.doctor"), &json!({}))
        .iter()
        .map(|s| s.body)
        .collect();
    let flat = guide.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        flat.contains(
            "`summary.not_run` lists the `pending` and `failed` checkouts, not `not_opted_in`"
        ),
        "the guide says which checkouts not_run lists:\n{guide}"
    );
}

/// A row of the old catalog for `rel` under `root` whose file does not exist: `missing_file`
/// names it when doctor checks that checkout's rows.
fn gone_row(id: &str, root: &Path, rel: &str) -> crate::librarian::catalog::artifact::ArtifactRow {
    TestArtifactRowBuilder::new(id)
        .with_abs_path(root.join(rel))
        .with_kind("spec")
        .with_status("active")
        .build()
}

/// E6b-R20 with R18's mixed umbrella: an opted-in checkout whose umbrella holds a member that has
/// not opted in keeps its old-catalog rows, so the catalog-row checks run on it (its gone row is
/// `missing_file`), they are `by_check` keys, and none is `not_run`.
// mutation: treat every opted-in checkout as stopped, whatever its umbrella.
#[tokio::test]
async fn a_member_of_a_mixed_umbrella_runs_the_row_checks() {
    use super::derived_tests::ROW_UPKEEP_CHECKS;
    use crate::librarian::tools::row_upkeep::old_rows_maintained;
    use crate::librarian::tools::testfixture::mixed_umbrella;

    let (_tmp, root, ctx) = mixed_umbrella(&[("docs/a.md", KEY_DOC)]);
    let gone = gone_row("f0000000000000a1", &root, "docs/gone.md");
    crate::librarian::catalog::artifact::upsert(&ctx.catalog.lock(), &gone).unwrap();
    assert!(
        old_rows_maintained(&ctx, &root),
        "precondition: the mixed umbrella keeps the checkout's rows"
    );

    let report = call(&ctx, json!({})).await.unwrap();

    let by_check = report["summary"]["by_check"].as_object().unwrap();
    for check in ROW_UPKEEP_CHECKS {
        assert!(by_check.contains_key(check), "{check}: {by_check:?}");
    }
    let missing = rows(&report, "missing_file");
    assert_eq!(missing.len(), 1, "{missing:?}");
    assert_eq!(missing[0]["artifact_id"], "f0000000000000a1");
    assert!(
        not_run_of(&report)
            .iter()
            .all(|(check, _, _)| !ROW_UPKEEP_CHECKS.contains(&check.as_str())),
        "{:#}",
        report["summary"]
    );
}

/// E6b-R20, T13-R2: at `scope=umbrella`, a member whose every umbrella has opted in (`alpha`) is
/// stopped, and a member that a second, mixed umbrella keeps (`sib`) is not. The row checks ran
/// on `sib`, so they are `by_check` keys and `sib`'s gone row is `missing_file`; `alpha`'s gone
/// row is skipped and its eleven checks are `not_run`, named `alpha`.
// mutation: key the row checks only when no member is stopped; skip the rows of every member once
// one is stopped.
#[tokio::test]
async fn a_report_with_one_stopped_member_keys_the_row_checks_and_names_that_member() {
    use super::derived_tests::{row_upkeep_in_check_order, ROW_UPKEEP_CHECKS};
    use crate::librarian::tools::row_upkeep::{old_rows_maintained, ROWS_NOT_MAINTAINED};
    use crate::librarian::workspace::{Root, Umbrella};

    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let alpha = member(&base, "alpha", "alpha", &[("docs/a.md", KEY_DOC)]);
    let sib = member(&base, "sib", "sib", &[("docs/s.md", KEY_DOC)]);
    let other = member_not_opted_in(&base, "other", "other");
    let cat = crate::librarian::catalog::Catalog::open_in_memory().unwrap();
    for row in [
        gone_row("f0000000000000a1", &alpha, "docs/gone.md"),
        gone_row("f0000000000000b1", &sib, "docs/gone.md"),
    ] {
        crate::librarian::catalog::artifact::upsert(&cat, &row).unwrap();
    }
    let ctx = crate::librarian::tools::TestToolContextBuilder::new(cat)
        .with_umbrellas(vec![
            Umbrella {
                name: "u".into(),
                members: vec![alpha.clone(), sib.clone()],
            },
            Umbrella {
                name: "v".into(),
                members: vec![sib.clone(), other],
            },
        ])
        .with_current_project(std::sync::Arc::new(in_umbrella(&alpha)))
        .with_root(Root {
            name: "m0".into(),
            path: alpha.clone(),
        })
        .with_root(Root {
            name: "m1".into(),
            path: sib.clone(),
        })
        .with_derived_reads()
        .build();
    assert!(!old_rows_maintained(&ctx, &alpha), "precondition: alpha");
    assert!(old_rows_maintained(&ctx, &sib), "precondition: sib");

    let report = call(&ctx, json!({"scope": "umbrella"})).await.unwrap();

    let by_check = report["summary"]["by_check"].as_object().unwrap();
    for check in ROW_UPKEEP_CHECKS {
        assert!(by_check.contains_key(check), "{check}: {by_check:?}");
    }
    let missing = rows(&report, "missing_file");
    assert_eq!(missing.len(), 1, "{missing:?}");
    assert_eq!(missing[0]["artifact_id"], "f0000000000000b1");
    let expected: Vec<(String, String, String)> = row_upkeep_in_check_order()
        .into_iter()
        .map(|check| {
            (
                check.to_string(),
                "alpha".to_string(),
                ROWS_NOT_MAINTAINED.to_string(),
            )
        })
        .collect();
    assert_eq!(not_run_of(&report), expected);
}

/// An umbrella `u` of `alpha` (the session) and `sib`, both opted in, the old catalog holding a
/// gone row under each and a row of `alpha` that cites `sib`'s gone row (`rel = cites`), so
/// the relevance exemption admits that row at `scope=project`. With `sib_kept`, `sib` is also in a
/// second umbrella `v` with a member that has not opted in, which keeps `sib`'s rows (E6b-R18);
/// `alpha`'s rows are not kept either way.
fn cited_sibling_ctx(sib_kept: bool) -> (tempfile::TempDir, PathBuf, PathBuf, ToolContext) {
    use crate::librarian::catalog::links;
    use crate::librarian::tools::link_scan::diff::CITES_REL;
    use crate::librarian::workspace::{Root, Umbrella};

    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let alpha = member(&base, "alpha", "alpha", &[("docs/a.md", KEY_DOC)]);
    let sib = member(&base, "sib", "sib", &[("docs/s.md", KEY_DOC)]);
    let cat = crate::librarian::catalog::Catalog::open_in_memory().unwrap();
    for row in [
        TestArtifactRowBuilder::new("f0000000000000c0")
            .with_abs_path(alpha.join("docs/a.md"))
            .build(),
        gone_row("f0000000000000a1", &alpha, "docs/gone.md"),
        gone_row("f0000000000000b1", &sib, "docs/gone.md"),
    ] {
        crate::librarian::catalog::artifact::upsert(&cat, &row).unwrap();
    }
    links::insert(
        &cat,
        &links::LinkRow {
            src_id: "f0000000000000c0".to_string(),
            dst_id: "f0000000000000b1".to_string(),
            rel: CITES_REL.to_string(),
            created_at: 0,
        },
    )
    .unwrap();
    let mut umbrellas = vec![Umbrella {
        name: "u".into(),
        members: vec![alpha.clone(), sib.clone()],
    }];
    if sib_kept {
        let other = member_not_opted_in(&base, "other", "other");
        umbrellas.push(Umbrella {
            name: "v".into(),
            members: vec![sib.clone(), other],
        });
    }
    let ctx = crate::librarian::tools::TestToolContextBuilder::new(cat)
        .with_umbrellas(umbrellas)
        .with_current_project(std::sync::Arc::new(in_umbrella(&alpha)))
        .with_root(Root {
            name: "m0".into(),
            path: alpha.clone(),
        })
        .with_root(Root {
            name: "m1".into(),
            path: sib.clone(),
        })
        .with_derived_reads()
        .build();
    (tmp, alpha, sib, ctx)
}

/// `alpha`'s eleven `not_run` entries (E6b-R20), in `Check::ALL` order.
fn alphas_row_checks_not_run() -> Vec<(String, String, String)> {
    use super::derived_tests::row_upkeep_in_check_order;
    use crate::librarian::tools::row_upkeep::ROWS_NOT_MAINTAINED;

    row_upkeep_in_check_order()
        .into_iter()
        .map(|check| {
            (
                check.to_string(),
                "alpha".to_string(),
                ROWS_NOT_MAINTAINED.to_string(),
            )
        })
        .collect()
}

/// E6b-R20, T13-R2: the row scans skip only the rows under a checkout whose rows are not kept; a
/// row the scope admits outside every one is still checked. `scope=all` resolves to `umbrella`
/// whenever a project is active (`resolve_scope`), and a derived run always has one, so such a
/// row is the relevance exemption's: at `scope=project`, a row of the umbrella sibling `sib`
/// (read for the exposure corpus, not a checkout of the report) cited from the session's checkout
/// `alpha`. `alpha`'s rows are not kept; `sib`'s are (a second, mixed umbrella), so its cited row
/// whose file is gone is `missing_file` and the eleven checks ran and are `by_check` keys, while
/// `alpha`'s gone row is skipped and its eleven checks are `not_run`, named `alpha`.
// mutation: skip every row of a row check once a report checkout is stopped; key the row checks
// only when a checkout of the report is not stopped.
#[tokio::test]
async fn a_row_outside_every_stopped_checkout_is_still_checked() {
    use super::derived_tests::ROW_UPKEEP_CHECKS;
    use crate::librarian::tools::row_upkeep::old_rows_maintained;

    let (_tmp, alpha, sib, ctx) = cited_sibling_ctx(true);
    assert!(!old_rows_maintained(&ctx, &alpha), "precondition: alpha");
    assert!(old_rows_maintained(&ctx, &sib), "precondition: sib");

    let report = call(&ctx, json!({"scope": "project"})).await.unwrap();

    let by_check = report["summary"]["by_check"].as_object().unwrap();
    for check in ROW_UPKEEP_CHECKS {
        assert!(by_check.contains_key(check), "{check}: {by_check:?}");
    }
    let missing = rows(&report, "missing_file");
    assert_eq!(missing.len(), 1, "{missing:?}");
    assert_eq!(missing[0]["artifact_id"], "f0000000000000b1");
    assert_eq!(not_run_of(&report), alphas_row_checks_not_run());
}

/// E6b-R20, T13-I1: a sibling read only for the exposure corpus whose rows are not kept has its
/// rows skipped too. In one umbrella whose members have all opted in, at `scope=project`, `alpha`
/// cites `sib`'s gone row: that row is in no violation, none of the eleven checks ran on any
/// checkout (none is a `by_check` key), and `not_run` holds exactly `alpha`'s eleven entries; a
/// checkout outside the report gets none.
// mutation: ask `old_rows_maintained` of report members only (`p.report &&`).
#[tokio::test]
async fn a_cited_row_of_a_sibling_whose_rows_are_not_kept_is_skipped() {
    use super::derived_tests::ROW_UPKEEP_CHECKS;
    use crate::librarian::tools::row_upkeep::old_rows_maintained;

    let (_tmp, alpha, sib, ctx) = cited_sibling_ctx(false);
    assert!(!old_rows_maintained(&ctx, &alpha), "precondition: alpha");
    assert!(!old_rows_maintained(&ctx, &sib), "precondition: sib");

    let report = call(&ctx, json!({"scope": "project"})).await.unwrap();

    let violations = report["violations"].as_array().unwrap();
    assert!(
        violations
            .iter()
            .all(|v| v["artifact_id"] != "f0000000000000b1"),
        "sib's stale row is not reported: {violations:#?}"
    );
    let by_check = report["summary"]["by_check"].as_object().unwrap();
    for check in ROW_UPKEEP_CHECKS {
        assert!(!by_check.contains_key(check), "{check}: {by_check:?}");
    }
    assert_eq!(not_run_of(&report), alphas_row_checks_not_run());
}

/// Ruling P2: the key checks run once per checkout of the scope served from its index, each
/// member's rows named by its checkout; a member read for the exposure corpus only (outside the
/// requested scope) adds none.
// mutation: run the key checks on the session's checkout only; run them on every member at
// `scope=project`.
#[tokio::test]
async fn doctor_umbrella_runs_the_key_checks_per_checkout() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let alpha = member(
        &base,
        "alpha",
        "alpha",
        &[("docs/a/dup.md", KEY_DOC), ("docs/b/dup.md", KEY_DOC)],
    );
    let sib = member(
        &base,
        "sib",
        "sib",
        &[("docs/a/twin.md", KEY_DOC), ("docs/b/twin.md", KEY_DOC)],
    );
    let ctx = umbrella_ctx(in_umbrella(&alpha), &[&alpha, &sib], &[], true);

    let report = call(&ctx, json!({"scope": "umbrella"})).await.unwrap();

    assert_eq!(
        located(&report, "duplicate_key"),
        pairs(&[
            ("-", "docs/a/dup.md"),
            ("-", "docs/b/dup.md"),
            ("sib", "docs/a/twin.md"),
            ("sib", "docs/b/twin.md"),
        ]),
        "{report:#}"
    );
    assert_eq!(report["summary"]["by_check"]["duplicate_key"], 4);
    let ids = OldIds::for_root(&sib);
    for row in rows(&report, "duplicate_key")
        .into_iter()
        .filter(|v| v["checkout"] == "sib")
    {
        assert_eq!(row["key"], "twin");
        assert_eq!(
            row["artifact_id"],
            ids.id_for(row["path"].as_str().unwrap()).as_str()
        );
    }

    let project = call(&ctx, json!({"scope": "project"})).await.unwrap();
    assert_eq!(
        located(&project, "duplicate_key"),
        pairs(&[("-", "docs/a/dup.md"), ("-", "docs/b/dup.md")]),
        "{project:#}"
    );
}

/// Ruling 17 / E4d-R4: the validity family's corpus is every checkout of the umbrella, whatever
/// the requested scope. At `scope=project`, a prefix the session cites and only a sibling defines
/// is owned (not `cited_prefix_with_no_definer`), and an entry the session defines that only a
/// sibling's documents cite is exposed (`entry_cited_from_outside_but_undeclared`). The control,
/// the same session in an umbrella without the sibling, shows the fixture makes the first fire
/// and keeps the second below the floor. None of the sibling's documents is in the old catalog.
// mutation: narrow the exposure corpus to the requested scope (read no umbrella member at
// `scope=project`).
#[tokio::test]
async fn the_validity_exposure_counts_citations_across_the_umbrella() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let ledger = doc(
        "tracker",
        "active",
        "X",
        "entry_prefix: XE\n",
        "## XE-1 — undeclared entry\n\nBody.\n",
    );
    let cite_a = doc("spec", "active", "A", "", "See QX-1, QX-2 and QX-3.\n");
    let cite_b = doc("spec", "active", "B", "", "See QX-1 and QX-2.\n");
    let alpha = member(
        &base,
        "alpha",
        "alpha",
        &[
            ("docs/trackers/x.md", ledger.as_str()),
            ("docs/notes/a.md", cite_a.as_str()),
            ("docs/notes/b.md", cite_b.as_str()),
        ],
    );
    let definer = doc(
        "tracker",
        "active",
        "QX",
        "entry_prefix: QX\n",
        "## QX-1 — defined in the sibling\n\nBody.\n",
    );
    let citer = doc("spec", "active", "C", "", "See XE-1.\n");
    let mut sib_files: Vec<(String, String)> = vec![("docs/trackers/qx.md".into(), definer)];
    for n in 1..=5 {
        sib_files.push((format!("docs/notes/cite-{n}.md"), citer.clone()));
    }
    let refs: Vec<(&str, &str)> = sib_files
        .iter()
        .map(|(r, t)| (r.as_str(), t.as_str()))
        .collect();
    let sib = member(&base, "sib", "sib", &refs);
    let ledger_row = [TestArtifactRowBuilder::new("00000000000000e1")
        .with_abs_path(alpha.join("docs/trackers/x.md"))
        .build()];

    let across = call(
        &umbrella_ctx(in_umbrella(&alpha), &[&alpha, &sib], &ledger_row, true),
        json!({"scope": "project"}),
    )
    .await
    .unwrap();
    let alone = call(
        &umbrella_ctx(in_umbrella(&alpha), &[&alpha], &ledger_row, true),
        json!({"scope": "project"}),
    )
    .await
    .unwrap();

    assert_eq!(
        rows(&alone, "cited_prefix_with_no_definer").len(),
        1,
        "the control: with no definer in the corpus the prefix is unowned: {alone:#}"
    );
    assert!(
        rows(&across, "cited_prefix_with_no_definer").is_empty(),
        "the sibling defines QX: {across:#}"
    );
    assert!(
        rows(&alone, "entry_cited_from_outside_but_undeclared").is_empty(),
        "the control: no citer in the corpus: {alone:#}"
    );
    assert_eq!(
        located(&across, "entry_cited_from_outside_but_undeclared"),
        pairs(&[("-", "docs/trackers/x.md")]),
        "five sibling documents cite XE-1: {across:#}"
    );
}

/// Review t3bm3: a document only the derived index holds is priced like any other, so it reaches
/// the validity checks (29-31) and is not counted as withheld below the floor.
// mutation: price the exposure from the old catalog alone on the derived path.
#[tokio::test]
async fn an_index_only_document_reaches_the_validity_checks() {
    let ledger = doc(
        "tracker",
        "active",
        "X",
        "entry_prefix: XE\n",
        "## XE-1 — undeclared entry\n\nBody.\n",
    );
    let citer = doc("spec", "active", "C", "", "See XE-1.\n");
    let mut files: Vec<(String, String)> = vec![("docs/trackers/x.md".into(), ledger)];
    for n in 1..=5 {
        files.push((format!("docs/notes/cite-{n}.md"), citer.clone()));
    }
    let refs: Vec<(&str, &str)> = files
        .iter()
        .map(|(r, t)| (r.as_str(), t.as_str()))
        .collect();
    let (_tmp, root) = crate::librarian::derived::testkit::opted_in(&refs);
    let ctx = derived_ctx(plain(&root), &[]);

    let report = call(&ctx, json!({})).await.unwrap();

    let found = rows(&report, "entry_cited_from_outside_but_undeclared");
    assert_eq!(found.len(), 1, "{report:#}");
    assert_eq!(found[0]["path"], "docs/trackers/x.md");
    assert_eq!(found[0]["key"], "x");
    assert_eq!(
        report["summary"]["below_exposure_floor"]["in_scope"]
            ["entry_cited_from_outside_but_undeclared"],
        0,
        "nothing withheld: {}",
        report["summary"]
    );
}

/// The exposure corpus of a linked-worktree session holds both copies of the repository (E4d-R4):
/// each copy's citations price its own copy's entry, so the entry is exposed in both checkouts
/// and neither copy's definer makes the other's ambiguous. Measured on this repository before the
/// rule: with both copies in the corpus every shared entry resolved to two active definers and
/// the validity rows of the session's own checkout vanished.
// mutation: resolve a bare token over every definer of the corpus on the derived path.
#[tokio::test]
async fn a_worktree_and_its_main_checkout_each_price_their_own_entries() {
    let ledger = doc(
        "tracker",
        "active",
        "X",
        "entry_prefix: XE\n",
        "## XE-1 — undeclared entry\n\nBody.\n",
    );
    let citer = doc("spec", "active", "C", "", "See XE-1.\n");
    let mut files: Vec<(String, String)> = vec![("docs/trackers/x.md".into(), ledger)];
    for n in 1..=5 {
        files.push((format!("docs/notes/cite-{n}.md"), citer.clone()));
    }
    let refs: Vec<(&str, &str)> = files
        .iter()
        .map(|(r, t)| (r.as_str(), t.as_str()))
        .collect();
    let (_tmp, _main, _wt, project) = linked_worktree(&refs);
    let ctx = derived_ctx(project, &[]);

    let report = call(&ctx, json!({})).await.unwrap();

    assert_eq!(
        located(&report, "entry_cited_from_outside_but_undeclared"),
        pairs(&[
            ("-", "docs/trackers/x.md"),
            ("checkout", "docs/trackers/x.md")
        ]),
        "{report:#}"
    );
}

/// E4d-R16: `served` names each member of a report: an opted-in checkout `derived`, a repository
/// that has not opted in `not_opted_in` (E7e-1).
// mutation: leave the checkout that has not opted in out of `served`.
#[tokio::test]
async fn served_names_an_opted_in_checkout_and_one_that_has_not_opted_in() {
    let (_tmp, root) = crate::librarian::derived::testkit::opted_in(&[("docs/n.md", KEY_DOC)]);
    let derived = call(&derived_ctx(plain(&root), &[]), json!({}))
        .await
        .unwrap();
    assert_eq!(served_of(&derived), pairs(&[("checkout", "derived")]));

    let tmp = tempfile::tempdir().unwrap();
    let old_root = std::fs::canonicalize(tmp.path()).unwrap().join("old");
    committed_checkout(
        &old_root,
        &[(".gitignore", "target/\n"), ("docs/n.md", KEY_DOC)],
    );
    let not_opted_in = call(
        &umbrella_ctx(plain(&old_root), &[&old_root], &[], true),
        json!({}),
    )
    .await
    .unwrap();
    assert_eq!(
        served_of(&not_opted_in),
        pairs(&[("old", "not_opted_in")]),
        "{}",
        not_opted_in["summary"]
    );
}

/// `cross_root_cites` on the derived path comes from the derived `cross_repo` edges (E4d Task 3):
/// a session document citing `[[sib/target]]`, a document of an umbrella member, is one edge out
/// of `scope=project`, and none at `scope=umbrella`, where the target is inside. The old catalog
/// holds no cites edge here.
// mutation: count the edges from the old catalog's cites tables on the derived path.
#[tokio::test]
async fn cross_root_cites_come_from_the_derived_cross_repo_edges() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let cites = doc("spec", "active", "A", "", "See [[sib/target]].\n");
    let alpha = member(
        &base,
        "alpha",
        "alpha",
        &[("docs/notes/a.md", cites.as_str())],
    );
    let sib = member(&base, "sib", "sib", &[("docs/notes/target.md", KEY_DOC)]);
    let ctx = umbrella_ctx(in_umbrella(&alpha), &[&alpha, &sib], &[], true);

    let project = call(&ctx, json!({"scope": "project"})).await.unwrap();
    let umbrella = call(&ctx, json!({"scope": "umbrella"})).await.unwrap();

    assert_eq!(project["catalog_health"]["cross_root_cites_edges"], 1);
    assert_eq!(umbrella["catalog_health"]["cross_root_cites_edges"], 0);
}

/// E4d Task 5 (t3cm7): on the derived path the zero-case hint of `cross_root_cites_edges` names
/// what that count reads there, the derived `cross_repo` edges (`[[repo/key]]`), and neither the
/// catalog tables nor a write-mode `link_scan`, which that path refuses.
// mutation: give the derived path the old path's hint.
#[tokio::test]
async fn the_zero_cross_root_cites_hint_names_the_derived_edges_on_the_derived_path() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let cites = doc("spec", "active", "A", "", "See [[sib/target]].\n");
    let alpha = member(
        &base,
        "alpha",
        "alpha",
        &[("docs/notes/a.md", cites.as_str())],
    );
    let sib = member(&base, "sib", "sib", &[("docs/notes/target.md", KEY_DOC)]);
    let ctx = umbrella_ctx(in_umbrella(&alpha), &[&alpha, &sib], &[], true);

    let umbrella = call(&ctx, json!({"scope": "umbrella"})).await.unwrap();

    assert_eq!(umbrella["catalog_health"]["cross_root_cites_edges"], 0);
    let hint = umbrella["catalog_health"]["hint"].as_str().unwrap();
    let zero = hint
        .split("0 cross_root_cites_edges")
        .nth(1)
        .unwrap_or_else(|| panic!("the zero-case hint is given: {hint}"));
    assert!(
        zero.contains("cross_repo") && zero.contains("[[repo/key]]"),
        "{zero}"
    );
    assert!(
        zero.contains("committed name") && zero.contains(".codescout/repo.toml"),
        "a cite into another repository is written from that repository's committed name: {zero}"
    );
    // Final review t5m4: at `scope=umbrella` every member is inside the scope, so the remedy names
    // a checkout outside it. mutation: say "another member checkout" again.
    assert!(
        zero.contains("a checkout outside this scope") && zero.contains("an umbrella sibling"),
        "{zero}"
    );
    assert!(
        !zero.contains("artifact_link") && !zero.contains("write=true"),
        "{zero}"
    );
}

/// Review I1 (fix round 1): the relevance exemption reaches a derived sibling's document. A
/// session document cites `[[sib/target]]`; at `scope=project` the sibling's finding on that
/// document is admitted (it is cited from the project), and its finding on a document nothing
/// cites stays out. The sibling is opted in, so the row comes from its index, named by checkout.
// mutation: give `admit` no id for every derived document, the sibling's included.
#[tokio::test]
async fn a_cited_document_of_a_derived_sibling_is_admitted_at_scope_project() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let cites = doc("spec", "active", "A", "", "See [[sib/target]].\n");
    let alpha = member(
        &base,
        "alpha",
        "alpha",
        &[("docs/notes/a.md", cites.as_str())],
    );
    let sib = member(
        &base,
        "sib",
        "sib",
        &[
            ("docs/notes/target.md", FENCE),
            ("docs/notes/other.md", FENCE),
        ],
    );
    let ctx = umbrella_ctx(in_umbrella(&alpha), &[&alpha, &sib], &[], true);

    let report = call(&ctx, json!({"scope": "project"})).await.unwrap();

    assert_eq!(
        located(&report, "unterminated_fence"),
        pairs(&[("sib", "docs/notes/target.md")]),
        "{report:#}"
    );
}

/// Review I1 (fix round 1), re-pinned by E7e-1: a sibling that has not opted in contributes no
/// old-catalog row to any check, so even a document the session cites reports no finding: its
/// catalog rows (an unterminated fence on disk) are read by nothing.
// mutation: let `admit` and `documents` read the rows under a member that has not opted in.
#[tokio::test]
async fn a_sibling_that_has_not_opted_in_reports_no_finding_even_when_cited() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let cites = doc("spec", "active", "A", "", "See [[osib/target]].\n");
    let alpha = member(
        &base,
        "alpha",
        "alpha",
        &[("docs/notes/a.md", cites.as_str())],
    );
    let osib = member_not_opted_in(&base, "osib", "osib");
    std::fs::create_dir_all(osib.join("docs/notes")).unwrap();
    for rel in ["docs/notes/target.md", "docs/notes/other.md"] {
        std::fs::write(osib.join(rel), FENCE).unwrap();
    }
    let catalog = [
        TestArtifactRowBuilder::new("00000000000000c1")
            .with_abs_path(osib.join("docs/notes/target.md"))
            .build(),
        TestArtifactRowBuilder::new("00000000000000c2")
            .with_abs_path(osib.join("docs/notes/other.md"))
            .build(),
    ];
    let ctx = umbrella_ctx(in_umbrella(&alpha), &[&alpha, &osib], &catalog, true);

    let report = call(&ctx, json!({"scope": "project"})).await.unwrap();

    assert_eq!(
        located(&report, "unterminated_fence"),
        pairs(&[]),
        "{report:#}"
    );
    assert_eq!(
        served_of(&report),
        pairs(&[("alpha", "derived"), ("osib", "not_opted_in")])
    );
}

/// Review I2a (fix round 1): in a linked-worktree session the corpus holds two copies of the
/// session's repository. A sibling's citations of an entry of that repository, bare and
/// qualified, are priced once, on the session's copy: the copies are one repository, so they do
/// not make the token Ambiguous. Three bare and two qualified citations, so the entry reaches the
/// floor of five only if both kinds count.
// mutation: resolve a bare token within the citer's own checkout only, and over every definer
// otherwise.
#[tokio::test]
async fn a_sibling_citing_an_entry_of_a_worktree_sessions_repository_still_prices_it() {
    let ledger = doc(
        "tracker",
        "active",
        "X",
        "entry_prefix: XE\n",
        "## XE-1 — undeclared entry\n\nBody.\n",
    );
    let (tmp, main, _wt, project) = linked_worktree(&[("docs/trackers/x.md", ledger.as_str())]);
    let base = base_of(&tmp);
    let bare = doc("spec", "active", "C", "", "See XE-1.\n");
    let qualified = doc("spec", "active", "Q", "", "See checkout:XE-1.\n");
    let sib = member(
        &base,
        "sib",
        "sib",
        &[
            ("docs/notes/cite-1.md", bare.as_str()),
            ("docs/notes/cite-2.md", bare.as_str()),
            ("docs/notes/cite-3.md", bare.as_str()),
            ("docs/notes/cite-4.md", qualified.as_str()),
            ("docs/notes/cite-5.md", qualified.as_str()),
        ],
    );
    let project = crate::librarian::current_project::CurrentProject {
        umbrella: Some("u".into()),
        ..project
    };
    let ctx = umbrella_ctx(project, &[&main, &sib], &[], true);

    let report = call(&ctx, json!({})).await.unwrap();

    assert_eq!(
        located(&report, "entry_cited_from_outside_but_undeclared"),
        pairs(&[("-", "docs/trackers/x.md")]),
        "{report:#}"
    );
}

/// Review I2b (fix round 1): a citation qualified with another repository's name
/// (`sib:XE-1` written in `alpha`) is not credited to the citer's own definer when that
/// repository defines the token too: two repositories define it, and that stays Ambiguous, as on
/// the old path. The control, a sibling of that name that does not define the token, shows the
/// fixture prices the entry otherwise.
// mutation: resolve a bare token within the citer's own checkout first.
#[tokio::test]
async fn a_qualified_citation_of_another_repository_is_not_credited_to_the_citers_own_definer() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let ledger = doc(
        "tracker",
        "active",
        "X",
        "entry_prefix: XE\n",
        "## XE-1 — undeclared entry\n\nBody.\n",
    );
    let citer = doc("spec", "active", "C", "", "See sib:XE-1.\n");
    let mut files: Vec<(String, String)> = vec![("docs/trackers/x.md".into(), ledger.clone())];
    for n in 1..=5 {
        files.push((format!("docs/notes/cite-{n}.md"), citer.clone()));
    }
    let refs: Vec<(&str, &str)> = files
        .iter()
        .map(|(r, t)| (r.as_str(), t.as_str()))
        .collect();
    let alpha = member(&base, "alpha", "alpha", &refs);
    let defining = member(
        &base,
        "sib",
        "sib",
        &[("docs/trackers/sx.md", ledger.as_str())],
    );
    let silent = member(&base, "sib-empty", "sib", &[("docs/notes/n.md", KEY_DOC)]);

    let both = call(
        &umbrella_ctx(in_umbrella(&alpha), &[&alpha, &defining], &[], true),
        json!({"scope": "project"}),
    )
    .await
    .unwrap();
    let control = call(
        &umbrella_ctx(in_umbrella(&alpha), &[&alpha, &silent], &[], true),
        json!({"scope": "project"}),
    )
    .await
    .unwrap();

    assert_eq!(
        located(&control, "entry_cited_from_outside_but_undeclared"),
        pairs(&[("-", "docs/trackers/x.md")]),
        "the control: alpha alone defines XE-1: {control:#}"
    );
    assert!(
        located(&both, "entry_cited_from_outside_but_undeclared").is_empty(),
        "two repositories define XE-1: {both:#}"
    );
}

/// Review t3bm1: a `TRACKED <hex>` home the derived path resolves to a document is named by its
/// key too, beside the hex the caveat holds.
// mutation: name the resolved home by the hex alone.
#[tokio::test]
async fn a_tracked_home_resolved_on_the_derived_path_is_named_by_its_key() {
    const HOME: &str = "docs/trackers/home-closed.md";
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
    let hex = OldIds::for_root(&root).id_for(HOME);
    let ignore = format!("{IGNORE_LINE}\n");
    let home = doc("tracker", "done", "Home", "", "Closed.\n");
    let bug = doc(
        "bug",
        "fixed",
        "Routed",
        &format!("unverified: \"TRACKED {hex}\"\n"),
        "Body.\n",
    );
    committed_checkout(
        &root,
        &[
            (".gitignore", ignore.as_str()),
            (HOME, home.as_str()),
            ("docs/issues/2026-01-08-routed.md", bug.as_str()),
        ],
    );

    let report = call(&derived_ctx(plain(&root), &[]), json!({}))
        .await
        .unwrap();

    let caveats = rows(&report, "terminal_status_with_caveat");
    assert_eq!(caveats.len(), 1, "{report:#}");
    let detail = caveats[0]["detail"].as_str().unwrap();
    assert!(
        detail.contains(&format!(
            "`TRACKED` to `{hex}` (`home-closed`), whose status is `done`"
        )),
        "{detail}"
    );
}

/// E7e-1 (re-review R1): a `TRACKED` home whose old row lies in a member that has not opted in is
/// read from nothing: no "home closed" and no "resolves to no artifact" finding about it. The
/// control: the same caveat naming a closed home whose row lies outside any not-opted-in member
/// is reported.
// mutation: drop the `serves_nothing` filter of the home lookup in `scan_terminal_status_with_caveat`.
#[tokio::test]
async fn a_tracked_home_in_a_member_that_has_not_opted_in_yields_no_finding() {
    const HOME: &str = "00000000000000c9";
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let bug = doc(
        "bug",
        "fixed",
        "B",
        &format!("unverified: \"TRACKED {HOME} the rest\"\n"),
        "Body.\n",
    );
    let alpha = member(
        &base,
        "alpha",
        "alpha",
        &[("docs/issues/2026-01-07-b.md", bug.as_str())],
    );
    let osib = member_not_opted_in(&base, "osib", "osib");
    let in_osib = TestArtifactRowBuilder::new(HOME)
        .with_abs_path(osib.join("docs/plan.md"))
        .with_status("fixed")
        .build();
    let ctx = umbrella_ctx(in_umbrella(&alpha), &[&alpha, &osib], &[in_osib], true);

    let report = call(&ctx, json!({"scope": "umbrella"})).await.unwrap();

    assert!(
        rows(&report, "terminal_status_with_caveat").is_empty(),
        "no finding about a home read from a member that has not opted in: {report:#}"
    );

    let elsewhere = TestArtifactRowBuilder::new(HOME)
        .with_abs_path(base.join("elsewhere/plan.md"))
        .with_status("fixed")
        .build();
    let ctx = umbrella_ctx(in_umbrella(&alpha), &[&alpha, &osib], &[elsewhere], true);
    let report = call(&ctx, json!({"scope": "umbrella"})).await.unwrap();
    assert_eq!(
        rows(&report, "terminal_status_with_caveat").len(),
        1,
        "control: the closed home elsewhere is reported: {report:#}"
    );
}

/// E7e-1 (re-review R2): an admit-only check reads no old row of a member that has not opted in:
/// a `commits` row whose `git_root` lies under it and holds a backslash gives no
/// `backslash_in_git_root`. The control: the same row under an opted-in member is reported.
// mutation: remove only `|| self.serves_nothing(abs_path)` from `DoctorScope::admit_with`.
#[tokio::test]
async fn an_admit_only_old_row_of_a_member_that_has_not_opted_in_is_not_reported() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let alpha = member(&base, "alpha", "alpha", &[("docs/notes/a.md", KEY_DOC)]);
    let osib = member_not_opted_in(&base, "osib", "osib");
    let ctx = umbrella_ctx(in_umbrella(&alpha), &[&alpha, &osib], &[], true);
    let commit = |hash: &str, root: &std::path::Path| {
        ctx.catalog
            .lock()
            .conn
            .execute(
                "INSERT INTO commits(hash, git_root) VALUES (?1, ?2)",
                rusqlite::params![hash, format!("{}/sub\\x", root.display())],
            )
            .unwrap();
    };

    commit("h-osib", &osib);
    let report = call(&ctx, json!({"scope": "umbrella"})).await.unwrap();
    assert_eq!(
        report["summary"]["by_check"]["backslash_in_git_root"], 0,
        "{report:#}"
    );

    commit("h-alpha", &alpha);
    let report = call(&ctx, json!({"scope": "umbrella"})).await.unwrap();
    assert_eq!(
        report["summary"]["by_check"]["backslash_in_git_root"], 1,
        "control: the opted-in member's row is reported: {report:#}"
    );
}
