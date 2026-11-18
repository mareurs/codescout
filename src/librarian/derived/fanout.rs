//! The fan-out (E4b2-R10): open the derived indexes of several checkouts at once, each on its own
//! blocking thread, all against one deadline, so N slow members never make the call wait N times.
//!
//! A thread cannot be cancelled, and must not be: a member not finished by the deadline is
//! reported pending, and its open runs to the end on its thread, so a later call finds that index
//! current. A process-wide in-flight registry keeps a retry from starting a second open of a root
//! whose open is still running: that member is reported pending at once.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use super::build::{repo_name_of, NAME_COMMITTED};
use super::reader::Fresh;
use crate::librarian::tools::LibrarianRecoverableError;

/// The failure of a member whose thread panicked: a bug, reported without its message.
const PANICKED: &str =
    "the read of this checkout's derived index stopped on an internal error; retry the call";
/// The failure of a member whose index is not current and whose lock another process held past
/// the busy timeout.
const BUSY: &str = "the derived index of this checkout is not current and another process holds \
                    its lock; retry when that process has finished";
/// The failure of a member whose outermost message names its root: the message is not shown.
const COULD_NOT_READ: &str = "the derived index of this checkout could not be read";

/// A member that answered: its name ([`checkout_name`]), its root as the caller gave it, and what
/// `read` returned.
#[derive(Debug)]
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "read by doc(find) and workspace_state_at in E4b-2 Tasks 8-11"
    )
)]
pub(crate) struct Answered<T> {
    pub repo: String,
    pub root: PathBuf,
    pub value: T,
}

/// What [`read_members`] gathered, each list in the order of the roots it was given: the members
/// that answered, the names of those still opening at the deadline, and the name and the fixed or
/// outermost message of each that failed. No message names an absolute path.
#[derive(Debug)]
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "read by doc(find) and workspace_state_at in E4b-2 Tasks 8-11"
    )
)]
pub(crate) struct Fanout<T> {
    pub answered: Vec<Answered<T>>,
    pub pending: Vec<String>,
    pub failed: Vec<(String, String)>,
}

/// The time a fan-out may take: half of the tool timeout (`tool_timeout_secs`, 60 s by default),
/// so the call still has time to answer with what came back (E4b2-R10).
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "called by doc(find) and workspace_state_at in E4b-2 Tasks 8-11"
    )
)]
pub(crate) fn fanout_budget(tool_timeout_secs: u64) -> Duration {
    Duration::from_millis(tool_timeout_secs.saturating_mul(500))
}

/// The roots whose open is running, each with the name its thread found for it (set once the
/// thread has read it). An entry is removed when its thread ends, also on a panic ([`InFlight`]).
static IN_FLIGHT: Mutex<BTreeMap<PathBuf, Arc<OnceLock<String>>>> = Mutex::new(BTreeMap::new());

fn in_flight() -> std::sync::MutexGuard<'static, BTreeMap<PathBuf, Arc<OnceLock<String>>>> {
    // An entry is only inserted and removed under the lock, so a panic elsewhere leaves the map
    // whole: a poisoned lock is still a good map.
    IN_FLIGHT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A root's entry in the in-flight registry, removed when this is dropped: at the end of the
/// thread that opens the root, during a panic's unwind, or when the thread never ran.
struct InFlight(PathBuf);

impl Drop for InFlight {
    fn drop(&mut self) {
        in_flight().remove(&self.0);
    }
}

/// What the registry said about a root.
enum Claim {
    /// No open of it was running: this call opens it, and holds its entry.
    Started(InFlight, Arc<OnceLock<String>>),
    /// An open of it is running: this call reports it pending.
    Running(Arc<OnceLock<String>>),
}

fn claim(root: &Path) -> Claim {
    let mut map = in_flight();
    if let Some(name) = map.get(root) {
        return Claim::Running(Arc::clone(name));
    }
    let name = Arc::new(OnceLock::new());
    map.insert(root.to_path_buf(), Arc::clone(&name));
    Claim::Started(InFlight(root.to_path_buf()), name)
}

/// Open each of `roots` with `opener` and run `read` over what it opened, each root on its own
/// blocking thread, and wait for them until `deadline` (E4b2-R10). Production passes
/// [`open_fresh`](super::reader::open_fresh) as `opener`.
///
/// A root not finished by `deadline` is pending: its thread runs on, and finishes the open. A root
/// whose open is still running from an earlier call is pending at once, and no second open of it
/// starts. A root whose open or read fails, or whose thread panics, is failed with a message that
/// names no absolute path; every other root is still waited for. Members are named by
/// [`checkout_name`], read on their thread; a member whose thread has not read it yet is named by
/// its directory.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "called by doc(find) and workspace_state_at in E4b-2 Tasks 8-11"
    )
)]
pub(crate) async fn read_members<T: Send + 'static>(
    roots: &[PathBuf],
    deadline: tokio::time::Instant,
    opener: fn(&Path) -> anyhow::Result<Fresh>,
    read: impl Fn(Fresh) -> anyhow::Result<T> + Send + Sync + 'static,
) -> Fanout<T> {
    /// A root, the slot its thread names it in, and its thread (`None`: an open already running).
    type Started<'a, T> = (
        &'a PathBuf,
        Arc<OnceLock<String>>,
        Option<tokio::task::JoinHandle<anyhow::Result<T>>>,
    );
    let read = Arc::new(read);
    let started: Vec<Started<'_, T>> = roots
        .iter()
        .map(|root| match claim(root) {
            Claim::Running(name) => (root, name, None),
            Claim::Started(entry, name) => {
                let read = Arc::clone(&read);
                let slot = Arc::clone(&name);
                let thread_root = root.clone();
                let handle = tokio::task::spawn_blocking(move || {
                    let _entry = entry;
                    let _ = slot.set(checkout_name(&thread_root));
                    read(opener(&thread_root)?)
                });
                (root, name, Some(handle))
            }
        })
        .collect();

    let mut fanout = Fanout {
        answered: Vec::new(),
        pending: Vec::new(),
        failed: Vec::new(),
    };
    for (root, name, handle) in started {
        let name_now = || name.get().cloned().unwrap_or_else(|| dir_name(root));
        let Some(handle) = handle else {
            fanout.pending.push(name_now());
            continue;
        };
        match tokio::time::timeout_at(deadline, handle).await {
            Err(_elapsed) => fanout.pending.push(name_now()),
            Ok(Ok(Ok(value))) => fanout.answered.push(Answered {
                repo: name_now(),
                root: root.clone(),
                value,
            }),
            Ok(Ok(Err(e))) => fanout.failed.push((name_now(), failure_text(&e, root))),
            Ok(Err(join)) => {
                tracing::warn!("a derived-index read of a member checkout stopped: {join}");
                fanout.failed.push((name_now(), PANICKED.to_owned()));
            }
        }
    }
    fanout
}

/// The message a failed member is named with: [`BUSY`] when SQLite reported a lock held past the
/// busy timeout anywhere in the chain; a refusal's own text; otherwise the outermost message only
/// (an inner git message can name an absolute path), its full chain logged at `warn`. A text that
/// still names `root` is replaced by [`COULD_NOT_READ`].
fn failure_text(e: &anyhow::Error, root: &Path) -> String {
    if is_busy(e) {
        return BUSY.to_owned();
    }
    let text = if e.downcast_ref::<LibrarianRecoverableError>().is_some() {
        e.to_string()
    } else {
        tracing::warn!("reading the derived index of a member checkout failed: {e:#}");
        format!("{COULD_NOT_READ}: {e}")
    };
    let canonical = std::fs::canonicalize(root).ok();
    let names_root = std::iter::once(root)
        .chain(canonical.as_deref())
        .any(|r| text.contains(&*r.to_string_lossy()));
    if names_root {
        COULD_NOT_READ.to_owned()
    } else {
        text
    }
}

/// Whether SQLite reported a busy or locked database anywhere in the chain of `e`.
fn is_busy(e: &anyhow::Error) -> bool {
    use rusqlite::ErrorCode;
    e.chain().any(|cause| {
        cause
            .downcast_ref::<rusqlite::Error>()
            .and_then(rusqlite::Error::sqlite_error_code)
            .is_some_and(|code| matches!(code, ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked))
    })
}

/// The name a member checkout is shown by (E4b2-R10): the name in the `.codescout/repo.toml`
/// committed at its `HEAD` (read through git, by [`repo_name_of`]), else its directory name. A
/// root git cannot open, an unborn `HEAD` or a `repo.toml` that does not parse is named by its
/// directory. Never a path.
pub(crate) fn checkout_name(root: &Path) -> String {
    committed_name(root).unwrap_or_else(|| dir_name(root))
}

fn committed_name(root: &Path) -> Option<String> {
    let repo = git2::Repository::open(root).ok()?;
    let commit = repo.head().ok()?.peel_to_commit().ok()?;
    match repo_name_of(&repo, &commit) {
        Ok((name, source)) if source == NAME_COMMITTED => Some(name.as_str().to_owned()),
        _ => None,
    }
}

/// The last component of `path`, the name of a member that has no committed name; `checkout` for
/// a path that has none (the file-system root).
pub(crate) fn dir_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "checkout".to_owned())
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Condvar;
    use std::time::Instant;

    use super::*;
    use crate::librarian::derived::query;
    use crate::librarian::derived::reader::{open_fresh, Refresh};
    use crate::librarian::derived::schema::{derived_catalog_in, with_busy_timeout};
    use crate::librarian::derived::testkit::{committed_checkout, git, opted_in};

    /// The longest a gated opener waits: a test that fails before it opens its gate still ends.
    const GATE_MAX_WAIT: Duration = Duration::from_secs(10);

    /// A gate a test opener waits at until the test opens it, or [`GATE_MAX_WAIT`] passes. One
    /// static per test: an opener is a plain function, and tests run in parallel.
    struct Gate {
        open: Mutex<bool>,
        cv: Condvar,
        entered: AtomicUsize,
    }

    impl Gate {
        const fn new() -> Self {
            Gate {
                open: Mutex::new(false),
                cv: Condvar::new(),
                entered: AtomicUsize::new(0),
            }
        }

        fn wait(&self) {
            self.entered.fetch_add(1, Ordering::SeqCst);
            let open = self.open.lock().unwrap();
            let _ = self
                .cv
                .wait_timeout_while(open, GATE_MAX_WAIT, |open| !*open)
                .unwrap();
        }

        fn release(&self) {
            *self.open.lock().unwrap() = true;
            self.cv.notify_all();
        }
    }

    /// Opens its gate when dropped, so a test that fails early does not keep a thread waiting.
    struct ReleaseOnDrop(&'static Gate);

    impl Drop for ReleaseOnDrop {
        fn drop(&mut self) {
            self.0.release();
        }
    }

    fn is_in_flight(root: &Path) -> bool {
        in_flight().contains_key(root)
    }

    /// Wait (bounded) until no open of `root` is running.
    fn wait_until_idle(root: &Path) {
        let started = Instant::now();
        while is_in_flight(root) {
            assert!(
                started.elapsed() < GATE_MAX_WAIT,
                "the open of a member never left the in-flight registry"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn soon(ms: u64) -> tokio::time::Instant {
        tokio::time::Instant::now() + Duration::from_millis(ms)
    }

    fn documents(fresh: Fresh) -> anyhow::Result<usize> {
        Ok(query::documents(&fresh.conn)?.len())
    }

    fn commit_file(root: &Path, rel: &str, text: &str) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
        git(root, &["add", "-A"]);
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

    // mutation: stop at the first member; skip a member; answer out of the roots' order.
    #[tokio::test]
    async fn read_members_returns_every_answer_when_all_are_current() {
        let checkouts: Vec<_> = (1..=3)
            .map(|n| {
                let files: Vec<(String, String)> = (0..n)
                    .map(|i| (format!("docs/d{i}.md"), format!("# D{i}\n")))
                    .collect();
                let files: Vec<(&str, &str)> = files
                    .iter()
                    .map(|(p, t)| (p.as_str(), t.as_str()))
                    .collect();
                opted_in(&files)
            })
            .collect();
        let roots: Vec<PathBuf> = checkouts.iter().map(|(_, root)| root.clone()).collect();
        for root in &roots {
            open_fresh(root).unwrap();
        }

        let fanout = read_members(&roots, soon(30_000), open_fresh, |fresh| {
            assert_eq!(fresh.refresh, Refresh::Current, "precondition: current");
            documents(fresh)
        })
        .await;

        assert!(
            fanout.pending.is_empty() && fanout.failed.is_empty(),
            "{fanout:?}"
        );
        let got: Vec<(&Path, usize, &str)> = fanout
            .answered
            .iter()
            .map(|a| (a.root.as_path(), a.value, a.repo.as_str()))
            .collect();
        let want: Vec<(&Path, usize, &str)> = roots
            .iter()
            .zip(1..)
            .map(|(root, n)| (root.as_path(), n, "checkout"))
            .collect();
        assert_eq!(got, want);
    }

    // mutation: return the first failure and stop instead of collecting every member.
    #[tokio::test]
    async fn a_failed_member_does_not_stop_the_others() {
        let tmp = tempfile::tempdir().unwrap();
        let bad = std::fs::canonicalize(tmp.path())
            .unwrap()
            .join("not-a-checkout");
        std::fs::create_dir_all(&bad).unwrap();
        let (_a, good_a) = opted_in(&[("docs/a.md", "# A\n")]);
        let (_b, good_b) = opted_in(&[("docs/b.md", "# B\n")]);
        let roots = vec![bad, good_a.clone(), good_b.clone()];

        let fanout = read_members(&roots, soon(30_000), open_fresh, documents).await;

        assert_eq!(fanout.failed.len(), 1, "{fanout:?}");
        assert_eq!(fanout.failed[0].0, "not-a-checkout");
        let answered: Vec<&Path> = fanout.answered.iter().map(|a| a.root.as_path()).collect();
        assert_eq!(answered, [good_a.as_path(), good_b.as_path()]);
        assert!(fanout.pending.is_empty());
    }

    static OVER_DEADLINE: Gate = Gate::new();
    fn open_after_the_gate(root: &Path) -> anyhow::Result<Fresh> {
        OVER_DEADLINE.wait();
        open_fresh(root)
    }

    // mutation: wait for the thread with no deadline; cancel or skip the open of a pending member.
    #[tokio::test]
    async fn a_member_over_the_deadline_is_pending_and_its_open_still_finishes() {
        let _release = ReleaseOnDrop(&OVER_DEADLINE);
        let (_tmp, root) = opted_in(&[("docs/a.md", "# A\n")]);
        assert!(
            !derived_catalog_in(&root).exists(),
            "precondition: no index yet"
        );

        let started = Instant::now();
        let fanout = read_members(
            std::slice::from_ref(&root),
            soon(200),
            open_after_the_gate,
            documents,
        )
        .await;
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the deadline was not kept"
        );
        assert_eq!(fanout.pending, ["checkout"], "{fanout:?}");
        assert!(fanout.answered.is_empty() && fanout.failed.is_empty());
        assert!(is_in_flight(&root), "the open is still running");

        OVER_DEADLINE.release();
        wait_until_idle(&root);
        assert_eq!(
            open_fresh(&root).unwrap().refresh,
            Refresh::Current,
            "the pending open finished on its thread and left the index current"
        );
    }

    static MANY_SLOW: Gate = Gate::new();
    fn slow_open(_root: &Path) -> anyhow::Result<Fresh> {
        MANY_SLOW.wait();
        anyhow::bail!("released")
    }

    // mutation: give each member its own budget (N waits); wait with no deadline.
    #[tokio::test]
    async fn one_deadline_bounds_the_wait_for_many_slow_members() {
        let _release = ReleaseOnDrop(&MANY_SLOW);
        let tmp = tempfile::tempdir().unwrap();
        let base = std::fs::canonicalize(tmp.path()).unwrap();
        let roots: Vec<PathBuf> = (0..4).map(|i| base.join(format!("slow-{i}"))).collect();
        let budget = Duration::from_millis(300);

        let started = Instant::now();
        let fanout = read_members(
            &roots,
            tokio::time::Instant::now() + budget,
            slow_open,
            documents,
        )
        .await;
        let waited = started.elapsed();

        assert_eq!(
            fanout.pending,
            ["slow-0", "slow-1", "slow-2", "slow-3"],
            "{fanout:?}"
        );
        assert!(
            waited < budget * 2,
            "four slow members waited {waited:?}, more than one budget of {budget:?}"
        );
        MANY_SLOW.release();
        for root in &roots {
            wait_until_idle(root);
        }
    }

    static RETRY: Gate = Gate::new();
    static RETRY_OPENS: AtomicUsize = AtomicUsize::new(0);
    fn counted_open(root: &Path) -> anyhow::Result<Fresh> {
        RETRY_OPENS.fetch_add(1, Ordering::SeqCst);
        RETRY.wait();
        open_fresh(root)
    }

    // mutation: drop the in-flight check.
    #[tokio::test]
    async fn a_retry_while_an_open_is_in_flight_is_pending_at_once_and_starts_no_second_open() {
        let _release = ReleaseOnDrop(&RETRY);
        let (_tmp, root) = opted_in(&[("docs/a.md", "# A\n")]);
        let roots = std::slice::from_ref(&root);

        let first = read_members(roots, soon(200), counted_open, documents).await;
        assert_eq!(first.pending, ["checkout"], "{first:?}");

        let started = Instant::now();
        let retry = read_members(roots, soon(5_000), counted_open, documents).await;
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "the retry waited for the running open ({:?})",
            started.elapsed()
        );
        assert_eq!(retry.pending, ["checkout"], "{retry:?}");
        assert_eq!(
            RETRY_OPENS.load(Ordering::SeqCst),
            1,
            "a second open started"
        );

        RETRY.release();
        wait_until_idle(&root);
        let after = read_members(roots, soon(30_000), counted_open, documents).await;
        assert_eq!(after.answered.len(), 1, "{after:?}");
        assert_eq!(after.answered[0].value, 1);
        assert_eq!(RETRY_OPENS.load(Ordering::SeqCst), 2);
    }

    fn panicking_open(_root: &Path) -> anyhow::Result<Fresh> {
        panic!("a bug in the open")
    }

    // mutation: remove the registry entry only when the thread returns (not in a drop guard).
    #[tokio::test]
    async fn a_panicking_open_is_failed_and_leaves_no_entry_in_flight() {
        let (_tmp, root) = opted_in(&[("docs/a.md", "# A\n")]);
        let roots = std::slice::from_ref(&root);

        let fanout = read_members(roots, soon(30_000), panicking_open, documents).await;
        assert_eq!(
            fanout.failed,
            [("checkout".to_owned(), PANICKED.to_owned())],
            "{fanout:?}"
        );
        assert!(!is_in_flight(&root), "a panic left the root in flight");

        let again = read_members(roots, soon(30_000), open_fresh, documents).await;
        assert_eq!(again.answered.len(), 1, "{again:?}");
    }

    fn short_busy_open(root: &Path) -> anyhow::Result<Fresh> {
        with_busy_timeout(200, || open_fresh(root))
    }

    /// Another connection holding the write lock of `root`'s index, as another process would.
    fn hold_write_lock(root: &Path) -> rusqlite::Connection {
        let holder = rusqlite::Connection::open(derived_catalog_in(root)).unwrap();
        holder.execute_batch("BEGIN IMMEDIATE").unwrap();
        holder
    }

    // mutation: pass the busy error's text through; wait without the busy timeout.
    #[tokio::test]
    async fn a_stale_index_locked_by_another_process_is_failed_after_the_busy_timeout() {
        let (_s, stale) = opted_in(&[("docs/a.md", "# A\n")]);
        let (_c, current) = opted_in(&[("docs/b.md", "# B\n")]);
        open_fresh(&stale).unwrap();
        open_fresh(&current).unwrap();
        commit_file(&stale, "docs/new.md", "# New\n");
        let _stale_lock = hold_write_lock(&stale);
        let _current_lock = hold_write_lock(&current);

        let started = Instant::now();
        let fanout = read_members(
            &[stale.clone(), current.clone()],
            soon(30_000),
            short_busy_open,
            documents,
        )
        .await;
        let waited = started.elapsed();

        assert_eq!(
            fanout.failed,
            [("checkout".to_owned(), BUSY.to_owned())],
            "{fanout:?}"
        );
        assert!(
            waited >= Duration::from_millis(200) && waited < Duration::from_secs(4),
            "the test's busy timeout of 200 ms did not apply: {waited:?}"
        );
        let answered: Vec<(&Path, usize)> = fanout
            .answered
            .iter()
            .map(|a| (a.root.as_path(), a.value))
            .collect();
        assert_eq!(
            answered,
            [(current.as_path(), 1)],
            "a current index answers under WAL while another connection holds the write lock"
        );
    }

    fn names_its_root(root: &Path) -> anyhow::Result<Fresh> {
        anyhow::bail!(
            "cannot read {}",
            root.join(".codescout/derived.db").display()
        )
    }

    fn names_its_root_inside(root: &Path) -> anyhow::Result<Fresh> {
        Err(anyhow::anyhow!("cannot read {}", root.display()))
            .map_err(|e| e.context("reading the index"))
    }

    // mutation: show the full chain (`{e:#}`); drop the check of the root in the outermost text.
    #[tokio::test]
    async fn a_failed_message_names_no_absolute_path() {
        let tmp = tempfile::tempdir().unwrap();
        let base = std::fs::canonicalize(tmp.path()).unwrap();
        let (_r, repo) = opted_in(&[("docs/a.md", "# A\n")]);
        let inside = repo.join("docs");
        let mut messages = Vec::new();
        for (opener, root) in [
            (
                names_its_root as fn(&Path) -> anyhow::Result<Fresh>,
                base.join("one"),
            ),
            (names_its_root_inside, base.join("two")),
            (open_fresh, inside.clone()),
        ] {
            let fanout =
                read_members(std::slice::from_ref(&root), soon(30_000), opener, documents).await;
            assert_eq!(fanout.failed.len(), 1, "{fanout:?}");
            messages.push(fanout.failed[0].1.clone());
        }
        for message in &messages {
            for path in [&base, &repo] {
                assert!(
                    !message.contains(&*path.to_string_lossy()),
                    "a failed message names a path: {message}"
                );
            }
        }
        assert_eq!(messages[0], COULD_NOT_READ);
        assert_eq!(messages[1], format!("{COULD_NOT_READ}: reading the index"));
        assert!(
            messages[2].contains("not the root of a git working tree"),
            "a refusal keeps its own text: {}",
            messages[2]
        );
    }

    static NAMING: Gate = Gate::new();
    fn slow_or_failing_open(root: &Path) -> anyhow::Result<Fresh> {
        if dir_name(root).starts_with("slow") {
            NAMING.wait();
        }
        anyhow::bail!("this member does not open")
    }

    // mutation: name a member by its directory always; by the fallback `repo` of an unnamed repo.
    #[tokio::test]
    async fn pending_and_failed_members_are_named_from_repo_toml_else_the_directory_name() {
        let _release = ReleaseOnDrop(&NAMING);
        let tmp = tempfile::tempdir().unwrap();
        let base = std::fs::canonicalize(tmp.path()).unwrap();
        let named = |dir: &str, name: &str| {
            let root = base.join(dir);
            let toml = format!("name = \"{name}\"\n");
            committed_checkout(&root, &[(".codescout/repo.toml", toml.as_str())]);
            root
        };
        let plain = |dir: &str| {
            let root = base.join(dir);
            committed_checkout(&root, &[("docs/a.md", "# A\n")]);
            root
        };
        let roots = vec![
            named("slow-named", "alpha-repo"),
            plain("slow-plain"),
            named("fail-named", "gamma-repo"),
            plain("fail-plain"),
        ];

        let fanout = read_members(&roots, soon(1_500), slow_or_failing_open, documents).await;

        assert_eq!(fanout.pending, ["alpha-repo", "slow-plain"], "{fanout:?}");
        let failed: Vec<&str> = fanout.failed.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(failed, ["gamma-repo", "fail-plain"]);
        NAMING.release();
        for root in &roots {
            wait_until_idle(root);
        }
    }

    #[test]
    fn the_budget_is_half_the_tool_timeout() {
        assert_eq!(fanout_budget(60), Duration::from_secs(30));
        assert_eq!(fanout_budget(1), Duration::from_millis(500));
    }
}
