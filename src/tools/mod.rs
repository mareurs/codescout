//! Tool trait and registry.
//!
//! Each tool is a struct that implements the `Tool` trait. Tools are
//! registered in the MCP server at startup.

mod core;
pub(crate) use core::write_progress;
pub use core::*;

#[cfg(all(test, unix))]
mod backslash_name_tests;
pub mod command_summary;
pub mod config;
pub mod create_file;
pub mod edit_file;
pub(crate) mod edit_repair;
pub mod file_group;
#[cfg(test)]
mod file_group_totals_tests;
pub mod file_page;
pub mod file_summary;
pub(crate) mod format;
pub mod grep;
pub(crate) mod invocation_context;
pub(crate) mod native_provenance_fence;
pub(crate) mod provenance_fence_context;
pub(crate) mod self_path;
pub(crate) mod write_report;

pub mod job_record;
pub mod librarian_adapter;
pub mod library;
pub mod libtest_compact;
pub mod markdown;
pub mod memory;
pub mod onboarding;
pub mod output;
pub mod output_buffer;
/// The `IC-15` action-labelled schema-key probe, shared by every consolidated tool.
///
/// Deliberately NOT under `src/librarian/`: the tools that need it most (`workspace`, `index`,
/// `library`, `edit_file`) are not librarian tools.
#[cfg(test)]
pub(crate) mod param_probe;
pub mod probe;
pub mod read_file;
#[cfg(test)]
pub(crate) mod route_path_tests_util;
pub mod run_command;
pub mod section_coverage;
pub mod semantic;
pub mod symbol;
pub mod tree;
pub use onboarding::Onboarding;
pub use run_command::RunCommand;
pub mod agent_records;
pub(crate) mod anchored_ledger;
pub mod guide;
pub mod guide_ledger;
pub mod guide_rearm;
/// Test instrument: follow an overflow envelope's own recovery hint with a real `read_file`.
#[cfg(test)]
pub(crate) mod hint_probe;

#[cfg(unix)]
pub mod peer;
pub mod rendezvous;

mod trusted_formatter;

/// Synchronous work of a tool call, off the async worker and stopped when the call is dropped.
pub(crate) mod blocking {
    use tokio_util::sync::CancellationToken;

    /// Run `work` on a blocking thread and wait for it. When the caller is dropped first (a
    /// timeout, a cancelled tool call), the token that `work` holds is cancelled. A blocking task
    /// cannot be aborted, so `work` must look at the token at each step and return early; nobody
    /// reads what it returns then.
    ///
    /// `work` does not run on the caller's task: a `tokio::task_local!` (`completeness_cause`) is
    /// out of its reach, so record there after this returns.
    pub(crate) async fn run_blocking_until_dropped<T: Send + 'static>(
        work: impl FnOnce(&CancellationToken) -> T + Send + 'static,
    ) -> anyhow::Result<T> {
        let stop = CancellationToken::new();
        let _stop_when_dropped = stop.clone().drop_guard();
        match tokio::task::spawn_blocking(move || work(&stop)).await {
            Ok(done) => Ok(done),
            // A panic in `work` reaches the caller as it did when `work` ran inline.
            Err(e) if e.is_panic() => std::panic::resume_unwind(e.into_panic()),
            Err(e) => Err(e.into()),
        }
    }

    /// The next entry of `walker`, or `None` at its end or once `stop` is cancelled. The walker
    /// passes over hidden and ignored entries without a look at `stop`.
    ///
    /// An `Err` is an entry that could not be read. The walker also reports a malformed pattern in
    /// an ignore file above its root that way, and then walks everything: that one is logged here,
    /// because a caller that counts it calls a complete walk partial.
    pub(crate) fn next_entry(
        walker: &mut ignore::Walk,
        stop: &CancellationToken,
    ) -> Option<Result<ignore::DirEntry, ignore::Error>> {
        loop {
            let entry = walker.next()?;
            #[cfg(test)]
            if let Ok(entry) = &entry {
                held_walk::wait_if_held(entry.path());
            }
            if stop.is_cancelled() {
                return None;
            }
            match entry {
                Err(e) if !e.is_io() => tracing::warn!(error = %e, "walk: bad ignore rule"),
                entry => return Some(entry),
            }
        }
    }

    /// Holds a walk at its first entry, so a test can drop the call while the walk runs. A test
    /// that passes waits on no clock.
    #[cfg(test)]
    pub(crate) mod held_walk {
        use std::collections::BTreeMap;
        use std::future::Future;
        use std::path::{Path, PathBuf};
        use std::sync::{mpsc, Arc, Mutex, PoisonError};
        use std::time::Duration;

        use crate::util::long_path::comparable;

        /// Long enough that only a hang reaches it, so a broken build fails instead of hanging.
        const HANG: Duration = Duration::from_secs(20);

        struct Hold {
            entered: Arc<tokio::sync::Notify>,
            released: Mutex<mpsc::Receiver<()>>,
            entries: Mutex<usize>,
        }

        /// Keyed by root, and each test has its own temp dir, so parallel tests do not meet.
        static HOLDS: Mutex<BTreeMap<PathBuf, Arc<Hold>>> = Mutex::new(BTreeMap::new());

        fn holds() -> std::sync::MutexGuard<'static, BTreeMap<PathBuf, Arc<Hold>>> {
            HOLDS.lock().unwrap_or_else(PoisonError::into_inner)
        }

        pub(super) fn wait_if_held(entry: &Path) {
            let hold = holds()
                .iter()
                .find(|(root, _)| comparable(entry).starts_with(comparable(root)))
                .map(|(_, hold)| Arc::clone(hold));
            let Some(hold) = hold else { return };
            let first = {
                let mut entries = hold.entries.lock().unwrap();
                *entries += 1;
                *entries == 1
            };
            if first {
                hold.entered.notify_one();
                let _ = hold.released.lock().unwrap().recv_timeout(HANG);
            }
        }

        /// Run `call` and drop it while its walk under `root` is held at the first entry. Release
        /// the walk and return how many entries it took: 1 when the drop stopped it.
        ///
        /// The runtime has one async thread. A walk on that thread keeps the drop away until `HANG`
        /// has passed and the walk has ended: then the call ends first, and this panics, or the
        /// count is that of the whole walk. The runtime has one blocking thread, which takes tasks
        /// in order, so the task after the walk runs when the walk has ended and the count is final.
        pub(crate) fn entries_after_a_drop<T>(root: &Path, call: impl Future<Output = T>) -> usize {
            let entered = Arc::new(tokio::sync::Notify::new());
            let (release, released) = mpsc::channel();
            let hold = Arc::new(Hold {
                entered: Arc::clone(&entered),
                released: Mutex::new(released),
                entries: Mutex::new(0),
            });
            holds().insert(root.to_path_buf(), Arc::clone(&hold));
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .max_blocking_threads(1)
                .build()
                .unwrap()
                .block_on(async {
                    tokio::select! {
                        _ = call => panic!("the call ended while its walk was held"),
                        _ = entered.notified() => {}
                    }
                    release.send(()).expect("the walk is held");
                    tokio::task::spawn_blocking(|| ()).await.unwrap();
                });
            holds().remove(root);
            let entries = *hold.entries.lock().unwrap();
            entries
        }
    }
}
