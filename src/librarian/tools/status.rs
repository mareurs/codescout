//! `librarian(action="status")` — is a reindex running, and how far along?
//!
//! The reader half of [`crate::librarian::reindex_progress`]. Publishing
//! progress that nothing can read would be the *"alarm nothing reaches"*
//! defect in `CLAUDE.md` § *Testing Discipline* — a mechanism with a passing
//! suite and no observer — so the two halves ship together.
//!
//! # This action must never take the write lock
//!
//! `LibrarianAdapter::is_write` classifies unlisted actions as writes
//! (`adapter.rs`, `_ => true`), and a write acquires the **cross-process write
//! lock** before dispatch. A running `reindex` holds that lock, so a `status`
//! left to the default would block until the run it is asking about had
//! finished, and then truthfully report that nothing is running. The new
//! instrument would be non-discriminating in exactly the way the bug it fixes
//! describes. `status` is therefore in `is_write`'s unconditional-read set, and
//! `status_is_never_classified_as_a_write` in `adapter.rs` pins it there.

use anyhow::Result;
use serde_json::{json, Value};

use crate::librarian::reindex_progress::{self, ReindexProgress};

use super::ToolContext;

fn render(p: &ReindexProgress, now: i64) -> Value {
    json!({
        "pid": p.pid,
        "scope": p.scope,
        "done": p.done,
        "total": p.total,
        "percent": if p.total == 0 { 0.0 } else {
            (f64::from(p.done) * 100.0 / f64::from(p.total) * 10.0).round() / 10.0
        },
        "started_ms": p.started_ms,
        "elapsed_ms": now - p.started_ms,
        // Reported for display only. It is NOT the liveness test: a suspended
        // laptop inflates it without the run stalling (measured 2026-09-04 over
        // ~1h of standby inside a healthy run), and a slow run is
        // indistinguishable from a dead one by age. `holder_alive` and a moving
        // `done` are the two signals that mean something.
        "heartbeat_age_ms": now - p.heartbeat_ms,
    })
}

pub async fn call(ctx: &ToolContext, _args: Value) -> Result<Value> {
    call_at(ctx, reindex_progress::now_ms()).await
}

/// What a derived-reading checkout adds to the answer: the rows of its vectors sidecar, or why
/// they could not be read (E5c-R3). Absent for a session with no project and for a checkout
/// that has not opted in, whose answer is then the base one.
struct DerivedRows {
    snap: reindex_progress::Snapshot,
    error: Option<String>,
}

/// The derived rows of the session's checkout, read-only. `None` when there is no project or its
/// checkout has not opted in. Takes no catalog lock and no sidecar write lock; an error becomes the
/// `error` field, never a failure of `status`.
fn derived_rows(ctx: &ToolContext) -> Option<DerivedRows> {
    let project = match super::derived_checkout(ctx) {
        Ok(Some(project)) => project,
        Ok(None) => return None,
        Err(e) => {
            return Some(DerivedRows {
                snap: reindex_progress::Snapshot::default(),
                error: Some(format!("{e:#}")),
            })
        }
    };
    Some(
        match crate::librarian::derived::vectors::read_progress(&project.git_root) {
            Ok(snap) => DerivedRows {
                snap: snap.unwrap_or_default(),
                error: None,
            },
            Err(e) => DerivedRows {
                snap: reindex_progress::Snapshot::default(),
                error: Some(format!("{e:#}")),
            },
        },
    )
}

/// [`call`] at a given clock reading.
async fn call_at(ctx: &ToolContext, now: i64) -> Result<Value> {
    let mut out = assemble(derived_rows(ctx), now);
    // A checkout that has not opted in is named, with what to commit (E7e-1): `status` reports it
    // where a read verb refuses.
    if let Some((name, no_git)) = super::unopted_session(ctx) {
        let no_git: Vec<String> = no_git.then(|| name.clone()).into_iter().collect();
        out["not_opted_in_remedy"] = json!(super::not_opted_in_line(&[name], &no_git));
    }
    Ok(out)
}

/// The answer over the progress rows of the session's vectors sidecar (`derived`; `None` when the
/// session has no checkout that has opted in, which has no sidecar to read).
fn assemble(derived: Option<DerivedRows>, now: i64) -> Value {
    let opted_in = derived.is_some();
    let (snap, derived_error) = match derived {
        Some(d) => (d.snap, d.error),
        None => (reindex_progress::Snapshot::default(), None),
    };
    let (live, dead): (Vec<_>, Vec<_>) = snap
        .runs
        .iter()
        .partition(|p| reindex_progress::is_alive(p));

    let running: Vec<Value> = live.iter().map(|p| render(p, now)).collect();
    let stale: Vec<Value> = dead.iter().map(|p| render(p, now)).collect();
    let unparseable = snap.unparseable;

    // Negative results name their scope. An empty `running` is the answer a
    // reader is most likely to over-trust, and there are two ways it is true
    // while a reindex really is running — neither of them visible from here.
    // docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md
    let note = if !running.is_empty() {
        format!(
            "{} reindex run(s) publishing progress. Compare `done` across two calls — \
             a moving counter is the only positive evidence of progress; elapsed time is not.",
            running.len()
        )
    } else if !opted_in {
        "No reindex progress to read: a reindex publishes its progress into the vectors \
         sidecar of a checkout that has opted in to derived reads, and this session has none."
            .to_string()
    } else if derived_error.is_some() {
        "No reindex progress could be read: `derived_progress_error` says why. That does NOT \
         establish that no reindex is running."
            .to_string()
    } else {
        "No reindex is publishing progress in this checkout's vectors sidecar. Two things that \
         does NOT establish: a reindex running on a codescout binary built before this row \
         existed publishes nothing at all, and this call reads only this checkout's sidecar, \
         not another checkout's. If a run is expected, ask the session that started it."
            .to_string()
    };

    let mut out = json!({
        "running": running,
        "note": note,
    });

    // Only surfaced when non-empty: a permanently-present `"stale": []` trains
    // readers to skip the key, which is where a real stale row would then hide.
    if !stale.is_empty() {
        out["stale"] = json!(stale);
        out["stale_note"] = json!(
            "Rows whose writing process is gone — a run killed mid-loop. Harmless, and \
             the next reindex prunes them; `status` does not, because pruning is a write \
             and an observer of a running reindex must not take the write lock."
        );
    }
    if !unparseable.is_empty() {
        out["unparseable"] = json!(unparseable);
        out["unparseable_note"] = json!(
            "Progress rows this build could not decode. Reported rather than dropped: \
             silently skipping them would make a corrupt sidecar read as an idle one."
        );
    }
    if let Some(e) = derived_error {
        out["derived_progress_error"] = json!(e);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::catalog::Catalog;
    use crate::librarian::tools::TestToolContextBuilder;

    fn row(pid: u32, done: u32, total: u32) -> ReindexProgress {
        ReindexProgress {
            pid,
            started_ms: reindex_progress::now_ms() - 5_000,
            heartbeat_ms: reindex_progress::now_ms(),
            done,
            total,
            scope: "/repo".to_string(),
        }
    }

    /// A context over an opted-in checkout whose vectors sidecar holds `rows`. The temp directory
    /// lives as long as the first element.
    fn ctx_with(rows: &[ReindexProgress]) -> (tempfile::TempDir, ToolContext) {
        let (tmp, root) = crate::librarian::derived::testkit::opted_in(&[("a.md", "x\n")]);
        for r in rows {
            publish_derived(&root, r);
        }
        (tmp, derived_ctx(&root, &[]))
    }

    /// A pid that is definitely not running — spawned, then reaped.
    ///
    /// Not a magic constant: `0` and anything ≥ `2^31` are rejected by
    /// `platform::unix::addressable_pid` before `kill` is ever called, so a
    /// constant would leave the partition below green against a `status` that
    /// cannot recognise a real dead writer — the only case production produces.
    fn a_reaped_pid() -> u32 {
        #[cfg(windows)]
        let mut child = std::process::Command::new("cmd")
            .args(["/C", "exit"])
            .spawn()
            .unwrap();
        #[cfg(unix)]
        let mut child = std::process::Command::new("true").spawn().unwrap();
        let pid = child.id();
        child.wait().unwrap();
        pid
    }

    #[tokio::test]
    async fn an_idle_checkout_reports_no_running_run_and_names_what_that_misses() {
        let (_tmp, ctx) = ctx_with(&[]);
        let v = call(&ctx, json!({})).await.unwrap();
        assert_eq!(v["running"].as_array().unwrap().len(), 0);
        // The note is the deliverable here, not decoration: an unqualified
        // "nothing running" is the answer that sent a previous session hunting
        // a wedge that did not exist.
        let note = v["note"].as_str().unwrap();
        assert!(note.contains("does NOT establish"), "{note}");
        assert!(note.contains("built before this row existed"), "{note}");
        // Absent, not empty — see the `stale` comment in `call`.
        assert!(v.get("stale").is_none());
        assert!(v.get("unparseable").is_none());
    }

    #[tokio::test]
    async fn a_live_run_is_reported_with_its_counter() {
        let (_tmp, ctx) = ctx_with(&[row(std::process::id(), 25, 100)]);
        let v = call(&ctx, json!({})).await.unwrap();
        let runs = v["running"].as_array().unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0]["done"], 25);
        assert_eq!(runs[0]["total"], 100);
        assert_eq!(runs[0]["percent"], 25.0);
        assert_eq!(runs[0]["pid"], std::process::id());
    }

    #[tokio::test]
    async fn a_dead_writers_row_is_separated_from_the_live_one() {
        // The discriminating case. Both rows carry a plausible `done`; only
        // liveness tells them apart, which is why the row holds a pid at all.
        let dead = a_reaped_pid();
        let (_tmp, ctx) = ctx_with(&[row(std::process::id(), 25, 100), row(dead, 60, 100)]);
        let v = call(&ctx, json!({})).await.unwrap();

        let running = v["running"].as_array().unwrap();
        assert_eq!(running.len(), 1, "{v:#}");
        assert_eq!(running[0]["pid"], std::process::id());

        let stale = v["stale"].as_array().unwrap();
        assert_eq!(stale.len(), 1);
        assert_eq!(stale[0]["pid"], dead);
        assert!(v["stale_note"].as_str().unwrap().contains("write lock"));
    }

    #[tokio::test]
    async fn a_corrupt_row_is_surfaced_rather_than_read_as_idle() {
        let (_tmp, root) = crate::librarian::derived::testkit::opted_in(&[("a.md", "x\n")]);
        crate::librarian::derived::vectors::open_in(&root)
            .unwrap()
            .execute(
                "INSERT INTO progress(key, value) VALUES (?1, ?2)",
                rusqlite::params![reindex_progress::key_for(4242), "{ not json"],
            )
            .unwrap();
        let ctx = derived_ctx(&root, &[]);

        let v = call(&ctx, json!({})).await.unwrap();
        assert_eq!(v["running"].as_array().unwrap().len(), 0);
        assert_eq!(
            v["unparseable"].as_array().unwrap()[0],
            reindex_progress::key_for(4242)
        );
    }

    #[tokio::test]
    async fn a_zero_total_run_does_not_divide_by_zero() {
        let (_tmp, ctx) = ctx_with(&[row(std::process::id(), 0, 0)]);
        let v = call(&ctx, json!({})).await.unwrap();
        assert_eq!(v["running"].as_array().unwrap()[0]["percent"], 0.0);
    }

    /// A context whose session project is the checkout at `root` and that reads derived; `rows` go
    /// into the old catalog's `catalog_meta`, where `status` must not read them.
    fn derived_ctx(root: &std::path::Path, rows: &[ReindexProgress]) -> ToolContext {
        let cat = Catalog::open_in_memory().unwrap();
        for r in rows {
            crate::librarian::catalog::gc::set_meta(
                &cat.conn,
                &reindex_progress::key_for(r.pid),
                &serde_json::to_string(r).unwrap(),
            )
            .unwrap();
        }
        TestToolContextBuilder::new(cat)
            .with_current_project(std::sync::Arc::new(
                crate::librarian::tools::testfixture::plain(root),
            ))
            .build()
    }

    fn publish_derived(root: &std::path::Path, p: &ReindexProgress) -> rusqlite::Connection {
        let sidecar = crate::librarian::derived::vectors::open_in(root).unwrap();
        reindex_progress::publish(&sidecar, p).unwrap();
        sidecar
    }

    /// `status` reads the progress rows of the checkout's vectors sidecar only: an old catalog row is
    /// not shown, a sidecar row needs no `store` mark, and no text names the catalog.
    // mutation: read the old catalog's progress rows too.
    #[tokio::test]
    async fn status_reads_the_sidecar_progress_row() {
        let (_tmp, root) = crate::librarian::derived::testkit::opted_in(&[("a.md", "x\n")]);
        let _sidecar = publish_derived(&root, &row(std::process::id(), 40, 80));
        let ctx = derived_ctx(&root, &[row(std::process::id(), 5, 10)]);

        let v = call(&ctx, json!({})).await.unwrap();
        let running = v["running"].as_array().unwrap();
        assert_eq!(running.len(), 1, "{v:#}");
        assert_eq!(running[0]["done"], 40, "{v:#}");
        assert!(running[0].get("store").is_none(), "{v:#}");
        assert!(!v.to_string().contains("catalog"), "{v:#}");

        let empty = crate::librarian::derived::testkit::opted_in(&[("a.md", "x\n")]);
        let idle = call(
            &derived_ctx(&empty.1, &[row(std::process::id(), 5, 10)]),
            json!({}),
        )
        .await
        .unwrap();
        assert_eq!(idle["running"], json!([]), "{idle:#}");
    }

    /// A checkout that has not opted in has no sidecar `status` reads: neither its sidecar's rows
    /// nor the old catalog's are shown, and the note says why the list is empty.
    // mutation: read the sidecar when the checkout has not opted in; read the old catalog's rows.
    #[tokio::test]
    async fn status_on_a_checkout_that_has_not_opted_in_reads_no_progress_row() {
        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
        crate::librarian::derived::testkit::committed_checkout(&root, &[("a.md", "x\n")]);
        // A sidecar that would show a row if it were read.
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        let sidecar = crate::librarian::derived::vectors::open(
            &crate::librarian::derived::vectors::vectors_in(&root),
        )
        .unwrap();
        reindex_progress::publish(&sidecar, &row(std::process::id(), 1, 2)).unwrap();
        let rows = [
            row(std::process::id(), 25, 100),
            row(a_reaped_pid(), 60, 100),
        ];

        let got = call(&derived_ctx(&root, &rows), json!({})).await.unwrap();
        assert_eq!(got["running"], json!([]), "{got:#}");
        assert!(got.get("stale").is_none(), "{got:#}");
        assert!(got["not_opted_in_remedy"].is_string(), "{got:#}");
        assert!(
            got["note"]
                .as_str()
                .unwrap_or_default()
                .contains("opted in"),
            "{got:#}"
        );
        assert!(got.get("derived_progress_error").is_none(), "{got:#}");
    }

    /// E7e-1 Task 3: `status` on a checkout that has not opted in names it, with the one remedy
    /// line, by its name and never a path; an opted-in checkout carries no such field.
    // mutation: leave the field out; name the git root in it.
    #[tokio::test]
    async fn status_names_a_checkout_that_has_not_opted_in() {
        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
        crate::librarian::derived::testkit::committed_checkout(&root, &[("a.md", "x\n")]);
        let ctx = derived_ctx(&root, &[]);
        let name = crate::librarian::derived::fanout::checkout_name(&root);

        let v = call(&ctx, json!({})).await.unwrap();

        let line = v["not_opted_in_remedy"]
            .as_str()
            .unwrap_or_else(|| panic!("the remedy line: {v:#}"));
        assert!(line.contains(&format!("`{name}`")), "{line}");
        assert!(line.contains("/.codescout/derived.db*"), "{line}");
        assert!(line.contains(".gitignore"), "{line}");
        assert!(!line.contains('\n'), "one line: {line}");
        assert!(
            !v.to_string().contains(root.to_str().unwrap()),
            "no path: {v:#}"
        );

        let (_opted, opted_root) = crate::librarian::derived::testkit::opted_in(&[("a.md", "x\n")]);
        let v = call(&derived_ctx(&opted_root, &[]), json!({}))
            .await
            .unwrap();
        assert!(v.get("not_opted_in_remedy").is_none(), "{v:#}");
    }

    #[tokio::test]
    async fn status_reads_a_derived_row_while_a_writer_holds_the_sidecar() {
        let (_tmp, root) = crate::librarian::derived::testkit::opted_in(&[("a.md", "x\n")]);
        let mut derived = row(std::process::id(), 7, 9);
        derived.scope = "derived".into();
        let writer = publish_derived(&root, &derived);
        writer.execute_batch("BEGIN IMMEDIATE").unwrap();
        let ctx = derived_ctx(&root, &[]);

        let started = std::time::Instant::now();
        let v = call(&ctx, json!({})).await.unwrap();
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
        let running = v["running"].as_array().unwrap();
        assert_eq!(running.len(), 1, "{v:#}");
        assert_eq!(running[0]["done"], 7);
        writer.execute_batch("ROLLBACK").unwrap();
    }

    /// A sidecar that cannot be read does not fail `status`, is named in `derived_progress_error`,
    /// and the note does not claim a read that failed.
    // mutation: append the sidecar sentence to the note whatever the read did.
    #[tokio::test]
    async fn a_failed_sidecar_read_is_reported_and_the_note_does_not_claim_it() {
        let (_tmp, root) = crate::librarian::derived::testkit::opted_in(&[("a.md", "x\n")]);
        let sidecar = crate::librarian::derived::vectors::vectors_in(&root);
        std::fs::create_dir_all(sidecar.parent().unwrap()).unwrap();
        let _ = std::fs::remove_file(&sidecar);
        std::fs::create_dir_all(&sidecar).unwrap();
        let ctx = derived_ctx(&root, &[]);

        let v = call(&ctx, json!({})).await.unwrap();
        assert!(v["derived_progress_error"].is_string(), "{v:#}");
        assert!(
            !v["note"].as_str().unwrap().contains("vectors sidecar"),
            "the note claims a read that failed: {v:#}"
        );
    }

    #[tokio::test]
    async fn status_leaves_the_sidecar_version_and_markers_alone_and_names_it_in_the_note() {
        let (_tmp, root) = crate::librarian::derived::testkit::opted_in(&[("a.md", "x\n")]);
        let mut sidecar = crate::librarian::derived::vectors::open_in(&root).unwrap();
        crate::librarian::derived::vectors::record(
            &mut sidecar,
            "s",
            "m",
            &[("c1".to_string(), "h1".to_string())],
        )
        .unwrap();
        let ctx = derived_ctx(&root, &[]);
        let v = call(&ctx, json!({})).await.unwrap();
        assert!(
            v["note"].as_str().unwrap().contains("vectors sidecar"),
            "{v:#}"
        );
        let version: i64 = sidecar
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version, 1);
        let got = crate::librarian::derived::vectors::markers(&sidecar, "s", "m").unwrap();
        assert_eq!(got.len(), 1);
    }
}
