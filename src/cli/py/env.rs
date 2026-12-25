//! The per-project Python environment behind `codescout py`.
//!
//! The environment lives outside every checkout, in a container in the per-user state directory:
//! `<state dir>/codescout/venvs/<project key>/` ([`PyEnv::container`]). The state directory is
//! `dirs::state_dir()` (`$XDG_STATE_HOME` when it is absolute, else `~/.local/state`), else
//! `dirs::data_local_dir()`, resolved once with its links ([`resolve_state`]); the project key is
//! [`project_key`] of the project root.
//!
//! | Path (under the container) | Content |
//! |---|---|
//! | `env/` | the virtual environment |
//! | `lib/codescout.py` | the embedded helper module ([`MODULE_TEXT`]) |
//! | `stamp` | [`expected_stamp`] of the manifest and the module, keyed, written last |
//! | `setup.lock` | the lock that serialises setup and `clean`, held for as long as one runs |
//!
//! `venvs` and the container are made with mode 0700 and must pass [`verify_private_dir`] on
//! every use, so only this user can put a file in them. The state directory and
//! `<state dir>/codescout` are shared (the MCP server makes `codescout` with the user's umask)
//! and must be real directories that this user owns ([`ChainRule`] says what a user who can
//! write them can still do). No part of the layout below the resolved state directory may be a
//! symbolic link ([`refuse_links`]).
//! The stamp is keyed with a per-user secret ([`stamp_key`]), so a stamp written anywhere but by
//! this user's setup never matches.
//!
//! The manifest is `<root>/.codescout/py/requirements.txt`, committed; absent means empty. A
//! line in it that includes another file is refused ([`manifest_refusal`]). It is
//! the one file the runner reads from the checkout, and `add` the one it writes there. A
//! `<root>/.codescout/venv/` that an older build left in the checkout ([`PyEnv::legacy`]) is never
//! read, run or removed; `status` reports it. `<root>` is the write-lock root of the project
//! ([`lock_root_for`]), so the environment and the write lock belong to the same project. Setup
//! does not take the write lock: a slow package install must never block ledger writes.
//!
//! Every installer step runs in the container ([`installer_command`]); uv runs with no
//! configuration and without the uv variables that pick an interpreter ([`uv_command`]).
//!
//! The only process environment read here is through `dirs` (the state and cache directories):
//! the runner reads `PATH` and `CODESCOUT_PY_INSTALLER` and passes them to [`detect_installer`].
//! Installer output goes to stderr; nothing here writes to stdout.

use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use fs4::fs_std::FileExt;
use sha2::{Digest, Sha256};

use super::out::eprintln_or_lose;
use super::signals::{self, Watch};
use super::stamp_key::{self, KEY_LEN};
use super::MODULE_TEXT;
use crate::cli::write_lock::lock_root_for;
use crate::librarian::current_project::lookup_git_root;
use crate::util::private_dir::{
    create_private_dir, effective_uid, verify_owned_dir, verify_private_dir, DirRefusal, Uid,
};

/// How long a setup waits for another process's setup to finish.
const SETUP_LOCK_TIMEOUT: Duration = Duration::from_secs(300);
/// How often a waiting setup tries the lock again.
const SETUP_LOCK_POLL: Duration = Duration::from_millis(50);
/// How many trailing lines of an installer's output an error carries.
const ERROR_TAIL_LINES: usize = 20;
/// Names the stamp's hash input, so a change to the stamp's format makes every old stamp stale.
const STAMP_FORMAT: &str = "codescout-py-stamp-v2";
/// How many hex characters of the SHA-256 of the project root name its container.
const PROJECT_KEY_LEN: usize = 16;

/// Where the environment, its helper module, its stamp and the manifest of one project live, and
/// the directory of the key its stamp is made with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PyEnv {
    /// The write-lock root of the project: the directory whose `.codescout/py/` holds the
    /// manifest.
    pub root: PathBuf,
    /// The per-user state directory (`~/.local/state`) that holds `codescout/venvs/`, resolved
    /// ([`resolve_state`]).
    pub state: PathBuf,
    /// `<state>/codescout/venvs/<project key>/`: holds the rest, outside every checkout.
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
    /// `<root>/.codescout/venv/`, where an older build kept the environment. Never read, run or
    /// removed; [`status`] reports it.
    pub legacy: PathBuf,
}

impl PyEnv {
    /// The environment of the project that `start` is in, in the user's state directory. An
    /// error when the platform has no state directory: the environment never falls back into the
    /// checkout.
    pub(crate) fn resolve(start: &Path) -> Result<Self> {
        Self::resolve_with(start, default_state_dir(), stamp_key::default_key_dir())
    }

    /// [`resolve`](Self::resolve) with the state and key directories given: the state directory is
    /// resolved ([`resolve_state`]), and the root is the
    /// write-lock root of `start` inside its git repository, or `start` itself when it is not
    /// inside one.
    ///
    /// `start` is canonicalized first (symlinks and `.`/`..` resolved, a relative path made
    /// absolute), because the git-root walk goes by parent directories and a relative or linked
    /// path would walk the wrong ones. A `start` that cannot be canonicalized, for example one
    /// that does not exist, is used as given.
    pub(crate) fn resolve_with(
        start: &Path,
        state: Option<PathBuf>,
        key_dir: Option<PathBuf>,
    ) -> Result<Self> {
        let state = state.context(
            "no per-user state directory: `codescout py` keeps each project's environment in \
             `<state dir>/codescout/venvs/` (`$XDG_STATE_HOME`, else `~/.local/state`) and never \
             in the checkout",
        )?;
        let state = resolve_state(&state)?;
        let start = fs::canonicalize(start).unwrap_or_else(|_| start.to_path_buf());
        let root = match lookup_git_root(&start) {
            Some(git_root) => lock_root_for(&start, &git_root),
            None => start,
        };
        let codescout = root.join(".codescout");
        let container = state
            .join("codescout")
            .join("venvs")
            .join(project_key(&root));
        Ok(PyEnv {
            venv: container.join("env"),
            lib: container.join("lib"),
            stamp: container.join("stamp"),
            manifest: codescout.join("py").join("requirements.txt"),
            legacy: codescout.join("venv"),
            key_dir,
            container,
            state,
            root,
        })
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

    /// `<state>`, `<state>/codescout`, `<state>/codescout/venvs` and the container, parent first,
    /// each with the rule [`verify_chain`] checks it by.
    fn chain(&self) -> [(PathBuf, ChainRule); 4] {
        let codescout = self.state.join("codescout");
        let venvs = codescout.join("venvs");
        [
            (self.state.clone(), ChainRule::Owned),
            (codescout, ChainRule::Owned),
            (venvs, ChainRule::Private),
            (self.container.clone(), ChainRule::Private),
        ]
    }
}

/// How [`verify_chain`] judges a directory on the way to the environment.
///
/// `<state>` and `<state>/codescout` are shared: the MCP server makes `codescout` (for its
/// `servers`, `guide_hints` and `guide_rearm`) with the user's umask, so under umask 002 it is
/// 0775 before any setup runs, and a mode check there would refuse every run. They are
/// [`Owned`](Self::Owned). `venvs` and the container are made by this user's setup alone, with
/// mode 0700, and are [`Private`](Self::Private); everything below the container (`env`, `lib`,
/// `stamp`, `setup.lock`) is reachable only through it, and [`refuse_links`] refuses a link
/// there.
///
/// A user who can write `codescout` (a member of its group, when it is 0775) can rename `venvs`
/// away and put a directory of his own in its place, or put one there before the first setup.
/// He cannot put a file into this user's `venvs` or container, which are 0700, and a directory
/// of his that stands there when [`verify_chain`] runs (on every use, and again after the setup
/// lock is taken) is refused: he can deny service. The check cannot refuse a swap made after it
/// ran: the installer and Python name every file by its path, so a swap while a setup or a
/// script runs sends what they open next (an `import`) into his directory. Only a `codescout`,
/// and directories above it, that no one else can write rule that out. In a user-private group
/// (the setup that makes 002 the default umask) the group normally holds no one else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChainRule {
    /// A real directory (not a link) owned by this user ([`verify_owned_dir`]).
    Owned,
    /// That, and writable by no one else ([`verify_private_dir`], the check the stamp key's
    /// directory passes).
    Private,
}

/// `state` resolved once, links included: where the user's state lives is the user's own choice
/// (a dotfile manager may link `~/.local` or `~/.local/state`), as trusted as the `HOME` and
/// `XDG_STATE_HOME` that name it. The checks of [`PyEnv::chain`] then apply to the directory it
/// resolves to; `codescout` and everything below it are never resolved, so a link there is
/// refused. A part of `state` that does not exist yet is kept as given under its resolved
/// parent, and the setup makes it a real directory. A link that points to nothing, `state` or a
/// parent of it, is an error that names that link and its target.
///
/// Unix only: on Windows `fs::canonicalize` gives a verbatim `\\?\C:\...` path, which every
/// message and `status` would then show, and a state directory there is `%LOCALAPPDATA%`, which
/// a dotfile manager does not link. There `state` is used as given, and a link at it is refused.
#[cfg(unix)]
fn resolve_state(state: &Path) -> Result<PathBuf> {
    resolve_state_part(state, state)
}

/// [`resolve_state`] of `path`, which is `state` or a parent of it; a message names `path` as
/// what it is.
#[cfg(unix)]
fn resolve_state_part(path: &Path, state: &Path) -> Result<PathBuf> {
    let named = || {
        if path == state {
            format!("the state directory {}", state.display())
        } else {
            format!(
                "{}, a parent of the state directory {}",
                path.display(),
                state.display()
            )
        }
    };
    match fs::canonicalize(path) {
        Ok(resolved) => Ok(resolved),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if fs::symlink_metadata(path).is_ok() {
                let target = fs::read_link(path)
                    .map(|target| target.display().to_string())
                    .unwrap_or_else(|e| format!("unreadable: {e}"));
                let comma = if path == state { "" } else { "," };
                bail!(
                    "{}{comma} is a symbolic link that points to nothing (its target {target} \
                     does not resolve): `codescout py` keeps each project's environment under the \
                     state directory. Point the link at a directory, or remove it",
                    named()
                );
            }
            match (path.parent(), path.file_name()) {
                (Some(parent), Some(name)) => Ok(resolve_state_part(parent, state)?.join(name)),
                _ => Ok(path.to_path_buf()),
            }
        }
        Err(e) => Err(e).with_context(|| format!("resolving {}", named())),
    }
}

/// [`resolve_state`] where there is no unix: `state` as given.
#[cfg(not(unix))]
fn resolve_state(state: &Path) -> Result<PathBuf> {
    Ok(state.to_path_buf())
}

/// The per-user state directory, as `src/cli/py/stamp_key.rs` picks the cache directory:
/// `dirs::state_dir()`, else `dirs::data_local_dir()` (macOS and Windows have no state
/// directory); `None` when the platform has neither.
fn default_state_dir() -> Option<PathBuf> {
    dirs::state_dir().or_else(dirs::data_local_dir)
}

/// The name of a project's container: the first [`PROJECT_KEY_LEN`] hex characters of SHA-256
/// over the bytes of the canonical (symlink-resolved, absolute) project root, so every spelling of
/// one project names one container. A root that cannot be canonicalized is hashed as given.
pub(crate) fn project_key(root: &Path) -> String {
    let canonical = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let digest = Sha256::digest(canonical.as_os_str().as_encoded_bytes());
    hex::encode(digest)[..PROJECT_KEY_LEN].to_string()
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
pub(crate) fn find_on_path(path: Option<&OsStr>, names: &[&str]) -> Option<PathBuf> {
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

/// The manifest bytes; an absent manifest is an empty one. Every read of the manifest for a
/// setup, a currency check or `status` goes through here, so a manifest with a line that includes
/// another file ([`manifest_refusal`]) is refused wherever it is read.
fn read_manifest(env: &PyEnv) -> Result<Vec<u8>> {
    let bytes = read_manifest_unchecked(env)?;
    if let Some(reason) = manifest_refusal(&bytes) {
        bail!(
            "the manifest {} cannot be used: {reason}",
            env.manifest.display()
        );
    }
    Ok(bytes)
}

/// The manifest bytes as they stand, refused or not; only `status` counts lines in them.
fn read_manifest_unchecked(env: &PyEnv) -> Result<Vec<u8>> {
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
/// Why `manifest` cannot be used, when that is so: one of its lines includes another file
/// ([`includes_a_file`]), or it declares an encoding under which that check could not see its
/// lines. The environment's stamp covers the manifest's own bytes only, so an included file that
/// changed would never rebuild the environment, and its path can lead outside `.codescout/py/`.
///
/// The lines are judged as pip reads them, which covers how uv reads them (checked against
/// uv 0.9.18 and pip 26.2.2): decoded by a byte order mark ([`decodings`]) or as
/// [`bom_less_texts`] says (every text either installer can read is judged; a manifest whose
/// text the runner cannot know is refused), split as Python's
/// `str.splitlines` splits ([`python_lines`]), and joined, cleared of comments and stripped
/// ([`logical_lines`]).
fn manifest_refusal(manifest: &[u8]) -> Option<String> {
    let texts = match decodings(manifest) {
        Some(texts) => texts,
        None => match bom_less_texts(manifest) {
            Ok(texts) => texts,
            Err(reason) => return Some(reason),
        },
    };
    if texts.is_empty() {
        return Some(NOT_UTF8.to_string());
    }
    let (number, line) = texts.iter().find_map(|text| {
        logical_lines(text)
            .into_iter()
            .find(|(_, line)| includes_a_file(line))
    })?;
    Some(format!(
        "line {number}: `{line}` includes another file, and a manifest cannot include files: the \
         environment's stamp covers the manifest's own bytes only, so a change to the included \
         file would never rebuild the environment, and its path can lead outside \
         `.codescout/py/`. Put the requirement lines in `.codescout/py/requirements.txt` itself"
    ))
}

/// The texts a manifest that starts with a byte order mark decodes to, as pip (UTF-8, UTF-16,
/// UTF-32) and uv (UTF-8, UTF-16) decode it; `None` without one. `FF FE 00 00` is the UTF-32LE
/// mark and also the UTF-16LE mark followed by a NUL, so both texts are returned for it.
fn decodings(bytes: &[u8]) -> Option<Vec<String>> {
    fn utf16(bytes: &[u8], word: fn([u8; 2]) -> u16) -> String {
        let units = bytes.as_chunks::<2>().0.iter().map(|pair| word(*pair));
        char::decode_utf16(units)
            .map(|unit| unit.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect()
    }
    fn utf32(bytes: &[u8], word: fn([u8; 4]) -> u32) -> String {
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|quad| char::from_u32(word(*quad)).unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect()
    }
    if let Some(rest) = bytes.strip_prefix(b"\xef\xbb\xbf") {
        return Some(
            std::str::from_utf8(rest)
                .map(str::to_string)
                .into_iter()
                .collect(),
        );
    }
    if let Some(rest) = bytes.strip_prefix(b"\xff\xfe\x00\x00") {
        return Some(vec![
            utf32(rest, u32::from_le_bytes),
            utf16(&bytes[2..], u16::from_le_bytes),
        ]);
    }
    if let Some(rest) = bytes.strip_prefix(b"\x00\x00\xfe\xff") {
        return Some(vec![utf32(rest, u32::from_be_bytes)]);
    }
    if let Some(rest) = bytes.strip_prefix(b"\xff\xfe") {
        return Some(vec![utf16(rest, u16::from_le_bytes)]);
    }
    if let Some(rest) = bytes.strip_prefix(b"\xfe\xff") {
        return Some(vec![utf16(rest, u16::from_be_bytes)]);
    }
    None
}

/// The encodings a manifest may declare, each with how it is decoded to judge it, as pip decodes
/// it: the UTF-8 family strictly, ASCII strictly, Latin-1 one char per byte. Compared lower case,
/// with `_` read as `-`. Any other declaration is refused.
const DECLARABLE_ENCODINGS: &[(&str, Declared)] = &[
    ("utf-8", Declared::Utf8),
    ("utf8", Declared::Utf8),
    ("utf-8-sig", Declared::Utf8),
    ("ascii", Declared::Ascii),
    ("us-ascii", Declared::Ascii),
    ("latin-1", Declared::Latin1),
    ("latin1", Declared::Latin1),
    ("iso-8859-1", Declared::Latin1),
    ("iso8859-1", Declared::Latin1),
];

/// Why a manifest that no installer reads as text, or that pip reads by the locale's encoding,
/// is refused.
const NOT_UTF8: &str = "the manifest is not UTF-8, nor valid in an encoding it declares, so pip \
     would decode it by the locale's encoding (or fail) and `codescout py` cannot check its lines. \
     Save `.codescout/py/requirements.txt` as UTF-8";

/// How a declared encoding of [`DECLARABLE_ENCODINGS`] decodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Declared {
    Utf8,
    Ascii,
    Latin1,
}

/// The texts that pip and uv read from a manifest with no byte order mark, or why the runner
/// cannot know them.
///
/// - A declaration (PEP 263) makes pip decode by it; uv ignores it and reads UTF-8. So both texts
///   are judged: the declared decoding and, when the bytes are UTF-8, the UTF-8 one. A
///   declaration outside [`DECLARABLE_ENCODINGS`] is refused.
/// - With no declaration both read UTF-8. A manifest that is not UTF-8 is refused: pip then
///   decodes it by the locale's encoding, which the runner cannot know (under EUC-JP `\xa1\xa1`
///   is U+3000, whitespace that `strip` removes in front of an `-r`).
/// - Bytes that the declared decoding rejects make pip fail; such a manifest is refused too, with
///   the same reason, rather than judged by a reading that no installer makes.
fn bom_less_texts(manifest: &[u8]) -> Result<Vec<String>, String> {
    let utf8 = std::str::from_utf8(manifest).ok().map(str::to_string);
    let not_utf8 = || NOT_UTF8.to_string();
    let Some((number, name)) = declared_encoding(manifest) else {
        return utf8.map(|text| vec![text]).ok_or_else(not_utf8);
    };
    let normalized = name.to_ascii_lowercase().replace('_', "-");
    let Some(&(_, declared)) = DECLARABLE_ENCODINGS
        .iter()
        .find(|(known, _)| *known == normalized)
    else {
        return Err(format!(
            "line {number} declares the encoding `{name}`, and pip then decodes the manifest by \
             it, so `codescout py` cannot check its lines. Remove the declaration and save \
             `.codescout/py/requirements.txt` as UTF-8"
        ));
    };
    let by_declaration = match declared {
        Declared::Utf8 => utf8.clone(),
        Declared::Ascii => manifest.is_ascii().then(|| utf8.clone()).flatten(),
        Declared::Latin1 => Some(manifest.iter().map(|&b| char::from(b)).collect()),
    };
    let texts: Vec<String> = by_declaration.into_iter().chain(utf8).collect();
    if texts.is_empty() {
        return Err(not_utf8());
    }
    Ok(texts)
}

/// The line number and name of the encoding that one of the first two lines declares, as pip
/// finds it (the first line that starts with `#` and holds `coding[:=]\s*([-\w.]+)`, PEP 263).
fn declared_encoding(bytes: &[u8]) -> Option<(usize, String)> {
    fn declared_on(line: &[u8]) -> Option<String> {
        if line.first() != Some(&b'#') {
            return None;
        }
        (0..line.len()).find_map(|at| {
            let rest = line[at..].strip_prefix(b"coding")?;
            let rest = rest
                .strip_prefix(b":")
                .or_else(|| rest.strip_prefix(b"="))?;
            let start = rest
                .iter()
                .position(|b| !b" \t\n\r\x0b\x0c".contains(b))
                .unwrap_or(rest.len());
            let name: Vec<u8> = rest[start..]
                .iter()
                .copied()
                .take_while(|b| b.is_ascii_alphanumeric() || b"-_.".contains(b))
                .collect();
            (!name.is_empty()).then(|| String::from_utf8_lossy(&name).into_owned())
        })
    }
    bytes
        .split(|b| *b == b'\n')
        .take(2)
        .enumerate()
        .find_map(|(index, line)| Some((index + 1, declared_on(line)?)))
}

/// Whitespace as Python's `str.isspace` has it: Unicode whitespace and `\x1c`-`\x1f`.
fn is_python_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// The lines of `text` as Python's `str.splitlines` splits them: at `\n`, `\r`, `\r\n`, `\x0b`,
/// `\x0c`, `\x1c`, `\x1d`, `\x1e`, `\u{85}`, `\u{2028}` and `\u{2029}`.
fn python_lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let breaks = matches!(
            c,
            '\n' | '\r'
                | '\u{0b}'
                | '\u{0c}'
                | '\u{1c}'
                | '\u{1d}'
                | '\u{1e}'
                | '\u{85}'
                | '\u{2028}'
                | '\u{2029}'
        );
        if !breaks {
            continue;
        }
        lines.push(&text[start..at]);
        start = at + c.len_utf8();
        if c == '\r' && chars.peek().is_some_and(|(_, next)| *next == '\n') {
            chars.next();
            start += 1;
        }
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}

/// The lines of `text` as pip judges them, each with the number of its first physical line: a
/// line that ends in `\` joined with the next (a comment line ends a join and is never joined
/// itself), the comment removed (`#` at the start or after whitespace), and the rest stripped.
/// Blank lines are left out.
fn logical_lines(text: &str) -> Vec<(usize, String)> {
    fn judged(lines: &mut Vec<(usize, String)>, number: usize, line: &str) {
        let cut = line
            .char_indices()
            .find(|&(at, c)| c == '#' && line[..at].chars().next_back().is_none_or(is_python_space))
            .map_or(line.len(), |(at, _)| at);
        let line = line[..cut].trim_matches(is_python_space);
        if !line.is_empty() {
            lines.push((number, line.to_string()));
        }
    }
    let mut lines = Vec::new();
    let mut joined: Option<(usize, String)> = None;
    for (index, line) in python_lines(text).into_iter().enumerate() {
        let comment = line.trim_start_matches(is_python_space).starts_with('#');
        if line.ends_with('\\') && !comment {
            let part = line.trim_matches('\\');
            match &mut joined {
                Some((_, so_far)) => so_far.push_str(part),
                None => joined = Some((index + 1, part.to_string())),
            }
            continue;
        }
        match joined.take() {
            Some((first, mut so_far)) => {
                if comment {
                    so_far.push(' ');
                }
                so_far.push_str(line);
                judged(&mut lines, first, &so_far);
            }
            None => judged(&mut lines, index + 1, line),
        }
    }
    if let Some((first, so_far)) = joined {
        judged(&mut lines, first, &so_far);
    }
    lines
}

/// Whether a judged manifest line makes pip or uv read another file's lines: an options line
/// (one that starts with `-`; on a requirement line both ignore them) with an `-r`/`-c` option
/// in any spelling they take. A word is read without its quotes and backslashes, as the shell
/// split that pip runs on an options line reads it.
fn includes_a_file(line: &str) -> bool {
    if !line.starts_with('-') {
        return false;
    }
    line.split(is_python_space)
        .map(|word| word.replace(['"', '\'', '\\'], ""))
        .any(|word| reads_a_file(&word))
}

/// Whether one option word is `-r`/`-c` (with its value attached or not), `--requirement` or
/// `--constraint`, or a prefix of either long name (pip takes any prefix that is not ambiguous,
/// and refuses one that is, so refusing every prefix refuses nothing that installs).
fn reads_a_file(word: &str) -> bool {
    match word.strip_prefix("--") {
        Some(long) => {
            let name = long.split('=').next().unwrap_or_default();
            !name.is_empty()
                && ["requirement", "constraint"]
                    .iter()
                    .any(|full| full.starts_with(name))
        }
        None => word.starts_with("-r") || word.starts_with("-c"),
    }
}

/// The major and minor version of the environment's interpreter, read from `<venv>/pyvenv.cfg`
/// (`version = 3.12.1` from `python -m venv`, `version_info = 3.12.1` from uv). Reads one file
/// and starts nothing. An error, with the remedy, when the file is missing or names no version.
pub(crate) fn python_version(env: &PyEnv) -> Result<(u32, u32)> {
    let cfg = env.venv.join("pyvenv.cfg");
    let text = fs::read_to_string(&cfg).with_context(|| {
        format!(
            "reading {}, which names the environment's Python version; run `codescout py sync` \
             to rebuild the environment",
            cfg.display()
        )
    })?;
    parse_venv_version(&text).with_context(|| {
        format!(
            "{} names no Python version (no `version` or `version_info` line); run \
             `codescout py sync` to rebuild the environment",
            cfg.display()
        )
    })
}

/// The `major.minor` of the first `version` or `version_info` line of a `pyvenv.cfg`.
fn parse_venv_version(text: &str) -> Option<(u32, u32)> {
    text.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        if !matches!(key.trim(), "version" | "version_info") {
            return None;
        }
        let mut parts = value.trim().split('.');
        let major = parts.next()?.parse().ok()?;
        let minor: String = parts
            .next()?
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        Some((major, minor.parse().ok()?))
    })
}

/// Whether the environment exists and was built by this user's setup from the current manifest
/// and module: no part of the layout is a link, the container's directories are private, the
/// stamp matches under the per-user key, and the interpreter and the helper module exist. Reads
/// local files only: it starts no interpreter and no installer, and creates no key. A key that is
/// missing or refused means not current.
pub(crate) fn is_current(env: &PyEnv) -> bool {
    if refuse_links(env).is_err() || verify_chain(env).is_err() {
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
}

/// Does nothing when the environment is current; otherwise sets it up. A refused manifest stops
/// it before anything is made or announced.
pub(crate) fn ensure(env: &PyEnv, installer: &Installer) -> Result<()> {
    if is_current(env) {
        return Ok(());
    }
    read_manifest(env)?;
    ensure_within(env, installer, SETUP_LOCK_TIMEOUT)
}

/// The locked half of [`ensure`]: takes the setup lock, then builds unless another process built
/// the environment while this one waited. Says so on stderr only when it builds, once the key is
/// read.
fn ensure_within(env: &PyEnv, installer: &Installer, lock_timeout: Duration) -> Result<()> {
    let _lock = lock_setup(env, lock_timeout)?;
    if is_current(env) {
        return Ok(());
    }
    setup_key(env)?;
    announce_setup(env);
    rebuild(env, installer)
}

/// The stderr line that says a setup starts.
fn announce_setup(env: &PyEnv) {
    eprintln_or_lose(format_args!(
        "codescout py: setting up the Python environment in {}",
        env.venv.display()
    ));
}

/// Builds the environment from scratch, whether or not it is current: an explicit sync is how a
/// broken environment under a matching stamp gets repaired. Holds the setup lock for the whole
/// run. A setup that fails leaves no stamp, so the next run repeats it. A refused manifest stops
/// it before anything is made.
pub(crate) fn sync(env: &PyEnv, installer: &Installer) -> Result<()> {
    sync_within(env, installer, SETUP_LOCK_TIMEOUT)
}

/// [`sync`] with its own wait for the setup lock.
fn sync_within(env: &PyEnv, installer: &Installer, lock_timeout: Duration) -> Result<()> {
    read_manifest(env)?;
    let _lock = lock_setup(env, lock_timeout)?;
    setup_key(env)?;
    eprintln_or_lose(format_args!(
        "codescout py: building the environment in {}",
        env.venv.display()
    ));
    rebuild(env, installer)
}

/// Installs `packages` into the environment, then records each one in the manifest (skipping a
/// line that is already there) and rewrites the stamp. The stamp is removed before the install,
/// so an `add` that fails or is killed leaves the environment not current, and the next run
/// rebuilds it from nothing. When the install fails the manifest is unchanged. Sets the
/// environment up first when it is not current. A refused manifest stops it before anything is
/// made.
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
    read_manifest(env)?;
    let _lock = lock_setup(env, lock_timeout)?;
    if !is_current(env) {
        setup_key(env)?;
        announce_setup(env);
        rebuild(env, installer)?;
    }
    remove_stamp(env)?;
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
    /// The container that holds the environment, outside every checkout.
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
    /// [`PyEnv::legacy`] when something stands there; absent from the JSON when nothing does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legacy_venv: Option<PathBuf>,
    /// [`refusal`]: why the environment cannot be used as it stands, so that the next run fails
    /// rather than builds it; absent from the JSON when nothing is refused.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refused: Option<String>,
}

/// A report on the environment. Starts the environment's interpreter once, to read its version,
/// and only when the environment is current: an interpreter this user's setup did not build is
/// never started, and the legacy venv's never is.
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
        venv: env.container.clone(),
        installer: match installer {
            Some(Installer::Uv(_)) => "uv",
            Some(Installer::Pip(_)) => "pip",
            None => "none",
        }
        .to_string(),
        python,
        current,
        declared: read_manifest_unchecked(env)
            .map(|manifest| declared_lines(&manifest).len())
            .unwrap_or(0),
        legacy_venv: fs::symlink_metadata(&env.legacy)
            .is_ok()
            .then(|| env.legacy.clone()),
        refused: if current { None } else { refusal(env) },
    }
}

/// What [`clean`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Cleaned {
    /// The container at this path is gone.
    Removed(PathBuf),
    /// There was no container at this path.
    Nothing(PathBuf),
}

/// Removes this project's container, and nothing else: not another project's, not the legacy
/// venv. Takes the setup lock first, so no setup is half way through. Refuses, and removes
/// nothing, when the state directory, the container or a directory between them is a link or
/// not a directory, or when the container does not resolve to a directory directly under
/// `<state>/codescout/venvs/`.
pub(crate) fn clean(env: &PyEnv) -> Result<Cleaned> {
    clean_within(env, SETUP_LOCK_TIMEOUT)
}

/// [`clean`] with its own wait for the setup lock.
fn clean_within(env: &PyEnv, lock_timeout: Duration) -> Result<Cleaned> {
    for (dir, _) in env.chain() {
        match fs::symlink_metadata(&dir) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Cleaned::Nothing(env.container.clone()));
            }
            Err(e) => return Err(e).with_context(|| format!("reading {}", dir.display())),
            Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => bail!(
                "{} is a symbolic link or not a directory: `codescout py clean` removes only the \
                 real directory {} under the state directory {}, and removed nothing",
                dir.display(),
                env.container.display(),
                env.state.display()
            ),
            Ok(_) => {}
        }
    }
    check_contained(env)?;
    let lock = acquire_setup_lock(&env.container, lock_timeout)?;
    fs::remove_dir_all(&env.container)
        .with_context(|| format!("removing {}", env.container.display()))?;
    drop(lock);
    Ok(Cleaned::Removed(env.container.clone()))
}

// --- setup -----------------------------------------------------------------------------------

/// The exclusive lock on `<container>/setup.lock`, released when dropped.
struct SetupLock(File);

impl Drop for SetupLock {
    fn drop(&mut self) {
        let _ = FileExt::unlock(&self.0);
    }
}

/// Prepares the container and takes the setup lock, then checks the layout again: a link put in
/// place while this process waited for the lock is refused before anything goes through it.
fn lock_setup(env: &PyEnv, lock_timeout: Duration) -> Result<SetupLock> {
    prepare_container(env)?;
    let lock = acquire_setup_lock(&env.container, lock_timeout)?;
    refuse_links(env)?;
    verify_chain(env)?;
    Ok(lock)
}

/// Takes the setup lock in `container`, which must exist, polling until `timeout`. The lock file
/// holds no record of its holder, and a symbolic link in its place is not followed. A lock file
/// that `clean` removed while this process waited is not a lock any more: that is an error, and
/// running the command again starts afresh.
fn acquire_setup_lock(container: &Path, timeout: Duration) -> Result<SetupLock> {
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
            Ok(()) => {
                let lock = SetupLock(file);
                if !still_at(&lock.0, &path) {
                    bail!(
                        "{} was removed (by `codescout py clean`) while this command waited for \
                         it; run the command again",
                        path.display()
                    );
                }
                return Ok(lock);
            }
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

/// Whether `file` is still the file at `path` (unix: the same device and inode). Elsewhere an
/// open file cannot be removed, so it always is.
fn still_at(file: &File, path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        match (file.metadata(), fs::symlink_metadata(path)) {
            (Ok(open), Ok(named)) => open.dev() == named.dev() && open.ino() == named.ino(),
            _ => false,
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (file, path);
        true
    }
}

/// Every path that a setup creates, writes, reads as the manifest, or deletes: the checkout's
/// `.codescout`, `.codescout/py` and manifest, then the state directory, the directories of the
/// chain down to the container ([`PyEnv::chain`]) and the container's entries.
fn layout_paths(env: &PyEnv) -> Vec<PathBuf> {
    let codescout = env.root.join(".codescout");
    let mut paths = vec![codescout.join("py"), env.manifest.clone()];
    paths.insert(0, codescout);
    paths.extend(env.chain().map(|(dir, _)| dir));
    paths.extend([
        env.venv.clone(),
        env.lib.clone(),
        env.stamp.clone(),
        env.container.join("setup.lock"),
    ]);
    paths
}

/// Refuses when one of [`layout_paths`] exists and is a symbolic link: a link would send a
/// create, a write or a delete to a place outside the layout. The paths are checked parent first,
/// so a link is reported by its own name.
fn refuse_links(env: &PyEnv) -> Result<()> {
    for path in layout_paths(env) {
        if fs::symlink_metadata(&path).is_ok_and(|meta| meta.file_type().is_symlink()) {
            bail!(
                "{} is a symbolic link: `codescout py` does not create, write, read or delete \
                 through a link in its own layout. Remove the link, then run the command again",
                path.display()
            );
        }
    }
    Ok(())
}

/// Refuses unless each directory of [`PyEnv::chain`] passes its [`ChainRule`]: `<state>` and
/// `<state>/codescout` real directories that this user owns, `venvs` and the container also
/// writable by no one else.
fn verify_chain(env: &PyEnv) -> Result<()> {
    verify_chain_as(env, effective_uid())
}

/// [`verify_chain`] for the user `uid`.
fn verify_chain_as(env: &PyEnv, uid: Uid) -> Result<()> {
    for (dir, rule) in env.chain() {
        check_chain_dir(&dir, rule, uid)?;
    }
    Ok(())
}

/// [`verify_chain_dir`] as an error that names `dir`, the refusal and the remedy.
fn check_chain_dir(dir: &Path, rule: ChainRule, uid: Uid) -> Result<()> {
    let Err(refusal) = verify_chain_dir(dir, rule, uid) else {
        return Ok(());
    };
    match rule {
        ChainRule::Owned => bail!(
            "{} cannot hold the Python environment: {refusal}. `codescout py` keeps it under the \
             state directory and its `codescout` directory only while each is a real directory \
             that you own",
            dir.display()
        ),
        ChainRule::Private => bail!(
            "{} cannot hold the Python environment: {refusal}. `codescout py` makes `venvs` and \
             each project's directory in it with mode 0700, and uses one only while it is a real \
             directory that you own and no one else can write: `chmod 700` it if you made it, \
             else remove it",
            dir.display()
        ),
    }
}

/// Whether the one directory `dir` passes `rule` for the user `uid`.
fn verify_chain_dir(dir: &Path, rule: ChainRule, uid: Uid) -> Result<(), DirRefusal> {
    match rule {
        ChainRule::Owned => verify_owned_dir(dir, uid),
        ChainRule::Private => verify_private_dir(dir, uid),
    }
}

/// Why the environment cannot be used as it stands, when that is so: a link in the layout, a
/// directory of the chain that fails its rule, a manifest that is refused ([`read_manifest`]), or
/// a stamp key that is refused. A directory or a key that does not exist yet is not a refusal:
/// the next setup makes it.
pub(crate) fn refusal(env: &PyEnv) -> Option<String> {
    if let Err(e) = refuse_links(env) {
        return Some(format!("{e:#}"));
    }
    for (dir, rule) in env.chain() {
        if fs::symlink_metadata(&dir).is_err() {
            break;
        }
        if verify_chain_dir(&dir, rule, effective_uid()).is_err() {
            return verify_chain(env).err().map(|e| format!("{e:#}"));
        }
    }
    if let Err(e) = read_manifest(env) {
        return Some(format!("{e:#}"));
    }
    match env.key_dir.as_deref() {
        None => key_dir(env).err().map(|e| format!("{e:#}")),
        Some(dir) if fs::symlink_metadata(dir).is_ok() => {
            stamp_key::load(dir).err().map(|e| format!("{e:#}"))
        }
        Some(_) => None,
    }
}

/// Errs unless the container, resolved, is a directory directly under
/// `<state>/codescout/venvs/`. [`refuse_links`] already refuses the links that could move it;
/// this check holds whatever else the path holds.
fn check_contained(env: &PyEnv) -> Result<()> {
    let container = fs::canonicalize(&env.container)
        .with_context(|| format!("resolving {}", env.container.display()))?;
    let state = fs::canonicalize(&env.state)
        .with_context(|| format!("resolving {}", env.state.display()))?;
    let venvs = state.join("codescout").join("venvs");
    if container.parent() != Some(venvs.as_path()) {
        bail!(
            "{} resolves to {}, which is not directly under {}: `codescout py` keeps each \
             project's environment there",
            env.container.display(),
            container.display(),
            venvs.display()
        );
    }
    Ok(())
}

/// The checks and the directories a setup needs before it takes the lock: no link in the layout,
/// the state directory made, then each directory of the chain checked ([`check_chain_dir`])
/// before the next is made in it, so nothing is made in a directory that is refused.
/// `codescout`, `venvs` and the container get mode 0700 when this call makes them; one that
/// exists keeps its mode. Last, the container must be where it belongs.
fn prepare_container(env: &PyEnv) -> Result<()> {
    refuse_links(env)?;
    fs::create_dir_all(&env.state).with_context(|| format!("creating {}", env.state.display()))?;
    let uid = effective_uid();
    for (level, (dir, rule)) in env.chain().into_iter().enumerate() {
        if level > 0 {
            create_private_dir(&dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        check_chain_dir(&dir, rule, uid)?;
    }
    check_contained(env)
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
    remove_stamp(env)?;

    create_venv(env, installer)?;
    if !declared_lines(&manifest).is_empty() {
        install(env, installer, InstallTarget::Manifest)?;
    }
    fs::create_dir_all(&env.lib).with_context(|| format!("creating {}", env.lib.display()))?;
    write_atomically(&env.lib.join("codescout.py"), MODULE_TEXT.as_bytes())?;
    write_stamp(env, &manifest)
}

/// Removes the stamp, so nothing vouches for the environment until a step that finished writes it
/// again. No stamp is not an error.
fn remove_stamp(env: &PyEnv) -> Result<()> {
    match fs::remove_file(&env.stamp) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e).with_context(|| format!("removing {}", env.stamp.display())),
    }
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
            uv_command(uv, env)
                .args(["venv", "--no-config", "--no-project"])
                .arg(&env.venv),
            "`uv venv`",
        ),
        // `-I` on every Python the setup starts: `-m` would otherwise put the working directory
        // first on `sys.path`, and `PYTHONPATH` before the standard library, where a planted
        // `venv.py`, `ensurepip.py` or `pip/` would run in place of the real module.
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
            let mut cmd = uv_command(uv, env);
            cmd.args(["pip", "install", "--no-config", "--python"])
                .arg(&python);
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

/// A command for an installer step, run in the container: outside every checkout, so no
/// `.python-version`, `uv.toml` or `pyproject.toml` that a repository commits sits in its
/// directory or a parent of it. A relative manifest line then names a path in the container and
/// fails; the manifest itself is passed by its absolute path.
fn installer_command(program: &Path, env: &PyEnv) -> Command {
    let mut cmd = Command::new(program);
    cmd.current_dir(&env.container);
    cmd
}

/// The uv variables that pick the interpreter, the project, the configuration file or the
/// directory uv works in. Each is removed from every uv child.
const UV_REMOVED_VARIABLES: &[&str] = &[
    "UV_PYTHON",
    "UV_PROJECT",
    "UV_PROJECT_ENVIRONMENT",
    "UV_CONFIG_FILE",
    "UV_PYTHON_PREFERENCE",
    "UV_WORKING_DIRECTORY",
    "UV_WORKING_DIR",
];

/// [`installer_command`] for uv, with `UV_NO_CONFIG=1` and none of [`UV_REMOVED_VARIABLES`], so
/// neither the repository's uv configuration nor a uv variable of the caller picks the
/// interpreter the setup starts. The rest of the caller's environment is trusted: `PATH` picks
/// `uv` and `python3`. The callers add `--no-config` (and `--no-project` where the subcommand
/// takes it) as well.
fn uv_command(uv: &Path, env: &PyEnv) -> Command {
    let mut cmd = installer_command(uv, env);
    for name in UV_REMOVED_VARIABLES {
        cmd.env_remove(name);
    }
    cmd.env("UV_NO_CONFIG", "1");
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
/// carries the end of that output. A signal that reaches the runner meanwhile goes on to the
/// step ([`signals`]), and the step's end is then a
/// [`StoppedBySignal`](signals::StoppedBySignal) whatever its result, so
/// the setup goes no further and writes no stamp.
fn run(cmd: &mut Command, what: &str) -> Result<()> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let watch = Watch::start();
    let mut child = watch
        .spawn(|| cmd.spawn())
        .with_context(|| format!("starting {what}"))?;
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
    let (status, received) = watch
        .wait(&mut child)
        .with_context(|| format!("waiting for {what}"))?;
    if let Some(stopped) = signals::step_stopped(status, received) {
        return Err(stopped.into());
    }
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
    /// a state directory and a stamp key directory of its own outside it, so no test touches the
    /// user's state or cache.
    #[cfg(unix)]
    fn project() -> (Scratch, PyEnv) {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir_all(tmp.path().join(".git")).unwrap();
        let state = tempfile::tempdir().unwrap();
        let keys = tempfile::tempdir().unwrap();
        let env = PyEnv::resolve_with(
            tmp.path(),
            Some(state.path().to_path_buf()),
            Some(keys.path().join("py-stamp")),
        )
        .unwrap();
        (
            Scratch {
                root: tmp,
                _state: state,
                _keys: keys,
            },
            env,
        )
    }

    /// The project, state and key directories of [`project`], removed when dropped.
    #[cfg(unix)]
    struct Scratch {
        root: tempfile::TempDir,
        _state: tempfile::TempDir,
        _keys: tempfile::TempDir,
    }

    /// The environment of `start` under a state directory that is never created, for the tests
    /// that only resolve paths.
    fn at(start: &Path) -> PyEnv {
        PyEnv::resolve_with(start, Some(PathBuf::from("/nonexistent-state-zz")), None).unwrap()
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
    fn sync_creates_the_env_the_module_and_the_stamp() {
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
        assert!(
            !env.container.join(".gitignore").exists(),
            "a container outside every checkout needs no self-ignore"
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
        fs::create_dir_all(&container).unwrap();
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
        prepare_container(&env).unwrap();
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
    }

    // m-3: an install that fails (or is killed) half way can leave part of a package behind, so
    // `add` removes the stamp before it installs; the next run then rebuilds from nothing.
    // mutation: keep the stamp in place while `add` installs.
    // Windows: not run, the runner is untested there by design.
    #[cfg(unix)]
    #[test]
    fn an_add_into_a_current_environment_removes_the_stamp_before_it_installs() {
        let installer = pip_installer();
        let (_tmp, env) = project();
        sync(&env, &installer).unwrap();
        assert!(is_current(&env));

        add(&env, &installer, &[OFFLINE_FAILING_LINE.to_string()]).unwrap_err();

        assert!(!env.stamp.exists(), "no stamp vouches for a half-done add");
        assert!(!is_current(&env));
        ensure(&env, &installer).unwrap();
        assert!(is_current(&env), "the next run rebuilds");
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

    // The installer runs in the container, outside the checkout: a relative manifest line names a
    // path in the container, so a wheel in the project root is not installed (N-1's accepted
    // cost), and the installer's error names the path it looked at.
    // mutation: run the installer steps in the project root (or anywhere but the container).
    // Windows: not run, the runner is untested there by design.
    #[cfg(unix)]
    #[test]
    fn a_relative_manifest_line_resolves_against_the_container_not_the_project() {
        let installer = pip_installer();
        let (tmp, env) = project();
        let Installer::Pip(python3) = &installer else {
            unreachable!()
        };
        let wheel = build_wheel(python3, tmp.path());
        write_manifest(&env, &format!("./{wheel}\n"));

        let err = sync(&env, &installer).unwrap_err();

        let container = fs::canonicalize(&env.container).unwrap();
        assert!(
            format!("{err:#}").contains(&container.join(&wheel).display().to_string()),
            "{err:#}"
        );
        assert!(!is_current(&env));
    }

    // A uv that records its working directory: every uv step runs in the container.
    // mutation: run the installer steps in the project root.
    // Windows: not run, the runner is untested there by design.
    #[cfg(unix)]
    #[test]
    fn every_installer_step_runs_in_the_container() {
        use std::os::unix::fs::PermissionsExt;
        let (tmp, env) = project();
        let log = tmp.path().join("cwd.log");
        let uv = tmp.path().join("fake-uv");
        fs::write(
            &uv,
            format!(
                "#!/bin/sh\npwd -P >> '{}'\nif [ \"$1\" = venv ]; then\n  for a in \"$@\"; do \
                 last=\"$a\"; done\n  mkdir -p \"$last/bin\" && : > \"$last/bin/python\"\nfi\n",
                log.display()
            ),
        )
        .unwrap();
        fs::set_permissions(&uv, fs::Permissions::from_mode(0o755)).unwrap();
        write_manifest(&env, "zz-pkg\n");

        sync(&env, &Installer::Uv(uv)).unwrap();

        let container = fs::canonicalize(&env.container).unwrap();
        let cwds = fs::read_to_string(&log).unwrap();
        assert_eq!(
            cwds.lines().count(),
            2,
            "`uv venv` and `uv pip install`: {cwds}"
        );
        for cwd in cwds.lines() {
            assert_eq!(Path::new(cwd), container, "{cwds}");
        }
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
    fn a_sync_writes_nothing_into_the_checkout() {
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
        let state = tempfile::tempdir().unwrap();
        let keys = tempfile::tempdir().unwrap();
        let env = PyEnv::resolve_with(
            tmp.path(),
            Some(state.path().to_path_buf()),
            Some(keys.path().join("py-stamp")),
        )
        .unwrap();

        sync(&env, &installer).unwrap();

        assert!(is_current(&env));
        let status = git(&[
            "status",
            "--porcelain",
            "--untracked-files=all",
            "--ignored",
        ]);
        assert!(status.status.success());
        let out = String::from_utf8_lossy(&status.stdout);
        assert_eq!(out, "", "the setup wrote nothing into the checkout");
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

        let from_deep = at(&via.join("repo/packages/app/src/deep"));
        assert_eq!(from_deep.root, lock_root_for(&deep, &repo));
        assert_eq!(from_deep.root, app, "the nearest project.toml");
        let container = Path::new("/nonexistent-state-zz/codescout/venvs").join(project_key(&app));
        assert_eq!(from_deep.container, container);
        assert_eq!(from_deep.venv, container.join("env"));
        assert_eq!(from_deep.lib, container.join("lib"));
        assert_eq!(from_deep.stamp, container.join("stamp"));
        assert_eq!(
            from_deep.manifest,
            app.join(".codescout/py/requirements.txt")
        );
        assert_eq!(from_deep.legacy, app.join(".codescout/venv"));

        let from_bare = at(&via.join("repo/docs"));
        assert_eq!(from_bare.root, repo, "no project.toml: the git root");
        assert_ne!(
            from_bare.container, from_deep.container,
            "two projects, two containers"
        );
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

        let env = at(&via);

        assert_eq!(env.root, tmp_c);
    }

    // A link in a place `refuse_links` does not look (here the container field itself points
    // through one) is still caught by the containment check.
    // mutation: make `check_contained` accept any container.
    #[cfg(unix)]
    #[test]
    fn a_container_that_resolves_outside_the_venvs_directory_is_refused() {
        let (tmp, mut env) = project();
        prepare_container(&env).unwrap();
        check_contained(&env).expect("the real layout is contained");
        let outside = tempfile::tempdir().unwrap();
        let link = tmp.path().join("link");
        std::os::unix::fs::symlink(outside.path(), &link).unwrap();
        env.container = link;

        let err = check_contained(&env).unwrap_err();

        assert!(
            format!("{err:#}").contains("is not directly under"),
            "{err:#}"
        );
    }

    #[test]
    fn no_state_directory_is_an_error_and_never_a_path_in_the_checkout() {
        let tmp = tempfile::tempdir().unwrap();
        let err = PyEnv::resolve_with(tmp.path(), None, None).unwrap_err();
        assert!(
            format!("{err:#}").contains("no per-user state directory"),
            "{err:#}"
        );
    }

    // mutation: hash the path as given, not the canonical root; take more or fewer characters.
    #[test]
    fn the_project_key_is_the_sha256_prefix_of_the_canonical_root() {
        let tmp = tempfile::tempdir().unwrap();
        let real = fs::canonicalize(tmp.path()).unwrap();
        let holder = tempfile::tempdir().unwrap();
        let via = reach_through_link(holder.path(), &real);
        let expected = hex::encode(Sha256::digest(real.as_os_str().as_encoded_bytes()));

        assert_eq!(project_key(&real), expected[..16]);
        assert_eq!(
            project_key(&via),
            expected[..16],
            "a link names one container"
        );
        fs::create_dir_all(real.join("sub")).unwrap();
        assert_eq!(project_key(&real.join("sub/..")), expected[..16]);
        assert_ne!(project_key(&real.join("sub")), expected[..16]);
    }

    // mutation: let `clean` go on without the setup lock.
    // Windows: not run, the runner is untested there by design.
    #[cfg(unix)]
    #[test]
    fn clean_waits_on_the_setup_lock_and_removes_nothing_while_it_is_held() {
        let (_tmp, env) = project();
        prepare_container(&env).unwrap();
        fs::write(env.container.join("marker-zz"), "x").unwrap();
        let held = acquire_setup_lock(&env.container, Duration::from_secs(5)).unwrap();

        let err = clean_within(&env, Duration::from_millis(150)).unwrap_err();

        assert!(format!("{err:#}").contains("setup.lock"), "{err:#}");
        assert!(env.container.join("marker-zz").is_file(), "nothing removed");
        drop(held);
        assert_eq!(
            clean_within(&env, Duration::from_millis(150)).unwrap(),
            Cleaned::Removed(env.container.clone())
        );
        assert!(!env.container.exists());
        assert!(
            env.container.parent().unwrap().is_dir(),
            "the venvs directory stays"
        );
    }

    // A setup that waited for the lock while `clean` removed the container holds a lock on a file
    // that is gone; a new setup would lock a new file, and two would run at once.
    // mutation: drop the identity check after the lock is taken.
    #[cfg(unix)]
    #[test]
    fn a_setup_whose_lock_file_was_removed_while_it_waited_stops() {
        let tmp = tempfile::tempdir().unwrap();
        let container = tmp.path().join("venv");
        fs::create_dir_all(&container).unwrap();
        let held = acquire_setup_lock(&container, Duration::from_secs(5)).unwrap();

        let err = std::thread::scope(|scope| {
            let waiter = scope.spawn(|| acquire_setup_lock(&container, Duration::from_secs(5)));
            std::thread::sleep(Duration::from_millis(200));
            fs::remove_file(container.join("setup.lock")).unwrap();
            drop(held);
            match waiter.join().unwrap() {
                Ok(_) => panic!("the waiter locked a file that is gone"),
                Err(e) => e,
            }
        });

        assert!(format!("{err:#}").contains("was removed"), "{err:#}");
    }

    // m-5: the runner decides `-P` from the version the environment's `pyvenv.cfg` names.
    // mutation: read only `version` (uv writes `version_info`); take the patch number as minor.
    #[test]
    fn the_python_version_is_read_from_either_installers_pyvenv_cfg() {
        let venv = "home = /usr/bin\ninclude-system-site-packages = false\nversion = 3.14.10\n";
        let uv = "home = /usr/bin\nimplementation = CPython\nuv = 0.9.18\nversion_info = 3.10.2\n";
        assert_eq!(parse_venv_version(venv), Some((3, 14)));
        assert_eq!(parse_venv_version(uv), Some((3, 10)));
        assert_eq!(
            parse_venv_version("version_info = 3.13.0rc1\n"),
            Some((3, 13))
        );
        assert_eq!(parse_venv_version("home = /usr/bin\n"), None);
        assert_eq!(parse_venv_version("version = three\n"), None);
    }
    // m-a: a manifest line that makes pip or uv read another file's lines is refused. Each refused
    // form was run against uv 0.9.18 and pip 26.2.2 (`--dry-run`, an included file that does not
    // parse): each one read the included file, in at least one of the two.
    // mutation: refuse only `-r`; drop the long forms, the attached forms or the abbreviations;
    // judge only the first token of an options line; split lines on `\n` alone; drop the BOM
    // decoding.
    #[test]
    fn every_spelling_of_an_include_line_is_refused_with_its_line_number() {
        let refused: &[(&str, &[u8], usize)] = &[
            ("-r <file>", b"-r extra.txt\n", 1),
            ("-r<file>", b"-rextra.txt\n", 1),
            ("-r=<file>", b"-r=extra.txt\n", 1),
            ("-r<tab><file>", b"-r\textra.txt\n", 1),
            ("--requirement <file>", b"--requirement extra.txt\n", 1),
            ("--requirement=<file>", b"--requirement=extra.txt\n", 1),
            ("-c <file>", b"-c extra.txt\n", 1),
            ("-c<file>", b"-cextra.txt\n", 1),
            ("-c=<file>", b"-c=extra.txt\n", 1),
            ("--constraint <file>", b"--constraint extra.txt\n", 1),
            ("--constraint=<file>", b"--constraint=extra.txt\n", 1),
            // pip takes an unambiguous prefix of a long option.
            ("--requireme <file>", b"--requireme extra.txt\n", 1),
            ("--cons <file>", b"--cons extra.txt\n", 1),
            // An options line reads every option on it.
            ("--no-index -r <file>", b"--no-index -r extra.txt\n", 1),
            (
                "--pre --requirement=<file>",
                b"--pre --requirement=extra.txt\n",
                1,
            ),
            ("--pre \"-r\" <file>", b"--pre \"-r\" extra.txt\n", 1),
            ("--pre '-'r <file>", b"--pre '-'r extra.txt\n", 1),
            ("-r <file>#x", b"--no-index -r extra.txt#x\n", 1),
            // pip joins a line that ends in `\` with the next.
            ("-\\ then r <file>", b"-\\\nr extra.txt\n", 1),
            ("--no-index \\ then -r", b"--no-index \\\n-r extra.txt\n", 1),
            ("-r <file> # comment", b"-r extra.txt # c\n", 1),
            ("indented", b"  \t-r extra.txt  \n", 1),
            ("CRLF", b"-r extra.txt\r\n", 1),
            ("no final newline", b"-r extra.txt", 1),
            // pip splits lines as Python's `str.splitlines` does.
            ("after a CR", b"six\r-r extra.txt\n", 2),
            ("after a form feed", b"six\x0c-r extra.txt\n", 2),
            ("after a vertical tab", b"six\x0b-r extra.txt\n", 2),
            ("after a file separator", b"six\x1c-r extra.txt\n", 2),
            ("after a NEL", "six\u{85}-r extra.txt\n".as_bytes(), 2),
            (
                "after a line separator",
                "six\u{2028}-r extra.txt\n".as_bytes(),
                2,
            ),
            // pip's `strip` takes these as whitespace too.
            (
                "after a no-break space",
                "\u{a0}-r extra.txt\n".as_bytes(),
                1,
            ),
            ("after a unit separator", b"\x1f-r extra.txt\n", 1),
            ("UTF-8 BOM", b"\xef\xbb\xbf-r extra.txt\n", 1),
        ];
        for (form, manifest, line) in refused {
            let reason = manifest_refusal(manifest)
                .unwrap_or_else(|| panic!("{form}: {manifest:?} was not refused"));
            assert!(
                reason.contains(&format!("line {line}:")),
                "{form}: {reason}"
            );
            assert!(reason.contains("cannot include files"), "{form}: {reason}");
            assert!(
                reason.contains(".codescout/py/requirements.txt` itself"),
                "{form}: names the remedy: {reason}"
            );
        }
        let second = manifest_refusal(b"six\n-r extra.txt  # more\n").unwrap();
        assert!(
            second.contains("line 2: `-r extra.txt`"),
            "the line number and the judged text: {second}"
        );
        let after_comment = manifest_refusal(b"# c \\\n-r extra.txt\n").unwrap();
        assert!(
            after_comment.contains("line 2: `-r extra.txt`"),
            "a comment that ends in `\\` does not continue: {after_comment}"
        );
        let joined = manifest_refusal(b"six\n--no-index \\\n-r extra.txt\n").unwrap();
        assert!(
            joined.contains("line 2: `--no-index -r extra.txt`"),
            "a joined line is named by its first line: {joined}"
        );
        // UTF-16 and UTF-32 with a BOM: uv and pip decode UTF-16, pip UTF-32.
        let utf16le: Vec<u8> = [0xff, 0xfe]
            .into_iter()
            .chain("-r extra.txt\n".encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        let utf16be: Vec<u8> = [0xfe, 0xff]
            .into_iter()
            .chain("-r extra.txt\n".encode_utf16().flat_map(u16::to_be_bytes))
            .collect();
        let utf32le: Vec<u8> = [0xff, 0xfe, 0, 0]
            .into_iter()
            .chain(
                "-r extra.txt\n"
                    .chars()
                    .flat_map(|c| (c as u32).to_le_bytes()),
            )
            .collect();
        let utf32be: Vec<u8> = [0, 0, 0xfe, 0xff]
            .into_iter()
            .chain(
                "-r extra.txt\n"
                    .chars()
                    .flat_map(|c| (c as u32).to_be_bytes()),
            )
            .collect();
        for (form, manifest) in [
            ("UTF-16LE", utf16le),
            ("UTF-16BE", utf16be),
            ("UTF-32LE", utf32le),
            ("UTF-32BE", utf32be),
        ] {
            assert!(
                manifest_refusal(&manifest).is_some_and(|r| r.contains("line 1:")),
                "{form} was not refused"
            );
        }
    }

    // pip decodes a manifest by the encoding its first two lines declare (PEP 263), which can hide
    // an `-r` from a check that reads the bytes as UTF-8: under `# coding=utf-7`, pip 26.2.2 read
    // the file that `+AC0-r extra.txt` names. Such a declaration is refused unless it names an
    // encoding in which every ASCII character is its own byte.
    // mutation: ignore the declaration; refuse `utf-8` too.
    #[test]
    fn a_manifest_that_declares_an_encoding_other_than_utf_8_or_latin_1_is_refused() {
        let mut hidden = b"# -*- coding: utf-16-le -*-\n".to_vec();
        hidden.extend("\n-r extra.txt\n".encode_utf16().flat_map(u16::to_le_bytes));
        for manifest in [hidden, b"six\n# coding=utf-7\n+AC0-r extra.txt\n".to_vec()] {
            let reason = manifest_refusal(&manifest)
                .unwrap_or_else(|| panic!("{manifest:?} was not refused"));
            assert!(reason.contains("declares the encoding"), "{reason}");
        }
        for fine in [
            &b"# -*- coding: utf-8 -*-\nsix\n"[..],
            b"# vim: set fileencoding=UTF_8 :\nsix\n",
            b"# coding: latin-1\nsix\n",
            b"# coding: ascii\nsix\n",
            b"six\nrich\n# coding: utf-16\n",
        ] {
            assert_eq!(manifest_refusal(fine), None, "{fine:?}");
        }
    }

    // Lines that read no other file: requirements, comments, blank lines and the other options.
    // mutation: refuse every line that starts with `-`; take `--requirements` (uv's command-line
    // spelling, which neither reads in a manifest) for `--requirement`.
    #[test]
    fn requirements_comments_blank_lines_and_other_options_are_not_refused() {
        let manifest = "\
# the packages the scripts need
\n\
   \n\
requests==2.32.3\n\
rich>=13  # a comment\n\
six -r extra.txt\n\
# -r extra.txt\n\
  # -c extra.txt\n\
--no-index # -r extra.txt\n\
--index-url https://example.invalid/simple\n\
--extra-index-url https://example.invalid/extra\n\
-i https://example.invalid/simple\n\
--pre\n\
--prefer-binary\n\
--only-binary :all:\n\
--require-hashes\n\
--requirements extra.txt\n\
--constraints extra.txt\n\
-e ./pkg\n\
-f ./wheels\n\
--find-links ./wheels\n\
-R extra.txt\n\
--REQUIREMENT extra.txt\n\
\"-r\" extra.txt\n\
\u{feff}-r extra.txt\n\
";
        assert_eq!(manifest_refusal(manifest.as_bytes()), None);
        assert_eq!(manifest_refusal(b""), None);
    }
    // F1 (re-review I-1): pip decodes a manifest that declares Latin-1 as Latin-1, where `0x85` is a
    // line break (NEL) and `0xA0` whitespace (NBSP); pip 26.2.2 read the included file in each of
    // these. The check must judge the text pip reads, not a lossy UTF-8 reading of the bytes.
    // mutation: judge a declared manifest by a lossy UTF-8 reading again; judge only the declared
    // decoding and not uv's UTF-8 one.
    #[test]
    fn a_manifest_that_declares_latin_1_is_judged_as_latin_1() {
        for (manifest, line) in [
            (&b"# -*- coding: latin-1 -*-\n\xa0-r extra.txt\n"[..], 2),
            (b"# -*- coding: latin-1 -*-\nsix\x85-r extra.txt\n", 3),
            (b"# coding: iso-8859-1\n\xa0-r extra.txt\n", 2),
            (b"#!x\n# coding: latin-1\n\xa0-r extra.txt\n", 3),
        ] {
            let reason = manifest_refusal(manifest)
                .unwrap_or_else(|| panic!("{manifest:?} was not refused"));
            assert!(
                reason.contains(&format!("line {line}:"))
                    && reason.contains("cannot include files"),
                "{manifest:?}: {reason}"
            );
        }
        // uv ignores the declaration and reads UTF-8: a line that UTF-8 shows is judged too.
        let reason = manifest_refusal("# coding: latin-1\n\u{a0}-r extra.txt\n".as_bytes());
        assert!(reason.is_some_and(|r| r.contains("line 2:")));
    }

    // With no BOM and no declaration, pip tries UTF-8 and then the locale's encoding, which the
    // runner cannot know: under EUC-JP `\xa1\xa1` is U+3000, which `strip` removes, so
    // `\xa1\xa1-r extra.txt` would read the file. Such a manifest is refused whatever it holds.
    // mutation: judge it as Latin-1 only (misses the EUC-JP case); judge it by a lossy UTF-8
    // reading.
    #[test]
    fn an_undeclared_manifest_that_is_not_utf_8_is_refused() {
        for manifest in [
            &b"\xa0-r extra.txt\n"[..],
            b"\xa1\xa1-r extra.txt\n",
            b"six\n# caf\xe9\n",
            b"\xef\xbb\xbfsix\n\xff\n",
        ] {
            let reason = manifest_refusal(manifest)
                .unwrap_or_else(|| panic!("{manifest:?} was not refused"));
            assert!(reason.contains("is not UTF-8"), "{manifest:?}: {reason}");
        }
    }

    // No false refusal: accented comments in UTF-8, or in Latin-1 under a declaration, with
    // ordinary pins.
    // mutation: refuse every manifest with a byte above 0x7F.
    #[test]
    fn accented_comments_in_utf_8_or_declared_latin_1_are_not_refused() {
        let utf8 = "# les paquets du caf\u{e9}, \u{c5}sa et \u{e0} faire\nrequests==2.32.3\nrich>=13  # \u{e9}t\u{e9}\n";
        assert_eq!(manifest_refusal(utf8.as_bytes()), None);
        assert_eq!(
            manifest_refusal(
                b"# -*- coding: latin-1 -*-\n# caf\xe9 \xe0 faire\nrequests==2.32.3\n"
            ),
            None
        );
        assert_eq!(
            manifest_refusal("\u{feff}# caf\u{e9}\nsix\n".as_bytes()),
            None
        );
    }

    // A state directory that does not exist yet, under a linked parent (`~/.local` linked by a
    // dotfile manager, `state` not made yet), resolves through the parent's link.
    // mutation: return a missing `state` as given; resolve only a `state` that exists.
    #[cfg(unix)]
    #[test]
    fn a_state_directory_not_made_yet_resolves_through_its_linked_parent() {
        let target = tempfile::tempdir().unwrap();
        let holder = tempfile::tempdir().unwrap();
        let link = holder.path().join("local");
        std::os::unix::fs::symlink(target.path(), &link).unwrap();
        let real = fs::canonicalize(target.path()).unwrap();

        assert_eq!(
            resolve_state(&link.join("state")).unwrap(),
            real.join("state")
        );
        assert_eq!(
            resolve_state(&link.join("state/deeper")).unwrap(),
            real.join("state/deeper")
        );
        let dangling = holder.path().join("dangling");
        std::os::unix::fs::symlink(holder.path().join("gone"), &dangling).unwrap();
        let err = resolve_state(&dangling.join("state")).unwrap_err();
        assert!(format!("{err:#}").contains("points to nothing"), "{err:#}");
    }
    // m-new-2: a dangling link above the state directory is named as the link it is, with what it
    // points to, not as "the state directory".
    // mutation: name the parent as the state directory again; leave the target out.
    #[cfg(unix)]
    #[test]
    fn a_dangling_link_above_the_state_directory_is_named_with_its_target() {
        let holder = tempfile::tempdir().unwrap();
        let link = holder.path().join("local");
        let target = holder.path().join("gone");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let state = link.join("state");

        let parent = format!("{:#}", resolve_state(&state).unwrap_err());
        let itself = format!("{:#}", resolve_state(&link).unwrap_err());

        let (link, target, state) = (
            link.display().to_string(),
            target.display().to_string(),
            state.display().to_string(),
        );
        assert!(
            parent.contains(&format!(
                "{link}, a parent of the state directory {state}, is a symbolic link that points to nothing (its target {target} does not resolve)"
            )),
            "{parent}"
        );
        assert!(
            !parent.contains(&format!("the state directory {link} ")),
            "{parent}"
        );
        assert!(
            itself.contains(&format!(
                "the state directory {link} is a symbolic link that points to nothing (its target {target} does not resolve)"
            )),
            "{itself}"
        );
    }

    // I-2: `venvs` and the container are private; `<state>` and `<state>/codescout` are shared
    // with the MCP server and need only be real directories this user owns.
    // mutation: give `venvs` or the container the `Owned` rule; give `codescout` the `Private`
    // rule.
    #[test]
    fn the_chain_is_the_state_directory_down_to_the_container_with_its_rules() {
        let env = at(Path::new("/nonexistent-project-zz"));
        let state = PathBuf::from("/nonexistent-state-zz");
        assert_eq!(
            env.chain(),
            [
                (state.clone(), ChainRule::Owned),
                (state.join("codescout"), ChainRule::Owned),
                (state.join("codescout/venvs"), ChainRule::Private),
                (env.container.clone(), ChainRule::Private),
            ]
        );
    }

    // The owner check, which a test that is not root cannot reach end to end: a directory this
    // user did not make. `uid` here is a user that is not this one.
    // mutation: skip the owner check on `venvs` (the `Private` rule) or on `codescout` (the
    // `Owned` rule).
    #[cfg(unix)]
    #[test]
    fn a_chain_directory_owned_by_another_user_is_refused_by_either_rule() {
        let (_tmp, env) = project();
        prepare_container(&env).unwrap();
        let other = effective_uid().wrapping_add(1);
        for (dir, rule) in env.chain() {
            assert!(matches!(
                verify_chain_dir(&dir, rule, other),
                Err(DirRefusal::ForeignOwner { .. })
            ));
            assert_eq!(verify_chain_dir(&dir, rule, effective_uid()), Ok(()));
        }
        let err = verify_chain_as(&env, other).unwrap_err();
        assert!(format!("{err:#}").contains("owned by uid"), "{err:#}");
    }

    // mutation: apply the mode check of the `Private` rule to `Owned` directories, or drop it from
    // `Private` ones.
    #[cfg(unix)]
    #[test]
    fn only_the_private_rule_refuses_a_directory_its_group_can_write() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o775)).unwrap();
        let me = effective_uid();
        assert_eq!(verify_chain_dir(dir.path(), ChainRule::Owned, me), Ok(()));
        assert_eq!(
            verify_chain_dir(dir.path(), ChainRule::Private, me),
            Err(DirRefusal::GroupOrOtherWritable { mode: 0o775 })
        );
    }

    // m-c: what `status` says about an environment that is not current.
    // mutation: report a refusal for a chain directory or a key directory that does not exist
    // yet; report none for a refused one.
    #[cfg(unix)]
    #[test]
    fn a_refusal_names_a_refused_directory_and_never_a_missing_one() {
        use std::os::unix::fs::PermissionsExt;
        let (_tmp, env) = project();
        assert_eq!(refusal(&env), None, "nothing exists yet");
        prepare_container(&env).unwrap();
        assert_eq!(refusal(&env), None, "a chain with no key yet");
        let venvs = env.container.parent().unwrap().to_path_buf();
        fs::set_permissions(&venvs, fs::Permissions::from_mode(0o770)).unwrap();
        let reason = refusal(&env).expect("a group-writable venvs is refused");
        assert!(reason.contains(&venvs.display().to_string()), "{reason}");
        assert!(reason.contains("chmod 700"), "{reason}");
        fs::set_permissions(&venvs, fs::Permissions::from_mode(0o700)).unwrap();

        let key_dir = env.key_dir.clone().unwrap();
        stamp_key::load_or_create(&key_dir).unwrap();
        fs::set_permissions(&key_dir, fs::Permissions::from_mode(0o777)).unwrap();
        let reason = refusal(&env).expect("a refused key directory is refused");
        assert!(reason.contains("stamp key"), "{reason}");
        fs::set_permissions(&key_dir, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(refusal(&env), None);
    }

    /// Runs [`lock_setup`] in a thread while this thread holds the setup lock, calls `change` once
    /// the waiter has had time to pass [`prepare_container`] and block on the lock, then releases
    /// the lock and returns what the waiter got. A `change` the waiter's own checks would refuse
    /// before it blocked is refused either way; only the check after the lock sees one made
    /// during the wait.
    #[cfg(unix)]
    fn lock_setup_across(env: &PyEnv, change: impl FnOnce()) -> Result<()> {
        prepare_container(env).unwrap();
        let held = acquire_setup_lock(&env.container, Duration::from_secs(5)).unwrap();
        std::thread::scope(|scope| {
            let waiter = scope.spawn(|| lock_setup(env, Duration::from_secs(10)).map(drop));
            std::thread::sleep(Duration::from_millis(300));
            assert!(!waiter.is_finished(), "the waiter is blocked on the lock");
            change();
            drop(held);
            waiter.join().unwrap()
        })
    }

    // m-b: a link put into the layout while a setup waits for the lock.
    // mutation: drop the `refuse_links` call after the lock in `lock_setup`.
    #[cfg(unix)]
    #[test]
    fn a_link_put_in_place_while_a_setup_waits_for_the_lock_is_refused() {
        let (_tmp, env) = project();
        let victim = tempfile::tempdir().unwrap();

        let err = lock_setup_across(&env, || {
            std::os::unix::fs::symlink(victim.path(), &env.lib).unwrap();
        })
        .unwrap_err();

        assert!(format!("{err:#}").contains("is a symbolic link"), "{err:#}");
        assert!(
            format!("{err:#}").contains(&env.lib.display().to_string()),
            "{err:#}"
        );
    }

    // m-b: a private directory opened to others while a setup waits for the lock.
    // mutation: drop the `verify_chain` call after the lock in `lock_setup`.
    #[cfg(unix)]
    #[test]
    fn a_venvs_directory_opened_to_others_while_a_setup_waits_for_the_lock_is_refused() {
        use std::os::unix::fs::PermissionsExt;
        let (_tmp, env) = project();
        let venvs = env.container.parent().unwrap().to_path_buf();

        let err = lock_setup_across(&env, || {
            fs::set_permissions(&venvs, fs::Permissions::from_mode(0o770)).unwrap();
        })
        .unwrap_err();

        assert!(
            format!("{err:#}").contains("writable by group or other"),
            "{err:#}"
        );
        assert!(
            format!("{err:#}").contains(&venvs.display().to_string()),
            "{err:#}"
        );
    }

    #[test]
    fn the_setup_lock_timeout_says_a_setup_is_running_and_never_advises_removing_the_file() {
        let tmp = tempfile::tempdir().unwrap();
        let container = tmp.path().join("venv");
        fs::create_dir_all(&container).unwrap();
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

        let env = at(&link);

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

        let plain = at(&deep);
        let dotted = at(&repo.join("docs/../packages/app/src/./deep/../deep"));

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
        assert_eq!(at(&missing).root, missing);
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
        assert_eq!(after.venv, env.container, "`venv` names the container");
        assert_eq!(after.legacy_venv, None);

        fs::create_dir_all(env.legacy.join("env")).unwrap();
        assert_eq!(
            status(&env, Some(&installer)).legacy_venv,
            Some(env.legacy.clone())
        );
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
