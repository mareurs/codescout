use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt, EnvFilter, Layer};

/// Directory containing `.codescout/` for the current project.
/// Set once during `init()`, read by the panic hook.
static CODESCOUT_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Path to the current diagnostic log file (when `--diagnostic` is active).
static DIAGNOSTIC_PATH: OnceLock<PathBuf> = OnceLock::new();

/// Set by `main` just before it shuts the tokio runtime down. From then on the runtime's time
/// driver is gone, and a timer polled by a thread that outlives the runtime panics (and, with
/// `panic = "abort"`, kills the process). The panic hook reads it, so a `crash.log` line tells a
/// panic at exit from one in the middle of a session.
static SHUTDOWN_STARTED: AtomicBool = AtomicBool::new(false);

/// Record that the runtime shutdown is about to begin. Called once, by `main`.
pub fn mark_shutdown_started() {
    SHUTDOWN_STARTED.store(true, Ordering::SeqCst);
}

fn shutdown_started() -> bool {
    SHUTDOWN_STARTED.load(Ordering::SeqCst)
}

/// Rotate log files in `dir`: keep last 3 numbered backups.
/// debug.log.3 → deleted
/// debug.log.2 → debug.log.3
/// debug.log.1 → debug.log.2
/// debug.log   → debug.log.1
pub fn rotate_logs(dir: &Path) {
    const KEEP: u32 = 3;
    // Delete oldest
    let _ = std::fs::remove_file(dir.join(format!("debug.log.{}", KEEP)));
    // Shift numbered backups downward (highest first to avoid clobbering)
    for i in (1..KEEP).rev() {
        let from = dir.join(format!("debug.log.{}", i));
        let to = dir.join(format!("debug.log.{}", i + 1));
        let _ = std::fs::rename(from, to);
    }
    // Move current log to .1
    let _ = std::fs::rename(dir.join("debug.log"), dir.join("debug.log.1"));
}

/// Pick the first candidate for a diagnostic log's 4-hex-character ID.
/// The log file is reserved separately because a random candidate can collide.
fn generate_instance_id() -> u16 {
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_usize(std::process::id() as usize);
    hasher.finish() as u16
}

/// Rotate diagnostic log files: keep the 6 most recent by mtime.
/// Different from `rotate_logs` which uses numbered backups for a single file.
pub fn rotate_diagnostic_logs(dir: &Path) {
    const KEEP: usize = 6;

    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            name.starts_with("diagnostic-") && name.ends_with(".log")
        })
        .filter_map(|e| {
            let mtime = e.metadata().ok()?.modified().ok()?;
            Some((e.path(), mtime))
        })
        .collect();

    if entries.len() <= KEEP {
        return;
    }

    // Sort newest first
    entries.sort_by_key(|b| std::cmp::Reverse(b.1));

    // Remove everything beyond the 6th
    for (path, _) in &entries[KEEP..] {
        let _ = std::fs::remove_file(path);
    }
}

/// Hard cap per log file before size-based rotation fires.
///
/// Defense-in-depth against runtime log-flooding bugs (e.g. BUG-047 — a spinning
/// `Poll::Pending` emitted millions of WARN lines per second until two files
/// reached 268 GB each). Count-based `rotate_logs` runs only at startup; this
/// cap runs on every write.
// cap-class: NOT_A_CAP — log-file rotation size; it bounds on-disk log growth and no tool result is derived from it
const MAX_LOG_BYTES: u64 = 50 * 1024 * 1024; // 50 MiB

/// Write-only file wrapper that rotates to numbered backups when growth would
/// exceed `max_bytes`. Keeps 3 backups (`.1`, `.2`, `.3`).
///
/// Used as the underlying `Write` for `tracing_appender::non_blocking` so the
/// rotation runs on the dedicated log-writer thread, never on the hot path.
struct SizeRotatingFile {
    path: PathBuf,
    file: std::fs::File,
    max_bytes: u64,
    current_bytes: u64,
}

impl SizeRotatingFile {
    const KEEP: u32 = 3;

    fn open(path: PathBuf, max_bytes: u64) -> std::io::Result<Self> {
        Self::open_with(
            path,
            max_bytes,
            std::fs::OpenOptions::new().create_new(true),
        )
    }

    fn open_truncating(path: PathBuf, max_bytes: u64) -> std::io::Result<Self> {
        Self::open_with(
            path,
            max_bytes,
            std::fs::OpenOptions::new().create(true).truncate(true),
        )
    }

    fn open_with(
        path: PathBuf,
        max_bytes: u64,
        options: &mut std::fs::OpenOptions,
    ) -> std::io::Result<Self> {
        let file = options.write(true).open(&path)?;
        Ok(Self {
            path,
            file,
            max_bytes,
            current_bytes: 0,
        })
    }

    /// Shift `.N` → `.N+1` (descending), current → `.1`, open fresh file.
    /// Mirrors `rotate_logs` but runs mid-session on size, not at startup.
    fn rotate(&mut self) -> std::io::Result<()> {
        let _ = std::fs::remove_file(numbered(&self.path, Self::KEEP));
        for i in (1..Self::KEEP).rev() {
            let _ = std::fs::rename(numbered(&self.path, i), numbered(&self.path, i + 1));
        }
        let _ = std::fs::rename(&self.path, numbered(&self.path, 1));
        self.file = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&self.path)?;
        self.current_bytes = 0;
        Ok(())
    }
}

/// Append `.{n}` to a log path: `debug.log` + `1` → `debug.log.1`.
fn numbered(path: &Path, n: u32) -> PathBuf {
    let mut s = path.as_os_str().to_os_string();
    s.push(format!(".{n}"));
    PathBuf::from(s)
}

fn open_diagnostic_log(dir: &Path, first_id: u16) -> std::io::Result<(String, SizeRotatingFile)> {
    for offset in 0..=u16::MAX {
        let id = format!("{:04x}", first_id.wrapping_add(offset));
        let path = dir.join(format!("diagnostic-{id}.log"));
        match SizeRotatingFile::open(path, MAX_LOG_BYTES) {
            Ok(file) => return Ok((id, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }

    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "all diagnostic log IDs are already in use",
    ))
}

impl std::io::Write for SizeRotatingFile {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.current_bytes.saturating_add(buf.len() as u64) > self.max_bytes {
            // Best-effort rotation — if it fails, keep writing to the current
            // file rather than lose the log line entirely.
            let _ = self.rotate();
        }
        let n = self.file.write(buf)?;
        self.current_bytes = self.current_bytes.saturating_add(n as u64);
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.file.flush()
    }
}

/// Logging init result — holds worker guards and optional instance ID.
pub struct LoggingGuards {
    /// MUST be held for the lifetime of main. Dropping flushes and closes writers.
    pub guards: Vec<WorkerGuard>,
    /// 4-hex-char instance ID when diagnostic mode is active, for span injection.
    pub instance_id: Option<String>,
}

/// One `crash.log` record: the `epoch=N  PANIC  ` prefix older lines carry, then the panicking
/// thread, whether `main` had started the runtime shutdown, the panic message and the stack.
fn crash_record(
    epoch: u64,
    thread: &str,
    shutdown_started: bool,
    info: &dyn std::fmt::Display,
    backtrace: &dyn std::fmt::Display,
) -> String {
    format!(
        "epoch={epoch}  PANIC  thread={thread} shutdown_started={shutdown_started}  {info}\n{backtrace}\n"
    )
}

/// Install a panic hook that persists crash info to disk via synchronous I/O.
///
/// With `panic = "abort"` in release builds, `Drop` impls never run on panic —
/// the `non_blocking` tracing writer's buffer is silently lost.  This hook runs
/// *before* the abort, writing directly to `.codescout/crash.log` (and the
/// diagnostic log if active).  Synchronous writes bypass the non-blocking
/// pipeline entirely, so the crash message reaches disk even under abort.
fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let thread = std::thread::current();
        let msg = crash_record(
            epoch,
            thread.name().unwrap_or("<unnamed>"),
            shutdown_started(),
            info,
            // Forced: `RUST_BACKTRACE` is unset in the MCP launcher, and the stack is the one
            // fact the core dump cannot give back (it holds addresses; the names come from the
            // symbol table the release profile keeps).
            &std::backtrace::Backtrace::force_capture(),
        );

        // Write to .codescout/crash.log (always attempted)
        if let Some(dir) = CODESCOUT_DIR.get() {
            write_crash_record(dir, &msg);
        }
        // Also append to current diagnostic log if diagnostic mode is active
        if let Some(path) = DIAGNOSTIC_PATH.get() {
            sync_append(path, &msg);
        }
        // Default hook: prints to stderr
        default_hook(info);
    }));
}

/// Append `msg` to `path` synchronously.  Failures are silently ignored —
/// we're already in a panic handler; there's nothing useful to do with an
/// I/O error here.
fn sync_append(path: &Path, msg: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = f.write_all(msg.as_bytes());
        let _ = f.flush();
    }
}

/// Append one crash record to `<dir>/crash.log`, making `dir` first. The directory exists only
/// when `--debug` asked for logs, so a command that aborts in a directory without `.codescout/`
/// would leave no record; making it here, in the one case that the process dies, adds no
/// directory to a normal run.
fn write_crash_record(dir: &Path, msg: &str) {
    let _ = std::fs::create_dir_all(dir);
    sync_append(&dir.join("crash.log"), msg);
}

/// Whether the command line asks for debug logging: `--debug` or `--diagnostic` as an argument
/// of the `start` subcommand, the only command that defines them. `args` is the whole command
/// line, program name first.
///
/// Logging starts before the CLI is parsed, so this reads the raw arguments. It looks at no other
/// subcommand's arguments: a script's arguments (`codescout py`) and a JSON argument (`codescout
/// call`) are free-form text that can hold any word.
pub fn debug_requested(args: &[String]) -> bool {
    let mut i = 1;
    while let Some(arg) = args.get(i) {
        if arg == "--client" {
            i += 2;
        } else if arg.starts_with("--client=") {
            i += 1;
        } else {
            break;
        }
    }
    args.get(i).is_some_and(|command| command == "start")
        && args[i + 1..]
            .iter()
            .any(|arg| arg == "--debug" || arg == "--diagnostic")
}

/// The directory the log files go in: `<project>/.codescout` when `args` name an existing
/// directory with `--project` or `-p`, else `<cwd>/.codescout`.
///
/// Logging starts before the CLI is parsed, so it cannot ask clap. A server started with
/// `--project /x` from another directory wrote its logs under that other directory. A path
/// that is not a directory means "the cwd": creating `.codescout` under a typo is how a log
/// directory appears where no project exists.
pub(crate) fn log_dir_for(args: &[String], cwd: &Path) -> PathBuf {
    let named = args.iter().enumerate().find_map(|(i, arg)| {
        if arg == "--project" || arg == "-p" {
            args.get(i + 1).cloned()
        } else {
            // clap reads `-p=/x` and `-p/x` alike.
            arg.strip_prefix("--project=")
                .or_else(|| arg.strip_prefix("-p="))
                .or_else(|| arg.strip_prefix("-p"))
                .map(str::to_string)
        }
    });
    named
        // `join` with an absolute path yields that path, so one expression covers both forms.
        .map(|path| cwd.join(path))
        .filter(|path| path.is_dir())
        .unwrap_or_else(|| cwd.to_path_buf())
        .join(".codescout")
}

/// Initialise tracing.
///
/// - `debug`: enables both DEBUG-level file logging to `.codescout/debug.log`
///   and INFO-level diagnostic logging to `.codescout/diagnostic-<hash>.log`.
///
/// Returns guards that MUST be held for the lifetime of `main`, plus the
/// diagnostic instance ID (if active) for root span injection.
pub fn init(debug: bool) -> LoggingGuards {
    let mut guards = Vec::new();

    // ANSI colouring is disabled unconditionally: codescout's stderr is captured by the
    // MCP client (e.g. the VS Code "server stderr" panel), which renders escape codes
    // literally rather than as colours. The file layers below already pass with_ansi(false).
    let stderr_layer = tracing_subscriber::fmt::layer()
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .with_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")));

    let log_dir = log_dir_for(
        &std::env::args().collect::<Vec<_>>(),
        &std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from(".")),
    );

    // Store for the panic hook — even when debug is off, crash.log is useful.
    CODESCOUT_DIR.set(log_dir.clone()).ok();

    if debug {
        if let Err(e) = std::fs::create_dir_all(&log_dir) {
            eprintln!("codescout: could not create log directory: {e}");
        }
    }

    // --- Debug file layer (DEBUG level) ---
    let debug_layer = if debug {
        rotate_logs(&log_dir);
        match SizeRotatingFile::open_truncating(log_dir.join("debug.log"), MAX_LOG_BYTES) {
            Ok(file) => {
                let (non_blocking, guard) = tracing_appender::non_blocking(file);
                guards.push(guard);
                Some(
                    tracing_subscriber::fmt::layer()
                        .with_writer(non_blocking)
                        .with_ansi(false)
                        .with_filter(EnvFilter::new("debug")),
                )
            }
            Err(e) => {
                eprintln!("codescout: could not open debug log: {e}");
                None
            }
        }
    } else {
        None
    };

    // --- Diagnostic file layer (INFO level) ---
    let mut instance_id = None;
    let diagnostic_layer = if debug {
        rotate_diagnostic_logs(&log_dir);
        match open_diagnostic_log(&log_dir, generate_instance_id()) {
            Ok((id, file)) => {
                DIAGNOSTIC_PATH.set(file.path.clone()).ok();
                let (non_blocking, guard) = tracing_appender::non_blocking(file);
                guards.push(guard);
                instance_id = Some(id);
                Some(
                    tracing_subscriber::fmt::layer()
                        .with_writer(non_blocking)
                        .with_ansi(false)
                        .with_filter(EnvFilter::new("info")),
                )
            }
            Err(e) => {
                eprintln!(
                    "codescout: could not open diagnostic log in {}: {e}",
                    log_dir.display()
                );
                None
            }
        }
    } else {
        None
    };

    // try_init returns Err when a global subscriber is already set (common in tests
    // where multiple test threads each call init). Surface any failure to stderr so
    // production startups don't silently lose all tracing.
    if let Err(e) = tracing_subscriber::registry()
        .with(stderr_layer)
        .with(debug_layer)
        .with(diagnostic_layer)
        .try_init()
    {
        eprintln!("codescout: failed to initialize tracing: {e}");
    }

    install_panic_hook();

    LoggingGuards {
        guards,
        instance_id,
    }
}

/// Captures the log lines that `tracing` writes on this thread while the guard lives.
#[cfg(test)]
pub(crate) mod test_support {
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    pub(crate) struct LogCapture(Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for LogCapture {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for LogCapture {
        type Writer = LogCapture;
        fn make_writer(&'a self) -> LogCapture {
            self.clone()
        }
    }

    /// A process-wide default that records nothing but calls every callsite interesting, so
    /// `tracing` never caches a callsite as "never" and each event asks the thread's own
    /// dispatcher, the capture of [`LogCapture::start`] where one is set.
    struct InterestedInEverything;

    impl tracing::Subscriber for InterestedInEverything {
        fn register_callsite(
            &self,
            _: &'static tracing::Metadata<'static>,
        ) -> tracing::subscriber::Interest {
            tracing::subscriber::Interest::sometimes()
        }
        fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
            false
        }
        fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
            tracing::span::Id::from_u64(1)
        }
        fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
        fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
        fn event(&self, _: &tracing::Event<'_>) {}
        fn enter(&self, _: &tracing::span::Id) {}
        fn exit(&self, _: &tracing::span::Id) {}
    }

    impl LogCapture {
        /// Starts a capture of every line at `level` or above, without ANSI colours. The lines
        /// are captured until the guard is dropped. A task spawned on a current-thread runtime
        /// logs into the capture; a task on another thread does not.
        ///
        /// The first call also sets [`InterestedInEverything`] as the process-wide default.
        /// Without it, a callsite that another test thread reached first, with no subscriber,
        /// could cache "never interested" while this capture was being registered, and its
        /// events never reached the capture: the leg test lost its line in one of two full runs.
        pub(crate) fn start(level: tracing::Level) -> (Self, tracing::subscriber::DefaultGuard) {
            static GLOBAL: std::sync::Once = std::sync::Once::new();
            GLOBAL.call_once(|| {
                let _ = tracing::subscriber::set_global_default(InterestedInEverything);
            });
            let capture = Self::default();
            let subscriber = tracing_subscriber::fmt()
                .with_writer(capture.clone())
                .with_ansi(false)
                .with_max_level(level)
                .finish();
            (capture, tracing::subscriber::set_default(subscriber))
        }

        pub(crate) fn text(&self) -> String {
            String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotate_diagnostic_keeps_last_6() {
        let dir = tempfile::tempdir().unwrap();
        // Create 8 diagnostic files with staggered mtimes
        for i in 0..8 {
            let path = dir.path().join(format!("diagnostic-{:04x}.log", i));
            std::fs::write(&path, format!("log {i}")).unwrap();
            let mtime = filetime::FileTime::from_unix_time(1000 + i as i64, 0);
            filetime::set_file_mtime(&path, mtime).unwrap();
        }

        super::rotate_diagnostic_logs(dir.path());

        let mut remaining: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        remaining.sort();
        assert_eq!(
            remaining.len(),
            6,
            "should keep exactly 6 files: {remaining:?}"
        );
        // The two oldest (0000 and 0001) should be deleted
        assert!(!remaining.contains(&"diagnostic-0000.log".to_string()));
        assert!(!remaining.contains(&"diagnostic-0001.log".to_string()));
    }

    #[test]
    fn rotate_diagnostic_ignores_non_diagnostic_files() {
        let dir = tempfile::tempdir().unwrap();
        // Create 8 diagnostic files + 3 non-diagnostic files
        for i in 0..8 {
            let path = dir.path().join(format!("diagnostic-{:04x}.log", i));
            std::fs::write(&path, format!("log {i}")).unwrap();
            let mtime = filetime::FileTime::from_unix_time(1000 + i as i64, 0);
            filetime::set_file_mtime(&path, mtime).unwrap();
        }
        std::fs::write(dir.path().join("debug.log"), "debug").unwrap();
        std::fs::write(dir.path().join("debug.log.1"), "debug old").unwrap();
        std::fs::write(dir.path().join("random.txt"), "other").unwrap();

        super::rotate_diagnostic_logs(dir.path());

        let all: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        // 6 diagnostic + 3 non-diagnostic = 9
        assert_eq!(
            all.len(),
            9,
            "non-diagnostic files must be untouched: {all:?}"
        );
    }

    #[test]
    fn diagnostic_log_open_preserves_an_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("diagnostic-a123.log");
        std::fs::write(&path, "previous diagnostics").unwrap();

        let result = super::SizeRotatingFile::open(path.clone(), super::MAX_LOG_BYTES);

        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "previous diagnostics"
        );
        assert_eq!(
            result.err().map(|error| error.kind()),
            Some(std::io::ErrorKind::AlreadyExists)
        );
    }

    #[test]
    fn diagnostic_log_retries_an_occupied_id_and_keeps_the_file() {
        use std::io::Write;

        let dir = tempfile::tempdir().unwrap();
        let occupied = dir.path().join("diagnostic-ffff.log");
        std::fs::write(&occupied, "previous diagnostics").unwrap();

        let (id, mut file) = super::open_diagnostic_log(dir.path(), u16::MAX).unwrap();
        file.write_all(b"new diagnostics").unwrap();
        file.flush().unwrap();

        assert_eq!(id, "0000");
        assert_eq!(
            std::fs::read_to_string(&occupied).unwrap(),
            "previous diagnostics"
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("diagnostic-0000.log")).unwrap(),
            "new diagnostics"
        );
    }

    #[test]
    fn rotate_keeps_last_3() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();

        // Populate 4 log files with their own name as content (for verification)
        for name in &["debug.log", "debug.log.1", "debug.log.2", "debug.log.3"] {
            std::fs::write(p.join(name), name.as_bytes()).unwrap();
        }

        rotate_logs(p);

        // Original debug.log.3 is deleted — no debug.log.4 should exist
        assert!(!p.join("debug.log.4").exists());
        // debug.log.3 now contains original debug.log.2 content
        assert_eq!(
            std::fs::read_to_string(p.join("debug.log.3")).unwrap(),
            "debug.log.2"
        );
        // debug.log.2 now contains original debug.log.1 content
        assert_eq!(
            std::fs::read_to_string(p.join("debug.log.2")).unwrap(),
            "debug.log.1"
        );
        // debug.log.1 now contains original debug.log content
        assert_eq!(
            std::fs::read_to_string(p.join("debug.log.1")).unwrap(),
            "debug.log"
        );
        // debug.log itself is gone (renamed to .1)
        assert!(!p.join("debug.log").exists());
    }

    #[test]
    fn rotate_works_when_no_files_exist() {
        let dir = tempfile::tempdir().unwrap();
        rotate_logs(dir.path()); // Must not panic
    }

    #[test]
    fn rotate_works_with_only_current_log() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        std::fs::write(p.join("debug.log"), b"hello").unwrap();
        rotate_logs(p);
        assert!(!p.join("debug.log").exists());
        assert_eq!(
            std::fs::read_to_string(p.join("debug.log.1")).unwrap(),
            "hello"
        );
    }

    #[test]
    fn sync_append_creates_and_appends() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("crash.log");

        // First write creates the file
        sync_append(&path, "line 1\n");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "line 1\n");

        // Second write appends
        sync_append(&path, "line 2\n");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "line 1\nline 2\n");
    }

    // mutation: leave the directory out of the crash write. The panic hook writes `<cwd>/.codescout/
    // crash.log`, and the directory is made only when `--debug` asks for logs. A CLI command run in a
    // directory without `.codescout/` aborted and left no line: 3 of 11 cores of 2026-12-19/20 had none.
    #[test]
    fn a_crash_record_is_written_even_when_the_codescout_directory_does_not_exist() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join(".codescout");
        assert!(!dir.exists());

        write_crash_record(&dir, "epoch=1  PANIC  thread=main\n");

        assert_eq!(
            std::fs::read_to_string(dir.join("crash.log")).unwrap(),
            "epoch=1  PANIC  thread=main\n"
        );
    }

    #[test]
    fn sync_append_silently_ignores_bad_path() {
        // Should not panic on a non-existent directory
        sync_append(Path::new("/nonexistent/dir/crash.log"), "test\n");
    }

    /// A tokio timer panic after the runtime began to shut down aborts the process (`panic =
    /// "abort"`). The record must say which thread panicked, whether `main` had started the
    /// shutdown by then, the panic message and where the stack was, so one `crash.log` line
    /// separates "died at exit" from "died mid-session" and names the function that polled.
    #[test]
    fn a_crash_record_names_the_thread_the_shutdown_state_the_message_and_the_stack() {
        let record = crash_record(
            1797788680,
            "tokio-rt-worker",
            true,
            &"panicked at entry.rs:602:9:\nA Tokio 1.x context was found, but it is being shutdown.",
            &"stack backtrace:\n   0: tokio::time::sleep::poll",
        );
        // The prefix older `crash.log` lines carry, so a grep for it still finds every line.
        assert!(record.starts_with("epoch=1797788680  PANIC  "), "{record}");
        assert!(record.contains("thread=tokio-rt-worker"), "{record}");
        assert!(record.contains("shutdown_started=true"), "{record}");
        assert!(record.contains("it is being shutdown."), "{record}");
        assert!(record.contains("0: tokio::time::sleep::poll"), "{record}");
        assert!(record.ends_with('\n'), "{record:?}");

        let mid_session = crash_record(1, "main", false, &"boom", &"bt");
        assert!(
            mid_session.contains("shutdown_started=false"),
            "{mid_session}"
        );
        assert!(mid_session.contains("thread=main"), "{mid_session}");
    }

    /// `main` flips the flag just before `shutdown_timeout`; a panic after that point reads it.
    #[test]
    fn the_shutdown_flag_is_false_until_main_marks_it() {
        // One test owns the process-wide flag: no other test reads or sets it.
        assert!(!shutdown_started());
        mark_shutdown_started();
        assert!(shutdown_started());
    }

    #[test]
    fn size_rotating_file_rotates_on_cap_exceeded() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("debug.log");

        // 64-byte cap — small enough to trigger rotation quickly.
        let mut f = SizeRotatingFile::open(path.clone(), 64).unwrap();

        // First write fits: 32 bytes of 'a'.
        f.write_all(&[b'a'; 32]).unwrap();
        f.flush().unwrap();
        assert!(!path.with_extension("log.1").exists());

        // Second write: another 32 bytes. current_bytes (32) + 32 = 64, NOT > 64.
        f.write_all(&[b'b'; 32]).unwrap();
        f.flush().unwrap();
        assert!(!path.with_extension("log.1").exists());

        // Third write: 1 byte. 64 + 1 > 64 → triggers rotation.
        f.write_all(b"c").unwrap();
        f.flush().unwrap();

        // debug.log.1 now holds the pre-rotation content (64 bytes: a's and b's).
        let rotated = std::fs::read(path.with_extension("log.1")).unwrap();
        assert_eq!(rotated.len(), 64);
        assert!(rotated.iter().all(|&b| b == b'a' || b == b'b'));

        // debug.log holds the new content (single 'c').
        let current = std::fs::read(&path).unwrap();
        assert_eq!(current, b"c");
    }

    #[test]
    fn size_rotating_file_caps_total_growth_at_keep_plus_one() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("debug.log");

        let mut f = SizeRotatingFile::open(path.clone(), 16).unwrap();

        // Write 20 × 16-byte chunks — forces many rotations.
        for _ in 0..20 {
            f.write_all(&[b'x'; 16]).unwrap();
            f.write_all(&[b'y'; 1]).unwrap(); // triggers rotate
            f.flush().unwrap();
        }

        // Only debug.log, .1, .2, .3 should exist. Nothing beyond KEEP.
        assert!(path.exists());
        assert!(path.with_extension("log.1").exists());
        assert!(path.with_extension("log.2").exists());
        assert!(path.with_extension("log.3").exists());
        assert!(
            !path.with_extension("log.4").exists(),
            "rotation must not leave files beyond KEEP"
        );
    }

    #[test]
    fn size_rotating_file_single_write_under_cap_does_not_rotate() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("debug.log");

        let mut f = SizeRotatingFile::open(path.clone(), 1024).unwrap();
        f.write_all(b"small").unwrap();
        f.flush().unwrap();

        assert!(!path.with_extension("log.1").exists());
        assert_eq!(std::fs::read(&path).unwrap(), b"small");
    }

    #[test]
    fn numbered_appends_suffix() {
        assert_eq!(
            numbered(Path::new("/tmp/debug.log"), 1),
            PathBuf::from("/tmp/debug.log.1")
        );
        assert_eq!(
            numbered(Path::new("diagnostic-abcd.log"), 3),
            PathBuf::from("diagnostic-abcd.log.3")
        );
    }
    /// `--debug` and `--diagnostic` belong to `start` alone. A script's arguments and a JSON
    /// argument are free-form, so no other subcommand's arguments may turn logging on.
    #[test]
    fn only_the_start_subcommand_turns_debug_logging_on() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(debug_requested(&args(&["codescout", "start", "--debug"])));
        assert!(debug_requested(&args(&[
            "codescout",
            "start",
            "--diagnostic"
        ])));
        assert!(debug_requested(&args(&[
            "codescout",
            "start",
            "--project",
            "/p",
            "--debug"
        ])));
        assert!(!debug_requested(&args(&["codescout", "start"])));
        assert!(!debug_requested(&args(&[
            "codescout",
            "start",
            "--project",
            "/p"
        ])));
        // Another subcommand with the word as a plain argument.
        assert!(!debug_requested(&args(&[
            "codescout",
            "py",
            "s.py",
            "--debug"
        ])));
        assert!(!debug_requested(&args(&[
            "codescout",
            "py",
            "s.py",
            "--diagnostic"
        ])));
        assert!(!debug_requested(&args(&[
            "codescout",
            "py",
            "--project",
            "p",
            "-",
            "--debug"
        ])));
        assert!(!debug_requested(&args(&[
            "codescout",
            "call",
            "doc",
            "--debug"
        ])));
        // No subcommand (clap refuses it: the server does not start) and no arguments at all.
        assert!(!debug_requested(&args(&["codescout", "--debug"])));
        assert!(!debug_requested(&args(&["codescout"])));
        assert!(!debug_requested(&[]));
        // `start` as a later word is not the subcommand.
        assert!(!debug_requested(&args(&[
            "codescout",
            "py",
            "start",
            "--debug"
        ])));
        // Leading root `--client` before `start --debug` still enables debug logging, while
        // `--client` before `py` still ignores script `--debug`.
        assert!(debug_requested(&args(&[
            "codescout",
            "--client",
            "mcp-launcher",
            "start",
            "--debug"
        ])));
        assert!(debug_requested(&args(&[
            "codescout",
            "--client=mcp-launcher",
            "start",
            "--diagnostic"
        ])));
        assert!(!debug_requested(&args(&[
            "codescout",
            "--client",
            "py-launcher",
            "py",
            "script.py",
            "--debug"
        ])));
    }

    /// A server started with `--project /x` from some other directory must log under the project,
    /// not under wherever it happened to be started: `init` used `current_dir()` unconditionally,
    /// so tool output (a refused pin's message included) landed in a directory that is not the
    /// project. A `--project` that names nothing must not make the log directory appear there.
    /// `docs/issues/archive/2026-10-19-debug-writes-its-log-under-the-servers-cwd-not-the-project.md`
    #[test]
    fn the_log_dir_follows_an_existing_project_argument_and_falls_back_to_the_cwd() {
        let cwd = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let p = project.path().to_str().unwrap();

        // The long spellings clap accepts.
        assert_eq!(
            log_dir_for(
                &args(&["codescout", "start", "--debug", "--project", p]),
                cwd.path()
            ),
            project.path().join(".codescout")
        );
        assert_eq!(
            log_dir_for(
                &args(&["codescout", "start", &format!("--project={p}")]),
                cwd.path()
            ),
            project.path().join(".codescout")
        );
        // The short ones: separate, joined with `=`, and attached.
        for short in [
            vec!["codescout", "start", "-p", p, "--locked-project"],
            vec!["codescout", "start", &format!("-p={p}")],
            vec!["codescout", "start", &format!("-p{p}")],
        ] {
            assert_eq!(
                log_dir_for(&args(&short), cwd.path()),
                project.path().join(".codescout"),
                "{short:?}"
            );
        }
        // A relative path is relative to the cwd, as clap would resolve it.
        std::fs::create_dir(cwd.path().join("sub")).unwrap();
        assert_eq!(
            log_dir_for(
                &args(&["codescout", "start", "--project", "sub"]),
                cwd.path()
            ),
            cwd.path().join("sub").join(".codescout")
        );
        // No argument, a dangling flag, and a path that is not a directory all mean "the cwd".
        let fallback = cwd.path().join(".codescout");
        assert_eq!(
            log_dir_for(&args(&["codescout", "start", "--debug"]), cwd.path()),
            fallback
        );
        assert_eq!(
            log_dir_for(&args(&["codescout", "start", "--project"]), cwd.path()),
            fallback
        );
        assert_eq!(
            log_dir_for(&args(&["codescout", "start", "-p"]), cwd.path()),
            fallback
        );
        assert_eq!(
            log_dir_for(
                &args(&["codescout", "start", "--project", "/no/such/dir"]),
                cwd.path()
            ),
            fallback,
            "a typo must not create a .codescout directory where nothing exists"
        );
        let file = cwd.path().join("a-file");
        std::fs::write(&file, "x").unwrap();
        assert_eq!(
            log_dir_for(
                &args(&["codescout", "start", "--project", file.to_str().unwrap()]),
                cwd.path()
            ),
            fallback
        );
    }
}
