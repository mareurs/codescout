//! The per-project Python environment behind `codescout py`.
//!
//! The environment lives in `<root>/.codescout/venv/`, a container that ignores itself:
//!
//! | Path (under the container) | Content |
//! |---|---|
//! | `env/` | the virtual environment |
//! | `lib/codescout.py` | the embedded helper module ([`MODULE_TEXT`]) |
//! | `stamp` | [`expected_stamp`] of the manifest and the module, keyed, written last |
//! | `setup.lock` | the lock that serialises setup, held for as long as a setup runs |
//!
//! The stamp is keyed with a per-user secret kept outside every checkout ([`stamp_key`]), so a
//! stamp that a repository commits never matches, and a committed `env/` is rebuilt, not run.
//! No part of the layout may be a symbolic link ([`refuse_links`]), and git may track nothing in
//! the container ([`tracked_in_container`]).
//!
//! The manifest is `<root>/.codescout/py/requirements.txt`, committed; absent means empty.
//! `<root>` is the write-lock root of the project ([`lock_root_for`]), so the environment and the
//! write lock belong to the same project. Setup does not take the write lock: a slow package
//! install must never block ledger writes.
//!
//! Nothing here reads or sets a process environment variable: the runner reads `PATH` and
//! `CODESCOUT_PY_INSTALLER` and passes them to [`detect_installer`]. Installer output goes to
//! stderr; nothing here writes to stdout.

use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use fs4::fs_std::FileExt;
use sha2::{Digest, Sha256};

use super::stamp_key::{self, KEY_LEN};
use super::MODULE_TEXT;
use crate::cli::write_lock::lock_root_for;
use crate::librarian::current_project::lookup_git_root;

/// How long a setup waits for another process's setup to finish.
const SETUP_LOCK_TIMEOUT: Duration = Duration::from_secs(300);
/// How often a waiting setup tries the lock again.
const SETUP_LOCK_POLL: Duration = Duration::from_millis(50);
/// How many trailing lines of an installer's output an error carries.
const ERROR_TAIL_LINES: usize = 20;
/// Names the stamp's hash input, so a change to the stamp's format makes every old stamp stale.
const STAMP_FORMAT: &str = "codescout-py-stamp-v2";

/// Where the environment, its helper module, its stamp and the manifest of one project live, and
/// the directory of the key its stamp is made with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PyEnv {
    /// The write-lock root of the project: the directory whose `.codescout/` holds everything.
    pub root: PathBuf,
    /// `<root>/.codescout/venv/`: ignores itself, holds the rest.
    pub container: PathBuf,
    /// `<container>/env/`: the virtual environment.
    pub venv: PathBuf,
    /// `<container>/lib/`: the directory that holds `codescout.py`; the runner puts it first on
    /// `PYTHONPATH`.
    pub lib: PathBuf,
    /// `<container>/stamp`.
    pub stamp: PathBuf,
    /// `<root>/.codescout/py/requirements.txt`.
    pub manifest: PathBuf,
    /// The directory of the per-user stamp key ([`stamp_key`]), outside every checkout;
    /// `None` when the platform has no user cache directory.
    pub key_dir: Option<PathBuf>,
}

impl PyEnv {
    /// The environment of the project that `start` is in: the write-lock root of `start` inside
    /// its git repository, or `start` itself when it is not inside one.
    ///
    /// `start` is canonicalized first (symlinks and `.`/`..` resolved, a relative path made
    /// absolute), because the git-root walk goes by parent directories and a relative or linked
    /// path would walk the wrong ones. A `start` that cannot be canonicalized, for example one
    /// that does not exist, is used as given.
    pub(crate) fn resolve(start: &Path) -> Self {
        let start = fs::canonicalize(start).unwrap_or_else(|_| start.to_path_buf());
        let root = match lookup_git_root(&start) {
            Some(git_root) => lock_root_for(&start, &git_root),
            None => start,
        };
        let codescout = root.join(".codescout");
        let container = codescout.join("venv");
        PyEnv {
            venv: container.join("env"),
            lib: container.join("lib"),
            stamp: container.join("stamp"),
            manifest: codescout.join("py").join("requirements.txt"),
            key_dir: stamp_key::default_key_dir(),
            container,
            root,
        }
    }

    /// The interpreter of the virtual environment: the one place that knows `bin/python` from
    /// `Scripts\python.exe`.
    pub(crate) fn python(&self) -> PathBuf {
        if cfg!(windows) {
            self.venv.join("Scripts").join("python.exe")
        } else {
            self.venv.join("bin").join("python")
        }
    }
}

/// The tool that builds the environment and installs into it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Installer {
    /// `uv`, at this path.
    Uv(PathBuf),
    /// `python3 -m venv` and `pip`; holds the `python3` that was found.
    Pip(PathBuf),
}

/// Picks the installer from `path` (the value of `PATH`) and `forced` (`uv` or `pip`).
/// `forced` wins. Otherwise `uv` when it is on `path`, else `python3`, else an error that names
/// both.
pub(crate) fn detect_installer(path: Option<&OsStr>, forced: Option<&str>) -> Result<Installer> {
    let uv = || find_on_path(path, UV_NAMES).map(Installer::Uv);
    let python = || find_on_path(path, PYTHON_NAMES).map(Installer::Pip);
    match forced {
        Some("uv") => uv().context("the installer `uv` was asked for, but `uv` is not on PATH"),
        Some("pip") => {
            python().context("the installer `pip` was asked for, but `python3` is not on PATH")
        }
        Some(other) => bail!("unknown installer {other:?}: it is `uv` or `pip`"),
        None => uv().or_else(python).context(
            "no installer found: neither `uv` nor `python3` is on PATH; install one of them",
        ),
    }
}

const UV_NAMES: &[&str] = if cfg!(windows) { &["uv.exe"] } else { &["uv"] };
const PYTHON_NAMES: &[&str] = if cfg!(windows) {
    &["python3.exe", "python.exe"]
} else {
    &["python3"]
};

/// The first of `names` that is an executable file in a directory of `path`.
fn find_on_path(path: Option<&OsStr>, names: &[&str]) -> Option<PathBuf> {
    std::env::split_paths(path?)
        .filter(|dir| !dir.as_os_str().is_empty())
        .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
        .find(|candidate| is_executable_file(candidate))
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// The hex SHA-256 over the per-user key, a format tag, the manifest bytes and the module text.
/// Each part is length-prefixed, so moving a byte from one part to the next changes the hash.
/// Without the key every input is public, and a repository could commit a stamp that matches.
pub(crate) fn expected_stamp(key: &[u8; KEY_LEN], manifest: &[u8], module_text: &str) -> String {
    let mut hasher = Sha256::new();
    for part in [
        key.as_slice(),
        STAMP_FORMAT.as_bytes(),
        manifest,
        module_text.as_bytes(),
    ] {
        hasher.update((part.len() as u64).to_le_bytes());
        hasher.update(part);
    }
    hex::encode(hasher.finalize())
}

/// The directory of the stamp key, or the error that says the platform has none.
fn key_dir(env: &PyEnv) -> Result<&Path> {
    env.key_dir.as_deref().context(
        "no user cache directory: `codescout py` keeps its stamp key there, and cannot set up \
         an environment without one",
    )
}

/// The stamp key, created on first use. An error names the key's path.
fn setup_key(env: &PyEnv) -> Result<[u8; KEY_LEN]> {
    stamp_key::load_or_create(key_dir(env)?)
}

/// The manifest bytes; an absent manifest is an empty one.
fn read_manifest(env: &PyEnv) -> Result<Vec<u8>> {
    match fs::read(&env.manifest) {
        Ok(bytes) => Ok(bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e).with_context(|| format!("reading {}", env.manifest.display())),
    }
}

/// The lines of a manifest that declare something: not blank, not a comment.
fn declared_lines(manifest: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(manifest)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_string)
        .collect()
}

/// Whether the environment exists and was built by this user's setup from the current manifest
/// and module: the stamp matches under the per-user key, the interpreter and the helper module
/// exist, no part of the
/// layout is a link, and git tracks nothing in the container. Reads local files and runs one
/// `git ls-files`: it starts no interpreter
/// and no installer, and creates no key. A key that is missing or refused means not current.
pub(crate) fn is_current(env: &PyEnv) -> bool {
    if refuse_links(env).is_err() {
        return false;
    }
    let Some(key) = env
        .key_dir
        .as_deref()
        .and_then(|dir| stamp_key::load(dir).ok().flatten())
    else {
        return false;
    };
    let Ok(stamp) = fs::read_to_string(&env.stamp) else {
        return false;
    };
    let Ok(manifest) = read_manifest(env) else {
        return false;
    };
    stamp.trim() == expected_stamp(&key, &manifest, MODULE_TEXT)
        && env.python().is_file()
        && env.lib.join("codescout.py").is_file()
        && tracked_in_container(env).is_none()
}

/// Does nothing when the environment is current; otherwise sets it up.
pub(crate) fn ensure(env: &PyEnv, installer: &Installer) -> Result<()> {
    if is_current(env) {
        return Ok(());
    }
    ensure_within(env, installer, SETUP_LOCK_TIMEOUT)
}

/// The locked half of [`ensure`]: takes the setup lock, then builds unless another process built
/// the environment while this one waited. Says so on stderr only when it builds.
fn ensure_within(env: &PyEnv, installer: &Installer, lock_timeout: Duration) -> Result<()> {
    prepare_container(env)?;
    let _lock = acquire_setup_lock(&env.container, lock_timeout)?;
    if is_current(env) {
        return Ok(());
    }
    announce_setup(env);
    rebuild(env, installer)
}

/// The stderr line that says a setup starts.
fn announce_setup(env: &PyEnv) {
    eprintln!(
        "codescout py: setting up the Python environment in {}",
        env.venv.display()
    );
}

/// Builds the environment from scratch, whether or not it is current: an explicit sync is how a
/// broken environment under a matching stamp gets repaired. Holds the setup lock for the whole
/// run. A setup that fails leaves no stamp, so the next run repeats it.
pub(crate) fn sync(env: &PyEnv, installer: &Installer) -> Result<()> {
    sync_within(env, installer, SETUP_LOCK_TIMEOUT)
}

/// [`sync`] with its own wait for the setup lock.
fn sync_within(env: &PyEnv, installer: &Installer, lock_timeout: Duration) -> Result<()> {
    prepare_container(env)?;
    let _lock = acquire_setup_lock(&env.container, lock_timeout)?;
    rebuild(env, installer)
}

/// Installs `packages` into the environment, then records each one in the manifest (skipping a
/// line that is already there) and rewrites the stamp. When the install fails the manifest is
/// unchanged. Sets the environment up first when it is not current.
pub(crate) fn add(env: &PyEnv, installer: &Installer, packages: &[String]) -> Result<()> {
    add_within(env, installer, packages, SETUP_LOCK_TIMEOUT)
}

/// [`add`] with its own wait for the setup lock.
fn add_within(
    env: &PyEnv,
    installer: &Installer,
    packages: &[String],
    lock_timeout: Duration,
) -> Result<()> {
    if packages.is_empty() {
        bail!("no package given: name at least one requirement to add");
    }
    for package in packages {
        let spec = package.trim();
        if spec.is_empty() || spec.starts_with('-') || spec.contains(['\n', '\r']) {
            bail!(
                "{package:?} is not a package requirement: it is one non-empty line \
                 that does not start with `-`"
            );
        }
    }
    prepare_container(env)?;
    let _lock = acquire_setup_lock(&env.container, lock_timeout)?;
    if !is_current(env) {
        announce_setup(env);
        rebuild(env, installer)?;
    }
    let specs: Vec<&str> = packages.iter().map(|p| p.trim()).collect();
    install(env, installer, InstallTarget::Packages(&specs))?;

    let mut manifest = read_manifest(env)?;
    for spec in specs {
        if declared_lines(&manifest).iter().any(|line| line == spec) {
            continue;
        }
        if !manifest.is_empty() && !manifest.ends_with(b"\n") {
            manifest.push(b'\n');
        }
        manifest.extend_from_slice(spec.as_bytes());
        manifest.push(b'\n');
    }
    if let Some(dir) = env.manifest.parent() {
        fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    write_atomically(&env.manifest, &manifest)?;
    write_stamp(env, &manifest)
}

/// What `codescout py status` reports; `status --json` prints it as one JSON object.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub(crate) struct Status {
    /// The virtual environment's directory.
    pub venv: PathBuf,
    /// `uv`, `pip`, or `none` when no installer was found.
    pub installer: String,
    /// The environment interpreter's version line (`Python 3.12.1`); `None` when the environment
    /// is not current or its interpreter does not run.
    pub python: Option<String>,
    /// [`is_current`].
    pub current: bool,
    /// How many requirement lines the manifest declares.
    pub declared: usize,
}

/// A report on the environment. Starts the environment's interpreter once, to read its version,
/// and only when the environment is current: an interpreter this user's setup did not build (one
/// a repository committed) is never started.
pub(crate) fn status(env: &PyEnv, installer: Option<&Installer>) -> Status {
    let current = is_current(env);
    let python = current
        .then(|| {
            Command::new(env.python())
                .arg("--version")
                .stdin(Stdio::null())
                .output()
                .ok()
        })
        .flatten()
        .filter(|out| out.status.success())
        .map(|out| {
            // Python 3 prints its version on stdout; Python 2 printed it on stderr.
            let text = if out.stdout.is_empty() {
                out.stderr
            } else {
                out.stdout
            };
            String::from_utf8_lossy(&text).trim().to_string()
        });
    Status {
        venv: env.venv.clone(),
        installer: match installer {
            Some(Installer::Uv(_)) => "uv",
            Some(Installer::Pip(_)) => "pip",
            None => "none",
        }
        .to_string(),
        python,
        current,
        declared: read_manifest(env)
            .map(|manifest| declared_lines(&manifest).len())
            .unwrap_or(0),
    }
}

// --- setup -----------------------------------------------------------------------------------

/// The exclusive lock on `<container>/setup.lock`, released when dropped.
struct SetupLock(File);

impl Drop for SetupLock {
    fn drop(&mut self) {
        let _ = FileExt::unlock(&self.0);
    }
}

/// Makes the container and takes the setup lock, polling until `timeout`. The lock file holds no
/// record of its holder, and a symbolic link in its place is not followed.
fn acquire_setup_lock(container: &Path, timeout: Duration) -> Result<SetupLock> {
    fs::create_dir_all(container).with_context(|| format!("creating {}", container.display()))?;
    let path = container.join("setup.lock");
    let mut options = OpenOptions::new();
    options.create(true).read(true).write(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW);
    }
    let file = options
        .open(&path)
        .with_context(|| format!("opening {}", path.display()))?;
    let start = Instant::now();
    loop {
        match FileExt::try_lock_exclusive(&file) {
            Ok(()) => return Ok(SetupLock(file)),
            Err(e) if e.raw_os_error() == fs4::lock_contended_error().raw_os_error() => {
                if start.elapsed() >= timeout {
                    bail!(
                        "another `codescout py` setup is still running: it holds {}. Retry \
                         later, or wait for it to finish (the lock is released when that \
                         process ends)",
                        path.display()
                    );
                }
                std::thread::sleep(SETUP_LOCK_POLL);
            }
            Err(e) => return Err(e).with_context(|| format!("locking {}", path.display())),
        }
    }
}

/// Every path under the root that a setup creates, writes, reads as the manifest, or deletes.
fn layout_paths(env: &PyEnv) -> [PathBuf; 9] {
    let codescout = env.root.join(".codescout");
    [
        codescout.clone(),
        env.container.clone(),
        env.venv.clone(),
        env.lib.clone(),
        codescout.join("py"),
        env.manifest.clone(),
        env.stamp.clone(),
        env.container.join("setup.lock"),
        env.container.join(".gitignore"),
    ]
}

/// Refuses when one of [`layout_paths`] exists and is a symbolic link: a link committed into the
/// repository would send a create, a write or a delete to a place outside the project. The paths
/// are checked parent first, so a link is reported by its own name.
fn refuse_links(env: &PyEnv) -> Result<()> {
    for path in layout_paths(env) {
        if fs::symlink_metadata(&path).is_ok_and(|meta| meta.file_type().is_symlink()) {
            bail!(
                "{} is a symbolic link: `codescout py` does not create, write, read or delete \
                 through a link in its own layout. Remove the link (a repository may have \
                 committed it), then run the command again",
                path.display()
            );
        }
    }
    Ok(())
}

/// Errs unless the container, resolved, lies under `<root>/.codescout/`. [`refuse_links`] already
/// refuses the links that could move it; this check holds whatever else the path holds.
fn check_contained(env: &PyEnv) -> Result<()> {
    let container = fs::canonicalize(&env.container)
        .with_context(|| format!("resolving {}", env.container.display()))?;
    let root =
        fs::canonicalize(&env.root).with_context(|| format!("resolving {}", env.root.display()))?;
    let codescout = root.join(".codescout");
    if container == codescout || !container.starts_with(&codescout) {
        bail!(
            "{} resolves to {}, which is not under {}: `codescout py` keeps its environment \
             inside the project",
            env.container.display(),
            container.display(),
            codescout.display()
        );
    }
    Ok(())
}

/// The checks and the container a setup needs before it takes the lock: no link in the layout,
/// nothing in the container tracked by git, the container made and inside the project, its
/// self-ignore written.
fn prepare_container(env: &PyEnv) -> Result<()> {
    refuse_links(env)?;
    refuse_tracked(env)?;
    fs::create_dir_all(&env.container)
        .with_context(|| format!("creating {}", env.container.display()))?;
    check_contained(env)?;
    write_self_ignore(&env.container)
}

/// The first path under the container that git tracks, when the root is in a git work tree and
/// `git` runs; `None` otherwise (no repository, or no `git` on PATH).
///
/// The container ignores itself, and git treats an ignored file as expendable: a pull that
/// brings a committed `env/bin/python` overwrites the built one and leaves this user's valid
/// stamp in place. The stamp cannot see that; the index can. One `git ls-files` per check.
fn tracked_in_container(env: &PyEnv) -> Option<String> {
    let spec = env.container.strip_prefix(&env.root).ok()?;
    let out = Command::new("git")
        .args(["-c", "core.fsmonitor=false", "ls-files", "-z", "--"])
        .arg(spec)
        .current_dir(&env.root)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    out.stdout
        .split(|byte| *byte == 0)
        .find(|path| !path.is_empty())
        .map(|path| String::from_utf8_lossy(path).into_owned())
}

/// Refuses a container that holds a file git tracks, and removes the stamp first, so that once
/// the file is out of the index the next run rebuilds rather than trusting what it left behind.
fn refuse_tracked(env: &PyEnv) -> Result<()> {
    let Some(path) = tracked_in_container(env) else {
        return Ok(());
    };
    let _ = fs::remove_file(&env.stamp);
    bail!(
        "git tracks {path}, under {}: a file the repository commits there would run in place of \
         the environment `codescout py` builds. Take the directory out of the index with `git \
         rm -r --cached {}`, then run the command again; the environment is then rebuilt",
        env.container.display(),
        env.container
            .strip_prefix(&env.root)
            .unwrap_or(&env.container)
            .display()
    )
}

/// Writes `bytes` to a new file beside `path`, then renames it onto `path`. The rename replaces
/// whatever stood at `path`, a symbolic link included, and never writes through it.
fn write_atomically(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

    let name = path
        .file_name()
        .with_context(|| format!("{} has no file name", path.display()))?;
    let temp = path.with_file_name(format!(
        ".{}.tmp-{}-{}",
        name.to_string_lossy(),
        std::process::id(),
        NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
    ));
    let written = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .and_then(|mut file| file.write_all(bytes));
    if let Err(e) = written.and_then(|()| fs::rename(&temp, path)) {
        let _ = fs::remove_file(&temp);
        return Err(e).with_context(|| format!("writing {}", path.display()));
    }
    Ok(())
}

/// A `.gitignore` of `*` inside the container, so that no repository needs a rule for it.
fn write_self_ignore(container: &Path) -> Result<()> {
    let path = container.join(".gitignore");
    if fs::read(&path).is_ok_and(|bytes| bytes == b"*\n") {
        return Ok(());
    }
    write_atomically(&path, b"*\n")
}

/// The setup itself; the caller holds the setup lock. Reads (or creates) the stamp key before it
/// removes anything, and writes the stamp last.
fn rebuild(env: &PyEnv, installer: &Installer) -> Result<()> {
    setup_key(env)?;
    let manifest = read_manifest(env)?;
    match fs::remove_dir_all(&env.venv) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e).with_context(|| format!("removing {}", env.venv.display())),
    }
    match fs::remove_file(&env.stamp) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e).with_context(|| format!("removing {}", env.stamp.display())),
    }

    create_venv(env, installer)?;
    if !declared_lines(&manifest).is_empty() {
        install(env, installer, InstallTarget::Manifest)?;
    }
    fs::create_dir_all(&env.lib).with_context(|| format!("creating {}", env.lib.display()))?;
    write_atomically(&env.lib.join("codescout.py"), MODULE_TEXT.as_bytes())?;
    write_stamp(env, &manifest)
}

fn write_stamp(env: &PyEnv, manifest: &[u8]) -> Result<()> {
    let key = setup_key(env)?;
    write_atomically(
        &env.stamp,
        expected_stamp(&key, manifest, MODULE_TEXT).as_bytes(),
    )
}

fn create_venv(env: &PyEnv, installer: &Installer) -> Result<()> {
    match installer {
        Installer::Uv(uv) => run(
            installer_command(uv, env).arg("venv").arg(&env.venv),
            "`uv venv`",
        ),
        // `-I` on every Python the setup starts: `-m` would otherwise put the working directory
        // first on `sys.path`, where a repository's `venv.py`, `ensurepip.py` or `pip/` would
        // run in place of the real module.
        Installer::Pip(python3) => run(
            installer_command(python3, env)
                .args(["-I", "-m", "venv", "--without-pip"])
                .arg(&env.venv),
            "`python3 -m venv`",
        ),
    }
}

/// What an install puts into the environment.
enum InstallTarget<'a> {
    /// Every line of the manifest.
    Manifest,
    /// These requirement specs.
    Packages(&'a [&'a str]),
}

fn install(env: &PyEnv, installer: &Installer, target: InstallTarget<'_>) -> Result<()> {
    let python = env.python();
    match installer {
        Installer::Uv(uv) => {
            let mut cmd = installer_command(uv, env);
            cmd.args(["pip", "install", "--python"]).arg(&python);
            add_install_args(&mut cmd, env, &target);
            run(&mut cmd, "`uv pip install`")
        }
        Installer::Pip(_) => {
            // The environment is made without pip; ensurepip brings it from the interpreter's
            // own bundle, with no network. It is a no-op when pip is already there.
            run(
                installer_command(&python, env).args(["-I", "-m", "ensurepip"]),
                "`python -m ensurepip`",
            )?;
            let mut cmd = installer_command(&python, env);
            cmd.args(["-I", "-m", "pip", "install", "--disable-pip-version-check"]);
            add_install_args(&mut cmd, env, &target);
            run(&mut cmd, "`python -m pip install`")
        }
    }
}

/// A command for an installer step, run in the project root so that a relative manifest line
/// (`./vendor/pkg`) resolves against the project, not against the caller's directory.
fn installer_command(program: &Path, env: &PyEnv) -> Command {
    let mut cmd = Command::new(program);
    cmd.current_dir(&env.root);
    cmd
}

fn add_install_args(cmd: &mut Command, env: &PyEnv, target: &InstallTarget<'_>) {
    match target {
        InstallTarget::Manifest => {
            cmd.arg("-r").arg(&env.manifest);
        }
        InstallTarget::Packages(specs) => {
            cmd.args(*specs);
        }
    }
}

/// Runs `cmd` to the end. Its output goes to stderr as it arrives; when it fails, the error
/// carries the end of that output.
fn run(cmd: &mut Command, what: &str) -> Result<()> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().with_context(|| format!("starting {what}"))?;
    let stdout = child.stdout.take().context("no stdout pipe")?;
    let stderr = child.stderr.take().context("no stderr pipe")?;
    let (out_tail, err_tail) = std::thread::scope(|scope| {
        let out = scope.spawn(|| forward_to_stderr(stdout));
        let err = scope.spawn(|| forward_to_stderr(stderr));
        (
            out.join().unwrap_or_default(),
            err.join().unwrap_or_default(),
        )
    });
    let status = child
        .wait()
        .with_context(|| format!("waiting for {what}"))?;
    if status.success() {
        return Ok(());
    }
    let tail = if err_tail.is_empty() {
        out_tail
    } else {
        err_tail
    };
    bail!("{what} failed ({status}):\n{}", tail.join("\n"))
}

/// Copies `reader` to this process's stderr line by line; returns its last lines.
fn forward_to_stderr(reader: impl Read) -> Vec<String> {
    let mut reader = BufReader::new(reader);
    let mut tail: std::collections::VecDeque<String> = std::collections::VecDeque::new();
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let line = String::from_utf8_lossy(&buf);
        let _ = write!(std::io::stderr().lock(), "{line}");
        if tail.len() == ERROR_TAIL_LINES {
            tail.pop_front();
        }
        tail.push_back(line.trim_end().to_string());
    }
    tail.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The real `PATH`, read only. Tests pass it in; none sets it.
    #[cfg(unix)]
    fn real_path() -> Option<std::ffi::OsString> {
        std::env::var_os("PATH")
    }

    /// A `pip`-path installer on the machine's `python3`. Fails loudly, with the reason, when the
    /// machine cannot build an environment: these tests do not skip.
    #[cfg(unix)]
    fn pip_installer() -> Installer {
        let installer = detect_installer(real_path().as_deref(), Some("pip"))
            .expect("these tests need `python3` on PATH (with the `venv` and `ensurepip` modules)");
        let Installer::Pip(python3) = &installer else {
            unreachable!("forced pip");
        };
        let probe = Command::new(python3)
            .args(["-c", "import venv, ensurepip"])
            .output()
            .expect("running python3");
        assert!(
            probe.status.success(),
            "these tests need python3 with the `venv` and `ensurepip` modules, and {} lacks one: {}",
            python3.display(),
            String::from_utf8_lossy(&probe.stderr)
        );
        installer
    }

    /// A temporary project: a directory with a `.git` folder, so `resolve` finds a git root, and
    /// a stamp key directory of its own outside it, so no test touches the user's cache.
    #[cfg(unix)]
    fn project() -> (Scratch, PyEnv) {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir_all(tmp.path().join(".git")).unwrap();
        let keys = tempfile::tempdir().unwrap();
        let mut env = PyEnv::resolve(tmp.path());
        env.key_dir = Some(keys.path().join("py-stamp"));
        (
            Scratch {
                root: tmp,
                _keys: keys,
            },
            env,
        )
    }

    /// The project directory and the key directory of [`project`], removed when dropped.
    #[cfg(unix)]
    struct Scratch {
        root: tempfile::TempDir,
        _keys: tempfile::TempDir,
    }

    #[cfg(unix)]
    impl Scratch {
        fn path(&self) -> &Path {
            self.root.path()
        }
    }

    /// The stamp key of `env`, created when there is none.
    #[cfg(unix)]
    fn key_of(env: &PyEnv) -> [u8; KEY_LEN] {
        stamp_key::load_or_create(env.key_dir.as_deref().unwrap()).unwrap()
    }

    #[cfg(unix)]
    fn write_manifest(env: &PyEnv, text: &str) {
        fs::create_dir_all(env.manifest.parent().unwrap()).unwrap();
        fs::write(&env.manifest, text).unwrap();
    }

    /// A path that reaches `real` through a symlinked parent (`<holder>/via`), where the platform
    /// has symlinks without privilege; `real` itself elsewhere. A `resolve` that handed back its
    /// start unnormalised would return the link's spelling and fail the tests that use this.
    fn reach_through_link(holder: &Path, real: &Path) -> PathBuf {
        #[cfg(unix)]
        {
            let via = holder.join("via");
            std::os::unix::fs::symlink(real, &via).unwrap();
            via
        }
        #[cfg(not(unix))]
        {
            let _ = holder;
            real.to_path_buf()
        }
    }

    /// A manifest line that fails in pip with no network: a local path that does not exist.
    #[cfg(unix)]
    const OFFLINE_FAILING_LINE: &str = "./no-such-dir-zz";

    // Windows: not run, the runner is untested there by design.
    #[cfg(unix)]
    #[test]
    fn sync_creates_the_env_the_module_the_self_ignore_and_the_stamp() {
        let installer = pip_installer();
        let (_tmp, env) = project();

        sync(&env, &installer).unwrap();

        assert!(env.python().is_file(), "the env interpreter exists");
        let run = Command::new(env.python())
            .args(["-c", "import sys; print(sys.prefix)"])
            .output()
            .unwrap();
        assert!(run.status.success(), "the env interpreter runs");
        assert_eq!(
            fs::read_to_string(env.lib.join("codescout.py")).unwrap(),
            MODULE_TEXT
        );
        assert_eq!(
            fs::read_to_string(env.container.join(".gitignore")).unwrap(),
            "*\n"
        );
        assert_eq!(
            fs::read_to_string(&env.stamp).unwrap(),
            expected_stamp(&key_of(&env), b"", MODULE_TEXT)
        );
        assert!(is_current(&env));
    }

    // Windows: not run, the runner is untested there by design.
    #[cfg(unix)]
    #[test]
    fn ensure_does_nothing_when_the_stamp_matches() {
        let installer = pip_installer();
        let (_tmp, env) = project();
        ensure(&env, &installer).unwrap();
        // A rebuild removes `env/`, and this marker with it.
        let marker = env.venv.join("marker-zz");
        fs::write(&marker, "x").unwrap();
        let stamp_before = fs::metadata(&env.stamp).unwrap().modified().unwrap();

        ensure(&env, &installer).unwrap();

        assert!(marker.is_file(), "a current env is left alone");
        assert_eq!(
            fs::metadata(&env.stamp).unwrap().modified().unwrap(),
            stamp_before,
            "the stamp is not rewritten"
        );
    }

    // Windows: not run, the runner is untested there by design.
    #[cfg(unix)]
    #[test]
    fn a_changed_manifest_makes_the_env_not_current() {
        let installer = pip_installer();
        let (_tmp, env) = project();
        sync(&env, &installer).unwrap();
        assert!(is_current(&env));

        write_manifest(&env, "# nothing yet\n");
        assert!(!is_current(&env), "the manifest bytes are in the stamp");

        ensure(&env, &installer).unwrap();
        assert!(is_current(&env), "a comment-only manifest installs nothing");
    }

    #[test]
    fn a_changed_module_text_makes_the_env_not_current() {
        let key = [7u8; KEY_LEN];
        assert_ne!(
            expected_stamp(&key, b"", "a = 1\n"),
            expected_stamp(&key, b"", "a = 2\n")
        );
        assert_ne!(
            expected_stamp(&key, b"x\n", "m"),
            expected_stamp(&key, b"y\n", "m")
        );
        // Moving a byte across the boundary between the parts changes the hash.
        assert_ne!(
            expected_stamp(&key, b"ab", "c"),
            expected_stamp(&key, b"a", "bc")
        );
        assert_eq!(
            expected_stamp(&key, b"x\n", "m"),
            expected_stamp(&key, b"x\n", "m")
        );
        // The key is an input: another key gives another stamp for the same files.
        assert_ne!(
            expected_stamp(&key, b"x\n", "m"),
            expected_stamp(&[8u8; KEY_LEN], b"x\n", "m")
        );
    }

    // Windows: not run, the runner is untested there by design.
    #[cfg(unix)]
    #[test]
    fn a_stale_stamp_is_not_current() {
        let installer = pip_installer();
        let (_tmp, env) = project();
        sync(&env, &installer).unwrap();
        fs::write(
            &env.stamp,
            expected_stamp(&key_of(&env), b"", "an older module"),
        )
        .unwrap();
        assert!(
            !is_current(&env),
            "the module text in the stamp is not ours"
        );
    }
    // mutation: leave the key out of `expected_stamp`.
    // Windows: not run, the runner is untested there by design.
    #[cfg(unix)]
    #[test]
    fn an_env_built_with_one_key_is_not_current_under_another() {
        let installer = pip_installer();
        let (_tmp, mut env) = project();
        sync(&env, &installer).unwrap();
        assert!(is_current(&env));

        let other = tempfile::tempdir().unwrap();
        env.key_dir = Some(other.path().join("py-stamp"));
        stamp_key::load_or_create(env.key_dir.as_deref().unwrap()).unwrap();

        assert!(
            !is_current(&env),
            "a stamp made with key A does not pass under key B"
        );
    }

    /// The stamp as it was computed before stamps were keyed: every input public.
    #[cfg(unix)]
    fn public_v1_stamp(manifest: &[u8], module_text: &str) -> String {
        let mut hasher = Sha256::new();
        for part in [
            b"codescout-py-stamp-v1".as_slice(),
            manifest,
            module_text.as_bytes(),
        ] {
            hasher.update((part.len() as u64).to_le_bytes());
            hasher.update(part);
        }
        hex::encode(hasher.finalize())
    }

    // mutation: accept the public v1 stamp as well as the keyed one.
    // Windows: not run, the runner is untested there by design.
    #[cfg(unix)]
    #[test]
    fn a_stamp_anyone_can_compute_is_not_current() {
        let installer = pip_installer();
        let (_tmp, env) = project();
        sync(&env, &installer).unwrap();

        fs::write(&env.stamp, public_v1_stamp(b"", MODULE_TEXT)).unwrap();

        assert!(!is_current(&env));
    }

    // mutation: fall back to an unkeyed stamp when the key is refused; or let `rebuild` go on
    // without a key.
    // Windows: not run, the runner is untested there by design.
    #[cfg(unix)]
    #[test]
    fn a_refused_key_makes_the_env_not_current_and_the_setup_fail_naming_the_key() {
        use std::os::unix::fs::PermissionsExt;
        let installer = pip_installer();
        let (_tmp, env) = project();
        sync(&env, &installer).unwrap();
        let key = stamp_key::key_path(env.key_dir.as_deref().unwrap());
        fs::set_permissions(&key, fs::Permissions::from_mode(0o644)).unwrap();

        assert!(!is_current(&env), "a refused key never vouches for a stamp");
        let err = sync(&env, &installer).unwrap_err();

        assert!(
            format!("{err:#}").contains(&key.display().to_string()),
            "the failure names the key: {err:#}"
        );
        assert!(
            env.python().is_file(),
            "the refusal came before anything was removed"
        );
    }

    // Windows: not run, the runner is untested there by design.
    #[cfg(unix)]
    #[test]
    fn no_key_directory_is_not_current_and_the_setup_says_why() {
        let installer = pip_installer();
        let (_tmp, mut env) = project();
        sync(&env, &installer).unwrap();
        env.key_dir = None;

        assert!(!is_current(&env));
        let err = sync(&env, &installer).unwrap_err();
        assert!(
            format!("{err:#}").contains("no user cache directory"),
            "{err:#}"
        );
    }

    // Every other guard admits this layout (interpreter, helper module, a stamp that matches a
    // key): only the missing key can refuse it. The all-zero key is the `Default` a fallback
    // would reach for.
    // mutation: use a default key when none can be loaded.
    // Windows: not run, the runner is untested there by design.
    #[cfg(unix)]
    #[test]
    fn no_key_means_not_current_even_for_a_stamp_made_with_the_default_key() {
        let installer = pip_installer();
        let (_tmp, mut env) = project();
        sync(&env, &installer).unwrap();
        fs::write(
            &env.stamp,
            expected_stamp(&[0u8; KEY_LEN], b"", MODULE_TEXT),
        )
        .unwrap();
        let empty = tempfile::tempdir().unwrap();
        env.key_dir = Some(empty.path().join("py-stamp"));

        assert!(!is_current(&env), "no key vouches for nothing");
    }

    // Windows: not run, the runner is untested there by design.
    #[cfg(unix)]
    #[test]
    fn a_failed_install_leaves_no_stamp() {
        let installer = pip_installer();
        let (_tmp, env) = project();
        write_manifest(&env, &format!("{OFFLINE_FAILING_LINE}\n"));

        let err = sync(&env, &installer).unwrap_err();

        let text = format!("{err:#}");
        assert!(
            text.contains("no-such-dir-zz"),
            "the error carries the installer's message: {text}"
        );
        assert!(!env.stamp.exists(), "a failed setup leaves no stamp");
        assert!(!is_current(&env));
    }

    // Windows: not run, the runner is untested there by design.
    #[cfg(unix)]
    #[test]
    fn two_syncs_at_once_leave_one_good_env() {
        let installer = pip_installer();
        let (_tmp, env) = project();

        let results = std::thread::scope(|scope| {
            let a = scope.spawn(|| sync(&env, &installer));
            let b = scope.spawn(|| sync(&env, &installer));
            [a.join().unwrap(), b.join().unwrap()]
        });

        for result in results {
            result.unwrap();
        }
        assert!(is_current(&env));
        let run = Command::new(env.python())
            .args(["-c", "pass"])
            .status()
            .unwrap();
        assert!(run.success(), "the env that is left works");
    }

    #[test]
    fn a_held_setup_lock_times_out_and_names_the_file_then_frees_on_drop() {
        let tmp = tempfile::tempdir().unwrap();
        let container = tmp.path().join("venv");
        let held = acquire_setup_lock(&container, Duration::from_secs(5)).unwrap();

        let err = match acquire_setup_lock(&container, Duration::from_millis(150)) {
            Ok(_) => panic!("a second holder got the lock"),
            Err(e) => e,
        };
        assert!(
            format!("{err:#}").contains("setup.lock"),
            "the timeout names the file: {err:#}"
        );

        drop(held);
        acquire_setup_lock(&container, Duration::from_millis(150))
            .expect("the lock is free once its holder is dropped");
    }

    // Windows: not run, the runner is untested there by design.
    #[cfg(unix)]
    #[test]
    fn sync_and_add_wait_on_the_setup_lock_and_change_nothing_while_it_is_held() {
        let installer = pip_installer();
        let (_tmp, env) = project();
        let held = acquire_setup_lock(&env.container, Duration::from_secs(5)).unwrap();

        let synced = sync_within(&env, &installer, Duration::from_millis(150)).unwrap_err();
        let ensured = ensure_within(&env, &installer, Duration::from_millis(150)).unwrap_err();
        let added = add_within(
            &env,
            &installer,
            &["somepkg".to_string()],
            Duration::from_millis(150),
        )
        .unwrap_err();

        for err in [synced, ensured, added] {
            assert!(format!("{err:#}").contains("setup.lock"), "{err:#}");
        }
        assert!(
            !env.venv.exists(),
            "nothing was built while the lock was held"
        );
        assert!(!env.manifest.exists(), "nothing was recorded");
        drop(held);
    }

    // Windows: not run, the runner is untested there by design.
    #[cfg(unix)]
    #[test]
    fn an_ensure_that_finds_the_env_current_under_the_lock_leaves_it_alone() {
        let installer = pip_installer();
        let (_tmp, env) = project();
        sync(&env, &installer).unwrap();
        let marker = env.venv.join("marker-zz");
        fs::write(&marker, "x").unwrap();

        // The locked half of `ensure`, without its first check: it re-checks once it holds the
        // lock, so a process that waited for another's setup does not build again.
        ensure_within(&env, &installer, SETUP_LOCK_TIMEOUT).unwrap();

        assert!(marker.is_file(), "the waiting setup did not rebuild");
    }
    // An explicit sync rebuilds: the runner's own failure message sends the agent to `codescout
    // py sync` when the interpreter will not start, and that interpreter sits under a stamp that
    // still matches.
    // mutation: let `sync` return early when the environment is current.
    // Windows: not run, the runner is untested there by design.
    #[cfg(unix)]
    #[test]
    fn sync_rebuilds_an_environment_that_is_current() {
        let installer = pip_installer();
        let (_tmp, env) = project();
        sync(&env, &installer).unwrap();
        let marker = env.venv.join("marker-zz");
        fs::write(&marker, "x").unwrap();
        assert!(is_current(&env));

        sync(&env, &installer).unwrap();

        assert!(!marker.exists(), "sync rebuilt the environment");
        assert!(is_current(&env));
    }

    // Windows: not run, the runner is untested there by design.
    #[cfg(unix)]
    #[test]
    fn add_with_no_package_is_an_error() {
        let installer = pip_installer();
        let (_tmp, env) = project();
        let err = add(&env, &installer, &[]).unwrap_err();
        assert!(format!("{err:#}").contains("no package"), "{err:#}");
    }

    // Windows: not run, the runner is untested there by design.
    #[cfg(unix)]
    #[test]
    fn add_does_not_touch_the_manifest_when_the_install_fails() {
        let installer = pip_installer();
        let (_tmp, env) = project();
        write_manifest(&env, "# keep\n");
        sync(&env, &installer).unwrap();

        let err = add(&env, &installer, &[OFFLINE_FAILING_LINE.to_string()]).unwrap_err();

        assert!(format!("{err:#}").contains("no-such-dir-zz"), "{err:#}");
        assert_eq!(fs::read_to_string(&env.manifest).unwrap(), "# keep\n");
        assert!(is_current(&env), "the stamp still matches the manifest");
    }

    // Windows: not run, the runner is untested there by design.
    #[cfg(unix)]
    #[test]
    fn add_installs_records_each_package_once_and_keeps_the_env_current() {
        let installer = pip_installer();
        let (tmp, env) = project();
        // A wheel built by hand installs with no network and no build backend.
        let wheel = tmp.path().join("csprobe_zz-1.0-py3-none-any.whl");
        let Installer::Pip(python3) = &installer else {
            unreachable!()
        };
        let script = "import sys, zipfile\n\
            z = zipfile.ZipFile(sys.argv[1], 'w')\n\
            z.writestr('csprobe_zz.py', 'VALUE = 41\\n')\n\
            z.writestr('csprobe_zz-1.0.dist-info/METADATA', 'Metadata-Version: 2.1\\nName: csprobe-zz\\nVersion: 1.0\\n')\n\
            z.writestr('csprobe_zz-1.0.dist-info/WHEEL', 'Wheel-Version: 1.0\\nGenerator: test\\nRoot-Is-Purelib: true\\nTag: py3-none-any\\n')\n\
            z.writestr('csprobe_zz-1.0.dist-info/RECORD', '')\n\
            z.close()\n";
        let made = Command::new(python3)
            .args(["-I", "-c", script])
            .arg(&wheel)
            .status()
            .unwrap();
        assert!(made.success(), "building the test wheel");
        let spec = wheel.to_str().unwrap().to_string();
        write_manifest(&env, "# declared\n");

        add(&env, &installer, std::slice::from_ref(&spec)).unwrap();
        add(&env, &installer, std::slice::from_ref(&spec)).unwrap();

        let manifest = fs::read_to_string(&env.manifest).unwrap();
        assert_eq!(manifest, format!("# declared\n{spec}\n"), "once, one line");
        assert!(is_current(&env), "the stamp covers the new manifest");
        let imported = Command::new(env.python())
            .args(["-c", "import csprobe_zz; assert csprobe_zz.VALUE == 41"])
            .output()
            .unwrap();
        assert!(
            imported.status.success(),
            "the package is importable: {}",
            String::from_utf8_lossy(&imported.stderr)
        );
        assert_eq!(status(&env, Some(&installer)).declared, 1);
    }

    /// A wheel of one module, `csprobe_zz` (`VALUE = 41`), built by hand in `dir` with `python3`:
    /// it installs with no network and no build backend. Returns its file name.
    #[cfg(unix)]
    fn build_wheel(python3: &Path, dir: &Path) -> String {
        let name = "csprobe_zz-1.0-py3-none-any.whl";
        let script = "import sys, zipfile\n\
            z = zipfile.ZipFile(sys.argv[1], 'w')\n\
            z.writestr('csprobe_zz.py', 'VALUE = 41\\n')\n\
            z.writestr('csprobe_zz-1.0.dist-info/METADATA', 'Metadata-Version: 2.1\\nName: csprobe-zz\\nVersion: 1.0\\n')\n\
            z.writestr('csprobe_zz-1.0.dist-info/WHEEL', 'Wheel-Version: 1.0\\nGenerator: test\\nRoot-Is-Purelib: true\\nTag: py3-none-any\\n')\n\
            z.writestr('csprobe_zz-1.0.dist-info/RECORD', '')\n\
            z.close()\n";
        let made = Command::new(python3)
            .args(["-I", "-c", script])
            .arg(dir.join(name))
            .status()
            .unwrap();
        assert!(made.success(), "building the test wheel");
        name.to_string()
    }

    // The test process runs in the crate directory, not the project: a relative manifest line
    // resolves only when the installer runs in the project root.
    // mutation: drop `current_dir(&env.root)` from the installer commands.
    // Windows: not run, the runner is untested there by design.
    #[cfg(unix)]
    #[test]
    fn a_relative_manifest_line_resolves_against_the_project_root() {
        let installer = pip_installer();
        let (tmp, env) = project();
        let Installer::Pip(python3) = &installer else {
            unreachable!()
        };
        let wheel = build_wheel(python3, tmp.path());
        write_manifest(&env, &format!("./{wheel}\n"));

        sync(&env, &installer).unwrap();

        let imported = Command::new(env.python())
            .args(["-c", "import csprobe_zz; assert csprobe_zz.VALUE == 41"])
            .output()
            .unwrap();
        assert!(
            imported.status.success(),
            "{}",
            String::from_utf8_lossy(&imported.stderr)
        );
    }

    // mutation: drop the helper-module check from `is_current`; the run then fails with
    // ModuleNotFoundError instead of rebuilding.
    // Windows: not run, the runner is untested there by design.
    #[cfg(unix)]
    #[test]
    fn a_missing_helper_module_makes_the_env_not_current_and_ensure_restores_it() {
        let installer = pip_installer();
        let (_tmp, env) = project();
        sync(&env, &installer).unwrap();
        let module = env.lib.join("codescout.py");
        fs::remove_file(&module).unwrap();

        assert!(
            !is_current(&env),
            "a deleted helper module is a reason to rebuild"
        );
        ensure(&env, &installer).unwrap();

        assert_eq!(fs::read_to_string(&module).unwrap(), MODULE_TEXT);
        assert!(is_current(&env));
    }

    // A rebuild that fails after it removed `env/` must not leave the old stamp vouching for what
    // is left: here the venv step fails, after the removal.
    // mutation: drop the stamp removal from `rebuild`.
    // Windows: not run, the runner is untested there by design.
    #[cfg(unix)]
    #[test]
    fn a_rebuild_removes_the_stamp_before_it_builds() {
        use std::os::unix::fs::PermissionsExt;
        let installer = pip_installer();
        let (tmp, env) = project();
        sync(&env, &installer).unwrap();
        assert!(env.stamp.is_file());
        let failing = tmp.path().join("failing-python3");
        fs::write(&failing, "#!/bin/sh\necho venv refused >&2\nexit 1\n").unwrap();
        fs::set_permissions(&failing, fs::Permissions::from_mode(0o755)).unwrap();

        let err = sync(&env, &Installer::Pip(failing)).unwrap_err();

        assert!(format!("{err:#}").contains("venv refused"), "{err:#}");
        assert!(!env.stamp.exists(), "the old stamp is gone");
        assert!(!is_current(&env));
    }

    // Windows: not run, the runner is untested there by design.
    #[cfg(unix)]
    #[test]
    fn add_refuses_a_spec_that_is_not_one_requirement_line() {
        let installer = pip_installer();
        let (_tmp, env) = project();
        for bad in ["", "  ", "--index-url=http://x", "a\nb"] {
            let err = add(&env, &installer, &[bad.to_string()]).unwrap_err();
            assert!(
                format!("{err:#}").contains("not a package requirement"),
                "{bad:?}: {err:#}"
            );
        }
        assert!(!env.container.exists(), "a refused spec starts no setup");
    }

    // Windows: not run, the runner is untested there by design.
    #[cfg(unix)]
    #[test]
    fn the_container_is_ignored_by_git() {
        let installer = pip_installer();
        let tmp = tempfile::tempdir().unwrap();
        // No global, system or hook configuration of the developer's reaches this git.
        let global = tempfile::NamedTempFile::new().unwrap();
        let git = |args: &[&str]| {
            Command::new("git")
                .args(["-c", "core.hooksPath=/dev/null"])
                .args(args)
                .current_dir(tmp.path())
                .env("GIT_CONFIG_GLOBAL", global.path())
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .output()
                .expect("running git")
        };
        assert!(git(&["init", "-q"]).status.success());
        let keys = tempfile::tempdir().unwrap();
        let mut env = PyEnv::resolve(tmp.path());
        env.key_dir = Some(keys.path().join("py-stamp"));

        sync(&env, &installer).unwrap();

        let ignored = git(&["check-ignore", "-q", ".codescout/venv/stamp"]);
        assert!(ignored.status.success(), "git ignores the stamp");
        let status = git(&["status", "--porcelain", "--untracked-files=all"]);
        assert!(status.status.success());
        let out = String::from_utf8_lossy(&status.stdout);
        assert!(
            !out.contains(".codescout/venv"),
            "nothing under the container shows in git status: {out}"
        );
    }

    #[test]
    fn the_root_is_the_write_lock_root() {
        let tmp = tempfile::tempdir().unwrap();
        // `resolve` returns canonical paths (verbatim `\\?\` and long names on Windows, resolved
        // links on macOS), so the expected paths are canonical too, and the start reaches the
        // tree through a link where the platform has them.
        let tmp_c = fs::canonicalize(tmp.path()).unwrap();
        let repo = tmp_c.join("repo");
        fs::create_dir_all(repo.join(".git")).unwrap();
        let app = repo.join("packages/app");
        fs::create_dir_all(app.join(".codescout")).unwrap();
        fs::write(
            app.join(".codescout/project.toml"),
            "[project]\nname = \"app\"\n",
        )
        .unwrap();
        let deep = app.join("src/deep");
        fs::create_dir_all(&deep).unwrap();
        let bare = repo.join("docs");
        fs::create_dir_all(&bare).unwrap();
        let link_holder = tempfile::tempdir().unwrap();
        let via = reach_through_link(link_holder.path(), &tmp_c);

        let from_deep = PyEnv::resolve(&via.join("repo/packages/app/src/deep"));
        assert_eq!(from_deep.root, lock_root_for(&deep, &repo));
        assert_eq!(from_deep.root, app, "the nearest project.toml");
        assert_eq!(from_deep.container, app.join(".codescout/venv"));
        assert_eq!(from_deep.venv, app.join(".codescout/venv/env"));
        assert_eq!(from_deep.lib, app.join(".codescout/venv/lib"));
        assert_eq!(from_deep.stamp, app.join(".codescout/venv/stamp"));
        assert_eq!(
            from_deep.manifest,
            app.join(".codescout/py/requirements.txt")
        );

        let from_bare = PyEnv::resolve(&via.join("repo/docs"));
        assert_eq!(from_bare.root, repo, "no project.toml: the git root");
    }

    #[test]
    fn a_start_outside_git_is_its_own_root() {
        let tmp = tempfile::tempdir().unwrap();
        // The root is the canonical spelling of the start (see `the_root_is_the_write_lock_root`).
        let tmp_c = fs::canonicalize(tmp.path()).unwrap();
        if lookup_git_root(&tmp_c).is_some() {
            // The machine's temp directory sits inside a repository; nothing to assert here.
            eprintln!("skipped: the temp directory is inside a git repository");
            return;
        }
        let link_holder = tempfile::tempdir().unwrap();
        let via = reach_through_link(link_holder.path(), &tmp_c);

        let env = PyEnv::resolve(&via);

        assert_eq!(env.root, tmp_c);
    }

    // A link in a place `refuse_links` does not look (here the container field itself points
    // through one) is still caught by the containment check.
    // mutation: make `check_contained` accept any container.
    #[cfg(unix)]
    #[test]
    fn a_container_that_resolves_outside_the_codescout_directory_is_refused() {
        let (tmp, mut env) = project();
        fs::create_dir_all(&env.container).unwrap();
        check_contained(&env).expect("the real layout is contained");
        let outside = tempfile::tempdir().unwrap();
        let link = tmp.path().join("link");
        std::os::unix::fs::symlink(outside.path(), &link).unwrap();
        env.container = link;

        let err = check_contained(&env).unwrap_err();

        assert!(format!("{err:#}").contains("is not under"), "{err:#}");
    }

    #[test]
    fn the_setup_lock_timeout_says_a_setup_is_running_and_never_advises_removing_the_file() {
        let tmp = tempfile::tempdir().unwrap();
        let container = tmp.path().join("venv");
        let _held = acquire_setup_lock(&container, Duration::from_secs(5)).unwrap();

        let err = match acquire_setup_lock(&container, Duration::from_millis(100)) {
            Ok(_) => panic!("a second holder got the lock"),
            Err(e) => e,
        };

        let text = format!("{err:#}");
        assert!(text.contains("setup.lock"), "names the file: {text}");
        assert!(
            text.contains("still running"),
            "says a setup is running: {text}"
        );
        assert!(
            !text.to_lowercase().contains("remove") && !text.to_lowercase().contains("delete"),
            "the lock is a flock held by a live process; deleting the file would defeat it: {text}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_start_that_is_a_symlink_resolves_to_the_root_of_what_it_points_at() {
        let repo_tmp = tempfile::tempdir().unwrap();
        let repo = repo_tmp.path().join("repo");
        fs::create_dir_all(repo.join(".git")).unwrap();
        let sub = repo.join("packages/app");
        fs::create_dir_all(&sub).unwrap();
        // The link lives outside the repository, so its own parents hold no `.git`.
        let link_tmp = tempfile::tempdir().unwrap();
        let link = link_tmp.path().join("link");
        std::os::unix::fs::symlink(&sub, &link).unwrap();

        let env = PyEnv::resolve(&link);

        assert_eq!(
            env.root,
            fs::canonicalize(&repo).unwrap(),
            "the root is the repository's, not the link"
        );
    }

    #[test]
    fn a_start_with_dot_dot_components_resolves_the_root_of_its_plain_form() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        fs::create_dir_all(repo.join(".git")).unwrap();
        let app = repo.join("packages/app");
        fs::create_dir_all(app.join(".codescout")).unwrap();
        fs::write(
            app.join(".codescout/project.toml"),
            "[project]\nname = \"app\"\n",
        )
        .unwrap();
        let deep = app.join("src/deep");
        fs::create_dir_all(&deep).unwrap();
        fs::create_dir_all(repo.join("docs")).unwrap();

        let plain = PyEnv::resolve(&deep);
        let dotted = PyEnv::resolve(&repo.join("docs/../packages/app/src/./deep/../deep"));

        assert_eq!(dotted, plain);
        assert_eq!(plain.root, fs::canonicalize(&app).unwrap());
    }

    #[test]
    fn a_start_that_does_not_exist_is_used_as_given() {
        let tmp = tempfile::tempdir().unwrap();
        if lookup_git_root(tmp.path()).is_some() {
            eprintln!("skipped: the temp directory is inside a git repository");
            return;
        }
        let missing = tmp.path().join("no-such-dir-zz");
        assert_eq!(PyEnv::resolve(&missing).root, missing);
    }

    #[test]
    fn no_python_and_no_uv_is_an_error_that_names_both() {
        let empty = tempfile::tempdir().unwrap();
        let err = detect_installer(Some(empty.path().as_os_str()), None).unwrap_err();
        let text = format!("{err:#}");
        assert!(text.contains("uv") && text.contains("python3"), "{text}");
        let err = detect_installer(None, None).unwrap_err();
        assert!(format!("{err:#}").contains("python3"));
    }

    #[test]
    fn a_forced_installer_that_is_missing_or_unknown_is_an_error() {
        let empty = tempfile::tempdir().unwrap();
        let path = Some(empty.path().as_os_str());
        assert!(format!("{:#}", detect_installer(path, Some("uv")).unwrap_err()).contains("`uv`"));
        assert!(
            format!("{:#}", detect_installer(path, Some("pip")).unwrap_err()).contains("`python3`")
        );
        assert!(
            format!("{:#}", detect_installer(path, Some("conda")).unwrap_err()).contains("conda")
        );
    }

    #[cfg(unix)]
    #[test]
    fn uv_is_preferred_and_forcing_wins() {
        use std::os::unix::fs::PermissionsExt;
        let bin = tempfile::tempdir().unwrap();
        let fake = |name: &str, mode: u32| {
            let path = bin.path().join(name);
            fs::write(&path, "#!/bin/sh\n").unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
            path
        };
        let python3 = fake("python3", 0o755);
        let path = Some(bin.path().as_os_str());

        assert_eq!(
            detect_installer(path, None).unwrap(),
            Installer::Pip(python3.clone()),
            "python3 alone gives pip"
        );
        fake("uv", 0o644);
        assert!(
            matches!(detect_installer(path, None).unwrap(), Installer::Pip(_)),
            "a uv that is not executable is not uv"
        );
        let uv = fake("uv", 0o755);
        assert_eq!(detect_installer(path, None).unwrap(), Installer::Uv(uv));
        assert_eq!(
            detect_installer(path, Some("pip")).unwrap(),
            Installer::Pip(python3),
            "forcing pip beats a uv on PATH"
        );
    }

    // Windows: not run, the runner is untested there by design.
    #[cfg(unix)]
    #[test]
    fn status_reports_the_installer_the_state_and_the_manifest() {
        let installer = pip_installer();
        let (_tmp, env) = project();

        let before = status(&env, None);
        assert_eq!(before.installer, "none");
        assert_eq!(before.python, None, "no env, no interpreter");
        assert!(!before.current);
        assert_eq!(before.declared, 0);

        write_manifest(&env, "# a comment\n\n");
        sync(&env, &installer).unwrap();
        let after = status(&env, Some(&installer));
        assert_eq!(after.installer, "pip");
        assert!(after
            .python
            .as_deref()
            .is_some_and(|v| v.starts_with("Python 3")));
        assert!(after.current);
        assert_eq!(after.declared, 0, "comments and blanks declare nothing");
        assert_eq!(after.venv, env.venv);
    }

    // Windows: not run, the runner is untested there by design.
    #[cfg(unix)]
    #[test]
    #[ignore = "needs uv on PATH; run by hand and in Task 7"]
    fn sync_with_uv_creates_the_env() {
        let installer = detect_installer(real_path().as_deref(), Some("uv"))
            .expect("this test needs `uv` on PATH");
        let (_tmp, env) = project();

        sync(&env, &installer).unwrap();

        assert!(env.python().is_file());
        assert_eq!(
            fs::read_to_string(env.lib.join("codescout.py")).unwrap(),
            MODULE_TEXT
        );
        assert!(is_current(&env));
        assert!(status(&env, Some(&installer)).python.is_some());
    }
}
