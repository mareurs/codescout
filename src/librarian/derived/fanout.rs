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
pub(crate) struct Answered<T> {
    pub repo: String,
    pub root: PathBuf,
    pub value: T,
}

/// What [`read_members`] gathered, each list in the order of the roots it was given: the members
/// that answered, the names of those still opening at the deadline, and the name and the fixed or
/// outermost message of each that failed. No message names an absolute path.
#[derive(Debug)]
pub(crate) struct Fanout<T> {
    pub answered: Vec<Answered<T>>,
    pub pending: Vec<String>,
    pub failed: Vec<(String, String)>,
}

/// The time a fan-out may take: half of the tool timeout (`tool_timeout_secs`, 60 s by default),
/// so the call still has time to answer with what came back (E4b2-R10).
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
/// still names `root` is replaced by [`COULD_NOT_READ`]. Doctor words its `not_run` reasons with it
/// (E4d-R14), by the same rule.
pub(crate) fn failure_text(e: &anyhow::Error, root: &Path) -> String {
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

/// Members whose open a test holds, and a clock that only the test moves: the load of the machine
/// cannot decide which member of a fan-out is pending.
#[cfg(test)]
pub(crate) mod held {
    use std::future::Future;
    use std::pin::Pin;
    use std::sync::mpsc;

    use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

    use super::*;
    use crate::librarian::derived::reader::open_fresh;

    // cap-class: NOT_A_CAP — a test's wall-clock bound on how long a held open waits, so a test whose held opens never all begin still ends; it shapes no result
    const HELD_MAX_WAIT: Duration = Duration::from_secs(300);

    /// Where the open of each held root reports itself, with the sender whose drop releases it.
    /// Keyed by root, and each test has its own temp dir, so parallel tests do not meet.
    static HELD: Mutex<BTreeMap<PathBuf, UnboundedSender<mpsc::Sender<()>>>> =
        Mutex::new(BTreeMap::new());

    fn held() -> std::sync::MutexGuard<'static, BTreeMap<PathBuf, UnboundedSender<mpsc::Sender<()>>>>
    {
        HELD.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Report the open of `root` and wait for its release, when a [`Held`] holds `root`.
    pub(crate) fn wait_if_held(root: &Path) {
        let Some(opens) = held().get(root).cloned() else {
            return;
        };
        let (release, released) = mpsc::channel();
        // A test that already released took the receiver with it: the failed send drops `release`.
        let _ = opens.send(release);
        let _ = released.recv_timeout(HELD_MAX_WAIT);
    }

    /// [`open_fresh`], after [`wait_if_held`].
    pub(crate) fn open_unless_held(root: &Path) -> anyhow::Result<Fresh> {
        wait_if_held(root);
        open_fresh(root)
    }

    /// Holds the open of each of its roots until [`Held::release`] or its drop (so a failing test
    /// leaves no thread waiting), and owns the paused runtime the fan-out runs on. Make it after
    /// the temp dir: its drop then waits for the opens before the directory goes.
    ///
    /// The runtime has one blocking thread per held root and one more. Its pool runs tasks in the
    /// order they were spawned, and a thread takes the next one when the one before has completed.
    /// So when all the held opens have begun, the work of every other member runs on the one thread
    /// left, in order, and [`settle`] can wait for it, whatever the order of the roots.
    pub(crate) struct Held {
        roots: Vec<PathBuf>,
        opens: UnboundedReceiver<mpsc::Sender<()>>,
        waiting: Vec<mpsc::Sender<()>>,
        runtime: tokio::runtime::Runtime,
    }

    impl Held {
        pub(crate) fn new<P: AsRef<Path>>(roots: &[P]) -> Self {
            let (report, opens) = unbounded_channel();
            let roots: Vec<PathBuf> = roots.iter().map(|r| r.as_ref().to_path_buf()).collect();
            held().extend(roots.iter().map(|root| (root.clone(), report.clone())));
            Held {
                opens,
                waiting: Vec::new(),
                runtime: tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .start_paused(true)
                    .max_blocking_threads(roots.len() + 1)
                    .build()
                    .unwrap(),
                roots,
            }
        }

        pub(crate) fn block_on<T>(&self, call: impl Future<Output = T>) -> T {
            self.runtime.block_on(call)
        }

        /// Run `call` until every held open has begun: all of them are in flight at once, unless one
        /// has already waited [`HELD_MAX_WAIT`]. An answer before that is a panic.
        fn all_begin<T>(&mut self, mut call: Pin<&mut impl Future<Output = T>>) {
            let Held {
                roots,
                opens,
                waiting,
                runtime,
            } = self;
            runtime.block_on(async {
                while waiting.len() < roots.len() {
                    tokio::select! {
                        biased;
                        _ = &mut call => panic!("answered before the held opens began"),
                        Some(release) = opens.recv() => waiting.push(release),
                    }
                }
            });
        }

        /// The answer of `call`, whose held opens are released once all of them occupy their
        /// threads at the same time. A call that waits for one open before it begins the next is
        /// let go only by [`HELD_MAX_WAIT`], and may then answer: let the opens meet before they
        /// block, so that such a call fails, and at once.
        pub(crate) fn answer_after_all_begin<T>(&mut self, call: impl Future<Output = T>) -> T {
            let mut call = std::pin::pin!(call);
            self.all_begin(call.as_mut());
            self.release();
            self.block_on(call)
        }

        /// The answer of `call`, whose fan-out has `budget`. Once the held opens have begun and
        /// every other member has finished ([`settle`]), move the clock to just before the
        /// deadline and then just past it. An answer before the deadline is a panic. So is no
        /// answer after it: the opens are still held then, and a call that waits for them did not
        /// keep its deadline.
        pub(crate) fn answer_at_deadline<T>(
            &mut self,
            budget: Duration,
            call: impl Future<Output = T>,
        ) -> T {
            /// Move the paused clock by `by`, and give the call the turns to see it.
            async fn pass(by: Duration) {
                tokio::time::advance(by).await;
                for _ in 0..16 {
                    tokio::task::yield_now().await;
                }
            }

            let margin = Duration::from_millis(100);
            let mut call = std::pin::pin!(call);
            self.all_begin(call.as_mut());
            self.block_on(async {
                tokio::select! {
                    biased;
                    _ = &mut call => panic!("answered before the deadline, {budget:?}"),
                    () = async { settle().await; pass(budget - margin).await } => {}
                }
                tokio::select! {
                    biased;
                    answer = &mut call => answer,
                    () = pass(margin * 2) => panic!("no answer at the deadline, {budget:?}"),
                }
            })
        }

        /// Let every held open go on, and hold none that begins later.
        pub(crate) fn release(&mut self) {
            for root in self.roots.drain(..) {
                held().remove(&root);
            }
            self.opens.close();
            while self.opens.try_recv().is_ok() {}
            self.waiting.clear();
        }

        /// [`Held::release`], then wait until every open has ended: tokio moves a paused clock to
        /// the next timer only when no blocking task is running or queued.
        pub(crate) fn finish(&mut self) {
            self.release();
            self.block_on(async { tokio::time::sleep(Duration::from_millis(1)).await });
        }
    }

    /// Wait until the members that are not held have finished, once every held open has begun: one
    /// blocking thread is left then, so an empty task on it ends after all the work queued before
    /// it. A member may queue its next blocking step when one has ended, so do it for more rounds
    /// than a member has steps, each with a turn for the call to queue it.
    async fn settle() {
        for _ in 0..16 {
            tokio::task::spawn_blocking(|| ()).await.unwrap();
            tokio::task::yield_now().await;
        }
    }

    impl Drop for Held {
        fn drop(&mut self) {
            self.release();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Instant;

    use futures::FutureExt as _;

    use super::held::{open_unless_held, wait_if_held, Held};
    use super::*;
    use crate::librarian::derived::query;
    use crate::librarian::derived::reader::{open_fresh, Refresh};
    use crate::librarian::derived::schema::{derived_catalog_in, with_busy_timeout};
    use crate::librarian::derived::testkit::{committed_checkout, git, opted_in};

    fn is_in_flight(root: &Path) -> bool {
        in_flight().contains_key(root)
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

    // mutation: wait for the thread with no deadline; cancel or skip the open of a pending member.
    #[test]
    fn a_member_over_the_deadline_is_pending_and_its_open_still_finishes() {
        let (_tmp, root) = opted_in(&[("docs/a.md", "# A\n")]);
        assert!(
            !derived_catalog_in(&root).exists(),
            "precondition: no index yet"
        );
        let mut held = Held::new(&[&root]);

        let fanout = held.answer_at_deadline(Duration::from_millis(200), async {
            read_members(
                std::slice::from_ref(&root),
                soon(200),
                open_unless_held,
                documents,
            )
            .await
        });
        assert_eq!(
            fanout.pending,
            ["checkout"],
            "the deadline was not kept: {fanout:?}"
        );
        assert!(fanout.answered.is_empty() && fanout.failed.is_empty());
        assert!(is_in_flight(&root), "the open is still running");

        held.finish();
        assert!(
            !is_in_flight(&root),
            "an ended open left the root in flight"
        );
        assert_eq!(
            open_fresh(&root).unwrap().refresh,
            Refresh::Current,
            "the pending open finished on its thread and left the index current"
        );
    }

    fn held_then_failing_open(root: &Path) -> anyhow::Result<Fresh> {
        wait_if_held(root);
        anyhow::bail!("this member does not open")
    }

    // mutation: give each member its own budget (N waits); wait with no deadline.
    #[test]
    fn one_deadline_bounds_the_wait_for_many_slow_members() {
        let tmp = tempfile::tempdir().unwrap();
        let base = std::fs::canonicalize(tmp.path()).unwrap();
        let roots: Vec<PathBuf> = (0..4).map(|i| base.join(format!("slow-{i}"))).collect();
        let mut held = Held::new(&roots);

        let fanout = held.answer_at_deadline(Duration::from_millis(300), async {
            read_members(&roots, soon(300), held_then_failing_open, documents).await
        });

        assert_eq!(
            fanout.pending,
            ["slow-0", "slow-1", "slow-2", "slow-3"],
            "four slow members were not all pending after one budget: {fanout:?}"
        );
    }

    static RETRY_OPENS: AtomicUsize = AtomicUsize::new(0);
    fn counted_open(root: &Path) -> anyhow::Result<Fresh> {
        RETRY_OPENS.fetch_add(1, Ordering::SeqCst);
        open_unless_held(root)
    }

    // mutation: drop the in-flight check; wait for the running open; start a second open and
    // report the member pending without waiting for it.
    #[test]
    fn a_retry_while_an_open_is_in_flight_is_pending_at_once_and_starts_no_second_open() {
        let (_tmp, root) = opted_in(&[("docs/a.md", "# A\n")]);
        let roots = std::slice::from_ref(&root);
        let mut held = Held::new(roots);

        let first = held.answer_at_deadline(Duration::from_millis(200), async {
            read_members(roots, soon(200), counted_open, documents).await
        });
        assert_eq!(first.pending, ["checkout"], "{first:?}");

        // "At once" is one poll: a retry that waits for anything has no answer yet.
        let retry = held
            .block_on(async {
                read_members(roots, soon(5_000), counted_open, documents).now_or_never()
            })
            .expect("the retry waited for the running open");
        assert_eq!(retry.pending, ["checkout"], "{retry:?}");

        // Counted when every open has ended, so a second one cannot start after the count.
        held.finish();
        assert_eq!(
            RETRY_OPENS.load(Ordering::SeqCst),
            1,
            "a second open started"
        );

        let after = held
            .block_on(async { read_members(roots, soon(30_000), counted_open, documents).await });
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
            |fresh| {
                let ms: i64 = fresh
                    .conn
                    .query_row("PRAGMA busy_timeout", [], |row| row.get(0))?;
                assert_eq!(ms, 200, "precondition: the test's busy timeout applies");
                documents(fresh)
            },
        )
        .await;
        let waited = started.elapsed();

        assert_eq!(
            fanout.failed,
            [("checkout".to_owned(), BUSY.to_owned())],
            "{fanout:?}"
        );
        assert!(
            waited >= Duration::from_millis(200),
            "failed without waiting the busy timeout of 200 ms: {waited:?}"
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

    // mutation: name a member by its directory always; by the fallback `repo` of an unnamed repo;
    // take every member after the first pending one for pending.
    #[test]
    fn pending_and_failed_members_are_named_from_repo_toml_else_the_directory_name() {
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
            named("fail-named", "gamma-repo"),
            plain("fail-plain"),
            plain("slow-plain"),
        ];
        let mut held = Held::new(&[&roots[0], &roots[3]]);

        let fanout = held.answer_at_deadline(Duration::from_millis(300), async {
            read_members(&roots, soon(300), held_then_failing_open, documents).await
        });

        assert_eq!(fanout.pending, ["alpha-repo", "slow-plain"], "{fanout:?}");
        let failed: Vec<&str> = fanout.failed.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(failed, ["gamma-repo", "fail-plain"]);
    }

    #[test]
    fn the_budget_is_half_the_tool_timeout() {
        assert_eq!(fanout_budget(60), Duration::from_secs(30));
        assert_eq!(fanout_budget(1), Duration::from_millis(500));
    }
}
