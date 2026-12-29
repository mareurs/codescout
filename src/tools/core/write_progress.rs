//! Per-call disk-write progress tracking for honest [`ToolTimedOut`] reporting.
//!
//! When the server's `tool_timeout_secs` cancels a tool future mid-flight, the caller
//! needs to know whether a file-mutating tool actually touched disk before timing out.
//! Defaults to [`WriteState::Unknown`] so uninstrumented tools (read-only tools,
//! `run_command`, etc.) never make false claims about disk state.
//!
//! File-mutating tools (`edit_file` — including its markdown grammar in
//! `tools::markdown::edit_markdown` — `edit_code`, and `create_file`) opt in via
//! `Tool::tracks_write_progress() == true` and transition the task-local
//! [`WriteProgress`] around every disk mutation (`BeforeWrite` → `Writing` → `Written`,
//! or back to `BeforeWrite` after a clean post-write rollback).

use std::future::Future;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

/// Observed disk-write state of a single tool invocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum WriteState {
    /// Tool does not track disk writes (read-only or uninstrumented writer).
    Unknown = 0,
    /// Instrumented file-write tool entered; no disk write has started yet.
    BeforeWrite = 1,
    /// A disk write (or rollback) is currently in progress.
    Writing = 2,
    /// The disk write completed before the timeout hit.
    Written = 3,
}

/// Shared per-call atomic holder for [`WriteState`].
///
/// Created in `dispatch_tool_call` and shared with the tool future via a
/// `tokio::task_local!` scope so `race_against_cancel_tracked` can read the exact
/// final state immediately after `tokio::time::timeout` drops the tool future.
#[derive(Debug, Default)]
pub(crate) struct WriteProgress(AtomicU8);

impl WriteProgress {
    pub(crate) fn new() -> Self {
        Self(AtomicU8::new(WriteState::Unknown as u8))
    }

    pub(crate) fn load(&self) -> WriteState {
        match self.0.load(Ordering::Acquire) {
            1 => WriteState::BeforeWrite,
            2 => WriteState::Writing,
            3 => WriteState::Written,
            _ => WriteState::Unknown,
        }
    }

    pub(crate) fn mark_before_write(&self) {
        self.0
            .store(WriteState::BeforeWrite as u8, Ordering::Release);
    }

    pub(crate) fn mark_writing(&self) {
        self.0.store(WriteState::Writing as u8, Ordering::Release);
    }

    pub(crate) fn mark_written(&self) {
        self.0.store(WriteState::Written as u8, Ordering::Release);
    }
}

tokio::task_local! {
    static WRITE_PROGRESS: Arc<WriteProgress>;
}

/// Run `fut` with `progress` installed as the current task's write-progress tracker.
pub(crate) async fn scope<F>(progress: Arc<WriteProgress>, fut: F) -> F::Output
where
    F: Future,
{
    WRITE_PROGRESS.scope(progress, fut).await
}

/// Record that this instrumented file-write tool has not started writing to disk.
/// No-op when called outside a server dispatch scope (e.g. direct unit tests).
pub(crate) fn mark_before_write() {
    let _ = WRITE_PROGRESS.try_with(|p| p.mark_before_write());
}

/// Record that a disk write (or rollback) is about to start.
/// No-op when called outside a server dispatch scope.
pub(crate) fn mark_writing() {
    let _ = WRITE_PROGRESS.try_with(|p| p.mark_writing());
}

/// Record that the disk write has completed.
/// No-op when called outside a server dispatch scope.
pub(crate) fn mark_written() {
    let _ = WRITE_PROGRESS.try_with(|p| p.mark_written());
}
