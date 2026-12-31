//! Path security: read deny-list and write sandboxing.
//!
//! # Permission Model
//!
//! The model is intentionally asymmetric:
//!
//! - **Reads** are allowed anywhere on disk *except* a built-in deny-list of
//!   sensitive credential paths (`~/.ssh`, `~/.aws`, `~/.gnupg`, etc.) plus
//!   Use [`validate_read_path`].
//!
//! - **Writes** are restricted to the active project root by default. The
//!   caller may extend this with `extra_write_roots` in [`PathSecurityConfig`],
//!   but the deny-list always applies first — `extra_write_roots` cannot unlock
//!   credential paths. Use [`validate_write_path`].
//!
//! # Write Validation Flow
//!
//! [`validate_write_path`] runs three sequential checks:
//!
//! 1. **Null/empty rejection** — malformed paths fail immediately.
//! 2. **Deny-list** — checked before the root boundary so it cannot be
//!    bypassed by configuration.
//! 3. **Workspace boundary** — the path's parent directory is canonicalized
//!    (not the target file, which may not exist yet) and checked against
//!    `project_root` and each `extra_write_roots` entry. This catches
//!    symlink escapes.
//!
//! # Agent Safety
//!
//! Violations return a hard [`anyhow::Error`] carrying a corrective message
//! (e.g. "outside the project root … re-run the call with that handle as path"). The MCP layer
//! surfaces this as `isError: true` — a path/security-boundary violation is a
//! **fatal** tool error. This is a deliberate exception to the general
//! "input-driven failure → RecoverableError" convention. A boundary breach
//! fails loudly and can interrupt sibling parallel calls. The hard-fail behavior is
//! pinned by `validate_write_path_still_bails_outside_naming_the_ack_handle`.

use anyhow::{bail, Result};
use regex::Regex;
use std::path::{Component, Path, PathBuf};

/// Paths that are always denied for read access (expanded from `~`).
#[cfg(target_os = "linux")]
const DEFAULT_DENIED_EXACT: &[&str] = &["/etc/shadow", "/etc/gshadow"];

#[cfg(target_os = "macos")]
const DEFAULT_DENIED_EXACT: &[&str] = &["/etc/master.passwd"];

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
const DEFAULT_DENIED_EXACT: &[&str] = &[];

// ---------------------------------------------------------------------------
// Public config type
// ---------------------------------------------------------------------------

/// Security profile controlling how strict path and command validation is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SecurityProfile {
    /// Standard sandbox: deny-lists, write boundaries, dangerous command checks.
    #[default]
    Default,
    /// Unrestricted: all path and command gates are disabled.
    /// For system-administration projects that need full filesystem access.
    Root,
}

/// How hard the `run_command` speed-bump gates push back on a command.
///
/// Covers three gates: the built-in dangerous-command patterns (`rm -r`, `git reset --hard`,
/// `dd if=` …), the shell-access-to-source-files block and the IL-3 pipe refusal. None is a
/// security boundary in the sandbox sense: the first two answer with a refusal the caller clears by
/// retrying with `acknowledge_risk`, the third by running the command bare, and a model that works
/// well pays one extra call for every hit.
///
/// The variable is read ONCE, at the edge (`ServerEnv::from_env`), and handed inward as data.
/// `Default` is `Strict` on purpose: it is what a struct built without the edge — every test
/// config, `PathSecurityConfig::default()` — means. The permissive default belongs to the
/// edge, not to the type, so no code path reaches `Permissive` by forgetting to say anything.
///
/// Not covered, deliberately: the commit-message backtick gate and the `pgrep -f` wait-loop gate.
/// Each stops a command that does not do what its author meant. (The pipe refusal joined the
/// covered gates by operator ruling of 2026-11-22.)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GuardMode {
    /// Skip the built-in dangerous-command patterns, the source-file shell block and the IL-3 pipe
    /// refusal.
    Permissive,
    /// Refuse and ask for acknowledgement, as every release before this switch did.
    #[default]
    Strict,
}

impl GuardMode {
    /// The environment variable that selects the mode.
    pub const ENV_VAR: &'static str = "CODESCOUT_GUARDS";

    /// Resolve the raw value of [`Self::ENV_VAR`]. A pure function so tests need no `set_var`.
    ///
    /// Unset, empty and `permissive` mean `Permissive`. `strict` means `Strict`. Any other
    /// value is `Strict`: someone who typed a value meant to ask for something, and a typo
    /// must fail toward the gate, never away from it.
    pub fn from_env_value(raw: Option<&str>) -> Self {
        match raw.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
            None | Some("") | Some("permissive") => Self::Permissive,
            Some("strict") => Self::Strict,
            Some(other) => {
                tracing::warn!(
                    "{}={other:?} is not 'permissive' or 'strict'; using strict",
                    Self::ENV_VAR
                );
                Self::Strict
            }
        }
    }

    /// Read the process environment. Call at the edge only.
    pub fn from_process_env() -> Self {
        Self::from_env_value(std::env::var(Self::ENV_VAR).ok().as_deref())
    }
}

/// Security configuration for path validation.
#[derive(Debug, Clone)]
pub struct PathSecurityConfig {
    /// Security profile: `Default` (sandboxed) or `Root` (unrestricted).
    pub profile: SecurityProfile,
    /// How hard the dangerous-command, source-file shell and IL-3 pipe gates push back. See [`GuardMode`].
    pub guard_mode: GuardMode,
    /// Additional directories where writes are allowed (beyond project root).
    pub extra_write_roots: Vec<PathBuf>,
    /// Shell command mode: "unrestricted", "warn" (default), "disabled"
    pub shell_command_mode: String,
    /// Enable file write tools (default: true)
    pub file_write_enabled: bool,
    /// Enable semantic search and indexing tools (default: true)
    pub indexing_enabled: bool,
    /// Read-only library paths (registered via LibraryRegistry).
    pub library_paths: Vec<PathBuf>,
    /// Additional regex patterns to flag as dangerous commands.
    pub shell_dangerous_patterns: Vec<String>,
    /// Approx raw source-byte threshold above which `codescout index` requires confirmation.
    pub max_index_bytes: u64,
    /// Why writes are blocked, when they are — so the refusal can STATE a cause
    /// instead of guessing between two, and can name the project it is about.
    ///
    /// `None` when writes are enabled, and also when the config was built by a
    /// path that has no project root to name (`SecuritySection::to_path_security_config`,
    /// `Default`): the refusal then falls back to its original wording rather
    /// than asserting a cause it does not know.
    /// docs/issues/archive/2026-08-26-workspace-read-only-flips-mid-session.md
    pub write_block: Option<WriteBlock>,
}

/// Why file writes are refused, and for which project.
///
/// Exists because one message served two unrelated causes with opposite
/// remedies, and hedged between them: *"If this project was activated in
/// read-only mode…"*. A refusal that guesses at its own cause reads as
/// speculative, so the natural response is to doubt the path or the tool rather
/// than the workspace state — which is exactly what happened across four
/// occurrences before anyone suspected the activation.
///
/// `root` is the load-bearing half. The failure mode this was built for is a
/// caller's `default_workspace_root` being reassigned out from under it by
/// something else sharing the process, so the single most useful fact is WHICH
/// project answered: a session that believes it is working in `codescout` and
/// reads `writes are disabled for /home/…/some-other-repo` has its diagnosis in
/// one line, with no `workspace(action="status")` round trip.
#[derive(Debug, Clone)]
pub struct WriteBlock {
    /// The project the refusal is about — not necessarily the one the caller
    /// thinks is active.
    pub root: PathBuf,
    pub cause: WriteBlockCause,
}

/// The two ways writes end up off. They need different remedies, which is the
/// whole reason for distinguishing them: suggesting a re-activation to
/// someone whose project config disables writes is wrong advice that costs a
/// call and teaches the wrong lesson.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteBlockCause {
    /// `security.file_write_enabled = false` in project config. Durable, and
    /// re-activating writable does NOT clear it.
    ConfiguredOff,
    /// The project was marked read-only. `peer-serve --read-only` does that
    /// (`peer::server::build_server_for_with_env`); `activate` always makes a
    /// project read-write, so a re-activation lifts it.
    ActivatedReadOnly,
}

impl WriteBlockCause {
    /// The precedence rule, as a pure function.
    ///
    /// Extracted deliberately: inside `project_security_config` it would need a
    /// fully-built `ActiveProject` to exercise, and an untested precedence here
    /// does not fail loudly — it ships confident, actionable, WRONG advice
    /// ("re-activate writable") to someone whose project config turns writes
    /// off, where that call will succeed and change nothing.
    ///
    /// Config wins over activation state because their remedies differ and only
    /// one of them is durable.
    pub fn classify(config_allows_writes: bool, read_only: bool) -> Option<Self> {
        if !config_allows_writes {
            Some(Self::ConfiguredOff)
        } else if read_only {
            Some(Self::ActivatedReadOnly)
        } else {
            None
        }
    }
}

impl Default for PathSecurityConfig {
    fn default() -> Self {
        Self {
            profile: SecurityProfile::Default,
            guard_mode: GuardMode::Strict,
            extra_write_roots: Vec::new(),
            shell_command_mode: "warn".into(),
            file_write_enabled: true,
            indexing_enabled: true,
            library_paths: Vec::new(),
            shell_dangerous_patterns: Vec::new(),
            max_index_bytes: 500 * 1024 * 1024,
            write_block: None,
        }
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// The home directory for security decisions: `$HOME` when it is an absolute path, else the
/// account's home (`platform::resolved_home_dir`). Never `None` merely because `$HOME` is unset,
/// empty or relative: those used to switch the `$HOME` breadth guard off and empty the `~`
/// entries of the deny list.
fn home_dir() -> Option<PathBuf> {
    crate::platform::resolved_home_dir()
}

/// Every home directory whose contents the guards protect: the resolved one (`$HOME` when it is
/// an absolute path, else the account's) and the account's own. They differ when `$HOME` names
/// some other directory (a sandbox, a CI job, a typo), which must not leave the account's real
/// home unprotected (`F2e`/`F2f` in
/// `docs/issues/2026-10-17-write-allowlist-home-and-tmpdir-gaps.md`).
fn protected_homes() -> Vec<PathBuf> {
    protected_homes_from(crate::platform::account_home_dir)
}

/// `protected_homes` with the account lookup supplied: the seam that lets a test prove the
/// ambient wiring includes the ACCOUNT's home on every host, not only on one whose uid has a
/// passwd entry. `$HOME` is still read from the process, fresh, on every call.
fn protected_homes_from(account: impl FnOnce() -> Option<PathBuf>) -> Vec<PathBuf> {
    protected_homes_of(home_dir(), account())
}

/// `protected_homes` over explicit inputs: `resolved` first, then `account`; for each, the home
/// as it was given AND its canonical form (`canonicalize_through_existing_ancestor`, so a missing
/// home behind a symlinked ancestor is still seen below its real parent), exact duplicates dropped.
///
/// Both spellings are kept on purpose. The canonical one is what breadth checks and resolved
/// targets compare against (`canonical_homes` collapses the list back to it). The spelling as
/// given is what a target that cannot be resolved stays in: with `HOME` a symlink and `~/.aws`
/// missing, `<link>/.aws/credentials` never becomes `<real>/.aws/credentials`, and only a deny entry
/// expanded against `<link>` matches it. Canonical-only made the read side refuse less than before
/// (probe C2e of the review).
fn protected_homes_of(resolved: Option<PathBuf>, account: Option<PathBuf>) -> Vec<PathBuf> {
    let mut homes: Vec<PathBuf> = Vec::new();
    for home in resolved.into_iter().chain(account) {
        let canonical = canonicalize_through_existing_ancestor(&home);
        for spelling in [home, canonical] {
            if !homes.contains(&spelling) {
                homes.push(spelling);
            }
        }
    }
    homes
}

/// `homes` in canonical form (`canonicalize_through_existing_ancestor`), duplicates dropped (the
/// two spellings `protected_homes_of` keeps collapse onto one). Idempotent, so it is safe to apply
/// to raw homes a test injects.
fn canonical_homes(homes: &[PathBuf]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for home in homes {
        let canonical = canonicalize_through_existing_ancestor(home);
        if !out.contains(&canonical) {
            out.push(canonical);
        }
    }
    out
}

/// Expand a leading `~` against each of `homes`; a pattern without one expands to itself.
fn expand_home_all(pattern: &str, homes: &[PathBuf]) -> Vec<PathBuf> {
    if let Some(rest) = pattern.strip_prefix("~/") {
        homes.iter().map(|h| h.join(rest)).collect()
    } else if pattern == "~" {
        homes.to_vec()
    } else {
        vec![PathBuf::from(pattern)]
    }
}

/// The deny list with the protected homes and the entry resolver supplied. A caller that compares
/// a path resolved one way against entries resolved another can be walked around: behind a
/// symlinked `$HOME` a missing entry kept literal never matches a target resolved through its
/// existing ancestors, and an entry that is itself a symlink resolves away from its own name. The
/// write classifier therefore asks for more than one resolver (see `classify_write_path_in`); this
/// function does not choose for it.
///
/// A `~` entry is expanded against EVERY home (`expand_home_all`): protecting only `$HOME` left
/// the account's real home unprotected whenever `$HOME` named something else.
fn denied_paths_with(homes: &[PathBuf], resolve: fn(&Path) -> PathBuf) -> Vec<PathBuf> {
    let mut denied = Vec::new();
    for p in crate::platform::denied_read_prefixes()
        .iter()
        .chain(DEFAULT_DENIED_EXACT.iter())
    {
        for expanded in expand_home_all(p, homes) {
            denied.push(resolve(&expanded));
        }
    }
    // Windows-specific system paths
    #[cfg(windows)]
    {
        if let Ok(sysroot) = std::env::var("SYSTEMROOT") {
            let p = PathBuf::from(&sysroot).join("System32").join("config");
            denied.push(resolve(&p));
        }
    }
    denied
}

/// Check if `resolved` falls under any denied path.
fn is_denied(resolved: &Path, denied: &[PathBuf]) -> bool {
    // On Windows, `fs::canonicalize` yields extended-length (`\\?\C:\...`) paths
    // while a not-yet-existing input stays plain. `Path::starts_with` is
    // component-wise and treats `\\?\` as a distinct leading component, so a plain
    // input never `starts_with` a verbatim deny prefix even when they denote the
    // same location — a silent deny-list bypass. Normalise both sides to the same
    // form before comparing. No-op off Windows and on already-plain paths.
    fn normalize(p: &Path) -> PathBuf {
        #[cfg(windows)]
        {
            if let Some(s) = p.to_str() {
                if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
                    return PathBuf::from(format!(r"\\{rest}"));
                }
                if let Some(rest) = s.strip_prefix(r"\\?\") {
                    return PathBuf::from(rest);
                }
            }
        }
        p.to_path_buf()
    }
    let resolved = normalize(resolved);
    denied.iter().any(|d| {
        let d = normalize(d);
        resolved.starts_with(&d) || resolved == d
    })
}

/// Best-effort canonicalization: use `fs::canonicalize` when the path exists
/// and is accessible, otherwise return the path as-is.
///
/// This deliberately swallows all errors (not just NotFound) because it's used
/// for write targets that may not exist yet and for paths where the user may
/// lack read permission on intermediate directories.
fn best_effort_canonicalize(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Canonicalize a write target: the file may not exist yet, so its parent is resolved through
/// its deepest EXISTING ancestor (`canonicalize_through_existing_ancestor`) and the file name is
/// appended unresolved.
fn canonicalize_write_target(path: &Path) -> PathBuf {
    if let (Some(parent), Some(name)) = (path.parent(), path.file_name()) {
        return canonicalize_through_existing_ancestor(parent).join(name);
    }
    best_effort_canonicalize(path)
}

/// Canonicalize `path` as far as it exists: resolve the deepest ancestor that `fs::canonicalize`
/// accepts and append the components below it verbatim, `..` included.
///
/// Limit, stated so it is not mistaken for a guarantee: `fs::canonicalize` fails for a path with a
/// dangling symlink or an unreadable (EACCES) component in it, exactly as it does for a missing
/// one. The walk then stops ABOVE that component and keeps it as written, so such a symlink is
/// not followed here. It is only as good as `canonicalize` is at the point it succeeds.
///
/// Resolving only the immediate parent, as this once did, left a path whose parent is missing in
/// its literal spelling. That spelling is compared against canonical roots, so under a symlinked
/// root a legitimate write into a not-yet-created subdirectory was refused, and, worse, a symlink
/// to an outside directory followed by a not-yet-created subdirectory kept its in-root spelling and
/// was admitted (`2026-10-17-write-allowlist-canonicalizes-only-the-parent-...`).
///
/// An unresolved `..` stays in the result on purpose: the caller rejects it, since
/// `starts_with` would otherwise match a root the `..` escapes.
fn canonicalize_through_existing_ancestor(path: &Path) -> PathBuf {
    let mut below: Vec<std::ffi::OsString> = Vec::new();
    let mut cur = path;
    loop {
        if let Ok(canon) = std::fs::canonicalize(cur) {
            return below.iter().rev().fold(canon, |acc, c| acc.join(c));
        }
        // No ancestor left to resolve: hand the path back as it was.
        let Some(up) = cur.parent() else {
            return path.to_path_buf();
        };
        match cur.components().next_back() {
            Some(std::path::Component::Normal(n)) => below.push(n.to_os_string()),
            Some(std::path::Component::ParentDir) => below.push("..".into()),
            // A root or a prefix has no existing parent to fall back to.
            _ => return path.to_path_buf(),
        }
        cur = up;
    }
}

/// The most symbolic links one write target may chain through before the classifier gives up on
/// it. It mirrors the kernel's own limit (`MAXSYMLINKS`, 40 on Linux), so a chain the OS would
/// follow is a chain this follows, and a loop ends in a refusal instead of a hang.
// cap-class: NOT_A_CAP — bounds how many symbolic links the classifier follows before refusing a chain; it limits a walk over the filesystem, never how much of any result is returned
const MAX_LEAF_LINK_HOPS: usize = 40;

/// Where a write to `target` lands when its LEAF may itself be a symlink: `target` itself when it
/// is not one, otherwise the end of the chain, followed for up to [`MAX_LEAF_LINK_HOPS`] links.
///
/// `canonicalize_write_target` resolves only the target's directory, so `<root>/leaf ->
/// ~/.ssh/id_rsa` kept the in-root spelling `<root>/leaf` and the allowlist and the deny list judged
/// the link's name, never what the OS would open. Every hop is a `symlink_metadata`/`read_link`,
/// never `metadata`, which would follow the link and hide that there was one. A relative hop is
/// resolved against the directory of the link that names it, and every hop goes through
/// `canonicalize_write_target` again, so a hop that crosses a symlinked directory, or names a file
/// below a directory that does not exist yet (a dangling link), is resolved the way a first-hand
/// target is. The landing is held the way `canonicalize_write_target` holds a write target: its
/// directory resolved through the deepest existing ancestor, the file name as the last link
/// spelled it.
///
/// Only the END of the chain is returned: a write replaces the first link (`atomic_write`) or
/// lands on the last file (`fs::write`), and an intermediate hop is neither.
///
/// An `lstat` that fails (missing file, `ENOTDIR`, `EACCES`) ends the chain: it is not a link
/// that can be read, and the write that follows fails by itself and says why. A link that was
/// seen but cannot be read, and a chain longer than the limit (a loop included), have no landing:
/// `Err` carries the reason, for the refusal.
///
/// Limit, stated so it is not read as a guarantee: the check and the write are separate
/// syscalls, so a link planted between them still wins.
fn resolve_leaf_link(target: &Path) -> Result<PathBuf, String> {
    let mut cur = target.to_path_buf();
    let mut hops = 0usize;
    loop {
        let is_link = std::fs::symlink_metadata(&cur).is_ok_and(|m| m.file_type().is_symlink());
        if !is_link {
            return Ok(cur);
        }
        if hops == MAX_LEAF_LINK_HOPS {
            return Err(format!(
                "that chains through more than {MAX_LEAF_LINK_HOPS} symbolic links (a loop, or too deep to follow)"
            ));
        }
        hops += 1;
        let Ok(link) = std::fs::read_link(&cur) else {
            return Err("whose target could not be read".to_string());
        };
        // `with_file_name` replaces the link's own name with its target, so a relative target is
        // read from the directory that holds the link and an absolute one replaces the whole
        // path (`PathBuf::push` semantics). A link always has a file name, so unlike
        // `parent().join()` there is no parentless case to invent an answer for.
        let next = cur.with_file_name(link);
        cur = canonicalize_write_target(&next);
    }
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Validate a path for **read** access.
///
/// - Relative paths are resolved against `project_root` (if available).
/// - Absolute paths are used as-is.
/// - The resolved path is checked against the deny-list (unless `Root` profile).
/// - Library paths are subject to the same deny-list as all other reads.
pub fn validate_read_path(
    raw: &str,
    project_root: Option<&Path>,
    config: &PathSecurityConfig,
) -> Result<PathBuf> {
    validate_read_path_in(raw, project_root, config, &protected_homes())
}

/// The read deny list, resolved once.
///
/// [`validate_read_path`] resolves the whole deny list on every call: each entry and each of its
/// ancestors is read back through `readlink`, about 270 calls per path. That is right for a tool
/// call that checks one path. A walk that checks thousands of files (`doctor`, which reads every
/// artifact row) paid it per file: 2.05 million `readlink` calls and about 2 s of system time in a
/// 7 s run, measured 2026-10-31. The list is resolved when this value is built, so it is as fresh
/// as the caller's own lifetime: one tool call or one walk, not the process.
/// docs/issues/2026-10-30-librarian-doctor-makes-twelve-passes-over-the-corpus-and-caches-no-file-read.md
#[derive(Debug)]
// Built by the librarian's read door (src/librarian/read_door.rs).
pub(crate) struct ReadDenyList(Vec<PathBuf>);

// How many times [`ReadDenyList::resolve`] ran on this thread. Thread-local so a test counts its
// own resolutions while others run in parallel.
#[cfg(test)]
thread_local! {
    pub(crate) static RESOLVES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl ReadDenyList {
    /// Resolve the deny list as [`validate_read_path`] would for this call.
    pub(crate) fn resolve() -> Self {
        #[cfg(test)]
        RESOLVES.with(|n| n.set(n.get() + 1));
        Self(denied_paths_with(
            &protected_homes(),
            best_effort_canonicalize,
        ))
    }

    /// Would [`validate_read_path`] refuse `real`, with the default profile and no project root?
    /// A path that is not valid UTF-8 is checked through its lossy spelling, which matches no entry.
    pub(crate) fn refuses(&self, real: &Path) -> bool {
        validate_read_path_with(
            &real.to_string_lossy(),
            None,
            &PathSecurityConfig::default(),
            || self.0.as_slice(),
        )
        .is_err()
    }
}

/// `validate_read_path` over an explicit list of protected homes, so a test can inject them
/// (including an account home, which the ambient lookup only finds on a host whose uid has a
/// passwd entry).
fn validate_read_path_in(
    raw: &str,
    project_root: Option<&Path>,
    config: &PathSecurityConfig,
    homes: &[PathBuf],
) -> Result<PathBuf> {
    validate_read_path_with(raw, project_root, config, || {
        denied_paths_with(homes, best_effort_canonicalize)
    })
}

/// The read check with the deny list supplied by `denied`, which runs only when the profile
/// checks the deny list at all. Resolving that list costs about 270 `readlink` calls (every
/// entry, every ancestor), so a caller that checks many paths resolves it once, through
/// [`ReadDenyList`], instead of once per path.
fn validate_read_path_with<D: AsRef<[PathBuf]>>(
    raw: &str,
    project_root: Option<&Path>,
    config: &PathSecurityConfig,
    denied: impl FnOnce() -> D,
) -> Result<PathBuf> {
    if raw.is_empty() {
        bail!("path must not be empty");
    }
    if raw.contains('\0') {
        bail!("path contains null byte");
    }

    if config.profile == SecurityProfile::Root {
        let path = Path::new(raw);
        let resolved = if path.is_absolute() {
            PathBuf::from(raw)
        } else if let Some(root) = project_root {
            root.join(raw)
        } else {
            bail!("relative path '{}' requires an active project", raw);
        };
        return Ok(best_effort_canonicalize(&resolved));
    }

    let path = Path::new(raw);
    let resolved = if path.is_absolute() {
        PathBuf::from(raw)
    } else if let Some(root) = project_root {
        root.join(raw)
    } else {
        bail!("relative path '{}' requires an active project", raw);
    };

    // Canonicalize to resolve symlinks and `..` components.
    // A path that does not exist keeps its literal spelling, so below a link (or a `..`) into a
    // protected directory it would pass, and the "path not found" hint of the tools would then
    // name what that directory holds. Such a path is also judged by its `landing`: where its
    // deepest existing ancestor really is.
    let (resolved, landing) = match std::fs::canonicalize(&resolved) {
        Ok(real) => (real, None),
        Err(_) => {
            let landing = canonicalize_through_existing_ancestor(&resolved);
            (resolved, Some(landing))
        }
    };

    let denied = denied();
    let denied = denied.as_ref();
    if is_denied(&resolved, denied) || landing.is_some_and(|l| is_denied(&l, denied)) {
        bail!("access denied: '{}' is in a protected location", raw);
    }

    Ok(resolved)
}

/// Outcome of classifying a write target against the project's write policy.
///
/// `OutsideRoot` is the one *approvable* failure — it can be turned into a
/// pending-ack handle. `Denied` covers the hard failures (empty / null byte /
/// unresolved `..` / deny-listed location) that must never be approved.
#[derive(Debug)]
pub enum WritePathDecision {
    Allowed(PathBuf),
    OutsideRoot { resolved: PathBuf },
    Denied(String),
}

/// Classify a write target without committing to an error type. The pure core
/// of `validate_write_path`; lets the ack layer distinguish the approvable
/// outside-root case from hard denials without matching on bail strings.
pub fn classify_write_path(
    raw: &str,
    project_root: &Path,
    config: &PathSecurityConfig,
    session_roots: &[PathBuf],
) -> WritePathDecision {
    classify_write_path_in(
        raw,
        project_root,
        config,
        session_roots,
        &WriteEnv::ambient(),
    )
}

/// The canonical form of the system temp directory as a write-allowlist root, or `None`.
///
/// The write target is canonicalized before it is compared (`canonicalize_write_target`), so a
/// root held in its literal form never matches when `$TMPDIR` is, or sits under, a symlink
/// (macOS `/var` -> `/private/var`; a symlinked `TMPDIR` on Linux). The root is therefore
/// canonicalized too.
///
/// **Fails closed.** This uses `fs::canonicalize` directly, NOT `best_effort_canonicalize`, which
/// falls back to the literal path on error: a temp dir that cannot be resolved (missing, or a
/// permission error on an ancestor) yields no root at all, so no write is allowed under it. A
/// temp dir that canonicalizes to `/` is refused too: it would admit the whole filesystem.
///
/// A temp dir that is not an absolute path, or that has a `..` component, yields no root either:
/// it is environment input that does not name the directory it resolves to.
///
/// A temp dir ABOVE `$HOME` (`TMPDIR=/tmp` with `HOME=/tmp/home`) is kept as a root, but see
/// `temp_root_admits`: it admits nothing inside the home directory.
fn canonical_temp_write_root(temp_dir: &Path) -> Option<PathBuf> {
    // `$TMPDIR` is environment input. A RELATIVE value would be canonicalized against the process
    // cwd, and a `..` would be collapsed by `canonicalize` into a directory the operator never
    // named; either way the root is not what `$TMPDIR` says it is, so there is no root. An empty
    // value is refused twice over: it is not absolute, and `canonicalize("")` fails
    // (`an_empty_temp_dir_is_not_a_write_root` pins the outcome, whichever rule fires). A
    // SYMLINKED `$TMPDIR` is deliberately still
    // followed: see `docs/issues/2026-10-17-write-allowlist-home-and-tmpdir-gaps.md`.
    if !temp_dir.is_absolute()
        || temp_dir
            .components()
            .any(|c| matches!(c, Component::ParentDir))
    {
        return None;
    }
    let canon = std::fs::canonicalize(temp_dir).ok()?;
    if canon == Path::new("/") {
        return None;
    }
    Some(canon)
}

/// Whether the temp root `root` admits `resolved`. `canonical_homes` must already be canonical.
///
/// A root that is a protected home or an ancestor of one would cover that whole home directory,
/// so it admits nothing under ANY home: `~/.bashrc` is for another root to decide, never for a
/// temp dir that merely sits above it. A temp root BELOW the home (the usual case,
/// `~/.cache/tmp`) is unaffected. The exclusion lives here, not as a refusal of the root, because
/// refusing the root made an approval of the temp dir's parent undo the
/// refusal and broke sandboxes whose `HOME` lives under `TMPDIR`.
fn temp_root_admits(root: &Path, canonical_homes: &[PathBuf], resolved: &Path) -> bool {
    resolved.starts_with(root)
        && !canonical_homes
            .iter()
            .any(|h| h.starts_with(root) && resolved.starts_with(h))
}

/// `/`, every protected home and every directory above one are never acceptable implicit CWD
/// roots: each would allow writes anywhere on the filesystem, or inside a whole home directory.
/// `canon` and `canonical_homes` must both already be canonical
/// (`canonicalize_through_existing_ancestor`: a missing home behind a symlinked ancestor has to
/// be seen below its real parent, which a literal path never is).
///
/// Used for the cwd root only; the temp root is handled by `temp_root_admits`.
/// `validate_approve_path` has its own breadth guard over the same homes.
fn is_overly_broad_write_root(canon: &Path, canonical_homes: &[PathBuf]) -> bool {
    canon == Path::new("/") || canonical_homes.iter().any(|h| h.starts_with(canon))
}

/// The ambient facts the write allowlist depends on, gathered at one edge so a test can inject
/// each of them instead of mutating process-global state (`TMPDIR`, `HOME`, the cwd;
/// `docs/conventions/test-env-isolation.md`).
struct WriteEnv {
    /// The system temp directory (`platform::temp_dir()`).
    temp_dir: PathBuf,
    /// Every protected home (`protected_homes`: `$HOME` resolved plus the account's), which the
    /// deny list and the breadth guards read. Empty only when no home can be found at all.
    homes: Vec<PathBuf>,
    /// The server's working directory.
    cwd: Option<PathBuf>,
}

impl WriteEnv {
    fn ambient() -> Self {
        Self::ambient_with(crate::platform::account_home_dir)
    }

    /// `ambient` with the account lookup supplied (see `protected_homes_from`).
    fn ambient_with(account: impl FnOnce() -> Option<PathBuf>) -> Self {
        Self {
            temp_dir: crate::platform::temp_dir(),
            homes: protected_homes_from(account),
            cwd: std::env::current_dir().ok(),
        }
    }
}

/// `classify_write_path` over an explicit environment.
///
/// When the target's LEAF is a symlink, the answer is also the answer for where a write through
/// it lands (`resolve_leaf_link`). The deny list is asked of the link's own location AND of its
/// resolved end, and a chain that cannot be followed to an end (a loop, more than
/// `MAX_LEAF_LINK_HOPS` links, a link that cannot be read) or whose end holds an unresolvable `..`
/// is a hard denial. The ROOTS are asked of the link's own location only, and `Allowed` carries
/// the link's own spelling: every writer but `edit_code` rename replaces a link and never touches
/// its end, and rename, which writes through, is gated by `fs::validate_leaf_link_target` (the
/// policy and its alternative are in the issue file; it is pending the user's confirmation).
fn classify_write_path_in(
    raw: &str,
    project_root: &Path,
    config: &PathSecurityConfig,
    session_roots: &[PathBuf],
    env: &WriteEnv,
) -> WritePathDecision {
    if raw.is_empty() {
        return WritePathDecision::Denied("path must not be empty".to_string());
    }
    if raw.contains('\0') {
        return WritePathDecision::Denied("path contains null byte".to_string());
    }

    if config.profile == SecurityProfile::Root {
        let path = Path::new(raw);
        let resolved = if path.is_absolute() {
            PathBuf::from(raw)
        } else {
            project_root.join(raw)
        };
        return WritePathDecision::Allowed(canonicalize_write_target(&resolved));
    }

    let path = Path::new(raw);
    let resolved = if path.is_absolute() {
        PathBuf::from(raw)
    } else {
        project_root.join(raw)
    };
    // For write targets the file may not exist yet, canonicalize via parent.
    let resolved = canonicalize_write_target(&resolved);

    // If canonicalization couldn't resolve `..` components (because an
    // intermediate directory doesn't exist), the path still contains them.
    // `starts_with` is component-wise and would match the project root prefix
    // even though `..` would escape it at the OS level.  Reject early.
    if resolved
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        // Says what will NOT work, deliberately. This message shares the
        // `write_scope_denied` family with the approvable case above, so a reader who has
        // learned "write denied → re-run with the @ack_* handle" would otherwise spend a call
        // discovering that the hard denials cannot be approved.
        return WritePathDecision::Denied(format!(
            "write denied: '{}' contains '..' that could not be resolved. \
             No @ack_* handle can grant this — the path itself is rejected, not its \
             location; pass a path with no unresolved '..' segments.",
            raw
        ));
    }

    let project_root = canonicalize_through_existing_ancestor(project_root);

    // The target's LEAF may itself be a symlink, which `canonicalize_write_target` does not
    // resolve. Where a write through it LANDS is asked of the deny list below, in addition to the
    // link's own location: a link into the deny list is refused whichever writer follows it. For a
    // target that is not a link the landing IS `resolved`, and the second look repeats the first.
    let landing = match resolve_leaf_link(&resolved) {
        Ok(landing) => landing,
        Err(why) => {
            return WritePathDecision::Denied(format!(
                "write denied: '{}' is a symbolic link {}. No @ack_* handle can grant this — \
                 where a write would land cannot be established; point the link at a regular \
                 file or write to a path that is not a link.",
                raw, why
            ));
        }
    };
    // Same reason, same wording family, as the check on `resolved` above: `starts_with` would match
    // a root that an unresolved `..` in the link's target escapes.
    if has_parent_dir(&landing) {
        return WritePathDecision::Denied(format!(
            "write denied: '{}' is a symbolic link whose target contains '..' that could not be \
             resolved. No @ack_* handle can grant this — the link's target is rejected, not its \
             location; point the link at a path with no unresolved '..' segments.",
            raw
        ));
    }

    // Check deny-list first (blocks writes to ~/.ssh even if somehow under
    // an extra_write_root). Each entry is held in TWO forms, because the target is resolved by
    // `canonicalize_write_target` (parent resolved, leaf as written) and an entry can be a symlink
    // or sit under one:
    // - fully resolved (`canonicalize_through_existing_ancestor`): a symlinked DIRECTORY entry
    //   (`~/.ssh -> /data/ssh`) matches the target that resolved into it, and a missing entry
    //   behind a symlinked `$HOME` matches the target that resolved through the same ancestors;
    // - parent resolved, leaf as written (`canonicalize_write_target`): an entry that is itself a
    //   symlinked FILE (`~/.kube/config -> config-prod`) matches a write to its own name, which the
    //   fully resolved form no longer does.
    let mut denied = denied_paths_with(&env.homes, canonicalize_through_existing_ancestor);
    denied.extend(denied_paths_with(&env.homes, canonicalize_write_target));
    if is_denied(&resolved, &denied) {
        return WritePathDecision::Denied(format!(
            "write denied: '{}' is in a protected location. No @ack_* handle can grant \
             this — the deny-list is checked first and holds even inside an approved \
             directory.",
            raw
        ));
    }
    if is_denied(&landing, &denied) {
        return WritePathDecision::Denied(format!(
            "write denied: '{}' is a symbolic link to '{}', which is in a protected location. \
             No @ack_* handle can grant this — the deny-list is checked first and holds even \
             inside an approved directory.",
            raw,
            landing.display()
        ));
    }

    // Check that the path is under an allowed root. Every root is resolved the way the target is
    // (`canonicalize_through_existing_ancestor`), so a root that does not exist yet under a
    // symlinked ancestor still matches the files written below it.
    let mut allowed = vec![project_root];
    // The protected homes in canonical form, resolved like every other root: a MISSING home
    // behind a symlinked ancestor must still be seen below that ancestor's real path.
    let homes = canonical_homes(&env.homes);
    // System temp directory is always writable — useful for scratch files,
    // intermediate output, and cross-process coordination without polluting
    // the project root. Held CANONICALIZED (the target above is), absent when it cannot
    // be canonicalized (`canonical_temp_write_root`), and never admitting anything inside the
    // home directory (`temp_root_admits`).
    let temp_root = canonical_temp_write_root(&env.temp_dir);
    // CWD at server startup — Claude Code launches MCP servers from the
    // project directory, so this covers the case where an absolute path
    // targets the user's working directory even when --project points
    // elsewhere (e.g. a companion tool project).
    //
    // Guard: skip overly broad roots (`/`, `$HOME` and anything above it).  If CWD happens to be
    // one of these, adding it as a write root would allow writes anywhere on
    // the filesystem or inside the entire home directory.
    if let Some(cwd) = &env.cwd {
        let cwd_canon = canonicalize_through_existing_ancestor(cwd);
        if !is_overly_broad_write_root(&cwd_canon, &homes) {
            allowed.push(cwd_canon);
        }
    }
    // An entry that is not an absolute path is skipped: `""` is a prefix of EVERY path
    // (`Path::starts_with`) and a relative one resolves against the server's cwd. A `..` is skipped
    // too: `/home/u/work/..` is `/home/u`, and the spelling hides how wide the root is. The config
    // refuses both when it loads (`ProjectConfig::validate_list_limits`); this holds when a config
    // reaches the classifier another way or changes after it was validated.
    for extra in config
        .extra_write_roots
        .iter()
        .filter(|e| e.is_absolute() && !has_parent_dir(e))
    {
        allowed.push(canonicalize_through_existing_ancestor(extra));
    }
    // A session root is a DIRECTORY the user approved, and what it names is re-resolved on every
    // call. So it is held to the rules approval applied, again, now: a root spelled with `..` is
    // skipped, and so is one that resolves (today) onto a filesystem root, a protected home or a
    // directory above one, however it got there (`zz/../..` once `zz` exists, a directory that was
    // later replaced by a link to the home). Deny still wins over whatever remains.
    let session_allowed: Vec<PathBuf> = session_roots
        .iter()
        .filter(|root| !has_parent_dir(root))
        .map(|root| canonicalize_through_existing_ancestor(root))
        .filter(|root| too_broad(root, &env.homes).is_none())
        .collect();

    // A session root admits what is INSIDE it, never a file named like the root itself:
    // approving `~/.newrc` names a directory that does not exist yet, and creating a file
    // with that name is not what was approved.
    let under_allowed_root = allowed.iter().any(|root| resolved.starts_with(root))
        || session_allowed
            .iter()
            .any(|root| resolved != *root && resolved.starts_with(root))
        || temp_root
            .as_deref()
            .is_some_and(|t| temp_root_admits(t, &homes, &resolved));
    // The roots are asked of the LINK's own location only, never of where it lands. A writer that
    // replaces a link (`create_file`, `edit_file`, `edit_markdown`, `edit_code` replace, insert and
    // remove: `util::fs::atomic_write`) never touches the landing, so an `OutsideRoot` for the
    // landing would mint an `@ack_*` whose replay approves the LANDING'S directory (`pw ->
    // /etc/passwd` ended with `/etc` a session root) for a write that does not happen there. The one
    // writer that writes THROUGH a link, `edit_code` rename (`std::fs::write`), is gated by
    // `fs::validate_leaf_link_target` (`LinkTarget::Writable`), which asks `validate_write_path` of
    // the landing as a regular file. The deny list, which does cover the landing, was asked above.
    // The path handed back stays the link's own spelling.
    if !under_allowed_root {
        return WritePathDecision::OutsideRoot { resolved };
    }

    WritePathDecision::Allowed(resolved)
}

/// Validate a path for **write** access.
///
/// - Relative paths are resolved against `project_root`.
/// - The resolved path must be under `project_root` or one of the
///   configured `extra_write_roots`.
/// - The deny-list is also checked (writes to `~/.ssh/` are always blocked).
pub fn validate_write_path(
    raw: &str,
    project_root: &Path,
    config: &PathSecurityConfig,
    session_roots: &[PathBuf],
) -> Result<PathBuf> {
    validate_write_path_in(
        raw,
        project_root,
        config,
        session_roots,
        &WriteEnv::ambient(),
    )
}

/// `validate_write_path` over an explicit environment, so a test can inject the homes.
fn validate_write_path_in(
    raw: &str,
    project_root: &Path,
    config: &PathSecurityConfig,
    session_roots: &[PathBuf],
    env: &WriteEnv,
) -> Result<PathBuf> {
    match classify_write_path_in(raw, project_root, config, session_roots, env) {
        WritePathDecision::Allowed(p) => Ok(p),
        // The directory to approve is derivable right here — `OutsideRoot` carries
        // `resolved`. `write_ack.rs` derives the same directory the same way when minting an
        // ack handle.
        //
        // Measured 2026-08-15: 26% of write denials are followed by retrying the same
        // denied write — the highest immediate-repeat rate in the corpus. The comparison
        // that makes the mechanism legible is `il3_pipe_to_trimmer`, whose message carries
        // a concrete corrective action and repeats at 3%.
        //
        // See `docs/issues/archive/2026-08-15-write-scope-denial-does-not-name-approve-write.md`.
        WritePathDecision::OutsideRoot { resolved } => {
            let dir = resolved.parent().unwrap_or(resolved.as_path());
            // An approval refuses a directory that is too broad, and a handle whose replay is
            // certain to be refused is a dead end (`F8b`). So when it WOULD refuse, do not name it:
            // say which refusal applies and what is actually true of this file. The deny-list
            // refusal of `validate_approve_path_in` gets no branch of its own: a directory it
            // refuses lies under a deny entry, and `classify_write_path_in` checks the same
            // entries (in two resolved forms, a superset of the approval's one) before it can
            // answer `OutsideRoot`. Read from the two code paths and exercised by the
            // `deny_list_holds_*` tests, not proven for every filesystem shape; a mutant that
            // deleted such a branch could not be killed, so it was left out.
            if let Some(denial) = too_broad_directory_denial_in(raw, dir, &env.homes) {
                bail!("{denial}");
            }
            bail!(
                "write denied: '{}' is outside the project root. \
                 edit_file, create_file and edit_code answer such a write with an @ack_* \
                 handle; re-run the call with that handle as path.",
                raw
            )
        }
        WritePathDecision::Denied(msg) => bail!("{msg}"),
    }
}

/// Validate a path for **session approval**, the directory an `@ack_*` replay approves.
///
/// Checks:
/// 1. Rejects a filesystem root (`/`, `C:\`), every protected home, and every directory ABOVE
///    one — each is too broad: a root over `/home` admits `~/.bashrc` and every other file in
///    the home that is not on the deny list.
/// 2. Checks the deny-list — protected paths can never be approved.
///
/// Returns the canonicalized path on success.
///
/// Trade-off, stated: a host whose `$HOME` is under its temp dir or under the project (for
/// example `HOME=/tmp/h`) cannot approve `/tmp`, or that project, as a whole; it approves a
/// subdirectory that does not contain the home instead.
pub fn validate_approve_path(
    raw: &str,
    project_root: &Path,
    _config: &PathSecurityConfig,
) -> Result<PathBuf> {
    validate_approve_path_in(raw, project_root, &protected_homes())
}

/// Whether `path` still has a `..` component as written. A `..` is only meaningful once every
/// directory before it exists; `starts_with` is component-wise and would match a root the `..`
/// escapes, or hide how wide a root is.
fn has_parent_dir(path: &Path) -> bool {
    path.components().any(|c| matches!(c, Component::ParentDir))
}

/// Why a directory is too broad to approve.
#[derive(Debug, PartialEq, Eq)]
enum TooBroad {
    /// A filesystem root (`/`, `C:\`).
    FilesystemRoot,
    /// The directory is, or contains, this protected home (canonical form).
    Home(PathBuf),
}

/// Whether `dir` is too broad to approve over the protected `homes`, and why. Both
/// sides are compared in canonical form (`canonicalize_through_existing_ancestor`): a directory
/// or a home that does not exist yet, behind a symlinked ancestor, is still seen where it really
/// is. The single source of the rule for `validate_approve_path_in` and for the denial text of
/// `validate_write_path_in`, so the handle a denial names is never one the approval refuses.
fn too_broad(dir: &Path, homes: &[PathBuf]) -> Option<TooBroad> {
    let broad = canonicalize_through_existing_ancestor(dir);
    // `parent().is_none()` is "is a filesystem root" on every platform (`/`, `C:\`), and also
    // true of the empty path.
    if broad.parent().is_none() {
        return Some(TooBroad::FilesystemRoot);
    }
    // A protected home, or any directory above one: `home.starts_with(broad)` is true for both.
    // A home that IS the directory is named in preference to one it merely contains.
    let homes = canonical_homes(homes);
    homes
        .iter()
        .find(|h| **h == broad)
        .or_else(|| homes.iter().find(|h| h.starts_with(&broad)))
        .cloned()
        .map(TooBroad::Home)
}

/// The denial for a write whose directory an approval would refuse as too broad: it says why,
/// and what is true of THIS file. A file directly in such a directory cannot be made writable by
/// any approval (every directory that contains it is refused too), so "write into a subdirectory"
/// is not an option for it; only a file inside a subdirectory can be approved.
fn too_broad_write_denial(raw: &str, dir: &Path, why: &TooBroad) -> String {
    let denial = match why {
        TooBroad::FilesystemRoot => format!(
            "write denied: '{raw}' is directly in the filesystem root, outside the project root. \
             A filesystem root is too broad to approve, so no @ack_* handle can make this \
             write possible; only a file inside a subdirectory of it can be approved."
        ),
        TooBroad::Home(home) if canonicalize_through_existing_ancestor(dir) == *home => format!(
            "write denied: '{raw}' is directly in the home directory '{}', outside the project \
             root. A home directory is too broad to approve, so no @ack_* handle can make \
             this write possible; only a file inside a subdirectory of the home can be approved.",
            home.display()
        ),
        TooBroad::Home(home) => format!(
            "write denied: '{raw}' is directly in '{}', which contains the home directory '{}', \
             outside the project root. A directory that contains a home is too broad to approve, \
             so no @ack_* handle can make this write possible; only a file inside a subdirectory of \
             '{}' that does not contain the home can be approved.",
            dir.display(),
            home.display(),
            dir.display()
        ),
    };
    // The one way forward for THIS file is the operator's own config. An agent cannot add that
    // entry: `config::protected_files` refuses a write that changes a project's security table
    // (`a_changed_added_or_removed_security_table_is_refused`). Naming the route keeps the denial
    // from being a dead end.
    // docs/issues/archive/2026-10-17-a-write-directly-in-home-has-no-working-approve-write-remedy.md
    format!(
        "{denial} To allow this one file, the operator can list its absolute path in \
         `security.extra_write_roots` in `.codescout/project.toml`; the agent cannot add that entry."
    )
}

/// The denial for a write to `raw` whose directory `dir` an approval would refuse as too broad
/// (a filesystem root, a protected home, or a directory above one), or `None` when the directory
/// is not too broad. Over the ambient protected homes: the one place every write path that mints
/// or names an `@ack_*` handle (`validate_write_path`, and `resolve_write_or_capture`, the
/// ack path of `create_file`, `edit_file` and `edit_markdown`) asks before it does.
pub fn too_broad_directory_denial(raw: &str, dir: &Path) -> Option<String> {
    too_broad_directory_denial_in(raw, dir, &protected_homes())
}

/// `too_broad_directory_denial` over explicit homes.
fn too_broad_directory_denial_in(raw: &str, dir: &Path, homes: &[PathBuf]) -> Option<String> {
    too_broad(dir, homes).map(|why| too_broad_write_denial(raw, dir, &why))
}

/// `validate_approve_path` over an explicit list of protected homes, so a test can inject them.
fn validate_approve_path_in(raw: &str, project_root: &Path, homes: &[PathBuf]) -> Result<PathBuf> {
    if raw.is_empty() {
        bail!("path must not be empty");
    }
    if raw.contains('\0') {
        bail!("path must not contain null bytes");
    }

    let path = Path::new(raw);
    let resolved = if path.is_absolute() {
        best_effort_canonicalize(path)
    } else {
        best_effort_canonicalize(&project_root.join(raw))
    };

    // A `..` that survived resolution means a directory before it does not exist yet, so the
    // path names a place nobody has resolved: it could be a home's parent once that directory is
    // created, and the stored root is re-resolved on every call. Refuse it by name.
    if has_parent_dir(&resolved) {
        bail!(
            "write approval: '{}' contains '..' that could not be resolved (a directory in it does \
             not exist yet); pass a path with no unresolved '..' segments",
            raw
        );
    }
    // Approval is of a DIRECTORY. A file that exists is not one, and approving it would make the
    // file itself a root.
    if resolved.exists() && !resolved.is_dir() {
        bail!(
            "write approval: '{}' is not a directory; the approval is of the directory to write into",
            resolved.display()
        );
    }

    // Breadth guard (`too_broad`): a filesystem root, a protected home, or a directory above one.
    match too_broad(&resolved, homes) {
        Some(TooBroad::FilesystemRoot) => bail!(
            "write approval: '{}' is too broad — specify a subdirectory",
            resolved.display()
        ),
        Some(TooBroad::Home(home)) => bail!(
            "write approval: '{}' is too broad — it is, or contains, the home directory '{}'. \
             Approve a subdirectory that does not contain it.",
            resolved.display(),
            home.display()
        ),
        None => {}
    }

    // Deny-list: protected paths can never be approved
    let denied = denied_paths_with(homes, best_effort_canonicalize);
    if is_denied(&resolved, &denied) {
        bail!(
            "write approval: '{}' is in a protected location and cannot be approved",
            resolved.display()
        );
    }

    Ok(resolved)
}

/// Whether `worktree_root` is a slot of the mutation-probe / gate pool: its FINAL path component
/// is exactly `mutation-slot-` followed by one or more digits, the naming
/// `scripts/mutation-probe.sh` gives its slots (prefix passed to `slot_lease`, number appended).
///
/// Deliberately narrow, and read from the worktree ROOT rather than git's admin entry name (which
/// git de-duplicates with a numeric suffix and so says nothing about the tree). A looser rule —
/// "contains `slot`", or a prefix match — would hide a real scratch worktree that merely mentions
/// the pool, which is exactly the tree the read notice exists to disclose.
fn is_probe_pool_slot(worktree_root: &Path) -> bool {
    worktree_root
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.strip_prefix("mutation-slot-"))
        .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

/// List the root paths of all linked git worktrees for `project_root`.
///
/// Reads `.git/worktrees/<name>/gitdir` files, which contain absolute paths
/// like `/path/to/worktree/.git`. Returns the parent (the worktree root).
/// Returns an empty vec if no worktrees exist (the common case).
///
/// **The mutation-probe pool is not counted.** `scripts/mutation-probe.sh` keeps
/// `<repo>.worktrees/mutation-slot-N` trees PERMANENTLY, so on this checkout the list was never
/// empty, and every caller of this function (the write annotation `wrote_to`, the symbol and
/// overview notices, the LSP init options) would have reported worktrees when no worktree
/// anybody works in existed. A probe slot is tooling no one opens as a workspace. A real scratch worktree is still listed, whatever it is
/// called; see [`is_probe_pool_slot`] for how narrow the skip is.
/// docs/issues/archive/2026-09-30-the-worktree-read-notice-still-names-list-0-as-the-tree-to-activate.md
pub fn list_git_worktrees(project_root: &Path) -> Vec<PathBuf> {
    let worktrees_dir = project_root.join(".git").join("worktrees");
    if !worktrees_dir.is_dir() {
        return vec![];
    }
    let entries = match std::fs::read_dir(&worktrees_dir) {
        Ok(e) => e,
        Err(_) => return vec![],
    };
    let mut paths = Vec::new();
    for entry in entries.flatten() {
        let gitdir_file = entry.path().join("gitdir");
        if let Some(content) = crate::util::fs::read_git_pointer(&gitdir_file) {
            let raw = content.trim();
            // Reject null bytes
            if raw.contains('\0') {
                tracing::warn!(
                    "worktree gitdir contains null byte, skipping: {:?}",
                    gitdir_file
                );
                continue;
            }
            let worktree_git = PathBuf::from(raw);
            // Must be absolute
            if !worktree_git.is_absolute() {
                tracing::warn!("worktree gitdir is not absolute, skipping: {:?}", raw);
                continue;
            }
            if let Some(worktree_root) = worktree_git.parent() {
                if is_probe_pool_slot(worktree_root) {
                    continue;
                }
                paths.push(worktree_root.to_path_buf());
            }
        }
    }
    paths
}
/// The root of the LSP client that must serve `file`, given the linked `worktrees` of the repository
/// at `project_root`: the deepest worktree that lies inside `project_root` and contains `file`, else
/// `project_root`.
///
/// The server rooted at `project_root` is sent `files.excludeDirs` for every linked worktree below
/// it (`lsp::init_options`), so it cannot answer for a file inside one. `file` must be absolute.
///
/// Pure: the caller supplies the worktree list (see [`lsp_root_for`] for the one that reads it).
pub fn lsp_root_for_path(project_root: &Path, file: &Path, worktrees: &[PathBuf]) -> PathBuf {
    worktrees
        .iter()
        .filter(|wt| {
            wt.as_path() != project_root && wt.starts_with(project_root) && file.starts_with(wt)
        })
        .max_by_key(|wt| wt.components().count())
        .cloned()
        .unwrap_or_else(|| project_root.to_path_buf())
}

/// [`lsp_root_for_path`] with the worktrees read from the repository at `project_root`.
pub fn lsp_root_for(project_root: &Path, file: &Path) -> PathBuf {
    lsp_root_for_path(project_root, file, &list_git_worktrees(project_root))
}

/// True iff `root` is a *linked* git worktree (created by `git worktree add`),
/// as opposed to a main checkout, a submodule, or a non-git directory.
///
/// Filesystem-only (no `git` subprocess): a linked worktree's `.git` is a
/// *file* containing `gitdir: <main>/.git/worktrees/<name>`. A submodule's
/// `.git` file points into `.git/modules/<name>` instead, so we require a
/// `worktrees` path component — skipping a submodule root would be wrong.
///
/// Lives here, beside [`list_git_worktrees`], so worktree *detection* and
/// worktree *enumeration* share a home and the core tools need not depend on
/// `librarian`. `librarian::current_project` re-exports it.
pub fn is_linked_worktree(root: &Path) -> bool {
    let dot_git = root.join(".git");
    let Ok(meta) = std::fs::symlink_metadata(&dot_git) else {
        return false;
    };
    if !meta.file_type().is_file() {
        return false;
    }
    let Some(pointer) = crate::util::fs::read_git_pointer(&dot_git) else {
        return false;
    };
    pointer
        .lines()
        .find_map(|l| l.strip_prefix("gitdir:").map(str::trim))
        .map(|gitdir| {
            Path::new(gitdir)
                .components()
                .any(|c| c.as_os_str() == "worktrees")
        })
        .unwrap_or(false)
}

/// Given a linked-worktree root, derives its MAIN repo root from the
/// `.git`-file `gitdir: <main>/.git/worktrees/<name>` pointer — the same file
/// [`is_linked_worktree`] reads. Filesystem-only (no `git` subprocess).
///
/// Answers only for that exact shape: the pointer's last three components must be
/// `.git`, `worktrees` and `<name>`, and the main root is what lies above `.git`. It is always
/// an absolute path.
///
/// - A relative pointer (`worktree.useRelativePaths`) is relative to the directory of the `.git`
///   file, which is `root`. It is resolved there and cleaned lexically (`.` and `..` are removed
///   without touching the file system, so a symbolic link in the path is not followed).
/// - A SUBMODULE's linked worktree points at
///   `<super>/.git/modules/<sub>/worktrees/<name>`. Its main checkout is the submodule, which
///   the pointer does not name, so the answer is `None`, not `<super>`.
///
/// Returns `None` if `root` has no readable `.git` file, if the pointer has no `gitdir:` line, or
/// if the pointer is not of the shape above (i.e. `root` is not a linked worktree of a main
/// checkout whose git dir is `<main>/.git`; a bare repository has no `.git` component and is
/// also `None`).
pub fn worktree_main_root(root: &Path) -> Option<PathBuf> {
    use std::path::Component;

    let pointer = crate::util::fs::read_git_pointer(&root.join(".git"))?;
    let gitdir = pointer
        .lines()
        .find_map(|l| l.strip_prefix("gitdir:").map(str::trim))?;
    // `join` keeps an absolute pointer as it is and resolves a relative one against `root`.
    let mut resolved = PathBuf::new();
    for component in root.join(gitdir).components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                // `..` at the top of a path stays at the top, as the file system does.
                if !matches!(
                    resolved.components().next_back(),
                    None | Some(Component::RootDir | Component::Prefix(_))
                ) {
                    resolved.pop();
                }
            }
            other => resolved.push(other),
        }
    }
    let admin = resolved.parent()?; // <main>/.git/worktrees
    if admin.file_name()? != "worktrees" {
        return None;
    }
    let dot_git = admin.parent()?; // <main>/.git
    if dot_git.file_name()? != ".git" {
        return None;
    }
    let main = dot_git.parent()?;
    main.is_absolute().then(|| main.to_path_buf())
}

// ---------------------------------------------------------------------------
// Tool access controls
// ---------------------------------------------------------------------------

/// `workspace(action='activate', path=<root>)` as a call a caller can paste. `path` is written as a
/// JSON string literal ([`crate::util::text::json_quote`]), not between two raw quotes, so a `"`, `'`
/// or `\` in a directory name reads back as the path it names.
fn activate_writable_call(root: &str) -> String {
    format!(
        "workspace(action='activate', path={})",
        crate::util::text::json_quote(root)
    )
}

/// Check if a tool is allowed by the current security configuration.
/// Returns Ok(()) if allowed, or an error message explaining how to enable it.
///
/// `is_write` is the dispatcher's own answer — `Tool::is_write(input)`, via
/// [`CodeScoutServer::is_write_call`] — and it is a parameter rather than a name
/// list here on purpose. This gate matched five literal tool names from 2026-03
/// until 2026-09-14, while the write surface grew to include `doc`, `librarian`,
/// `memory`, `onboarding` and `codescout index`; those wrote straight
/// through a read-only activation, each having already taken the cross-process
/// write lock on the strength of the very predicate this function was not asking.
/// Two enumerations of "what is a write", and the narrower one was the one that
/// guarded. Taking the parameter means a write tool added later is gated on the
/// day it is added, with no list to remember.
/// docs/issues/archive/2026-09-14-read-only-blocks-five-tool-names-not-the-writes-it-promises.md
pub fn check_tool_access(
    tool_name: &str,
    is_write: bool,
    config: &PathSecurityConfig,
) -> Result<()> {
    match tool_name {
        // Indexing is checked BEFORE the write gate, and the order is load-bearing.
        // `index` is also a write under `action="build"`, so if the write arm
        // claimed it first, a caller with indexing disabled would be told their
        // project is read-only and sent to re-activate — a call that succeeds,
        // changes nothing, and leaves indexing still off. Same reasoning as
        // `WriteBlockCause` precedence: state the cause whose remedy works.
        "search_by_description" | "index" if !config.indexing_enabled => {
            bail!(
                "Indexing tools are disabled by security.indexing_enabled = false in \
                 .codescout/project.toml. {}",
                crate::config::project::CONFIG_IS_CACHED_REMEDY
            );
        }
        _ if is_write && !config.file_write_enabled => {
            // State the cause when it is known. The hedged single message this
            // replaces named one of two possible causes with an "if", and the
            // reader could not tell which applied without a second call.
            match &config.write_block {
                Some(WriteBlock {
                    root,
                    cause: WriteBlockCause::ActivatedReadOnly,
                }) => bail!(
                    "File writes are disabled: the active project is {} and it was activated \
                     read-only. To write somewhere else without disturbing it, pass \
                     workspace='<absolute path of the project you meant>' on this call — every \
                     mutating tool takes it, and it resolves the project per-call. To lift the \
                     block here instead, call {} \
                     — but that is process-wide when run by the main agent or by a caller the \
                     server could not identify: it replaces the default for every caller sharing \
                     this process, so if another caller activated it read-only, re-activating \
                     flips it under them mid-task.",
                    root.display(),
                    activate_writable_call(&root.display().to_string())
                ),
                Some(WriteBlock {
                    root,
                    cause: WriteBlockCause::ConfiguredOff,
                }) => bail!(
                    "File writes are disabled for {}: security.file_write_enabled is false in \
                     its .codescout/project.toml or in the global config, or that project.toml \
                     failed to load (writes stay off until it does; the response then says so). \
                     Re-activating will NOT clear this. Fix the file in an \
                     editor — the write tools are off, and cannot edit [security] in any case. \
                     The next tool call picks the edit up; restarting the MCP server (`/mcp`) \
                     always does.",
                    root.display()
                ),
                // No project root was available to the config builder, so say
                // only what is known rather than asserting a cause.
                None => bail!(
                    "File writes are disabled for this project. To write somewhere else without changing anything process-wide, pass workspace='<absolute path of the project you meant>' on this call — every mutating tool takes it. If this project was activated in read-only mode, call workspace(action='activate', path=<the project's path>) to enable writes — but from the main agent, or a caller the server could not identify, that is process-wide and affects every caller sharing this process. If you didn't expect this, another caller may have changed the active project — call workspace(action='status') to check."
                ),
            }
        }
        _ => {} // Reads are always allowed; writes are covered by the arm above.
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Dangerous command detection
// ---------------------------------------------------------------------------

/// Default patterns that indicate a dangerous/destructive command.
/// Each entry is (regex_pattern, human-readable description).
const DEFAULT_DANGEROUS_PATTERNS: &[(&str, &str)] = &[
    (
        r"rm\s+(-[a-zA-Z]*f|-[a-zA-Z]*r|--force|--recursive)",
        "rm with --force or --recursive",
    ),
    (r"git\s+push\s+.*--force", "git push --force"),
    (r"git\s+reset\s+--hard", "git reset --hard"),
    (r"git\s+branch\s+-D\b", "git branch -D (force delete)"),
    (
        r"git\s+checkout\s+--\s+\.",
        "git checkout -- . (discard all changes)",
    ),
    (
        r"git\s+clean\s+-[a-zA-Z]*f",
        "git clean -f (remove untracked files)",
    ),
    (r"(?i)DROP\s+(TABLE|DATABASE)", "SQL DROP TABLE/DATABASE"),
    (r"chmod\s+777", "chmod 777 (world-writable)"),
    (r"kill\s+-9", "kill -9 (SIGKILL)"),
    (r"\bmkfs\b", "mkfs (format filesystem)"),
    (r"\bdd\s+if=", "dd (raw disk write)"),
];

/// Shell-normalized form of `command`, for a second pattern-matching pass.
///
/// Tokenizes with [`crate::platform::posix_tokenize`] — the same quote and escape
/// rules `sh -c` and Git Bash `bash -c` apply — and rejoins with single spaces.
/// Returns `None` when the result equals the input (the second pass would be
/// redundant) or when the command cannot be tokenized at all.
///
/// **Why a second pass rather than a replacement.** The raw string catches shapes a
/// token list does not, so matching only the normalized form would LOSE catches.
/// Matching both can only add them, which makes this safe by construction: every
/// command `is_dangerous_command` rejected before, it still rejects.
///
/// **The cost, stated plainly.** Rejoining erases the difference between "two words"
/// and "one quoted word", so `grep 'rm' '-rf' notes.txt` now matches `rm\s+-rf` and
/// gets flagged. That is a false positive, and it is the price of the pass. It is
/// tolerable because a flag is not a refusal — the caller re-invokes with the
/// returned `@ack_*` handle — and because `is_dangerous_command` has never checked
/// command position, so this class already existed via the raw pass
/// (`grep 'rm -rf' notes.txt` was flagged long before normalization, since the raw
/// string literally contains `rm -rf`).
///
/// A NUL-substitution scheme was tried to keep quoted arguments un-bridgeable and
/// then removed: no case could be constructed where it changed the outcome, because
/// for whitespace to sit *inside* a token the quotes must sit outside it, which
/// leaves the dangerous substring intact in the raw string where the raw pass
/// already finds it. Reinstating it needs a demonstrated case, not a plausible one.
///
/// An unclosed quote yields `None`, so only the raw pass runs — unchanged from the
/// previous behaviour. The shell would fail to parse such a command anyway.
fn shell_normalized(command: &str) -> Option<String> {
    let joined = crate::platform::posix_tokenize(command).ok()?.join(" ");
    (joined != command).then_some(joined)
}

/// Tokens of `cmd` under the rules of the shell that will execute it.
///
/// Wraps [`crate::platform::posix_tokenize`] with the one policy every caller on
/// the safety path needs: **when tokenization fails, fall back to
/// `split_whitespace` rather than skipping the check.** An unclosed quote must
/// never be a way to make a helper answer "nothing to see here". The fallback is
/// exactly the model these helpers used before conversion, so anything the old
/// model caught, the new one still catches.
///
/// The fallback is still reachable, but no longer *routinely* so. Until 2026-08-14
/// [`il3_offending_lead`] split a pipeline on a bare `|`, which handed
/// [`stage_trims`] fragments with unbalanced quotes by construction — `grep 'a|b' f`
/// yielded the stage `b' f`. Both splitters are quote-aware now, so unbalanced
/// fragments arrive only when the *user* supplied an unclosed quote, which is the
/// case the fallback exists for. Do not delete it on the strength of that: an
/// unclosed quote must still never let a check be skipped.
///
/// **Unlike [`shell_normalized`], this REPLACES the old token source rather than
/// unioning with it.** The union argument that makes `is_dangerous_command` safe
/// by construction does not transfer: these callers read *head tokens and flags*,
/// so quote-awareness changes which token is the head. Each conversion is a real
/// behaviour change, documented on the helper it applies to.
fn shell_tokens(cmd: &str) -> Vec<String> {
    crate::platform::posix_tokenize(cmd)
        .unwrap_or_else(|_| cmd.split_whitespace().map(str::to_string).collect())
}

/// The words of the command that one pipe stage runs: `shell_tokens` sliced at [`producer_index`],
/// so `env head -1` and `LC_ALL=C grep x` are judged as `head` and `grep`. Empty when the stage is
/// only a prefix.
pub(crate) fn stage_command(stage: &str) -> Vec<String> {
    split_stage(stage).1
}

/// The words of a pipe stage as (its assignments and wrappers, [`stage_command`]).
pub(crate) fn split_stage(stage: &str) -> (Vec<String>, Vec<String>) {
    let mut prefix = shell_tokens(stage);
    let command = prefix.split_off(producer_index(&prefix).min(prefix.len()));
    (prefix, command)
}

/// The words of the command a shell segment actually EXECUTES: `shell_tokens` sliced at
/// [`producer_index`], so both gates classify a segment by the same head.
///
/// The one thing an index cannot express is grouping glued to a word — `(cat src/x.rs)`
/// tokenizes as `(cat` — so a leading `(`/`{` is stripped from the head and the skip re-runs,
/// which also catches `( FOO=1 cat …)`. A trailing `)`/`}` is trimmed from the HEAD too: a
/// one-word group `(pytest)` is the single token `(pytest)`, and leaving `pytest)` as the head
/// matched nothing and let the pipe through. No command name ends in either character.
/// BUG docs/issues/archive/2026-09-24-source-gate-is-bypassed-by-a-keyword-or-group-prefix.md
fn executed_command(mut tokens: Vec<String>) -> Vec<String> {
    loop {
        let i = producer_index(&tokens).min(tokens.len());
        tokens.drain(..i);
        let Some(head) = tokens.first() else {
            return tokens;
        };
        let bare = head.trim_start_matches(['(', '{']);
        if bare.len() == head.len() {
            let trimmed = head.trim_end_matches([')', '}']);
            if !trimmed.is_empty() && trimmed.len() != head.len() {
                tokens[0] = trimmed.to_string();
            }
            return tokens;
        }
        if bare.is_empty() {
            tokens.remove(0);
        } else {
            tokens[0] = bare.to_string();
        }
    }
}
/// The command a source-gate segment RUNS, and whether `xargs` feeds it: [`executed_command`],
/// then — while that head is `xargs` — the command `xargs` itself runs.
///
/// Kept out of [`producer_index`] on purpose. That function is shared with IL-3, and an `xargs`
/// skip there would change what the pipe limiter counts as an unbounded producer for a reason
/// that has nothing to do with it. Only this gate cares that `xargs`'s reader gets its PATHS on
/// stdin: the segment names no file, so a path-based verdict finds nothing to refuse, and the
/// second field lets the caller refuse it on that ground instead.
/// docs/issues/archive/2026-09-30-source-gate-is-bypassed-by-background-ampersand-sudo-xargs-and-command-substitution.md
fn executed_reader_command(tokens: Vec<String>) -> (Vec<String>, bool) {
    let mut exec = executed_command(tokens);
    let mut stdin_fed = false;
    while exec.first().map(String::as_str) == Some("xargs") {
        exec = executed_command(strip_xargs_options(&exec[1..]));
        stdin_fed = true;
    }
    (exec, stdin_fed)
}

/// `xargs`'s own options removed, leaving the command it runs. Those that take their value as the
/// NEXT word are skipped with it (`-n 1`, `-I {}`, `--max-args 1`); a value glued on (`-n1`,
/// `-I{}`, `--max-args=1`) is one token and skipped like any flag, and so is `--`: the only input
/// it would change is a command NAMED with a leading `-`, which no test can express and no shell
/// user writes (mutation-probed 2026-09-30: dropping the `--` and lone `-` branches survived).
/// Unhandled, `xargs -n 1 cat` would read `1` as the command and allow the read.
fn strip_xargs_options(tokens: &[String]) -> Vec<String> {
    const VALUED: &[&str] = &[
        "-a",
        "-d",
        "-E",
        "-I",
        "-L",
        "-n",
        "-P",
        "-s",
        "--arg-file",
        "--delimiter",
        "--eof",
        "--max-args",
        "--max-lines",
        "--max-procs",
        "--max-chars",
    ];
    let mut i = 0;
    while let Some(t) = tokens.get(i) {
        if !t.starts_with('-') {
            break;
        }
        i += if VALUED.contains(&t.as_str()) { 2 } else { 1 };
    }
    tokens[i.min(tokens.len())..].to_vec()
}

/// Check if a command matches a dangerous pattern.
///
/// Returns the matched pattern description if dangerous, `None` if safe.
///
/// Patterns are matched against the raw command **and** its shell-normalized form
/// (see [`shell_normalized`]). Quote and escape tricks — `r''m -rf /`, `rm -r\f /` —
/// leave the raw string unmatchable while the shell still executes the destructive
/// command; the normalized pass reads it the way the shell will.
///
/// The union is deliberate and is what makes the second pass safe by construction:
/// the raw string catches shapes a token list does not, so matching only the
/// normalized form would LOSE catches. Every command this rejected before the
/// normalized pass existed, it still rejects — pinned by
/// `raw_only_matches_are_still_caught`. The sibling helpers in this file cannot use
/// that argument and do not: see [`shell_tokens`].
///
/// **Heredoc bodies are deliberately NOT stripped, unlike in [`detect_il3_violation`] and
/// [`check_source_file_access`].** Those gates analyse *syntax*, where a body is never a
/// pipeline stage or a filename argument, so removing it is sound. This gate asks what will
/// EXECUTE, and a body executes whenever the command consuming it is an interpreter —
/// `bash <<'EOF' … rm -rf / … EOF` runs its body. Adopting the siblings' carve-out here
/// would hide a real deletion behind a fix written for a false positive.
///
/// What the false positive gets instead is a **discriminating reason**: when a pattern
/// matched only inside a body, the description says so and quotes the opener, so
/// acknowledging is a judgement rather than a reflex. The stripped text below decides only
/// *where* a match was, never *whether* there was one.
/// (`docs/issues/archive/2026-08-31-dangerous-command-gate-scans-heredoc-body.md`.)
pub fn is_dangerous_command(command: &str, config: &PathSecurityConfig) -> Option<String> {
    if config.profile == SecurityProfile::Root {
        return None;
    }

    let normalized = shell_normalized(command);
    let mut haystacks: Vec<&str> = vec![command];
    if let Some(n) = normalized.as_deref() {
        haystacks.push(n);
    }

    // The same two haystacks with heredoc bodies removed — the "executable position" view.
    // Consulted ONLY after a match, to describe it. Never in the match decision itself.
    let stripped = strip_heredoc_bodies(command);
    let stripped_norm = shell_normalized(stripped.as_ref());
    let mut executable: Vec<&str> = vec![stripped.as_ref()];
    if let Some(n) = stripped_norm.as_deref() {
        executable.push(n);
    }
    let locate = |re: &Regex| -> String {
        if executable.iter().any(|h| re.is_match(h)) {
            String::new()
        } else {
            heredoc_body_note(command)
        }
    };

    // Check built-in dangerous patterns (cached). `Permissive` skips them; the patterns a
    // project lists in `security.shell_dangerous_patterns` below are its own explicit choice
    // and stay in force in both modes.
    static DANGEROUS_REGEXES: std::sync::OnceLock<Vec<(Regex, &'static str)>> =
        std::sync::OnceLock::new();
    let cached = DANGEROUS_REGEXES.get_or_init(|| {
        DEFAULT_DANGEROUS_PATTERNS
            .iter()
            .filter_map(|(pattern, desc)| Regex::new(pattern).ok().map(|re| (re, *desc)))
            .collect()
    });
    if config.guard_mode == GuardMode::Strict {
        for (re, description) in cached.iter() {
            if haystacks.iter().any(|h| re.is_match(h)) {
                return Some(format!("{description}{}", locate(re)));
            }
        }
    }

    // Check user-configured dangerous patterns.
    for pattern in &config.shell_dangerous_patterns {
        if let Ok(re) = Regex::new(pattern) {
            if haystacks.iter().any(|h| re.is_match(h)) {
                return Some(format!("matches custom pattern: {pattern}{}", locate(&re)));
            }
        }
    }

    None
}

/// The note appended when a dangerous pattern matched ONLY inside a heredoc body.
///
/// Quotes the **opener line verbatim** rather than naming "the consuming command". Naming it
/// would mean a first-token parse, which `env FOO=1 bash <<'EOF'` and `time bash <<'EOF'`
/// both defeat — and a confidently wrong command name is worse here than none, because the
/// entire purpose of the note is to let a reader decide whether the body is inert. The
/// opener line cannot be wrong; it is the text that was there.
fn heredoc_body_note(command: &str) -> String {
    let mut lines: Vec<&str> = scan_shell(command)
        .events
        .iter()
        .filter_map(|event| match event {
            ShellEvent::Heredoc(opener) => Some(opener.at),
            ShellEvent::LiveInDouble { .. } => None,
        })
        .map(|at| {
            let start = command[..at].rfind('\n').map_or(0, |newline| newline + 1);
            command[start..].lines().next().unwrap_or_default().trim()
        })
        .collect();
    lines.dedup();
    let openers: Vec<String> = lines
        .into_iter()
        .map(|l| {
            let mut head: String = l.chars().take(80).collect();
            if l.chars().count() > 80 {
                head.push('…');
            }
            head
        })
        .collect();

    let opened_by = if openers.is_empty() {
        String::new()
    } else {
        format!(" Opened by: {}.", openers.join(" | "))
    };

    format!(
        " — matched ONLY inside a heredoc body, never in executable position. A body is \
         inert data unless the command consuming it is an interpreter (bash, sh, zsh, ssh, \
         python …), in which case it runs and this flag is real.{opened_by} This gate \
         cannot tell those two apart, so it flags both rather than stripping bodies the way \
         the IL3 and source-file gates safely can. Read the opener, then acknowledge."
    )
}

/// Remove heredoc bodies from a command before a gate inspects it.
///
/// IL3 analyses the command as text, and a heredoc body is part of that text —
/// so a `git commit -F - <<'EOF' … EOF` whose *message* describes a piped
/// command trips the gate on a pipe the shell never interprets. The body is
/// data, not syntax; `<<'EOF'` is even single-quoted, so not so much as
/// parameter expansion applies to it.
///
/// Both the body and its terminator line are dropped. [`scan_shell`] says what a body is.
fn strip_heredoc_bodies(command: &str) -> std::borrow::Cow<'_, str> {
    if !command.contains("<<") {
        return std::borrow::Cow::Borrowed(command);
    }
    std::borrow::Cow::Owned(without(command, &scan_shell(command).bodies))
}

/// `command` as shell syntax: without heredoc bodies and without the words of its comments. The `#`
/// of a comment stays. For the gates that split a command and read its quotes themselves.
fn shell_syntax(command: &str) -> std::borrow::Cow<'_, str> {
    match shell_data(command) {
        data if data.is_empty() => std::borrow::Cow::Borrowed(command),
        data => std::borrow::Cow::Owned(without(command, &data)),
    }
}

/// [`shell_syntax`] with every byte offset kept: the heredoc bodies and the words of the comments are
/// spaces. For a caller that splices at an offset, as [`mask_heredoc_bodies`].
pub fn mask_shell_data(command: &str) -> std::borrow::Cow<'_, str> {
    match shell_data(command) {
        data if data.is_empty() => std::borrow::Cow::Borrowed(command),
        data => std::borrow::Cow::Owned(blanked(command, &data)),
    }
}

/// The heredoc bodies and the words of the comments of `command`, in order.
fn shell_data(command: &str) -> Vec<std::ops::Range<usize>> {
    if !command.contains("<<") && !command.contains('#') {
        return Vec::new();
    }
    let scan = scan_shell(command);
    let mut data = scan.bodies;
    data.extend(scan.comments);
    data.sort_by_key(|range| range.start);
    data
}

/// `command` with each byte of `ranges` a space, newlines kept. The ranges are in order and do not
/// overlap.
fn blanked(command: &str, ranges: &[std::ops::Range<usize>]) -> String {
    let mut out = String::with_capacity(command.len());
    let mut from = 0;
    for range in ranges {
        out.push_str(&command[from..range.start]);
        from = range.end;
        out.extend(
            command[range.clone()]
                .bytes()
                .map(|b| if b == b'\n' { '\n' } else { ' ' }),
        );
    }
    out.push_str(&command[from..]);
    debug_assert_eq!(out.len(), command.len(), "a mask keeps every byte offset");
    out
}

/// `command` without `ranges`, which are in order and do not overlap.
fn without(command: &str, ranges: &[std::ops::Range<usize>]) -> String {
    let mut out = String::with_capacity(command.len());
    let mut from = 0;
    for range in ranges {
        out.push_str(&command[from..range.start]);
        from = range.end;
    }
    out.push_str(&command[from..]);
    out
}

/// What the shell reads in a command. [`scan_shell`] makes it.
struct ShellScan {
    /// Per byte: true for plain command text and for a quote that opens in it, false inside quotes,
    /// comments, `${…}`, arithmetic and heredoc bodies, and for any other special character.
    code: Vec<bool>,
    /// The heredoc bodies in order, each with its terminator line.
    bodies: Vec<std::ops::Range<usize>>,
    /// The words of the comments in order, each from after its `#` to the end of the line.
    comments: Vec<std::ops::Range<usize>>,
    /// What the shell may expand, in order.
    events: Vec<ShellEvent>,
    /// The first backtick that opens a substitution.
    first_backtick: Option<usize>,
}

enum ShellEvent {
    Heredoc(HeredocOpener),
    /// A backtick or a `$` in the double quotes that open at `open`.
    LiveInDouble {
        open: usize,
    },
}

#[derive(Clone)]
struct HeredocOpener {
    /// The byte of its `<<`.
    at: usize,
    delimiter: String,
    /// No quote and no backslash in the delimiter word, so the shell expands the body.
    expands: bool,
    /// `<<-`: leading tabs of the terminator line do not count.
    strip_tabs: bool,
}

/// One open construct of [`scan_shell`]. `end` is where its text ends at the latest: the end of the
/// command, or the backtick that closes the substitution it stands in.
struct ShellFrame {
    end: usize,
    kind: ShellFrameKind,
}

enum ShellFrameKind {
    /// Commands: the whole text, or a substitution that `closer` ends.
    Commands {
        closer: Option<u8>,
        /// Open `(` of this frame.
        depth: usize,
        /// Open `case` statements, each with the `depth` it stands at: until its `esac`, a `)` there
        /// ends a pattern.
        cases: Vec<usize>,
        /// The `depth` in an open `a=(…)`: its words are elements, not commands.
        array: Option<usize>,
        /// The next byte starts a word, so a `#` there starts a comment.
        word_start: bool,
        /// The next word stands where a command can start, so it can be a keyword.
        command_start: bool,
        /// The words to come up to the `in` of a `case` head: 2 after `case`, 1 after its subject.
        case_head: u8,
        /// Heredocs whose body has not started.
        pending: Vec<HeredocOpener>,
    },
    Double {
        open: usize,
    },
    /// `${…}`, or the `[…]` of an assignment: no comment and no heredoc starts here.
    Parameter {
        /// `}` or `]`.
        closer: u8,
        in_double: bool,
        /// Whether `'` quotes. It does not in a word such as `"${x:-it's}"`.
        apostrophe_quotes: bool,
    },
}

impl ShellFrameKind {
    fn subscript() -> Self {
        Self::Parameter {
            closer: b']',
            in_double: false,
            apostrophe_quotes: true,
        }
    }

    fn commands(closer: Option<u8>) -> Self {
        Self::Commands {
            closer,
            depth: 0,
            cases: Vec::new(),
            array: None,
            word_start: true,
            command_start: true,
            case_head: 0,
            pending: Vec::new(),
        }
    }
}

/// Read `command` by the quote rules of the shell. The one lexer of the heredoc helpers and the
/// door gate, so the two cannot disagree about what is quoted and what opens a body.
///
/// - A `#` at the start of a word comments out the rest of its line. `$'…'` ends at the first
///   unescaped `'`.
/// - `$(…)`, `<(…)`, `${…}` and backticks start fresh quote rules, also inside double quotes, so the
///   heredoc of `"$(cat <<'EOF'` is one. Arithmetic is skipped: the `<<` of `$((1<<2))` opens nothing.
/// - Bodies start after the first newline outside quotes, in the order of their openers. A heredoc of
///   a substitution that closes before its newline goes before those that wait outside.
///
/// **Not read:** a delimiter word that holds a `$(…)`, or an escape in quotes; the pattern `b|esac)`;
/// a subscript with an escaped bracket or quote, or a nested quote; a shift in a subscript that holds
/// a newline or is longer than 200 bytes; a `case` after `function f {`, `coproc N {` or `]]`, with a
/// `<(…)` as its word, or with a backslash-newline at a keyword.
///
/// The open constructs are a heap stack, not recursion: a command nested very deep must not
/// overflow the stack of the server.
fn scan_shell(command: &str) -> ShellScan {
    use ShellFrameKind::*;
    let mut scan = ShellScan {
        code: vec![false; command.len()],
        bodies: Vec::new(),
        comments: Vec::new(),
        events: Vec::new(),
        first_backtick: None,
    };
    let closers = balancing_closers(command.as_bytes());
    let mut frames = vec![ShellFrame {
        end: command.len(),
        kind: ShellFrameKind::commands(None),
    }];
    let mut i = 0;
    while let Some(frame) = frames.last_mut() {
        let end = frame.end;
        let s = &command.as_bytes()[..end];
        let Some(&byte) = s.get(i) else {
            // The end of the text, or of the backticks, ends whatever is still open there.
            if let Commands {
                closer: Some(b'`'), ..
            } = frame.kind
            {
                i = end + 1;
            }
            leave_shell_frame(&mut frames);
            continue;
        };
        let next = s.get(i + 1).copied();
        let mut enter = None;
        match &mut frame.kind {
            Double { open } => match byte {
                b'\\' => i += 2,
                b'"' => {
                    i += 1;
                    frames.pop();
                }
                b'$' | b'`' => {
                    // One event for a word: its opening quote decides, not how often it expands.
                    if !matches!(scan.events.last(), Some(ShellEvent::LiveInDouble { open: last }) if last == open)
                    {
                        scan.events.push(ShellEvent::LiveInDouble { open: *open });
                    }
                    (i, enter) = shell_expansion(s, &closers, i, true);
                }
                _ => i += 1,
            },
            Parameter {
                closer,
                in_double,
                apostrophe_quotes,
            } => match byte {
                b'\\' => i += 2,
                _ if byte == *closer => {
                    i += 1;
                    frames.pop();
                }
                b'[' if *closer == b']' => {
                    enter = Some(ShellFrameKind::subscript());
                    i += 1;
                }
                b'\'' if *apostrophe_quotes => i = closing_quote(s, i + 1, b'\'', false) + 1,
                b'$' if *apostrophe_quotes && next == Some(b'\'') => {
                    i = closing_quote(s, i + 2, b'\'', true) + 1;
                }
                b'"' => {
                    enter = Some(Double { open: i });
                    i += 1;
                }
                b'$' | b'`' => (i, enter) = shell_expansion(s, &closers, i, *in_double),
                b'<' | b'>' if !*in_double && next == Some(b'(') => {
                    enter = Some(ShellFrameKind::commands(Some(b')')));
                    i += 2;
                }
                _ => i += 1,
            },
            Commands {
                closer,
                depth,
                cases,
                array,
                word_start,
                command_start,
                case_head,
                pending,
            } => {
                let first = std::mem::replace(word_start, b" \t\n;&|()<>".contains(&byte));
                scan.code[i] = matches!(byte, b'\'' | b'"');
                if b"\n;&|()".contains(&byte) {
                    // `>&` and `>|` are redirections.
                    let redirects =
                        b"&|".contains(&byte) && i > 0 && s[i - 1] == b'>' && scan.code[i - 1];
                    *command_start = array.is_none() && !redirects;
                } else if b"<>".contains(&byte) {
                    // No keyword follows a redirection.
                    *command_start = false;
                } else if first && !b" \t#".contains(&byte) && !s[i..].starts_with(b"\\\n") {
                    let word = shell_word(&s[i..]);
                    let keyword = std::mem::replace(command_start, false);
                    match (*case_head, word) {
                        (1, b"in") => {
                            cases.push(*depth);
                            *command_start = true;
                        }
                        // `case)` and `case|` are patterns.
                        (0, b"case") if keyword => {
                            let after = s[i + word.len()..].trim_ascii_start().first();
                            if !matches!(after, Some(b')' | b'|')) {
                                *case_head = 3;
                            }
                        }
                        (0, _) if keyword => {
                            if word == b"esac" {
                                cases.pop();
                            }
                            *command_start = BEFORE_A_COMMAND.contains(&word);
                        }
                        _ => {}
                    }
                    *case_head = case_head.saturating_sub(1);
                }
                match byte {
                    b'\\' => {
                        // A backslash-newline is no character at all.
                        *word_start = first && next == Some(b'\n');
                        i += 2;
                    }
                    b'\'' => i = closing_quote(s, i + 1, b'\'', false) + 1,
                    b'$' if next == Some(b'\'') => i = closing_quote(s, i + 2, b'\'', true) + 1,
                    b'"' => {
                        enter = Some(Double { open: i });
                        i += 1;
                    }
                    b'$' | b'`' => (i, enter) = shell_expansion(s, &closers, i, false),
                    b'#' if first => {
                        let from = i + 1;
                        i = line_end(s, i);
                        scan.comments.push(from..i);
                    }
                    b'<' if s.get(past_joins(s, i + 1)) == Some(&b'<') => {
                        let after = past_joins(s, past_joins(s, i + 1) + 1);
                        if s.get(after) == Some(&b'<') {
                            // `<<<word` is a here-string: no body.
                            i = after + 1;
                        } else if let Some((opener, after)) = heredoc_opener(s, i, after) {
                            pending.push(opener.clone());
                            scan.events.push(ShellEvent::Heredoc(opener));
                            *word_start = false;
                            i = after;
                        } else {
                            i = after;
                        }
                    }
                    b'[' if (!first || array.is_some()) && opens_subscript(s, &closers, i) => {
                        enter = Some(ShellFrameKind::subscript());
                        i += 1;
                    }
                    b'<' | b'>' if next == Some(b'(') => {
                        *word_start = false;
                        enter = Some(ShellFrameKind::commands(Some(b')')));
                        i += 2;
                    }
                    b'\n' => {
                        i += 1;
                        for opener in pending.drain(..) {
                            let after = heredoc_end(s, i, &opener, *closer == Some(b')'));
                            scan.bodies.push(i..after);
                            i = after;
                        }
                    }
                    b'(' => match arithmetic_end(s, &closers, i) {
                        Some(after) => i = after,
                        None => {
                            *depth += 1;
                            if i > 0 && s[i - 1] == b'=' {
                                *array = Some(*depth);
                                *command_start = false;
                            }
                            i += 1;
                        }
                    },
                    b')' => {
                        i += 1;
                        if cases.last() == Some(depth) {
                            // The end of a pattern.
                        } else if *depth > 0 {
                            if *array == Some(*depth) {
                                *array = None;
                            }
                            *depth -= 1;
                        } else if *closer == Some(b')') {
                            leave_shell_frame(&mut frames);
                        }
                    }
                    _ => {
                        scan.code[i] = true;
                        i += 1;
                    }
                }
            }
        }
        if let Some(kind) = enter {
            // Only backticks bound the text of what stands in them.
            let end = match kind {
                Commands {
                    closer: Some(b'`'), ..
                } => {
                    scan.first_backtick.get_or_insert(i - 1);
                    closing_quote(s, i, b'`', true)
                }
                _ => end,
            };
            frames.push(ShellFrame { end, kind });
        }
    }
    scan
}

/// Close the innermost frame. A heredoc whose body has not started there waits in the commands
/// around it, before those that already wait.
fn leave_shell_frame(frames: &mut Vec<ShellFrame>) {
    let Some(ShellFrame {
        kind: ShellFrameKind::Commands { pending: inner, .. },
        ..
    }) = frames.pop()
    else {
        return;
    };
    let outer = frames
        .iter_mut()
        .rev()
        .find_map(|frame| match &mut frame.kind {
            ShellFrameKind::Commands { pending, .. } => Some(pending),
            _ => None,
        });
    if let Some(outer) = outer {
        outer.splice(0..0, inner);
    }
}

/// Step over the `$` or the backtick at `at`: the byte to read next, and the construct that starts
/// there, if one does.
fn shell_expansion(
    s: &[u8],
    closers: &[Option<usize>],
    at: usize,
    in_double: bool,
) -> (usize, Option<ShellFrameKind>) {
    if s[at] == b'`' {
        return (at + 1, Some(ShellFrameKind::commands(Some(b'`'))));
    }
    if let Some(after) = arithmetic_end(s, closers, at + 1) {
        return (after, None);
    }
    match s.get(at + 1) {
        Some(b'(') => (at + 2, Some(ShellFrameKind::commands(Some(b')')))),
        Some(b'{') => {
            // In double quotes an apostrophe quotes only in a pattern: `"${x%'"'}"`.
            let mut operator = at + 2;
            while s
                .get(operator)
                .is_some_and(|b| b.is_ascii_alphanumeric() || b"_@*!".contains(b))
            {
                operator += 1;
            }
            if s.get(operator) == Some(&b'[') {
                operator = closers[operator].map_or(operator, |close| close + 1);
            }
            let pattern = s.get(operator).is_some_and(|b| b"#%/^,".contains(b));
            let kind = ShellFrameKind::Parameter {
                closer: b'}',
                in_double,
                apostrophe_quotes: !in_double || pattern,
            };
            (at + 2, Some(kind))
        }
        // `$$` is the process id, so its second `$` expands nothing.
        Some(b'$') => (at + 2, None),
        _ => (at + 1, None),
    }
}

/// For each `(` and each `[` of `s`, the byte of the `)` or `]` that balances it, quotes not read. One
/// pass, so that a text with many open ones does not make the scan quadratic.
fn balancing_closers(s: &[u8]) -> Vec<Option<usize>> {
    let mut closers = vec![None; s.len()];
    let (mut parens, mut brackets) = (Vec::new(), Vec::new());
    for (i, &byte) in s.iter().enumerate() {
        let opened = match byte {
            b'(' => {
                parens.push(i);
                None
            }
            b'[' => {
                brackets.push(i);
                None
            }
            b')' => parens.pop(),
            b']' => brackets.pop(),
            _ => None,
        };
        if let Some(open) = opened {
            closers[open] = Some(i);
        }
    }
    closers
}

/// The byte after the arithmetic whose `((` or `[` stands at `at`. `((` is arithmetic only when the
/// `)` of its inner parenthesis is followed at once by the second one.
fn arithmetic_end(s: &[u8], closers: &[Option<usize>], at: usize) -> Option<usize> {
    match s.get(at..)? {
        [b'[', ..] => closers[at].filter(|&close| close < s.len()).map(|c| c + 1),
        [b'(', b'(', ..] => closers[at + 1]
            .map(|close| close + 1)
            .filter(|&outer| s.get(outer) == Some(&b')'))
            .map(|outer| outer + 1),
        _ => None,
    }
}

/// The byte of the next `quote` from `from` on, or the end of `s`. With `escapes`, a backslash
/// protects the byte after it.
fn closing_quote(s: &[u8], from: usize, quote: u8, escapes: bool) -> usize {
    let mut i = from;
    while i < s.len() && s[i] != quote {
        i += if escapes && s[i] == b'\\' { 2 } else { 1 };
    }
    i.min(s.len())
}

/// The byte of the next newline from `from` on, or the end of `s`.
fn line_end(s: &[u8], from: usize) -> usize {
    closing_quote(s, from, b'\n', false)
}

/// The keywords after which a command, or the keyword that ends one, can stand.
const BEFORE_A_COMMAND: &[&[u8]] = &[
    b"if", b"then", b"elif", b"else", b"while", b"until", b"do", b"!", b"{", b"time", b"coproc",
    b"fi", b"}", b"done", b"esac",
];

/// The word that `s` starts with, quotes not read: up to the first blank or operator.
fn shell_word(s: &[u8]) -> &[u8] {
    let end = s.iter().position(|b| b" \t\n;&|()<>".contains(b));
    &s[..end.unwrap_or(s.len())]
}

/// Whether the `[` at `at` opens the subscript of an assignment, `a[1<<2]=x`: its `<<` is a shift.
/// A longer one than 200 bytes is not looked for, so that the scan stays linear.
fn opens_subscript(s: &[u8], closers: &[Option<usize>], at: usize) -> bool {
    let Some(close) = closers[at].filter(|close| close - at <= 200) else {
        return false;
    };
    let Some(assigns) = s.get(close + 1..) else {
        return false;
    };
    // `closers` does not read quotes: with an odd count, one of them ends after the `]`.
    let open = |quote: u8| s[at..close].iter().filter(|&&b| b == quote).count() % 2 == 1;
    (assigns.starts_with(b"=") || assigns.starts_with(b"+="))
        && !(open(b'"') || open(b'\'') || s[at..close].contains(&b'\n'))
}

/// The first byte from `i` on that starts no backslash-newline, which is no character at all.
fn past_joins(s: &[u8], mut i: usize) -> usize {
    while s.get(i..).is_some_and(|rest| rest.starts_with(b"\\\n")) {
        i += 2;
    }
    i
}

/// The heredoc that the `<<` at `at` opens, and the byte after its delimiter word; `i` is the byte
/// after the `<<`. The word runs to an unquoted blank, newline or one of `; & | < > ( )`. `None`
/// when no word follows on the line.
fn heredoc_opener(s: &[u8], at: usize, mut i: usize) -> Option<(HeredocOpener, usize)> {
    let strip_tabs = s.get(i) == Some(&b'-');
    i += usize::from(strip_tabs);
    i = past_joins(s, i);
    while matches!(s.get(i), Some(b' ' | b'\t')) {
        i = past_joins(s, i + 1);
    }
    let from = i;
    let mut word = Vec::new();
    let mut expands = true;
    while let Some(&byte) = s.get(i).filter(|b| !b" \t\n;&|<>()".contains(b)) {
        let next = s.get(i + 1).copied();
        match byte {
            // `$'…'` and `$"…"`: the `$` belongs to the quote.
            b'$' if matches!(next, Some(b'\'' | b'"')) => i += 1,
            b'\'' | b'"' => {
                let close = closing_quote(s, i + 1, byte, false);
                word.extend(&s[i + 1..close]);
                expands = false;
                i = close + 1;
            }
            b'\\' => {
                // A backslash-newline is no character at all, so it quotes nothing.
                if next != Some(b'\n') {
                    word.extend(next);
                    expands = false;
                }
                i += 2;
            }
            _ => {
                word.push(byte);
                i += 1;
            }
        }
    }
    let opener = HeredocOpener {
        at,
        delimiter: String::from_utf8_lossy(&word).into_owned(),
        expands,
        strip_tabs,
    };
    (i > from).then_some((opener, i.min(s.len())))
}

/// The byte after the heredoc body that starts at `from`, terminator line included. The terminator
/// is the exact delimiter; in a body that expands, a backslash-newline joins two lines first. In
/// `$(…)` the closing `)` may stand on the terminator's line: then the body ends at the delimiter.
fn heredoc_end(s: &[u8], from: usize, opener: &HeredocOpener, in_substitution: bool) -> usize {
    let delimiter = opener.delimiter.as_bytes();
    let mut i = from;
    while i < s.len() {
        let mut line = Vec::new();
        let (start, end) = loop {
            let end = line_end(s, i);
            line.extend(&s[i..end]);
            let escaped = s[i..end].iter().rev().take_while(|&&b| b == b'\\').count() % 2 == 1;
            if !(opener.expands && escaped && end < s.len()) {
                break (i, end);
            }
            line.pop();
            i = end + 1;
        };
        let tabs = match opener.strip_tabs {
            true => line.iter().take_while(|&&b| b == b'\t').count(),
            false => 0,
        };
        if let Some(rest) = line[tabs..].strip_prefix(delimiter) {
            if rest.is_empty() {
                return (end + 1).min(s.len());
            }
            if in_substitution && rest.contains(&b')') {
                return start.max(end.saturating_sub(rest.len()));
            }
        }
        i = end + 1;
    }
    s.len()
}

/// Blank out heredoc bodies **in place**, preserving every byte offset.
///
/// The sibling of [`strip_heredoc_bodies`], and the difference is the entire reason it
/// exists: that one *removes* body lines, which serves a yes/no gate perfectly and is
/// useless to a caller that must then splice at an offset the scan returned. Removing
/// bytes moves every later index. Replacing each body byte with a space keeps `len()`
/// and every index identical, so an offset found in the masked string addresses the same
/// character in the original.
///
/// That is what `run_command`'s tee instrumentation needs. It asks
/// `detect_terminal_filter` for the byte offset of the last pipe and splices
/// `| tee '<tmp>' |` there — and `detect_terminal_filter`, though quote-aware, has no
/// notion of a heredoc, so a `|` in a heredoc *body* read as a pipeline stage. The body
/// is data destined for a file, so the rewrite landed in written content: measured
/// 2026-08-19, a documentation line was written as
/// `git log --all -p | git patch-id --stable | tee '/tmp/codescout-unfiltered-hUMfFa' | grep …`,
/// a temp path that will never exist, recorded in a permanent file as an instruction.
/// Exit code 0, no warning. See
/// `docs/issues/archive/2026-08-19-run-command-rewrites-pipes-inside-heredoc-content.md`.
///
/// Masking rather than skipping-on-`<<` (the bug's own cheaper suggestion) keeps
/// instrumentation working where the pipe is real — `cat <<'EOF' | grep x` pipes on the
/// opener line, outside any body.
///
/// Multi-byte characters are replaced by as many spaces as they occupy, not one, or the
/// offsets this function exists to preserve would shift on the first non-ASCII byte in a
/// heredoc.
pub fn mask_heredoc_bodies(command: &str) -> std::borrow::Cow<'_, str> {
    if !command.contains("<<") {
        return std::borrow::Cow::Borrowed(command);
    }
    std::borrow::Cow::Owned(blanked(command, &scan_shell(command).bodies))
}

/// The backticked text in a `git commit` message that the shell will EVALUATE, or
/// `None` when there is none.
///
/// `run_command` hands its input to `sh -c`, so a commit message written in this
/// project's house style — symbols and paths in backticks — has those backticks run as
/// command substitution before `git` ever sees them. When the backticked text is not a
/// command the shell says so and [`crate::tools::run_command::output`]'s substitution
/// diagnostic names the cause. When it *is* a command it runs, its stdout is spliced
/// into the message, and nothing reports anything. That silent half is what this gate
/// exists for, and it is not hypothetical: `da5176d5`'s committed message permanently
/// reads `per memory  §` because `` `conventions` `` was executed, matched no command,
/// and substituted empty.
///
/// **Both scoping decisions were settled by measuring `.codescout/usage.db` (9,790
/// `run_command` calls), not argued:**
///
/// - **Heredoc bodies are stripped first.** 283 of the 291 backtick-bearing `git commit`
///   calls put the message in a heredoc, where the shell evaluates nothing. Inspecting
///   the raw string would reject 283 correct commands to catch 2 — the false positive
///   that matters here is exposure, not intent.
/// - **Only the message-flag shape is examined.** Backticks inside a commit message are
///   never intended as substitution (0 of 291), but elsewhere on a command line a
///   backtick may be a deliberate one, so this does not look there.
///
/// A backtick counts as evaluated unless it is inside single quotes or backslash-escaped.
/// Both are protections the shell honours, and the escaped form is already in use in the
/// corpus as the manual workaround — flagging it would punish the fix.
///
/// See `docs/issues/archive/2026-08-16-run-command-backticks-substituted-in-quoted-message.md`.
pub fn commit_message_backtick_hazard(command: &str) -> Option<String> {
    let stripped = strip_heredoc_bodies(command);
    let s: &str = stripped.as_ref();

    // `-m`, `-am`, `-a -m`, `--message`, `--message=`. Bounded repetition keeps a long
    // command from turning this into a scan of the whole string.
    static COMMIT_MESSAGE_FLAG: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = COMMIT_MESSAGE_FLAG.get_or_init(|| {
        Regex::new(r"(?s)\bcommit\b.{0,200}?\s(?:-[A-Za-z]*m|--message)[\s=]")
            .expect("COMMIT_MESSAGE_FLAG regex compiles")
    });
    if !re.is_match(s) {
        return None;
    }

    let rest = &command[scan_shell(command).first_backtick? + 1..];
    let inner = rest.split('`').next().unwrap_or(rest);
    Some(inner.chars().take(40).collect())
}

/// What the shell would expand in a `codescout call` / `codescout box` / `codescout doc
/// create|update` command before codescout reads its text. See [`door_shell_hazard`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DoorShellHazard {
    /// A heredoc whose delimiter is bare (`<<EOF`, `<<-EOF`): the shell runs backticks
    /// and expands `$` in its body.
    UnquotedHeredoc { delimiter: String },
    /// A double-quoted JSON argument (a double-quoted word starting with `{`) holding an
    /// unescaped backtick or `$`. `excerpt` is the first 40 characters of the word.
    DoubleQuotedJson { excerpt: String },
    /// A double-quoted word that directly follows `--body` (`--body "…"` or `--body="…"`) in a
    /// `codescout doc create|update` command, holding an unescaped backtick or `$`. `excerpt`
    /// is the first 40 characters of the word.
    DoubleQuotedBody { excerpt: String },
}

/// Which door invocations a command runs: outside quotes, comments and heredoc bodies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DoorInvocations {
    /// `codescout call …` or `codescout box …`.
    pub call_or_box: bool,
    /// `codescout box …`.
    pub box_verb: bool,
    /// `codescout call …`.
    pub call_verb: bool,
    /// `codescout doc create …` or `codescout doc update …`.
    pub doc_verb: bool,
}

/// The text of a door invocation. [`door_invocations_in`] and [`door_shell_refusal`] share it, so
/// the two cannot disagree about where the first door call can stand.
fn door_invocation() -> &'static Regex {
    static DOOR_INVOCATION: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    DOOR_INVOCATION.get_or_init(|| {
        Regex::new(
            r#"(?:^|[\s;&|(])((?:\S*/)?codescout|'(?:[^\s']*/)?codescout'|"(?:[^\s"]*/)?codescout")\s+(?:(call)|(box)|(doc\s+(?:create|update)))\b"#,
        )
        .expect("DOOR_INVOCATION regex compiles")
    })
}

/// The matches of [`door_invocation`] in `command`. `box/x` and `box-old` are other words.
fn door_words(command: &str) -> impl Iterator<Item = regex::Captures<'_>> {
    door_invocation().captures_iter(command).filter(|cap| {
        let end = cap.get(0).map_or(0, |whole| whole.end());
        !command[end..].starts_with(['/', '-', '.'])
    })
}

/// The door invocations in `command`, which `scan` read.
fn door_invocations_in(command: &str, scan: &ShellScan) -> DoorInvocations {
    let mut found = DoorInvocations {
        call_or_box: false,
        box_verb: false,
        call_verb: false,
        doc_verb: false,
    };
    for cap in door_words(command) {
        let Some(word) = cap.get(1) else { continue };
        // The opening quote of a path that is quoted whole. Else the last byte, because a prefix may
        // be quoted or start with a `$`: `$HOME/bin/codescout`.
        let at = match word.as_str().ends_with(['\'', '"']) {
            true => word.start(),
            false => word.end() - 1,
        };
        if !scan.code[at] {
            continue;
        }
        if cap.get(4).is_some() {
            found.doc_verb = true;
        } else {
            found.call_or_box = true;
            found.call_verb |= cap.get(2).is_some();
            found.box_verb |= cap.get(3).is_some();
        }
    }
    found
}

/// Which door invocations `command` runs. `run_command` uses it to pick the hint for the verb the
/// agent ran.
pub fn door_invocations(command: &str) -> DoorInvocations {
    door_invocations_in(command, &scan_shell(command))
}

/// True when `s[..quote]` ends in `--body ` or `--body=` (the flag as a whole word), so the
/// double quote at `quote` opens the body word. A backslash-newline may stand between them.
fn quote_follows_body_flag(s: &str, quote: usize) -> bool {
    let mut head = &s[..quote];
    // Whether a blank stands between: a backslash-newline alone is no character at all.
    let mut blank = false;
    loop {
        let trimmed = head.trim_end();
        let gap = &head[trimmed.len()..];
        match (gap.strip_prefix('\n'), trimmed.strip_suffix('\\')) {
            (Some(rest), Some(before)) => {
                blank |= !rest.is_empty();
                head = before;
            }
            _ => {
                blank |= !gap.is_empty();
                head = trimmed;
                break;
            }
        }
    }
    let flag = match head.strip_suffix('=') {
        Some(flag) if !blank => flag,
        None if blank => head,
        _ => return false,
    };
    flag.strip_suffix("--body")
        .is_some_and(|head| head.chars().next_back().is_none_or(char::is_whitespace))
}

/// The shell expansion hazard in a `codescout call` / `codescout box` / `codescout doc
/// create|update` command, or `None` when there is none.
///
/// `run_command` hands its input to `sh -c`. The door verbs take a markdown body, and
/// markdown carries backticks and `$`. Put that body in an unquoted heredoc, a double-quoted
/// JSON argument or a double-quoted `--body` and the shell runs the backticks and expands the
/// `$` before codescout reads a byte, with no report. Same shape and same reason as
/// [`commit_message_backtick_hazard`], so the scan is built the same way.
///
/// **Checked** (only when the command runs `codescout call`, `codescout box`, `codescout doc
/// create` or `codescout doc update` outside quotes, comments and heredoc bodies, with or without
/// a path prefix; the words inside an `echo "see codescout box docs"` are not an invocation):
///
/// - An unquoted `<<` / `<<-` whose delimiter word, any word, holds no quote and no backslash:
///   [`DoorShellHazard::UnquotedHeredoc`]. `<<'EOF'`, `<<"EOF"`, `<<\EOF` and `<<E'O'F` are safe
///   and pass; `<<<` takes no body.
/// - A double-quoted word that starts with `{` and holds an unescaped backtick or `$`, in a
///   `codescout call` / `codescout box` command: [`DoorShellHazard::DoubleQuotedJson`]. A doc
///   verb takes no JSON argument word, so this check does not run for `codescout doc …`.
/// - For `codescout doc create|update`, a double-quoted word that directly follows `--body`
///   (`--body "…"` or `--body="…"`) and holds an unescaped backtick or `$`:
///   [`DoorShellHazard::DoubleQuotedBody`]. `--body -` (stdin) and `--body '…'` pass.
///
/// **Not checked:** any other argument (`--project "$PWD"` or `--title "$X"` may expand on
/// purpose), a JSON word that starts in single quotes and takes a value in double quotes
/// (`'{"id":"'"$ID"'"}'`), `codescout doc get|find|…`, and anything inside single quotes, an apostrophe in a
/// single-quoted body included. [`scan_shell`] decides what is quoted, a comment or a body.
pub fn door_shell_hazard(command: &str) -> Option<DoorShellHazard> {
    let scan = scan_shell(command);
    let found = door_invocations_in(command, &scan);
    if !found.call_or_box && !found.doc_verb {
        return None;
    }
    scan.events.iter().find_map(|event| match event {
        ShellEvent::Heredoc(opener) => opener.expands.then(|| DoorShellHazard::UnquotedHeredoc {
            delimiter: opener.delimiter.clone(),
        }),
        ShellEvent::LiveInDouble { open } => {
            let word = &command[open + 1..];
            // The body word is the more specific diagnosis: it wins over the JSON wording.
            if found.doc_verb && quote_follows_body_flag(command, *open) {
                Some(DoorShellHazard::DoubleQuotedBody {
                    excerpt: word.chars().take_while(|&c| c != '"').take(40).collect(),
                })
            } else if found.call_or_box && word.starts_with('{') {
                Some(DoorShellHazard::DoubleQuotedJson {
                    excerpt: word.chars().take(40).collect(),
                })
            } else {
                None
            }
        }
    })
}

/// The door gate of `run_command`: the refusal of [`door_shell_hazard`] and the live text that
/// keeps the command from the exemption, or `None` when the command may run.
///
/// It refuses only when [`door_tail_live_text`] finds live text in the tail that starts at the
/// first place the gate judges ([`door_tail_start`] from 0). What the gate found then decides the
/// rest:
///
/// - **A heredoc:** a `"{` or a `--body "` in front of the first [`door_invocation`] does not start
///   the tail, so JSON text of an earlier command does not put a safe heredoc under the gate. The
///   gate reads from the left and stops at its first hazard, so it has already passed every word
///   before that opener. A `<<` counts wherever it stands: a redirection may precede the command
///   word.
/// - **A JSON or `--body` word:** the refusal stands, also when the word is in front of the door
///   call, because its text can still reach it (`J="{…}"; codescout call doc "$J"`, or a pipe). The
///   live text is the first one from that word on, or the first one of the tail when there is none.
///   The word is found again by its excerpt, at the first match in the tail.
pub fn door_shell_refusal(command: &str) -> Option<(DoorShellHazard, String)> {
    let hazard = door_shell_hazard(command)?;
    let judged = door_tail_start(command, 0).unwrap_or(0);
    let first = door_tail_live_text(command, judged)?;
    let live = match &hazard {
        DoorShellHazard::UnquotedHeredoc { .. } => {
            let door = door_words(command)
                .next()
                .and_then(|cap| cap.get(0))
                .map_or(0, |found| found.start());
            match door_tail_start(command, door) {
                Some(at) => door_tail_live_text(command, at)?,
                None => first,
            }
        }
        DoorShellHazard::DoubleQuotedJson { excerpt }
        | DoorShellHazard::DoubleQuotedBody { excerpt } => command[judged..]
            .find(excerpt.as_str())
            .and_then(|at| door_tail_live_text(command, judged + at))
            .unwrap_or(first),
    };
    Some((hazard, live))
}

/// The exemption from [`door_shell_hazard`]: `None` when the shell expands nothing in the
/// **tail**, `command[start..]`, but names that the command itself sets before it, else the text
/// from the first live character on, cut at the first line break and at 40 characters.
///
/// It reads the raw text and never asks where a heredoc or a word ends, so it stays safe when
/// it is wrong about that. [`door_tail_start`] says where the tail starts; it runs to the end of
/// the command.
///
/// In the tail a backslash protects the next character, and live is: a backtick; a `$` before
/// `( { [ 0-9 @ * # ? $ ! - \`; and `$NAME`, unless the command sets `NAME` before the tail,
/// at command position. `${NAME}` of such a name passes too; a backslash-newline right after a
/// name does not.
///
/// **Not protected:** an assignment that did not run or ran in a subshell (`false && K=1`,
/// `(K=1)`), or that is text in an earlier quoted string or quoted heredoc; `K=v cmd <<EOF`
/// with `$K`; a name set but empty; text that only looks like an assignment (an argument on a
/// continued line, `echo export K=1`) or a prefix of an earlier command (`K=1 cmd; … $K`);
/// `\\` and backslash-newline in a body are still changed by the shell; when the gate names a
/// heredoc, a live `"{` or `--body "` word in front of the first [`door_invocation`] that it does
/// not judge for this verb (JSON beside a doc verb), as without the heredoc.
/// What [`door_shell_hazard`] passes alone still passes.
///
/// **Refused although fine, on purpose:** a later `$(…)`, a backtick in a later quoted
/// heredoc, a name set after the tail starts, a live text between a `"{` in an unrelated string
/// after the first door call and a safe heredoc.
fn door_tail_live_text(command: &str, start: usize) -> Option<String> {
    let known = names_set_in(&command[..start]);
    let tail = &command[start..];
    let live = |at: usize| {
        tail[at..]
            .chars()
            .take_while(|&c| c != '\n')
            .take(40)
            .collect::<String>()
    };
    let mut i = 0;
    while let Some(c) = tail[i..].chars().next() {
        let next = i + c.len_utf8();
        let after = &tail[next..];
        i = next;
        match c {
            '\\' => i += after.chars().next().map_or(0, char::len_utf8),
            '`' => return Some(live(next - 1)),
            '$' => {
                let braced = after.strip_prefix('{');
                let name = leading_name(braced.unwrap_or(after));
                // The bytes of `NAME` or `{NAME}`; `None` when this is neither.
                let len = match braced {
                    Some(inner) => inner[name.len()..]
                        .starts_with('}')
                        .then_some(name.len() + 2),
                    None => Some(name.len()),
                };
                match len.filter(|_| !name.is_empty()) {
                    Some(len) if known.contains(name) && !after[len..].starts_with("\\\n") => {
                        i += len;
                    }
                    Some(_) => return Some(live(next - 1)),
                    None if after.starts_with(|c: char| {
                        c.is_ascii_digit() || "({[@*#?$!-\\".contains(c)
                    }) =>
                    {
                        return Some(live(next - 1));
                    }
                    None => {}
                }
            }
            _ => {}
        }
    }
    None
}

/// The byte where the tail of [`door_tail_live_text`] starts, or `None` when nothing starts one:
/// the first of these, quoted or not.
///
/// - Anywhere in `command`: a `<<` opener that is not visibly quoted (`<<'EOF'`, `<<"EOF"` and
///   `<<\EOF` are not starts; the last two characters of `<<<` are one), or an opener split by a
///   backslash-newline.
/// - At `words_from` or after it: `"{`, or `--body "`.
///
/// With `words_from` 0, every place the gate judges lies in the tail. [`door_shell_refusal`] says
/// when a later one is safe.
fn door_tail_start(command: &str, words_from: usize) -> Option<usize> {
    static BODY_WORD: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let body_word = BODY_WORD.get_or_init(|| {
        Regex::new(r#"--body(?:[=\s]|\\\n)(?:\s|\\\n)*""#).expect("BODY_WORD regex compiles")
    });
    // Every position, overlapping: in `\<<<EOF` bash reads `\<` and then `<<EOF`.
    let pairs = command.as_bytes().windows(2).enumerate();
    let opener = pairs
        .filter(|(_, pair)| pair == b"<<")
        .map(|(at, _)| at)
        .find(|&at| {
            let after = &command[at + 2..];
            // Neither followed by a third `<` nor a delimiter the reader sees quoted.
            if after.starts_with('<') {
                return false;
            }
            let word = after
                .strip_prefix('-')
                .unwrap_or(after)
                .trim_start_matches([' ', '\t']);
            let escaped = word
                .strip_prefix('\\')
                .is_some_and(|rest| !rest.is_empty() && !rest.starts_with('\n'));
            !(word.starts_with(['\'', '"']) || escaped)
        });
    let words = &command[words_from..];
    [
        opener,
        command.find("<\\\n"),
        words.find("\"{").map(|at| words_from + at),
        body_word
            .find(words)
            .map(|found| words_from + found.start()),
    ]
    .into_iter()
    .flatten()
    .min()
}

/// The names that `code` sets at command position: `NAME=`, `NAME+=`, `for NAME in` and
/// `[while] [IFS=…] read [-flags] NAME…`.
fn names_set_in(code: &str) -> std::collections::HashSet<&str> {
    static SETS: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let sets = SETS.get_or_init(|| {
        // `read` comes first, or `IFS=` would be taken as the assignment.
        Regex::new(
            r"(?:^|[;&|({\n]|\b(?:do|then|else|export|local)[ \t])[ \t]*(?:(?:while[ \t]+)?(?:IFS=\S*[ \t]+)?read[ \t]+((?:-[A-Za-z0-9_]+[ \t]+)*[A-Za-z_][A-Za-z0-9_ \t]*)|for[ \t]+([A-Za-z_][A-Za-z0-9_]*)[ \t]+in\b|([A-Za-z_][A-Za-z0-9_]*)\+?=)",
        )
        .expect("SETS regex compiles")
    });
    let mut names = std::collections::HashSet::new();
    for cap in sets.captures_iter(code) {
        let Some(found) = cap.get(1).or_else(|| cap.get(2)).or_else(|| cap.get(3)) else {
            continue;
        };
        names.extend(
            found
                .as_str()
                .split_whitespace()
                .filter(|word| !word.starts_with('-')),
        );
    }
    names
}

/// The ASCII shell name that `text` starts with, or `""`.
fn leading_name(text: &str) -> &str {
    if !text.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
        return "";
    }
    let end = text
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(text.len());
    &text[..end]
}

/// The `pgrep -f` clause of a wait loop that can never end, or `None`.
///
/// `run_command` hands its input to `sh -c`, so the shell's own command line carries the whole
/// command, pattern included. `pgrep -f` matches against full command lines, finds that shell,
/// and the loop sees a process that never exits (`while pgrep -f X`), or one that was always
/// there (`until pgrep -f X`). `pgrep` excludes only itself. The documented remedy is to wait on
/// a pid, or to write one pattern character as a bracket class, which does not match its own
/// text (`get_guide("progressive-disclosure")`, § waiting on another process).
///
/// **Scoped by what is wrong, not by what looks similar:**
///
/// - The `pgrep` invocation must sit INSIDE the condition or body of a `while` or `until`
///   statement (parsed via `tree-sitter-bash`, falling back to a shell-aware lexical loop
///   scanner whenever `tree-sitter-bash` reports a parse error). A `pgrep` before a `while`,
///   after its matching `done`, piped into or out of a `while`, redirected into a `while`
///   (`done < <(pgrep …)`), inside a finite `for` loop, or inside a heredoc, comment, or
///   quoted string is not flagged. Nested `for`/`select`/`while`/`until` … `done` loops keep
///   an enclosing `while`/`until` open until its own `done`.
/// - `sh`/`bash`/`dash`/`zsh -c <script>` and `eval <args…>` are inspected recursively (up to
///   depth 4), carrying the enclosing wait-loop state into the inner script so both
///   `bash -c "while pgrep -f foo; do sleep 1; done"` and `while bash -c 'pgrep -f foo'; do …; done`
///   are caught, while non-executing commands like `echo "while pgrep -f …"` stay allowed.
/// - Only a full-command-line match is flagged: `-f`, a flag cluster holding `f` (`-af`), or
///   `--full`. Plain `pgrep name` matches process names and does not see the shell.
/// - `-x` / `--exact` is skipped: the shell's line is the whole command, so an exact match
///   against a shorter pattern cannot hit it.
/// - A pattern with a bracket class, a variable or a substitution is skipped: the pattern text
///   is then not what the shell's command line holds.
///
/// 29 `run_command` calls in `usage.db` ran such a loop; 15 ran 25 s or longer, the mean was
/// 615 s and the longest 3,000 s (FR-14, `docs/trackers/frictions/`).
pub fn self_matching_pgrep_loop(command: &str) -> Option<String> {
    self_matching_pgrep_loop_inner(command, false, 4)
}

fn self_matching_pgrep_loop_inner(
    command: &str,
    initial_in_wait_loop: bool,
    remaining_depth: u8,
) -> Option<String> {
    if !command.contains("pgrep")
        || (!initial_in_wait_loop && !command.contains("while") && !command.contains("until"))
    {
        return None;
    }

    let mut parser = tree_sitter::Parser::new();
    let tree = parser
        .set_language(&tree_sitter_bash::LANGUAGE.into())
        .ok()
        .and_then(|()| parser.parse(command, None));

    match tree {
        Some(tree) if !tree.root_node().has_error() => find_self_matching_pgrep_ast(
            tree.root_node(),
            command,
            initial_in_wait_loop,
            remaining_depth,
        ),
        _ => self_matching_pgrep_loop_lexical(command, initial_in_wait_loop, remaining_depth),
    }
}

/// A single word slice (byte range) of a simple command in its source string.
#[derive(Clone, Copy)]
struct CommandWord {
    start: usize,
    end: usize,
}

/// Walk a clean (error-free) `tree-sitter-bash` syntax tree to find a self-matching `pgrep -f`
/// invocation inside a `while`/`until` loop (or inside a nested `sh -c`/`eval` script).
fn find_self_matching_pgrep_ast(
    root: tree_sitter::Node<'_>,
    command: &str,
    initial_in_wait_loop: bool,
    remaining_depth: u8,
) -> Option<String> {
    let mut handled_commands = std::collections::HashSet::new();
    let mut stack = vec![(root, initial_in_wait_loop)];
    while let Some((node, in_wait_loop)) = stack.pop() {
        match node.kind() {
            "redirected_statement" => {
                if let Some(clause) = inspect_redirected_command(
                    node,
                    command,
                    in_wait_loop,
                    remaining_depth,
                    &mut handled_commands,
                ) {
                    return Some(clause);
                }
            }
            "command" if !handled_commands.contains(&node.id()) => {
                if let Some(clause) =
                    inspect_ast_command(node, command, in_wait_loop, remaining_depth)
                {
                    return Some(clause);
                }
            }
            _ => {}
        }
        let child_in_wait_loop = in_wait_loop || node.kind() == "while_statement";
        let mut cursor = node.walk();
        let children: Vec<_> = node.children(&mut cursor).collect();
        for child in children.into_iter().rev() {
            stack.push((child, child_in_wait_loop));
        }
    }
    None
}

/// Collect words of a `command` node (its `"name"` and `"argument"` children).
fn collect_ast_command_words(cmd: tree_sitter::Node<'_>) -> Option<Vec<CommandWord>> {
    let name = cmd.child_by_field_name("name")?;
    let mut words = vec![CommandWord {
        start: name.start_byte(),
        end: name.end_byte(),
    }];
    let mut cursor = cmd.walk();
    for arg in cmd.children_by_field_name("argument", &mut cursor) {
        words.push(CommandWord {
            start: arg.start_byte(),
            end: arg.end_byte(),
        });
    }
    Some(words)
}

fn inspect_ast_command(
    cmd: tree_sitter::Node<'_>,
    src: &str,
    in_wait_loop: bool,
    remaining_depth: u8,
) -> Option<String> {
    let words = collect_ast_command_words(cmd)?;
    inspect_command_words(&words, src, in_wait_loop, remaining_depth)
}

/// Find the trailing simple `command` that receives any extra `file_redirect` `destination` words
/// attached to an enclosing `redirected_statement` (recording every `redirected_statement` along
/// the path so stacked redirections are all collected in source order).
///
/// In `tree-sitter-bash`, `negated_command` (`! pgrep >/dev/null -f foo`), `list`
/// (`sleep 1 && pgrep >/dev/null -f foo`), and `pipeline` can sit as the `body` of a
/// `redirected_statement` whose `file_redirect` swallowed arguments after `>/dev/null`. Compound
/// statements (`while_statement`, `for_statement`, `if_statement`, `subshell`,
/// `compound_statement`, `case_statement`) return `None` because a redirect after `done`/`fi`/
/// `)`/`}` applies to the compound statement rather than to an inner command.
fn trailing_command_and_redirects<'a>(
    redir_stmt: tree_sitter::Node<'a>,
) -> Option<(tree_sitter::Node<'a>, Vec<tree_sitter::Node<'a>>)> {
    let mut redir_stmts = vec![redir_stmt];
    let mut cur = redir_stmt.child_by_field_name("body")?;
    loop {
        match cur.kind() {
            "command" => {
                // Innermost redirected_statement appears earlier in source than outer ones.
                redir_stmts.reverse();
                return Some((cur, redir_stmts));
            }
            "redirected_statement" => {
                redir_stmts.push(cur);
                cur = cur.child_by_field_name("body")?;
            }
            "negated_command" | "list" | "pipeline" => {
                let mut cursor = cur.walk();
                cur = cur.named_children(&mut cursor).last()?;
            }
            _ => return None,
        }
    }
}

/// Inspect a `redirected_statement` whose trailing statement is a `command`.
///
/// In `tree-sitter-bash`, `file_redirect`'s `destination` field is `REPEAT1(_literal)`, so any
/// command arguments written AFTER an inline redirect (`pgrep >/dev/null -f foo`,
/// `! pgrep >/dev/null -f foo`, `sleep 1 && pgrep >/dev/null -f foo`) are attached as extra
/// `destination` children of `file_redirect` rather than `argument` children of `command`. Skip
/// the first `destination` (the actual redirect target; 0 for close-fd `<&-`/`>&-`) and include
/// any remaining `destination` children as command arguments.
fn inspect_redirected_command(
    redir_stmt: tree_sitter::Node<'_>,
    src: &str,
    in_wait_loop: bool,
    remaining_depth: u8,
    handled_commands: &mut std::collections::HashSet<usize>,
) -> Option<String> {
    let (cmd, redir_stmts) = trailing_command_and_redirects(redir_stmt)?;
    if !handled_commands.insert(cmd.id()) {
        return None;
    }
    let mut words = collect_ast_command_words(cmd)?;
    for stmt in redir_stmts {
        let mut stmt_cursor = stmt.walk();
        for redir in stmt.children_by_field_name("redirect", &mut stmt_cursor) {
            if redir.kind() != "file_redirect" {
                continue;
            }
            let mut op_cursor = redir.walk();
            let is_close_fd = redir
                .children(&mut op_cursor)
                .any(|ch| !ch.is_named() && matches!(ch.kind(), "<&-" | ">&-"));
            let skip_targets = usize::from(!is_close_fd);
            let mut dest_cursor = redir.walk();
            for extra_arg in redir
                .children_by_field_name("destination", &mut dest_cursor)
                .skip(skip_targets)
            {
                words.push(CommandWord {
                    start: extra_arg.start_byte(),
                    end: extra_arg.end_byte(),
                });
            }
        }
    }
    inspect_command_words(&words, src, in_wait_loop, remaining_depth)
}

/// Classify a simple command's words (shared by both the AST walk and the lexical fallback):
/// - If the executed head is `pgrep` and `in_wait_loop` is true, check `-f`/`--full`, `-x`/`--exact`,
///   and literal-pattern criteria.
/// - If the executed head is `sh`/`bash`/`dash`/`zsh` with `-c` or `eval` (and `remaining_depth > 0`),
///   recursively inspect the inner script carrying `in_wait_loop`.
fn inspect_command_words(
    words: &[CommandWord],
    src: &str,
    in_wait_loop: bool,
    remaining_depth: u8,
) -> Option<String> {
    let unquoted: Vec<String> = words
        .iter()
        .map(|w| unquote_shell_word(&src[w.start..w.end]))
        .collect();
    let head_idx = producer_index(&unquoted);
    let head = unquoted.get(head_idx)?;
    let head_base = head.rsplit(['/', '\\']).next()?;

    if head_base == "pgrep" {
        if !in_wait_loop {
            return None;
        }
        return check_pgrep_args(words, &unquoted, head_idx, src);
    }

    if remaining_depth > 0 {
        if matches!(head_base, "sh" | "bash" | "dash" | "zsh") {
            if let Some(script) = extract_shell_c_script(&unquoted[head_idx + 1..]) {
                return self_matching_pgrep_loop_inner(script, in_wait_loop, remaining_depth - 1);
            }
        } else if head_base == "eval" {
            let mut rest = &unquoted[head_idx + 1..];
            if rest.first().map(String::as_str) == Some("--") {
                rest = &rest[1..];
            }
            if !rest.is_empty() {
                let joined = rest.join(" ");
                return self_matching_pgrep_loop_inner(&joined, in_wait_loop, remaining_depth - 1);
            }
        }
    }

    None
}

/// Evaluate `pgrep`'s options and positional pattern tokens.
fn check_pgrep_args(
    words: &[CommandWord],
    unquoted: &[String],
    head_idx: usize,
    src: &str,
) -> Option<String> {
    let mut full = false;
    let mut exact = false;
    let mut has_pattern = false;
    let mut pattern_escaped_or_dynamic = false;
    let mut after_double_dash = false;
    let mut i = head_idx + 1;
    while i < words.len() {
        let raw = &src[words[i].start..words[i].end];
        let tok = unquoted[i].as_str();
        if !after_double_dash && tok == "--" {
            after_double_dash = true;
            i += 1;
            continue;
        }
        if !after_double_dash && tok.starts_with("--") {
            if tok == "--full" {
                full = true;
            } else if tok == "--exact" {
                exact = true;
            } else if pgrep_long_option_takes_value(tok) {
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        if !after_double_dash && tok.starts_with('-') && tok.len() > 1 {
            let mut takes_next = false;
            let mut chars = tok[1..].chars();
            while let Some(ch) = chars.next() {
                match ch {
                    'f' => full = true,
                    'x' => exact = true,
                    c if pgrep_short_option_takes_value(c) => {
                        if chars.as_str().is_empty() {
                            takes_next = true;
                        }
                        break;
                    }
                    _ => {}
                }
            }
            i += if takes_next { 2 } else { 1 };
            continue;
        }
        has_pattern = true;
        if raw.contains(['[', '$', '`']) {
            pattern_escaped_or_dynamic = true;
        }
        i += 1;
    }

    if full && !exact && has_pattern && !pattern_escaped_or_dynamic {
        let start = words[head_idx].start;
        let end = words.last().map_or(start, |w| w.end);
        return Some(src[start..end].trim().chars().take(60).collect());
    }
    None
}

/// Extract the `<script>` argument from `sh`/`bash`/`dash`/`zsh` arguments when `-c` (or `+c`,
/// which bash also accepts as command-string mode) is present — standalone or clustered such as
/// `-lc`, `-ec`, `-xc`, `-oc pipefail`, `-co pipefail`, respecting `-o`/`+o`/`-O`/`+O` (each of
/// which consumes the next argv word while remaining letters in the same cluster still parse as
/// flags in real bash), `--rcfile`/`--init-file`, and `--`/`-`.
fn extract_shell_c_script(args: &[String]) -> Option<&str> {
    let mut has_c = false;
    let mut i = 0;
    while i < args.len() {
        let tok = args[i].as_str();
        if tok == "--" || tok == "-" {
            i += 1;
            break;
        }
        if tok.starts_with("--") {
            if matches!(tok, "--rcfile" | "--init-file") {
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if (tok.starts_with('-') || tok.starts_with('+')) && tok.len() > 1 {
            let mut takes_next = 0usize;
            for ch in tok[1..].chars() {
                match ch {
                    'c' => has_c = true,
                    'o' | 'O' => takes_next += 1,
                    _ => {}
                }
            }
            i += 1 + takes_next;
            continue;
        }
        break;
    }
    if has_c {
        args.get(i).map(String::as_str)
    } else {
        None
    }
}

/// Remove shell quotes/escapes from a single shell word slice.
fn unquote_shell_word(raw: &str) -> String {
    match crate::platform::posix_tokenize(raw) {
        Ok(mut parts) if parts.len() == 1 => parts.remove(0),
        Ok(parts) if parts.is_empty() => String::new(),
        _ => raw.to_string(),
    }
}

/// Short `pgrep` options that consume the remainder of the cluster or the next argument as a value.
fn pgrep_short_option_takes_value(ch: char) -> bool {
    matches!(
        ch,
        'd' | 'F' | 'g' | 'G' | 'O' | 'p' | 'P' | 'r' | 's' | 't' | 'u' | 'U'
    )
}

/// Long `pgrep` options (without `=`) that consume the next argument as a value.
fn pgrep_long_option_takes_value(opt: &str) -> bool {
    matches!(
        opt,
        "--delimiter"
            | "--pidfile"
            | "--pgroup"
            | "--group"
            | "--older"
            | "--pid"
            | "--parent"
            | "--runstates"
            | "--session"
            | "--signal"
            | "--terminal"
            | "--euid"
            | "--uid"
            | "--cgroup"
            | "--ns"
            | "--nslist"
            | "--env"
    )
}

/// Shell-aware lexical fallback used when `tree-sitter-bash` reports a parse error (`has_error()`)
/// or fails to parse.
///
/// Tracks nested `while`/`until` (`Wait`) and `for`/`select` (`Finite`) loops opened in command
/// positions and closed by matching unquoted `done` tokens. A match inside a `Wait` frame is
/// held until that frame's matching `done` is seen, so an actually-unclosed `while` (which bash
/// rejects with a syntax error) stays allowed while valid bash constructs containing a bashism
/// `tree-sitter-bash` did not understand still refuse self-matching wait loops and still allow
/// one-shot `pgrep -f` after closed loops.
fn self_matching_pgrep_loop_lexical(
    command: &str,
    initial_in_wait_loop: bool,
    remaining_depth: u8,
) -> Option<String> {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum LoopKind {
        Wait,
        Finite,
    }
    struct LoopFrame {
        kind: LoopKind,
        pending: Option<String>,
    }

    let stripped = strip_heredoc_bodies(command);
    let s: &str = stripped.as_ref();
    let tokens = lex_shell_tokens(s);

    let mut loop_stack: Vec<LoopFrame> = Vec::new();
    let mut cmd_words: Vec<CommandWord> = Vec::new();
    let mut at_cmd_start = true;
    let mut expect_redirect_target = false;

    let record_hit = |found: String, loop_stack: &mut [LoopFrame]| -> Option<String> {
        if initial_in_wait_loop {
            return Some(found);
        }
        if let Some(wait_frame) = loop_stack
            .iter_mut()
            .rev()
            .find(|f| f.kind == LoopKind::Wait)
        {
            if wait_frame.pending.is_none() {
                wait_frame.pending = Some(found);
            }
            None
        } else {
            // Matched an already-closed inner loop (e.g. inside `bash -c` or `$(...)`).
            Some(found)
        }
    };

    let check_word_substitutions = |raw: &str, in_wait_loop: bool| -> Option<String> {
        if remaining_depth == 0
            || (!raw.contains("$(")
                && !raw.contains("<(")
                && !raw.contains(">(")
                && !raw.contains('`'))
        {
            return None;
        }
        for sub in extract_shell_substitutions(raw) {
            if let Some(found) =
                self_matching_pgrep_loop_inner(sub, in_wait_loop, remaining_depth - 1)
            {
                return Some(found);
            }
        }
        None
    };

    let flush_cmd = |cmd_words: &mut Vec<CommandWord>,
                     loop_stack: &mut [LoopFrame]|
     -> Option<String> {
        if cmd_words.is_empty() {
            return None;
        }
        let in_wait_loop =
            initial_in_wait_loop || loop_stack.iter().any(|f| f.kind == LoopKind::Wait);
        let mut hit = inspect_command_words(cmd_words, s, in_wait_loop, remaining_depth);
        if hit.is_none() {
            for w in cmd_words.iter() {
                if let Some(found) = check_word_substitutions(&s[w.start..w.end], in_wait_loop) {
                    hit = Some(found);
                    break;
                }
            }
        }
        cmd_words.clear();
        let found = hit?;
        record_hit(found, loop_stack)
    };

    for tok in tokens {
        match tok {
            LexToken::Sep => {
                if let Some(found) = flush_cmd(&mut cmd_words, &mut loop_stack) {
                    return Some(found);
                }
                at_cmd_start = true;
                expect_redirect_target = false;
            }
            LexToken::Redirect { takes_target } => {
                expect_redirect_target = takes_target;
                at_cmd_start = false;
            }
            LexToken::Word { start, end, quoted } => {
                let raw = &s[start..end];
                if expect_redirect_target {
                    expect_redirect_target = false;
                    let in_wait_loop =
                        initial_in_wait_loop || loop_stack.iter().any(|f| f.kind == LoopKind::Wait);
                    if let Some(found) = check_word_substitutions(raw, in_wait_loop) {
                        if let Some(emit) = record_hit(found, &mut loop_stack) {
                            return Some(emit);
                        }
                    }
                    continue;
                }
                if at_cmd_start && !quoted {
                    match raw {
                        "while" | "until" => {
                            loop_stack.push(LoopFrame {
                                kind: LoopKind::Wait,
                                pending: None,
                            });
                            continue;
                        }
                        "for" | "select" => {
                            loop_stack.push(LoopFrame {
                                kind: LoopKind::Finite,
                                pending: None,
                            });
                            at_cmd_start = false;
                            continue;
                        }
                        "done" => {
                            if let Some(frame) = loop_stack.pop() {
                                if frame.kind == LoopKind::Wait {
                                    if let Some(found) = frame.pending {
                                        return Some(found);
                                    }
                                }
                            }
                            at_cmd_start = false;
                            continue;
                        }
                        "do" | "then" | "else" | "elif" | "if" | "!" | "{" => {
                            continue;
                        }
                        "fi" | "esac" | "}" => {
                            at_cmd_start = false;
                            continue;
                        }
                        _ => {}
                    }
                }
                cmd_words.push(CommandWord { start, end });
                at_cmd_start = false;
            }
        }
    }

    flush_cmd(&mut cmd_words, &mut loop_stack)
}

enum LexToken {
    Sep,
    Redirect {
        takes_target: bool,
    },
    Word {
        start: usize,
        end: usize,
        quoted: bool,
    },
}

/// Byte width of the UTF-8 character starting at `bytes[i]` (clamped to remaining bytes).
/// Keeps every scanner index on a UTF-8 character boundary without slicing `&str`.
fn utf8_char_len(bytes: &[u8], i: usize) -> usize {
    let b = bytes[i];
    let len = if b < 0x80 {
        1
    } else if b & 0xE0 == 0xC0 {
        2
    } else if b & 0xF0 == 0xE0 {
        3
    } else if b & 0xF8 == 0xF0 {
        4
    } else {
        1
    };
    len.min(bytes.len() - i)
}

/// If `bytes[i..]` starts with a shell redirection operator (optionally preceded by a pure-digit
/// fd prefix, never matching process substitutions `<(` / `>(`), return `(op_byte_len, takes_target)`.
fn match_redirect_at(bytes: &[u8], i: usize) -> Option<(usize, bool)> {
    let mut d = i;
    while d < bytes.len() && bytes[d].is_ascii_digit() {
        d += 1;
    }
    let rest = &bytes[d..];
    if rest.starts_with(b"<(") || rest.starts_with(b">(") {
        return None;
    }
    for op in [b"<&-" as &[u8], b">&-"] {
        if rest.starts_with(op) {
            return Some((d - i + op.len(), false));
        }
    }
    if d == i {
        for op in [b"&>>" as &[u8], b"&>"] {
            if rest.starts_with(op) {
                return Some((op.len(), true));
            }
        }
    }
    for op in [
        b"<<<" as &[u8],
        b"<<-",
        b">>",
        b">|",
        b"<&",
        b">&",
        b"<<",
        b"<",
        b">",
    ] {
        if rest.starts_with(op) {
            return Some((d - i + op.len(), true));
        }
    }
    None
}

/// Tokenize a shell command into command separators, redirection operators, and raw words,
/// respecting quotes, escapes, `\<newline>` continuations, comments, glued redirections,
/// multi-byte UTF-8, and parenthesized/backtick substitutions.
fn lex_shell_tokens(s: &str) -> Vec<LexToken> {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;

    while i < bytes.len() {
        // Skip horizontal whitespace and unquoted `\<newline>` / `\<cr><lf>` line continuations.
        loop {
            if i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\r') {
                i += 1;
            } else if bytes[i..].starts_with(b"\\\n") {
                i += 2;
            } else if bytes[i..].starts_with(b"\\\r\n") {
                i += 3;
            } else {
                break;
            }
        }
        if i >= bytes.len() {
            break;
        }

        // Line break separates commands.
        if bytes[i] == b'\n' {
            out.push(LexToken::Sep);
            i += 1;
            continue;
        }

        // Comment at word start runs until newline (leaving newline as a separator).
        if bytes[i] == b'#' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += utf8_char_len(bytes, i);
            }
            continue;
        }

        // Multi-char and single-char command separators.
        if let Some(sep_len) = [b"&&" as &[u8], b"||", b";;&", b";;", b";&", b"|&"]
            .into_iter()
            .find_map(|op| bytes[i..].starts_with(op).then_some(op.len()))
        {
            out.push(LexToken::Sep);
            i += sep_len;
            continue;
        }
        if matches!(bytes[i], b';' | b'|' | b'(' | b')')
            || (bytes[i] == b'&' && is_background_ampersand(s, i))
        {
            out.push(LexToken::Sep);
            i += 1;
            continue;
        }

        // Redirection operator at token start (including pure-digit fd prefix like `2>` or `2>&1`).
        if let Some((op_len, takes_target)) = match_redirect_at(bytes, i) {
            out.push(LexToken::Redirect { takes_target });
            i += op_len;
            continue;
        }

        // Scan one word (keeping quotes, escapes, and `$(...)`/`<(...)`/`>(...)`/`...` intact,
        // while breaking at unquoted `<`/`>`/`&>` redirections so `done>/dev/null` and
        // `pgrep>/dev/null -f foo` split cleanly).
        let start = i;
        let mut quoted = false;
        let mut in_single = false;
        let mut in_double = false;
        while i < bytes.len() {
            let b = bytes[i];
            if in_single {
                if b == b'\'' {
                    in_single = false;
                    i += 1;
                } else {
                    i += utf8_char_len(bytes, i);
                }
                continue;
            }
            if b == b'\\' {
                if bytes[i..].starts_with(b"\\\n") {
                    i += 2;
                    continue;
                }
                if bytes[i..].starts_with(b"\\\r\n") {
                    i += 3;
                    continue;
                }
                quoted = true;
                i += 1;
                if i < bytes.len() {
                    i += utf8_char_len(bytes, i);
                }
                continue;
            }
            if in_double {
                if b == b'"' {
                    in_double = false;
                    i += 1;
                } else if bytes[i..].starts_with(b"$(") {
                    i = advance_past_paren_sub(bytes, i + 2);
                } else if b == b'`' {
                    i = advance_past_backtick_sub(bytes, i + 1);
                } else {
                    i += utf8_char_len(bytes, i);
                }
                continue;
            }
            match b {
                b'\'' => {
                    quoted = true;
                    in_single = true;
                    i += 1;
                }
                b'"' => {
                    quoted = true;
                    in_double = true;
                    i += 1;
                }
                b' ' | b'\t' | b'\r' | b'\n' | b';' | b'|' | b'(' | b')' => break,
                b'&' if is_background_ampersand(s, i)
                    || bytes[i..].starts_with(b"&&")
                    || bytes[i..].starts_with(b"&>") =>
                {
                    break;
                }
                b'<' | b'>' if bytes.get(i + 1) != Some(&b'(') => break,
                b'$' | b'<' | b'>' if bytes.get(i + 1) == Some(&b'(') => {
                    i = advance_past_paren_sub(bytes, i + 2);
                }
                b'`' => {
                    i = advance_past_backtick_sub(bytes, i + 1);
                }
                _ => {
                    i += utf8_char_len(bytes, i);
                }
            }
        }
        if i > start {
            out.push(LexToken::Word {
                start,
                end: i,
                quoted,
            });
        }
    }

    out
}

/// Given `start` immediately after `$(`, `<(`, or `>(`, return the byte offset right after the
/// matching `)` (or `bytes.len()` if unclosed).
fn advance_past_paren_sub(bytes: &[u8], start: usize) -> usize {
    let mut i = start;
    let mut depth = 1usize;
    let mut in_single = false;
    let mut in_double = false;
    while i < bytes.len() && depth > 0 {
        let b = bytes[i];
        if in_single {
            if b == b'\'' {
                in_single = false;
                i += 1;
            } else {
                i += utf8_char_len(bytes, i);
            }
            continue;
        }
        if b == b'\\' {
            i += 1;
            if i < bytes.len() {
                i += utf8_char_len(bytes, i);
            }
            continue;
        }
        if in_double {
            if b == b'"' {
                in_double = false;
                i += 1;
            } else {
                i += utf8_char_len(bytes, i);
            }
            continue;
        }
        match b {
            b'\'' => {
                in_single = true;
                i += 1;
            }
            b'"' => {
                in_double = true;
                i += 1;
            }
            b'(' => {
                depth += 1;
                i += 1;
            }
            b')' => {
                depth -= 1;
                i += 1;
            }
            _ => {
                i += utf8_char_len(bytes, i);
            }
        }
    }
    i
}

/// Given `start` immediately after an opening backtick, return the byte offset right after the
/// matching unescaped backtick (or `bytes.len()` if unclosed).
fn advance_past_backtick_sub(bytes: &[u8], start: usize) -> usize {
    let mut i = start;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => {
                i += 1;
                if i < bytes.len() {
                    i += utf8_char_len(bytes, i);
                }
            }
            b'`' => return i + 1,
            _ => i += utf8_char_len(bytes, i),
        }
    }
    i
}

/// Extract inner command strings from `$(...)`, `<(...)`, `>(...)`, and `` `...` `` inside one raw
/// shell word (skipping single-quoted spans and escaped delimiters).
fn extract_shell_substitutions(raw: &str) -> Vec<&str> {
    let bytes = raw.as_bytes();
    let mut subs = Vec::new();
    let mut i = 0;
    let mut in_single = false;
    let mut in_double = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_single {
            if b == b'\'' {
                in_single = false;
                i += 1;
            } else {
                i += utf8_char_len(bytes, i);
            }
            continue;
        }
        if b == b'\\' {
            i += 1;
            if i < bytes.len() {
                i += utf8_char_len(bytes, i);
            }
            continue;
        }
        if b == b'\'' && !in_double {
            in_single = true;
            i += 1;
            continue;
        }
        if b == b'"' {
            in_double = !in_double;
            i += 1;
            continue;
        }
        if bytes[i..].starts_with(b"$(")
            || (!in_double && (bytes[i..].starts_with(b"<(") || bytes[i..].starts_with(b">(")))
        {
            let body_start = i + 2;
            let after = advance_past_paren_sub(bytes, body_start);
            let body_end = if after > body_start && bytes[after - 1] == b')' {
                after - 1
            } else {
                after
            };
            subs.push(&raw[body_start..body_end]);
            i = after;
            continue;
        }
        if b == b'`' {
            let body_start = i + 1;
            let after = advance_past_backtick_sub(bytes, body_start);
            let body_end = if after > body_start && bytes[after - 1] == b'`' {
                after - 1
            } else {
                after
            };
            subs.push(&raw[body_start..body_end]);
            i = after;
            continue;
        }
        i += utf8_char_len(bytes, i);
    }
    subs
}

/// Split a command into independently-piped segments at top-level `;`, `&&`, `||`.
///
/// Without this, `a; b | head` is analysed as one pipeline whose left-hand side is
/// `a; b` — so a chain that merely *starts* with an unbounded producer is blocked
/// because some later, unrelated segment happens to pipe into a trimmer. A single
/// `|` is a pipe and stays inside its segment; `||` is a boundary.
fn pipeline_segments(command: &str) -> Vec<String> {
    // `&&` and `||` before `;` is irrelevant here (disjoint first bytes), but the
    // ordering contract of `split_outside_quotes` is why multi-char separators are
    // listed first. `2>&1` does not read as `&&`: at the `&`, the remainder is `&1`.
    //
    // A newline is a command separator too, and omitting it was a false NEGATIVE here:
    // a multi-line command collapsed into one segment, so the pipe's real LHS was not
    // the segment's first token and `echo hi\ncargo test | grep FAILED` went undetected.
    // Quote-safe without further work — `split_outside_quotes` tracks quote state across
    // line breaks, and a backslash-newline continuation is consumed by its escape branch.
    // BUG docs/issues/archive/2026-08-17-source-gate-does-not-split-on-newlines.md
    //
    // A lone `&` backgrounds the command on its left and starts a new one on its right, so it
    // ends a pipeline exactly as `;` does: `echo x & rg … | tail` pipes `rg`, not `echo x & rg`.
    // Left out, the segment's pipe LHS was headed by `echo` and an unbounded producer passed;
    // the reverse, `rg … & echo b | tail`, was refused for a pipe `rg` never feeds.
    // `split_outside_quotes` matches this entry only where `is_background_ampersand` agrees, so
    // `2>&1`, `>&2`, `&>`, `<&3` and `|&` stay whole.
    // docs/issues/archive/2026-09-30-source-gate-is-bypassed-by-background-ampersand-sudo-xargs-and-command-substitution.md
    split_outside_quotes(command, &["&&", "||", ";", "\n", "&"])
}
/// Whether `command` is ONE pipeline, so that a stage appended to its end reads ALL of its stdout:
/// `grep -n "" @cmd_X | sed -n '101,200p'` pages the whole output of the grep.
///
/// False whenever the appended stage would read something else or nothing. A list (`a; b`,
/// `a && b`, `a || b`, a newline, a background `&`) hands the stage the LAST command only. A
/// heredoc's body follows the line the stage would join. An unquoted `#` can open a comment that
/// swallows the stage. A trailing `\`, `|`, `;` or `&` leaves the joined text malformed, and so
/// does a trailing NEWLINE: the caller appends to its own text, so `q\n | sed` runs as two lines.
///
/// `split_outside_quotes` models single quotes, double quotes and backslashes, nothing more. So any
/// `$'…'`, `$(…)` or backtick is refused outright: each can hide a quote that flips its state,
/// and with it a `;` or `#` (reproduced: `grep -c $'\'' @X; grep -n "" @X` read as one pipeline).
/// A `$(…)` or backtick query whose route would have worked is merely withheld; an unbalanced
/// quote is refused for the same reason.
/// Conservative by design: a `false` costs a caller a route, a wrong `true` hands it one that
/// returns other text.
pub(crate) fn is_one_pipeline(command: &str) -> bool {
    if command
        .trim_end_matches([' ', '\t'])
        .ends_with(['\n', '\r'])
    {
        return false;
    }
    let trimmed = command.trim();
    if trimmed.is_empty() || trimmed.ends_with(['\\', '|', ';', '&']) {
        return false;
    }
    if trimmed.contains("$'")
        || trimmed.contains("$(")
        || trimmed.contains('`')
        || !quotes_balanced(trimmed)
    {
        return false;
    }
    // Any unquoted `<<` or `#` makes the split differ from the whole: either a second segment
    // appears, or the one segment is shorter than `trimmed`.
    pipeline_segments(trimmed) == [trimmed]
        && split_outside_quotes(trimmed, &["<<", "#"]) == [trimmed]
}
/// Where, in `prefix` (the text before a pipeline's first `|`), the command that writes to that
/// pipe begins, when it can be wrapped as `{ <command>; s=$?; echo $s >| <file>; exit $s; }` to record its exit
/// status. `None` when it cannot be told apart safely, and the caller then splices without the
/// wrapper: the response simply carries no `producer_exit_code`.
///
/// The producer is the LAST command of the list before the pipe (`cd /tmp && cargo test | …`
/// pipes `cargo test`, and `cd` runs in the caller's shell), so the wrapper goes around that
/// segment alone and the text before it stays verbatim. A complete subshell is located through the
/// Bash syntax tree. [`pipeline_segments`] models quotes and backslashes, not nesting, so other
/// segments are refused when they could be the tail of something larger: a brace (`{ a; b; } | …`),
/// `$( )`, a backtick, a `#` comment, a `<<`
/// heredoc, a `$'…'` string, a trailing `\`, an unbalanced quote. `! cmd` is refused because the
/// wrapper would record the negated status, and `time cmd` because it would time the producer alone
/// where bash times the whole pipeline (`time ! cmd` would move the negation too). A compound command (`if … fi | …`) is NOT refused
/// here: its last segment is a bare `fi`, the wrapped text does not parse, and the caller's shell
/// parse check falls back to the plain splice.
pub(crate) fn producer_command_start(prefix: &str) -> Option<usize> {
    let text = prefix.trim_end();
    if text.ends_with(')') {
        let mut parser = tree_sitter::Parser::new();
        parser
            .set_language(&tree_sitter_bash::LANGUAGE.into())
            .ok()?;
        let tree = parser.parse(text, None)?;
        let mut node = tree.root_node();
        if node.has_error() {
            return None;
        }
        while matches!(node.kind(), "program" | "list") {
            let last_child = node.named_child_count().checked_sub(1)?.try_into().ok()?;
            node = node.named_child(last_child)?;
        }
        if node.kind() == "subshell" && node.end_byte() == text.len() {
            return Some(node.start_byte());
        }
    }
    let last = pipeline_segments(text).pop()?;
    if !text.ends_with(last.as_str()) {
        return None;
    }
    if last.contains(['(', ')', '{', '}', '`', '#'])
        || last.contains("<<")
        || last.contains("$'")
        || last.ends_with('\\')
        || !quotes_balanced(&last)
        || last
            .split_whitespace()
            .next()
            .is_some_and(|word| matches!(word, "!" | "time"))
    {
        return None;
    }
    Some(text.len() - last.len())
}

/// Whether every single and double quote in `s` is closed, by the rules `split_outside_quotes`
/// applies (a backslash escapes the next character outside single quotes).
fn quotes_balanced(s: &str) -> bool {
    let (mut in_single, mut in_double, mut escaped) = (false, false, false);
    for c in s.chars() {
        if escaped {
            escaped = false;
        } else if c == '\\' && !in_single {
            escaped = true;
        } else if c == '\'' && !in_double {
            in_single = !in_single;
        } else if c == '"' && !in_single {
            in_double = !in_double;
        }
    }
    !in_single && !in_double
}

/// The first pipeline [`detect_il3_violation`] refuses, as `(segment, lead)`: the offending
/// `;`/`&&`/`||`-separated segment and the unbounded producer's own command, both trimmed. `None`
/// when no segment violates IL3. The detection lives here, once, so a caller that words the
/// refusal differently from `detect_il3_violation` (the foreground one in `run_command`) cannot
/// disagree with it about WHICH pipes are refused.
pub fn il3_offender(command: &str) -> Option<(String, String)> {
    // Analyse shell *structure*, not the raw string: drop heredoc bodies and comments (data,
    // not syntax) and consider each `;`/`&&`/`||`-separated command on its own. Both
    // were real false positives — a commit message describing a pipe, and a
    // `;`-chain whose first word happened to be `git`.
    let stripped = shell_syntax(command);

    // Carry the offending SEGMENT out alongside its lead, and quote the segment
    // rather than the whole `command`, so a multi-statement script is localized.
    // Quoting the whole input rendered a five-line script with a `for` loop as
    // "the thing piped to a log-trimmer" — including a trailing `git branch
    // --contains` with no pipe in it at all, leaving the reader to find the
    // offending pipe themselves. The segment comes from the heredoc-stripped
    // text, so a heredoc's body is elided from the echo; that is the syntax the
    // decision was actually made on.
    let (segment, lead) = pipeline_segments(&stripped)
        .into_iter()
        .find_map(|seg| il3_offending_lead(&seg).map(|lead| (seg, lead)))?;
    Some((segment.trim().to_string(), lead.trim().to_string()))
}

/// Detect Iron Law 3 violation: piping a **live, potentially-unbounded**
/// command's output to a **trimmer** that hides a subset of it
/// (`tail`/`head`/`grep`/`less`/`sed`/`awk`/`sort`/`uniq`/`fmt`).
///
/// IL3 exists because piping destroys the `@cmd_*` buffer: a filtered/truncated
/// slice reaches the agent, but the full output is gone. Re-running just to grep
/// wastes a tool call. Server-side enforcement covers all MCP clients (Claude
/// Code, Copilot, Gemini, …).
///
/// **The message is worded for a BACKGROUND run.** A background run sends its stdout
/// straight to a log and keeps no unfiltered stream, so what its pipe drops is gone.
/// A foreground pipe the capture serves (`tee_splice_point`: last stage a terminal filter,
/// first top-level pipe followed by one pipeline, no buffer ref) runs through the capture, and the
/// stream of its first command, up to 4 MiB, is kept as `unfiltered_output`; one it cannot serve is
/// still refused, in the words of `run_command`'s `pipe_refusal`, which asks [`il3_offender`] (the
/// detection below) which pipe it is. Route (b) of the message (the foreground) is offered only for
/// a pipe the capture serves (`capture_can_serve`).
///
/// *(The doc comment here used to name `codescout-companion/hooks/il3-deny-hook.sh`
/// as a mirror to keep in sync. That file still exists but is no longer wired:
/// measured 2026-08-27, no `hooks.json` PreToolUse matcher targets `run_command`,
/// and `cargo --version; ls docs | head -3` — which the hook's non-segment-splitting
/// logic would refuse — is allowed end to end. This function is the only live
/// enforcement.)*
///
/// **Pure aggregators on the RHS are allowed** — they collapse output to a
/// bounded summary you cannot reconstruct from a partial view, so piping to them
/// SAVES context rather than hiding it (the opposite of what IL3 guards against):
///
///   - `wc` (any flags) — emits only counts.
///   - counting `grep -c` / `--count` — emits a match count, not the matches.
///
/// **A pipeline that collapses ANYWHERE is allowed whatever follows it** — see
/// [`stage_collapses`]. **Field selectors never trim** — see [`stage_trims`].
///
/// **Bounded LHS is allowed.** The original rule blocked any allowlisted LHS
/// piped to a trimmer; this over-triggered on ad-hoc finite probes
/// (`ls <dir> | head`, `grep <pat> <one-file> | wc`, `cat <file> | grep`) —
/// see `docs/issues/archive/2026-05-18-il3-overtriggers-bounded-lhs.md`. Only LHS
/// shapes known to produce arbitrarily large output are blocked now:
///
///   - **Unbounded prefixes:** `cargo`, `npm`, `pnpm`, `yarn`, `python`,
///     `pytest`, `go`, `mvn`, `gradle`, `git`, `rg`, `fd`. Always block.
///   - **Recursive grep:** `grep` with `-r` / `-R` / `--recursive`. Block.
///   - **Bare find:** `find` without `-maxdepth`. Block.
///   - **Everything else** (`ls`, `cat`, `stat`, `du`, `diff`, `awk`, `sed`,
///     non-recursive `grep`, `find` with `-maxdepth`): allow.
///
/// **Buffer-op pipes are also allowed.** If the pre-pipe segment references a
/// buffer handle (`@cmd_*`, `@bg_*`, `@file_*`, `@tool_*`, `@ack_*`), the LHS
/// is operating on already-captured data — `grep PATTERN @cmd_xxx | sort -u`
/// is fine.
///
/// `Some` with a one-line verdict when the command pipes an unbounded producer into a trimmer,
/// `None` otherwise. The detector only: whether such a pipe is refused is decided by
/// `run_command::pipe_refusal`, which refuses it only when the capture cannot serve it, in the
/// foreground and in the background alike.
pub fn detect_il3_violation(command: &str) -> Option<String> {
    let (segment, _) = il3_offender(command)?;
    Some(format!(
        "IL3 violation — piped `{segment}` to a log-trimmer"
    ))
}

/// The one pattern for a buffer handle in a command text (`@cmd_*`, `@bg_*`, `@file_*`, `@tool_*`,
/// `@ack_*`), shared by the IL-3 buffer-op allowance and [`contains_buffer_ref`].
fn buffer_ref_regex() -> &'static Regex {
    static BUFFER_REF: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    BUFFER_REF.get_or_init(|| {
        Regex::new(r"@(cmd|bg|file|tool|ack)_[A-Za-z0-9_]+").expect("buffer ref regex compiles")
    })
}

/// Whether `command` mentions a buffer handle anywhere. `resolve_refs` may then rewrite it and mark
/// the call `buffer_only`, which turns the unfiltered-output capture off, so a caller that must
/// agree with the capture (`tee_splice_point`) treats such a command as one it cannot serve.
pub(crate) fn contains_buffer_ref(command: &str) -> bool {
    buffer_ref_regex().is_match(command)
}

/// The offending left-hand side of a single command segment, if it violates IL3.
fn il3_offending_lead(segment: &str) -> Option<String> {
    let buf_re = buffer_ref_regex();

    // Quote-aware. A `|` inside a quoted argument is data, not a pipe, and splitting
    // on it fabricates stages the shell will never create — see
    // `il3_allows_a_quoted_pipe_inside_an_argument`.
    //
    // Only the pipe forms (`|&`, `|`) are listed, and that is safe *because* `pipeline_segments` already
    // consumed every unquoted `||`. A `||` that survives to here is inside quotes, so
    // `split_outside_quotes` correctly leaves it alone. The invariant is pinned by
    // `il3_does_not_treat_the_rhs_of_a_logical_or_as_a_pipe_stage` rather than left as
    // a comment, because it is held by a caller.
    // `|&` is a pipe too, the one that also carries stderr (`2>&1 |`), so it is listed before
    // `|`. Split on `|` alone it left the downstream stage as `& tail -1`, whose head is `&`,
    // not a trimmer, and `rg … |& tail` passed. A lone `&` never reaches here: `pipeline_segments`
    // already ended the segment at it, and `is_background_ampersand` keeps `|&` whole there.
    // docs/issues/archive/2026-09-30-source-gate-is-bypassed-by-background-ampersand-sudo-xargs-and-command-substitution.md
    let stages = split_outside_quotes(segment, &["|&", "|"]);
    let (pre_pipe, downstream) = match stages.split_first() {
        Some((first, rest)) if !rest.is_empty() => (first.clone(), rest),
        // No pipe at all — nothing to trim.
        _ => return None,
    };

    // Cheap reject: nothing downstream TRIMS output → never IL3. Pure aggregators
    // (`wc`, counting `grep -c`) collapse output to a summary and do not count.
    if !downstream.iter().any(|s| stage_trims(s)) {
        return None;
    }

    // A collapsing stage anywhere downstream bounds the whole pipeline: the agent
    // receives a count, a hash or one summary line no matter what follows, so no
    // hidden subset reaches it and there is nothing for IL3 to protect. See
    // [`stage_collapses`] for why this is checked over the whole chain rather than
    // per stage.
    if downstream.iter().any(|s| stage_collapses(s)) {
        return None;
    }

    // Allow buffer-ops: pre-pipe segment references an already-captured handle.
    if buf_re.is_match(&pre_pipe) {
        return None;
    }

    if !is_unbounded_lhs(&pre_pipe) {
        return None;
    }

    Some(pre_pipe)
}

/// Does this single pipe stage TRIM output (truncate / filter), as opposed to
/// collapsing it to a bounded summary or reshaping it 1:1?
///
/// Pure aggregators are NOT trimmers: `wc` (emits only counts) and a counting
/// `grep -c` / `--count` (emits a match count) reduce output to a summary you
/// cannot reconstruct from a partial view — piping to them SAVES context, the
/// opposite of the trim IL3 guards against. See [`stage_collapses`], which
/// generalises that judgement to the whole pipeline.
///
/// **Field selectors are NOT trimmers either.** `cut` and `tr` are 1:1 on
/// records — `cut` picks fields *within* every line, `tr` maps characters —
/// so neither can hide a record, which is the information loss IL3 exists to
/// prevent. They sat in this list until 2026-08-27 purely because they appear
/// next to `head`/`tail` in the same mental category ("small text utilities"),
/// and the guard's own name for the class, *log-trimmer*, never described
/// them. Measured over 703 IL3 refusals in 37 `usage.db` files, 12 were a
/// field selector and nothing else.
///
/// `sed`, `awk` and `sort` deliberately STAY, and the line is drawn at
/// *capability*, not at typical use: `sed -n '1,10p'` and `awk 'NR<10'` select
/// records, and `sort -u` drops duplicates. That they are usually called in a
/// 1:1 shape is not something this function can check without parsing two
/// embedded languages, so they keep the conservative classification.
///
/// Tokenizes with [`stage_command`], so `'head' -50` and `env head -50` are recognised as `head`.
/// This is also the helper that exercises the tokenizer's fallback in normal
/// operation: its caller [`il3_offending_lead`] splits on a bare `|`, so a
/// stage arrives with unbalanced quotes whenever the pipeline had a quoted
/// `|` in it.
fn stage_trims(stage: &str) -> bool {
    let tokens = stage_command(stage);
    let head = match tokens.first() {
        Some(h) => h.as_str(),
        None => return false,
    };
    match head {
        // Aggregators — collapse to a bounded summary. Allowed.
        "wc" => false,
        // grep filters (hides non-matches) UNLESS counting, which aggregates.
        "grep" => !grep_is_counting(&tokens),
        // Truncators / filters — hide a subset of records.
        "tail" | "head" | "less" | "sed" | "awk" | "sort" | "uniq" | "fmt" => true,
        // Anything else (`cut`, `tr`, jq, a custom tool, …) is not a known trimmer.
        _ => false,
    }
}

/// Does this stage collapse an arbitrarily large stream to BOUNDED output?
///
/// The distinction that matters to IL3 is not "does this stage hide records"
/// but "can a hidden subset still reach the agent". Once a stage emits a
/// count, a hash, or a single summary line, nothing downstream of it can
/// re-expand the stream — so a trimmer after it has nothing left to trim, and
/// the agent receives bounded output either way.
///
/// This closes an inconsistency the guard shipped with. `git log | grep -c fix`
/// was allowed (counting grep is not a trim) while `git log | grep fix | wc -l`
/// was blocked — the same single number reaching the agent, one spelling
/// permitted and the other refused. [`stage_trims`] cannot see that, because it
/// judges one stage at a time; only the caller knows the whole pipeline.
///
/// **Note this is stronger than "stop scanning at the collapser"**, which was
/// the shape originally proposed in
/// `docs/issues/archive/2026-08-27-il3-blocks-already-collapsed-pipelines-and-its-remedy-yields-a-wrong-hash.md`.
/// That rule leaves trimmers *upstream* of the collapser counting, and so does
/// not move the bug's own `git show X | cut -f1 | wc -l` example — a
/// discrepancy found by running a classifier against the refusal corpus rather
/// than by re-reading the bug.
///
/// Conservative by construction: an unrecognised stage collapses nothing, so
/// the pipeline keeps whatever verdict [`stage_trims`] gives it.
fn stage_collapses(stage: &str) -> bool {
    let tokens = stage_command(stage);
    let head = match tokens.first() {
        Some(h) => h.as_str(),
        None => return false,
    };
    match head {
        // Counts only — never the lines themselves.
        "wc" => true,
        "grep" => grep_is_counting(&tokens),
        // Whole-input digests: one line regardless of input size.
        "sha1sum" | "sha224sum" | "sha256sum" | "sha384sum" | "sha512sum" | "md5sum" | "b2sum"
        | "cksum" | "sum" => true,
        // `git patch-id` reduces an entire diff to one `<patch-id> <commit>` line.
        // This is the case that motivated the whole rule: see the bug above.
        "git" => tokens.get(1).is_some_and(|sub| sub == "patch-id"),
        _ => false,
    }
}

/// True when a `grep` stage carries a count flag (`-c` / `--count`, including
/// bundled short flags like `-ic`), making it an aggregator rather than a filter.
///
/// Takes the words of [`stage_command`], so a `-c` of a wrapper (`ionice -c 2 grep x`) is not
/// `grep`'s. That the words are unquoted makes the gate *less*
/// restrictive, which is the correct direction: a quoted `-c` used to be
/// invisible here, so a counting grep read as a trimmer and IL3 blocked a pipe
/// it is meant to allow. `grep '-c' p f` now reads as counting.
fn grep_is_counting(tokens: &[String]) -> bool {
    tokens.iter().any(|tok| {
        tok == "--count" || (tok.starts_with('-') && !tok.starts_with("--") && tok.contains('c'))
    })
}

/// Index of the token that names the program a pipeline segment actually runs, skipping what
/// the shell or a wrapper consumes first: leading `NAME=value` assignments, a closed set of
/// wrappers that exec their argument — `env` (plus its own assignments/flags), `nice [-n N]`,
/// `timeout [flags] DURATION`, `nohup`, `time`, `command`, `stdbuf`, `sudo [flags]`, `doas [flags]`, `ionice [flags]` — and the
/// compound-command
/// keywords that introduce a command (`if`, `while`, `until`, `do`, `then`, `else`, `elif`,
/// `!`). Grouping (`(`, `{`)
/// is NOT skipped here: [`executed_command`] strips it in both forms (standalone and glued to a
/// word), and [`inspect_command_words`] calls this on already-separated command words (where
/// grouping is syntax outside the `command` node or separated by the lexical scanner). A mutation
/// run showed a second grouping copy here could never fire.
///
/// Without it the first token was the head, so `FOO=1 cargo test | grep` read as the unknown
/// command `FOO=1`, fell to "ambiguous -> bounded", and the pipe masked cargo's exit status —
/// the harm IL-3 exists for, reproduced by exactly the `CARGO_TARGET_DIR=` prefix
/// `scripts/gate.sh` sets. docs/issues/archive/2026-09-24-il3-unbounded-pipe-block-is-bypassed-by-a-leading-env-assignment.md
/// The keywords and grouping are the source gate's half of the same premise: `do cat x`,
/// `( cat x )` and `{ cat x; }` read project source unchecked.
/// docs/issues/archive/2026-09-24-source-gate-is-bypassed-by-a-keyword-or-group-prefix.md
///
/// **A closed wrapper list, and the limit is stated rather than hidden:** a wrapper not named
/// here (`parallel`, a shell function) still reads as its own name and falls to bounded — the
/// module's documented false-negative direction, one unbuffered pipe, never a refusal of
/// something legitimate. `command` is on the list although `command -v cargo` is a one-line
/// lookup, so that one spelling is over-refused. The CALLER must slice the token list at this
/// index, not merely take its head: later checks read positions (`git`'s subcommand is
/// `tokens[1]`).
fn producer_index(tokens: &[String]) -> usize {
    fn is_assignment(t: &str) -> bool {
        let Some((name, _)) = t.split_once('=') else {
            return false;
        };
        let mut chars = name.chars();
        matches!(chars.next(), Some(c) if c == '_' || c.is_ascii_alphabetic())
            && chars.all(|c| c == '_' || c.is_ascii_alphanumeric())
    }
    // Options that take their value as the NEXT token. An option not listed is skipped alone,
    // and `-` counts as an option (`env -` is "empty environment", not a command).
    fn takes_value(wrapper: &str, opt: &str) -> bool {
        let valued: &[&str] = match wrapper {
            // Not `-S`/`--split-string`: its value IS the command (`env -S cargo test`), so
            // skipping it as a value would read `test` as the head.
            "env" => &["-u", "--unset", "-C", "--chdir"],
            // GNU `time` (as `/usr/bin/time`); bash's builtin only takes `-p`, which has none.
            "time" => &["-f", "-o", "--format", "--output"],
            "nice" => &["-n", "--adjustment"],
            "timeout" => &["-k", "-s", "--kill-after", "--signal"],
            "stdbuf" => &["-i", "-o", "-e", "--input", "--output", "--error"],
            // The value of each is a NAME or a path (`-u root`, `-D /tmp`), never the command:
            // read as the head, `sudo -u root cat x` would be the unknown program `root`.
            "sudo" => &[
                "-u",
                "-g",
                "-C",
                "-D",
                "-h",
                "-p",
                "-R",
                "-r",
                "-t",
                "-T",
                "-U",
                "--user",
                "--group",
                "--close-from",
                "--chdir",
                "--host",
                "--prompt",
                "--chroot",
                "--role",
                "--type",
                "--command-timeout",
                "--other-user",
            ],
            // doas takes `-a style`, `-C config`, `-u user`; its `-n` is a plain flag (non-interactive).
            "doas" => &["-a", "-C", "-u"],
            // ionice's `-n` IS valued (priority level), the opposite of doas's: the lists are keyed
            // by wrapper name for exactly that reason. -p/-P/-u adjust a running process and run no
            // command, but are skipped with their value all the same.
            "ionice" => &[
                "-c",
                "-n",
                "-p",
                "-P",
                "-u",
                "--class",
                "--classdata",
                "--pid",
                "--pgid",
                "--uid",
            ],
            _ => &[],
        };
        valued.contains(&opt)
    }
    let mut i = 0;
    while let Some(t) = tokens.get(i).map(String::as_str) {
        if is_assignment(t)
            || matches!(
                t,
                "if" | "while" | "until" | "do" | "then" | "else" | "elif" | "!"
            )
        {
            i += 1;
            continue;
        }
        match t {
            "env" | "nohup" | "time" | "command" | "nice" | "timeout" | "stdbuf" | "sudo"
            | "doas" | "ionice" => {
                i += 1;
                while let Some(opt) = tokens.get(i).filter(|o| o.starts_with('-')) {
                    i += if takes_value(t, opt) { 2 } else { 1 };
                }
                if t == "timeout" {
                    i += 1; // exactly one DURATION precedes the command
                }
            }
            _ => return i,
        }
    }
    i
}

/// Classify an LHS shell command as unbounded (arbitrarily-large output) for
/// IL3 purposes. Conservative: when shape parsing is ambiguous, treat as
/// bounded (allow the pipe) — false negatives cost a buffer dance, false
/// positives cost user friction.
///
/// Tokenizes with [`shell_tokens`], which changes two things. The head is now
/// the head the shell sees, so `'cargo' test` is unbounded (it used to read as
/// the unknown command `'cargo'` and fall through to bounded). And `-maxdepth`
/// is matched as a token rather than as the substring `" -maxdepth "`, so a
/// tab-separated or quoted flag is found. The token form has one pathological
/// false-bounded case the substring form did not — `find . -name -maxdepth`,
/// a file literally named `-maxdepth` — which is accepted: IL3 governs output
/// size, not safety, and the cost is one unbuffered pipe.
fn is_unbounded_lhs(lhs: &str) -> bool {
    // Sliced at the producer, not just re-headed: the branches below read positions
    // (`git`'s subcommand is tokens[1]). `executed_command` is that slice plus glued grouping.
    let tokens = executed_command(shell_tokens(lhs));
    let head = match tokens.first() {
        Some(h) => h.as_str(),
        None => return false,
    };

    // Always-unbounded executables: project-scale tools, package managers,
    // language runtimes, fast recursive searchers (rg/fd default-recurse).
    const UNBOUNDED_PREFIXES: &[&str] = &[
        "cargo", "npm", "pnpm", "yarn", "python", "python3", "pytest", "go", "mvn", "gradle", "rg",
        "fd",
    ];
    if UNBOUNDED_PREFIXES.contains(&head) {
        return true;
    }

    // grep is bounded by its file args unless promoted to recursive.
    if head == "grep" {
        return has_recursive_flag(lhs);
    }

    // find defaults to recursive; -maxdepth bounds it.
    if head == "find" {
        return !tokens
            .iter()
            .any(|tok| tok == "-maxdepth" || tok.starts_with("-maxdepth="));
    }

    // git defaults to unbounded — `log`, `diff` and `show` can each emit an
    // entire history — but half of its real piped uses name an explicit limit.
    // See [`git_output_is_bounded`] for the token set and why `--oneline` is
    // not in it.
    if head == "git" {
        return !git_output_is_bounded(&tokens);
    }

    false
}

/// True if the command line carries a `-r` / `-R` / `--recursive` flag as a
/// standalone token (avoids matching `-rich` or paths containing `-r`).
///
/// Tokenizes with [`shell_tokens`], so a quoted flag counts. `grep '-r' p .` is
/// recursive to the shell that runs it; before the conversion the token was
/// `'-r'` with the quotes attached, matched nothing, and quoting was a way to
/// hide a recursive grep from the IL3 unbounded check.
fn has_recursive_flag(cmd: &str) -> bool {
    shell_tokens(cmd)
        .iter()
        .any(|tok| tok == "-r" || tok == "-R" || tok == "--recursive")
}

/// True if this `git` subcommand emits O(1) lines *by construction*, so no
/// output-limiter flag exists for it to carry.
///
/// [`git_output_is_bounded`] asks whether the command line names a limiter, and
/// its whole vocabulary — `-n`, `--max-count`, `-3`, `--show-current`,
/// `--porcelain`, `--stat` — is `git log` / `git status` / `git diff` grammar.
/// The plumbing subcommands below have no such flag because they have nothing
/// to limit: `git rev-parse HEAD` prints one object id and stops. Judged purely
/// on the limiter test they are permanently unbounded, which is how
/// `git rev-parse HEAD | head -1` — 40 characters piped to a trimmer — came to
/// be refused as a context-flooding risk.
///
/// The two subcommands here that DO have an enumerating mode are excluded on
/// that flag rather than dropped from the list, since the single-value spelling
/// is the common one.
fn git_subcommand_is_single_line(tokens: &[String]) -> bool {
    let Some(sub) = tokens.get(1) else {
        return false;
    };
    // Flags are searched from index 2: index 0 is `git`, index 1 the subcommand.
    let has = |names: &[&str]| {
        tokens.iter().skip(2).any(|tok| {
            let flag = tok.split_once('=').map_or(tok.as_str(), |(name, _)| name);
            names.contains(&flag)
        })
    };
    match sub.as_str() {
        // One line, no enumerating mode at all.
        "patch-id" | "merge-base" | "symbolic-ref" | "describe" | "hash-object" => true,
        // `git rev-parse HEAD` is one id; `--all` and friends walk every ref.
        "rev-parse" => !has(&[
            "--all",
            "--branches",
            "--tags",
            "--remotes",
            "--glob",
            "--exclude",
        ]),
        // `git config <name>` reads one value; `--list` dumps the whole file.
        "config" => !has(&["--list", "-l", "--get-all", "--get-regexp"]),
        _ => false,
    }
}

/// True if this `git` subcommand emits at most one line *per argument*, so the
/// command line itself bounds the output: `git check-ignore -v a b c` prints at most
/// three lines, and there is no limiter flag for it to carry either.
///
/// Deliberately narrow. The report that prompted it proposed "any single-path query",
/// and one path bounds neither `git diff -- <file>` (one file's diff has no size limit)
/// nor `git ls-files <dir>` (a pathspec expands; measured 2026-09-24,
/// `git ls-files --error-unmatch src` printed 340 lines). The modes that read stdin or
/// print object content are excluded by flag.
/// BUG docs/issues/archive/2026-09-24-il3-refuses-git-plumbing-bounded-by-its-arguments.md
fn git_subcommand_is_argument_bounded(tokens: &[String]) -> bool {
    let Some(sub) = tokens.get(1) else {
        return false;
    };
    let has = |pred: &dyn Fn(&str) -> bool| tokens.iter().skip(2).any(|tok| pred(tok));
    match sub.as_str() {
        // One line per path; `--stdin` reads the paths from an unbounded stream.
        "check-ignore" => !has(&|t| t == "--stdin"),
        // `-t` / `-s` / `-e` answer about one object. Requiring one of them is the whole
        // check: cat-file's modes are mutually exclusive, so `-p`, `<type> <obj>` and the
        // `--batch*` family (which print content or stream from stdin) never carry one.
        // An explicit exclusion list was tried and removed — a mutation run showed it
        // could not fire without this requirement already having refused.
        "cat-file" => has(&|t| matches!(t, "-t" | "-s" | "-e")),
        _ => false,
    }
}

/// True if a `git` command line carries an explicit output limiter, making its
/// output bounded for IL3 purposes.
///
/// `git` sat on `UNBOUNDED_PREFIXES` unconditionally until 2026-08-16. That is
/// right for `git log` and wrong for how agents actually call git: measured over
/// 94 `git` IL3 refusals in one project's `usage.db`, **47 carried one of the
/// tokens below** — half the family, refused against this module's own stated
/// bias that when shape parsing is ambiguous we treat as bounded.
///
/// The cost asymmetry is what licenses being generous here. A false negative
/// (allowing the pipe) cannot flood the transcript, because the trimmer on the
/// right-hand side is what bounds the output — it costs only the queryable
/// `@cmd_*` buffer. A false positive costs a refusal on a command that was fine.
///
/// **Deliberately NOT a limiter: `--oneline`.** It bounds line *width*, not line
/// *count* — `git log --oneline` still emits one line per commit for every
/// commit. It appeared in 25 of those 94 refusals and is the most tempting false
/// entry; `il3_blocks_git_pipe_head_still` (the U-16 case) already pinned that
/// judgement before this function existed.
///
/// Mirrors the `grep` and `find` branches in [`is_unbounded_lhs`]: a head-token
/// match refined by a flag check, rather than a bare name match.
///
/// (GF-1 / GF-2 in `docs/trackers/archive/2026-08-16-iron-law-gate-firing-audit.md`,
/// which also records that this is the *incomplete* half of the fix in
/// `docs/issues/archive/2026-05-18-il3-overtriggers-bounded-lhs.md` — that one
/// split LHS into bounded/unbounded and put `git` wholesale on the wrong side.)
fn git_output_is_bounded(tokens: &[String]) -> bool {
    // Checked first: a subcommand that emits one line by construction carries no
    // limiter flag, so the token scan below can only ever return false for it.
    if git_subcommand_is_single_line(tokens) || git_subcommand_is_argument_bounded(tokens) {
        return true;
    }
    // skip(1): the head is `git` itself; a limiter is always an argument.
    tokens.iter().skip(1).any(|tok| {
        // Compare against the FLAG NAME, not the whole token. git spells a
        // valued long option both ways — `--stat` and `--stat=200`,
        // `--porcelain` and `--porcelain=v1` — and a whole-token equality test
        // matches the bare spelling while silently missing the attached one,
        // which is the same limiter and just as bounded. This subsumes the
        // `--max-count=` prefix test that used to be the only attached form
        // handled; a fourth special case was the alternative.
        let flag = tok.split_once('=').map_or(tok.as_str(), |(name, _)| name);
        matches!(
            flag,
            // an explicit commit/line count
            "-n" | "--max-count"
                // a single value by construction
                | "--show-current"
                // porcelain status — bounded by the working tree, not by history
                | "--porcelain" | "--short" | "-s"
                // a name/stat listing rather than a diff body
                | "--stat" | "--name-only" | "--name-status"
        )
            // git's attached count shorthands: `-3`, `-20`, and `-n5`. Strip
            // `-n` first so `-n5` is not tested as the bare `-<digits>` form
            // and rejected on the `n`; a bare `-n` yields an empty rest, fails
            // here, and is caught by the table above.
            || tok
                .strip_prefix("-n")
                .or_else(|| tok.strip_prefix('-'))
                .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))
    })
}

/// Source file extensions that should be accessed via codescout tools,
/// not raw shell commands. Mirrors `crate::ast::detect_language()` minus markdown.
const SOURCE_EXTENSIONS: &str = r"\.(rs|py|ts|tsx|js|cjs|mjs|jsx|go|java|kt|kts|c|cpp|cc|cxx|cs|rb|php|swift|scala|ex|exs|hs|lua|sh|bash)\b";

/// Shell commands whose primary job is reading file CONTENT.
///
/// `wc` was on this list until 2026-08-16 and is deliberately absent now: it
/// emits a measurement OF the content, never the content itself, and codescout
/// ships no tool that returns a line count — so the refusal named an alternative
/// that does not exist. The pipe gate already applies the same reasoning to `wc`
/// as an RHS aggregator. The distinction this list encodes is *content vs a
/// measurement of content*, not read-only vs mutating: `head` and `tail` are
/// read-only and stay blocked, because they return the file's bytes.
///
/// (GF-3 in `docs/trackers/archive/2026-08-16-iron-law-gate-firing-audit.md`; 18 of 111
/// measured `il3_shell_on_source` refusals.)
///
/// A list rather than a hand-written alternation, because
/// `src/prompts/guides/iron-laws-detail.md` (a reference document that `get_guide`
/// does not serve) documents these names and drifted
/// from them twice: once claiming a bounded-file carve-out that never existed
/// (B-9), then claiming the gate ignores the command entirely — which outlived
/// `wc`'s removal by a day and told the agent `wc` and `ls` were blocked when
/// neither was. `iron_laws_detail_gate_names_every_blocked_command` now derives
/// the guide's list from this one, so the next edit here fails the build until
/// the guide follows.
pub(crate) const SOURCE_ACCESS_COMMANDS: &[&str] =
    &["cat", "head", "tail", "sed", "awk", "less", "more"];

/// Split `s` on any separator in `seps` that appears *outside* single- or
/// double-quoted strings. Separators are checked in order — put longer
/// multi-char separators (e.g. `"&&"`) before their prefix (e.g. `"|"`) to
/// avoid a prefix match stealing the first character.
///
/// Backslash escaping outside single quotes is respected (`\"` does not close
/// a double-quoted string). Unclosed quotes are treated as closed at end-of-string.
/// Empty segments are silently dropped.
///
/// A lone `"&"` (the background operator) may be listed as a separator. It is matched only
/// where [`is_background_ampersand`] says it is one: `2>&1`, `>&2`, `&>`, `<&3` and `|&` all
/// contain the character and must stay whole.
fn split_outside_quotes(s: &str, seps: &[&str]) -> Vec<String> {
    let mut segments: Vec<String> = Vec::new();
    let mut seg_start = 0usize; // byte offset of current segment start
    let mut in_single = false;
    let mut in_double = false;
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let mut i = 0usize;

    'outer: while i < chars.len() {
        let (byte_pos, c) = chars[i];

        // Backslash: skip next char (escape) — only outside single quotes.
        if c == '\\' && !in_single {
            i += 2;
            continue;
        }

        // Toggle quote state.
        if c == '\'' && !in_double {
            in_single = !in_single;
            i += 1;
            continue;
        }
        if c == '"' && !in_single {
            in_double = !in_double;
            i += 1;
            continue;
        }

        // Outside quotes: check separators in order.
        if !in_single && !in_double {
            let remaining = &s[byte_pos..];
            for sep in seps {
                if remaining.starts_with(sep) {
                    if *sep == "&" && !is_background_ampersand(s, byte_pos) {
                        continue;
                    }
                    let seg = s[seg_start..byte_pos].trim();
                    if !seg.is_empty() {
                        segments.push(seg.to_string());
                    }
                    let sep_char_count = sep.chars().count();
                    i += sep_char_count;
                    seg_start = chars.get(i).map(|(b, _)| *b).unwrap_or(s.len());
                    continue 'outer;
                }
            }
        }

        i += 1;
    }

    // Remaining segment after the last separator.
    let last = s[seg_start..].trim();
    if !last.is_empty() {
        segments.push(last.to_string());
    }

    segments
}

/// Is the `&` at byte offset `at` in `s` the background operator, rather than part of a
/// redirection or of `&&`?
///
/// Judged by its neighbours, which is enough because the caller has already skipped quotes and
/// escapes: a `&` directly after `>`, `<`, `|` or `&` is the second half of `>&`, `<&`, `|&` or
/// `&&`, and one directly before `>` or `&` is the first half of `&>` or `&&`.
/// docs/issues/archive/2026-09-30-source-gate-is-bypassed-by-background-ampersand-sudo-xargs-and-command-substitution.md
fn is_background_ampersand(s: &str, at: usize) -> bool {
    let before = s[..at].chars().next_back();
    let after = s[at + 1..].chars().next();
    !matches!(before, Some('>' | '<' | '|' | '&')) && !matches!(after, Some('>' | '&'))
}

/// The separators that cut one run into the stages [`check_source_file_access`] inspects.
///
/// `|` is a pipe. A lone `&` is the background operator: it starts the command on its left in
/// the background and runs the one on its right, so `echo b & cat src/main.rs` reads source on
/// its right-hand side. With `&` in neither separator list that was ONE segment whose head was
/// `echo`, and the gate never saw the `cat`.
/// docs/issues/archive/2026-09-30-source-gate-is-bypassed-by-background-ampersand-sudo-xargs-and-command-substitution.md
///
/// **A stage separator, deliberately NOT a run separator.** Runs (`&&`, `||`, `;`, newline) are
/// the unit a `cd` can move, because they execute in sequence in the same shell. A backgrounded
/// command runs in a subshell, so `cd /tmp & cat src/main.rs` moves nothing, exactly as a `cd`
/// inside a pipeline stage does. As a run separator the `cd` would count, the relative path
/// would resolve against /tmp, read as outside the project, and the read would be ALLOWED: a
/// bypass created by the fix for a bypass. As a stage separator the run has two stages, so
/// `cd_effect` (which applies only to a single-stage run) is never consulted.
/// `|&` is a pipe that also carries stderr, and is listed before `|` so the `&` is not left as
/// the head of the next stage (`echo x |& cat src/main.rs` read its stage as `& cat …`, headed
/// by `&`). Both separators are matched by `split_outside_quotes`, which keeps `2>&1`, `>&2`,
/// `&>` and `<&3` whole.
const SOURCE_GATE_STAGE_SEPARATORS: &[&str] = &["|&", "|", "&"];

/// Returns a hint string if `command` is a file-reading tool targeting a source file,
/// `None` if the command is safe to execute.
///
/// Two-part heuristic: both a blocked command name AND a source file extension must be
/// present in the command string. Use codescout tools instead: `read_file`, `symbols` for
/// reading. `grep` is no longer blocked here (it has its own MCP tool and is exempted
/// command-wide, see docs/issues/archive/2026-09-14-il3-grep-remedy-assumes-symbol-lookup-for-identifier-shaped-patterns.md).
///
/// The command name is matched against the segment's first token as the *shell* sees
/// it ([`shell_tokens`]). This closes a bypass: `'cat' src/main.rs` used to yield the
/// first token `'cat'` — quotes attached — which matched no blocked command name, so
/// the block was skipped while the shell happily ran `cat`. The same applies to
/// `\cat` and `c"at"`. The extension half still scans the whole raw segment, on
/// purpose, so quoted paths like `cat "src/main.rs"` stay caught.
///
/// Known limits:
/// - Variable expansion (`cat $FILE`) is undetectable at parse time — accepted.
/// - **A reader inside an argument of another command is not seen.** `$(cat f.rs)`,
///   `` `cat f.rs` ``, `bash -c 'cat f.rs'` and `eval cat f.rs` put the reader INSIDE the
///   argument list of the head command, and a rule that classifies a segment by its head can
///   not see into one, however long a wrapper list grows: `bash -c` and `eval` take arbitrary
///   code, which no parser closes. The gate steers callers to `read_file`/`symbols`; it is not
///   a security boundary (`acknowledge_risk: true` is the sanctioned escape and this is the
///   unsanctioned one).
/// - **`xargs <reader>` is refused wholesale, and that is an over-refusal by design.** Its paths
///   arrive on stdin, so the segment names none and a path-based verdict has nothing to check
///   (`find . -name '*.rs' | xargs cat`); `ls docs | xargs cat` is refused too, because the gate
///   cannot tell the two apart. `acknowledge_risk: true` is the exit.
/// - **A wrapper the head rule does not skip** still reads as its own name: `parallel` and
///   `find -exec cat {} +` (both measured bypasses on the live binary, 2026-09-30: their command
///   is not in head position, so no skip-list can express it), and a shell function. `sudo`,
///   `doas`, `ionice` and `xargs` were closed here; `env`, `nohup`, `time`, keywords and groups
///   by [`executed_command`] (PR #29).
/// - Heredocs (`cat <<'EOF'`) read stdin, not a file; any source extension appearing
///   inside the heredoc body is not a filename argument. The body is removed by
///   [`strip_heredoc_bodies`] before the segment split, so it cannot contribute
///   either a filename or a segment boundary. Stripping before the split is
///   load-bearing: a `|` inside the body would otherwise cut the body into
///   segments that are each read as a command.
pub fn check_source_file_access(command: &str, project_root: &Path) -> Option<String> {
    static CMD_RE: std::sync::OnceLock<Option<Regex>> = std::sync::OnceLock::new();
    static EXT_RE: std::sync::OnceLock<Option<Regex>> = std::sync::OnceLock::new();
    let cmd_re = CMD_RE
        .get_or_init(|| Regex::new(&format!(r"\b({})\b", SOURCE_ACCESS_COMMANDS.join("|"))).ok())
        .as_ref()?;
    let ext_re = EXT_RE
        .get_or_init(|| Regex::new(SOURCE_EXTENSIONS).ok())
        .as_ref()?;

    // Analyse shell *structure*, not the raw string: a heredoc body is data, so it
    // has to go BEFORE the split. Testing for `<<` per-segment afterwards protects
    // only the segment holding the opener — the body's own pipes have already become
    // segment boundaries, and each following fragment is then read as a command.
    // `detect_il3_violation` has stripped first since the pipe gate's heredoc fix;
    // this gate kept the older approximation. Dropping the body also closes a
    // bypass the per-segment skip created: `cat src/main.rs <<< x` contains `<<`,
    // so the whole segment used to be skipped and the read went through.
    // BUG docs/issues/archive/2026-08-17-heredoc-carve-out-defeated-by-a-pipe-in-the-body.md
    let stripped = shell_syntax(command);

    // Split on compound-command operators, pipes and newlines, respecting quoted
    // strings. Order: "&&"/"||" before "|" so that "||" is not mis-split as two "|"
    // tokens; "\n" shares no prefix with the others so its position is free.
    //
    // The newline matters because a segment's command is its FIRST token: without it a
    // multi-line command was one segment, and `echo hi\ncat src/main.rs` read project
    // source unchecked. Quote-safety needs no extra work — `split_outside_quotes` carries
    // quote state across line breaks, so a newline inside "..." is data.
    // BUG docs/issues/archive/2026-08-17-source-gate-does-not-split-on-newlines.md
    // Two-level split, because a `cd` moves the shell for what comes AFTER it and
    // the gate has to know where "relative" now points. Sequential operators bound
    // a *run* — the unit a `cd` can move — and a pipeline inside one run shares a
    // single cwd, since `cd x | cmd` puts the cd in a subshell that cannot affect
    // the other stage. Propagating cwd across a pipe would be a bypass rather than
    // a carve-out.
    // BUG docs/issues/archive/2026-08-17-source-gate-treats-relative-paths-after-cd-as-in-project.md
    let runs = split_outside_quotes(&stripped, &["&&", "||", ";", "\n"]);

    // `run_command` starts at the project root, so that is the cwd until a `cd`
    // says otherwise — which is exactly the old "relative is inside by
    // construction" assumption, now written down as state instead of assumed.
    let mut blocked: Option<String> = None;
    // Every run holding an offender, not just the first: the rerun offered below must
    // not carry a second blocked clause, or it is refused on its first use.
    let mut offending_runs: Vec<usize> = Vec::new();
    for reader in reader_segments(&runs, cmd_re, project_root) {
        // The first offender of a run is the one the hint names; the run is already counted.
        if offending_runs.last() == Some(&reader.run_idx) {
            continue;
        }
        // The file must live inside the project, because the hint routes to
        // symbols/read_file and those resolve against the active project. A reader run by
        // `xargs` reads paths the segment does not name, so there is nothing to resolve:
        // it is refused as an unresolvable path is.
        if reader.stdin_fed
            || segment_reads_project_source(&reader.seg, ext_re, project_root, &reader.cwd)
        {
            blocked.get_or_insert_with(|| reader.seg.clone());
            offending_runs.push(reader.run_idx);
        }
    }
    let blocked = blocked?;

    // Derive the hint from the specific command that triggered the block.
    let first_cmd = executed_reader_command(shell_tokens(blocked.as_str()))
        .0
        .into_iter()
        .next()
        .unwrap_or_default();
    let remedy: String = match first_cmd.as_str() {
        "sed" | "awk" => "use read_file(path, start_line, end_line), symbols(path), \
                 symbols(name=..., include_body=true), or grep(regex) instead. \
                 Re-run with acknowledge_risk: true if you need raw shell access."
            .to_string(),

        _ => "use read_file(path, start_line, end_line) or symbols(path) + \
             symbols(name=..., include_body=true) instead. \
             Re-run with acknowledge_risk: true if you need raw shell access."
            .to_string(),
    };

    // An unexpanded expansion in the blocked clause means `path_is_within_project` took
    // its conservative branch: the gate never resolved where the path points. Say so,
    // because the remedy above is UNFOLLOWABLE when the path is outside the project —
    // `read_file`/`symbols` resolve against the ACTIVE PROJECT, which is the exact
    // failure `segment_reads_project_source` was added to prevent (25 of 111 measured
    // refusals named an out-of-project path). Reuses the predicate that produced the
    // verdict, so the message cannot drift from it.
    // BUG docs/issues/archive/2026-09-10-source-gate-joins-an-unexpanded-var-path-onto-the-project-root.md
    let unresolved_note = if shell_tokens(blocked.as_str())
        .iter()
        .any(|t| has_unexpanded_expansion(t))
    {
        "NOTE: this clause contains an unexpanded shell expansion, so the gate could not \
         resolve where the path points and blocked conservatively. If it resolves OUTSIDE \
         the project, re-run with the path written out literally — an absolute path outside \
         the root is checked and allowed. "
    } else {
        ""
    };
    // The other refusal whose path the gate never saw: `xargs cat` is handed its files on
    // stdin by an earlier stage, so "which file?" has no answer in the clause itself.
    let stdin_note = if executed_reader_command(shell_tokens(blocked.as_str())).1 {
        "NOTE: `xargs` hands this reader its paths on stdin, so the gate could not see which \
         files it reads and blocked conservatively. Name the files to read_file/symbols, or \
         re-run with acknowledge_risk: true if they are not project source. "
    } else {
        ""
    };

    // Name the offending clause, mirroring `detect_il3_violation`'s pattern: a compound
    // command still refuses in full (running the permitted clauses anyway is a worse
    // contract -- the caller could not tell which side effects happened), but the caller
    // should not have to re-derive which of several clauses tripped it. `runs` was
    // already computed above; re-splitting each run on `|` here is cheap (no regex, no
    // filesystem check) and lets this count the WHOLE command rather than stopping at
    // the first offender, which the detection loop above deliberately does via `break`.
    let total_clauses: usize = runs
        .iter()
        .map(|run| split_outside_quotes(run, SOURCE_GATE_STAGE_SEPARATORS).len())
        .sum();
    let others = total_clauses.saturating_sub(1);
    let clause_note = if others > 0 {
        format!(
            "offending clause: `{}` ({others} other clause{} in this command {} not run). ",
            blocked.trim(),
            if others == 1 { "" } else { "s" },
            if others == 1 { "was" } else { "were" },
        )
    } else {
        String::new()
    };

    let rerun_note = rerun_without_offenders(command, &stripped, &runs, &offending_runs);

    // A clause that only WRITES an unresolved path reads no source, so "use read_file" is the
    // wrong advice for it. The verdict is unchanged: only the text that goes with it differs.
    // docs/trackers/frictions/il3-gate-refuses-scratchpad-writes-with-an-unexpanded-variable-path.md
    let (unresolved_note, remedy) = if clause_only_writes_an_unresolved_path(&blocked, ext_re) {
        (
            "",
            "this clause only WRITES a file whose path starts with an unexpanded shell \
             expansion, so the gate cannot resolve where it points and blocked it \
             conservatively; it does not read source. Create the file with \
             create_file(path, content), or write the path out literally (an absolute path \
             outside the project is checked and allowed). \
             Re-run with acknowledge_risk: true if you need raw shell access."
                .to_string(),
        )
    } else {
        (unresolved_note, remedy)
    };
    Some(format!(
        "{clause_note}{rerun_note}{unresolved_note}{stdin_note}{remedy}"
    ))
}

/// A segment of a command whose executed command is a source reader ([`SOURCE_ACCESS_COMMANDS`]),
/// with the shell's working directory for it.
struct ReaderSegment {
    /// The sequential run (`&&`, `||`, `;`, newline) the segment belongs to.
    run_idx: usize,
    seg: String,
    cwd: Cwd,
    /// The reader gets its paths on stdin (`xargs cat`): the segment names none.
    stdin_fed: bool,
}

/// The reader segments of `runs`, in command order, for a shell that starts at `start`.
///
/// The one walk that the strict source gate ([`check_source_file_access`]) and the delivery of
/// what rests on a read file ([`project_source_reads`]) share. A `cd` that is a whole run moves
/// the shell for the runs after it; a pipeline inside one run shares a single cwd, since
/// `cd x | cmd` puts the `cd` in a subshell. Only the *executed* command of a segment counts, so a
/// quoted argument naming a reader (`git commit -m "tail-50 of log"`) is not one, and `do cat x`,
/// `( cat x )`, `sudo cat x` and `xargs cat` are.
fn reader_segments(runs: &[String], cmd_re: &Regex, start: &Path) -> Vec<ReaderSegment> {
    let mut cwd = Cwd::At(start.to_path_buf());
    let mut readers = Vec::new();
    for (run_idx, run) in runs.iter().enumerate() {
        let stages = split_outside_quotes(run, SOURCE_GATE_STAGE_SEPARATORS);
        // Only a `cd` that is a whole run moves the shell for later runs.
        if stages.len() == 1 {
            if let Some(next) = cd_effect(&stages[0], &cwd) {
                cwd = next;
                continue;
            }
        }
        for seg in stages {
            let (exec, stdin_fed) = executed_reader_command(shell_tokens(&seg));
            let first_token = exec.into_iter().next().unwrap_or_default();
            if cmd_re.is_match(&first_token) {
                readers.push(ReaderSegment {
                    run_idx,
                    seg,
                    cwd: cwd.clone(),
                    stdin_fed,
                });
            }
        }
    }
    readers
}

/// The project source files that the shell readers of `command` read, as absolute paths under
/// `project_root`, in command order and without duplicates, for a shell that starts at `start`
/// (the project root, or the directory a `run_command` `cwd` names).
///
/// The strict gate asks the same question of the same walk ([`reader_segments`]) and answers
/// "cannot tell" with a refusal. This answers it with nothing: a path with an unexpanded
/// expansion, a `..`, a relative path after a `cd` that was not resolved, a path an `xargs` reader
/// gets on stdin, or a token that is not a file is left out. Its caller delivers what rests on
/// each file (docs/superpowers/specs/2026-12-14-shell-source-reads-deliver-anchored-context-design.md),
/// which is advice, so a miss costs a block and never a refusal.
pub(crate) fn project_source_reads(
    command: &str,
    project_root: &Path,
    start: &Path,
) -> Vec<PathBuf> {
    let Some((cmd_re, ext_re)) = source_reader_patterns() else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = Vec::new();
    for reader in reader_segments(&sequential_runs(command), cmd_re, start) {
        for file in source_files_of(&reader, ext_re, project_root) {
            if !files.contains(&file) {
                files.push(file);
            }
        }
    }
    files
}

/// Is the long output of `command`, in a shell that starts at `start`, the text of source files?
/// In any tree, not only in the project. `run_command` then shows its first page; every other long
/// output shows its head and tail, because the end of a log or a build is what its reader needs.
///
/// So one source read is not enough: `sed -n 1,2p a.rs; python3 long.py` is the output of the
/// script. Each command must be a reader, a search or a quiet one ([`PAGE_COMMANDS`]), with no
/// substitution and nothing in the background, and each file reader that opens a pipeline must
/// name source files and no other file. A reader that writes its text to a file (`cat > a.rs <<E`,
/// `sed -i`) is quiet. A miss costs the page, never the output. A name that the shell expands
/// (`*.log`, `$LOG`) is not seen: a `$` also stands in `sed -n '10,$p'`.
pub(crate) fn prints_source(command: &str, start: &Path) -> bool {
    // The top of `start` itself, so a drive prefix is kept.
    let (Some(disk), Some((cmd_re, ext_re))) = (start.ancestors().last(), source_reader_patterns())
    else {
        return false;
    };
    let runs = sequential_runs(command);
    let runs_something_else = |run: &String| {
        // A run ends at a newline, so one inside it stands in a quote, which nothing here reads.
        ["$(", "`", "<(", ">(", "\n"]
            .iter()
            .any(|sub| run.contains(sub))
            || split_outside_quotes(run, &["&"]).len() > 1
    };
    if runs.iter().any(runs_something_else) {
        return false;
    }
    let stages: Vec<Vec<String>> = runs
        .iter()
        .map(|run| split_outside_quotes(run, SOURCE_GATE_STAGE_SEPARATORS))
        .collect();
    let only_page_commands = stages.iter().flatten().all(|seg| {
        executed_command(shell_tokens(seg))
            .first()
            .is_none_or(|head| {
                head.starts_with('#') // a comment line
                    || SOURCE_ACCESS_COMMANDS.contains(&head.as_str())
                    || PAGE_COMMANDS.contains(&head.as_str())
            })
    });
    if !only_page_commands {
        return false;
    }
    let mut prints = false;
    for reader in reader_segments(&runs, cmd_re, start) {
        // `… | head -300` cuts what the first command of its pipeline prints.
        let opens = stages[reader.run_idx].first() == Some(&reader.seg);
        if !opens || !prints_what_it_reads(&reader.seg) {
            continue;
        }
        // The extension ENDS the name: `run.py.log` is a log.
        let is_source = |f: &Path| {
            f.extension()
                .is_some_and(|e| ext_re.is_match(&format!(".{}", e.to_string_lossy())))
        };
        let names_another_file = shell_tokens(&reader.seg).iter().any(|tok| {
            matches!(&reader.cwd, Cwd::At(base) if base.join(tok).is_file())
                && !is_source(Path::new(tok))
        });
        if names_another_file || source_files_of(&reader, ext_re, disk).is_empty() {
            return false;
        }
        prints = true;
    }
    prints
}

/// Commands that may stand beside a source read in a page: searches, filters and quiet ones.
const PAGE_COMMANDS: &[&str] = &[
    "grep", "egrep", "fgrep", "rg", "nl", "cut", "tr", "sort", "uniq", "wc", "ls", "cd", "pwd",
    "echo", "printf", "true", "test", "[",
];

/// `false` for a reader segment whose text goes to a file: `cat > f`, `cat a.rs >> f`, `sed -i`.
fn prints_what_it_reads(seg: &str) -> bool {
    let tokens = shell_tokens(seg);
    let to_a_file = tokens
        .iter()
        .any(|t| t.starts_with('>') || t.starts_with("1>") || t.starts_with("&>"));
    let in_place = tokens.iter().any(|t| t == "sed")
        && tokens.iter().any(|t| {
            t.starts_with("--in-place")
                || t.strip_prefix('-').is_some_and(|f| {
                    f.trim_start_matches(['n', 'E', 'r', 's', 'u', 'z'])
                        .starts_with('i')
                })
        });
    !to_a_file && !in_place
}

/// [`SOURCE_ACCESS_COMMANDS`] and [`SOURCE_EXTENSIONS`], compiled.
fn source_reader_patterns() -> Option<(&'static Regex, &'static Regex)> {
    static CMD_RE: std::sync::OnceLock<Option<Regex>> = std::sync::OnceLock::new();
    static EXT_RE: std::sync::OnceLock<Option<Regex>> = std::sync::OnceLock::new();
    let cmd_re = CMD_RE
        .get_or_init(|| Regex::new(&format!(r"\b({})\b", SOURCE_ACCESS_COMMANDS.join("|"))).ok());
    let ext_re = EXT_RE.get_or_init(|| Regex::new(SOURCE_EXTENSIONS).ok());
    Some((cmd_re.as_ref()?, ext_re.as_ref()?))
}

/// The commands of `command` that run in sequence, without heredoc bodies and comments.
fn sequential_runs(command: &str) -> Vec<String> {
    split_outside_quotes(&shell_syntax(command), &["&&", "||", ";", "\n"])
}

/// The files under `root` with a source extension that `reader` names, as absolute paths.
fn source_files_of(reader: &ReaderSegment, ext_re: &Regex, root: &Path) -> Vec<PathBuf> {
    let Cwd::At(base) = &reader.cwd else {
        return Vec::new();
    };
    if reader.stdin_fed {
        return Vec::new();
    }
    shell_tokens(&reader.seg)
        .into_iter()
        .filter(|tok| {
            !tok.starts_with('-') && ext_re.is_match(tok) && !has_unexpanded_expansion(tok)
        })
        .filter(|tok| {
            !Path::new(tok)
                .components()
                .any(|c| matches!(c, Component::ParentDir))
        })
        // `join` keeps an absolute path as it is.
        .map(|tok| base.join(tok))
        .filter(|abs| abs.starts_with(root) && abs.is_file())
        .collect()
}

/// The part of the source gate's refusal that hands back what it did NOT block: the
/// command minus every offending run, ready to re-run — or, where dropping a clause
/// could change what the others do, the reason no rewrite is offered.
///
/// The refusal itself stays whole (see the clause note in `check_source_file_access`).
/// A rewrite is only sound for a flat `;`/newline sequence, because `split_outside_quotes`
/// drops the separators: re-joining `test -f x && rm y` with `;` would make the `rm`
/// unconditional, and a `;` inside a loop, `if`, `( … )` or `{ … }` is not a top-level
/// separator at all.
/// BUG docs/issues/archive/2026-09-24-source-gate-refusal-discards-the-clauses-it-did-not-block.md
fn rerun_without_offenders(
    command: &str,
    stripped: &str,
    runs: &[String],
    offending_runs: &[usize],
) -> String {
    let kept: Vec<&str> = runs
        .iter()
        .enumerate()
        .filter(|(i, _)| !offending_runs.contains(i))
        .map(|(_, run)| run.trim())
        .collect();
    if kept.is_empty() {
        // Every clause is blocked (or the command was one clause): nothing to hand back.
        return String::new();
    }
    // Checked against the ORIGINAL command: the gate strips heredoc bodies before the
    // split, so a rewrite built from `stripped` would silently lose the body.
    if command.contains("<<") {
        return "No rerun offered: the command has a heredoc, and a rewrite would drop its \
                body. "
            .to_string();
    }
    // A comment runs to the end of its LINE, but the split treats `;` inside it as a separator
    // and the rerun re-joins lines with `; ` — either way the comment swallows clauses the
    // shell would, or would not, have run. Checked over the whole command, not only the kept
    // runs: `cat x # c; echo b` never runs `echo b`, so offering it changes the meaning.
    if has_unquoted_comment(command) {
        return "No rerun offered: the command has a `#` comment, and re-joining its clauses \
                would change which of them the comment swallows. "
            .to_string();
    }
    // A line ending in `|`, `&` or `\` continues onto the next, so the newline split cut one
    // command in two and the halves are not independent clauses.
    if runs
        .iter()
        .any(|run| run.trim_end().ends_with(['|', '&', '\\']))
    {
        return "No rerun offered: a line ends in `|`, `&` or `\\` and continues onto the next, \
                so its clauses are not independent. "
            .to_string();
    }
    if split_outside_quotes(stripped, &["&&", "||"]).len() > 1 {
        return "No rerun offered: the clauses are joined by && or ||, so dropping one would \
                change which of the others run. "
            .to_string();
    }
    const COMPOUND_KEYWORDS: &[&str] = &[
        "if", "then", "else", "elif", "fi", "for", "while", "until", "do", "done", "case", "esac",
        "select", "function", "!",
    ];
    let compound = runs.iter().any(|run| {
        has_unquoted_grouping(run)
            || shell_tokens(run)
                .first()
                .is_some_and(|head| COMPOUND_KEYWORDS.contains(&head.as_str()))
    });
    if compound {
        return "No rerun offered: the command uses a loop, conditional or group, where `;` is \
                not a top-level separator. "
            .to_string();
    }
    format!("Re-run the rest as: `{}`. ", kept.join("; "))
}

/// True if `s` holds an unquoted `(`, `)`, `{`, `}` or backtick — a subshell, group,
/// brace expansion or command substitution, inside which `;` does not separate the
/// command's top-level clauses. Quoted text is skipped for the same reason
/// `split_outside_quotes` skips it: a `;` in quotes never became a run boundary, so
/// grouping there cannot have been cut. That also keeps `awk '{print $1}'`, common in
/// compound commands, from suppressing the rerun.
fn has_unquoted_grouping(s: &str) -> bool {
    let mut in_single = false;
    let mut in_double = false;
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' if !in_single => {
                chars.next();
            }
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            '(' | ')' | '{' | '}' | '`' if !in_single && !in_double => return true,
            _ => {}
        }
    }
    false
}

/// True if `s` holds a shell comment: an unquoted `#` that starts a word (at the start of the
/// text or after whitespace). `echo a#b` and `echo '# x'` hold none.
fn has_unquoted_comment(s: &str) -> bool {
    let mut in_single = false;
    let mut in_double = false;
    let mut prev_is_space = true;
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' if !in_single => {
                chars.next();
                prev_is_space = false;
                continue;
            }
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            '#' if !in_single && !in_double && prev_is_space => return true,
            _ => {}
        }
        prev_is_space = c.is_whitespace() || (!in_single && !in_double && c == ';');
    }
    false
}

/// The shell's working directory for a segment, as far as the gate can tell.
///
/// [`Cwd::At`] is a directory the gate resolved completely; [`Cwd::Unknown`] is a
/// `cd` it could not, and behaves exactly like the pre-`cd`-tracking gate — every
/// relative token counts as in-project. Two variants rather than three because
/// "no `cd` yet" is just `At(project_root)`: that is where `run_command` starts.
#[derive(Clone)]
enum Cwd {
    At(PathBuf),
    Unknown,
}

/// The cwd a `cd` segment produces, or `None` when `seg` is not a `cd` at all.
///
/// Only a target the gate can resolve completely yields [`Cwd::At`]; anything
/// else yields [`Cwd::Unknown`], which keeps the old blocking verdict. The gate
/// must open only on a move it fully understands — the point is to stop
/// unfollowable refusals, not to widen shell access to project source.
///
/// A bare `cd` and `cd ~` mean `$HOME` and are deliberately left unresolved. The
/// alternative makes this gate's verdict depend on the environment, and the only
/// cost of not resolving them is that a rare command keeps being refused, which
/// is the safe direction.
fn cd_effect(seg: &str, cwd: &Cwd) -> Option<Cwd> {
    let tokens = shell_tokens(seg);
    if tokens.first().map(String::as_str) != Some("cd") {
        return None;
    }
    // Bare `cd` → $HOME. Deliberately unresolved; see the doc comment.
    let Some(target) = tokens.get(1) else {
        return Some(Cwd::Unknown);
    };
    // `~`/`~/…` is $HOME again; `cd -` is the previous directory, which the gate
    // does not track; `$VAR` and command substitution cannot be resolved at parse
    // time at all.
    if target.starts_with('~') || target == "-" || target.contains('$') || target.contains('`') {
        return Some(Cwd::Unknown);
    }
    let path = Path::new(target.as_str());
    if path.is_absolute() {
        return Some(Cwd::At(path.to_path_buf()));
    }
    // A relative target is only as good as the base it joins onto, and `..` would
    // need lexical normalisation before any later `starts_with` could be trusted.
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Some(Cwd::Unknown);
    }
    Some(match cwd {
        Cwd::At(base) => Cwd::At(base.join(path)),
        Cwd::Unknown => Cwd::Unknown,
    })
}

/// The folder a command works in once its leading `cd`s ran: `start` when it opens with none, `None`
/// when one goes where this parser cannot follow ([`cd_effect`]).
///
/// Only the opening counts. A `cd` further on may enter a folder that an earlier clause makes
/// (`git worktree add X && cd X`), so what is on disk now says nothing about it. An assignment, an
/// `export` or a `set` before the `cd` moves nothing and is passed over.
pub(crate) fn opening_dir(command: &str, start: &Path) -> Option<PathBuf> {
    let stripped = shell_syntax(command);
    let mut cwd = Cwd::At(start.to_path_buf());
    for run in split_outside_quotes(&stripped, &["&&", "||", ";", "\n"]) {
        // A `cd` in a pipeline or in the background runs in a subshell and moves nothing.
        if split_outside_quotes(&run, SOURCE_GATE_STAGE_SEPARATORS).len() != 1 {
            break;
        }
        if let Some(next) = cd_effect(&run, &cwd) {
            cwd = next;
            continue;
        }
        let tokens = shell_tokens(&run);
        let setup = matches!(tokens.first().map(String::as_str), Some("export" | "set"))
            || (!tokens.is_empty() && tokens.iter().all(|t| is_assignment(t)));
        if !setup {
            break;
        }
    }
    match cwd {
        Cwd::At(dir) => Some(dir),
        Cwd::Unknown => None,
    }
}

/// `NAME=value`, a shell assignment word.
fn is_assignment(token: &str) -> bool {
    token.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty()
            && !name.starts_with(|c: char| c.is_ascii_digit())
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// True if `seg` names a source file that lives inside `project_root`, given the
/// shell's effective `cwd` for this segment.
///
/// The gate's remedy is *"use symbols / read_file instead"*, and both resolve
/// against the **active project** — they cannot serve a path the index does not
/// cover. Until 2026-08-16 the extension match alone decided, so reading a
/// dependency's source under `~/.cargo/registry`, a sibling repo, or a file in
/// `~/.config` was refused with a suggestion that could not be followed. That is
/// a worse failure than a strict gate: a strict gate at least leaves a correct
/// path open. Measured: **25 of 111** `il3_shell_on_source` refusals in
/// codescout's own `usage.db` named a path outside the project.
///
/// Token-level rather than whole-segment, which is what makes the path check
/// possible at all. [`shell_tokens`] strips quoting, so `cat "src/main.rs"` is
/// still caught — the case the previous whole-segment scan existed to cover.
///
/// (GF-3 in `docs/trackers/archive/2026-08-16-iron-law-gate-firing-audit.md`.)
fn segment_reads_project_source(seg: &str, ext_re: &Regex, project_root: &Path, cwd: &Cwd) -> bool {
    let tokens = shell_tokens(seg);
    // Positive evidence that this segment searches somewhere else entirely: an
    // operand — not an option — that is absolute and does not live under the root.
    let targets_outside = tokens.iter().any(|tok| {
        let p = Path::new(tok.as_str());
        !tok.starts_with('-') && p.is_absolute() && !p.starts_with(project_root)
    });
    tokens.iter().any(|tok| {
        if !ext_re.is_match(tok) {
            return false;
        }
        // An option carrying an extension is a FILTER, not a file operand:
        // nothing is read *from* `--include='*.mjs'`. Being relative, it used to
        // force the in-project verdict on its own and refuse a sweep of a sibling
        // repo. Discount it only when the segment says where it is really
        // searching — absent that evidence the glob is the sole token naming the
        // extension, and `grep -rn x src/ --include='*.rs'` genuinely is a
        // project source read.
        if tok.starts_with('-') && targets_outside {
            return false;
        }
        path_is_within_project(tok, project_root, cwd)
    })
}

/// Whether `tok` carries a shell expansion this gate cannot resolve — `$VAR`,
/// `${VAR}`, `$(cmd)`, or a backtick substitution.
///
/// ONE predicate with TWO callers, deliberately: [`path_is_within_project`] uses it to
/// reach its conservative branch for a stated reason instead of joining the literal
/// token onto the project root, and [`check_source_file_access`] uses it to say so in
/// the refusal. Sharing it is what stops the message drifting from the verdict that
/// produced it — a second copy of this test would be free to disagree.
///
/// Deliberately crude. A filename may legally contain `$` on Unix, so this
/// over-matches; that costs nothing, because both callers use it only to reach the
/// BLOCKING verdict they would have reached anyway. It must never be used to open the
/// gate.
fn has_unexpanded_expansion(tok: &str) -> bool {
    tok.contains('$') || tok.contains('`')
}
/// The length of the output-redirection operator `tok` starts with (`>`, `>>`, `2>`, `&>`),
/// or `None` when it starts with none.
fn redirect_operator_len(tok: &str) -> Option<usize> {
    let rest = tok.trim_start_matches(|c: char| c.is_ascii_digit() || c == '&');
    let arrows = rest.chars().take_while(|c| *c == '>').count();
    (1..=2)
        .contains(&arrows)
        .then(|| tok.len() - rest.len() + arrows)
}

/// Whether `tokens[i]` is the file an output redirection writes: the token after a bare
/// operator (`> f`), or a token with the operator attached (`>f`).
fn is_redirect_target(tokens: &[String], i: usize) -> bool {
    if let Some(n) = redirect_operator_len(&tokens[i]) {
        return n < tokens[i].len();
    }
    i > 0 && redirect_operator_len(&tokens[i - 1]).is_some_and(|n| n == tokens[i - 1].len())
}

/// True when the blocked `clause` names no source file to READ: every token that matches
/// `ext_re` or carries an unexpanded expansion is the target of an output redirection, and at
/// least one carries an expansion. Such a clause (`cat > $S/opt.sh <<EOF`) is refused only
/// because the gate cannot resolve where the written path points. It judges the advice that
/// accompanies the refusal, never the refusal, so it cannot open the gate.
fn clause_only_writes_an_unresolved_path(clause: &str, ext_re: &Regex) -> bool {
    let tokens = shell_tokens(clause);
    let mut saw_expansion = false;
    for (i, tok) in tokens.iter().enumerate() {
        let expands = has_unexpanded_expansion(tok);
        if (expands || ext_re.is_match(tok)) && !is_redirect_target(&tokens, i) {
            return false;
        }
        saw_expansion |= expands;
    }
    saw_expansion
}

/// Whether a path token resolves inside `project_root`, given the shell's
/// effective working directory for the segment.
///
/// Conservative in the blocking direction: anything that cannot be resolved
/// counts as inside, so an unparseable or exotic path keeps the pre-2026-08-16
/// behaviour rather than silently opening the gate.
///
/// `cwd` is what a preceding `cd` did. It starts at `project_root` — which is
/// where `run_command` actually starts — so a relative token is inside by
/// construction until something moves the shell, exactly the old behaviour.
/// [`Cwd::Unknown`] means a `cd` the gate could not resolve, and also keeps the
/// blocking verdict: the gate opens only on a move it fully understands.
///
/// BUG docs/issues/archive/2026-08-17-source-gate-treats-relative-paths-after-cd-as-in-project.md
fn path_is_within_project(tok: &str, project_root: &Path, cwd: &Cwd) -> bool {
    // Nothing in this gate expands, so a token carrying `$VAR` / `${VAR}` / `$(cmd)`
    // / a backtick names a path we have not seen. Refuse to guess, in the same
    // direction as every other unresolvable case — but SAY SO by taking this branch,
    // rather than falling through and computing
    // `project_root.join("$SP/x.sh").starts_with(project_root) == true`: the right
    // answer for a reason the code never had, which the refusal text then repeated.
    // BUG docs/issues/archive/2026-09-10-source-gate-joins-an-unexpanded-var-path-onto-the-project-root.md
    if has_unexpanded_expansion(tok) {
        return true;
    }
    let expanded: PathBuf = match tok.strip_prefix("~/") {
        Some(rest) => match std::env::var_os("HOME") {
            Some(home) => PathBuf::from(home).join(rest),
            // No HOME to expand against — cannot tell, so keep blocking.
            None => return true,
        },
        None => PathBuf::from(tok),
    };
    if expanded.is_relative() {
        let Cwd::At(base) = cwd else {
            return true;
        };
        // A `..` component would need lexical normalisation before `starts_with`
        // could compare it correctly. Refuse to guess and keep blocking.
        if expanded
            .components()
            .any(|c| matches!(c, Component::ParentDir))
        {
            return true;
        }
        return base.join(&expanded).starts_with(project_root);
    }
    expanded.starts_with(project_root)
}

/// Returns true if the path refers to a source code file (by extension).
/// Used to gate `edit_file` multi-line source edits.
pub fn is_source_path(path: &str) -> bool {
    static RE: std::sync::OnceLock<Option<Regex>> = std::sync::OnceLock::new();
    RE.get_or_init(|| Regex::new(SOURCE_EXTENSIONS).ok())
        .as_ref()
        .is_some_and(|re| re.is_match(path))
}
/// Returns true if `s` is a plain identifier or pipe-alternation of identifiers.
/// Used by the MCP `grep` tool (`src/tools/grep.rs`) to decide whether a zero-match
/// query looks like a symbol name worth a `symbols(...)` suggestion. No longer used by
/// `check_source_file_access` — shell `grep` is not blocked on source files, so there is
/// no remedy branch left to feed.
pub fn is_identifier_pattern(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    s.split('|').all(|part| {
        if part.is_empty() {
            return false;
        }
        let mut chars = part.chars();
        match chars.next() {
            Some(c) if c.is_alphabetic() || c == '_' => {}
            _ => return false,
        }
        chars.all(|c| c.is_alphanumeric() || c == '_')
    })
}

// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    // `#[serial_test::serial]` marks the tests that read the process cwd through
    // `WriteEnv::ambient()` (the ambient `classify_write_path` / `validate_write_path`) or through
    // `std::env::current_dir()`: `agent::tests::new_with_relative_path_canonicalizes_home_root`
    // CHANGES the cwd, and `#[serial]` is what keeps the two groups apart. It excludes only the
    // tests that opt in, so a test elsewhere that reaches the ambient classifier through a tool is
    // not covered (`docs/conventions/test-env-isolation.md`); everything that CAN take an injected
    // `WriteEnv` does (`classify_write_path_in`, `env_of`) and needs no attribute.

    fn default_config() -> PathSecurityConfig {
        PathSecurityConfig::default()
    }
    fn default_session_roots() -> Vec<PathBuf> {
        vec![]
    }

    // ── Read validation ──────────────────────────────────────────────────

    #[test]
    fn read_empty_path_rejected() {
        let result = validate_read_path("", None, &default_config());
        assert!(result.is_err());
    }

    #[test]
    fn read_null_byte_rejected() {
        let result = validate_read_path("hello\0world", None, &default_config());
        assert!(result.is_err());
    }

    #[test]
    fn read_relative_without_project_errors() {
        let result = validate_read_path("src/main.rs", None, &default_config());
        assert!(result.is_err());
        assert!(result
            .unwrap_err()
            .to_string()
            .contains("requires an active project"));
    }

    #[test]
    fn read_relative_with_project_resolves() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("hello.txt");
        std::fs::write(&file, "hi").unwrap();

        let result = validate_read_path("hello.txt", Some(dir.path()), &default_config());
        assert!(result.is_ok());
        assert!(result.unwrap().ends_with("hello.txt"));
    }

    #[test]
    fn read_absolute_outside_project_allowed() {
        // An absolute path to a non-sensitive location should work
        let dir = tempdir().unwrap();
        let file = dir.path().join("readable.txt");
        std::fs::write(&file, "data").unwrap();

        let result = validate_read_path(file.to_str().unwrap(), None, &default_config());
        assert!(result.is_ok());
    }

    #[test]
    fn read_ssh_key_denied() {
        if let Some(home) = home_dir() {
            let ssh_path = home.join(".ssh/id_rsa");
            let result = validate_read_path(ssh_path.to_str().unwrap(), None, &default_config());
            assert!(result.is_err());
            assert!(result
                .unwrap_err()
                .to_string()
                .contains("protected location"));
        }
    }

    #[test]
    fn read_aws_credentials_denied() {
        if let Some(home) = home_dir() {
            let aws_path = home.join(".aws/credentials");
            let result = validate_read_path(aws_path.to_str().unwrap(), None, &default_config());
            assert!(result.is_err());
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn read_etc_shadow_denied() {
        let result = validate_read_path("/etc/shadow", None, &default_config());
        assert!(result.is_err());
    }

    #[test]
    fn validate_read_path_accepts_library_paths() {
        let dir = tempdir().unwrap();
        let lib_root = dir.path().join("libs/tokio");
        std::fs::create_dir_all(&lib_root).unwrap();
        let lib_file = lib_root.join("src/runtime.rs");
        std::fs::create_dir_all(lib_file.parent().unwrap()).unwrap();
        std::fs::write(&lib_file, "// runtime").unwrap();

        let config = PathSecurityConfig {
            library_paths: vec![lib_root.clone()],
            ..Default::default()
        };
        let result = validate_read_path(
            lib_file.to_str().unwrap(),
            Some(Path::new("/tmp/other_project")),
            &config,
        );
        // Path is not on the deny-list — it happens to be inside a library root,
        // but library roots receive no special exemption from deny-list checks.
        assert!(result.is_ok());
    }

    // ── Write validation ─────────────────────────────────────────────────

    #[test]
    #[serial_test::serial]
    fn write_empty_path_rejected() {
        let dir = tempdir().unwrap();
        let result =
            validate_write_path("", dir.path(), &default_config(), &default_session_roots());
        assert!(result.is_err());
    }

    #[test]
    #[serial_test::serial]
    fn write_null_byte_rejected() {
        let dir = tempdir().unwrap();
        let result = validate_write_path(
            "file\0evil",
            dir.path(),
            &default_config(),
            &default_session_roots(),
        );
        assert!(result.is_err());
    }

    #[test]
    #[serial_test::serial]
    fn write_within_project_allowed() {
        let dir = tempdir().unwrap();
        // Create the target directory so canonicalize resolves properly
        std::fs::create_dir_all(dir.path().join("src")).unwrap();

        let result = validate_write_path(
            "src/new.rs",
            dir.path(),
            &default_config(),
            &default_session_roots(),
        );
        assert!(result.is_ok());
        assert!(result
            .unwrap()
            .starts_with(dir.path().canonicalize().unwrap()));
    }

    #[test]
    #[serial_test::serial]
    fn write_outside_project_rejected() {
        let project = tempdir().unwrap();
        // Use a hardcoded path outside both the project root and /tmp so the
        // test remains valid now that /tmp is an allowed write root.
        let target = "/var/outside_ce_test/evil.rs";

        let result = validate_write_path(
            target,
            project.path(),
            &default_config(),
            &default_session_roots(),
        );
        assert!(result.is_err());
        assert!(result
            .unwrap_err()
            .to_string()
            .contains("outside the project root"));
    }

    #[test]
    #[serial_test::serial]
    fn write_traversal_outside_project_rejected() {
        let project = tempdir().unwrap();
        std::fs::create_dir_all(project.path().join("src")).unwrap();

        // Traverse to /var (not /tmp) so the result lands outside both the
        // project root and the /tmp allowed root.
        let result = validate_write_path(
            "../../../var/evil.rs",
            project.path(),
            &default_config(),
            &default_session_roots(),
        );
        assert!(result.is_err());
    }

    #[test]
    #[serial_test::serial]
    fn write_traversal_via_nonexistent_dir_rejected() {
        // Regression test for: when an intermediate directory does not exist,
        // best_effort_canonicalize falls back to the raw path (with `..`).
        // `starts_with` is component-wise and matches the project root prefix
        // even though `..` would escape it at the OS level.
        //
        // Example: "nonexistent/../../var/evil.rs" with project root /tmp/X
        // canonicalize_write_target: parent = /tmp/X/nonexistent/..
        //   -> canonicalize fails (nonexistent/ does not exist)
        //   -> returns /tmp/X/nonexistent/.. as-is
        //   -> resolved = /tmp/X/nonexistent/../../var/evil.rs
        // starts_with(/tmp/X) is TRUE (prefix matches before .. escapes)
        // Without the ParentDir check this would be allowed.
        let project = tempdir().unwrap();
        // Do NOT create "nonexistent/" — that's the point of this test.
        //
        // Windows resolves the `..` lexically, before it looks at the disk, so the path lands where
        // the OS puts it. Climb out of every allowed root (the project AND the writable temp dir it
        // sits in) so the write must be refused there too, by location instead of by the `..`.
        let raw = if cfg!(windows) {
            format!(
                "nonexistent/{}var/evil.rs",
                "../".repeat(project.path().components().count() + 2)
            )
        } else {
            "nonexistent/../../var/evil.rs".to_string()
        };
        let result = validate_write_path(
            &raw,
            project.path(),
            &default_config(),
            &default_session_roots(),
        );
        assert!(
            result.is_err(),
            "traversal via non-existent dir must be rejected"
        );
        let msg = result.unwrap_err().to_string();
        if cfg!(windows) {
            assert!(
                msg.contains("write denied"),
                "a write outside every root must be denied, got: {msg}"
            );
        } else {
            assert!(
                msg.contains("'..'"),
                "error should mention '..', got: {msg}"
            );
        }
    }

    #[test]
    #[serial_test::serial]
    fn write_extra_root_allowed() {
        let project = tempdir().unwrap();
        let extra = tempdir().unwrap();
        std::fs::create_dir_all(extra.path().join("sub")).unwrap();

        let config = PathSecurityConfig {
            extra_write_roots: vec![extra.path().to_path_buf()],
            ..Default::default()
        };

        let target = extra.path().join("sub/file.rs");
        let result = validate_write_path(
            target.to_str().unwrap(),
            project.path(),
            &config,
            &default_session_roots(),
        );
        assert!(result.is_ok());
    }

    #[cfg_attr(
        target_os = "windows",
        ignore = "Windows lacks /tmp; absolute Unix-path test inputs need a portable rewrite. See docs/issues/archive/2026-05-24-ci-windows-test-portability-rot.md"
    )]
    #[test]
    #[serial_test::serial]
    fn write_to_tmp_allowed() {
        let project = tempdir().unwrap();
        // The allowlist holds the PLATFORM temp dir (`platform::temp_dir()`, which is `$TMPDIR`
        // when set), not a literal `/tmp`. Hardcoding `/tmp` made this test red on any host whose
        // `TMPDIR` points elsewhere (this repo's harness sets `~/.cache/cc-tmp`), while the
        // production check was behaving as designed. The directory must exist for the test to mean
        // anything: a missing one cannot be canonicalized, so it adds no root and the write below
        // would be refused.
        let tmp = crate::platform::temp_dir();
        assert!(tmp.is_dir(), "fixture: temp dir {tmp:?} does not exist");
        let target = tmp.join("codescout-test-write.txt");
        let result = validate_write_path(
            target.to_str().unwrap(),
            project.path(),
            &default_config(),
            &default_session_roots(),
        );
        assert!(
            result.is_ok(),
            "writes to the temp dir ({tmp:?}) should be allowed: {:?}",
            result.err()
        );
        // The result is the CANONICAL target: where `$TMPDIR` sits behind a symlink (macOS
        // `/var` -> `/private/var`) the literal and resolved paths differ, and the resolved one
        // is what the allowlist admitted.
        assert_eq!(
            result.unwrap(),
            std::fs::canonicalize(&tmp)
                .unwrap()
                .join("codescout-test-write.txt")
        );
    }

    #[test]
    fn write_within_cwd_allowed_even_outside_project_root() {
        // Simulate the case where Claude Code launches the MCP server from
        // a project directory different from --project.  The CWD at server
        // startup should be an additional allowed write root. The cwd is injected:
        // `set_current_dir` is process-global and raced every test that reads it.
        let project = tempdir().unwrap();
        let cwd_project = tempdir().unwrap();
        std::fs::create_dir_all(cwd_project.path().join("src")).unwrap();

        let target = cwd_project.path().join("src/Routing.kt");
        let decision = classify_write_path_in(
            target.to_str().unwrap(),
            project.path(), // active project root is different
            &default_config(),
            &default_session_roots(),
            &env_of(
                &cwd_project.path().join("no-temp"),
                None,
                Some(cwd_project.path()),
            ),
        );

        assert!(
            matches!(&decision, WritePathDecision::Allowed(_)),
            "writes to a path under CWD should be allowed even if outside project root: {decision:?}"
        );
    }

    #[test]
    #[serial_test::serial]
    fn write_to_ssh_denied_even_if_under_project() {
        // If somehow ~/.ssh were under the project root, it should still be denied
        if let Some(home) = home_dir() {
            let ssh_path = home.join(".ssh/authorized_keys");
            let result = validate_write_path(
                ssh_path.to_str().unwrap(),
                &home, // pretend home is the project root
                &default_config(),
                &default_session_roots(),
            );
            assert!(result.is_err());
            assert!(result
                .unwrap_err()
                .to_string()
                .contains("protected location"));
        }
    }

    // ── Symlink resolution ───────────────────────────────────────────────

    /// Unix-only, and compiled out elsewhere rather than merely inert.
    ///
    /// Every assertion here lived inside `#[cfg(unix)]`, so on Windows the body
    /// reduced to "look up `$HOME/.ssh`, then stop" — a test that ran, asserted
    /// nothing, and reported `ok`. That is the failure shape this repo already
    /// paid for once with the `server-stack` lane (see `tests/feature_lanes.rs`):
    /// coverage that looks present because a name is in the test list.
    ///
    /// It also explains the `needless_return` that only ever fired on Windows —
    /// with the `#[cfg(unix)]` blocks erased, the early `return` became the last
    /// statement in the function. Gating the whole test fixes the lint by
    /// removing the thing the lint was correctly complaining about.
    #[cfg(unix)]
    #[test]
    fn symlink_to_denied_path_is_caught_on_read() {
        let Some(home) = home_dir() else {
            return;
        };
        let ssh_dir = home.join(".ssh");
        if !ssh_dir.exists() {
            return; // skip if no .ssh directory
        }

        let dir = tempdir().unwrap();
        let link = dir.path().join("sneaky_link");
        std::os::unix::fs::symlink(&ssh_dir, &link).unwrap();

        // Find an actual file inside ~/.ssh to test against.
        // If none exists, test the directory symlink itself.
        let target = std::fs::read_dir(&ssh_dir).ok().and_then(|mut entries| {
            entries.find_map(|e| {
                let e = e.ok()?;
                e.file_type().ok()?.is_file().then(|| e.file_name())
            })
        });
        let test_path = match &target {
            Some(file) => link.join(file),
            None => link.clone(), // test directory itself
        };
        let result = validate_read_path(
            test_path.to_str().unwrap(),
            Some(dir.path()),
            &default_config(),
        );
        // After canonicalization the symlink resolves to ~/.ssh/...
        assert!(
            result.is_err(),
            "symlink to ~/.ssh should be denied, path: {:?}",
            test_path
        );
    }

    /// A real directory that is neither inside nor above the temp dir the write validator will
    /// use, so a link to it must be refused whatever `TMPDIR` the launcher chose. A fixed
    /// `/var/tmp` stops being "outside" when the launcher sets `TMPDIR=/var/tmp` (bug
    /// 78b8d700fddbd59e).
    #[cfg(unix)]
    fn a_real_dir_outside_the_temp_root() -> std::path::PathBuf {
        let temp = crate::platform::temp_dir();
        let temp = std::fs::canonicalize(&temp).unwrap_or(temp);
        ["/var/tmp", "/usr", "/opt"]
            .iter()
            .filter_map(|c| std::fs::canonicalize(c).ok())
            .find(|c| !temp.starts_with(c) && !c.starts_with(&temp))
            .unwrap_or_else(|| {
                panic!(
                    "none of /var/tmp, /usr or /opt lies outside the temp dir {}",
                    temp.display()
                )
            })
    }

    #[test]
    #[serial_test::serial]
    fn symlink_write_escape_caught() {
        #[cfg(unix)]
        let project = tempdir().unwrap();

        // Create symlink inside the project pointing to a real directory outside both the
        // project root and the temp dir the validator uses (chosen at run time, because
        // the launcher's TMPDIR may itself be /var/tmp), so the path-security check
        // should still block the write.
        #[cfg(unix)]
        let link = project.path().join("sneaky");
        #[cfg(unix)]
        {
            let outside = a_real_dir_outside_the_temp_root();
            std::os::unix::fs::symlink(&outside, &link).unwrap();
            let result = validate_write_path(
                "sneaky/escaped.txt",
                project.path(),
                &default_config(),
                &default_session_roots(),
            );
            // After canonicalization the symlink resolves to `<outside>/escaped.txt`,
            // which is outside both the project root and the temp dir.
            assert!(result.is_err());
        }
    }

    // ── Tool access controls ─────────────────────────────────────────────

    #[test]
    fn file_write_enabled_by_default() {
        let config = PathSecurityConfig::default();
        assert!(config.file_write_enabled);
        assert!(check_tool_access("create_file", true, &config).is_ok());
        assert!(check_tool_access("edit_code", true, &config).is_ok());
    }

    #[test]
    fn file_write_disabled_blocks_all_write_tools() {
        let config = PathSecurityConfig {
            file_write_enabled: false,
            ..PathSecurityConfig::default()
        };
        for tool in &["create_file", "edit_file", "edit_code", "workspace"] {
            assert!(
                check_tool_access(tool, true, &config).is_err(),
                "{} should be blocked",
                tool
            );
        }
    }

    /// The write gate must cover every tool the dispatcher calls a write — not
    /// the few it was given a name for in 2026-03.
    ///
    /// **What makes this fail:** reverting the `is_write` parameter and going back
    /// to matching on `"create_file" | "edit_file" | "edit_code" | "library"`. Each tool below is `Tool::is_write(input) == true` — `doc` and
    /// `librarian` via `LibrarianAdapter::is_write` (reads are the closed set),
    /// `memory` on its mutating actions, `onboarding` unconditionally — so each
    /// already acquires the cross-process write lock, and each wrote through a
    /// read-only activation before this gate learned to ask.
    ///
    /// Deliberately NOT a name list of its own: the name list is the defect. The
    /// population guard lives in `server.rs`
    /// (`every_write_tool_is_refused_under_a_write_block`), which walks the real
    /// registry so a write tool added later cannot slip past by not being named
    /// here. This test is the readable statement of the same claim.
    #[test]
    fn a_write_tool_outside_the_legacy_name_list_is_still_refused() {
        let config = PathSecurityConfig {
            file_write_enabled: false,
            write_block: Some(WriteBlock {
                root: PathBuf::from("/work/browsed-repo"),
                cause: WriteBlockCause::ActivatedReadOnly,
            }),
            ..PathSecurityConfig::default()
        };
        for tool in &["doc", "librarian", "memory"] {
            assert!(
                check_tool_access(tool, true, &config).is_err(),
                "{tool} is is_write=true, so a read-only activation must refuse it; \
                 it reached the tool body instead"
            );
        }
    }

    /// The precedence rule, table-driven over all four inputs.
    ///
    /// The third row is the one that matters. Config-off AND read-only both
    /// hold, and if activation won, the refusal would tell the caller to
    /// re-activate writable — a call that succeeds, changes nothing, and sends
    /// them looking somewhere else. A wrong-but-confident remedy is worse than
    /// the hedged message this replaces.
    #[test]
    fn write_block_cause_precedence_prefers_the_durable_cause() {
        use WriteBlockCause::*;
        let cases = [
            (true, false, None, "writes on, not read-only"),
            (
                true,
                true,
                Some(ActivatedReadOnly),
                "activation is the cause",
            ),
            (
                false,
                true,
                Some(ConfiguredOff),
                "BOTH hold — config must win, its remedy is the only one that works",
            ),
            (false, false, Some(ConfiguredOff), "config alone"),
        ];
        for (allows, ro, want, why) in cases {
            assert_eq!(
                WriteBlockCause::classify(allows, ro),
                want,
                "classify(config_allows_writes={allows}, read_only={ro}): {why}"
            );
        }
    }

    /// The read-only refusal must NAME the project, because the failure it was
    /// built for is the active project having been changed out from under the
    /// caller. A message that says "this project" is uninformative in exactly
    /// the case that matters.
    #[test]
    fn read_only_refusal_names_the_project_and_the_remedy() {
        let config = PathSecurityConfig {
            file_write_enabled: false,
            write_block: Some(WriteBlock {
                root: PathBuf::from("/work/some-other-repo"),
                cause: WriteBlockCause::ActivatedReadOnly,
            }),
            ..PathSecurityConfig::default()
        };
        let err = check_tool_access("edit_file", true, &config)
            .expect_err("writes are off, this must refuse")
            .to_string();
        assert!(
            err.contains("/work/some-other-repo"),
            "must name the project that actually answered: {err}"
        );
        assert!(
            err.contains("workspace(action='activate'"),
            "must carry the remedy that works for this cause: {err}"
        );
        assert!(
            err.contains("sharing this process"),
            "must point at the mechanism, since the caller did not activate it: {err}"
        );
    }

    /// Fix 1 of `docs/issues/archive/2026-09-01-workspace-activation-is-process-wide-and-a-subagent-can-flip-it.md`,
    /// and Phase 5(a) of the per-request-pinning plan: the refusal must offer the
    /// per-call `workspace=` pin BEFORE re-activation.
    ///
    /// **Order is the assertion, deliberately.** Two `contains` checks would pass
    /// with the pin advice appended at the end — and that arrangement is the bug,
    /// not a fix: a caller takes the first remedy that fits, and re-activation is
    /// process-wide, so following it flips the default under whichever peer set
    /// it read-only. `find()` positions are what discriminate; do not relax these
    /// to `contains`.
    #[test]
    fn read_only_refusal_offers_the_per_call_pin_before_reactivation() {
        let config = PathSecurityConfig {
            file_write_enabled: false,
            write_block: Some(WriteBlock {
                root: PathBuf::from("/work/some-other-repo"),
                cause: WriteBlockCause::ActivatedReadOnly,
            }),
            ..PathSecurityConfig::default()
        };
        let err = check_tool_access("edit_file", true, &config)
            .expect_err("writes are off, this must refuse")
            .to_string();

        let pin = err
            .find("workspace=")
            .unwrap_or_else(|| panic!("must name the per-call pin parameter: {err}"));
        let reactivate = err
            .find("workspace(action='activate'")
            .unwrap_or_else(|| panic!("must still carry the re-activation remedy: {err}"));
        assert!(
            pin < reactivate,
            "the non-destructive remedy must come FIRST — a caller takes the first \
             one that fits, and re-activation is process-wide: {err}"
        );
        assert!(
            err.contains("every caller"),
            "must say WHY re-activation is the second choice, not merely that it is: {err}"
        );
    }

    /// The remedy a read-only refusal prescribes is a call, so it must read back as one: `path` is a JSON
    /// string literal that parses to the root for any directory name. The root is read back with a real
    /// JSON parser, not looked for as a substring (a raw root contains itself).
    #[test]
    fn the_reactivation_call_of_a_read_only_refusal_reads_back_to_the_root() {
        for name in [
            "plain",
            "sp ace",
            "q\"uote",
            "it's",
            "back\\slash",
            "tab\there",
            "ünï-cödé",
            "{a,b}",
            "$HOME `x`",
            "bell\u{7}",
            "line\nbreak",
            "cr\rhere",
            "zero\u{200b}width",
        ] {
            let root = format!("/work/{name}");
            let config = PathSecurityConfig {
                file_write_enabled: false,
                write_block: Some(WriteBlock {
                    root: PathBuf::from(&root),
                    cause: WriteBlockCause::ActivatedReadOnly,
                }),
                ..PathSecurityConfig::default()
            };
            let err = check_tool_access("edit_file", true, &config)
                .expect_err("writes are off, this must refuse")
                .to_string();
            let (path, rest) =
                crate::util::text::json_string_after(&err, "workspace(action='activate', path=");
            assert_eq!(path, root, "{err}");
            assert!(
                rest.starts_with(") — but that is process-wide"),
                "{name:?}: {rest:.80}"
            );
            assert!(!err.contains("read_only"), "{name:?}: {err}");
        }
    }

    /// The two other refusals name the same argument, spelled the way a call spells it: the config-off
    /// one in prose, the unattributed one as a call with a placeholder, since no root is known to it.
    #[test]
    fn the_other_refusals_spell_the_activation_argument_as_a_call_does() {
        let configured_off = PathSecurityConfig {
            file_write_enabled: false,
            write_block: Some(WriteBlock {
                root: PathBuf::from("/work/locked"),
                cause: WriteBlockCause::ConfiguredOff,
            }),
            ..PathSecurityConfig::default()
        };
        let err = check_tool_access("create_file", true, &configured_off)
            .expect_err("writes are off, this must refuse")
            .to_string();
        assert!(err.contains("Re-activating will NOT clear this"), "{err}");
        assert!(!err.contains("read_only"), "{err}");

        let unattributed = PathSecurityConfig {
            file_write_enabled: false,
            ..PathSecurityConfig::default()
        };
        let err = check_tool_access("create_file", true, &unattributed)
            .expect_err("writes are off, this must refuse")
            .to_string();
        assert!(
            err.contains("workspace(action='activate', path=<the project's path>)"),
            "{err}"
        );
        assert!(!err.contains("read_only"), "{err}");
    }

    /// The call the refusal prescribes names `path`: it must be an argument the `workspace` tool
    /// really takes, with the type the call gives it (a string literal).
    #[test]
    fn the_arguments_the_reactivation_call_names_are_the_workspace_tools_own() {
        use crate::tools::Tool;
        let schema = crate::tools::config::Workspace.input_schema();
        assert_eq!(schema["properties"]["path"]["type"], "string", "{schema}");
    }

    /// The config-off refusal must NOT offer the read-only remedy, and must say
    /// so explicitly — someone who has seen the other message will otherwise try
    /// it first.
    #[test]
    fn configured_off_refusal_rejects_the_reactivation_remedy() {
        let config = PathSecurityConfig {
            file_write_enabled: false,
            write_block: Some(WriteBlock {
                root: PathBuf::from("/work/locked"),
                cause: WriteBlockCause::ConfiguredOff,
            }),
            ..PathSecurityConfig::default()
        };
        let err = check_tool_access("create_file", true, &config)
            .expect_err("writes are off, this must refuse")
            .to_string();
        assert!(err.contains("/work/locked"), "{err}");
        assert!(
            err.contains("security.file_write_enabled"),
            "must name the setting to change: {err}"
        );
        assert!(
            err.contains("will NOT clear this"),
            "must actively steer away from the wrong remedy: {err}"
        );
        assert!(
            !err.contains("— change the config."),
            "must not send the reader to edit project.toml and retry: the config is cached \
             for the process's life, so that edit is invisible until a restart. See \
             docs/issues/archive/2026-09-14-an-out-of-band-project-toml-edit-never-invalidates-the-cached-config.md: {err}"
        );
        assert!(
            err.contains("/mcp"),
            "must name a remedy that actually re-reads the config: {err}"
        );
    }

    /// A config built by a path with no project root in scope keeps the original
    /// hedged wording. Saying nothing false is the requirement here: the point of
    /// the change is that the refusal stops asserting causes, so a builder that
    /// cannot attribute one must not gain a confident message.
    #[test]
    fn an_unattributed_block_falls_back_to_the_original_wording() {
        let config = PathSecurityConfig {
            file_write_enabled: false,
            ..PathSecurityConfig::default()
        };
        assert!(config.write_block.is_none(), "Default must not invent one");
        let err = check_tool_access("edit_file", true, &config)
            .expect_err("writes are off, this must refuse")
            .to_string();
        assert!(
            err.contains("If this project was activated in read-only mode"),
            "{err}"
        );
    }

    #[test]
    fn workspace_writes_disabled_when_file_write_false() {
        let config = PathSecurityConfig {
            file_write_enabled: false,
            ..PathSecurityConfig::default()
        };
        assert!(
            check_tool_access("workspace", true, &config).is_err(),
            "workspace writes should be blocked when file_write_enabled = false"
        );
        let config = PathSecurityConfig {
            file_write_enabled: true,
            ..PathSecurityConfig::default()
        };
        assert!(
            check_tool_access("workspace", true, &config).is_ok(),
            "workspace writes should be allowed when file_write_enabled = true"
        );
    }

    #[test]
    fn indexing_disabled_blocks_search_tools() {
        let config = PathSecurityConfig {
            indexing_enabled: false,
            ..PathSecurityConfig::default()
        };
        // `is_write=false` on purpose: the indexing gate is about indexing_enabled
        // and must fire for a READ too, independently of the write gate beside it.
        for tool in &["search_by_description", "index"] {
            assert!(
                check_tool_access(tool, false, &config).is_err(),
                "{} should be blocked",
                tool
            );
        }
    }
    /// Neither config-off refusal in this file may send its reader to `edit_file`.
    ///
    /// Writes-off: `edit_file` is unreachable precisely because writes are the thing disabled.
    /// Indexing-off: it used to be offered (writes stay on, and `edit_file` on `project.toml`
    /// reloaded the config), but codescout's write tools now refuse an edit to `[security]`
    /// (`config::protected_files`), so naming `edit_file` would prescribe a refused call.
    /// Both must name a remedy that works: an editor, or the restart.
    ///
    /// The regression this guards is a TIDY-UP in either direction: handing the write refusal
    /// the shared `CONFIG_IS_CACHED_REMEDY`'s old `edit_file` escape, or restoring it there.
    #[test]
    fn neither_config_off_refusal_sends_its_reader_to_edit_file() {
        let indexing_off = PathSecurityConfig {
            indexing_enabled: false,
            ..PathSecurityConfig::default()
        };
        let indexing_err = check_tool_access("search_by_description", false, &indexing_off)
            .expect_err("indexing is off, this must refuse")
            .to_string();

        let writes_off = PathSecurityConfig {
            file_write_enabled: false,
            write_block: Some(WriteBlock {
                root: PathBuf::from("/work/locked"),
                cause: WriteBlockCause::ConfiguredOff,
            }),
            ..PathSecurityConfig::default()
        };
        let write_err = check_tool_access("create_file", true, &writes_off)
            .expect_err("writes are off, this must refuse")
            .to_string();

        assert!(
            !indexing_err.contains("edit_file"),
            "indexing-off is set in [security], which codescout's own editor refuses to change; \
             naming it prescribes a refused call: {indexing_err}"
        );
        assert!(
            indexing_err.contains("editor"),
            "indexing-off is cleared by the user's own edit, and must say so: {indexing_err}"
        );
        assert!(
            !write_err.contains("edit_file"),
            "writes-off must NOT offer the edit_file escape — writes being disabled is exactly \
             what makes it unreachable: {write_err}"
        );

        // Neither may stop at "edit the config": that is the step the cache swallows, and
        // both must name the restart that does re-read it.
        assert!(
            indexing_err.contains("/mcp"),
            "indexing refusal must name a remedy that re-reads the config: {indexing_err}"
        );
        assert!(
            write_err.contains("/mcp"),
            "write refusal must name a remedy that re-reads the config: {write_err}"
        );
    }

    #[test]
    fn read_tools_always_allowed() {
        let config = PathSecurityConfig {
            file_write_enabled: false,
            indexing_enabled: false,
            ..PathSecurityConfig::default()
        };
        // Read tools should always work. `onboarding` sat in this list until
        // 2026-09-14 and never belonged: `Onboarding::is_write` is unconditionally
        // `true`, it writes memories and .codescout/system-prompt.md, and it takes
        // the cross-process write lock like any other write. Its presence in a
        // fixture named for READ tools is a large part of why the gap read as
        // intended; it is now covered by
        // `a_write_tool_outside_the_legacy_name_list_is_still_refused`.
        //
        // `workspace` stays, but only for its pure-read actions (`status`, `list_projects`):
        // this fixture hard-codes `is_write=false`, so it says NOTHING about
        // `workspace(action="activate")`. That call IS `is_write=true` (it persists
        // `.codescout/libraries.json` and takes the lock) — this comment used to claim
        // `workspace` "does NOT override `Tool::is_write`", which stopped being true with
        // the 2026-09-03 lock fix, and with it the fixture stopped guarding the exit it
        // named. `activate` reaches the gate as a write and is let through by
        // `Tool::lifts_write_block`; that path is covered end to end by
        // `server::tests::a_read_only_activation_can_be_lifted_by_an_unpinned_activate_end_to_end`.
        // If `activate` — the documented escape from a read-only project — became unreachable from inside one, every refusal message above would prescribe a
        // call the gate refuses.
        for tool in &["read_file", "tree", "grep", "symbols", "workspace"] {
            assert!(
                check_tool_access(tool, false, &config).is_ok(),
                "{} should always be allowed",
                tool
            );
        }
    }

    #[test]
    fn home_dir_returns_some_on_all_platforms() {
        // home_dir() must return Some on every platform we support.
        // On Linux/macOS it reads $HOME, on Windows $USERPROFILE.
        let home = home_dir();
        assert!(
            home.is_some(),
            "home_dir() returned None — deny-list will be empty (security bug)"
        );
    }

    #[test]
    fn file_write_enabled_disabled_blocks_create_file() {
        let config = PathSecurityConfig {
            file_write_enabled: false,
            ..PathSecurityConfig::default()
        };
        let err = check_tool_access("create_file", true, &config).unwrap_err();
        assert!(
            err.to_string().contains("disabled"),
            "should block create_file when writes disabled: {err}"
        );
    }

    #[test]
    fn file_write_disabled_message_points_to_workspace_status() {
        let config = PathSecurityConfig {
            file_write_enabled: false,
            ..PathSecurityConfig::default()
        };
        let err = check_tool_access("create_file", true, &config).unwrap_err();
        assert!(
            err.to_string().contains("workspace(action='status')"),
            "read-only refusal should point at workspace(action='status') so a caller can \
             discover that another caller may have changed the active project: {err}"
        );
    }

    #[test]
    fn library_paths_default_is_empty() {
        let config = PathSecurityConfig::default();
        assert!(config.library_paths.is_empty());
    }

    #[test]
    fn list_git_worktrees_empty_when_no_git_dir() {
        let dir = tempfile::tempdir().unwrap();
        let result = list_git_worktrees(dir.path());
        assert!(result.is_empty());
    }

    #[test]
    fn list_git_worktrees_finds_linked_worktrees() {
        let dir = tempfile::tempdir().unwrap();
        let wt_root = tempfile::tempdir().unwrap();
        let wt_entry = dir.path().join(".git").join("worktrees").join("feat");
        std::fs::create_dir_all(&wt_entry).unwrap();
        let gitdir_content = format!("{}/.git\n", wt_root.path().display());
        std::fs::write(wt_entry.join("gitdir"), &gitdir_content).unwrap();

        let result = list_git_worktrees(dir.path());
        assert_eq!(result.len(), 1);
        assert_eq!(result[0], wt_root.path());
    }

    #[test]
    fn list_git_worktrees_rejects_relative_path() {
        let dir = tempfile::tempdir().unwrap();
        let wt_entry = dir.path().join(".git").join("worktrees").join("evil");
        std::fs::create_dir_all(&wt_entry).unwrap();
        std::fs::write(wt_entry.join("gitdir"), "...etc/.git\n").unwrap();

        let result = list_git_worktrees(dir.path());
        assert!(result.is_empty(), "relative path should be rejected");
    }

    #[test]
    fn list_git_worktrees_rejects_null_byte() {
        let dir = tempfile::tempdir().unwrap();
        let wt_entry = dir.path().join(".git").join("worktrees").join("evil2");
        std::fs::create_dir_all(&wt_entry).unwrap();
        std::fs::write(wt_entry.join("gitdir"), "/tmp/evil\0injected/.git\n").unwrap();

        let result = list_git_worktrees(dir.path());
        assert!(result.is_empty(), "null byte path should be rejected");
    }

    /// A worktree whose admin entry is `name` and whose root is `<parent>/<root_name>`.
    fn linked_worktree(repo: &Path, name: &str, parent: &Path, root_name: &str) -> PathBuf {
        let root = parent.join(root_name);
        let entry = repo.join(".git").join("worktrees").join(name);
        std::fs::create_dir_all(&entry).unwrap();
        std::fs::write(entry.join("gitdir"), format!("{}/.git\n", root.display())).unwrap();
        root
    }

    /// The mutation-probe pool keeps `mutation-slot-N` worktrees PERMANENTLY, so counting them
    /// made every caller of `list_git_worktrees` report worktrees when no worktree anybody works
    /// in existed. They are tooling, not workspaces.
    #[test]
    fn list_git_worktrees_skips_the_mutation_probe_pool() {
        let repo = tempfile::tempdir().unwrap();
        let parent = tempfile::tempdir().unwrap();
        linked_worktree(
            repo.path(),
            "mutation-slot-0",
            parent.path(),
            "mutation-slot-0",
        );
        linked_worktree(
            repo.path(),
            "mutation-slot-12",
            parent.path(),
            "mutation-slot-12",
        );
        let feat = linked_worktree(repo.path(), "feat", parent.path(), "feat");

        assert_eq!(list_git_worktrees(repo.path()), vec![feat]);
    }
    fn route(project: &str, file: &str, worktrees: &[&str]) -> PathBuf {
        let worktrees: Vec<PathBuf> = worktrees.iter().map(PathBuf::from).collect();
        lsp_root_for_path(Path::new(project), Path::new(file), &worktrees)
    }

    /// The server rooted at the repository excludes every linked worktree below it, so a file inside one
    /// must go to a server rooted at that worktree (docs/issues/2026-11-18-documentsymbol-is-null-for-a-file-in-a-linked-worktree-...).
    #[test]
    fn a_file_in_a_linked_worktree_selects_that_worktree() {
        assert_eq!(
            route(
                "/repo",
                "/repo/.worktrees/feat/src/a.rs",
                &["/repo/.worktrees/feat"]
            ),
            PathBuf::from("/repo/.worktrees/feat")
        );
    }

    #[test]
    fn a_file_outside_every_worktree_selects_the_project_root() {
        assert_eq!(
            route("/repo", "/repo/src/a.rs", &["/repo/.worktrees/feat"]),
            PathBuf::from("/repo")
        );
    }

    /// The list comes from a directory read, so its order is not a contract: the deepest match must
    /// win whichever order the nested worktrees arrive in.
    #[test]
    fn the_deepest_of_nested_worktrees_wins_in_either_order() {
        let outer = "/repo/.worktrees/a";
        let inner = "/repo/.worktrees/a/inner";
        for order in [[outer, inner], [inner, outer]] {
            assert_eq!(
                route("/repo", "/repo/.worktrees/a/inner/x.rs", &order),
                PathBuf::from(inner),
                "order {order:?}"
            );
        }
    }

    /// `.worktrees/a` is not a prefix of `.worktrees/ab` as a PATH, only as a string.
    #[test]
    fn a_worktree_whose_name_only_shares_a_string_prefix_does_not_match() {
        assert_eq!(
            route("/repo", "/repo/.worktrees/ab/x.rs", &["/repo/.worktrees/a"]),
            PathBuf::from("/repo")
        );
    }

    /// The server rooted at the repository never saw a worktree outside it, and a file there is not
    /// under the repository either: it is not this routing's business.
    #[test]
    fn a_worktree_outside_the_project_root_is_ignored() {
        assert_eq!(
            route("/repo", "/other/wt/x.rs", &["/other/wt"]),
            PathBuf::from("/repo")
        );
    }

    #[test]
    fn lsp_root_for_reads_the_worktrees_of_the_repository() {
        let repo = tempfile::tempdir().unwrap();
        let wt = linked_worktree(repo.path(), "feat", &repo.path().join(".worktrees"), "feat");
        assert_eq!(lsp_root_for(repo.path(), &wt.join("src/a.rs")), wt);
        assert_eq!(
            lsp_root_for(repo.path(), &repo.path().join("src/a.rs")),
            repo.path()
        );
    }

    /// Guard against over-routing: a probe-pool slot is not listed by `list_git_worktrees`, so a path
    /// in one keeps the project root (it passes before the routing exists, and must still pass after).
    #[test]
    fn lsp_root_for_does_not_route_into_a_probe_pool_slot() {
        let repo = tempfile::tempdir().unwrap();
        let slot = linked_worktree(
            repo.path(),
            "mutation-slot-0",
            &repo.path().join(".worktrees"),
            "mutation-slot-0",
        );
        assert_eq!(
            lsp_root_for(repo.path(), &slot.join("src/a.rs")),
            repo.path()
        );
    }

    /// The over-exclusion partners: the skip is the exact pool naming and nothing wider, because a
    /// real scratch worktree that merely MENTIONS the pool must still be seen (the notice exists
    /// for exactly such a tree). Each name here is one a looser rule would swallow.
    #[test]
    fn list_git_worktrees_still_lists_worktrees_that_only_resemble_a_pool_slot() {
        let repo = tempfile::tempdir().unwrap();
        let parent = tempfile::tempdir().unwrap();
        let near_misses = [
            "mutation-slot-x",
            "mutation-slot-",
            "my-mutation-slot-0",
            "mutation-slot-0-wip",
            "slot-0",
        ];
        let mut expected: Vec<PathBuf> = near_misses
            .iter()
            .map(|n| linked_worktree(repo.path(), n, parent.path(), n))
            .collect();
        expected.sort();

        let mut got = list_git_worktrees(repo.path());
        got.sort();
        assert_eq!(got, expected);
    }

    /// The name is read from the worktree ROOT, which is what the notice prints and what a user
    /// would `activate`; the admin entry's name under `.git/worktrees/` is git's own choice and
    /// is deduplicated with a numeric suffix (`feat1`), so it must not decide this.
    #[test]
    fn the_probe_pool_skip_reads_the_worktree_root_not_the_admin_entry() {
        let repo = tempfile::tempdir().unwrap();
        let parent = tempfile::tempdir().unwrap();
        // Admin entry named like a slot, root a real tree: must be LISTED.
        let real = linked_worktree(repo.path(), "mutation-slot-0", parent.path(), "feature");
        // Admin entry named like a real tree, root a pool slot: must be SKIPPED.
        linked_worktree(repo.path(), "feat1", parent.path(), "mutation-slot-1");

        assert_eq!(list_git_worktrees(repo.path()), vec![real]);
    }

    // ── Dangerous command detection ──────────────────────────────────────

    /// The shell is outside the read deny list on purpose: an operator decision of 2026-10-29,
    /// recorded in
    /// `docs/issues/archive/2026-10-27-run-command-reads-files-on-the-read-deny-list-because-only-the-file-tools-check-it.md`.
    /// `run_command` takes a command string, and variable expansion, `bash -c`, `eval` and command
    /// substitution defeat any parser of it. The manual says so under "Read Policy"
    /// (`docs/manual/src/concepts/security.md`). If a shell gate starts consulting the deny list,
    /// this test fails: change that manual section in the same commit.
    #[test]
    fn the_shell_gates_do_not_consult_the_read_deny_list() {
        let home = tempdir().unwrap();
        let project = tempdir().unwrap();
        let config = PathSecurityConfig::default();
        let homes = [home.path().to_path_buf()];
        let mut checked = 0;
        for entry in crate::platform::denied_read_prefixes() {
            let Some(rest) = entry.strip_prefix("~/") else {
                continue;
            };
            let target = home.path().join(rest).join("canary");
            let target = target.to_string_lossy().into_owned();
            // Control: the file-tool check refuses this path because it is protected. Without
            // this, a path that merely does not exist would make the test pass for nothing.
            let refusal = validate_read_path_in(&target, Some(project.path()), &config, &homes)
                .expect_err(&format!("{entry}: the file-tool check must refuse it"))
                .to_string();
            assert!(
                refusal.contains("protected"),
                "{entry}: the refusal is not the deny list's: {refusal}"
            );
            let command = format!("cat {target}");
            assert!(
                is_dangerous_command(&command, &config).is_none(),
                "{entry}: is_dangerous_command now consults the deny list"
            );
            assert!(
                check_source_file_access(&command, project.path()).is_none(),
                "{entry}: check_source_file_access now consults the deny list"
            );
            checked += 1;
        }
        assert!(
            checked > 10,
            "the deny list shrank or changed shape: {checked} entries checked"
        );
    }

    #[test]
    fn dangerous_command_detected() {
        let config = PathSecurityConfig::default();
        assert!(is_dangerous_command("rm -rf /tmp/foo", &config).is_some());
        assert!(is_dangerous_command("git push --force origin main", &config).is_some());
        assert!(is_dangerous_command("git reset --hard", &config).is_some());
        assert!(is_dangerous_command("git branch -D feature", &config).is_some());
        assert!(is_dangerous_command("git clean -fd", &config).is_some());
        assert!(is_dangerous_command("chmod 777 script.sh", &config).is_some());
        assert!(is_dangerous_command("kill -9 1234", &config).is_some());
    }

    #[test]
    fn safe_command_not_flagged() {
        let config = PathSecurityConfig::default();
        assert!(is_dangerous_command("cargo test", &config).is_none());
        assert!(is_dangerous_command("git status", &config).is_none());
        assert!(is_dangerous_command("git push origin main", &config).is_none());
        assert!(is_dangerous_command("rm temp.txt", &config).is_none());
        assert!(is_dangerous_command("npm run build", &config).is_none());
    }

    #[test]
    fn guard_mode_env_value_is_permissive_when_unset_and_fails_toward_strict() {
        for permissive in [
            None,
            Some(""),
            Some("  "),
            Some("permissive"),
            Some("PERMISSIVE"),
        ] {
            assert_eq!(
                GuardMode::from_env_value(permissive),
                GuardMode::Permissive,
                "{permissive:?}"
            );
        }
        // A typo or an unknown word asks for SOMETHING; it must not silently mean "off".
        for strict in [
            Some("strict"),
            Some(" Strict "),
            Some("STRICT"),
            Some("strcit"),
            Some("0"),
            Some("off"),
        ] {
            assert_eq!(
                GuardMode::from_env_value(strict),
                GuardMode::Strict,
                "{strict:?}"
            );
        }
    }

    /// The permissive default belongs to the edge (`ServerEnv::from_env`), not to the type: a
    /// config built without the edge — every test, `Default::default()` — keeps the gates.
    #[test]
    fn a_config_built_without_the_edge_is_strict() {
        assert_eq!(GuardMode::default(), GuardMode::Strict);
        assert_eq!(PathSecurityConfig::default().guard_mode, GuardMode::Strict);
    }

    #[test]
    fn permissive_skips_every_builtin_dangerous_pattern_and_strict_keeps_them() {
        let strict = PathSecurityConfig::default();
        let permissive = PathSecurityConfig {
            guard_mode: GuardMode::Permissive,
            ..Default::default()
        };
        for command in [
            "rm -rf /tmp/foo",
            "git push --force origin main",
            "git reset --hard",
            "git branch -D feature",
            "git checkout -- .",
            "git clean -fd",
            "psql -c 'DROP TABLE t'",
            "chmod 777 script.sh",
            "kill -9 1234",
            "mkfs.ext4 /dev/sdz",
            "dd if=/dev/zero of=/tmp/x",
        ] {
            assert!(
                is_dangerous_command(command, &strict).is_some(),
                "strict must flag: {command}"
            );
            assert!(
                is_dangerous_command(command, &permissive).is_none(),
                "permissive must not flag: {command}"
            );
        }
    }

    /// A pattern the project listed in `security.shell_dangerous_patterns` is its own explicit
    /// choice, so the switch that drops the BUILT-IN list must not drop it.
    #[test]
    fn permissive_still_enforces_a_pattern_the_project_listed() {
        let config = PathSecurityConfig {
            guard_mode: GuardMode::Permissive,
            shell_dangerous_patterns: vec![r"terraform\s+destroy".into()],
            ..Default::default()
        };
        assert!(is_dangerous_command("terraform destroy", &config).is_some());
        assert!(is_dangerous_command("rm -rf /tmp/foo", &config).is_none());
    }

    /// The discriminating cases for matching raw-OR-normalized. Every command here
    /// leaves the RAW string unmatchable by `rm\s+-[a-zA-Z]*f` while the shell still
    /// executes `rm -rf`, because quote and escape characters sit between the letters
    /// the regex needs adjacent.
    ///
    /// A revert to raw-only matching fails these. A switch to normalized-only passes
    /// these but fails `raw_only_matches_are_still_caught` below — which is the point
    /// of asserting both directions: the union is the invariant, not either arm.
    #[test]
    fn dangerous_command_catches_quote_and_escape_evasion() {
        let config = PathSecurityConfig::default();

        for evasion in [
            r"r''m -rf /tmp/x",   // empty single-quote pair splits the word
            r#"r""m -rf /tmp/x"#, // same trick with double quotes
            r"rm -r\f /tmp/x",    // backslash escape inside the flag
            r"'rm' -rf /tmp/x",   // whole command word quoted
            r"git push --force'' origin main",
        ] {
            assert!(
                is_dangerous_command(evasion, &config).is_some(),
                "the shell runs this destructively, so the gate must catch it: {evasion}"
            );
        }
    }

    /// Guards the raw arm of the union. `\s+` in the patterns already tolerates odd
    /// spacing, and normalization collapses it — so if someone later replaces the raw
    /// pass with the normalized one, these must keep passing on their own.
    #[test]
    fn raw_only_matches_are_still_caught() {
        let config = PathSecurityConfig::default();
        for raw in [
            "rm -rf /tmp/x",
            "rm    -rf    /tmp/x",
            "git push --force origin main",
        ] {
            assert!(
                is_dangerous_command(raw, &config).is_some(),
                "must be caught without relying on normalization: {raw}"
            );
        }
    }

    /// A gate that returned `Some` unconditionally would pass every evasion case
    /// above, so the negative control belongs next to them rather than only in
    /// `safe_command_not_flagged`. The quoted case matters specifically: normalization
    /// rewrites the command before matching, so a benign command that merely *contains*
    /// spaces inside quotes must survive it.
    #[test]
    fn normalization_does_not_flag_benign_commands() {
        let config = PathSecurityConfig::default();
        for benign in [
            "echo hello",
            r#"echo "hello world""#,
            "cargo test --all",
            r#"git commit -m "reset the hard way""#,
        ] {
            assert!(
                is_dangerous_command(benign, &config).is_none(),
                "must stay allowed after normalization: {benign}"
            );
        }
    }

    /// The false-positive class, asserted so it is a recorded property rather than a
    /// surprise — and so that a future attempt to remove it has a test to change.
    ///
    /// `is_dangerous_command` has never checked command *position*: it looks for the
    /// pattern anywhere in the string. So a command that merely quotes dangerous text
    /// as data is flagged. The first case predates normalization entirely (the raw
    /// string literally contains `rm -rf`); the second is added BY normalization,
    /// which rejoins `'rm' '-rf'` into `rm -rf`.
    ///
    /// A flag is not a refusal — the caller re-invokes with the returned `@ack_*`
    /// handle — which is why this is an acceptable price for catching quote evasion.
    #[test]
    fn quoted_dangerous_text_is_flagged_and_the_raw_pass_did_it_first() {
        let config = PathSecurityConfig::default();

        // Pre-existing: raw string contains `rm -rf`, quotes or not.
        assert!(
            is_dangerous_command("grep 'rm -rf' notes.txt", &config).is_some(),
            "pre-existing behaviour, unrelated to normalization"
        );

        // Added by normalization: the raw string has `rm' '-rf` (no whitespace
        // directly after `rm`), so only the rejoined form matches.
        assert!(
            is_dangerous_command("grep 'rm' '-rf' notes.txt", &config).is_some(),
            "normalization rejoins the tokens; this is the documented cost"
        );
    }

    /// A match found ONLY inside a heredoc body is still flagged, but says so.
    ///
    /// The sibling gates (`detect_il3_violation`, `check_source_file_access`) strip heredoc
    /// bodies before looking, and it is safe there because they analyse *syntax* — a pipe in
    /// a body is not a pipeline stage, a `.rs` in a body is not a filename argument. This
    /// gate cannot copy that: a heredoc body is inert data only when the command consuming
    /// it is not an interpreter, and `bash <<'EOF' … rm -rf / … EOF` executes its body. So
    /// stripping here would hide a real deletion, which is why the carve-out is absent by
    /// design and pinned by the test above.
    ///
    /// The complaint in
    /// `docs/issues/archive/2026-08-31-dangerous-command-gate-scans-heredoc-body.md` is therefore
    /// answered by making the flag DISCRIMINATING rather than by removing it: the reason
    /// names where the match was, so acknowledging is a judgement instead of a reflex.
    #[test]
    fn a_heredoc_only_match_is_flagged_and_the_reason_says_where_it_matched() {
        let config = PathSecurityConfig::default();
        let command = "cat > notes.txt <<'EOF'\nwe removed it with rm -rf\nEOF\nwc -l notes.txt";

        let reason = is_dangerous_command(command, &config)
            .expect("still flagged — the gate must not go quiet on a body it cannot classify");
        assert!(
            reason.contains("heredoc body"),
            "the reason must locate the match, or the reader learns to acknowledge without \
             reading — the one habit this gate depends on not forming: {reason}"
        );
        assert!(
            reason.contains("cat > notes.txt <<'EOF'"),
            "and it must quote the opener verbatim, which is what lets the reader decide \
             whether the body is data or is about to be executed: {reason}"
        );
    }

    /// Non-vacuity: a real dangerous command must NOT get the heredoc note.
    ///
    /// Without this, the test above is equally satisfied by appending the note to every
    /// reason unconditionally — which would restore exactly the reflex-acknowledgement the
    /// note exists to prevent, while passing.
    #[test]
    fn a_match_in_executable_position_carries_no_heredoc_note() {
        let config = PathSecurityConfig::default();

        let reason = is_dangerous_command("rm -rf /tmp/foo", &config).expect("flagged");
        assert!(
            !reason.contains("heredoc"),
            "nothing about this command is a heredoc; saying so would make the note noise \
             and destroy its signal: {reason}"
        );

        // The same command with an UNRELATED heredoc present: the match is still in
        // executable position, so the note must stay off. This is the case a naive
        // "does the command contain <<" check would get wrong.
        let mixed = "cat > m.txt <<'EOF'\njust a message\nEOF\nrm -rf /tmp/foo";
        let reason = is_dangerous_command(mixed, &config).expect("flagged");
        assert!(
            !reason.contains("heredoc body"),
            "the rm is outside the body — the presence of a heredoc elsewhere must not \
             excuse it: {reason}"
        );
    }

    /// The security property the filed fix would have broken.
    ///
    /// `bash <<'EOF'` EXECUTES its body. Had this gate adopted the sibling gates'
    /// `strip_heredoc_bodies` carve-out, this command would pass unflagged — a real
    /// `rm -rf /` hidden by a fix written for a false positive. It is flagged, and the note
    /// is honest about the ambiguity rather than reassuring.
    #[test]
    fn an_interpreter_heredoc_is_still_flagged_because_its_body_executes() {
        let config = PathSecurityConfig::default();
        let command = "bash <<'EOF'\nrm -rf /tmp/whatever\nEOF";

        let reason = is_dangerous_command(command, &config).expect(
            "a body fed to an interpreter executes — stripping bodies before this gate \
             would hide a real deletion",
        );
        assert!(
            reason.contains("interpreter"),
            "the note must name the case in which a body is NOT data, or it reads as an \
             all-clear on exactly the command that is dangerous: {reason}"
        );
        assert!(
            reason.contains("bash <<'EOF'"),
            "quoting the opener is what makes the interpreter case visible: {reason}"
        );
    }

    /// An unclosed quote cannot be tokenized, so only the raw pass runs. Asserted so
    /// the fallback is a recorded decision rather than incidental behaviour: the shell
    /// would fail to parse such a command anyway, and silently *skipping* the gate on
    /// a tokenizer error would be the dangerous reading of the same situation.
    #[test]
    fn unclosed_quote_still_gets_the_raw_pass() {
        let config = PathSecurityConfig::default();
        assert!(
            is_dangerous_command(r#"rm -rf /tmp/x "unterminated"#, &config).is_some(),
            "raw pass must still fire when normalization is unavailable"
        );
    }

    // ---- The six `split_whitespace` -> `shell_tokens` conversions ----
    //
    // Every assertion marked "was: ..." fails on the pre-conversion code. That is
    // the bar here. Unlike the `is_dangerous_command` union — which could only add
    // catches, so a passing old test proved it safe — these REPLACE the token
    // source, so a test that passes before and after says nothing about the change.

    #[test]
    fn a_quoted_recursive_flag_is_seen() {
        // `grep '-r' p .` runs a recursive grep. The old token was `'-r'` with the
        // quotes attached and matched nothing, so quoting hid an unbounded LHS
        // from IL3.
        assert!(has_recursive_flag("grep '-r' pattern ."), "was: false");
        assert!(has_recursive_flag(r"grep -\r pattern ."), "was: false");

        // Unchanged — bare flags, and the lookalikes the doc comment promises.
        assert!(has_recursive_flag("grep -r pattern ."));
        assert!(has_recursive_flag("cp --recursive a b"));
        assert!(!has_recursive_flag("ls -rich"));
        assert!(!has_recursive_flag("cat some-r-file"));
    }

    #[test]
    fn a_quoted_count_flag_makes_grep_an_aggregator_again() {
        // The one conversion that RELAXES a check, and the relaxation is the
        // correct direction: a counting grep collapses output to a summary, so
        // IL3 is meant to allow the pipe. Quoting used to make it read as a
        // trimmer and blocked a legitimate command.
        let grep_is_counting = |stage: &str| grep_is_counting(&stage_command(stage));
        assert!(grep_is_counting("grep '-c' pattern file"), "was: false");
        assert!(
            grep_is_counting(r#"grep "--count" pattern file"#),
            "was: false"
        );

        // Unchanged.
        assert!(grep_is_counting("grep -c pattern file"));
        assert!(grep_is_counting("grep -ic pattern file"));
        assert!(!grep_is_counting("grep -i pattern file"));
    }

    #[test]
    fn a_quoted_head_still_names_the_command() {
        // `is_unbounded_lhs` and `stage_trims` both key off the head token, so
        // both inherit the same evasion and the same fix.
        assert!(is_unbounded_lhs("'cargo' test"), "was: false");
        assert!(is_unbounded_lhs(r"\git log"), "was: false");
        assert!(stage_trims("'head' -50"), "was: false");
        assert!(stage_trims(r#""tail" -n 20"#), "was: false");

        // Unchanged.
        assert!(is_unbounded_lhs("cargo test"));
        assert!(!is_unbounded_lhs("ls -la"));
        assert!(stage_trims("head -50"));
        assert!(!stage_trims("wc -l"));
    }

    /// The head of a stage is the command it runs, as `producer_index` finds it for the producer.
    // mutation: take the first token as the head, or read `grep`'s flags from the whole stage.
    #[test]
    fn a_stage_is_judged_by_the_command_behind_its_prefix() {
        for stage in [
            "env head -1",
            "LC_ALL=C grep x",
            "env LC_ALL=C sort -u",
            "timeout 5 tail -3",
            // `-c` belongs to `ionice`, so this `grep` filters.
            "ionice -c 2 grep x",
        ] {
            assert!(stage_trims(stage), "must trim: {stage}");
            assert!(!stage_collapses(stage), "must not collapse: {stage}");
        }
        for stage in [
            "LC_ALL=C wc -l",
            "env grep -c x",
            "nice sha256sum",
            "env git patch-id",
        ] {
            assert!(!stage_trims(stage), "must not trim: {stage}");
            assert!(stage_collapses(stage), "must collapse: {stage}");
        }
        for stage in ["env", "FOO=1", "env cat", "LC_ALL=C cut -f1"] {
            assert!(!stage_trims(stage), "must not trim: {stage}");
            assert!(!stage_collapses(stage), "must not collapse: {stage}");
        }
    }

    #[test]
    fn maxdepth_is_matched_as_a_token_not_a_substring() {
        // The substring form needed a literal `" -maxdepth "`; a tab or a quote
        // hid it and the `find` read as unbounded.
        assert!(
            !is_unbounded_lhs("find . '-maxdepth' 2 -name '*.rs'"),
            "was: true"
        );
        assert!(!is_unbounded_lhs("find .\t-maxdepth\t2"), "was: true");

        // Unchanged.
        assert!(!is_unbounded_lhs("find . -maxdepth 2"));
        assert!(!is_unbounded_lhs("find . -maxdepth=2"));
        assert!(is_unbounded_lhs("find . -name '*.rs'"));

        // KNOWN AND ACCEPTED, not missed: a file named `-maxdepth` now reads as
        // the flag. Pinned so the next reader sees a decision rather than a gap.
        // IL3 governs output size, not safety; the cost is one unbuffered pipe.
        assert!(!is_unbounded_lhs("find . -name -maxdepth"));
    }

    #[test]
    fn quoting_the_command_name_no_longer_bypasses_the_source_file_block() {
        // The security-relevant conversion. Each of these reads the file when the
        // shell runs it, and each used to produce a first token the blocked-command
        // regex did not match, so the block was skipped entirely.
        assert!(
            check_source_file_access_at_root("'cat' src/main.rs").is_some(),
            "was: None"
        );
        assert!(
            check_source_file_access_at_root(r"\cat src/main.rs").is_some(),
            "was: None"
        );
        assert!(
            check_source_file_access_at_root(r#"c"at" src/main.rs"#).is_some(),
            "was: None"
        );
    }

    #[test]
    fn an_unclosed_quote_falls_back_instead_of_skipping_the_check() {
        // The load-bearing control. If `shell_tokens` propagated the tokenize
        // error — returning an empty list, or the helpers bailing to their
        // permissive branch — an unclosed quote would be a universal bypass of
        // every check converted above. It must behave as the old model did.
        assert!(check_source_file_access_at_root("cat 'src/main.rs").is_some());
        assert!(has_recursive_flag("grep -r 'pattern ."));
        assert!(stage_trims("head -50 'x"));
        assert!(is_unbounded_lhs("cargo test 'x"));
    }

    #[test]
    fn shell_tokens_never_returns_nothing_for_a_command_with_words() {
        // The property the fallback exists to guarantee: whatever the quoting, a
        // command with words yields at least one token. No caller can be handed an
        // empty list and conclude there is no command here.
        for cmd in [
            "cat src/main.rs",
            "cat 'src/main.rs",
            r#"cat "src/main.rs"#,
            "'cat' src/main.rs",
            r"\cat src/main.rs",
        ] {
            assert!(
                !shell_tokens(cmd).is_empty(),
                "empty token list for {cmd:?}"
            );
        }
        // Whitespace-only is genuinely no command, and stays that way.
        assert!(shell_tokens("   ").is_empty());
    }

    #[test]
    fn custom_dangerous_patterns() {
        let config = PathSecurityConfig {
            shell_dangerous_patterns: vec!["kubectl delete".to_string()],
            ..PathSecurityConfig::default()
        };
        assert!(is_dangerous_command("kubectl delete pod nginx", &config).is_some());
    }

    // ── Source file access detection ─────────────────────────────────────

    #[test]
    fn source_file_access_blocks_cat_on_rs() {
        assert!(check_source_file_access_at_root("cat src/main.rs").is_some());
    }

    #[test]
    fn source_file_access_blocks_head_on_ts() {
        assert!(check_source_file_access_at_root("head -20 src/tools/mod.ts").is_some());
    }

    #[test]
    fn source_file_access_blocks_tail_on_go() {
        assert!(check_source_file_access_at_root("tail -n 50 server.go").is_some());
    }

    /// Every pre-existing source-access case predates the `project_root`
    /// parameter and uses a RELATIVE path, which is inside the project by
    /// construction — so routing them through one root keeps their verdicts
    /// unchanged while making the new dimension explicit where it matters.
    fn check_source_file_access_at_root(command: &str) -> Option<String> {
        check_source_file_access(command, Path::new("/home/u/work/myproj"))
    }

    #[test]
    fn source_file_access_allows_a_source_read_outside_the_project() {
        // The gate's remedy is "use symbols / read_file" — and both resolve
        // against the ACTIVE project, so neither can serve a dependency's
        // source, a sibling repo, or a config file elsewhere on disk. Refusing
        // these named an alternative that does not exist, which is worse than a
        // strict gate: a strict gate leaves a correct path open.
        //
        // 25 of 111 measured `il3_shell_on_source` refusals. GF-3 in
        // docs/trackers/archive/2026-08-16-iron-law-gate-firing-audit.md.
        let root = Path::new("/home/u/work/myproj");
        assert!(
            check_source_file_access(
                "grep -n 'fn main' /home/u/.cargo/registry/src/foo-1.0/lib.rs",
                root
            )
            .is_none(),
            "a dependency's source is not reachable via symbols"
        );
        assert!(
            check_source_file_access("cat /home/u/work/otherrepo/src/main.rs", root).is_none(),
            "a sibling repo is not the active project"
        );
    }

    #[test]
    fn grep_on_in_project_source_is_no_longer_blocked() {
        // `grep` was removed from `SOURCE_ACCESS_COMMANDS`: it has its own MCP tool
        // (codescout's `grep`), unlike `cat`/`sed`/`awk`, so blocking the shell
        // command bought routing, not capability. See
        // docs/issues/archive/2026-09-14-il3-grep-remedy-assumes-symbol-lookup-for-identifier-shaped-patterns.md
        assert!(check_source_file_access_at_root("grep WriteMemory src/tools/memory.rs").is_none());
        assert!(check_source_file_access_at_root(
            "grep -rn 'CODESCOUT_EMBEDDER_MODEL_NAME|EMBED_API_KEY' . --include=*.rs"
        )
        .is_none());
    }

    /// THE DEFECT (`bcf2c5b5507ca143`): `cat $SP/x.sh` is refused as in-project
    /// source access even when `$SP` points outside the project.
    ///
    /// `shell_tokens` does not expand, so `path_is_within_project` joins the literal
    /// token `$SP/x.sh` onto the project root, finds no `..` component, and computes
    /// `starts_with(project_root) == true` — a confident verdict about a path it never
    /// resolved. The answer coincides with the conservative one, so the wrong reason is
    /// invisible in the outcome.
    ///
    /// **Blocking is defensible; the REMEDY is not.** The gate cannot know where the
    /// token points, so refusing is the right verdict. But the hint routes to
    /// `read_file`/`symbols`, which resolve against the ACTIVE PROJECT and cannot serve
    /// a path outside it — which is exactly the failure
    /// `segment_reads_project_source` was added to stop on 2026-08-16 (25 of 111
    /// measured refusals named an out-of-project path), reappearing through a token the
    /// resolver cannot read.
    #[test]
    fn an_unexpanded_expansion_says_the_path_was_never_resolved() {
        let hint = check_source_file_access_at_root("cat $SP/probe.sh")
            .expect("an unexpanded token with a source extension still blocks");
        assert!(
            hint.contains("unexpanded shell expansion"),
            "the refusal must say the path was never RESOLVED, because the remedy it \
             offers is unfollowable when the path is outside the project: {hint}"
        );
        assert!(
            hint.contains("literally"),
            "and it must name the action that actually works — writing the path out, \
             which IS checked and allowed by \
             `source_file_access_allows_a_source_read_outside_the_project`: {hint}"
        );
    }

    /// THE CONTROL, and it is the whole reason the test above discriminates. A note
    /// emitted unconditionally would satisfy that assertion while saying nothing, so
    /// pin that an ordinary RESOLVED read does not carry the caveat.
    #[test]
    fn a_resolved_in_project_read_carries_no_unresolved_caveat() {
        let hint = check_source_file_access_at_root("cat src/main.rs")
            .expect("an in-project source read still blocks");
        assert!(
            !hint.contains("unexpanded shell expansion"),
            "this path WAS resolved — claiming otherwise makes the caveat noise and \
             stops it marking the case it exists for: {hint}"
        );
    }

    /// The verdict itself must not move. This fix makes the gate honest about WHY it
    /// blocked, not more permissive: resolving `$SP` would make the verdict depend on
    /// the environment, which the sibling `cd`-target fix rejected on hermeticity
    /// grounds (this module reads `HOME` directly and has no `EnvGuard`).
    #[test]
    fn an_unexpanded_expansion_still_blocks() {
        assert!(
            check_source_file_access_at_root("cat $SP/probe.sh").is_some(),
            "behaviour is unchanged — conservative in the blocking direction"
        );
        assert!(
            check_source_file_access_at_root("cat ${SP}/probe.sh").is_some(),
            "the braced form is the same unresolvable token"
        );
        assert!(
            check_source_file_access_at_root("cat `pwd`/probe.sh").is_some(),
            "so is a backtick substitution"
        );
    }
    /// FR-15: `cat > $S/opt.sh <<EOF` reads nothing, but its written path starts with an
    /// expansion the gate cannot resolve, so it is refused. The refusal stands; the advice
    /// must not tell the caller to `read_file` a file they are creating.
    #[test]
    fn a_clause_that_only_writes_an_unresolved_path_gets_write_advice() {
        for cmd in [
            "cat > $S/opt.sh <<EOF\nx=1\nEOF",
            "cat >> $S/opt.sh <<EOF\nx=1\nEOF",
            "cat >$S/opt.sh <<EOF\nx=1\nEOF",
            "cat 2>/dev/null > ${S}/opt.sh <<EOF\nx=1\nEOF",
        ] {
            let hint = check_source_file_access_at_root(cmd)
                .unwrap_or_else(|| panic!("the verdict must not move for {cmd:?}"));
            assert!(hint.contains("only WRITES"), "{cmd:?}: {hint}");
            assert!(hint.contains("create_file"), "{cmd:?}: {hint}");
            assert!(
                !hint.contains("use read_file(path"),
                "{cmd:?}: advice to read a file the clause is writing: {hint}"
            );
        }
    }

    /// The control that makes the test above discriminate: a clause that READS an
    /// unresolved path, alone or beside a redirect, keeps the read advice.
    #[test]
    fn a_clause_that_reads_an_unresolved_path_keeps_the_read_advice() {
        for cmd in [
            "cat $S/opt.sh",
            "cat $S/a.sh > $S/b.sh",
            "cat src/main.rs > $S/copy.sh",
            "cat > $S/opt.sh $T/other.sh",
        ] {
            let hint = check_source_file_access_at_root(cmd)
                .unwrap_or_else(|| panic!("{cmd:?} must still block"));
            assert!(!hint.contains("only WRITES"), "{cmd:?}: {hint}");
            assert!(hint.contains("read_file"), "{cmd:?}: {hint}");
        }
    }

    /// What the write advice promises must be true: the same path written out literally, outside
    /// the project, is allowed.
    #[test]
    fn a_literal_write_outside_the_project_is_allowed() {
        let root = Path::new("/home/u/work/myproj");
        assert!(check_source_file_access("cat > /tmp/s/opt.sh <<EOF\nx=1\nEOF", root).is_none());
    }
    /// FR-14: a `pgrep -f` wait loop finds the shell that carries its own pattern, so it
    /// never ends (`while`) or never waits (`until`). Each shape is a distinct way to write it.
    #[test]
    fn a_wait_loop_on_a_literal_pgrep_f_pattern_is_flagged() {
        for cmd in [
            "while pgrep -f \"cargo test --lib\"; do sleep 10; done",
            "until ! pgrep -af eval_run >/dev/null 2>&1; do sleep 5; done",
            "while [ -n \"$(pgrep -f foo)\" ]; do sleep 1; done",
            "while [[ -n $(pgrep -f foo) ]]; do sleep 1; done",
            "while [ -n \"`pgrep -f foo`\" ]; do sleep 1; done",
            "sleep 1; while pgrep -fl foo; do sleep 1; done",
            "while pgrep --full foo; do sleep 1; done",
            "while pgrep -fa foo; do sleep 1; done",
            "false && while pgrep -f foo; do sleep 1; done",
            // `pgrep` in the body of a `while` or `until` loop.
            "while true; do pgrep -f foo || break; sleep 1; done",
            "until false; do pgrep -af foo && break; sleep 1; done",
            // Nested inside `if`, subshell, brace group, pipeline, or `case` within `while`.
            "while sleep 1; do if pgrep -f foo; then break; fi; done",
            "while true; do (pgrep -f foo) || break; sleep 1; done",
            "while true; do { pgrep -f foo; } || break; sleep 1; done",
            "while pgrep -f foo | grep -q bar; do sleep 1; done",
            "while true; do case x in x) pgrep -f foo;; esac; sleep 1; done",
            // Nested `for`, `select`, or inner `while` closed before `pgrep`: outer `while` is
            // still open, so the inner `done` must not clear wait-loop state.
            "while true; do for x in a b; do echo $x; done; pgrep -f foo; done",
            "while true; do select x in a b; do break; done; pgrep -f foo; done",
            "while true; do while read f; do echo \"$f\"; done < file; pgrep -f foo; done",
            "for x in a b; do while pgrep -f foo; do sleep 1; done; done",
            // Quoted, commented, or heredoc `done` inside the body does not close the loop.
            "while true; do echo 'done'; pgrep -f foo; done",
            "while true; do echo \"done\"; pgrep -f foo; done",
            "while true; do # done\npgrep -f foo; done",
            "while true; do cat <<'EOF'\ndone\nEOF\npgrep -f foo; done",
            "while true; do done_flag=1; pgrep -f foo; done",
            // `while` inside command substitution still inherits the outer shell's cmdline.
            "echo \"$(while pgrep -f foo; do sleep 1; done)\"",
            // Wrapper commands, full paths, quoted/escaped head & flags, value-taking flags, `--`,
            // inline redirects before arguments, and redirects with `$`.
            "while /usr/bin/pgrep -f foo; do sleep 1; done",
            "while env pgrep -f foo; do sleep 1; done",
            r#"while \pgrep "-f" foo; do sleep 1; done"#,
            "while pgrep -u \"$USER\" -f foo; do sleep 1; done",
            "while pgrep --uid \"$USER\" -f foo; do sleep 1; done",
            "while pgrep -f -- -weird; do sleep 1; done",
            "while pgrep -f \"a;b\"; do sleep 1; done",
            "while pgrep -f foo >/tmp/$OUT; do sleep 1; done",
            "while pgrep >/dev/null -f foo; do sleep 1; done",
            "while pgrep -f >/dev/null foo; do sleep 1; done",
            "while pgrep 2>&- -f foo; do sleep 1; done",
            "while >/dev/null pgrep -f foo; do sleep 1; done",
            // I-3: inline redirect when `redirected_statement` wraps `negated_command` or `list`.
            "until ! pgrep >/dev/null -f foo; do sleep 1; done",
            "while sleep 1 && pgrep >/dev/null -f foo; do sleep 1; done",
        ] {
            assert!(
                self_matching_pgrep_loop(cmd).is_some(),
                "must be flagged: {cmd:?}"
            );
        }

        // Pin returned clause formatting (excludes trailing redirects) and 60-char truncation.
        assert_eq!(
            self_matching_pgrep_loop(
                "until ! pgrep -af eval_run >/dev/null 2>&1; do sleep 5; done"
            )
            .as_deref(),
            Some("pgrep -af eval_run")
        );
        let long_pat = "a".repeat(80);
        let long_cmd = format!("while pgrep -f {long_pat}; do sleep 1; done");
        let clause = self_matching_pgrep_loop(&long_cmd).expect("long pattern must be flagged");
        assert_eq!(
            clause.chars().count(),
            60,
            "clause must truncate at 60 chars: {clause:?}"
        );
        assert!(clause.starts_with("pgrep -f aaaaa"), "got: {clause:?}");
    }

    /// The controls that make the test above discriminate: each is a loop or a `pgrep` that
    /// works, and flagging any of them would punish the documented remedy or a one-shot `pgrep`.
    #[test]
    fn a_pgrep_loop_that_can_end_or_is_not_run_here_is_not_flagged() {
        for cmd in [
            // The documented remedy: a bracket class does not match its own text.
            "while pgrep -f \"[e]val_run\"; do sleep 1; done",
            // A variable or substitution: the text in the shell's line is not the pattern.
            "while pgrep -f \"$PAT\"; do sleep 1; done",
            "while pgrep -f \"$(echo foo)\"; do sleep 1; done",
            "while pgrep -f \"`echo foo`\"; do sleep 1; done",
            // Process-name match, not the full command line.
            "while pgrep eval_run; do sleep 1; done",
            // Glued value for `-u` containing `f` is not `-f`.
            "while pgrep -ufoo bar; do sleep 1; done",
            // Long option taking a separate value: `foo` is `--uid`'s value, not a pattern.
            "while pgrep --uid foo -l; do sleep 1; done",
            "while pgrep --uid foo -f; do sleep 1; done",
            // `-f` with no pattern at all fails immediately rather than looping forever.
            "while pgrep -f; do sleep 1; done",
            // An exact match against the whole line cannot hit the longer shell line.
            "while pgrep -fx 'eval_run --flag'; do sleep 1; done",
            "while pgrep --full --exact 'eval_run --flag'; do sleep 1; done",
            // `-x` written AFTER an inline redirect must still reach the `pgrep` check.
            "while pgrep -f foo >/dev/null -x; do sleep 1; done",
            // Waiting on a pid.
            "while kill -0 1234; do sleep 1; done",
            // `pgrep -f` outside a loop returns at once.
            "pgrep -f foo",
            // Exact friction repro: unrelated `for` and closed `while read` before one-shot `pgrep`.
            "for r in a b; do git -C $r status; done\nls foo | while read f; do echo \"$f\"; done\npgrep -af \"scripts/release.sh codescout-companion 1.30.3\"",
            // `pgrep` after a closed `while` or `until` loop is one-shot.
            "while read f; do echo \"$f\"; done; pgrep -f foo",
            "until test -f /tmp/x; do sleep 1; done; pgrep -af foo",
            "while IFS= read -r f; do echo \"$f\"; done < <(ls); pgrep -af foo",
            // `pgrep` before a `while` loop is one-shot.
            "pgrep -f foo; while true; do sleep 1; done",
            // `pgrep` piped into or out of a `while` loop runs once, not per iteration.
            "pgrep -af foo | while read f; do echo \"$f\"; done",
            "while read f; do echo \"$f\"; done | pgrep -f foo",
            "while read f; do echo \"$f\"; done < <(pgrep -f foo)",
            // Finite `for` loops terminate regardless of `pgrep`.
            "for x in a b; do pgrep -f foo; done",
            "for ((i=0; i<3; i++)); do pgrep -f foo; done",
            // `while` in non-keyword positions, quotes, comments, identifiers, or heredocs.
            "echo while; pgrep -f foo",
            "echo 'while true; do'; pgrep -f foo",
            "echo \"while true; do\"; pgrep -f foo",
            "# while true; do\npgrep -f foo",
            "while_x=1; pgrep -f foo",
            "my_until=1; pgrep -f foo",
            "cat <<'EOF'\nwhile true; do\nEOF\npgrep -f foo",
            // `pgrep` only mentioned in a string or comment inside a `while` loop.
            "while true; do echo \"pgrep -f foo\"; sleep 1; done",
            "while true; do # pgrep -f foo\nsleep 1; done",
            "while true; do cat <<'EOF'\npgrep -f foo\nEOF\nsleep 1; done",
            // A script written to a file is not run by this call.
            "cat > w.sh <<'EOF'\nwhile pgrep -f foo; do sleep 1; done\nEOF",
            "cat > w.sh <<EOF\nwhile pgrep -f foo; do sleep 1; done\nEOF",
            // A loop with no `pgrep`.
            "while true; do sleep 1; done",
            // Unclosed `while` (syntax error: bash will not run it).
            "while pgrep -f foo; do sleep 1",
        ] {
            assert_eq!(
                self_matching_pgrep_loop(cmd),
                None,
                "must not be flagged: {cmd:?}"
            );
        }
    }

    /// Recursive inspection of `sh`/`bash`/`dash`/`zsh -c <script>` and `eval <args…>`,
    /// carrying enclosing wait-loop state while leaving non-executing commands like `echo` alone.
    #[test]
    fn self_matching_pgrep_loop_inspects_nested_shell_c_and_eval() {
        for (cmd, expected_clause) in [
            (
                "bash -c \"sleep 5; while pgrep -f foo; do sleep 1; done\"",
                "pgrep -f foo",
            ),
            (
                "sh -lc \"until pgrep -af foo; do sleep 1; done\"",
                "pgrep -af foo",
            ),
            (
                "dash -ec 'while pgrep -f foo; do sleep 1; done'",
                "pgrep -f foo",
            ),
            (
                "zsh -euo pipefail -c 'while pgrep -f foo; do sleep 1; done'",
                "pgrep -f foo",
            ),
            (
                "bash -oc pipefail 'while pgrep -f foo; do sleep 1; done'",
                "pgrep -f foo",
            ),
            (
                "bash -co pipefail 'while pgrep -f foo; do sleep 1; done'",
                "pgrep -f foo",
            ),
            (
                "bash +c 'while pgrep -f foo; do sleep 1; done'",
                "pgrep -f foo",
            ),
            (
                "bash -c -- 'while pgrep -f foo; do sleep 1; done'",
                "pgrep -f foo",
            ),
            (
                "/bin/bash -xc 'while pgrep -f foo; do sleep 1; done'",
                "pgrep -f foo",
            ),
            (
                "while bash -c 'pgrep -f foo'; do sleep 1; done",
                "pgrep -f foo",
            ),
            (
                "while true; do sh -c 'pgrep -af foo' || break; sleep 1; done",
                "pgrep -af foo",
            ),
            (
                "eval 'while pgrep -f foo; do sleep 1; done'",
                "pgrep -f foo",
            ),
            (
                "eval -- 'while pgrep -f foo; do sleep 1; done'",
                "pgrep -f foo",
            ),
            ("while true; do eval 'pgrep -f foo'; done", "pgrep -f foo"),
            ("while true; do eval pgrep -f foo; done", "pgrep -f foo"),
            (
                "bash >/dev/null -c 'while pgrep -f foo; do sleep 1; done'",
                "pgrep -f foo",
            ),
        ] {
            assert_eq!(
                self_matching_pgrep_loop(cmd).as_deref(),
                Some(expected_clause),
                "must be flagged with exact clause: {cmd:?}"
            );
        }

        for cmd in [
            "bash -c 'for r in a b; do echo $r; done; pgrep -f foo'",
            "echo \"while pgrep -f foo; do sleep 1; done\"",
            "echo 'while pgrep -f foo; do sleep 1; done'",
            "while bash -c 'pgrep -f \"[f]oo\"'; do sleep 1; done",
            "bash script.sh 'while pgrep -f foo; do sleep 1; done'",
            "bash -e script.sh",
            "eval 'for x in a b; do echo $x; done; pgrep -f foo'",
        ] {
            assert_eq!(
                self_matching_pgrep_loop(cmd),
                None,
                "must not be flagged: {cmd:?}"
            );
        }
    }

    /// When `tree-sitter-bash` emits an `ERROR` node (e.g. on valid bash `coproc MY ( sleep 1 )`),
    /// `self_matching_pgrep_loop` must fall back to the lexical loop scanner instead of silently
    /// failing open or stretching loop scope past `done`. Every fixture asserts `has_error()` so
    /// this test proves the fallback path actually ran.
    #[test]
    fn self_matching_pgrep_loop_falls_back_cleanly_when_tree_sitter_reports_error() {
        let mut parser = tree_sitter::Parser::new();
        parser
            .set_language(&tree_sitter_bash::LANGUAGE.into())
            .expect("tree-sitter-bash language loads");

        for cmd in [
            // Error-inducing valid bashism BEFORE a `while` loop.
            "coproc MY ( sleep 1 ); while pgrep -f foo; do sleep 1; done",
            // Error-inducing valid bashism INSIDE a `while` loop.
            "while pgrep -f foo; do coproc MY ( sleep 1 ); done",
            // Nested `for ... done` inside outer `while` under `has_error()`.
            "coproc MY ( sleep 1 ); while true; do for x in a b; do echo $x; done; pgrep -f foo; done",
            // Command substitution inside `while` under `has_error()`.
            "coproc MY ( sleep 1 ); while [ -n \"$(pgrep -f foo)\" ]; do sleep 1; done",
            // `bash -c` under `has_error()`.
            "coproc MY ( sleep 1 ); bash -c 'while pgrep -f foo; do sleep 1; done'",
            // Inline redirect before flags and before command name under `has_error()`.
            "coproc MY ( sleep 1 ); while pgrep >/dev/null -f foo; do sleep 1; done",
            "coproc MY ( sleep 1 ); while >/dev/null pgrep -f foo; do sleep 1; done",
            // I-1: unquoted `\<newline>` and `\<cr><lf>` line continuations before `while`.
            "coproc MY ( sleep 1 ); true && \\\nwhile pgrep -f foo; do sleep 1; done",
            "coproc MY ( sleep 1 ); true && \\\r\nwhile pgrep -f foo; do sleep 1; done",
            // I-2: glued redirects (`pgrep>/dev/null`, `foo>$OUT`, `done>/dev/null`).
            "coproc MY ( sleep 1 ); while pgrep>/dev/null -f foo; do sleep 1; done",
            "coproc MY ( sleep 1 ); while pgrep -f foo>$OUT; do sleep 1; done",
            "coproc MY ( sleep 1 ); while pgrep -f foo; do sleep 1; done>/dev/null",
            // B-1: multi-byte UTF-8 (2-byte é, 3-byte —/→, 4-byte 🚀) inside quotes, unquoted,
            // and adjacent to `$(...)` must never panic on char boundaries.
            "coproc MY ( sleep 1 ); echo \"é—→🚀\"; while pgrep -f foo; do sleep 1; done",
            "coproc MY ( sleep 1 ); echo é—→🚀; while pgrep -f foo; do sleep 1; done",
            "coproc MY ( sleep 1 ); echo é$(date); while [ -n \"🚀$(pgrep -f foo)\" ]; do sleep 1; done",
            "coproc MY ( sleep 1 ); echo \"🚀$(date)\"; while pgrep -f foo; do sleep 1; done",
        ] {
            let tree = parser.parse(cmd, None).expect("parse returns a tree");
            assert!(
                tree.root_node().has_error(),
                "fixture must exercise the has_error() fallback: {cmd:?}"
            );
            assert!(
                self_matching_pgrep_loop(cmd).is_some(),
                "fallback must still refuse self-matching wait loop: {cmd:?}"
            );
        }

        for cmd in [
            // Error-inducing bashism AFTER a closed `while` and BEFORE a one-shot `pgrep -f`.
            "while read f; do echo \"$f\"; done; coproc MY ( sleep 1 ); pgrep -f foo",
            // Error-inducing bashism BEFORE closed loops and a one-shot `pgrep -af`.
            "coproc MY ( sleep 1 ); for r in a b; do echo $r; done; ls | while read f; do echo \"$f\"; done; pgrep -af foo",
            // I-2: glued redirect directly after `done` must still close the loop frame.
            "coproc MY ( sleep 1 ); while read f; do echo \"$f\"; done>/dev/null; pgrep -f foo",
            "coproc MY ( sleep 1 ); while read f; do echo \"$f\"; done<file; pgrep -f foo",
            // B-1: multi-byte UTF-8 in quotes and adjacent to `$(...)` with one-shot `pgrep`.
            "coproc MY ( sleep 1 ); echo \"é—→🚀\" é$(date) \"🚀$(date)\"; while read f; do echo \"$f\"; done; pgrep -f foo",
            // Genuinely unclosed `while` (syntax error: bash refuses to execute it).
            "while pgrep -f foo; do sleep 1",
        ] {
            let tree = parser.parse(cmd, None).expect("parse returns a tree");
            assert!(
                tree.root_node().has_error(),
                "fixture must exercise the has_error() fallback: {cmd:?}"
            );
            assert_eq!(
                self_matching_pgrep_loop(cmd),
                None,
                "fallback must allow one-shot pgrep or unclosed syntax error: {cmd:?}"
            );
        }
    }

    #[test]
    fn source_file_access_still_blocks_paths_inside_the_project() {
        // The control for the carve-out above, on both path forms. A relative
        // path is inside by construction (run_command's cwd IS the root), and an
        // absolute path under the root is the same file named the long way.
        let root = Path::new("/home/u/work/myproj");
        assert!(check_source_file_access("cat src/main.rs", root).is_some());
        assert!(
            check_source_file_access("cat /home/u/work/myproj/src/main.rs", root).is_some(),
            "an absolute path INSIDE the project must still block"
        );
    }

    #[test]
    fn source_file_access_keeps_blocking_when_a_path_cannot_be_resolved() {
        // Conservative direction. The carve-out must not become a bypass for
        // anything merely unusual to parse — only for paths demonstrably outside
        // the root. A bare relative path with no directory still blocks.
        let root = Path::new("/home/u/work/myproj");
        assert!(check_source_file_access("cat main.rs", root).is_some());
        assert!(check_source_file_access("sed -n '1,5p' ./src/lib.rs", root).is_some());
    }

    #[test]
    fn a_cd_out_of_the_project_makes_a_relative_source_read_reachable_again() {
        // Same defect GF-3 removed for absolute paths, arriving by the other
        // path form. `run_command` STARTS at the root, so a relative token was
        // "inside by construction" — but `cd` moves the shell, and the gate
        // already splits on `&&`, so the cd sits in the segment list the
        // decision walks and was simply never consulted. The refusal named
        // symbols/read_file, which resolve against the active project and
        // cannot serve the file.
        let root = Path::new("/home/u/work/myproj");
        assert!(
            check_source_file_access("cd /tmp/scratch && awk '{print}' head.rs", root).is_none(),
            "after cd out of the project a relative source path is not in the index"
        );
        assert!(
            check_source_file_access("cd /tmp/scratch; cat lib.rs", root).is_none(),
            "the carve-out is about the shell moving, not about which operator moved it"
        );
    }

    #[test]
    fn a_cd_that_stays_inside_the_project_still_blocks() {
        // The control that a careless fix breaks: only a cd whose target LEAVES
        // the root may open the gate. Moving around inside it changes nothing,
        // because symbols/read_file can still serve the file.
        let root = Path::new("/home/u/work/myproj");
        assert!(
            check_source_file_access("cd /home/u/work/myproj/src && cat main.rs", root).is_some(),
            "still inside the project — the remedy is followable, so keep refusing"
        );
    }

    #[test]
    fn a_cd_the_gate_cannot_resolve_keeps_blocking() {
        // Conservative direction, restated for the new dimension: the gate opens
        // only on a cd it fully understands. Everything else keeps the old
        // verdict, so an unparseable target can never be a way through.
        let root = Path::new("/home/u/work/myproj");
        assert!(
            check_source_file_access("cd $SCRATCH && cat main.rs", root).is_some(),
            "a variable target is not resolvable at parse time"
        );
        assert!(
            check_source_file_access("cd .. && cat src/main.rs", root).is_some(),
            "a parent traversal is not resolved lexically — keep blocking"
        );
        assert!(
            check_source_file_access("cd && cat main.rs", root).is_some(),
            "bare cd means $HOME; deliberately left unresolved to keep this hermetic"
        );
    }

    #[test]
    fn a_cd_inside_a_pipeline_does_not_move_the_shell_for_other_stages() {
        // `cd x | cmd` runs the cd in a subshell — the other stage keeps the
        // original cwd. Propagating cwd across a pipe would be a bypass rather
        // than a carve-out, so cwd only advances when the cd is a whole run.
        let root = Path::new("/home/u/work/myproj");
        assert!(
            check_source_file_access("cd /tmp/scratch | cat src/main.rs", root).is_some(),
            "a cd inside a pipeline must not move the gate's cwd"
        );
    }

    #[test]
    fn an_option_glob_does_not_force_the_in_project_verdict() {
        // `--include='*.mjs'` is a FILTER pattern, not a file operand: nothing
        // is read from it. It is relative, so the relative-token branch counted
        // it as in-project and refused a sweep of a sibling repo whose search
        // root was absolute and outside — with a hint (`grep(pattern, path)`)
        // that resolves against the active project and therefore has no correct
        // invocation for that repo at all.
        //
        // The root/otherrepo literals must be genuinely `Path::is_absolute()` on
        // the host running the test: a driveless POSIX-style path like
        // `/home/u/work/otherrepo` has a root but no prefix, so Rust's
        // `is_absolute()` is false for it on Windows — that silently defeats the
        // `targets_outside` check this test exists to exercise. Drive-letter
        // literals on Windows, POSIX-rooted literals elsewhere — forward slashes
        // on both, since this string is shell-tokenized (`shell_tokens` treats
        // `\` as a shell escape character, which mangles a backslash-style
        // Windows path before `Path::new` ever sees it; `C:/...` is still
        // `is_absolute()` on Windows and survives tokenization intact).
        #[cfg(windows)]
        let (root, otherrepo): (&Path, &str) = (Path::new("C:/work/myproj"), "C:/work/otherrepo");
        #[cfg(not(windows))]
        let (root, otherrepo): (&Path, &str) =
            (Path::new("/home/u/work/myproj"), "/home/u/work/otherrepo");

        assert!(
            check_source_file_access(&format!("grep -rn 'x' {otherrepo} --include='*.mjs'"), root)
                .is_none(),
            "a glob filter beside an out-of-project search root is not a project read"
        );
    }

    #[test]
    fn source_file_access_allows_wc_on_source() {
        // `wc` emits a COUNT, never content. This gate exists to route content
        // reads to symbols/read_file — and codescout has no tool that returns a
        // line count, so the refusal named an alternative that does not exist.
        // Same reasoning the pipe gate already applies to `wc` as an RHS
        // aggregator (`il3_allows_git_status_pipe_wc`).
        //
        // 18 of 111 measured `il3_shell_on_source` refusals. GF-3 in
        // docs/trackers/archive/2026-08-16-iron-law-gate-firing-audit.md.
        //
        // Supersedes `source_file_access_blocks_wc_on_rs`, which asserted the
        // opposite on this exact input. That case carried no rationale and
        // arrived with the feature itself (`8dc6a18c`) as one row of a
        // per-verb matrix — it documented that `wc` was on the list, which is
        // the thing being changed, so it was retired rather than flipped.
        assert!(check_source_file_access_at_root("wc -l src/tools/markdown/tests.rs").is_none());
        assert!(check_source_file_access_at_root("wc -c src/lib.rs").is_none());
    }

    #[test]
    fn source_file_access_still_blocks_content_readers_after_the_wc_carve_out() {
        // The control for the carve-out above. `head`/`tail`/`cat` return the
        // file's bytes, so they stay blocked — the distinction is content vs
        // a measurement OF content, not read-only vs mutating.
        assert!(check_source_file_access_at_root("head -20 src/lib.rs").is_some());
        assert!(check_source_file_access_at_root("tail -5 src/lib.rs").is_some());
        assert!(check_source_file_access_at_root("cat src/lib.rs").is_some());
    }

    #[test]
    fn source_file_access_blocks_sed_on_py() {
        assert!(check_source_file_access_at_root("sed -n '1,100p' lib.py").is_some());
    }

    #[test]
    fn source_file_access_blocks_awk_on_java() {
        assert!(check_source_file_access_at_root("awk '{print}' Foo.java").is_some());
    }

    #[test]
    fn source_file_access_blocks_less_on_rs() {
        assert!(check_source_file_access_at_root("less src/agent.rs").is_some());
    }

    #[test]
    fn source_file_access_allows_cat_on_markdown() {
        // markdown is excluded — it's not source code
        assert!(check_source_file_access_at_root("cat README.md").is_none());
    }

    #[test]
    fn source_file_access_allows_wc_on_txt() {
        assert!(check_source_file_access_at_root("wc -l output.txt").is_none());
    }

    #[test]
    fn source_file_access_allows_sed_on_toml() {
        assert!(check_source_file_access_at_root("sed 's/foo/bar/g' config.toml").is_none());
    }

    #[test]
    fn source_file_access_allows_cat_without_source_ext() {
        assert!(check_source_file_access_at_root("cat Makefile").is_none());
    }

    #[test]
    fn source_file_access_hint_mentions_read_file() {
        let hint = check_source_file_access_at_root("cat src/main.rs").unwrap();
        assert!(
            hint.contains("read_file"),
            "hint should mention read_file, got: {hint}"
        );
    }

    #[test]
    fn source_file_access_hint_mentions_symbols() {
        let hint = check_source_file_access_at_root("head -5 lib.rs").unwrap();
        assert!(
            hint.contains("symbols"),
            "hint should mention symbols, got: {hint}"
        );
    }

    #[test]
    fn source_file_access_sed_hint_mentions_grep() {
        let hint = check_source_file_access_at_root("sed -n '1p' foo.ts").unwrap();
        assert!(
            hint.contains("grep"),
            "sed hint should mention grep, got: {hint}"
        );
    }

    #[test]
    fn source_file_access_names_the_offending_clause_in_a_compound_command() {
        // The reproduction from the bug this fixes: an unrelated clause on either
        // side of the real offender must not be left for the caller to guess at.
        let hint = check_source_file_access_at_root(
            "echo repro-clause-one; cat src/main.rs; echo repro-clause-three",
        )
        .expect("the middle clause reads project source and must still block");
        assert!(
            hint.contains("offending clause: `cat src/main.rs`"),
            "the hint must name the specific clause that tripped it, not just that \
             SOME clause did: {hint}"
        );
        assert!(
            hint.contains("2 other clauses"),
            "the sibling count must reflect the whole command, not just the segments \
             scanned before the offender was found: {hint}"
        );
    }

    // BUG docs/issues/archive/2026-09-24-source-gate-refusal-discards-the-clauses-it-did-not-block.md
    // The refusal stays whole (running the permitted clauses would leave the caller
    // unable to tell which side effects happened); what it owes is the command minus the
    // blocked clauses, ready to re-run — and only where dropping a clause cannot change
    // what the others do.

    fn rerun_of(hint: &str) -> Option<&str> {
        let tail = hint.split_once("Re-run the rest as: `")?.1;
        tail.split_once('`').map(|(cmd, _)| cmd)
    }

    #[test]
    fn source_gate_offers_the_permitted_clauses_as_a_rerun() {
        let hint = check_source_file_access_at_root(
            "echo one; ls src; sed -n '1,3p' src/lib.rs; echo three",
        )
        .expect("the sed clause reads project source");
        assert_eq!(
            rerun_of(&hint),
            Some("echo one; ls src; echo three"),
            "{hint}"
        );
    }

    #[test]
    fn source_gate_rerun_drops_the_whole_pipeline_holding_the_offender() {
        // A stage cannot be cut out of a pipeline without changing what the next stage
        // reads, so the run it sits in goes with it.
        let hint = check_source_file_access_at_root("echo a; cat src/main.rs | grep fn; echo b")
            .expect("blocks");
        assert_eq!(rerun_of(&hint), Some("echo a; echo b"), "{hint}");
    }

    #[test]
    fn source_gate_rerun_removes_every_offender_not_only_the_first() {
        // Load-bearing: the detection loop used to stop at the first offender. A rerun
        // built from that would carry the second `cat` and be refused again.
        let hint = check_source_file_access_at_root("cat src/main.rs; echo mid; cat src/lib.rs")
            .expect("blocks");
        assert_eq!(rerun_of(&hint), Some("echo mid"), "{hint}");
    }

    #[test]
    fn source_gate_does_not_rewrite_a_conditional_chain() {
        // Re-joining `test -f x && ...` with `;` would make what follows unconditional.
        let hint =
            check_source_file_access_at_root("test -f Cargo.toml && cat src/main.rs; echo z")
                .expect("blocks");
        assert_eq!(rerun_of(&hint), None, "{hint}");
        assert!(
            hint.contains("&&"),
            "must say WHY there is no rerun: {hint}"
        );
    }

    #[test]
    fn source_gate_does_not_rewrite_around_a_heredoc() {
        // The gate strips heredoc bodies before splitting; a rerun built from the
        // stripped text would silently lose the body.
        let hint =
            check_source_file_access_at_root("cat src/main.rs; python3 - <<'EOF'\nprint(1)\nEOF")
                .expect("blocks");
        assert_eq!(rerun_of(&hint), None, "{hint}");
        assert!(
            hint.contains("heredoc"),
            "must say WHY there is no rerun: {hint}"
        );
    }

    #[test]
    fn source_gate_does_not_rewrite_inside_a_compound_construct() {
        // `;` inside a loop, conditional or group is not a top-level separator; cutting
        // on it can break the construct's syntax. The first fixture puts the reader
        // directly behind `do`, which only reaches this code since the gate learned to
        // see through keyword prefixes (docs/issues/2026-09-24-source-gate-is-bypassed-
        // by-a-keyword-or-group-prefix.md); the others put it in a run of its own.
        for cmd in [
            "for f in a; do cat src/main.rs; done",
            "for f in a; do echo $f; cat src/main.rs; done",
            "if true; then echo x; cat src/main.rs; fi",
            "( echo x; cat src/main.rs )",
            "{ echo x; cat src/main.rs; }",
        ] {
            let hint = check_source_file_access_at_root(cmd).expect("blocks");
            assert_eq!(rerun_of(&hint), None, "`{cmd}` → {hint}");
        }
    }

    #[test]
    fn source_gate_rerun_survives_quoted_braces_and_parens() {
        // Load-bearing: the grouping check must skip QUOTED text. An unquoted-only scan
        // is the difference between offering this rerun and silently refusing every
        // compound command that contains an awk program.
        let hint = check_source_file_access_at_root(
            "echo a; awk '{print $1}' Cargo.toml; echo \"(x)\"; cat src/main.rs",
        )
        .expect("blocks");
        assert_eq!(
            rerun_of(&hint),
            Some("echo a; awk '{print $1}' Cargo.toml; echo \"(x)\""),
            "{hint}"
        );
    }

    #[test]
    fn source_gate_offers_no_rerun_when_every_clause_is_blocked() {
        let hint =
            check_source_file_access_at_root("cat src/main.rs; cat src/lib.rs").expect("blocks");
        assert_eq!(rerun_of(&hint), None, "{hint}");
    }

    // BUG docs/issues/archive/2026-09-24-source-gate-is-bypassed-by-a-keyword-or-group-prefix.md
    #[test]
    fn source_gate_sees_through_keyword_group_and_assignment_prefixes() {
        for cmd in [
            "for f in a; do cat src/main.rs; done",
            "if true; then cat src/main.rs; fi",
            "if false; then :; else cat src/main.rs; fi",
            "( cat src/main.rs )",
            "(cat src/main.rs)",
            "{ cat src/main.rs; }",
            "! cat src/main.rs",
            "FOO=1 cat src/main.rs",
            "env cat src/main.rs",
            "time cat src/main.rs",
        ] {
            assert!(
                check_source_file_access_at_root(cmd).is_some(),
                "must block: `{cmd}`"
            );
        }
    }

    // Review finding: the keyword set had `elif` but not `if`, `while` or `until`, and every
    // fixture put the reader AFTER `then`, never after the opening keyword itself.
    #[test]
    fn source_gate_sees_through_a_leading_if_while_or_until() {
        for cmd in [
            "if cat src/main.rs >/dev/null; then :; fi",
            "while cat src/main.rs; do :; done",
            "until cat src/main.rs; do :; done",
        ] {
            assert!(
                check_source_file_access_at_root(cmd).is_some(),
                "must block: `{cmd}`"
            );
        }
    }

    // Review finding: runs are re-joined with `; `, so a `#` comment on one line swallowed
    // the runs after it in the offered rerun (`echo a # note; echo b` never runs `echo b`).
    #[test]
    fn source_gate_offers_no_rerun_across_a_comment_or_a_line_continuation() {
        for cmd in [
            "echo a # note\ncat src/main.rs\necho b",
            "ls |\ngrep x\ncat src/main.rs",
        ] {
            let hint = check_source_file_access_at_root(cmd).expect("blocks");
            assert_eq!(rerun_of(&hint), None, "`{cmd}` → {hint}");
            assert!(
                hint.contains("No rerun offered"),
                "must say WHY: `{cmd}` → {hint}"
            );
        }
        // A `;` inside the comment makes no second clause, so there is no rerun to speak of.
        let hint = check_source_file_access_at_root("cat src/main.rs # c; echo b").expect("blocks");
        assert!(
            !hint.contains("rerun") && !hint.contains("echo b"),
            "{hint}"
        );
    }

    #[test]
    fn source_gate_rerun_is_not_suppressed_by_a_quoted_or_mid_word_hash() {
        // Control for the comment rule: a `#` inside quotes or inside a word is not a comment.
        let hint = check_source_file_access_at_root("echo 'a # b'; echo c#d; cat src/main.rs")
            .expect("blocks");
        assert_eq!(rerun_of(&hint), Some("echo 'a # b'; echo c#d"), "{hint}");
    }

    #[test]
    fn source_gate_prefix_stripping_does_not_invent_readers() {
        // Stripping exposes the real command; a non-reader behind a keyword stays allowed.
        for cmd in [
            "for f in a; do echo src/main.rs; done",
            "if true; then ls src; fi",
            "( git log -3 -- src/main.rs )",
        ] {
            assert!(
                check_source_file_access_at_root(cmd).is_none(),
                "must allow: `{cmd}`"
            );
        }
    }
    #[test]
    fn source_gate_ignores_a_reader_name_inside_a_quoted_assignment_value() {
        // A quoted assignment value is DATA. Each fixture puts a reader name at a word boundary
        // (`x-tail-y`) and a source path into ONE token: drop either and the raw first token
        // stops matching the reader regex, so the gate's old head-token rule passes it too and
        // this stops discriminating. The two shapes reach different code: a standalone
        // assignment leaves no command at all, an assignment prefix leaves `echo` as the head.
        for cmd in [
            r#"P="docs/issues/x-tail-y.md src/tools/mod.rs"; echo assigned"#,
            r#"P="docs/issues/x-tail-y.md src/tools/mod.rs" echo assigned"#,
        ] {
            assert!(
                check_source_file_access_at_root(cmd).is_none(),
                "a reader name inside a quoted assignment value is data, not a command: `{cmd}`"
            );
        }
        // Control: the same value followed by a real `tail` is refused, so the fixtures above
        // sit inside the gate's reach and their `None` is a verdict, not a blind spot.
        assert!(
            check_source_file_access_at_root(
                r#"P="docs/issues/x-tail-y.md src/tools/mod.rs"; tail src/tools/mod.rs"#
            )
            .is_some(),
            "tail in command position must stay blocked behind an assignment"
        );
    }
    /// `|&` is a pipe that also carries stderr. The gate splits stages on `|`, which left the next
    /// stage as `& cat src/main.rs`, headed by `&`, so the reader behind it was never examined.
    /// Measured 2026-09-30 on the live binary: `echo x |& cat build.rs | wc -l` returned the file,
    /// where `echo x 2>&1 | cat build.rs | wc -l` is refused.
    /// docs/issues/archive/2026-09-30-source-gate-is-bypassed-by-background-ampersand-sudo-xargs-and-command-substitution.md
    #[test]
    fn source_gate_sees_a_reader_behind_pipe_ampersand() {
        for cmd in ["echo x |& cat src/main.rs", "ls |& head -5 src/lib.rs"] {
            assert!(
                check_source_file_access_at_root(cmd).is_some(),
                "must refuse: `{cmd}`"
            );
        }
        // Partners: a non-reader behind `|&`, and a quoted `|&` that is an argument, not a pipe.
        for cmd in [
            "echo x |& ls src/main.rs",
            "git log -3 |& wc -l",
            r#"echo "a |& cat src/main.rs""#,
        ] {
            assert!(
                check_source_file_access_at_root(cmd).is_none(),
                "must allow: `{cmd}`"
            );
        }
    }

    #[test]
    fn source_gate_remedy_is_chosen_from_the_executed_command() {
        // The remedy text branches on the reader (`sed`/`awk` get the grep suggestion).
        // Picked from the raw first token, a `do sed …` clause got the `cat` remedy.
        let hint = check_source_file_access_at_root("for f in a; do sed -n 1p src/main.rs; done")
            .expect("blocks");
        assert!(
            hint.contains("grep(regex)"),
            "sed's remedy names grep: {hint}"
        );
    }

    #[test]
    fn source_file_access_omits_the_sibling_note_for_a_single_clause() {
        let hint = check_source_file_access_at_root("cat src/main.rs").expect("must still block");
        assert!(
            !hint.contains("offending clause:"),
            "a lone clause has no siblings to distinguish it from, so naming it is noise: {hint}"
        );
    }

    #[test]
    fn source_file_access_allows_non_blocked_command() {
        // cp, mv, diff are not in the blocked command set
        assert!(check_source_file_access_at_root("cp src/main.rs src/main2.rs").is_none());
    }

    #[test]
    fn source_file_access_allows_git_diff_piped_to_head() {
        // `head` is in the second segment; the `.rs` file is in the first (git diff arg).
        // Per-segment check means this should NOT be blocked.
        assert!(check_source_file_access_at_root("git diff src/server.rs | head -80").is_none());
    }

    #[test]
    fn source_file_access_blocks_cat_in_same_segment_as_source_file() {
        // `cat` and `.rs` are in the same segment — still blocked.
        assert!(check_source_file_access_at_root("cat src/main.rs | grep fn").is_some());
    }

    #[test]
    fn source_file_access_allows_cat_heredoc_with_source_ext_in_content() {
        // `cat <<'EOF'` reads stdin via a heredoc — the `.rs` extension appears
        // only in the heredoc body (e.g. a commit message), not as a filename
        // argument to cat. The `<<` operator marks the segment as stdin-reading
        // so it must not be blocked.
        assert!(check_source_file_access_at_root(
            "git commit -m \"$(cat <<'EOF'\nFix bug in path_security.rs\nEOF\n)\""
        )
        .is_none());
    }

    #[test]
    fn source_file_access_blocks_cat_rs_file_after_heredoc_segment() {
        // A pipe AFTER a heredoc segment must still be checked independently.
        // `cat <<'EOF' ... EOF | cat src/main.rs` — second segment is a real read.
        assert!(
            check_source_file_access_at_root("cat <<'EOF'\nhello\nEOF\n | cat src/main.rs")
                .is_some()
        );
    }

    /// BUG docs/issues/archive/2026-08-17-heredoc-carve-out-defeated-by-a-pipe-in-the-body.md
    ///
    /// The per-segment `seg.contains("<<")` skip protects only the segment holding
    /// the opener. One `|` in the body splits the rest of it into segments that are
    /// then read as commands — so a `git commit -F -` whose message quotes a shell
    /// pipeline is refused as source-file access. `strip_heredoc_bodies` already
    /// solved this for the pipe gate (`detect_il3_violation`); this gate never
    /// adopted it.
    #[test]
    fn source_file_access_allows_a_pipe_inside_a_heredoc_body() {
        assert_eq!(
            check_source_file_access_at_root("true <<'EOF'\nx | head -1 foo.rs\nEOF"),
            None,
            "a heredoc body is data — a pipe in it must not expose the body to the gate"
        );
    }

    /// The reported symptom, reproduced exactly: a commit message quoting a shell
    /// pipeline, where the text after the pipe begins with a reader name and a
    /// source-extension filename appears later in the same span. That is `tail` plus
    /// `il3-warn-hook.mjs` here, which is the pair that refused the real commit.
    ///
    /// Two earlier versions of this test passed before the fix and so reproduced
    /// nothing: the bare alternation put no reader at a segment head, and
    /// `plugin.json` is not a source extension. Both are recorded because the near
    /// miss is the lesson — a green test proves nothing until you know why it is red.
    #[test]
    fn source_file_access_allows_a_commit_message_quoting_a_pipe_alternation() {
        let cmd = "git commit -F - <<'MSG'\n\
                   docs: the advisory flags what its own message calls bounded\n\
                   A `git log -3 | tail -30` drew an IL3 warning, and -3 is a limiter.\n\
                   il3-warn-hook.mjs:23 decides unbounded LHS from one flat alternation.\n\
                   MSG";
        assert_eq!(
            check_source_file_access_at_root(cmd),
            None,
            "committing two markdown files must not read as shell access to source"
        );
    }

    /// `<<<` is a here-string: it takes no body, so nothing after it may be
    /// swallowed. Mirrors `il3_treats_a_here_string_as_having_no_body` on the pipe
    /// gate — the risk a heredoc-stripping fix introduces is hiding a real read.
    ///
    /// The pipe is load-bearing: without an operator there is only one segment, and
    /// the gate reads a segment's command from its FIRST token, so a read on a later
    /// line is invisible for reasons that have nothing to do with here-strings. See
    /// `source_file_access_does_not_split_on_newlines` below.
    #[test]
    fn source_file_access_here_string_does_not_swallow_a_following_read() {
        assert!(
            check_source_file_access_at_root("cargo test <<< word | cat src/main.rs").is_some(),
            "a here-string has no body; the following real read must still be caught"
        );
    }

    /// A bypass the old per-segment `<<` skip created, found while removing it: a
    /// here-string puts `<<` in the SAME segment as a real read, so the whole segment
    /// was skipped and `cat src/main.rs` went through. `<<<` takes no body, so there
    /// was never anything to excuse here.
    #[test]
    fn source_file_access_blocks_a_source_read_on_a_here_string_line() {
        assert!(
            check_source_file_access_at_root("cat src/main.rs <<< x").is_some(),
            "a here-string on the line must not excuse the read next to it"
        );
    }

    /// A newline is a command separator in shell, exactly like `;`. Before the fix the
    /// splitter broke on `&&`, `||`, `;` and `|` only, and a segment's command is its
    /// FIRST token — so a source read on a second line was never seen and
    /// `echo hi\ncat src/main.rs` read project source unchecked.
    ///
    /// This test asserted the permissive behaviour as a deliberate tripwire until the
    /// gap was closed; it now asserts the fix.
    /// BUG docs/issues/archive/2026-08-17-source-gate-does-not-split-on-newlines.md
    #[test]
    fn source_file_access_splits_on_newlines() {
        assert!(
            check_source_file_access_at_root("echo hi\ncat src/main.rs").is_some(),
            "a newline separates commands; a read on the second line must be caught"
        );
    }

    /// The false-positive guard, and the one a careless fix breaks: a newline INSIDE a
    /// quoted argument is data. `split_outside_quotes` tracks quote state across the
    /// whole string, newlines included, so this holds — but it had never been exercised
    /// with `\n` in the separator list before.
    #[test]
    fn source_file_access_does_not_split_a_newline_inside_a_quoted_argument() {
        assert_eq!(
            check_source_file_access_at_root("git commit -m \"line one\ncat src/main.rs\""),
            None,
            "a newline inside a quoted argument is data, not a separator"
        );
    }

    /// A backslash-newline is a line continuation: one command spanning two lines. The
    /// escape handler skips both characters, so no split happens — and this command
    /// genuinely IS a read, so it must still block.
    #[test]
    fn source_file_access_blocks_a_read_across_a_line_continuation() {
        assert!(
            check_source_file_access_at_root("cat \\\n  src/main.rs").is_some(),
            "a line continuation is one command, and this one reads source"
        );
    }
    // ── Source gate: background `&` ──────────────────────────────────────
    //
    // docs/issues/archive/2026-09-30-source-gate-is-bypassed-by-background-ampersand-sudo-xargs-and-command-substitution.md
    //
    // The gate names a segment's PROGRAM by its first token, and no separator list contained a
    // lone `&`, so `echo b & cat src/main.rs` was one segment headed by `echo`. This section
    // covers that mechanism only. The WRAPPER half was fixed after it: `env`, `FOO=1`, `time`,
    // `nohup` by PR #29's `executed_command` (measured live 2026-09-30), and `sudo` and `xargs`
    // in the section below. The test table for that history is in the bug file.
    //
    // The case that must BLOCK has an over-block partner that must NOT, because a gate that
    // "closes" this by refusing anything containing `&` is a different defect.

    #[test]
    fn source_file_access_blocks_a_read_after_a_background_ampersand() {
        assert!(
            check_source_file_access_at_root("echo b & cat src/main.rs").is_some(),
            "a lone `&` backgrounds the left side and runs the right; the read after it is a read"
        );
    }

    /// A backgrounded `cd` runs in a subshell and moves nothing, exactly as a `cd` in a
    /// pipeline stage does. Treating `cd /tmp & cat src/main.rs` as "cd, then cat" would
    /// resolve the relative path against /tmp, find it outside the project, and ALLOW a
    /// read of project source — a bypass created by the fix for a bypass.
    #[test]
    fn source_file_access_does_not_let_a_backgrounded_cd_move_the_shell() {
        assert!(
            check_source_file_access_at_root("cd /tmp & cat src/main.rs").is_some(),
            "the `cd` is backgrounded, so `cat src/main.rs` still runs in the project root"
        );
    }

    /// The over-block direction for `&`. A quoted `&` is data, and the redirection forms that
    /// CONTAIN an ampersand (`2>&1`, `>&2`, `&>`, `<&3`, `|&`) are not separators. Asserted on
    /// the splitter directly, where a wrong split is visible as a wrong segment list: through
    /// the gate a bad split of these benign commands would usually produce nothing that
    /// blocks, so a gate-level assertion could not tell a correct split from a broken one.
    #[test]
    fn a_lone_ampersand_splits_but_redirections_and_quoted_ones_do_not() {
        // The production constant, not a copy: a local `["|", "&"]` here kept this test green
        // while the gate's real list drifted, and pinned the `|&` bypass as correct.
        const STAGE: &[&str] = SOURCE_GATE_STAGE_SEPARATORS;
        assert_eq!(split_outside_quotes("a & b", STAGE), vec!["a", "b"]);
        for whole in [
            "cargo build 2>&1",
            "cargo build >&2",
            "cargo build &> out.log",
            "cat <&3",
            "echo \"a & b\"",
            "echo 'a & b'",
        ] {
            assert_eq!(
                split_outside_quotes(whole, STAGE),
                vec![whole],
                "`{whole}` contains an ampersand that is not a background operator"
            );
        }
        // `|&` pipes stderr too and is ONE separator. Split on `|` alone it left the next stage
        // as `& b`, headed by `&`, so a reader behind it was never examined
        // (`echo x |& cat src/main.rs`).
        assert_eq!(split_outside_quotes("a |& b", STAGE), vec!["a", "b"]);
    }

    #[test]
    fn source_file_access_allows_a_quoted_ampersand_before_a_reader_word() {
        assert_eq!(
            check_source_file_access_at_root("echo \"a & cat src/main.rs\""),
            None,
            "an ampersand inside quotes is data; the read named there never runs"
        );
    }
    // ── Source gate: wrappers that run a reader — `sudo`, `xargs` ────────
    //
    // docs/issues/archive/2026-09-30-source-gate-is-bypassed-by-background-ampersand-sudo-xargs-and-command-substitution.md
    //
    // Since PR #29 the gate classifies a segment by `executed_command`, which skips `env`, `FOO=1`,
    // `time`, `nohup` and friends (measured live 2026-09-30). Two wrappers were left: `sudo`, whose
    // command follows its own options, and `xargs`, whose reader gets its PATHS on stdin — so the
    // segment names no file, and slicing at `xargs` alone would still find nothing to refuse.
    // `xargs <reader>` is therefore refused whatever the segment names, exactly as an unresolvable
    // `$VAR` path is (the paths cannot be known, and `acknowledge_risk` is the sanctioned exit).

    #[test]
    fn source_file_access_blocks_a_read_run_through_sudo() {
        for cmd in [
            "sudo cat src/main.rs",
            "sudo -n cat src/main.rs",
            // `-u` takes its value as the NEXT token; unhandled, `root` is read as the command
            // and this — the realistic spelling — is allowed.
            "sudo -u root cat src/main.rs",
            "sudo -n -E -u root cat src/main.rs",
            "sudo FOO=1 cat src/main.rs",
        ] {
            assert!(
                check_source_file_access_at_root(cmd).is_some(),
                "`{cmd}` runs `cat` on project source as another user"
            );
        }
    }

    /// The over-block partner: `-u`'s value is a user NAME, and a user may be called `cat`. If
    /// the option's value were taken for the command, this harmless `ls` would be refused.
    #[test]
    fn source_file_access_allows_a_sudo_command_that_is_not_a_reader() {
        assert_eq!(
            check_source_file_access_at_root("sudo ls src/main.rs"),
            None
        );
        assert_eq!(
            check_source_file_access_at_root("sudo -u cat ls src/main.rs"),
            None,
            "the value of -u is a user name, not the command"
        );
    }

    #[test]
    fn source_file_access_blocks_a_reader_fed_by_xargs() {
        for cmd in [
            "find src -name '*.rs' | xargs cat",
            "echo src/main.rs | xargs cat",
            // The spelling measured live 2026-09-30: the file IS named, the head is `xargs`.
            "xargs cat src/main.rs",
            "git ls-files | xargs -I{} cat {}",
            // `-n` takes its value as the next token; unhandled, `1` is read as the command.
            "find src | xargs -n 1 head -5",
            "find src | xargs -0 -n1 sed -n 1p",
            "find src | xargs --max-args 1 cat",
            "echo src/main.rs | sudo xargs cat",
            "echo src/main.rs | xargs sudo cat",
            // The head rule applies again to what `xargs` runs, so a wrapper of a wrapper is seen.
            "echo src/main.rs | xargs xargs cat",
        ] {
            assert!(
                check_source_file_access_at_root(cmd).is_some(),
                "`{cmd}`: the reader's paths arrive on stdin and it may be project source"
            );
        }
    }

    /// The over-block partners for `xargs`. Only the command `xargs` RUNS is judged: `cat` here
    /// is an argument of `echo`, `grep` has its own tool and is exempt gate-wide, and `wc`
    /// returns a count.
    #[test]
    fn source_file_access_allows_xargs_that_does_not_run_a_reader() {
        for cmd in [
            "find src | xargs grep foo",
            "find src | xargs wc -l",
            "echo hi | xargs echo",
            "echo src/main.rs | xargs echo",
            "echo x | xargs -n1 echo cat",
        ] {
            assert_eq!(
                check_source_file_access_at_root(cmd),
                None,
                "`{cmd}` runs no reader"
            );
        }
    }

    /// The refusal says WHY, because the usual remedy question ("which file?") has no answer
    /// here: the segment names none. A bare `xargs cat` keeps the clause note out of the text
    /// (no other clauses), so this asserts the note itself — a two-stage pipeline would carry
    /// the word `xargs` in the clause note and could not tell the two apart.
    #[test]
    fn a_reader_fed_by_xargs_is_refused_with_the_reason() {
        let hint = check_source_file_access_at_root("xargs cat").expect("blocks");
        assert!(
            hint.contains("stdin"),
            "the note must say the paths arrive on stdin: {hint}"
        );
    }

    /// The remedy is chosen from the command `xargs` RUNS, not from `xargs`: a `sed` behind it
    /// gets sed's grep suggestion, as `source_gate_remedy_is_chosen_from_the_executed_command`
    /// pins for a keyword prefix.
    #[test]
    fn source_gate_remedy_for_xargs_is_chosen_from_the_command_it_runs() {
        let hint = check_source_file_access_at_root("xargs sed -n 1p").expect("blocks");
        assert!(
            hint.contains("grep(regex)"),
            "sed's remedy names grep: {hint}"
        );
    }

    /// `sudo` joined the shared head rule, so IL-3 sees through it too: `sudo cargo test | tail`
    /// masks cargo's exit status exactly as `cargo test | tail` does. This is the intended
    /// direction of the shared rule, pinned so it is a decision rather than a side effect.
    #[test]
    fn il3_sees_through_sudo() {
        assert!(detect_il3_violation("sudo cargo test | tail -5").is_some());
    }

    // ── Source gate: `doas`, `ionice` ────────────────────────────────────
    //
    // Measured as bypasses on the live binary 2026-09-30 (a703b36d): `doas cat build.rs` and
    // `ionice cat build.rs` were not refused by either gate. Same mechanism as `sudo`, so the same
    // fix at the same site. The option lists are keyed by wrapper NAME, which is the trap: `-n`
    // takes a value for `ionice` (priority level) and is a plain flag for `doas` (non-interactive),
    // so a list shared between them reads one of the two wrong.

    #[test]
    fn source_file_access_blocks_a_read_run_through_doas_or_ionice() {
        for cmd in [
            "doas cat src/main.rs",
            "doas -u root cat src/main.rs",
            // `-n` is a FLAG for doas: if it were taken as valued, `cat` would be swallowed as
            // its value and this read would be allowed.
            "doas -n cat src/main.rs",
            "doas -C /etc/doas.conf -u root cat src/main.rs",
            "ionice cat src/main.rs",
            // `-c` and `-n` take their value as the NEXT token for ionice: unhandled, `3` (or
            // `7`) is read as the command and the read is allowed.
            "ionice -c 3 cat src/main.rs",
            "ionice -c 2 -n 7 cat src/main.rs",
            // A glued value is one token and needs no handling.
            "ionice -c3 cat src/main.rs",
            "doas ionice -c 3 cat src/main.rs",
        ] {
            assert!(
                check_source_file_access_at_root(cmd).is_some(),
                "`{cmd}` runs `cat` on project source through a wrapper"
            );
        }
    }

    /// The over-block partners. A user may be called `cat`, so `doas -u cat ls …` must not read
    /// the option's value as the command; and a wrapper around a non-reader reads nothing.
    #[test]
    fn source_file_access_allows_doas_and_ionice_around_a_non_reader() {
        for cmd in [
            "doas ls src/main.rs",
            "doas -u cat ls src/main.rs",
            "ionice ls src/main.rs",
            "ionice -c 3 ls src/main.rs",
        ] {
            assert_eq!(
                check_source_file_access_at_root(cmd),
                None,
                "`{cmd}` runs no reader"
            );
        }
    }

    /// What a shell reader of project source reads, for the delivery of what rests on each file: the
    /// files the gate would refuse under strict, minus every path it cannot resolve.
    #[test]
    fn project_source_reads_names_the_files_a_shell_reader_reads() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        for f in ["src/a.rs", "src/b.py", "sub/c.rs", "README.md"] {
            std::fs::create_dir_all(root.join(f).parent().unwrap()).unwrap();
            std::fs::write(root.join(f), "x\n").unwrap();
        }
        let reads = |cmd: &str| -> Vec<String> {
            project_source_reads(cmd, &root, &root)
                .iter()
                .map(|p| {
                    p.strip_prefix(&root)
                        .unwrap()
                        .to_string_lossy()
                        .into_owned()
                })
                .collect()
        };
        assert_eq!(reads("sed -n '40,55p' src/a.rs"), ["src/a.rs"]);
        // Command order, no duplicates, the other commands of the call ignored.
        assert_eq!(
            reads("grep -n fn src/a.rs; sed -n 1,5p src/a.rs; echo ....; head -3 src/b.py; cat src/a.rs"),
            ["src/a.rs", "src/b.py"]
        );
        // A `cd` moves the shell for the runs after it.
        assert_eq!(reads("cd sub && cat c.rs"), ["sub/c.rs"]);
        // Not a reader, not source, not a file, not resolvable, not in the project: nothing.
        for cmd in [
            "grep -n fn src/a.rs",
            "cat README.md",
            "cat src/missing.rs",
            "cat $F.rs",
            "cd sub && cat ../src/a.rs",
            "cd \"$X\" && cat src/a.rs",
            "find . -name '*.rs' | xargs cat",
            "cat <<'EOF'\nsrc/a.rs\nEOF",
            "cat /etc/x.rs",
        ] {
            assert!(reads(cmd).is_empty(), "{cmd}: {:?}", reads(cmd));
        }
        // The shell starts where `run_command`'s `cwd` puts it.
        assert_eq!(
            project_source_reads("cat c.rs", &root, &root.join("sub")),
            [root.join("sub/c.rs")]
        );
    }

    #[test]
    fn prints_source_is_true_for_a_read_in_any_tree_and_false_for_a_write() {
        let dir = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        for root in [dir.path(), other.path()] {
            std::fs::write(root.join("a.rs"), "fn a() {}").unwrap();
            std::fs::write(root.join("a.rs.log"), "x").unwrap();
        }
        let start = dir.path();
        for cmd in [
            "sed -n 1,9p a.rs",
            "sed -n 1,9p a.rs 2>&1",
            "cat a.rs | head -300",
            "cd . && wc -l a.rs; echo ==; cat a.rs | grep -v '^//' | nl",
            "# the whole file\ncat a.rs",
            "[ -f a.rs ] && cat a.rs | tr -d x",
            "sed -n '10,$p' a.rs",
            "grep -n x a.rs; sed -n -e '/>/p' a.rs 2>/dev/null",
            "cat > note.txt <<'E'\nx\nE\ntail -5 a.rs",
            &format!("cd {} && cat a.rs", other.path().display()),
            &format!("cat {}/a.rs", other.path().display()),
        ] {
            assert!(prints_source(cmd, start), "{cmd}");
        }
        for cmd in [
            "cat > a.rs <<'E'\nx\nE",
            "cat >a.rs",
            "cat a.rs >> all.txt",
            "sed -i s/a/b/ a.rs",
            "sed -Ei.bak s/a/b/ a.rs",
            "sed --in-place s/a/b/ a.rs",
            "grep -n x a.rs",
            "cat README.md",
            "cat a.rs &> all.txt",
            "tail -n 700 a.rs.log",
            // Another command, or a log, makes the long output: its end is what matters.
            "sed -n 1,2p a.rs; python3 long.py",
            "cat a.rs | python3 -",
            "cat a.rs & seq 1 5000",
            "sed -n 1,2p a.rs; tail -n 700 a.rs.log",
            "sed -n 1,2p a.rs; git diff",
            "tail -n 700 a.rs a.rs.log",
            "sed -n 1,2p a.rs; echo \"$(python3 long.py)\"",
            "sed -n 1,2p a.rs; echo `python3 long.py`",
            "cat a.rs <(python3 long.py)",
            "cat a.rs > >(python3 long.py); head a.rs",
            // The quote of a comment hides the command on the next line.
            "cat a.rs\n# let's run it\npython3 long.py",
            "cat a.rs # it's here\npython3 long.py",
            "cat a.rs & tail -n 700 a.rs.log",
        ] {
            assert!(!prints_source(cmd, start), "{cmd}");
        }
    }

    /// Like `sudo`, both joined the shared head rule, so IL-3 sees through them too.
    #[test]
    fn il3_sees_through_doas_and_ionice() {
        assert!(detect_il3_violation("doas cargo test | tail -5").is_some());
        assert!(detect_il3_violation("ionice -c 3 cargo test | tail -5").is_some());
    }

    #[test]
    fn is_source_path_recognizes_supported_extensions() {
        assert!(is_source_path("src/main.rs"));
        assert!(is_source_path("lib.py"));
        assert!(is_source_path("index.ts"));
        assert!(is_source_path("main.go"));
        assert!(is_source_path("App.java"));
        assert!(is_source_path("Main.kt"));
        assert!(is_source_path("server.js"));
        assert!(!is_source_path("README.md"));
        assert!(!is_source_path("Cargo.toml"));
        assert!(!is_source_path("config.json"));
    }

    #[test]
    fn opening_dir_follows_the_leading_moves_and_nothing_after_them() {
        let at = |command: &str| opening_dir(command, Path::new("/p"));
        for (command, dir) in [
            ("cd .worktrees/x && cargo test", "/p/.worktrees/x"),
            ("cd .worktrees/x || exit 1; ls", "/p/.worktrees/x"),
            ("cd .worktrees/x; cd src\nls", "/p/.worktrees/x/src"),
            ("cd /q/.worktrees/x && ls", "/q/.worktrees/x"),
            ("cd '.worktrees/a b' && ls", "/p/.worktrees/a b"),
            (
                "export A=1; B=2; set -e\ncd .worktrees/x && ls",
                "/p/.worktrees/x",
            ),
            // The `cd` is not the opening, or moves only a subshell.
            ("ls", "/p"),
            (
                "git worktree add .worktrees/x && cd .worktrees/x && ls",
                "/p",
            ),
            ("rm -rf .worktrees/x; cd .worktrees/x", "/p"),
            ("A=1 cargo test; cd .worktrees/x", "/p"),
            ("cd .worktrees/x | cat", "/p"),
            ("cd .worktrees/x & ls", "/p"),
            ("cat <<'EOF'\ncd .worktrees/x\nEOF", "/p"),
        ] {
            assert_eq!(at(command).as_deref(), Some(Path::new(dir)), "{command}");
        }
        for command in ["cd \"$D\" && ls", "cd - && ls", "cd ../.. && ls"] {
            assert_eq!(at(command), None, "{command}");
        }
    }

    #[test]
    fn split_outside_quotes_no_separators() {
        let parts = split_outside_quotes("git status", &["&&", "||", ";", "|"]);
        assert_eq!(parts, vec!["git status"]);
    }
    #[test]
    fn is_one_pipeline_refuses_every_shape_an_appended_stage_would_not_read_whole() {
        for (command, want) in [
            ("grep -n \"\" @cmd_abc", true),
            ("grep x @cmd_abc | sort -u", true),
            ("grep 'a;b' @cmd_abc", true),
            ("grep \"#x\" @cmd_abc", true),
            ("grep x @cmd_abc 2>&1", true),
            ("grep -c x @cmd_abc; grep y @cmd_abc", false),
            ("grep x @cmd_abc && ls", false),
            ("grep x @cmd_abc || true", false),
            ("grep x @cmd_abc\ngrep y @cmd_abc", false),
            ("sleep 1 & grep x @cmd_abc", false),
            ("grep x @cmd_abc # note", false),
            ("grep x @cmd_abc #", false),
            ("grep -f - @cmd_abc <<EOF\nx\nEOF", false),
            ("grep x @cmd_abc |", false),
            ("grep x @cmd_abc \\", false),
            ("grep x @cmd_abc;", false),
            ("   ", false),
        ] {
            assert_eq!(is_one_pipeline(command), want, "{command:?}");
        }
    }
    #[test]
    fn producer_command_start_finds_the_last_plain_command_before_the_pipe() {
        // (prefix before the first pipe, the text the producer starts at, or None when the status
        // cannot be recorded around it).
        for (prefix, want) in [
            ("seq 1 3", Some("seq 1 3")),
            ("seq 1 3 ", Some("seq 1 3")),
            ("FOO=1 cargo test 2>&1", Some("FOO=1 cargo test 2>&1")),
            // A list before the pipe: the producer is its last command, the head stays as written.
            ("cd /tmp && seq 1 3", Some("seq 1 3")),
            ("a || b", Some("b")),
            ("a; b", Some("b")),
            ("a\nb", Some("b")),
            ("a & b", Some("b")),
            ("echo 'x;y' && seq 3", Some("seq 3")),
            // The segment could be the tail of something larger, or the wrapper would mean more.
            ("(a; b)", Some("(a; b)")),
            ("a && (b; c)", Some("(b; c)")),
            ("a; (b; (c))", Some("(b; (c))")),
            ("! (a; b)", None),
            ("time (a; b)", None),
            ("{ a; b; }", None),
            ("echo $(a; b)", None),
            ("echo `a; b`", None),
            ("seq 3 # note", None),
            ("cat <<EOF", None),
            ("echo $'a'", None),
            ("seq 3 \\", None),
            ("echo 'open", None),
            ("! seq 3", None),
            // `time` would time the producer alone where bash times the whole pipeline.
            ("time seq 3", None),
            ("time ! true", None),
            ("", None),
            ("a &&", None),
        ] {
            let want = want.map(|text| prefix.trim_end().len() - text.len());
            assert_eq!(producer_command_start(prefix), want, "{prefix:?}");
        }
    }

    /// `split_outside_quotes` models single and double quotes and backslashes only. ANSI-C quoting
    /// (`$'…'`), quotes nested inside `$(…)` or backticks, and a comment hidden behind either, all
    /// shift its quote state, so a LIST read as one pipeline and an appended pager read the last
    /// command only. Each query below was reproduced returning wrong lines by a reviewer. A trailing
    /// newline is refused too: the caller appends to its own text, and `q\n | sed` runs as two lines.
    #[test]
    fn is_one_pipeline_refuses_quoting_its_splitter_does_not_model() {
        for command in [
            r#"grep -c $'\'' @cmd_abc; grep -n "" @cmd_abc"#,
            r#"echo "$(grep -c '"' @cmd_abc)"; grep -n "" @cmd_abc"#,
            "grep -c \"`echo '\"'`\" @cmd_abc; grep -n \"\" @cmd_abc",
            r#"grep -n "$(echo '"')" @cmd_abc # x"#,
            r#"grep -n "$(echo '"')" @cmd_abc; grep -c a @cmd_abc"#,
            // Withheld though it would work: refusing every `$(`, `$'` and backtick is the price of
            // not modelling them.
            r#"grep -n "$(printf a)" @cmd_abc"#,
            "grep -n `echo a` @cmd_abc",
            r#"grep -n $'a' @cmd_abc"#,
            "grep -n '' @cmd_abc\n",
            "grep -n '' @cmd_abc \n ",
            // An unbalanced quote is a shell syntax error, and it hides every separator after it.
            "grep -n 'a @cmd_abc; grep b @cmd_abc",
        ] {
            assert!(!is_one_pipeline(command), "{command:?}");
        }
        // A LEADING newline and trailing blanks on the same line stay one pipeline.
        assert!(is_one_pipeline("\ngrep -n '' @cmd_abc  "));
    }

    #[test]
    fn split_outside_quotes_pipe() {
        let parts = split_outside_quotes("cat foo.rs | grep fn", &["&&", "||", ";", "|"]);
        assert_eq!(parts, vec!["cat foo.rs", "grep fn"]);
    }

    #[test]
    fn split_outside_quotes_ampersand() {
        let parts = split_outside_quotes("./build.sh && cat src/main.rs", &["&&", "||", ";", "|"]);
        assert_eq!(parts, vec!["./build.sh", "cat src/main.rs"]);
    }

    #[test]
    fn split_outside_quotes_ampersand_inside_double_quotes() {
        // The && inside "..." must NOT split
        let parts = split_outside_quotes(
            r#"git commit -m "fix && cat src/main.rs""#,
            &["&&", "||", ";", "|"],
        );
        assert_eq!(parts, vec![r#"git commit -m "fix && cat src/main.rs""#]);
    }

    #[test]
    fn split_outside_quotes_pipe_inside_single_quotes() {
        // The | inside '...' must NOT split
        let parts = split_outside_quotes("sed -n '1|2p' foo.rs", &["&&", "||", ";", "|"]);
        assert_eq!(parts, vec!["sed -n '1|2p' foo.rs"]);
    }

    #[test]
    fn split_outside_quotes_double_pipe_before_single_pipe() {
        // "||" must be matched as one token, not split into two "|" segments
        let parts = split_outside_quotes("cmd1 || cmd2", &["&&", "||", ";", "|"]);
        assert_eq!(parts, vec!["cmd1", "cmd2"]);
    }

    #[test]
    fn split_outside_quotes_semicolon() {
        let parts = split_outside_quotes("echo done; cat src/main.rs", &["&&", "||", ";", "|"]);
        assert_eq!(parts, vec!["echo done", "cat src/main.rs"]);
    }

    /// A newline is a separator like any other once it is in `seps`.
    /// BUG docs/issues/archive/2026-08-17-source-gate-does-not-split-on-newlines.md
    #[test]
    fn split_outside_quotes_newline() {
        let parts = split_outside_quotes("echo hi\ncat src/main.rs", &["&&", "||", ";", "|", "\n"]);
        assert_eq!(parts, vec!["echo hi", "cat src/main.rs"]);
    }

    /// And a newline inside quotes is not. This is why adding `\n` to the gate's
    /// separator list is safe without any other change: quote state is tracked
    /// character by character across the whole string, so it spans line breaks.
    #[test]
    fn split_outside_quotes_newline_inside_double_quotes() {
        let parts =
            split_outside_quotes("git commit -m \"one\ntwo\"", &["&&", "||", ";", "|", "\n"]);
        assert_eq!(parts, vec!["git commit -m \"one\ntwo\""]);
    }

    #[test]
    fn split_outside_quotes_escaped_quote() {
        // \" inside a double-quoted string must not close the string
        let parts =
            split_outside_quotes(r#"echo "say \"hi\" && bye" && ls"#, &["&&", "||", ";", "|"]);
        assert_eq!(parts.len(), 2);
        assert!(parts[0].contains("say"));
        assert_eq!(parts[1].trim(), "ls");
    }

    #[test]
    fn split_outside_quotes_empty_segments_skipped() {
        // Trailing semicolon — empty last segment is dropped
        let parts = split_outside_quotes("echo hi;", &["&&", "||", ";", "|"]);
        assert_eq!(parts, vec!["echo hi"]);
    }

    // --- quote-aware splitting ---

    #[test]
    fn git_commit_with_tail_in_message_not_blocked() {
        // "tail" and ".rs" appear inside the commit message — must NOT block
        assert!(check_source_file_access_at_root(
            r#"git commit -m "feat: tail-50 of log, output_buffer.rs, workflow.rs""#
        )
        .is_none());
    }

    #[test]
    fn git_commit_with_ampersand_and_source_in_message_not_blocked() {
        // "&&" and "cat src/main.rs" inside the quoted message — must NOT block
        assert!(check_source_file_access_at_root(
            r#"git commit -m "fix && cat src/main.rs was broken""#
        )
        .is_none());
    }

    #[test]
    fn compound_and_then_cat_blocked() {
        // cat src/main.rs is a real command after &&
        assert!(check_source_file_access_at_root("./build.sh && cat src/main.rs").is_some());
    }

    #[test]
    fn semicolon_then_cat_blocked() {
        assert!(check_source_file_access_at_root("echo done; cat src/main.rs").is_some());
    }

    #[test]
    fn or_then_tail_blocked() {
        assert!(check_source_file_access_at_root("cargo build || tail src/lib.rs").is_some());
    }

    #[test]
    fn pipe_chain_with_source_blocked() {
        // tail is the first token of its segment — blocked
        assert!(check_source_file_access_at_root("tail src/main.rs | grep error").is_some());
    }

    // ── SecurityProfile tests ───────────────────────────────────────────

    #[test]
    fn root_profile_bypasses_read_deny_list() {
        let dir = tempdir().unwrap();
        let ssh_dir = dir.path().join(".ssh");
        std::fs::create_dir_all(&ssh_dir).unwrap();
        let key_file = ssh_dir.join("id_rsa");
        std::fs::write(&key_file, "secret").unwrap();

        let config = PathSecurityConfig {
            profile: SecurityProfile::Root,
            ..PathSecurityConfig::default()
        };

        let result = validate_read_path(key_file.to_str().unwrap(), Some(dir.path()), &config);
        assert!(result.is_ok(), "root profile should bypass read deny-list");
    }

    #[test]
    #[serial_test::serial]
    fn root_profile_bypasses_write_boundary() {
        let dir = tempdir().unwrap();
        let outside = dir.path().join("outside_project");
        std::fs::create_dir_all(&outside).unwrap();
        let target = outside.join("file.txt");

        let project_root = dir.path().join("project");
        std::fs::create_dir_all(&project_root).unwrap();

        let config = PathSecurityConfig {
            profile: SecurityProfile::Root,
            ..PathSecurityConfig::default()
        };

        let result = validate_write_path(
            target.to_str().unwrap(),
            &project_root,
            &config,
            &default_session_roots(),
        );
        assert!(result.is_ok(), "root profile should bypass write boundary");
    }

    #[test]
    #[serial_test::serial]
    fn validate_write_path_outside_root_names_the_ack_handle() {
        let dir = tempdir().unwrap();
        // Use /var — outside both the project root and /tmp, so the boundary check
        // fires and the error message must name the @ack_* handle.
        let target = "/var/outside_ce_test_ack_handle_hint.rs";
        let result = validate_write_path(
            target,
            dir.path(),
            &default_config(),
            &default_session_roots(),
        );
        let err = result.unwrap_err().to_string();
        assert!(
            err.contains("re-run the call with that handle"),
            "error should say to replay the @ack_* handle: {err}"
        );
    }

    #[test]
    #[serial_test::serial]
    fn validate_write_path_allows_session_approved_root() {
        let dir = tempdir().unwrap();
        let other = tempdir().unwrap();
        let session_roots = vec![other.path().to_path_buf()];
        let target = other.path().join("file.txt");
        let result = validate_write_path(
            target.to_str().unwrap(),
            dir.path(),
            &default_config(),
            &session_roots,
        );
        assert!(
            result.is_ok(),
            "approved root should allow writes: {:?}",
            result
        );
    }

    #[test]
    #[serial_test::serial]
    fn validate_write_path_session_root_still_respects_deny_list() {
        let dir = tempdir().unwrap();
        let home = crate::platform::home_dir().unwrap();
        let ssh = home.join(".ssh");
        // Even if someone manages to sneak ~/.ssh into session_roots, deny-list wins
        let session_roots = vec![ssh.clone()];
        let target = ssh.join("authorized_keys");
        // `is_err()` would also pass for `OutsideRoot`, which is a different refusal: assert
        // the deny-list one.
        let decision = classify_write_path(
            target.to_str().unwrap(),
            dir.path(),
            &default_config(),
            &session_roots,
        );
        assert!(
            matches!(&decision, WritePathDecision::Denied(m) if m.contains("protected location")),
            "deny-list must win over session roots, got: {decision:?}"
        );
    }

    #[test]
    fn root_profile_bypasses_dangerous_command_check() {
        let config = PathSecurityConfig {
            profile: SecurityProfile::Root,
            ..PathSecurityConfig::default()
        };

        let result = is_dangerous_command("rm -rf /", &config);
        assert!(
            result.is_none(),
            "root profile should skip dangerous command check"
        );
    }

    #[test]
    fn default_profile_still_enforces_all_gates() {
        let config = PathSecurityConfig::default();
        assert_eq!(config.profile, SecurityProfile::Default);

        let result = is_dangerous_command("rm -rf /", &config);
        assert!(result.is_some());
    }
    #[test]
    fn is_identifier_pattern_accepts_single() {
        assert!(is_identifier_pattern("WriteMemory"));
        assert!(is_identifier_pattern("snake_case"));
        assert!(is_identifier_pattern("_private"));
        assert!(is_identifier_pattern("CamelCase123"));
    }

    #[test]
    fn is_identifier_pattern_accepts_pipe_alternation() {
        assert!(is_identifier_pattern("WriteMemory|ReadMemory|ListMemories"));
    }

    // ── Approve write validation ──────────────────────────────────────────

    #[test]
    fn validate_approve_path_accepts_normal_directory() {
        let dir = tempdir().unwrap();
        let target = dir.path().join("other");
        std::fs::create_dir_all(&target).unwrap();
        let result = validate_approve_path(target.to_str().unwrap(), dir.path(), &default_config());
        assert!(
            result.is_ok(),
            "normal directory should be approved: {:?}",
            result
        );
    }

    #[cfg_attr(
        target_os = "windows",
        ignore = "/ is not the Windows filesystem root; needs platform-specific drive-root rejection logic. See docs/issues/archive/2026-05-24-ci-windows-test-portability-rot.md"
    )]
    #[test]
    fn validate_approve_path_rejects_filesystem_root() {
        let dir = tempdir().unwrap();
        let result = validate_approve_path("/", dir.path(), &default_config());
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("too broad"));
    }

    #[test]
    fn validate_approve_path_rejects_home_directory() {
        let dir = tempdir().unwrap();
        let home = home_dir().unwrap();
        let result = validate_approve_path(home.to_str().unwrap(), dir.path(), &default_config());
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("too broad"));
    }

    /// Approving `/home` used to be accepted (`F8a` in
    /// `docs/issues/archive/2026-10-17-a-write-directly-in-home-has-no-working-approve-write-remedy.md`):
    /// only `/` and `$HOME` itself were refused, so a directory CONTAINING the home passed, and a
    /// session root over it admitted `~/.bashrc` and every other non-denied file in the home.
    #[test]
    fn validate_approve_path_rejects_every_ancestor_of_the_home_directory() {
        let dir = tempdir().unwrap();
        let home = std::fs::canonicalize(home_dir().unwrap()).unwrap();
        for ancestor in home.ancestors().skip(1) {
            let result =
                validate_approve_path(ancestor.to_str().unwrap(), dir.path(), &default_config());
            assert!(
                result
                    .as_ref()
                    .is_err_and(|e| e.to_string().contains("too broad")),
                "{ancestor:?} contains the home directory {home:?} and must be refused, got: {result:?}"
            );
        }
    }

    /// `base/a/b/home` is the home: `base/a` and `base/a/b` contain it and are refused, `base/a/other`
    /// does not and is accepted, and so is a subdirectory of the home (the normal thing to approve).
    #[test]
    fn approve_refuses_a_directory_that_contains_a_home_and_accepts_one_that_does_not() {
        let scratch = tempdir().unwrap();
        let base = canonical_base(scratch.path());
        let home = base.join("a/b/home");
        std::fs::create_dir_all(home.join("projects")).unwrap();
        std::fs::create_dir_all(base.join("a/other")).unwrap();
        let homes = [home.clone()];
        let approve = |p: &Path| validate_approve_path_in(p.to_str().unwrap(), &base, &homes);
        for refused in [base.join("a"), base.join("a/b"), home.clone()] {
            let result = approve(&refused);
            assert!(
                result
                    .as_ref()
                    .is_err_and(|e| e.to_string().contains("too broad")),
                "{refused:?} is or contains the home and must be refused, got: {result:?}"
            );
        }
        for accepted in [base.join("a/other"), home.join("projects")] {
            let result = approve(&accepted);
            assert!(
                result.is_ok(),
                "{accepted:?} does not contain the home and must be accepted, got: {result:?}"
            );
        }
    }

    #[test]
    fn approve_refuses_a_directory_above_either_of_two_homes() {
        let scratch = tempdir().unwrap();
        let base = canonical_base(scratch.path());
        let (first, second) = (base.join("x/first"), base.join("y/z/second"));
        std::fs::create_dir_all(&first).unwrap();
        std::fs::create_dir_all(&second).unwrap();
        let homes = [first, second];
        for refused in [base.join("x"), base.join("y"), base.join("y/z")] {
            let result = validate_approve_path_in(refused.to_str().unwrap(), &base, &homes);
            assert!(
                result
                    .as_ref()
                    .is_err_and(|e| e.to_string().contains("too broad")),
                "{refused:?} contains a protected home and must be refused, got: {result:?}"
            );
        }
    }

    #[test]
    fn approve_refuses_the_filesystem_root_with_no_home_at_all() {
        let scratch = tempdir().unwrap();
        let result = validate_approve_path_in("/", scratch.path(), &[]);
        assert!(
            result
                .as_ref()
                .is_err_and(|e| e.to_string().contains("too broad")),
            "the filesystem root must be refused even when no home is known, got: {result:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn approve_sees_a_missing_home_behind_a_symlinked_ancestor() {
        // The home does not exist, and its parent is reached through a symlink: a literal
        // comparison would never see `real` as containing it.
        let scratch = tempdir().unwrap();
        let (real, link) = real_and_link(scratch.path());
        let missing_home = link.join("home");
        assert!(
            !real.join("home").exists(),
            "fixture: the home must not exist"
        );
        let result = validate_approve_path_in(
            real.to_str().unwrap(),
            scratch.path(),
            std::slice::from_ref(&missing_home),
        );
        assert!(
            result
                .as_ref()
                .is_err_and(|e| e.to_string().contains("too broad")),
            "{real:?} contains the home behind the link and must be refused, got: {result:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn approve_sees_a_missing_directory_behind_a_symlink_that_contains_the_home() {
        // `link/newdir` does not exist and is spelled through the link; the home is below the REAL
        // spelling of it. The approved directory is only known to contain the home once its
        // existing ancestor is resolved.
        let scratch = tempdir().unwrap();
        let (real, link) = real_and_link(scratch.path());
        let home = std::fs::canonicalize(&real).unwrap().join("newdir/home");
        let result = validate_approve_path_in(
            link.join("newdir").to_str().unwrap(),
            scratch.path(),
            std::slice::from_ref(&home),
        );
        assert!(
            result
                .as_ref()
                .is_err_and(|e| e.to_string().contains("too broad")),
            "a missing directory that contains the home must be refused, got: {result:?}"
        );
    }

    #[test]
    fn approve_still_refuses_a_deny_listed_directory_under_an_injected_home() {
        let scratch = tempdir().unwrap();
        let base = canonical_base(scratch.path());
        let home = base.join("home");
        std::fs::create_dir_all(home.join(".ssh")).unwrap();
        let result = validate_approve_path_in(
            home.join(".ssh").to_str().unwrap(),
            &base,
            std::slice::from_ref(&home),
        );
        assert!(
            result
                .as_ref()
                .is_err_and(|e| e.to_string().contains("protected location")),
            "the deny list must hold for an injected home, got: {result:?}"
        );
    }

    // ── review follow-up: `..` through a directory that does not exist yet, files as roots ───────
    //
    // Approving `zz/../../..` was accepted while `zz` did not exist: `best_effort_canonicalize`
    // keeps a literal `..` when a component is missing, and `too_broad` compares components, so the
    // spelling never looked like an ancestor of the home. The stored session root was re-resolved
    // on every call, so once `zz` existed it collapsed to the home itself
    // (`docs/issues/2026-10-17-approve-write-accepts-an-unresolved-dotdot-that-collapses-onto-the-home.md`).

    #[test]
    fn approve_refuses_an_unresolved_dotdot() {
        let scratch = tempdir().unwrap();
        let base = canonical_base(scratch.path());
        let home = base.join("a/home");
        std::fs::create_dir_all(&home).unwrap();
        // `base/zz` does not exist, so the literal spelling is not an ancestor of the home; with
        // `zz` created it is `base/a`, which contains it.
        // `Path::join` onto a verbatim base (Windows `canonical_base`) collapses a `..`, so the
        // product would never see it: spell the path by hand to keep the `..` in the input.
        let spelled = PathBuf::from(format!(
            "{0}{1}zz{1}..{1}a",
            base.display(),
            std::path::MAIN_SEPARATOR
        ));
        let result = validate_approve_path_in(spelled.to_str().unwrap(), &base, &[home]);
        assert!(
            result
                .as_ref()
                .is_err_and(|e| e.to_string().contains("'..'")),
            "an unresolved `..` must be refused by name, got: {result:?}"
        );
    }

    #[test]
    fn approve_refuses_an_existing_file() {
        let scratch = tempdir().unwrap();
        let base = canonical_base(scratch.path());
        let home = base.join("home");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(home.join(".bashrc"), "x").unwrap();
        let result = validate_approve_path_in(
            home.join(".bashrc").to_str().unwrap(),
            &base,
            std::slice::from_ref(&home),
        );
        assert!(
            result
                .as_ref()
                .is_err_and(|e| e.to_string().contains("not a directory")),
            "a file is not a directory to approve, got: {result:?}"
        );
    }

    #[test]
    fn a_session_root_spelled_with_dotdot_adds_no_root() {
        let scratch = tempdir().unwrap();
        let base = canonical_base(scratch.path());
        let home = base.join("a/home");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(base.join("zz")).unwrap(); // the `..` now collapses onto `base/a`
        let project = tempdir().unwrap();
        let env = env_of(&base.join("no-temp"), Some(&home), None);
        let target = home.join(".bashrc");
        let decision = classify_write_path_in(
            target.to_str().unwrap(),
            project.path(),
            &default_config(),
            // Spelled by hand: `join` onto a verbatim base would collapse the `..` on Windows.
            &[PathBuf::from(format!(
                "{0}{1}zz{1}..{1}a",
                base.display(),
                std::path::MAIN_SEPARATOR
            ))],
            &env,
        );
        assert!(
            matches!(&decision, WritePathDecision::OutsideRoot { .. }),
            "a root that is only a home once its `..` collapses must not admit it, got: {decision:?}"
        );
    }

    #[test]
    fn a_session_root_spelled_with_dotdot_adds_no_root_even_when_it_is_narrow() {
        // Approval refuses a `..`, so a stored root carrying one did not come from approval. It is
        // skipped whatever it collapses to: a stricter rule than "skip it only if it is broad", and
        // one that cannot widen anything.
        let scratch = tempdir().unwrap();
        let base = canonical_base(scratch.path());
        std::fs::create_dir_all(base.join("zz")).unwrap();
        std::fs::create_dir_all(base.join("ok")).unwrap();
        let project = tempdir().unwrap();
        let env = env_of(&base.join("no-temp"), None, None);
        let target = base.join("ok/x.txt");
        let decision = classify_write_path_in(
            target.to_str().unwrap(),
            project.path(),
            &default_config(),
            // Spelled by hand: `join` onto a verbatim base would collapse the `..` on Windows.
            &[PathBuf::from(format!(
                "{0}{1}zz{1}..{1}ok",
                base.display(),
                std::path::MAIN_SEPARATOR
            ))],
            &env,
        );
        assert!(
            matches!(&decision, WritePathDecision::OutsideRoot { .. }),
            "a root spelled with `..` must be skipped even when it is narrow, got: {decision:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_session_root_that_became_a_link_to_the_home_adds_no_root() {
        let scratch = tempdir().unwrap();
        let base = canonical_base(scratch.path());
        let home = base.join("home");
        std::fs::create_dir_all(&home).unwrap();
        // Approved while `lnk` was an ordinary (or missing) directory; later it points at the home.
        std::os::unix::fs::symlink(&home, base.join("lnk")).unwrap();
        let project = tempdir().unwrap();
        let env = env_of(&base.join("no-temp"), Some(&home), None);
        let target = home.join(".bashrc");
        let decision = classify_write_path_in(
            target.to_str().unwrap(),
            project.path(),
            &default_config(),
            &[base.join("lnk")],
            &env,
        );
        assert!(
            matches!(&decision, WritePathDecision::OutsideRoot { .. }),
            "a session root that now resolves onto the home must not admit it, got: {decision:?}"
        );
    }

    #[test]
    fn a_session_root_never_admits_a_file_that_is_the_root_itself() {
        // An approval of `~/.newrc` takes a directory that does not exist yet; creating a FILE of that
        // name is not what was approved, and `~/.newrc` is a file directly in the home.
        let scratch = tempdir().unwrap();
        let base = canonical_base(scratch.path());
        let home = base.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let root = home.join(".newrc");
        let project = tempdir().unwrap();
        let env = env_of(&base.join("no-temp"), Some(&home), None);
        let itself = classify_write_path_in(
            root.to_str().unwrap(),
            project.path(),
            &default_config(),
            std::slice::from_ref(&root),
            &env,
        );
        assert!(
            matches!(&itself, WritePathDecision::OutsideRoot { .. }),
            "the root itself is not a file inside it, got: {itself:?}"
        );
        let below = root.join("x.txt");
        let inside = classify_write_path_in(
            below.to_str().unwrap(),
            project.path(),
            &default_config(),
            std::slice::from_ref(&root),
            &env,
        );
        assert!(
            matches!(&inside, WritePathDecision::Allowed(_)),
            "a file inside the approved directory stays writable, got: {inside:?}"
        );
    }

    #[test]
    fn an_absolute_extra_write_root_with_dotdot_admits_nothing() {
        let scratch = tempdir().unwrap();
        let base = canonical_base(scratch.path());
        std::fs::create_dir_all(base.join("work")).unwrap();
        let project = tempdir().unwrap();
        // `<base>/work/..` is `<base>`: the spelling hides how wide the root is.
        // Spelled by hand: `join` onto a verbatim base would collapse the `..` on Windows.
        let spelled = PathBuf::from(format!(
            "{0}{1}work{1}..",
            base.display(),
            std::path::MAIN_SEPARATOR
        ));
        let target = base.join("elsewhere.txt");
        let decision = classify_write_path_in(
            target.to_str().unwrap(),
            project.path(),
            &extra_roots_config(&[spelled.to_str().unwrap()]),
            &[],
            &env_of(&base.join("no-temp"), None, None),
        );
        assert!(
            matches!(&decision, WritePathDecision::OutsideRoot { .. }),
            "an extra root spelled with `..` must be skipped, got: {decision:?}"
        );
    }

    #[test]
    fn validate_approve_path_rejects_denied_path() {
        let dir = tempdir().unwrap();
        let home = home_dir().unwrap();
        let ssh = home.join(".ssh");
        let result = validate_approve_path(ssh.to_str().unwrap(), dir.path(), &default_config());
        assert!(result.is_err());
        assert!(result
            .unwrap_err()
            .to_string()
            .contains("protected location"));
    }

    #[test]
    fn validate_approve_path_resolves_relative_path() {
        let dir = tempdir().unwrap();
        let result = validate_approve_path("subdir", dir.path(), &default_config());
        // subdir doesn't need to exist — best_effort_canonicalize handles it
        assert!(result.is_ok());
        let resolved = result.unwrap();
        assert!(resolved.ends_with("subdir"));
    }

    #[test]
    fn validate_approve_path_rejects_null_byte() {
        let dir = tempdir().unwrap();
        let result = validate_approve_path("sub\0dir", dir.path(), &default_config());
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("null bytes"));
    }

    #[test]
    fn is_identifier_pattern_rejects_regex_and_empty() {
        assert!(!is_identifier_pattern(""));
        assert!(!is_identifier_pattern("foo.*bar"));
        assert!(!is_identifier_pattern("^start"));
        assert!(!is_identifier_pattern("foo(bar)"));
        assert!(!is_identifier_pattern("foo[0-9]"));
        assert!(!is_identifier_pattern("||")); // empty parts
    }

    // -----------------------------------------------------------------
    // IL3 detection — server-side enforcement of "no piping live output
    // to log-trimmers". Mirrors codescout-companion/hooks/il3-deny-hook.test.sh.
    // -----------------------------------------------------------------

    #[test]
    fn il3_blocks_cargo_test_pipe_grep() {
        let hint = detect_il3_violation("cargo test | grep FAILED").expect("should block");
        assert!(hint.contains("IL3 violation"));
        assert!(hint.contains("cargo test"));
    }

    /// A leading `NAME=value` is an ASSIGNMENT, not the command, and a wrapper (`env`,
    /// `timeout 60`, `nice -n 5`, ...) runs the command it names. Measured 2026-09-24: each of
    /// `FOO=1 cargo`, `env cargo`, `timeout 60 cargo` and `nice cargo` piped to `head` was
    /// ALLOWED while bare `cargo` was refused — the head was read as `FOO=1`/`env`/..., fell to
    /// "ambiguous -> bounded", and the pipe masked cargo's exit status, the harm IL-3 exists
    /// for. docs/issues/archive/2026-09-24-il3-unbounded-pipe-block-is-bypassed-by-a-leading-env-assignment.md
    #[test]
    fn il3_sees_the_producer_behind_assignments_and_wrappers() {
        for cmd in [
            "FOO=1 cargo test | grep FAILED",
            "CARGO_TARGET_DIR=/tmp/t RUST_LOG=debug cargo test --lib 2>&1 | grep FAILED",
            "env cargo test | grep FAILED",
            "env FOO=1 cargo test | grep FAILED",
            "timeout 60 cargo test | grep FAILED",
            "timeout -k 5 60 cargo test | grep FAILED",
            "nice -n 5 cargo test | grep FAILED",
            "nohup cargo test | grep FAILED",
            "time cargo test | grep FAILED",
        ] {
            assert!(detect_il3_violation(cmd).is_some(), "must block: {cmd}");
        }
    }

    /// The two ways that fix could over-reach, each pinned.
    ///
    /// * A BOUNDED producer behind an assignment stays allowed — a fix that refused every
    ///   assignment-prefixed pipe would pass the test above.
    /// * POSITIONAL logic still reads the producer's own arguments: the `git` branch takes
    ///   `tokens[1]` as the subcommand, so a fix that only moved `head` would read `git` as
    ///   git's subcommand and refuse `rev-parse`, which prints one line. Load-bearing: only the
    ///   SLICED token list passes this.
    #[test]
    fn il3_skipping_a_prefix_keeps_bounded_producers_bounded() {
        for cmd in [
            "FOO=1 ls | head -3",
            "env ls | head -3",
            "FOO=1 git rev-parse HEAD | head -1",
            "timeout 60 git rev-parse HEAD | head -1",
        ] {
            assert!(detect_il3_violation(cmd).is_none(), "must allow: {cmd}");
        }
    }

    /// The prefixes `producer_index` gained beyond the assignment/wrapper set pinned by
    /// `il3_sees_the_producer_behind_assignments_and_wrappers`: value-taking options, `env -`,
    /// `stdbuf`, and grouping — the last shared with the source gate.
    #[test]
    fn il3_sees_through_valued_options_stdbuf_and_grouping() {
        for cmd in [
            "env -i PATH=/usr/bin cargo test | tail",
            "env -u HOME cargo test | tail",
            // Load-bearing: a bare `-` is env's "empty environment" option. Read as the
            // end of the options, it becomes the head and the pipe is waved through.
            "env - cargo test | tail",
            "time -p cargo build | tail",
            "timeout -s KILL 60 cargo test | tail",
            "stdbuf -oL cargo test | grep FAIL",
            "stdbuf -o L cargo test | grep FAIL",
            "( cargo test ) | tail",
            "(cargo test) | tail",
        ] {
            assert!(detect_il3_violation(cmd).is_some(), "must block: `{cmd}`");
        }
    }

    // Review findings: `if`/`while`/`until` were missing from the keyword set (the realistic
    // shape masks cargo's exit status inside a conditional); a one-word group `(pytest)` left the
    // head as `pytest)`; `env -S`'s value IS the command; GNU `time -f/-o` take a value; and several
    // `takes_value` entries had no test at all.
    #[test]
    fn il3_sees_through_conditionals_one_word_groups_and_every_valued_option() {
        for cmd in [
            "if cargo test | tail -5; then :; fi",
            "while cargo test | tail -1; do :; done",
            "until cargo test | tail -1; do :; done",
            "(pytest) | tail",
            "env -S cargo test | tail",
            "time -f %e cargo test | tail",
            "env -C /tmp cargo test | tail",
            "env --unset HOME cargo test | tail",
            "timeout --signal KILL 60 cargo test | tail",
            "timeout --kill-after 5 60 cargo test | tail",
            "stdbuf -e L cargo test | tail",
            "stdbuf --output L cargo test | tail",
        ] {
            assert!(detect_il3_violation(cmd).is_some(), "must block: `{cmd}`");
        }
    }

    /// Over-reach controls beyond `il3_skipping_a_prefix_keeps_bounded_producers_bounded`:
    /// a limiter flag on the producer is still read after the prefix is skipped.
    #[test]
    fn il3_prefix_skipping_still_reads_the_producers_limiter() {
        for cmd in [
            "LC_ALL=C git status --short | head",
            "timeout 5 git log -3 | head",
            "stdbuf -oL git log -3 | head",
        ] {
            assert!(detect_il3_violation(cmd).is_none(), "must allow: `{cmd}`");
        }
    }

    #[test]
    fn il3_allows_buffer_op_grep_cmd_sort() {
        assert!(detect_il3_violation("grep -c EnterWorktree @cmd_3b8e6cc5 | sort -u").is_none());
    }

    #[test]
    fn il3_allows_buffer_op_cat_bg_head() {
        assert!(detect_il3_violation("cat @bg_abc123 | head -50").is_none());
    }

    #[test]
    fn il3_allows_buffer_op_grep_tool_sort() {
        assert!(detect_il3_violation("grep error @tool_xyz | sort").is_none());
    }

    #[test]
    fn il3_allows_buffer_op_file_ref() {
        assert!(detect_il3_violation("grep TODO @file_abc | wc -l").is_none());
    }

    #[test]
    fn il3_allows_no_pipe() {
        assert!(detect_il3_violation("cargo test").is_none());
    }

    #[test]
    fn il3_allows_pipe_to_jq() {
        assert!(detect_il3_violation("cargo metadata | jq .packages").is_none());
    }

    #[test]
    fn il3_blocks_when_ref_only_on_rhs() {
        let hint = detect_il3_violation("cargo test | grep FAIL @cmd_abc").expect("should block");
        assert!(hint.contains("IL3 violation"));
    }

    #[test]
    fn il3_allows_grep_single_file_pipe_sort() {
        // Bounded LHS — single file arg, no recursive flag. Allowed per
        // docs/issues/archive/2026-05-18-il3-overtriggers-bounded-lhs.md.
        assert!(detect_il3_violation("grep -oE 'pat' src/lib.rs | sort -u").is_none());
    }

    // -----------------------------------------------------------------
    // git: bounded when the command carries an explicit output limiter.
    // GF-1/GF-2 in docs/trackers/archive/2026-08-16-iron-law-gate-firing-audit.md —
    // `git` sat on UNBOUNDED_PREFIXES unconditionally, and 47 of 94 measured
    // `git` IL3 refusals carried one of these tokens.
    // -----------------------------------------------------------------

    #[test]
    fn il3_allows_git_log_with_explicit_count() {
        // `-3` bounds the commit count. The single most common refused shape.
        assert!(detect_il3_violation("git log --oneline -3 | head -20").is_none());
    }

    #[test]
    fn il3_allows_git_log_with_dash_n_count() {
        assert!(detect_il3_violation("git log -n 5 | tail -20").is_none());
    }

    #[test]
    fn il3_allows_git_branch_show_current() {
        // One value by construction.
        assert!(detect_il3_violation("git branch --show-current | head -1").is_none());
    }

    #[test]
    fn il3_allows_git_status_porcelain() {
        // Bounded by the working tree, not by history.
        assert!(detect_il3_violation("git status --short | head -30").is_none());
        assert!(detect_il3_violation("git status --porcelain | grep foo").is_none());
    }

    #[test]
    fn il3_limiter_matches_gits_attached_value_spellings() {
        // git spells each of these limiters two ways. The gate used to compare
        // WHOLE TOKENS, so the attached form matched nothing in the table and a
        // genuinely bounded command was refused — while the refusal text
        // recommended `git log -3`, which is the same bound spelled the other
        // documented way. `--max-count=` was the sole attached form handled,
        // via a hard-coded prefix test.
        for cmd in [
            "git status --porcelain=v1 | head -5",
            "git status --porcelain=v2 | head -3",
            "git show --stat=200 HEAD | head -3",
            "git log --max-count=3 | head -5",
            "git log -n5 | head -3",
        ] {
            assert!(
                detect_il3_violation(cmd).is_none(),
                "attached-value limiter must read as bounded: {cmd}"
            );
        }

        // The bare spellings each of those is equivalent to, so a regression
        // that breaks the `=` split cannot hide behind the new cases alone.
        for cmd in [
            "git status --porcelain | head -5",
            "git show --stat HEAD | head -3",
            "git log --max-count 3 | head -5",
            "git log -n 5 | head -3",
            "git log -3 | head -3",
        ] {
            assert!(
                detect_il3_violation(cmd).is_none(),
                "bare limiter must still read as bounded: {cmd}"
            );
        }

        // The other half of the pair, and the reason the assertions above are
        // worth anything: every one of them would ALSO pass in a world where
        // the gate simply stopped inspecting `git`. These fail in that world.
        // `--oneline` stays a non-limiter (it bounds width, not line count),
        // and splitting on `=` must not admit any flag that merely carries a
        // value — `--pretty=format:%h` formats output without limiting it.
        assert!(detect_il3_violation("git log | head -3").is_some());
        assert!(detect_il3_violation("git log --oneline | head -3").is_some());
        assert!(detect_il3_violation("git log --pretty=format:%h | head -3").is_some());
    }

    #[test]
    fn il3_allows_git_show_stat() {
        // A diffstat for one commit, not a diff body.
        assert!(detect_il3_violation("git show --stat --oneline abc1234 | head -20").is_none());
    }

    #[test]
    fn il3_blocks_bare_git_log() {
        // No limiter: `git log` emits the entire history.
        let hint = detect_il3_violation("git log | head -40").expect("should block");
        assert!(hint.contains("IL3 violation"));
    }

    #[test]
    fn il3_blocks_git_oneline_without_a_count() {
        // `--oneline` bounds line WIDTH, not line COUNT — `git log --oneline`
        // still emits one line per commit for every commit. It is the most
        // tempting false entry on the bounding list (25 of the 94 measured
        // refusals carried it), and admitting it would make the gate wrong.
        let hint = detect_il3_violation("git log --oneline | head -40").expect("should block");
        assert!(hint.contains("IL3 violation"));
    }

    #[test]
    fn il3_blocks_git_diff_without_a_limiter() {
        // A single-file diff is still an arbitrarily large diff body.
        assert!(detect_il3_violation("git diff -- src/lib.rs | tail -50").is_some());
    }

    #[test]
    fn il3_does_not_read_the_limiter_from_the_trimmer() {
        // The limiter must be found on the LHS. `head -20` on the RHS is the
        // trimmer's own count and must not bound the producer — the exact
        // contamination that inflated the first measurement of this defect.
        let hint = detect_il3_violation("git log --oneline | head -20").expect("should block");
        assert!(hint.contains("IL3 violation"));
    }

    #[test]
    fn il3_blocks_grep_recursive() {
        let hint = detect_il3_violation("grep -r FAILED src/ | head").expect("should block");
        assert!(hint.contains("IL3 violation"));
    }

    #[test]
    fn il3_blocks_grep_long_recursive() {
        assert!(detect_il3_violation("grep --recursive pat src/ | sort").is_some());
    }

    #[test]
    fn il3_blocks_find_no_maxdepth() {
        assert!(detect_il3_violation("find / -name '*.rs' | head").is_some());
    }

    #[test]
    fn il3_allows_find_with_maxdepth() {
        assert!(detect_il3_violation("find . -maxdepth 2 -name '*.rs' | head").is_none());
    }

    #[test]
    fn il3_allows_cat_pipe_grep() {
        // Single-file cat is bounded. Was over-blocked before the
        // 2026-05-18 bounded-LHS fix.
        assert!(detect_il3_violation("cat items.txt | grep apple").is_none());
    }

    #[test]
    fn il3_allows_ls_pipe_head() {
        assert!(detect_il3_violation("ls /some/dir | head -20").is_none());
    }

    #[test]
    fn il3_allows_awk_file_pipe_sort() {
        assert!(detect_il3_violation("awk '{print $1}' file.log | sort -u").is_none());
    }

    #[test]
    fn il3_allows_sed_file_pipe_head() {
        assert!(detect_il3_violation("sed 's/foo/bar/' file.txt | head").is_none());
    }

    #[test]
    fn il3_blocks_rg_pipe_head() {
        // rg defaults to recursive — treated as unbounded.
        assert!(detect_il3_violation("rg pattern | head").is_some());
    }

    #[test]
    fn il3_friction_repro_allowed() {
        let cmd = r#"grep -oE "\"cwd\":\"[^\"]*\"" @cmd_3b8e6cc5 | sort -u"#;
        assert!(detect_il3_violation(cmd).is_none());
    }

    #[test]
    fn il3_allows_a_pipe_that_only_appears_inside_a_heredoc_body() {
        // The real block: a commit message DESCRIBING a piping mistake tripped the
        // gate. The heredoc is single-quoted, so the shell does not even expand it —
        // the `| tail -1` below is prose.
        let cmd = r#"git commit -F - <<'EOF'
Five errors this session, one shape: pgrep | tail -1 picked an orphan, and
ls | wc -l counted sidecars.
EOF"#;
        assert!(
            detect_il3_violation(cmd).is_none(),
            "a pipe inside a heredoc body is data, not syntax"
        );
    }

    #[test]
    fn il3_still_blocks_a_real_pipe_on_the_line_that_opens_a_heredoc() {
        // Stripping bodies must not blind the gate to the command itself. Only the
        // body and its terminator are dropped; the opener line stays.
        let cmd = "cargo test | grep FAILED <<'EOF'\nnot a pipe here\nEOF";
        assert!(detect_il3_violation(cmd).is_some());
    }

    #[test]
    fn il3_treats_a_here_string_as_having_no_body() {
        // `<<<` takes no body, so nothing after it may be swallowed as one.
        let cmd = "cargo test <<< word\ncargo build | grep warning";
        assert!(
            detect_il3_violation(cmd).is_some(),
            "the second line's pipe must still be seen"
        );
    }

    /// Sibling of the source gate's newline gap, in the pipe gate: `pipeline_segments`
    /// splits on `&&`, `||` and `;` but not on a newline, so a multi-line command is one
    /// segment and the pipe's real LHS is not the segment's first token.
    /// BUG docs/issues/archive/2026-08-17-source-gate-does-not-split-on-newlines.md
    #[test]
    fn il3_detects_a_piped_unbounded_command_on_a_later_line() {
        let cmd = "echo hi\ncargo test | grep FAILED";
        assert!(
            detect_il3_violation(cmd).is_some(),
            "a piped cargo test on the second line is still a piped cargo test"
        );
    }

    /// The matching false-positive guard: a newline inside quotes must not become a
    /// segment boundary here either.
    #[test]
    fn il3_does_not_split_a_newline_inside_a_quoted_argument() {
        let cmd = "git commit -m \"line one\ncargo test | grep FAILED\"";
        assert!(
            detect_il3_violation(cmd).is_none(),
            "a pipeline described inside a quoted message is data, not syntax"
        );
    }

    #[test]
    fn il3_analyses_each_semicolon_separated_command_on_its_own() {
        // The second real block. Flat splitting made the left-hand side of the first
        // pipe read as `git status --short; ls docs/*.md`, i.e. "starts with git", so
        // an unrelated later segment supplied the trimmer. Neither is piped to the
        // other, and the only piping segment here has a bounded LHS.
        let cmd = "git status --short; ls docs/issues/*.md | wc -l";
        assert!(detect_il3_violation(cmd).is_none());

        // A violation in a LATER segment is still caught — the split must not become
        // a way to smuggle one past the gate.
        let blocked = detect_il3_violation("ls src; cargo test | grep FAILED")
            .expect("a real violation in a later segment must still block");
        assert!(
            blocked.contains("cargo test"),
            "the hint must name the offending segment, not the whole chain: {blocked}"
        );
    }

    #[test]
    fn il3_segment_split_does_not_confuse_redirection_or_a_lone_pipe() {
        // `2>&1` must not read as the `&&` separator...
        assert!(detect_il3_violation("cargo test 2>&1 | grep FAILED").is_some());
        // ...and `||` is a separator while a single `|` is a pipe.
        assert!(detect_il3_violation("false || cargo test | grep FAILED").is_some());
        assert!(detect_il3_violation("cargo build && ls | head -3").is_none());
    }

    /// The false positive: a `|` inside a quoted argument is data, not a pipe.
    ///
    /// `git log --grep='fix|head foo'` has no pipeline at all — git receives
    /// `fix|head foo` as one pattern. The naive `split('|')` manufactured the stage
    /// `head foo'`, whose head token reads as a trimmer, and blocked the command.
    /// The hint it printed was itself unusable: `run_command("git log --grep='fix")`
    /// carries an unterminated quote.
    #[test]
    fn il3_allows_a_quoted_pipe_inside_an_argument() {
        assert!(
            detect_il3_violation("git log --grep='fix|head foo' --oneline -3").is_none(),
            "a `|` inside a quoted argument is not a pipe"
        );
        // Double quotes too, and with the trimmer name adjacent to the quote.
        assert!(detect_il3_violation(r#"git log --grep="a|head" -3"#).is_none());
        // A quoted pipe on a command that ALSO has a real pipe must still block --
        // the fix must not turn quote-awareness into a blanket exemption.
        assert!(
            detect_il3_violation("git log --grep='a|head' | head -3").is_some(),
            "a real pipe still violates even when a quoted one precedes it"
        );
    }

    /// Pins the invariant `il3_offending_lead` relies on: it splits only on `|`,
    /// which is sound only because `pipeline_segments` consumed every unquoted `||`
    /// first. If that ever stops being true, the RHS of a logical-or starts being
    /// analysed as a pipe stage and `false || cargo test` becomes a violation.
    #[test]
    fn il3_does_not_treat_the_rhs_of_a_logical_or_as_a_pipe_stage() {
        // `head -3` here runs only if the LHS fails. Nothing is piped into it.
        assert!(
            detect_il3_violation("cargo build || head -3 log.txt").is_none(),
            "`||` is a command separator; its RHS receives no piped output"
        );
        // A quoted `||` never reaches the separator logic at all.
        assert!(detect_il3_violation("git log --grep='a||head' -3").is_none());
    }
    /// A lone `&` ends a command the way `;` does: `A & B | C` backgrounds `A` and pipes `B` into
    /// `C`. With `&` in no separator list, `echo x & rg … | tail` was ONE segment whose pipe LHS
    /// read as `echo x & rg …`, headed by `echo`, so an unbounded producer passed and the trimmer
    /// hid its output. Measured 2026-09-30 on the live binary: exit 0, where `rg … | tail`
    /// alone is refused.
    /// docs/issues/archive/2026-09-30-source-gate-is-bypassed-by-background-ampersand-sudo-xargs-and-command-substitution.md
    #[test]
    fn il3_sees_an_unbounded_producer_after_a_background_ampersand() {
        for cmd in [
            "echo x & rg -c foo Cargo.toml | tail -1",
            "sleep 1 & cargo test | grep FAILED",
            "true & find . -name '*.rs' | head -5",
        ] {
            assert!(detect_il3_violation(cmd).is_some(), "must refuse: `{cmd}`");
        }
    }

    /// The other direction, and red on the old code for the opposite reason: `rg … & echo b | tail`
    /// backgrounds the `rg`, so only `echo b` feeds the trimmer and the pipeline is bounded. The old
    /// code read `rg … & echo b` as the LHS, headed by `rg`, and refused it.
    #[test]
    fn il3_does_not_pipe_a_backgrounded_producer_into_a_later_trimmer() {
        for cmd in [
            "rg -c foo Cargo.toml & echo b | tail -1",
            "cargo test & echo done | head -2",
        ] {
            assert!(detect_il3_violation(cmd).is_none(), "must allow: `{cmd}`");
        }
    }

    /// The `&` in a redirection is not the background operator. Each fixture would turn into a
    /// bounded fragment (`2`, `1`) if the `&` were split, and then be ALLOWED, so these fail
    /// exactly when a redirection is cut in half.
    #[test]
    fn il3_keeps_redirection_ampersands_whole() {
        for cmd in [
            "cargo test 2>&1 | tail -1",
            "rg -c foo Cargo.toml >&2 | tail -1",
            "cargo test &> out.log | tail -1",
        ] {
            assert!(detect_il3_violation(cmd).is_some(), "must refuse: `{cmd}`");
        }
    }

    /// `|&` is a pipe that also carries stderr, so it is `2>&1 |`. Split on `|` alone it left the
    /// downstream stage as `& tail -1`, whose head is `&`, not a trimmer, and the pipeline passed.
    /// Measured 2026-09-30 on the live binary: `rg … |& tail -1` exit 0, `rg … 2>&1 | tail -1`
    /// refused.
    #[test]
    fn il3_treats_pipe_ampersand_as_a_pipe() {
        for cmd in [
            "rg -c foo Cargo.toml |& tail -1",
            "cargo test |& grep FAILED",
        ] {
            assert!(detect_il3_violation(cmd).is_some(), "must refuse: `{cmd}`");
        }
        // Partners, each admitted by every other rule: a bounded LHS, and a collapsing stage.
        for cmd in ["ls src |& tail -1", "rg -c foo Cargo.toml |& wc -l"] {
            assert!(detect_il3_violation(cmd).is_none(), "must allow: `{cmd}`");
        }
    }

    /// The bypass, and the more serious half of this defect: `pipeline_segments` was
    /// quote-blind too, so a quoted `;` fabricated segment boundaries that hid a
    /// genuine pipe from the enforcer.
    ///
    /// Measured 2026-08-14 through the live MCP server before the fix:
    /// `git log --oneline -50 --grep='a;b' | head -3` returned exit_code 0 -- an
    /// unbounded producer piped to a trimmer, allowed. The split at the quoted `;`
    /// left the pipe in a segment whose pre-pipe lead was the fragment `b'`, which is
    /// not an unbounded command, so the check passed.
    ///
    /// A false positive costs a retry. This cost the guarantee.
    ///
    /// **Fixture amended 2026-08-16, deliberately.** The original carried `-50`,
    /// which [`git_output_is_bounded`] now reads as a real commit-count limit — so
    /// the command became legitimately allowed and the case stopped exercising the
    /// property it exists to test. The `-50` was incidental realism; the subject is
    /// quote-aware segmentation, and dropping it keeps the producer unbounded and the
    /// quoted `;` in place.
    ///
    /// Mutation-verified: putting `git` back on `UNBOUNDED_PREFIXES` (which makes the
    /// new branch dead) turns all five `il3_allows_git_*` cases red while THIS one
    /// stays green — so the amended fixture still blocks for the reason it always did,
    /// and the new cases discriminate. The other direction is not re-run here; the
    /// pre-fix measurement above is the record for it, and the `-50` played no part in
    /// that mechanism (a quote-blind split leaves the lead `b'` either way).
    #[test]
    fn il3_still_blocks_when_a_quoted_separator_precedes_a_real_pipe() {
        assert!(
            detect_il3_violation("git log --oneline --grep='a;b' | head -3").is_some(),
            "a quoted `;` must not hide a real pipe from the check"
        );
        assert!(
            detect_il3_violation("cargo test --test 'a&&b' | head -5").is_some(),
            "a quoted `&&` must not hide a real pipe from the check"
        );
        assert!(
            detect_il3_violation("cargo test --test 'a||b' | grep FAILED").is_some(),
            "a quoted `||` must not hide a real pipe from the check"
        );
    }

    /// Control for the direction of the change. Making the splitters quote-aware
    /// strictly reduces fabricated stages, so the risk is under-blocking, not
    /// over-blocking. These are the plain violations that must never stop firing.
    #[test]
    fn il3_control_plain_violations_still_fire_after_quote_awareness() {
        for cmd in [
            "cargo test | head -50",
            "git log | grep fix",
            "rg pattern | head",
            "npm test | tail -20",
            "grep -r foo . | head",
            "find . -name '*.rs' | head",
        ] {
            assert!(
                detect_il3_violation(cmd).is_some(),
                "genuine violation stopped firing: {cmd}"
            );
        }
    }

    #[test]
    fn il3_allows_unknown_lhs_command() {
        // awk is not in LHS_COMMANDS; conservative list keeps false positives low.
        assert!(detect_il3_violation("awk '{print $1}' file.txt | head").is_none());
    }

    // ── RHS aggregators (wc, grep -c) collapse to a summary → allowed even from
    //    an unbounded LHS. Truncators/filters (head, tail, plain grep) still block.

    #[test]
    fn il3_allows_git_status_pipe_wc() {
        // Reported friction (2026-06-15): counting changed files. wc aggregates.
        assert!(detect_il3_violation("git status --porcelain | wc -l").is_none());
    }

    #[test]
    fn il3_allows_cargo_pipe_wc() {
        // Unbounded LHS, but wc collapses to a count — context-saving, allowed.
        assert!(detect_il3_violation("cargo test | wc -l").is_none());
    }

    #[test]
    fn il3_allows_grep_recursive_pipe_wc() {
        // Even a recursive (unbounded) grep piped to wc yields a count, not a trim.
        assert!(detect_il3_violation("grep -R pat src/ | wc -l").is_none());
    }

    #[test]
    fn il3_allows_fd_pipe_wc() {
        // Counting files: `fd .rs | wc -l` aggregates, not trims.
        assert!(detect_il3_violation("fd .rs | wc -l").is_none());
    }

    #[test]
    fn il3_allows_counting_grep() {
        // grep -c emits a match COUNT, not the matches — an aggregator.
        assert!(detect_il3_violation("git log --oneline | grep -c fix").is_none());
    }

    #[test]
    fn il3_allows_counting_grep_long_flag() {
        assert!(detect_il3_violation("cargo test | grep --count PASS").is_none());
    }

    #[test]
    fn il3_allows_counting_grep_bundled_flag() {
        // Bundled short flags (-ic = ignore-case + count) still read as counting.
        assert!(detect_il3_violation("cargo test | grep -ic warning").is_none());
    }

    #[test]
    fn il3_blocks_filtering_grep_still() {
        // Plain grep (no -c) hides non-matching lines — still a trim.
        let hint = detect_il3_violation("git log --oneline | grep fix").expect("should block");
        assert!(hint.contains("IL3 violation"));
    }

    #[test]
    fn il3_blocks_context_grep_still() {
        // -C (context, capital) shows lines around matches — a filter, not a count.
        assert!(detect_il3_violation("cargo test | grep -C 2 warning").is_some());
    }

    #[test]
    fn il3_blocks_git_pipe_head_still() {
        // U-16 case: head truncates — still blocked from an unbounded LHS.
        assert!(detect_il3_violation("git log --oneline master..experiments | head -20").is_some());
    }

    // ── field selectors are not trimmers (2026-08-27) ──────────────────
    //
    // `cut` and `tr` are 1:1 on records and cannot hide one. `sed`/`awk`/`sort`
    // can, and stay blocked — the control tests below are what make that a
    // measured line rather than a claim.

    #[test]
    fn il3_allows_a_field_selector_after_an_unbounded_producer() {
        // `cut` picks fields WITHIN each line; every record still arrives.
        assert!(detect_il3_violation("git show abc123 | cut -d' ' -f1").is_none());
    }

    #[test]
    fn il3_allows_tr_after_an_unbounded_producer() {
        assert!(detect_il3_violation("git branch -r --contains abc123 | tr -d ' '").is_none());
    }

    #[test]
    fn il3_still_blocks_sed_which_can_select_records() {
        // Control for the pair above: `sed -n '1,10p'` hides records, so the
        // field-selector exemption must NOT have widened to sed.
        assert!(detect_il3_violation("git show abc123 | sed -n '1,10p'").is_some());
    }

    #[test]
    fn il3_still_blocks_awk_which_can_select_records() {
        // Control: `awk NR<10` truncates. Classified on capability, not on the
        // 1:1 `{print $1}` shape it is usually called with.
        assert!(detect_il3_violation("cargo test | awk 'NR<10'").is_some());
    }

    // ── a collapsing stage bounds the whole pipeline (2026-08-27) ──────

    #[test]
    fn il3_allows_a_pipeline_that_trims_then_collapses() {
        // `git log | grep -c fix` was already allowed; this spelling delivers
        // the identical single number and was refused. Same information
        // reaching the agent, so the same verdict.
        assert!(detect_il3_violation("git log | grep fix | wc -l").is_none());
    }

    #[test]
    fn il3_allows_a_trimmer_downstream_of_a_collapsing_stage() {
        // `git patch-id` reduces an arbitrary diff to one line; `head -1` on one
        // line hides nothing.
        assert!(
            detect_il3_violation("git show abc123 | git patch-id --stable | head -1").is_none()
        );
    }

    #[test]
    fn il3_allows_a_digest_stage_to_bound_the_pipeline() {
        assert!(detect_il3_violation("git show abc123 | sha256sum | cut -c1-8").is_none());
    }

    #[test]
    fn il3_still_blocks_when_nothing_in_the_pipeline_collapses() {
        // Control for the three above: `sort -u` reduces, but not to a bounded
        // summary — an arbitrarily large stream can survive it.
        assert!(detect_il3_violation("cargo test | grep FAILED | sort -u").is_some());
    }

    // ── single-line git plumbing (2026-08-27) ──────────────────────────

    #[test]
    fn il3_allows_single_line_git_plumbing_piped_to_a_trimmer() {
        // 40 characters. There is no limiter flag for `rev-parse` to carry, so
        // the limiter heuristic classified it unbounded forever.
        assert!(detect_il3_violation("git rev-parse HEAD | head -1").is_none());
        assert!(detect_il3_violation("git merge-base master experiments | head -1").is_none());
        assert!(detect_il3_violation("git describe --tags | head -1").is_none());
    }

    #[test]
    fn il3_still_blocks_rev_parse_when_it_enumerates_refs() {
        // Control: `--all` walks every ref, so rev-parse is only single-line in
        // its single-value spelling.
        assert!(detect_il3_violation("git rev-parse --all | head -20").is_some());
    }

    // BUG docs/issues/archive/2026-09-24-il3-refuses-git-plumbing-bounded-by-its-arguments.md
    #[test]
    fn il3_allows_git_plumbing_bounded_by_its_argument_count() {
        // At most one line per argument, and the arguments are on the command line.
        assert!(detect_il3_violation("git check-ignore -v target Cargo.toml | tail -1").is_none());
        assert!(detect_il3_violation("git check-ignore .worktrees | head -1").is_none());
        assert!(detect_il3_violation("git cat-file -t HEAD | head -1").is_none());
        assert!(detect_il3_violation("git cat-file -s HEAD:Cargo.toml | head -1").is_none());
        // Review finding: `-e` was in the match with no test; removing it survived.
        assert!(detect_il3_violation("git cat-file -e HEAD:Cargo.toml | head -1").is_none());
    }

    #[test]
    fn il3_still_blocks_per_argument_plumbing_in_its_unbounded_modes() {
        // Each of these reads an unbounded input or prints unbounded content, so the
        // argument count no longer bounds the output.
        assert!(detect_il3_violation("git check-ignore --stdin < paths | head -5").is_some());
        assert!(detect_il3_violation("git cat-file -p HEAD:Cargo.toml | head -5").is_some());
        assert!(detect_il3_violation("git cat-file blob HEAD:Cargo.toml | head -5").is_some());
        assert!(detect_il3_violation("git cat-file --batch < ids | head -5").is_some());
        assert!(
            detect_il3_violation("git cat-file --batch-all-objects --batch-check | head -5")
                .is_some()
        );
    }

    #[test]
    fn il3_still_blocks_single_path_git_commands_that_are_not_argument_bounded() {
        // The source report proposed treating any `git <cmd> -- <one path>` as bounded.
        // One path does not bound these: a single file's diff has no size limit, and
        // `ls-files` expands a directory pathspec (measured 2026-09-24:
        // `git ls-files --error-unmatch src | wc -l` -> 340).
        assert!(detect_il3_violation("git diff HEAD~3..HEAD -- Cargo.toml | head -3").is_some());
        assert!(detect_il3_violation("git ls-files --error-unmatch src | tail -2").is_some());
    }

    #[test]
    fn il3_still_blocks_git_config_listing_the_whole_file() {
        // Control: `git config --get x` is one value; `--list` dumps the file.
        assert!(detect_il3_violation("git config --get user.email | head -1").is_none());
        assert!(detect_il3_violation("git config --list | grep user").is_some());
    }

    #[test]
    fn il3_allows_the_patch_id_workflow_the_bug_template_mandates() {
        // The reported case, end to end. `docs/issues/_TEMPLATE.md`
        // requires recording a patch-id beside a fix SHA; the guard blocked the
        // command and its error text then recommended an @cmd_* buffer, which
        // truncates — yielding a syntactically perfect WRONG hash.
        // BUG docs/issues/archive/2026-08-27-il3-blocks-already-collapsed-pipelines-and-its-remedy-yields-a-wrong-hash.md
        for cmd in [
            "git show abc123 | git patch-id --stable",
            "git show abc123 | git patch-id --stable | cut -d' ' -f1",
            "git show abc123 | cut -d' ' -f1 | wc -l",
            "git patch-id --stable < /tmp/x.patch | awk '{print $1}'",
        ] {
            assert!(
                detect_il3_violation(cmd).is_none(),
                "should be allowed but was blocked: {cmd}"
            );
        }
    }

    // ── diagnostics: localize the segment, distrust the buffer (2026-08-27) ──

    #[test]
    fn il3_error_names_the_offending_segment_not_the_whole_script() {
        // A multi-statement script used to be echoed back whole as "the thing
        // piped to a log-trimmer" — including a trailing segment containing no
        // pipe at all — leaving the reader to locate the real pipe themselves.
        let hint = detect_il3_violation(
            "echo start; cargo test | grep FAILED; git branch --contains abc123",
        )
        .expect("should block");
        assert!(
            hint.contains("piped `cargo test | grep FAILED` to a log-trimmer"),
            "should quote only the offending segment, got: {hint}"
        );
        assert!(
            !hint.contains("git branch --contains abc123"),
            "innocent trailing segment must not be echoed as the offender: {hint}"
        );
    }

    #[test]
    fn il3_verdict_names_the_segment_and_nothing_else() {
        // The detector's verdict is one line; the refusal text and its routes live in
        // `run_command::pipe_refusal`, the one place that decides a refusal.
        let hint = detect_il3_violation("cargo test | grep FAILED").expect("should block");
        assert_eq!(
            hint,
            "IL3 violation — piped `cargo test | grep FAILED` to a log-trimmer"
        );
        assert!(detect_il3_violation("ls | head -1").is_none());
    }

    // ── classify_write_path tests ──────────────────────────────────────

    #[test]
    #[serial_test::serial]
    fn classify_in_project_is_allowed() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let cfg = PathSecurityConfig::default();
        let decision = classify_write_path("sub/file.rs", root, &cfg, &[]);
        assert!(
            matches!(decision, WritePathDecision::Allowed(_)),
            "got: {decision:?}"
        );
    }

    // ── temp-dir allowlist root: canonicalized, fail closed ─────────────
    //
    // `docs/issues/2026-10-16-write-allowlist-holds-the-temp-dir-uncanonicalized.md`. The temp dir
    // is injected (`classify_write_path_with_temp`) rather than set through `TMPDIR`, because
    // `set_var` is process-global and races every other test (`docs/conventions/test-env-isolation.md`).
    // `project` and every other tempdir below sit as siblings in the real temp dir, so none of them
    // is covered by another allowlist root: the only root that can admit a write is the injected one.

    /// `classify_write_path` with only the temp directory chosen; home and cwd are NOT read from the
    /// process, so a result cannot depend on where the suite runs (a `TMPDIR` under the package
    /// root made the cwd root admit paths these tests expect to be refused).
    fn classify_write_path_with_temp(
        raw: &str,
        project_root: &Path,
        config: &PathSecurityConfig,
        session_roots: &[PathBuf],
        temp_dir: &Path,
    ) -> WritePathDecision {
        classify_write_path_in(
            raw,
            project_root,
            config,
            session_roots,
            &env_of(temp_dir, None, None),
        )
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_temp_dir_allows_a_write_inside_it() {
        let project = tempdir().unwrap();
        let real = tempdir().unwrap();
        let holder = tempdir().unwrap();
        let link = holder.path().join("tmplink");
        std::os::unix::fs::symlink(real.path(), &link).unwrap();

        let target = link.join("x.txt");
        let decision = classify_write_path_with_temp(
            target.to_str().unwrap(),
            project.path(),
            &default_config(),
            &default_session_roots(),
            &link,
        );
        // The write resolves to the REAL directory behind the link; that is what is admitted.
        let expected = std::fs::canonicalize(real.path()).unwrap().join("x.txt");
        assert!(
            matches!(&decision, WritePathDecision::Allowed(p) if *p == expected),
            "a write inside a symlinked temp dir must be allowed as {expected:?}, got: {decision:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn symlink_inside_temp_dir_pointing_outside_is_still_refused() {
        let project = tempdir().unwrap();
        let temp = tempdir().unwrap();
        let outside = tempdir().unwrap();
        let escape = temp.path().join("escape");
        std::os::unix::fs::symlink(outside.path(), &escape).unwrap();

        let target = escape.join("x.txt");
        let decision = classify_write_path_with_temp(
            target.to_str().unwrap(),
            project.path(),
            &default_config(),
            &default_session_roots(),
            temp.path(),
        );
        let expected = std::fs::canonicalize(outside.path()).unwrap().join("x.txt");
        assert!(
            matches!(&decision, WritePathDecision::OutsideRoot { resolved } if *resolved == expected),
            "a symlink out of the temp dir must resolve to its target and be refused, got: {decision:?}"
        );
    }

    #[test]
    fn nonexistent_temp_dir_fails_closed() {
        let project = tempdir().unwrap();
        let holder = tempdir().unwrap();
        // Never created. A fallback to this literal path (what `best_effort_canonicalize` does)
        // would admit the target below whenever the holder is not itself behind a symlink: that
        // fail-open is what this pins.
        let missing = holder.path().join("no-such-temp");
        assert!(!missing.exists(), "fixture: {missing:?} must not exist");

        let target = missing.join("x.txt");
        let decision = classify_write_path_with_temp(
            target.to_str().unwrap(),
            project.path(),
            &default_config(),
            &default_session_roots(),
            &missing,
        );
        assert!(
            matches!(decision, WritePathDecision::OutsideRoot { .. }),
            "a temp dir that cannot be canonicalized must allow nothing, got: {decision:?}"
        );
        assert_eq!(canonical_temp_write_root(&missing), None);
    }

    #[test]
    fn dotdot_traversal_out_of_the_temp_dir_is_still_refused() {
        let project = tempdir().unwrap();
        let temp = tempdir().unwrap();
        std::fs::create_dir(temp.path().join("sub")).unwrap();

        // `sub` exists, so the parent canonicalizes and `..` resolves to OUTSIDE the temp dir.
        let resolved_escape = temp.path().join("sub/../../x.txt");
        let decision = classify_write_path_with_temp(
            resolved_escape.to_str().unwrap(),
            project.path(),
            &default_config(),
            &default_session_roots(),
            temp.path(),
        );
        assert!(
            matches!(decision, WritePathDecision::OutsideRoot { .. }),
            "resolvable `..` escaping the temp dir must be refused, got: {decision:?}"
        );

        // `nope` does not exist, so the parent cannot be canonicalized and `..` survives. A
        // component-wise `starts_with` would match the temp root; the unresolved-`..` arm must not.
        let unresolved_escape = temp.path().join("nope/../../x.txt");
        let decision = classify_write_path_with_temp(
            unresolved_escape.to_str().unwrap(),
            project.path(),
            &default_config(),
            &default_session_roots(),
            temp.path(),
        );
        // Windows resolves a `..` lexically before it looks at the disk, so `nope/..` is not
        // "unresolved" there: the path lands where the OS puts it, outside the temp root. The
        // property is the same (nothing is admitted by a prefix match the `..` escapes); the
        // decision is the approvable `OutsideRoot` rather than the hard denial.
        if cfg!(windows) {
            assert!(
                matches!(decision, WritePathDecision::OutsideRoot { .. }),
                "a `..` that Windows resolves out of the temp dir must be outside the root, got: {decision:?}"
            );
        } else {
            assert!(
                matches!(decision, WritePathDecision::Denied(_)),
                "unresolved `..` must be a hard denial, got: {decision:?}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn symlink_out_of_the_temp_dir_is_refused_even_below_a_missing_subdirectory() {
        // `docs/issues/2026-10-17-write-allowlist-canonicalizes-only-the-parent-...`: resolving
        // only the immediate parent left `escape/new/x.txt` in its in-root spelling, because
        // `escape/new` does not exist yet, so a write through the link was admitted.
        let project = tempdir().unwrap();
        let temp = tempdir().unwrap();
        let outside = tempdir().unwrap();
        let escape = temp.path().join("escape");
        std::os::unix::fs::symlink(outside.path(), &escape).unwrap();

        let target = escape.join("new/deeper/x.txt");
        let decision = classify_write_path_with_temp(
            target.to_str().unwrap(),
            project.path(),
            &default_config(),
            &default_session_roots(),
            temp.path(),
        );
        let expected = std::fs::canonicalize(outside.path())
            .unwrap()
            .join("new/deeper/x.txt");
        assert!(
            matches!(&decision, WritePathDecision::OutsideRoot { resolved } if *resolved == expected),
            "a write through a symlink out of the temp dir must resolve and be refused, got: {decision:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_temp_dir_allows_a_write_below_a_missing_subdirectory() {
        let project = tempdir().unwrap();
        let real = tempdir().unwrap();
        let holder = tempdir().unwrap();
        let link = holder.path().join("tmplink");
        std::os::unix::fs::symlink(real.path(), &link).unwrap();

        let target = link.join("new/deeper/x.txt");
        let decision = classify_write_path_with_temp(
            target.to_str().unwrap(),
            project.path(),
            &default_config(),
            &default_session_roots(),
            &link,
        );
        let expected = std::fs::canonicalize(real.path())
            .unwrap()
            .join("new/deeper/x.txt");
        assert!(
            matches!(&decision, WritePathDecision::Allowed(p) if *p == expected),
            "a write below a missing subdirectory of a symlinked temp dir must be allowed as {expected:?}, got: {decision:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn project_root_behind_a_symlink_allows_a_write_below_a_missing_subdirectory() {
        let real = tempdir().unwrap();
        let holder = tempdir().unwrap();
        let link = holder.path().join("projlink");
        std::os::unix::fs::symlink(real.path(), &link).unwrap();
        // A temp dir that does not exist adds no root, so only the project root can admit this.
        let no_temp = holder.path().join("no-such-temp");

        let decision = classify_write_path_with_temp(
            "sub/deeper/file.rs",
            &link,
            &default_config(),
            &default_session_roots(),
            &no_temp,
        );
        assert!(
            matches!(&decision, WritePathDecision::Allowed(_)),
            "a project reached through a symlink must accept a new nested file, got: {decision:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn temp_dir_symlinked_to_filesystem_root_adds_no_allowlist_root() {
        let holder = tempdir().unwrap();
        let link = holder.path().join("rootlink");
        std::os::unix::fs::symlink("/", &link).unwrap();
        assert_eq!(
            canonical_temp_write_root(&link),
            None,
            "a TMPDIR symlink to `/` must not turn scratch space into the whole filesystem"
        );
    }

    // ── injected home and cwd: deny list, roots that do not exist yet, broad roots ─────────────

    /// A fully injected environment: nothing is read from the process. `home` is the single
    /// protected home of the common case; `env_with_homes` injects several.
    fn env_of(temp_dir: &Path, home: Option<&Path>, cwd: Option<&Path>) -> WriteEnv {
        let homes: Vec<&Path> = home.into_iter().collect();
        env_with_homes(temp_dir, &homes, cwd)
    }

    /// `env_of` with a list of protected homes (`$HOME` resolved, the account's, ...).
    fn env_with_homes(temp_dir: &Path, homes: &[&Path], cwd: Option<&Path>) -> WriteEnv {
        WriteEnv {
            temp_dir: temp_dir.to_path_buf(),
            homes: homes.iter().map(|h| h.to_path_buf()).collect(),
            cwd: cwd.map(Path::to_path_buf),
        }
    }

    /// `scratch/real` and a symlink `scratch/link -> scratch/real`, returned `(real, link)`.
    #[cfg(unix)]
    fn real_and_link(scratch: &Path) -> (PathBuf, PathBuf) {
        let real = scratch.join("real");
        std::fs::create_dir(&real).unwrap();
        let link = scratch.join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        (real, link)
    }

    #[cfg(unix)]
    #[test]
    fn deny_list_holds_for_a_missing_entry_behind_a_symlinked_home() {
        // HOME is a symlink to a directory that has no `.ssh` or `.aws`. The target resolves through
        // its existing ancestor to the real home; a deny entry left literal beside it never
        // matched, and a session root over the real home then admitted the write.
        let scratch = tempdir().unwrap();
        let (real, link) = real_and_link(scratch.path());
        let project = tempdir().unwrap();
        let env = env_of(&scratch.path().join("no-temp"), Some(&link), None);
        let session_roots = vec![std::fs::canonicalize(&real).unwrap()];
        for rel in [".ssh/authorized_keys", ".aws/credentials"] {
            let target = link.join(rel);
            assert!(!real.join(rel).exists(), "fixture: {rel} must not exist");
            let decision = classify_write_path_in(
                target.to_str().unwrap(),
                project.path(),
                &default_config(),
                &session_roots,
                &env,
            );
            assert!(
                matches!(&decision, WritePathDecision::Denied(m) if m.contains("protected location")),
                "{rel} behind a symlinked home must be a deny-list refusal, got: {decision:?}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn session_root_not_yet_created_under_a_symlinked_ancestor_admits_its_files() {
        let scratch = tempdir().unwrap();
        let (_real, link) = real_and_link(scratch.path());
        let project = tempdir().unwrap();
        let root = link.join("newproj");
        let target = root.join("a.txt");
        let decision = classify_write_path_in(
            target.to_str().unwrap(),
            project.path(),
            &default_config(),
            &[root],
            &env_of(&scratch.path().join("no-temp"), None, None),
        );
        assert!(
            matches!(&decision, WritePathDecision::Allowed(_)),
            "an approved root that does not exist yet must resolve like the target, got: {decision:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn extra_write_root_not_yet_created_under_a_symlinked_ancestor_admits_its_files() {
        let scratch = tempdir().unwrap();
        let (_real, link) = real_and_link(scratch.path());
        let project = tempdir().unwrap();
        let root = link.join("newproj");
        let target = root.join("a.txt");
        let config = PathSecurityConfig {
            extra_write_roots: vec![root],
            ..Default::default()
        };
        let decision = classify_write_path_in(
            target.to_str().unwrap(),
            project.path(),
            &config,
            &[],
            &env_of(&scratch.path().join("no-temp"), None, None),
        );
        assert!(
            matches!(&decision, WritePathDecision::Allowed(_)),
            "a configured root that does not exist yet must resolve like the target, got: {decision:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn project_root_not_yet_created_under_a_symlinked_ancestor_admits_its_files() {
        let scratch = tempdir().unwrap();
        let (_real, link) = real_and_link(scratch.path());
        let project = link.join("newproj");
        let decision = classify_write_path_in(
            "a.txt",
            &project,
            &default_config(),
            &[],
            &env_of(&scratch.path().join("no-temp"), None, None),
        );
        assert!(
            matches!(&decision, WritePathDecision::Allowed(_)),
            "a project root that does not exist yet must resolve like the target, got: {decision:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn cwd_not_yet_created_under_a_symlinked_ancestor_admits_its_files() {
        let scratch = tempdir().unwrap();
        let (_real, link) = real_and_link(scratch.path());
        let project = tempdir().unwrap();
        let cwd = link.join("gone");
        let target = cwd.join("x.txt");
        let decision = classify_write_path_in(
            target.to_str().unwrap(),
            project.path(),
            &default_config(),
            &[],
            &env_of(&scratch.path().join("no-temp"), None, Some(&cwd)),
        );
        assert!(
            matches!(&decision, WritePathDecision::Allowed(_)),
            "a cwd that does not exist must resolve like the target, got: {decision:?}"
        );
    }

    #[test]
    fn cwd_that_is_an_ancestor_of_home_adds_no_root() {
        let scratch = tempdir().unwrap();
        let home = scratch.path().join("a/b/home");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(scratch.path().join("a/other")).unwrap();
        let project = tempdir().unwrap();
        let cwd = scratch.path().join("a");
        let target = cwd.join("other/x.txt");
        let decision = classify_write_path_in(
            target.to_str().unwrap(),
            project.path(),
            &default_config(),
            &[],
            &env_of(&scratch.path().join("no-temp"), Some(&home), Some(&cwd)),
        );
        assert!(
            matches!(decision, WritePathDecision::OutsideRoot { .. }),
            "a cwd above home must not become a write root, got: {decision:?}"
        );
    }

    #[test]
    fn a_cwd_of_the_filesystem_root_adds_no_root() {
        let scratch = tempdir().unwrap();
        let project = tempdir().unwrap();
        let target = scratch.path().join("x.txt");
        let decision = classify_write_path_in(
            target.to_str().unwrap(),
            project.path(),
            &default_config(),
            &[],
            &env_of(&scratch.path().join("no-temp"), None, Some(Path::new("/"))),
        );
        assert!(
            matches!(decision, WritePathDecision::OutsideRoot { .. }),
            "a cwd of `/` must not allow writes anywhere, got: {decision:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_cwd_that_is_home_behind_a_symlink_adds_no_root() {
        let scratch = tempdir().unwrap();
        let (real, link) = real_and_link(scratch.path());
        let project = tempdir().unwrap();
        let target = real.join("x.txt");
        // cwd is the real directory, home is spelled through the link: same place, two spellings.
        let decision = classify_write_path_in(
            target.to_str().unwrap(),
            project.path(),
            &default_config(),
            &[],
            &env_of(&scratch.path().join("no-temp"), Some(&link), Some(&real)),
        );
        assert!(
            matches!(decision, WritePathDecision::OutsideRoot { .. }),
            "a cwd equal to home must not become a write root, got: {decision:?}"
        );
    }

    // ── second review: leaf symlinks in the deny list, two-level entries, temp root above home ─────

    #[cfg(unix)]
    #[test]
    fn deny_list_holds_for_a_deny_entry_that_is_itself_a_symlink() {
        // `~/.kube/config -> config-prod`, then the directory is approved. The entry resolved
        // through its last component to `config-prod`, while the target keeps its own leaf as
        // written, so a write to `~/.kube/config` matched nothing.
        let scratch = tempdir().unwrap();
        let home = std::fs::canonicalize(scratch.path()).unwrap().join("home");
        std::fs::create_dir_all(home.join(".kube")).unwrap();
        std::fs::write(home.join(".kube/config-prod"), "x").unwrap();
        std::os::unix::fs::symlink("config-prod", home.join(".kube/config")).unwrap();
        std::fs::write(home.join(".npmrc-real"), "x").unwrap();
        std::os::unix::fs::symlink(".npmrc-real", home.join(".npmrc")).unwrap();
        let project = tempdir().unwrap();
        let env = env_of(&scratch.path().join("no-temp"), Some(&home), None);
        for (target, root) in [
            (home.join(".kube/config"), home.join(".kube")),
            (home.join(".kube/config-prod"), home.join(".kube")),
            (home.join(".npmrc"), home.clone()),
        ] {
            let decision = classify_write_path_in(
                target.to_str().unwrap(),
                project.path(),
                &default_config(),
                &[root],
                &env,
            );
            assert!(
                matches!(&decision, WritePathDecision::Denied(m) if m.contains("protected location")),
                "{target:?} must be a deny-list refusal, got: {decision:?}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn deny_list_holds_for_two_level_entries_whose_middle_directory_is_missing() {
        // Each entry sits below a directory that does not exist, behind a symlinked home. Resolving
        // only the entry's parent leaves it literal (its own parent is the missing one).
        let scratch = tempdir().unwrap();
        let (real, link) = real_and_link(scratch.path());
        let project = tempdir().unwrap();
        let env = env_of(&scratch.path().join("no-temp"), Some(&link), None);
        let session_roots = vec![std::fs::canonicalize(&real).unwrap()];
        for rel in [
            ".kube/config",
            ".config/gh/hosts.yml",
            ".docker/config.json",
            ".cargo/credentials",
            ".local/share/keyrings/login.keyring",
        ] {
            let target = link.join(rel);
            let decision = classify_write_path_in(
                target.to_str().unwrap(),
                project.path(),
                &default_config(),
                &session_roots,
                &env,
            );
            assert!(
                matches!(&decision, WritePathDecision::Denied(m) if m.contains("protected location")),
                "{rel} behind a symlinked home must be a deny-list refusal, got: {decision:?}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn deny_list_holds_under_both_spellings_when_ssh_is_a_symlinked_directory() {
        let scratch = tempdir().unwrap();
        let home = std::fs::canonicalize(scratch.path()).unwrap().join("home");
        std::fs::create_dir_all(home.join("elsewhere")).unwrap();
        std::os::unix::fs::symlink(home.join("elsewhere"), home.join(".ssh")).unwrap();
        let project = tempdir().unwrap();
        let env = env_of(&scratch.path().join("no-temp"), Some(&home), None);
        for target in [
            home.join(".ssh/authorized_keys"),
            home.join("elsewhere/authorized_keys"),
        ] {
            let decision = classify_write_path_in(
                target.to_str().unwrap(),
                project.path(),
                &default_config(),
                std::slice::from_ref(&home),
                &env,
            );
            assert!(
                matches!(&decision, WritePathDecision::Denied(m) if m.contains("protected location")),
                "{target:?} must be a deny-list refusal, got: {decision:?}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn roots_two_levels_below_a_symlinked_ancestor_admit_their_files() {
        // `a` does not exist, so `a/b` has a missing PARENT: resolving only the parent leaves the
        // root literal while the target resolves through the link.
        let scratch = tempdir().unwrap();
        let (_real, link) = real_and_link(scratch.path());
        let project = tempdir().unwrap();
        let root = link.join("a/b");
        let target = root.join("x.txt");
        let env = env_of(&scratch.path().join("no-temp"), None, None);

        let as_session = classify_write_path_in(
            target.to_str().unwrap(),
            project.path(),
            &default_config(),
            std::slice::from_ref(&root),
            &env,
        );
        assert!(
            matches!(&as_session, WritePathDecision::Allowed(_)),
            "session root: {as_session:?}"
        );

        let config = PathSecurityConfig {
            extra_write_roots: vec![root.clone()],
            ..Default::default()
        };
        let as_extra =
            classify_write_path_in(target.to_str().unwrap(), project.path(), &config, &[], &env);
        assert!(
            matches!(&as_extra, WritePathDecision::Allowed(_)),
            "extra root: {as_extra:?}"
        );

        let as_project = classify_write_path_in("x.txt", &root, &default_config(), &[], &env);
        assert!(
            matches!(&as_project, WritePathDecision::Allowed(_)),
            "project root: {as_project:?}"
        );

        let as_cwd = classify_write_path_in(
            target.to_str().unwrap(),
            project.path(),
            &default_config(),
            &[],
            &env_of(&scratch.path().join("no-temp"), None, Some(&root)),
        );
        assert!(
            matches!(&as_cwd, WritePathDecision::Allowed(_)),
            "cwd root: {as_cwd:?}"
        );
    }

    #[test]
    fn a_temp_root_above_home_admits_files_outside_home_but_not_inside_it() {
        // `/tmp` as the temp dir with `$HOME` somewhere below it: scratch writes must keep working,
        // and the temp root must not become a way into the home directory.
        let scratch = tempdir().unwrap();
        let home = scratch.path().join("a/b/home");
        std::fs::create_dir_all(&home).unwrap();
        let temp = scratch.path().join("a");
        let project = tempdir().unwrap();
        let env = env_of(&temp, Some(&home), None);

        let outside_home = temp.join("f.txt");
        let decision = classify_write_path_in(
            outside_home.to_str().unwrap(),
            project.path(),
            &default_config(),
            &[],
            &env,
        );
        assert!(
            matches!(&decision, WritePathDecision::Allowed(_)),
            "a temp root above home must still admit {outside_home:?}, got: {decision:?}"
        );

        let inside_home = home.join(".bashrc");
        let decision = classify_write_path_in(
            inside_home.to_str().unwrap(),
            project.path(),
            &default_config(),
            &[],
            &env,
        );
        assert!(
            matches!(&decision, WritePathDecision::OutsideRoot { .. }),
            "a temp root above home must not admit {inside_home:?}, got: {decision:?}"
        );
    }

    #[test]
    fn a_temp_root_below_home_admits_everything_in_it() {
        // The normal case (`~/.cache/tmp` under `$HOME`): the exclusion must not apply.
        let scratch = tempdir().unwrap();
        let home = scratch.path().join("home");
        let temp = home.join("tmp");
        std::fs::create_dir_all(&temp).unwrap();
        let project = tempdir().unwrap();
        let target = temp.join("f.txt");
        let decision = classify_write_path_in(
            target.to_str().unwrap(),
            project.path(),
            &default_config(),
            &[],
            &env_of(&temp, Some(&home), None),
        );
        assert!(
            matches!(&decision, WritePathDecision::Allowed(_)),
            "{decision:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_temp_dir_that_is_home_behind_a_symlink_admits_nothing_in_it() {
        let scratch = tempdir().unwrap();
        let (real, link) = real_and_link(scratch.path());
        let project = tempdir().unwrap();
        // The temp dir is the canonical real directory; home is spelled through the link.
        let canonical_real = std::fs::canonicalize(&real).unwrap();
        let target = canonical_real.join("x.txt");
        let decision = classify_write_path_in(
            target.to_str().unwrap(),
            project.path(),
            &default_config(),
            &[],
            &env_of(&canonical_real, Some(&link), None),
        );
        assert!(
            matches!(&decision, WritePathDecision::OutsideRoot { .. }),
            "a temp dir equal to home must admit nothing in it, got: {decision:?}"
        );
        // And reached through a symlinked TMPDIR.
        let target = link.join("x.txt");
        let decision = classify_write_path_in(
            target.to_str().unwrap(),
            project.path(),
            &default_config(),
            &[],
            &env_of(&link, Some(&real), None),
        );
        assert!(
            matches!(&decision, WritePathDecision::OutsideRoot { .. }),
            "a symlinked temp dir equal to home must admit nothing in it, got: {decision:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_missing_home_behind_a_symlink_is_still_seen_under_the_temp_and_cwd_roots() {
        // HOME = <link>/home does not exist; `link -> real`. Resolved with `best_effort_canonicalize`
        // it stayed literal and never looked like it was below `real`.
        let scratch = tempdir().unwrap();
        let (real, link) = real_and_link(scratch.path());
        let project = tempdir().unwrap();
        let home = link.join("home");

        let bashrc = home.join(".bashrc");
        let decision = classify_write_path_in(
            bashrc.to_str().unwrap(),
            project.path(),
            &default_config(),
            &[],
            &env_of(&real, Some(&home), None),
        );
        assert!(
            matches!(&decision, WritePathDecision::OutsideRoot { .. }),
            "the temp root must not admit a missing home behind a symlink, got: {decision:?}"
        );

        let other = real.join("f.txt");
        let decision = classify_write_path_in(
            other.to_str().unwrap(),
            project.path(),
            &default_config(),
            &[],
            &env_of(&scratch.path().join("no-temp"), Some(&home), Some(&real)),
        );
        assert!(
            matches!(&decision, WritePathDecision::OutsideRoot { .. }),
            "a cwd above a missing home behind a symlink must not become a root, got: {decision:?}"
        );
    }

    #[test]
    fn canonical_temp_write_root_is_the_canonical_path_of_an_existing_dir() {
        let dir = tempdir().unwrap();
        assert_eq!(
            canonical_temp_write_root(dir.path()),
            Some(std::fs::canonicalize(dir.path()).unwrap())
        );
    }
    // ── a TMPDIR that is relative, empty or spelled with `..` is not a write root ────────────────
    //
    // `$TMPDIR` comes straight from the environment. A relative value was canonicalized against
    // the process cwd (so the "temp root" was wherever the server started), and a `..` spelling was
    // collapsed by `fs::canonicalize` to a directory the operator never named (`F5`, `F1-..` in
    // `docs/issues/2026-10-17-write-allowlist-home-and-tmpdir-gaps.md`). Both used to be admitted.
    //
    // NOT closed, by design: a `$TMPDIR` that is, or sits under, a SYMLINK is followed to wherever
    // it really is (`TMPDIR=link -> /etc` admits `/etc`). It cannot be told apart from macOS's own
    // `/var -> /private/var`, and whoever sets `$TMPDIR` can already set it to that directory
    // literally. See the same issue file.

    #[test]
    fn a_relative_temp_dir_is_not_a_write_root() {
        assert_eq!(
            canonical_temp_write_root(Path::new(".")),
            None,
            "`TMPDIR=.` must not make the process cwd a write root"
        );
    }

    #[test]
    fn a_temp_dir_spelled_with_dotdot_is_not_a_write_root() {
        let scratch = tempdir().unwrap();
        std::fs::create_dir(scratch.path().join("real")).unwrap();
        std::fs::create_dir(scratch.path().join("sibling")).unwrap();
        let spelled = scratch.path().join("real/../sibling");
        assert!(
            std::fs::canonicalize(&spelled).is_ok(),
            "fixture: {spelled:?} must resolve, or this proves nothing about the `..` rule"
        );
        assert_eq!(canonical_temp_write_root(&spelled), None);
    }

    /// Refused whichever rule fires: it is not absolute, and `fs::canonicalize("")` fails. It was
    /// refused before the absolute/`..` rule existed, and stays so if the rule is reordered or
    /// removed: `Path::starts_with("")` is true for every path, so an empty root would admit the
    /// whole filesystem.
    #[test]
    fn an_empty_temp_dir_is_not_a_write_root() {
        assert_eq!(canonical_temp_write_root(Path::new("")), None);
    }

    #[test]
    fn a_dotdot_temp_dir_admits_no_write_through_classification() {
        let scratch = tempdir().unwrap();
        std::fs::create_dir(scratch.path().join("real")).unwrap();
        std::fs::create_dir(scratch.path().join("sibling")).unwrap();
        let spelled = scratch.path().join("real/../sibling");
        let project = tempdir().unwrap();
        let target = scratch.path().join("sibling/x.txt");
        let decision = classify_write_path_in(
            target.to_str().unwrap(),
            project.path(),
            &default_config(),
            &[],
            &env_of(&spelled, None, None),
        );
        assert!(
            matches!(&decision, WritePathDecision::OutsideRoot { .. }),
            "a `..` TMPDIR must add no root, got: {decision:?}"
        );
    }

    #[test]
    #[serial_test::serial]
    fn a_relative_temp_dir_admits_no_write_through_classification() {
        // Only the temp dir is injected as ".": it would resolve against the process cwd. The
        // target is built from that same cwd, so the old behaviour admitted it.
        let cwd = std::env::current_dir().unwrap();
        let target = cwd.join("ce_relative_tmpdir_probe.txt");
        let project = tempdir().unwrap();
        let decision = classify_write_path_in(
            target.to_str().unwrap(),
            project.path(),
            &default_config(),
            &[],
            &env_of(Path::new("."), None, None),
        );
        assert!(
            matches!(&decision, WritePathDecision::OutsideRoot { .. }),
            "`TMPDIR=.` must add no root, got: {decision:?}"
        );
    }

    #[test]
    fn an_empty_temp_dir_admits_no_write_through_classification() {
        let scratch = tempdir().unwrap();
        let project = tempdir().unwrap();
        let target = scratch.path().join("x.txt");
        let decision = classify_write_path_in(
            target.to_str().unwrap(),
            project.path(),
            &default_config(),
            &[],
            &env_of(Path::new(""), None, None),
        );
        assert!(
            matches!(&decision, WritePathDecision::OutsideRoot { .. }),
            "an empty TMPDIR must add no root, got: {decision:?}"
        );
    }

    // ── `$HOME` unset, empty or relative: the account's home must still be protected ─────────────
    //
    // `validate_read_path`, `validate_approve_path` and `classify_write_path` read `$HOME` from the
    // process, and the process cannot be mutated here, so each case runs in a CHILD with its own
    // environment (`platform::test_child`). Before `resolved_home_dir`, the three cases below
    // returned `Ok` for `~/.ssh/id_probe` and for the home itself (F2a-F2d in
    // `docs/issues/2026-10-17-write-allowlist-home-and-tmpdir-gaps.md`).

    /// The body run inside the child: with the child's unusable `$HOME`, the ACCOUNT's home still
    /// gets its deny-list entries and its breadth guard. A host whose uid has no passwd entry has
    /// no account home to protect, and the body says nothing there.
    #[cfg(unix)]
    fn assert_the_accounts_home_is_protected() {
        let Some(account) = crate::platform::account_home_dir() else {
            eprintln!(
                "SKIPPED the real-passwd check: this uid has no usable account home on this host; \
                 the injected-account tests (`the_ambient_homes_include_the_injected_account_home`, \
                 ...) cover the same guards"
            );
            return;
        };
        let project = tempdir().unwrap();
        let config = default_config();
        let key = account.join(".ssh/id_probe");
        let read = validate_read_path(key.to_str().unwrap(), Some(project.path()), &config);
        assert!(
            read.as_ref()
                .is_err_and(|e| e.to_string().contains("protected location")),
            "reading {key:?} must be refused, got: {read:?}"
        );
        let approve = validate_approve_path(account.to_str().unwrap(), project.path(), &config);
        assert!(
            approve
                .as_ref()
                .is_err_and(|e| e.to_string().contains("too broad")),
            "approving {account:?} must be refused as too broad, got: {approve:?}"
        );
        let target = account.join(".ssh/authorized_keys");
        let decision = classify_write_path(target.to_str().unwrap(), project.path(), &config, &[]);
        assert!(
            matches!(&decision, WritePathDecision::Denied(m) if m.contains("protected location")),
            "writing {target:?} must be a deny-list refusal, got: {decision:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn an_unset_home_still_protects_the_accounts_home() {
        crate::platform::test_child::run(
            module_path!(),
            "an_unset_home_still_protects_the_accounts_home",
            &[("HOME", None)],
            assert_the_accounts_home_is_protected,
        );
    }

    #[cfg(unix)]
    #[test]
    fn an_empty_home_still_protects_the_accounts_home() {
        crate::platform::test_child::run(
            module_path!(),
            "an_empty_home_still_protects_the_accounts_home",
            &[("HOME", Some(""))],
            assert_the_accounts_home_is_protected,
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_relative_home_still_protects_the_accounts_home() {
        crate::platform::test_child::run(
            module_path!(),
            "a_relative_home_still_protects_the_accounts_home",
            &[("HOME", Some("not/absolute"))],
            assert_the_accounts_home_is_protected,
        );
    }

    /// A `$HOME` that names some OTHER directory (a sandbox, a CI job, a typo) must not leave the
    /// account's real home unprotected: both are protected homes (F2e, F2f). The wrong home is
    /// protected too: `~/.ssh` under it is refused, and it cannot be approved as a whole.
    #[cfg(unix)]
    #[test]
    fn a_wrong_home_still_protects_the_accounts_home() {
        crate::platform::test_child::run(
            module_path!(),
            "a_wrong_home_still_protects_the_accounts_home",
            &[("HOME", Some("/nonexistent/wrong-home"))],
            || {
                let project = tempdir().unwrap();
                let config = default_config();
                // The wrong home's own deny entries and breadth guard still apply.
                let read = validate_read_path(
                    "/nonexistent/wrong-home/.ssh/id_probe",
                    Some(project.path()),
                    &config,
                );
                assert!(
                    read.is_err(),
                    "wrong home's ~/.ssh must be refused: {read:?}"
                );
                let approve =
                    validate_approve_path("/nonexistent/wrong-home", project.path(), &config);
                assert!(
                    approve
                        .as_ref()
                        .is_err_and(|e| e.to_string().contains("too broad")),
                    "the wrong home must not be approvable as a whole: {approve:?}"
                );
                // And the account's real home is protected as well.
                assert_the_accounts_home_is_protected();
            },
        );
    }

    // ── the account home, injected: guarded on EVERY host ───────────────────────────────────────
    //
    // `assert_the_accounts_home_is_protected` and the child tests above read the real passwd entry and
    // do nothing on a host whose uid has none (a container with an arbitrary uid), so a guard that
    // dropped the account home was killed only on hosts that have one. These inject the account
    // lookup instead (`protected_homes_from`, `WriteEnv::ambient_with`, `validate_read_path_in`).

    fn injected_account(base: &Path) -> PathBuf {
        let acct = base.join("acct-home");
        std::fs::create_dir_all(acct.join(".ssh")).unwrap();
        acct
    }

    #[test]
    fn the_ambient_homes_include_the_injected_account_home() {
        let scratch = tempdir().unwrap();
        let base = canonical_base(scratch.path());
        let acct = injected_account(&base);
        assert!(
            protected_homes_from(|| Some(acct.clone())).contains(&acct),
            "the account home must be one of the protected homes"
        );
        assert!(
            WriteEnv::ambient_with(|| Some(acct.clone()))
                .homes
                .contains(&acct),
            "the ambient write environment must carry the account home"
        );
        assert!(
            !protected_homes_from(|| None).contains(&acct),
            "control: with no account the injected home is not there"
        );
    }

    #[test]
    fn a_read_of_the_injected_account_homes_ssh_is_refused() {
        let scratch = tempdir().unwrap();
        let base = canonical_base(scratch.path());
        let acct = injected_account(&base);
        let project = tempdir().unwrap();
        let key = acct.join(".ssh/id_probe");
        let with = validate_read_path_in(
            key.to_str().unwrap(),
            Some(project.path()),
            &default_config(),
            &protected_homes_from(|| Some(acct.clone())),
        );
        assert!(
            with.as_ref()
                .is_err_and(|e| e.to_string().contains("protected location")),
            "reading {key:?} must be refused, got: {with:?}"
        );
        let without = validate_read_path_in(
            key.to_str().unwrap(),
            Some(project.path()),
            &default_config(),
            &protected_homes_from(|| None),
        );
        // Control: without the account lookup (and with this process's real `HOME` elsewhere) nothing
        // protects the injected home, which is exactly what the account lookup exists to prevent.
        assert!(without.is_ok(), "control: {without:?}");
    }

    #[test]
    fn a_write_to_the_injected_account_homes_ssh_is_denied_through_the_ambient_wiring() {
        let scratch = tempdir().unwrap();
        let base = canonical_base(scratch.path());
        let acct = injected_account(&base);
        let project = tempdir().unwrap();
        let target = acct.join(".ssh/authorized_keys");
        let decision = classify_write_path_in(
            target.to_str().unwrap(),
            project.path(),
            &default_config(),
            std::slice::from_ref(&acct),
            &WriteEnv::ambient_with(|| Some(acct.clone())),
        );
        assert!(
            matches!(&decision, WritePathDecision::Denied(m) if m.contains("protected location")),
            "{target:?} must be a deny-list refusal, got: {decision:?}"
        );
    }

    // ── every protected home, not just `$HOME` ──────────────────────────────────────────────────

    /// `base` canonicalized (a temp dir may itself sit behind a symlink), for expected values.
    fn canonical_base(scratch: &Path) -> PathBuf {
        std::fs::canonicalize(scratch).unwrap()
    }

    #[test]
    fn protected_homes_are_the_resolved_home_and_the_accounts_deduplicated() {
        let scratch = tempdir().unwrap();
        let base = canonical_base(scratch.path());
        let (a, b) = (base.join("a"), base.join("b"));
        assert_eq!(
            protected_homes_of(Some(a.clone()), Some(b.clone())),
            vec![a.clone(), b.clone()]
        );
        assert_eq!(
            protected_homes_of(None, Some(b.clone())),
            vec![b.clone()],
            "no usable $HOME: the account alone"
        );
        assert_eq!(
            protected_homes_of(Some(a.clone()), Some(a.clone())),
            vec![a.clone()],
            "one directory twice is one home"
        );
        assert_eq!(protected_homes_of(Some(a.clone()), None), vec![a]);
        assert!(protected_homes_of(None, None).is_empty());
    }

    /// A path that exists is canonicalized before the deny list judges it. A missing one was judged
    /// in its literal spelling only, so `<root>/link/id_probe.zzz` with `link -> ~/.ssh` passed, and
    /// the "path not found" hint of `symbols` and `tree` named the keys in `~/.ssh`.
    // mutation: judge `resolved` only in `validate_read_path_with`.
    #[cfg(unix)]
    #[test]
    fn a_missing_path_below_a_link_or_dotdot_into_the_deny_list_is_refused() {
        let scratch = tempdir().unwrap();
        let home = canonical_base(scratch.path()).join("home");
        std::fs::create_dir_all(home.join(".ssh")).unwrap();
        std::fs::create_dir_all(home.join("open")).unwrap();
        std::fs::write(home.join(".ssh/id_probe"), "x").unwrap();
        let project = tempdir().unwrap();
        std::os::unix::fs::symlink(home.join(".ssh"), project.path().join("link")).unwrap();
        std::os::unix::fs::symlink(home.join("open"), project.path().join("fine")).unwrap();
        let read = |raw: &str| {
            validate_read_path_in(
                raw,
                Some(project.path()),
                &default_config(),
                std::slice::from_ref(&home),
            )
        };

        let dotdot = format!("{}/open/../.ssh/id_probe.zzz", home.display());
        for raw in ["link/id_probe.zzz", "link/sub/id_probe", dotdot.as_str()] {
            let got = read(raw);
            assert!(
                got.as_ref()
                    .is_err_and(|e| e.to_string().contains("protected location")),
                "{raw} lands in a protected directory: {got:?}"
            );
        }
        // Controls: a missing path that lands elsewhere is allowed, and keeps its spelling.
        for raw in ["fine/no_such.rs", "no_such.rs"] {
            assert_eq!(read(raw).unwrap(), project.path().join(raw), "{raw}");
        }
    }

    /// A resolved deny list answers as `validate_read_path` answers. The list exists to be resolved
    /// once and asked many times; it must not become a second, different judge.
    #[test]
    fn a_resolved_deny_list_refuses_what_validate_read_path_refuses() {
        let list = ReadDenyList::resolve();
        let dir = tempfile::tempdir().unwrap();
        let plain = dir.path().join("plain.txt");
        std::fs::write(&plain, "x").unwrap();
        // `/etc/shadow` is on the default list on linux; the plain file is on no list.
        let probes = [
            Path::new("/etc/shadow").to_path_buf(),
            Path::new("/etc/gshadow").to_path_buf(),
            plain,
        ];
        for p in &probes {
            let direct =
                validate_read_path(&p.to_string_lossy(), None, &PathSecurityConfig::default())
                    .is_err();
            assert_eq!(list.refuses(p), direct, "{}", p.display());
        }
        #[cfg(target_os = "linux")]
        assert!(
            list.refuses(Path::new("/etc/shadow")),
            "the list must still refuse a path on it"
        );
        assert!(
            !list.refuses(&probes[2]),
            "the list must not refuse a path on no list"
        );
    }

    #[cfg(unix)]
    #[test]
    fn two_spellings_of_one_home_are_both_kept_but_collapse_to_one_canonical_home() {
        let scratch = tempdir().unwrap();
        let (real, link) = real_and_link(scratch.path());
        let canonical = std::fs::canonicalize(&real).unwrap();
        // The deny list needs both spellings (see `protected_homes_of`) ...
        assert_eq!(
            protected_homes_of(Some(link.clone()), Some(real)),
            vec![link.clone(), canonical.clone()],
            "the spelling as given, then the canonical one, each once"
        );
        // ... and every breadth check sees ONE home.
        let spellings = protected_homes_of(Some(link), None);
        assert_eq!(canonical_homes(&spellings), vec![canonical]);
    }

    /// `HOME` is a symlink to the real home and the deny entry is MISSING (`~/.aws` does not
    /// exist): the target `<link>/.aws/credentials` cannot be resolved, so it stays in the spelling
    /// the caller wrote, and only a deny entry expanded against that same spelling matches it.
    /// Canonicalizing the homes alone (as `protected_homes_of` first did) dropped that spelling, so
    /// the read side refused LESS than before (probe C2e of the review).
    #[cfg(unix)]
    #[test]
    fn a_missing_deny_entry_is_matched_under_the_symlink_spelling_of_the_home() {
        let scratch = tempdir().unwrap();
        let (_real, link) = real_and_link(scratch.path());
        let homes = protected_homes_of(Some(link.clone()), None);
        let denied = denied_paths_with(&homes, best_effort_canonicalize);
        let target = link.join(".aws/credentials");
        assert!(!target.exists(), "fixture: the entry must be missing");
        assert!(
            is_denied(&best_effort_canonicalize(&target), &denied),
            "{target:?} must be denied under the spelling the home was given in"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_read_through_a_symlinked_home_of_a_missing_deny_entry_is_refused() {
        // The same through the real `validate_read_path`, with the process `HOME` a symlink.
        let scratch = tempdir().unwrap();
        let base = std::fs::canonicalize(scratch.path()).unwrap();
        let (real, link) = real_and_link(&base);
        std::fs::create_dir_all(&real).unwrap();
        crate::platform::test_child::run(
            module_path!(),
            "a_read_through_a_symlinked_home_of_a_missing_deny_entry_is_refused",
            &[("HOME", Some(link.to_str().unwrap()))],
            || {
                let home = std::path::PathBuf::from(std::env::var("HOME").unwrap());
                let project = tempdir().unwrap();
                let target = home.join(".aws/credentials");
                let read = validate_read_path(
                    target.to_str().unwrap(),
                    Some(project.path()),
                    &default_config(),
                );
                assert!(
                    read.as_ref()
                        .is_err_and(|e| e.to_string().contains("protected location")),
                    "{target:?} must be refused, got: {read:?}"
                );
            },
        );
    }

    #[test]
    fn tilde_patterns_expand_against_every_home() {
        let homes = [PathBuf::from("/h/a"), PathBuf::from("/h/b")];
        assert_eq!(
            expand_home_all("~/.ssh", &homes),
            vec![PathBuf::from("/h/a/.ssh"), PathBuf::from("/h/b/.ssh")]
        );
        assert_eq!(
            expand_home_all("~", &homes),
            vec![PathBuf::from("/h/a"), PathBuf::from("/h/b")]
        );
        assert_eq!(
            expand_home_all("/etc/shadow", &homes),
            vec![PathBuf::from("/etc/shadow")],
            "a pattern with no `~` is not multiplied"
        );
        assert!(expand_home_all("~/.ssh", &[]).is_empty());
    }

    /// `[nowhere, real_home]`: `$HOME` names a directory that is not the account's home. The
    /// deny list must cover BOTH, under every root (here a session root over each home).
    #[test]
    fn the_write_deny_list_covers_every_protected_home() {
        let scratch = tempdir().unwrap();
        let base = canonical_base(scratch.path());
        let nowhere = base.join("nowhere");
        let real_home = base.join("real-home");
        std::fs::create_dir_all(real_home.join(".ssh")).unwrap();
        let project = tempdir().unwrap();
        let env = env_with_homes(&base.join("no-temp"), &[&nowhere, &real_home], None);
        for home in [&nowhere, &real_home] {
            for rel in [".ssh/authorized_keys", ".aws/credentials"] {
                let target = home.join(rel);
                let decision = classify_write_path_in(
                    target.to_str().unwrap(),
                    project.path(),
                    &default_config(),
                    std::slice::from_ref(home),
                    &env,
                );
                assert!(
                    matches!(&decision, WritePathDecision::Denied(m) if m.contains("protected location")),
                    "{target:?} must be a deny-list refusal, got: {decision:?}"
                );
            }
        }
    }

    /// The classifier holds each deny entry in two forms (`classify_write_path_in`), and each form
    /// must be expanded over EVERY home: a symlinked directory entry is matched by the fully
    /// resolved form only, a symlinked file entry by the leaf-as-written form only. The first home
    /// is `nowhere`, so a form built from the first home alone matches neither.
    #[cfg(unix)]
    #[test]
    fn the_write_deny_list_covers_a_symlinked_entry_of_every_protected_home() {
        let scratch = tempdir().unwrap();
        let base = canonical_base(scratch.path());
        let nowhere = base.join("nowhere");
        let real_home = base.join("real-home");
        std::fs::create_dir_all(real_home.join(".kube")).unwrap();
        // `~/.ssh -> <base>/data-ssh` (a symlinked DIRECTORY entry) ...
        std::fs::create_dir(base.join("data-ssh")).unwrap();
        std::os::unix::fs::symlink(base.join("data-ssh"), real_home.join(".ssh")).unwrap();
        // ... and `~/.kube/config -> config-prod` (a symlinked FILE entry).
        std::fs::write(real_home.join(".kube/config-prod"), "x").unwrap();
        std::os::unix::fs::symlink("config-prod", real_home.join(".kube/config")).unwrap();
        let project = tempdir().unwrap();
        let env = env_with_homes(&base.join("no-temp"), &[&nowhere, &real_home], None);
        for (target, root) in [
            (real_home.join(".ssh/authorized_keys"), real_home.clone()),
            (real_home.join(".kube/config"), real_home.join(".kube")),
        ] {
            let decision = classify_write_path_in(
                target.to_str().unwrap(),
                project.path(),
                &default_config(),
                &[root],
                &env,
            );
            assert!(
                matches!(&decision, WritePathDecision::Denied(m) if m.contains("protected location")),
                "{target:?} must be a deny-list refusal, got: {decision:?}"
            );
        }
    }

    #[test]
    fn a_temp_root_admits_nothing_inside_any_protected_home() {
        // The temp dir is above the SECOND home only: a guard that read the first home alone would
        // see no home under the temp root and admit `real_home/.bashrc`.
        let scratch = tempdir().unwrap();
        let base = canonical_base(scratch.path());
        let nowhere = base.join("elsewhere/nowhere");
        let temp = base.join("temp");
        let real_home = temp.join("real-home");
        std::fs::create_dir_all(&real_home).unwrap();
        let project = tempdir().unwrap();
        let env = env_with_homes(&temp, &[&nowhere, &real_home], None);
        let inside = real_home.join(".bashrc");
        let decision = classify_write_path_in(
            inside.to_str().unwrap(),
            project.path(),
            &default_config(),
            &[],
            &env,
        );
        assert!(
            matches!(&decision, WritePathDecision::OutsideRoot { .. }),
            "the temp root must not admit {inside:?}, got: {decision:?}"
        );
        let beside = temp.join("scratch.txt");
        let decision = classify_write_path_in(
            beside.to_str().unwrap(),
            project.path(),
            &default_config(),
            &[],
            &env,
        );
        assert!(
            matches!(&decision, WritePathDecision::Allowed(_)),
            "scratch beside the home stays writable, got: {decision:?}"
        );
    }

    #[test]
    fn a_cwd_above_any_protected_home_adds_no_root() {
        let scratch = tempdir().unwrap();
        let base = canonical_base(scratch.path());
        let nowhere = base.join("elsewhere/nowhere");
        let real_home = base.join("a/b/real-home");
        std::fs::create_dir_all(&real_home).unwrap();
        std::fs::create_dir_all(base.join("a/other")).unwrap();
        let cwd = base.join("a");
        let project = tempdir().unwrap();
        let env = env_with_homes(&base.join("no-temp"), &[&nowhere, &real_home], Some(&cwd));
        let target = cwd.join("other/x.txt");
        let decision = classify_write_path_in(
            target.to_str().unwrap(),
            project.path(),
            &default_config(),
            &[],
            &env,
        );
        assert!(
            matches!(&decision, WritePathDecision::OutsideRoot { .. }),
            "a cwd above the second home must not become a write root, got: {decision:?}"
        );
    }

    // ── `extra_write_roots` entries that are not absolute paths ─────────────────────────────────
    //
    // An empty entry resolved to the empty path, which `Path::starts_with` treats as a prefix of
    // EVERY path (F9a: every file on the filesystem outside the deny list was admitted), and `.`
    // resolved against the server's cwd. The config refuses both when it loads
    // (`validate_list_limits`); the classifier ignores them as well, because a config can change
    // after it was validated.

    fn extra_roots_config(roots: &[&str]) -> PathSecurityConfig {
        PathSecurityConfig {
            extra_write_roots: roots.iter().map(PathBuf::from).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn an_empty_extra_write_root_admits_nothing() {
        let scratch = tempdir().unwrap();
        let project = tempdir().unwrap();
        let target = scratch.path().join("x.txt");
        let decision = classify_write_path_in(
            target.to_str().unwrap(),
            project.path(),
            &extra_roots_config(&[""]),
            &[],
            &env_of(&scratch.path().join("no-temp"), None, None),
        );
        assert!(
            matches!(&decision, WritePathDecision::OutsideRoot { .. }),
            "an empty extra root must not become a root, got: {decision:?}"
        );
    }

    #[test]
    #[serial_test::serial]
    fn a_relative_extra_write_root_admits_nothing() {
        // `.` is resolved against the process cwd; the target is built from that same cwd.
        let cwd = std::env::current_dir().unwrap();
        let target = cwd.join("ce_relative_extra_root_probe.txt");
        let project = tempdir().unwrap();
        for entry in [".", "sub/dir", "~/elsewhere"] {
            let decision = classify_write_path_in(
                target.to_str().unwrap(),
                project.path(),
                &extra_roots_config(&[entry]),
                &[],
                &env_of(Path::new("/nonexistent-temp"), None, None),
            );
            assert!(
                matches!(&decision, WritePathDecision::OutsideRoot { .. }),
                "the relative extra root {entry:?} must not become a root, got: {decision:?}"
            );
        }
    }

    #[test]
    fn an_absolute_extra_write_root_beside_an_unusable_one_still_works() {
        let scratch = tempdir().unwrap();
        let project = tempdir().unwrap();
        let root = scratch.path().join("shared");
        std::fs::create_dir(&root).unwrap();
        let target = root.join("x.txt");
        let root_str = root.to_str().unwrap();
        let decision = classify_write_path_in(
            target.to_str().unwrap(),
            project.path(),
            &extra_roots_config(&["", ".", root_str]),
            &[],
            &env_of(&scratch.path().join("no-temp"), None, None),
        );
        assert!(
            matches!(&decision, WritePathDecision::Allowed(_)),
            "the absolute entry must keep working, got: {decision:?}"
        );
    }

    #[test]
    #[serial_test::serial]
    fn classify_outside_root_is_outsideroot() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let cfg = PathSecurityConfig::default();
        // /var is outside the project root, the temp dir, and cwd.
        let decision = classify_write_path("/var/ce_classify_test/x.rs", root, &cfg, &[]);
        assert!(
            matches!(decision, WritePathDecision::OutsideRoot { .. }),
            "got: {decision:?}"
        );
    }

    /// A file directly in a directory that cannot be approved (`/`, a home, a directory above a
    /// home) must not be answered with an `@ack_*` handle to replay, a replay certain to be
    /// refused as too broad: a dead end (`F8b`), found for hosts whose `$HOME` is their temp
    /// dir. The denial must not name a handle, and must say what is true instead.
    #[test]
    #[serial_test::serial]
    fn a_denial_does_not_name_a_handle_whose_replay_is_certain_to_be_refused() {
        let tmp = tempdir().unwrap();
        let msg = validate_write_path("/ce_probe_x.rs", tmp.path(), &default_config(), &[])
            .expect_err("a path outside the project root must be denied")
            .to_string();

        assert!(
            !msg.contains("re-run the call with that handle"),
            "no handle is minted for `/`: {msg}"
        );
        assert!(
            msg.contains("filesystem root") && msg.contains("subdirectory"),
            "say why, and what can work: {msg}"
        );
    }

    /// What is true for each refused case, with injected homes: a file directly in the filesystem
    /// root, in a protected home, or in a directory above one cannot be approved at all, and the
    /// denial must say so instead of naming a handle or telling the reader to "write into a
    /// subdirectory of it" (wrong for `~/.bashrc`, which IS the file). A file in a subdirectory
    /// that an approval accepts still gets the `@ack_*` handle.
    #[test]
    fn a_denial_says_what_is_true_for_each_directory_an_approval_refuses() {
        let scratch = tempdir().unwrap();
        let base = canonical_base(scratch.path());
        let home = base.join("a/b/home");
        std::fs::create_dir_all(home.join("projects")).unwrap();
        let project = tempdir().unwrap();
        let env = env_of(&base.join("no-temp"), Some(&home), None);
        let denial = |target: &Path| {
            validate_write_path_in(
                target.to_str().unwrap(),
                project.path(),
                &default_config(),
                &[],
                &env,
            )
            .expect_err("outside every root, so denied")
            .to_string()
        };

        // A file directly in the filesystem root.
        let msg = denial(Path::new("/ce_probe_x.rs"));
        assert!(
            !msg.contains("re-run the call with that handle"),
            "names a handle that cannot be replayed: {msg}"
        );
        assert!(msg.contains("filesystem root"), "{msg}");
        assert!(msg.contains("only a file inside a subdirectory"), "{msg}");

        // A file directly in the home: `~/.bashrc`.
        let msg = denial(&home.join(".bashrc"));
        assert!(
            !msg.contains("re-run the call with that handle"),
            "names a handle that cannot be replayed: {msg}"
        );
        assert!(msg.contains("directly in the home directory"), "{msg}");
        assert!(
            !msg.contains("Write into a subdirectory of it"),
            "`~/.bashrc` is the file itself; that advice is wrong for it: {msg}"
        );

        // A file directly in a directory above the home.
        let above = base.join("a");
        let msg = denial(&above.join("x.txt"));
        assert!(
            !msg.contains("re-run the call with that handle"),
            "names a handle that cannot be replayed: {msg}"
        );
        assert!(msg.contains("which contains the home directory"), "{msg}");

        // A file in a subdirectory of the home: approvable, so the handle is named.
        let target = home.join("projects/x.txt");
        let msg = denial(&target);
        assert!(
            msg.contains("re-run the call with that handle"),
            "an approvable directory must still name the handle: {msg}"
        );
    }

    /// With two homes, one of them the very directory the file is in and the other somewhere below
    /// it (`$HOME` set wrong, F2e), the denial names the home the file is directly in.
    #[test]
    fn a_denial_names_the_home_the_file_is_directly_in_when_there_are_two() {
        let scratch = tempdir().unwrap();
        let base = canonical_base(scratch.path());
        let below = base.join("real-home/deeper/wrong-home");
        let real_home = base.join("real-home");
        std::fs::create_dir_all(&below).unwrap();
        let project = tempdir().unwrap();
        let env = env_with_homes(&base.join("no-temp"), &[&below, &real_home], None);
        let target = real_home.join(".bashrc");
        let msg = validate_write_path_in(
            target.to_str().unwrap(),
            project.path(),
            &default_config(),
            &[],
            &env,
        )
        .expect_err("outside every root, so denied")
        .to_string();
        assert!(
            msg.contains(&format!(
                "directly in the home directory '{}'",
                real_home.display()
            )),
            "{msg}"
        );
    }

    /// A write denial must hand back a corrective action the reader can *execute*: the
    /// `@ack_*` handle that `edit_file`, `create_file` and `edit_code` mint for the same write.
    ///
    /// See `docs/issues/archive/2026-08-15-write-scope-denial-does-not-name-approve-write.md`.
    #[test]
    #[serial_test::serial]
    fn write_denial_names_the_ack_handle_the_write_tools_mint() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = PathSecurityConfig::default();
        let err = validate_write_path("/var/ce_denial_msg/x.rs", tmp.path(), &cfg, &[])
            .expect_err("a path outside the project root must be denied");
        let msg = err.to_string();

        // Keeps `usage::db::normalize_err_family` classifying this as write_scope_denied.
        assert!(msg.contains("write denied"), "{msg}");
        assert!(msg.contains("'/var/ce_denial_msg/x.rs'"), "{msg}");
        assert!(
            msg.contains("@ack_*") && msg.contains("as path"),
            "the denial must say what to do with the handle: {msg}"
        );
        assert!(
            !msg.contains("approve_"),
            "no approval tool is named: {msg}"
        );
    }

    /// The hard denials share the `write_scope_denied` family with the approvable case, so
    /// they must say that no handle will help — otherwise a reader who has learned
    /// "write denied → re-run with the @ack_* handle" spends a call finding out.
    ///
    /// **Unix-only, and that is a platform semantic rather than a skip.** The fixture needs
    /// `..` to SURVIVE canonicalization, which happens only when an intermediate directory
    /// does not exist. Windows normalizes `..` lexically instead, without consulting the
    /// filesystem, so this input lands on `<root>/escape.rs` and is allowed — measured under
    /// wine 2026-08-26 as `Allowed("\\?\C:\…\.tmpC5EDa4\escape.rs")`. The *decision* is
    /// correct on both platforms; only this arm's MESSAGE contract is unreachable on Windows,
    /// and the sibling below pins the difference instead of leaving it implicit.
    #[cfg(not(windows))]
    #[test]
    #[serial_test::serial]
    fn hard_denials_say_that_no_ack_handle_will_help() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = PathSecurityConfig::default();

        // `..` only survives canonicalization when the FINAL directory it resolves
        // to (after collapsing `..`) still doesn't exist — not merely when an
        // intermediate segment is missing. On Windows, `CreateFileW`'s NT path
        // translation lexically collapses `dir/..` pairs before any filesystem
        // lookup happens, so a single missing intermediate (`no-such-dir-xyz/..`)
        // resolves cleanly there even though it fails on POSIX's component-wise
        // `readdir` walk. Nesting a SECOND missing directory after the collapse
        // (`.../also-missing/`) defeats both: Windows collapses the first `..`
        // and then fails to canonicalize `also-missing` (which genuinely doesn't
        // exist), and POSIX fails at `no-such-dir-xyz` before ever reaching `..`.
        // Either way `best_effort_canonicalize` falls back to the raw, unresolved
        // path, so this input takes the hard-Denied arm on every platform.
        let decision = classify_write_path(
            "no-such-dir-xyz/../also-missing/escape.rs",
            tmp.path(),
            &cfg,
            &[],
        );
        let WritePathDecision::Denied(msg) = decision else {
            // If this ever classifies differently the message contract still needs a home;
            // fail loudly rather than skipping the assertion — and NAME what it got, since
            // "not Denied" has more than one value and a bare panic sends the reader off to
            // re-derive which arm fired. Windows is where this bites, and the answer there
            // may be that a different fixture is needed rather than a different assertion.
            panic!("an unresolved '..' must be a hard Denied, not approvable; got: {decision:?}");
        };
        assert!(
            msg.contains("No @ack_* handle can grant this"),
            "an unapprovable denial must say so: {msg}"
        );
    }

    /// The Windows half of the split above. Pinned rather than skipped: if Windows ever
    /// stops normalizing `..` lexically, the unresolved-`..` arm becomes reachable there,
    /// this test fails, and that is the signal to re-unify the two rather than a mystery.
    #[cfg(windows)]
    #[test]
    #[serial_test::serial]
    fn windows_resolves_dotdot_lexically_so_the_unresolved_arm_is_unreachable() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = PathSecurityConfig::default();
        let decision = classify_write_path("no-such-dir-xyz/../escape.rs", tmp.path(), &cfg, &[]);
        assert!(
            matches!(&decision, WritePathDecision::Allowed(p) if p.ends_with("escape.rs")),
            "Windows normalizes `..` without touching the filesystem, so this must resolve \
             INSIDE the root and be allowed: {decision:?}"
        );
    }

    #[test]
    #[serial_test::serial]
    fn classify_empty_is_denied() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = PathSecurityConfig::default();
        let decision = classify_write_path("", tmp.path(), &cfg, &[]);
        assert!(
            matches!(decision, WritePathDecision::Denied(_)),
            "got: {decision:?}"
        );
    }

    #[test]
    #[serial_test::serial]
    fn validate_write_path_still_bails_outside_naming_the_ack_handle() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = PathSecurityConfig::default();
        let err = validate_write_path("/var/ce_classify_test/x.rs", tmp.path(), &cfg, &[])
            .unwrap_err()
            .to_string();
        assert!(err.contains("is outside the project root"), "got: {err}");
        assert!(err.contains("@ack_"), "got: {err}");
    }

    // ── Commit-message backtick gate ─────────────────────────────────────
    //
    // Every fixture below is a shape taken from `.codescout/usage.db` (9,790
    // `run_command` calls), not invented. The gate's whole difficulty is that the
    // dangerous shape and the safe one differ only in quoting.

    /// `door_shell_hazard` over every shape the design names. Each row is one decision: a
    /// quoted or escaped delimiter and single-quoted JSON are safe, a bare delimiter and a
    /// double-quoted JSON argument with a backtick or `$` are not, and only a command that
    /// really runs `codescout call` / `codescout box` is examined.
    #[test]
    fn door_shell_hazard_table() {
        use DoorShellHazard::*;
        let heredoc = |d: &str| {
            Some(UnquotedHeredoc {
                delimiter: d.to_string(),
            })
        };
        let rows: Vec<(&str, Option<DoorShellHazard>)> = vec![
            (
                "codescout call doc '{\"action\":\"update\",\"id\":\"x\"}' --text body - <<'EOF'\nC:\\temp `x` $HOME\nEOF",
                None,
            ),
            (
                "codescout call doc '{\"action\":\"update\",\"id\":\"x\"}' --text body - <<EOF\nbody\nEOF",
                None,
            ),
            (
                "codescout call doc '{\"action\":\"update\",\"id\":\"x\"}' --text body - <<-END\nbody\nEND",
                None,
            ),
            ("cat <<EOF | codescout call doc -\n{}\nEOF", None),
            (
                "cat > d.md <<EOF\nx\nEOF\ncodescout call doc '{\"action\":\"update\",\"id\":\"x\"}' --text body d.md",
                None,
            ),
            (
                "codescout call doc \"{\\\"action\\\":\\\"create\\\",\\\"body\\\":\\\"run `ls`\\\"}\"",
                Some(DoubleQuotedJson {
                    excerpt: String::new(),
                }),
            ),
            (
                "codescout call doc \"{\\\"action\\\":\\\"create\\\",\\\"body\\\":\\\"$HOME\\\"}\"",
                Some(DoubleQuotedJson {
                    excerpt: String::new(),
                }),
            ),
            ("codescout call doc '{\"action\":\"find\"}' --project \"$PWD\"", None),
            (
                "codescout box horizon add '{\"title\":\"x\"}' --text body - <<EOF\nb\nEOF",
                None,
            ),
            ("./target/debug/codescout call doc - <<EOF\n{}\nEOF", None),
            ("codescout call doc '{\"body\":\"write <<EOF here\"}'", None),
            (
                "git commit -F - <<EOF\nmentions codescout call doc\nEOF",
                None,
            ),
            ("cat <<EOF > notes.md\nx\nEOF", None),
            ("codescout call doc <<\\EOF\n{}\nEOF", None),
            ("codescout call doc '{}' <<< x", None),
            ("codescout call doc - <<\"EOF\"\n{}\nEOF", None),
            (
                "echo \"see codescout box docs\"; cat <<EOF >f\nx\nEOF",
                None,
            ),
            // `codescout doc create|update`: the short form of the door.
            (
                "codescout doc create --kind spec --title t --rel-path docs/x.md --body - <<'EOF'\nb `x` $y\nEOF",
                None,
            ),
            (
                "codescout doc create --kind spec --title t --rel-path docs/x.md --body - <<EOF\nb `x` $y\nEOF",
                heredoc("EOF"),
            ),
            ("./target/debug/codescout doc update ID --body - <<EOF\nb\nEOF", None),
            (
                "codescout doc update ID --body \"run `ls`\"",
                Some(DoubleQuotedBody {
                    excerpt: String::new(),
                }),
            ),
            (
                "codescout doc update ID --body=\"$HOME\"",
                Some(DoubleQuotedBody {
                    excerpt: String::new(),
                }),
            ),
            ("codescout doc update ID --body 'run `ls`'", None),
            ("codescout doc update ID --body \"plain text\"", None),
            ("codescout doc update ID --title \"$X\" --body -", None),
            ("codescout doc get ID --heading \"## A `x`\"", None),
            ("codescout doc find --semantic \"a `b`\"", None),
            ("codescout doc get ID <<EOF\nx\nEOF", None),
            ("echo \"run codescout doc create\"", None),
            ("codescout call doc '{}' --body \"$HOME\"", None),
            // Only call/box judge a double-quoted JSON word; a doc verb's other
            // arguments stay unexamined, and a `{`-led body is judged as a body.
            ("codescout doc update ID --patch-params \"{\\\"a\\\":\\\"$V\\\"}\"", None),
            ("codescout doc update ID --title \"{$X}\"", None),
            (
                "codescout doc update ID --body \"{$x}\"",
                Some(DoubleQuotedBody {
                    excerpt: String::new(),
                }),
            ),
            (
                "codescout doc create --kind spec --title t --rel-path docs/x.md --body \"a `x`\"",
                Some(DoubleQuotedBody {
                    excerpt: String::new(),
                }),
            ),
            ];
        let mut wrong = Vec::new();
        for (cmd, want) in rows {
            let got = door_shell_refusal(cmd).map(|(hazard, _)| hazard);
            // The excerpt text is pinned separately; the table pins the variant.
            let same = match (&got, &want) {
                (Some(DoubleQuotedJson { .. }), Some(DoubleQuotedJson { .. })) => true,
                (Some(DoubleQuotedBody { .. }), Some(DoubleQuotedBody { .. })) => true,
                (g, w) => g == w,
            };
            if !same {
                wrong.push(format!("command {cmd:?}: expected {want:?}, got {got:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// The door gate with its exemption, over the rows past `door_shell_hazard_table` that the
    /// companion guard (`hooks/door-shell-guard.test.sh`) carries too: the same commands and the
    /// same verdicts.
    #[test]
    fn door_shell_refusal_rows_shared_with_the_companion_guard() {
        let rows: &[(&str, Option<&str>)] = &[
            // a here-string with a quoted word is no opener, so K is set before the tail
            ("cat <<<'x'; K=1; codescout call doc \"{$K}\"", None),
            // a body line that ends in a backslash before the terminator
            ("codescout call doc - <<EOF\nfoo \\\nEOF\n`date`\nEOF", Some("UnquotedHeredoc")),
            // the same with <<-
            ("codescout call doc - <<-EOF\nfoo \\\nEOF\n`date`\nEOF", Some("UnquotedHeredoc")),
            // $, backslash-newline, then ( in a body
            ("codescout call doc - <<EOF\n$\\\n(date)\nEOF", Some("UnquotedHeredoc")),
            // the same in a JSON word
            ("codescout call doc \"{$\\\n(date)}\"", Some("DoubleQuotedJson")),
            // a known name followed by backslash-newline
            ("K=1; codescout call doc - <<EOF\n$K\\\nB\nEOF", Some("UnquotedHeredoc")),
            // an opener line left open by $(
            ("codescout box b add --text body - <<EOF --title $(echo a\nEOF\n)\n`date`\nEOF", Some("UnquotedHeredoc")),
            // <<=A is an opener
            ("cat <<=A - <<EOF | codescout call doc -\nEOF\n=A\n`date`\nEOF", Some("UnquotedHeredoc")),
            // a quoted opener continued, then a bare one
            ("cat <<\\A \\\n - <<EOF | codescout call doc -\nx\nA\n`date`\nEOF", Some("UnquotedHeredoc")),
            // an indented EOF does not end the body
            ("codescout call doc - <<EOF\n    EOF\n`date`\nEOF", Some("UnquotedHeredoc")),
            // EOF with a trailing space does not end the body
            ("codescout call doc - <<EOF\nEOF \n$(date)\nEOF", Some("UnquotedHeredoc")),
            // a delimiter with a dash
            ("codescout call doc - <<EOF-1\nEOF\n$(date)\nEOF-1", Some("UnquotedHeredoc")),
            // quotes nested in ${K:+} in a JSON word
            ("K=1; codescout call doc \"{\\\"a\\\":\\\"${K:+\" `date` \"}\\\"}\"", Some("DoubleQuotedJson")),
            // an opener line that leaves a quote open
            ("codescout box b add --text body - <<EOF --title \"a\nEOF\nb\"\n$(date)\nEOF", Some("UnquotedHeredoc")),
            // a carriage return in the delimiter
            ("codescout call doc - <<EOF\r\nEOF\n$(date)\nEOF\r\n", Some("UnquotedHeredoc")),
            // $[ ] arithmetic
            ("codescout call doc - <<EOF\n$[1+1]\nEOF", Some("UnquotedHeredoc")),
            // a delimiter that is a digit
            ("cat <<1 | codescout call doc -\n`date`\n1\ncat <<EOF\nx\nEOF", Some("UnquotedHeredoc")),
            // << and backslash-newline
            ("codescout call doc - <<\\\nEOF\n`date`\nEOF", Some("UnquotedHeredoc")),
            // a name set only in a comment
            ("# K=1\ncodescout call doc - <<EOF\n$K\nEOF", Some("UnquotedHeredoc")),
            // a name set only as an argument
            ("echo K=1; codescout call doc - <<EOF\n$K\nEOF", Some("UnquotedHeredoc")),
            // a name set only as an option value
            ("awk -v K=3 x; codescout call doc - <<EOF\n$K\nEOF", Some("UnquotedHeredoc")),
            // read only as an argument
            ("echo read K; codescout call doc - <<EOF\n$K\nEOF", Some("UnquotedHeredoc")),
            // a name set only in the body
            ("codescout call doc - <<EOF\nK=1\necho $K\nEOF", Some("UnquotedHeredoc")),
            // a body with nothing to expand
            ("codescout call doc - <<EOF\nbody\nEOF", None),
            // a known name and escaped backticks
            ("K=x; codescout box b close $K done --text reason - <<EOF\n$K \\`a\\`\nEOF", None),
            // a name set by $(…) before the heredoc, and a lone $
            ("S=$(git rev-parse HEAD)\ncodescout box b edit --text body - <<EOF\nat $S, 5 $ each\nEOF", None),
            // a known name in a JSON word
            ("ID=x; codescout call doc \"{\\\"id\\\":\\\"$ID\\\"}\"", None),
            // the name of a for loop, after do
            ("for f in a b; do codescout call doc \"{\\\"id\\\":\\\"$f\\\"}\"; done", None),
            // known name and a raw backtick
            ("K=x; codescout box b close $K done --text reason - <<EOF\n$K `q`\nEOF", Some("UnquotedHeredoc")),
            // a name set only after the heredoc
            ("codescout call doc - <<EOF\n$K\nEOF\nK=x", Some("UnquotedHeredoc")),
            // a name set only inside a quoted echo
            ("echo \"set K=1\"; codescout call doc - <<EOF\n$K\nEOF", Some("UnquotedHeredoc")),
            // command substitution in the body
            ("codescout call doc - <<EOF\n$(git rev-parse HEAD)\nEOF", Some("UnquotedHeredoc")),
            // a positional parameter in the body
            ("codescout call doc - <<EOF\ncost $5\nEOF", Some("UnquotedHeredoc")),
            // a lone $ in the body
            ("codescout call doc - <<EOF\n5 $ each\nEOF", None),
            // a literal $ does not skip the backtick after it
            ("codescout call doc - <<EOF\na $`date`\nEOF", Some("UnquotedHeredoc")),
            // $@ in the body
            ("codescout call doc - <<EOF\na $@\nEOF", Some("UnquotedHeredoc")),
            // $* in the body
            ("codescout call doc - <<EOF\na $*\nEOF", Some("UnquotedHeredoc")),
            // $# in the body
            ("codescout call doc - <<EOF\na $#\nEOF", Some("UnquotedHeredoc")),
            // $? in the body
            ("codescout call doc - <<EOF\na $?\nEOF", Some("UnquotedHeredoc")),
            // $$ in the body
            ("codescout call doc - <<EOF\na $$\nEOF", Some("UnquotedHeredoc")),
            // $! in the body
            ("codescout call doc - <<EOF\na $!\nEOF", Some("UnquotedHeredoc")),
            // $- in the body
            ("codescout call doc - <<EOF\na $-\nEOF", Some("UnquotedHeredoc")),
            // ${K} with K set
            ("K=1; codescout call doc - <<EOF\n${K}\nEOF", None),
            // ${K:-$(date)} with K set
            ("K=1; codescout call doc - <<EOF\n${K:-$(date)}\nEOF", Some("UnquotedHeredoc")),
            // ${K:-x} with K set
            ("K=1; codescout call doc - <<EOF\n${K:-x}\nEOF", Some("UnquotedHeredoc")),
            // ${K} followed by backslash-newline
            ("K=1; codescout call doc - <<EOF\n${K}\\\nB\nEOF", Some("UnquotedHeredoc")),
            // arithmetic in the body
            ("codescout call doc - <<EOF\n$((1+1))\nEOF", Some("UnquotedHeredoc")),
            // names set after then, else, export and local
            ("if true; then A=1; else B=2; fi; export C=3; f() { local D=4; codescout call doc \"{$A $B $C $D}\"; }", None),
            // read and += set a name
            ("read -r g h; i+=1; codescout call doc - <<EOF\n$g $h $i\nEOF", None),
            // a literal $ before one backtick
            ("codescout call doc - <<EOF\n5 $`\nEOF", Some("UnquotedHeredoc")),
            // a name set after quoted heredocs
            ("cat <<'A'\nx\nA\ncat <<\"B\"\ny\nB\ncat <<\\C\nz\nC\nK=1; codescout call doc - <<EOF\n$K\nEOF", None),
            // an opener split by backslash-newline, before a JSON word with a known name
            ("K=1\ncodescout call doc - <\\\n<EOF\n`date`\nEOF\ncodescout call doc \"{$K}\"", Some("UnquotedHeredoc")),
            // IFS= read at the start sets a name
            ("IFS= read -r line <f; codescout call doc \"{$line}\"", None),
            // while IFS= read sets a name
            ("while IFS= read -r line; do codescout call doc \"{$line}\"; done <f", None),
            // read takes names from its own line only
            ("read a\nK b; codescout call doc - <<EOF\n$K\nEOF", Some("UnquotedHeredoc")),
            // a name set after a quoted mention of an opener
            ("codescout box b add --title 'about <<X'; K=1; codescout call doc - <<EOF\n$K\nEOF", Some("UnquotedHeredoc")),
            // a later $(…) keeps the refusal
            ("codescout call doc - <<-EOF\n\tb\n\tEOF\necho `date`", Some("UnquotedHeredoc")),
            // a tab-indented EOF does not end a << body
            ("codescout call doc - <<EOF\n\tEOF\n$(date)\nEOF", Some("UnquotedHeredoc")),
            // a space-indented EOF does not end a <<- body
            ("codescout call doc - <<-EOF\n  EOF\n$(date)\nEOF", Some("UnquotedHeredoc")),
            // a live heredoc of another command, then a box verb
            ("git commit -F - <<EOF\nrun `date`\nEOF\ncodescout box list", Some("UnquotedHeredoc")),
            // <<\A and a bare opener on one line
            ("cat <<\\A <<EOF | codescout call doc -\na\nA\n$(date)\nEOF", Some("UnquotedHeredoc")),
            // a pipe at the end of the opener line
            ("cat <<EOF |\n$(date)\nEOF\ncodescout call doc -", Some("UnquotedHeredoc")),
            // a second opener whose delimiter is a digit
            ("cat <<1 - <<EOF | codescout call doc -\nEOF\n1\n$(date)\nEOF", Some("UnquotedHeredoc")),
            // no terminator and nothing to expand
            ("codescout call doc - <<EOF\nbody", None),
            // a continued opener line and nothing to expand
            ("codescout call doc - <<EOF \\\n--json\nbody\nEOF", None),
            // two bare openers and nothing to expand
            ("cat <<A - <<B | codescout call doc -\na\nA\nb\nB", None),
            // a here-string beside the opener, nothing to expand
            ("codescout call doc - <<EOF <<< x\nbody\nEOF", None),
            // a two-line --title before the opener
            ("codescout box b add --title \"a\nb\" --text body - <<EOF\nplain\nEOF", None),
            // a known name in a JSON word, set on an earlier line
            ("ID=x\ncodescout call doc \"{\\\"id\\\":\\\"${ID}\\\"}\"", None),
            // a name set only in a comment, JSON word
            ("# K=1\ncodescout call doc \"{$K}\"", Some("DoubleQuotedJson")),
            // a name set only as an argument, JSON word
            ("echo K=1; codescout call doc \"{$K}\"", Some("DoubleQuotedJson")),
            // a known name followed by backslash-newline, JSON word
            ("K=1; codescout call doc \"{$K\\\nB}\"", Some("DoubleQuotedJson")),
            // $[ ] arithmetic, JSON word
            ("codescout call doc \"{$[1+1]}\"", Some("DoubleQuotedJson")),
            // an escaped < before <<EOF
            ("K=1; codescout call doc - \\<<<EOF\n`date`\nEOF\ncodescout call doc \"{$K}\"", Some("UnquotedHeredoc")),
            // echo undo sets nothing: do is a whole word
            ("echo undo K=1; codescout call doc - <<EOF\n$K\nEOF", Some("UnquotedHeredoc")),
            // a <<- quoted heredoc before the name is set
            ("cat <<-'A'\nx\nA\nK=1; codescout call doc - <<EOF\n$K\nEOF", None),
            // --body quotes a heredoc example, then a backtick
            ("codescout doc update ID --body \"Example:\n    cat <<EOF > f\n    x\n    EOF\nthen `date`\n\"", Some("DoubleQuotedBody")),
            // the same with a quoted delimiter
            ("codescout doc update ID --body \"Example:\n    cat <<'EOF' > f\n    x\n    EOF\nthen `date`\n\"", Some("DoubleQuotedBody")),
            // doc update, a known name in a double-quoted --body
            ("B=x; codescout doc update ID --body \"$B\"", None),
            // doc update, $, backslash-newline, then ( in --body
            ("codescout doc update ID --body \"$\\\n(date)\"", Some("DoubleQuotedBody")),
            // doc update, a known name followed by backslash-newline in --body
            ("K=1; codescout doc update ID --body \"$K\\\nB\"", Some("DoubleQuotedBody")),
            // doc update, a name set only in a comment
            ("# K=1\ncodescout doc update ID --body \"$K\"", Some("DoubleQuotedBody")),
            // doc update, a name set only as an argument
            ("echo K=1; codescout doc update ID --body=\"$K\"", Some("DoubleQuotedBody")),
            // doc update, $[ ] arithmetic in --body
            ("codescout doc update ID --body \"$[1+1]\"", Some("DoubleQuotedBody")),
            // doc update, a live --body= before a JSON word with a known name
            ("K=1; codescout doc update I --body=\"`date`\"\ncodescout call doc \"{$K}\"", Some("DoubleQuotedBody")),
        ];
        let mut wrong = Vec::new();
        for (cmd, want) in rows {
            let got = door_shell_refusal(cmd).map(|(hazard, _)| format!("{hazard:?}"));
            let kind = got.as_deref().map(|d| d.split(' ').next().unwrap_or(d));
            if kind != *want {
                wrong.push(format!("command {cmd:?}: expected {want:?}, got {got:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// `<<word`, a body and a terminator, as the door reads them on stdin.
    fn door_heredoc(word: &str, body: &str, end: &str) -> String {
        format!("codescout box scratch add --kind note --text body - <<{word}\n{body}\n{end}")
    }

    /// What the shell reads as an opener: quotes, comments, `$(…)`, arithmetic and the delimiter
    /// word, each checked in bash 5.3.
    #[test]
    fn door_shell_hazard_reads_quotes_comments_and_delimiters_as_the_shell_does() {
        use DoorShellHazard::UnquotedHeredoc;
        let live = door_heredoc("EOF", "`id`", "EOF");
        let quoted = door_heredoc("'EOF'", "`id`", "EOF");
        let rows: Vec<(String, Option<&str>)> = vec![
            // an opener that is only text
            (format!("echo 'use <<X'\n{live}"), Some("EOF")),
            (format!("echo \"use <<X\"\n{live}"), Some("EOF")),
            (format!("echo \\<\\<X\n{live}"), Some("EOF")),
            (format!("echo 'a\ncat <<X\nb'\n{live}"), Some("EOF")),
            (format!("# <<EOF\n{live}"), Some("EOF")),
            (format!("true;# <<X\n{live}"), Some("EOF")),
            (format!("echo 'use <<X'\n{quoted}"), None),
            ("# codescout box list\ncat <<EOF\n`id`\nEOF".into(), None),
            // quotes that open nothing
            (format!("true # the box's entries\n{live}"), Some("EOF")),
            (format!("true # the box's entries\n{quoted}"), None),
            (format!("echo a#'b\n# <<X'\n{live}"), Some("EOF")),
            (format!("echo a \\\n# don't\n{live}"), Some("EOF")),
            (format!("echo $'don\\'t'\n{live}"), Some("EOF")),
            (format!("echo $'don\\'t'\n{quoted}"), None),
            (format!("echo \"a $'b\"\n{live}"), Some("EOF")),
            (format!("cat <<\\A\nit's\nA\n{live}"), Some("EOF")),
            // the delimiter word
            (door_heredoc("1", "`id`", "1"), Some("1")),
            (door_heredoc("0", "`id`", "0"), Some("0")),
            (door_heredoc("EOF-2", "`id`", "EOF-2"), Some("EOF-2")),
            (door_heredoc("é", "`id`", "é"), Some("é")),
            (door_heredoc("E\\\nOF", "`id`", "EOF"), Some("EOF")),
            (door_heredoc("'1'", "`id`", "1"), None),
            (door_heredoc("\"1\"", "`id`", "1"), None),
            (door_heredoc("\\1", "`id`", "1"), None),
            (door_heredoc("\\EOF", "`id`", "EOF"), None),
            (door_heredoc("E'O'F", "`id`", "EOF"), None),
            (door_heredoc("E\\OF", "`id`", "EOF"), None),
            (door_heredoc("'A B'", "`id`", "A B"), None),
            (door_heredoc("$'EOF'", "`id`", "EOF"), None),
            (door_heredoc("'EOF-2'", "EOF\n`id`", "EOF-2"), None),
            (door_heredoc("''", "`id`", ""), None),
            // an indented terminator does not end the body; `<<-` strips tabs only
            (door_heredoc("'EOF'", "  EOF\ncat <<X\n`id`\nX", "EOF"), None),
            (format!("cat <<-'A'\n A\n\tA\n{live}"), Some("EOF")),
            // a backslash-newline joins the lines of a bare body before the comparison
            (format!("cat <<A\nx \\\nA\nit's\nA\n{live}"), Some("A")),
            (format!("cat <<'A'\nx \\\nA\n{live}"), Some("EOF")),
            // more than one opener on a line
            (
                "cat <<'A' && codescout box b add --text body - <<B\na\nA\n`id`\nB".into(),
                Some("B"),
            ),
            (
                "cat <<'A' && codescout box b add --text body - <<'B'\na\nA\n`id`\nB".into(),
                None,
            ),
            (format!("cat <<'A' <<'B'\nit's\nA\nit's\nB\n{live}"), Some("EOF")),
            (format!("cat <<<word; {live}"), Some("EOF")),
            (
                "codescout box b add --text body - <<'EOF' <<<word\n`id` it's\nEOF\ntrue".into(),
                None,
            ),
            // a substitution starts fresh quote rules, also inside double quotes
            (
                format!("git commit -m \"$(cat <<'EOF'\nsay \"hi, it's\nEOF\n)\"\n{live}"),
                Some("EOF"),
            ),
            (
                format!("git commit -m \"$(cat <<'EOF'\nsay \"hi, it's\nEOF\n)\"\n{quoted}"),
                None,
            ),
            (
                "git commit -m \"$(cat <<'EOF'\n\"hi\"\ncodescout box list <<X\nEOF\n)\"; cat <<EOF\n`id`\nEOF".into(),
                None,
            ),
            (format!("x=$(cat <<'EOF'\nit's\nEOF)\n{live}"), Some("EOF")),
            (format!("x=$(cat <<'A')\nit's\nA\n{live}"), Some("EOF")),
            (format!("cat <<'A' - <(cat <<'B'\nit's\nB\n)\nit's\nA\n{live}"), Some("EOF")),
            (format!("echo \"$(echo \"it's\")\"\n{live}"), Some("EOF")),
            (format!("x=\"$({live}\n)\""), Some("EOF")),
            (format!("x=\"$({quoted}\n)\""), None),
            (
                format!("echo \"a `echo don\\'t` b\" \"`echo \"it's\"`\"\n{live}"),
                Some("EOF"),
            ),
            (format!("x=`cat <<'A'\nit's\nA`\n{live}"), Some("EOF")),
            (format!("x=`echo a # don't`\n{live}"), Some("EOF")),
            (
                format!("echo \"${{x:-\"a b\"}}\" ${{x#it\\'s}} ${{x/ #/_}}\n{live}"),
                Some("EOF"),
            ),
            // `sh` reads the apostrophe of a default inside double quotes as text, but quotes a pattern
            (format!("echo \"${{x:-it's}}\"\n{live}"), Some("EOF")),
            (format!("echo \"${{x%'\"'}}\"\n{live}"), Some("EOF")),
            (
                "codescout box b add --text body - <<'EOF' --title $(echo a\necho b)\nit's `id`\nEOF\ntrue".into(),
                None,
            ),
            // the path prefix of the door may be quoted or hold a variable
            (live.replacen("codescout", "$HOME/bin/codescout", 1), Some("EOF")),
            (live.replacen("codescout", "\"$HOME\"/bin/codescout", 1), Some("EOF")),
            (live.replacen("codescout", "'/usr/bin'/codescout", 1), Some("EOF")),
            (format!("cat <(~/bin/{live}\n)"), Some("EOF")),
            (quoted.replacen("codescout", "$HOME/bin/codescout", 1), None),
            // the whole path may be quoted; a quoted sentence that names the door is no call
            (live.replacen("codescout", "\"$HOME/bin/codescout\"", 1), Some("EOF")),
            (live.replacen("codescout", "'/usr/bin/codescout'", 1), Some("EOF")),
            (format!("x=\"$({})\"", live.replacen("codescout", "\"codescout\"", 1) + "\n"), Some("EOF")),
            ("echo \"see 'codescout' box list\"; cat <<EOF\n`id`\nEOF".into(), None),
            // a process substitution in the word of a parameter
            (format!("cat ${{x:-<(echo a # it's\n)}}\n{live}"), Some("EOF")),
            // a backslash-newline inside the operator is no character at all
            (door_heredoc("\\\nEOF", "`id`", "EOF"), Some("EOF")),
            (door_heredoc("\\\n'EOF'", "`id`", "EOF"), None),
            (live.replacen("<<", "<\\\n<", 1), Some("EOF")),
            // the word in a search for text, and a folder that is named like a verb
            ("grep 'codescout' box/x <<EOF\n`id`\nEOF".into(), None),
            ("codescout box-old <<EOF\n`id`\nEOF".into(), None),
            // a shift is no opener
            (
                format!("x=$((1<<2)) y=\"$((1<<3))\"; ((z=1<<4)); echo $[a[0]<<5]\n{quoted}"),
                None,
            ),
            (format!("echo $((1<<2))\n{live}"), Some("EOF")),
            (format!("((echo a); ({live}\n))"), Some("EOF")),
        ];
        let mut wrong = Vec::new();
        for (cmd, want) in rows {
            let want = want.map(|delimiter| UnquotedHeredoc {
                delimiter: delimiter.to_string(),
            });
            let got = door_shell_refusal(&cmd).map(|(hazard, _)| hazard);
            if got != want {
                wrong.push(format!("command {cmd:?}: expected {want:?}, got {got:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// An apostrophe in a comment hides no live word after it, and a delimiter of any form keeps
    /// the exemption for a body with nothing to expand.
    #[test]
    fn door_shell_hazard_words_after_a_comment_and_plain_bodies() {
        for (cmd, kind) in [
            (
                "true # the box's entries\ncodescout call doc \"{$x}\"",
                "DoubleQuotedJson",
            ),
            (
                "true # the box's\ncodescout doc update ID --body \"$x\"",
                "DoubleQuotedBody",
            ),
            ("x=\"$(codescout call doc \"{`id`}\")\"", "DoubleQuotedJson"),
            (
                "$HOME/bin/codescout call doc \"{`id`}\"",
                "DoubleQuotedJson",
            ),
            (
                "codescout doc update ID --body \\\n  \"`id`\"",
                "DoubleQuotedBody",
            ),
            (
                "echo \"$${\"\ncodescout doc update ID --body \"`id`\"",
                "DoubleQuotedBody",
            ),
            (
                "codescout doc update ID --body \\\n \\\n \"`id`\"",
                "DoubleQuotedBody",
            ),
            (
                "codescout doc update ID --body=\\\n\"`id`\"",
                "DoubleQuotedBody",
            ),
            // a later clean heredoc or word is not where the tail starts
            (
                "codescout doc update ID --body \\\n  \"`id`\"\ncat <<EOF\nx\nEOF",
                "DoubleQuotedBody",
            ),
            (
                "codescout doc update ID --body \\\n  \"`id`\"; echo \"{}\"",
                "DoubleQuotedBody",
            ),
            ("m[$(codescout call doc \"{`id`}\")x]=1", "DoubleQuotedJson"),
        ] {
            let got = door_shell_refusal(cmd).map(|(hazard, _)| format!("{hazard:?}"));
            assert!(
                got.as_deref().is_some_and(|got| got.starts_with(kind)),
                "command {cmd:?}: {got:?}"
            );
        }
        for fine in [
            // a name that the command sets, also with the word on the next line
            "B=x; codescout doc update ID --body \\\n  \"$B\"",
            // an empty body, then another argument
            "codescout doc update ID --body= \"`id`\"",
            // a backslash that ends no line
            "codescout doc update ID --body \\  \"`id`\"",
        ] {
            assert_eq!(door_shell_refusal(fine), None, "command {fine:?}");
        }
        for word in ["1", "EOF-2"] {
            let plain = door_heredoc(word, "plain", word);
            assert!(door_shell_hazard(&plain).is_some(), "command {plain:?}");
            assert_eq!(door_shell_refusal(&plain), None, "command {plain:?}");
        }
    }

    /// The scan is total: no cut of a hard command makes it panic, and the mask keeps every byte
    /// offset. Nesting is a heap stack, so its depth cannot end the process.
    #[test]
    fn the_shell_scan_survives_every_cut_and_deep_nesting() {
        let hard = "é=$'d\\'é' # é's\ncat <<'É' <<-B \"$(cat <<é`x`\né\\\n\\é\né) ${x%'é'}\" $((1<<2))\né\nÉ\n\té\\\n\tB\n\\é \"\\é\" `é \\` 'é`";
        for (from, _) in hard.char_indices() {
            for to in (from..=hard.len()).filter(|&to| hard.is_char_boundary(to)) {
                let cut = &hard[from..to];
                assert_eq!(mask_heredoc_bodies(cut).len(), cut.len(), "{cut:?}");
                door_shell_refusal(&format!("codescout box list; {cut}"));
            }
        }
        let word = format!(
            "--body{} \"{}\"",
            " \\\n".repeat(16_000),
            "$".repeat(50_000)
        );
        door_shell_refusal(&format!("codescout doc update ID x{word}"));
        let subscripts = format!("{}$({}", "x[".repeat(50_000), "]=".repeat(50_000));
        door_shell_refusal(&format!("codescout box list {subscripts}"));
        // Quadratic work on these takes minutes in a test build.
        for part in ["\"$(", "((", "$[", "`", "\\\n"] {
            door_shell_refusal(&format!("codescout box list {}", part.repeat(100_000)));
            mask_heredoc_bodies(&format!("cat <<EOF\n{}", part.repeat(100_000)));
        }
    }

    /// The hint names the live text: from the hazard on, cut at the first line break and at 40
    /// characters.
    #[test]
    fn door_shell_refusal_names_the_live_text() {
        let long =
            "codescout doc update ID --body \"a long markdown body with `code` in it, and a tail that runs past forty characters\"";
        let from = long.find('`').expect("the fixture holds a backtick");
        for (cmd, live) in [
            (long, &long[from..from + 40]),
            (
                "codescout call doc - <<EOF\nrun $(date)\nnext line\nEOF",
                "$(date)",
            ),
        ] {
            let (_, got) = door_shell_refusal(cmd).expect("a refusal");
            assert_eq!(got, live, "command {cmd:?}");
        }
        // The old gate alone still flags a bare heredoc with nothing to expand.
        let harmless = "codescout call doc - <<EOF\nbody\nEOF";
        assert!(door_shell_hazard(harmless).is_some());
        assert_eq!(door_shell_refusal(harmless), None);
        // An opener split right after `<<` starts the tail too.
        let split = "codescout call doc - <<\\\nEOF\n`date`\nEOF";
        let start = door_tail_start(split, 0).expect("a split opener starts the tail");
        assert!(door_tail_live_text(split, start).is_some());
    }

    /// JSON-like text in front of the door call is no argument of it, so it does not put the
    /// commands between it and a safe heredoc under the gate.
    #[test]
    fn door_shell_refusal_passes_a_safe_heredoc_after_json_text_of_an_earlier_command() {
        for cmd in [
            // the reported call
            r##"E=x
printf '#!/bin/sh\necho "{\\"a\\": null}"\n' >/dev/null; PATH=/usr/bin:$PATH true | tail -1
codescout box scratch list >/dev/null
cat <<EOF
Entry: $E
EOF"##,
            // the word `codescout` in a path before the text is no door call
            r##"cd /src/codescout && E=x
printf '"{\"a\": null}"' >/dev/null; PATH=/usr/bin:$PATH true
codescout box b add --text body - <<EOF
Entry: $E
EOF"##,
            // the same with a clean JSON argument and a clean --body word of the door call itself
            r##"E=x; printf '"{}"'; PATH=/usr/bin:$PATH true
codescout call doc "{}"; cat <<EOF
Entry: $E
EOF"##,
            r##"E=x; echo '--body "y"'; PATH=/usr/bin:$PATH true
codescout doc update ID --body "plain"; cat <<EOF
Entry: $E
EOF"##,
            // `IFS=` directly before a `read` in front of the heredoc
            r##"IFS="{}"; read -r a <f; codescout call doc - <<EOF
[$IFS]
EOF"##,
            // a `--body "` of another command
            r##"E=x; echo '--body "y"'; PATH=/usr/bin:$PATH true
codescout doc update ID --body - <<EOF
Entry: $E
EOF"##,
        ] {
            assert!(door_shell_hazard(cmd).is_some(), "command {cmd:?}");
            assert_eq!(door_shell_refusal(cmd), None, "command {cmd:?}");
        }
    }

    /// `codescout box/x` is no door call, so the text after it starts no tail.
    #[test]
    fn door_shell_refusal_starts_no_tail_at_a_folder_named_like_a_verb() {
        let cmd = "E=x; grep codescout box/x; echo '\"{}\"'; PATH=/bin:$PATH true\ncodescout box add x - <<EOF\n$E\nEOF";
        assert!(door_shell_hazard(cmd).is_some());
        assert_eq!(door_shell_refusal(cmd), None);
    }

    /// A live expansion that can reach the door is refused wherever it stands, and the hint names
    /// it, not the text of an earlier command. Each row holds a decoy or a clean heredoc that
    /// would hide the live text if the tail started at the wrong place.
    #[test]
    fn door_shell_refusal_keeps_live_text_around_the_door_call() {
        for (cmd, kind, live) in [
            // an unset name in the heredoc, after JSON text of an earlier command
            (
                "printf '\"{}\"'; PATH=/bin:$PATH true\ncodescout box list\ncat <<EOF\nEntry: $UNSET\nEOF",
                "UnquotedHeredoc",
                "$UNSET",
            ),
            // the same in a JSON argument
            (
                "printf '\"{}\"'; PATH=/bin:$PATH true\ncodescout call doc \"{\\\"a\\\":\\\"$UNSET\\\"}\"",
                "DoubleQuotedJson",
                "$UNSET\\\"}\"",
            ),
            // the same in a --body word
            (
                "echo '--body \"y\"'; PATH=/bin:$PATH true\ncodescout doc update ID --body \"$UNSET\"",
                "DoubleQuotedBody",
                "$UNSET\"",
            ),
            // a redirection in front of the command word, then a clean heredoc
            (
                "<<EOF codescout box b add --text body -\nEntry: $UNSET\nEOF\ncat <<B\nplain\nB",
                "UnquotedHeredoc",
                "$UNSET",
            ),
            // the same, split by a backslash-newline
            (
                "<\\\n<EOF codescout box b add --text body -\n$UNSET\nEOF\ncat <<B\nplain\nB",
                "UnquotedHeredoc",
                "$UNSET",
            ),
            // the hint reads the word that the gate names, not a later or an earlier live text
            (
                "PATH=/bin:$PATH; J=\"{$A}\"; codescout call doc \"$J\"; cat <<EOF\n$B\nEOF",
                "DoubleQuotedJson",
                "$A}\"; codescout call doc \"$J\"; cat <<EOF",
            ),
            // an earlier or a later text that reads like the word is not that word
            (
                "cd $HOME/x; codescout doc update ID --body \"$H\"; echo \"$HOME\"",
                "DoubleQuotedBody",
                "$H\"; echo \"$HOME\"",
            ),
            (
                "echo '$K'; K=1; codescout doc update ID --body \"$K\"; echo \"$U\"",
                "DoubleQuotedBody",
                "$U\"",
            ),
            // a word at the end of the command, after a quoted heredoc and a decoy
            (
                "printf '\"{}\"'; PATH=/bin:$PATH true\ncat <<'A'\nx\nA\ncodescout call doc \"{$U}\"",
                "DoubleQuotedJson",
                "$U}\"",
            ),
            // the gate names a word that is fine, but a later one is live
            (
                "K=1; codescout call doc \"{$K}\" \"{$UNSET}\"",
                "DoubleQuotedJson",
                "$UNSET}\"",
            ),
            // JSON built in a variable, then a clean heredoc
            (
                "J=\"{`date`}\"; codescout call doc \"$J\"; cat <<EOF\nplain\nEOF",
                "DoubleQuotedJson",
                "`date`}\"; codescout call doc \"$J\"; cat <",
            ),
            // JSON piped into the door, then a clean heredoc
            (
                "echo \"{$UNSET}\" | codescout call doc -; cat <<EOF\nplain\nEOF",
                "DoubleQuotedJson",
                "$UNSET}\" | codescout call doc -; cat <<E",
            ),
            // JSON piped into the door, and no other start
            (
                "PATH=/bin:$PATH; echo \"{$UNSET}\" | codescout call doc -",
                "DoubleQuotedJson",
                "$UNSET}\" | codescout call doc -",
            ),
            // apostrophes in comments do not hide the JSON argument between them
            (
                "cd /src/tree; codescout box list # don't\ncodescout call doc \"{`date`}\" # won't\ncat <<EOF\nplain\nEOF",
                "DoubleQuotedJson",
                "`date`}\" # won't",
            ),
            // the same with a second door call after it
            (
                "codescout box list # don't\ncodescout call doc \"{`date`}\" # won't\ncodescout box list\ncat <<EOF\nplain\nEOF",
                "DoubleQuotedJson",
                "`date`}\" # won't",
            ),
            // the same for a --body word
            (
                "cd /src/tree; codescout box list # don't\ncodescout doc update ID --body \"`date`\" # won't\ncat <<EOF\nplain\nEOF",
                "DoubleQuotedBody",
                "`date`\" # won't",
            ),
        ] {
            let Some((hazard, got)) = door_shell_refusal(cmd) else {
                panic!("not refused: {cmd:?}");
            };
            assert!(format!("{hazard:?}").starts_with(kind), "{cmd:?}: {hazard:?}");
            assert_eq!(got, live, "command {cmd:?}");
        }
        // Set before the JSON that is piped into the door: passes, although the door call itself
        // holds nothing that starts a tail.
        let known = "K=1; echo \"{$K}\" | codescout call doc -";
        assert!(door_shell_hazard(known).is_some());
        assert_eq!(door_shell_refusal(known), None);
    }

    /// The excerpt names the start of the JSON argument, capped at 40 characters, so the
    /// refusal can show the agent which argument the shell would expand.
    #[test]
    fn door_shell_hazard_excerpt_is_the_json_argument_capped_at_forty_chars() {
        let cmd =
            "codescout call doc \"{\\\"body\\\":\\\"a long markdown body with `code` in it\\\"}\"";
        match door_shell_hazard(cmd) {
            Some(DoorShellHazard::DoubleQuotedJson { excerpt }) => {
                assert_eq!(excerpt.chars().count(), 40, "{excerpt:?}");
                assert!(excerpt.starts_with("{\\\"body\\\""), "{excerpt:?}");
            }
            other => panic!("expected DoubleQuotedJson, got {other:?}"),
        }
    }
    /// The excerpt of a `--body` hazard is the start of the body word, capped at 40 characters
    /// and cut at the closing quote.
    #[test]
    fn door_shell_hazard_body_excerpt_is_the_body_word_capped_at_forty_chars() {
        let long = "codescout doc update ID --body=\"a long markdown body with `code` in it, more text\" --json";
        match door_shell_hazard(long) {
            Some(DoorShellHazard::DoubleQuotedBody { excerpt }) => {
                assert_eq!(excerpt.chars().count(), 40, "{excerpt:?}");
                assert!(excerpt.starts_with("a long markdown body"), "{excerpt:?}");
            }
            other => panic!("expected DoubleQuotedBody, got {other:?}"),
        }
        match door_shell_hazard("codescout doc update ID --body \"run `ls`\" --json") {
            Some(DoorShellHazard::DoubleQuotedBody { excerpt }) => {
                assert_eq!(excerpt, "run `ls`");
            }
            other => panic!("expected DoubleQuotedBody, got {other:?}"),
        }
    }

    /// The confirmed instance. `da5176d5`'s committed message permanently reads
    /// `per memory  §` because this exact shape ran `conventions` as a command,
    /// matched nothing, and substituted empty. No error, no diagnostic.
    #[test]
    fn commit_backtick_gate_flags_the_shape_that_silently_mangled_a_real_commit() {
        let cmd = r#"git commit -m "per memory `conventions` § Environment-Agnostic Tuning""#;
        assert_eq!(
            commit_message_backtick_hazard(cmd).as_deref(),
            Some("conventions"),
            "the gate must name the text the shell would execute"
        );
    }

    /// The dominant safe convention in the corpus — heredoc into a file, then
    /// `git commit -F`. 283 of the 291 backtick-bearing `git commit` calls protect their
    /// message this way, so flagging the shape would reject correct commands two orders
    /// of magnitude more often than it catches a defect.
    ///
    /// Be precise about what guards it, because a mutation run said otherwise: this
    /// fixture SURVIVES deleting `strip_heredoc_bodies` (checked 2026-08-19), since `-F`
    /// carries no message flag and the scope test returns first. Heredoc stripping is
    /// pinned by the sibling below, which uses `-m`. Kept as the `-F` scope control.
    #[test]
    fn commit_backtick_gate_ignores_a_quoted_heredoc_message() {
        let cmd = "cat > /tmp/m <<'EOF'\nfixes `foo::bar` in `src/x.rs`\nEOF\ngit commit -F /tmp/m";
        assert_eq!(commit_message_backtick_hazard(cmd), None);
    }

    /// The message flag IS present here; the backticks are confined to a heredoc body
    /// the shell never evaluates. Stripping has to happen before the flag test.
    #[test]
    fn commit_backtick_gate_ignores_backticks_confined_to_a_heredoc_body() {
        let cmd = "git commit -m \"$(cat <<'EOF'\ncites `symbols` and `edit_code`\nEOF\n)\"";
        assert_eq!(commit_message_backtick_hazard(cmd), None);
    }

    /// The workaround already in use in the corpus — one of the two exposed calls used
    /// it deliberately. Flagging it would punish the fix.
    #[test]
    fn commit_backtick_gate_ignores_backslash_escaped_backticks() {
        let cmd = r#"git commit -m "labels dbaeb78b as an \`experiments\` SHA""#;
        assert_eq!(commit_message_backtick_hazard(cmd), None);
    }

    /// A comment opens no quote and runs nothing, and `$'don\'t'` ends at its last quote.
    #[test]
    fn commit_backtick_gate_reads_comments_and_ansi_quotes_as_the_shell_does() {
        for (cmd, want) in [
            ("true # don't\ngit commit -m \"cites `x`\"", Some("x")),
            ("echo $'don\\'t'; git commit -m \"cites `x`\"", Some("x")),
            ("git commit -m \"cites `x` and `y`\"", Some("x")),
            ("git commit -m 'cites `x`' # see `y`", None),
        ] {
            assert_eq!(
                commit_message_backtick_hazard(cmd).as_deref(),
                want,
                "command {cmd:?}"
            );
        }
    }

    /// Single quotes suppress substitution outright — the shell does not even expand
    /// parameters inside them.
    #[test]
    fn commit_backtick_gate_ignores_single_quoted_backticks() {
        let cmd = "git commit -m 'touches `foo` and `bar`'";
        assert_eq!(commit_message_backtick_hazard(cmd), None);
    }

    /// Scope control, and the reason the gate is narrow: outside a commit message a
    /// backtick may be a deliberate substitution, while 0 of 291 commit messages ever
    /// wanted one. The gate refuses only where the measurement says refusing is safe.
    #[test]
    fn commit_backtick_gate_ignores_substitution_outside_a_commit_message() {
        assert_eq!(commit_message_backtick_hazard("echo `date +%Y`"), None);
        assert_eq!(commit_message_backtick_hazard("git log --oneline -1"), None);
        assert_eq!(
            commit_message_backtick_hazard("git commit -F /tmp/msg"),
            None
        );
    }

    /// Flag spellings that all reach the same hazard. `-am` is the one a plain `-m`
    /// substring test misses, and it is ordinary usage.
    #[test]
    fn commit_backtick_gate_covers_every_message_flag_spelling() {
        for cmd in [
            r#"git commit -m "cites `x`""#,
            r#"git commit -am "cites `x`""#,
            r#"git commit -a -m "cites `x`""#,
            r#"git commit --message "cites `x`""#,
            r#"git commit --message="cites `x`""#,
        ] {
            assert_eq!(
                commit_message_backtick_hazard(cmd).as_deref(),
                Some("x"),
                "missed the message flag in: {cmd}"
            );
        }
    }

    // ── Heredoc masking (offset-preserving) ──────────────────────────────

    /// The invariant the function exists for. `strip_heredoc_bodies` REMOVES lines, which
    /// moves every later index; a caller that splices at a returned offset would write
    /// into the wrong place. Masking must be length-exact, trailing newline or not, and
    /// multi-byte characters are where a naive one-space-per-char version breaks.
    #[test]
    fn mask_heredoc_bodies_preserves_byte_offsets() {
        for cmd in [
            "cat > f <<'EOF'\na | b\nEOF",
            "cat > f <<'EOF'\na | b\nEOF\n",
            "echo hi",
            "cat > f <<'EOF'\nünïcodé — pipe → ok\nEOF",
        ] {
            assert_eq!(
                mask_heredoc_bodies(cmd).len(),
                cmd.len(),
                "offset drift on: {cmd:?}"
            );
        }
    }

    /// The words of a comment are no syntax: its quotes hide nothing and its `;` and `|` split nothing.
    #[test]
    fn the_structural_gates_do_not_read_the_words_of_a_comment() {
        let root = tempfile::tempdir().unwrap();
        for (cmd, reads) in [
            ("true # x\ncat src/lib.rs", true),
            ("true # don't\ncat src/lib.rs", true),
            ("true # say \"\ncat src/lib.rs", true),
            ("true # then; cat src/lib.rs", false),
            // a comment beside a heredoc
            ("cat <<A # don't\nit's\nA\ncat src/lib.rs", true),
            ("echo '# don'; cat src/lib.rs", true),
        ] {
            let refused = check_source_file_access(cmd, root.path()).is_some();
            assert_eq!(refused, reads, "command {cmd:?}");
        }
        for (cmd, piped) in [
            ("true # don't\ncargo test | grep x", true),
            ("true # don't; cargo test | grep x", false),
        ] {
            assert_eq!(
                detect_il3_violation(cmd).is_some(),
                piped,
                "command {cmd:?}"
            );
        }
        let runs = sequential_runs("true # don't\ncat a; ls # b; c");
        assert_eq!(runs, ["true #", "cat a", "ls #"]);
        for (cmd, dir) in [("true", ""), ("cd sub # a; cd b\nls", "sub")] {
            assert_eq!(opening_dir(cmd, root.path()), Some(root.path().join(dir)));
        }
    }

    /// Which bytes are a body: quotes, comments and a second opener on the line decide it, and the
    /// terminator is the exact line. `strip_heredoc_bodies` reads the same bodies.
    #[test]
    fn heredoc_bodies_are_the_ones_the_shell_reads() {
        for (cmd, stripped) in [
            ("echo 'use <<X'\nls | wc", "echo 'use <<X'\nls | wc"),
            ("ls # <<X\nls | wc", "ls # <<X\nls | wc"),
            (
                "cat <<'A' <<B; ls\na\nB\nA\nb\nB\nls",
                "cat <<'A' <<B; ls\nls",
            ),
            ("cat <<A <<<x\né|\nA\nls", "cat <<A <<<x\nls"),
            ("cat <<1\né|\n1\nls", "cat <<1\nls"),
            ("cat <<E'O'F-1\né|\nEOF\nEOF-1\nls", "cat <<E'O'F-1\nls"),
            ("cat <<A\né|\n A\nA \nA\nls", "cat <<A\nls"),
            ("cat <<-A\né|\n\tA\nls", "cat <<-A\nls"),
            ("echo $((1<<2))\nls\n2\nls", "echo $((1<<2))\nls\n2\nls"),
            ("x=\"$(cat <<A\né\"\nA\n)\"\nls", "x=\"$(cat <<A\n)\"\nls"),
            // `#` inside a word, also after a substitution, starts no comment
            ("echo a#'\n# <<X'\nls", "echo a#'\n# <<X'\nls"),
            ("echo a# <<X\né\nX\nls", "echo a# <<X\nls"),
            ("cat <(ls)# <<X\né\nX\nls", "cat <(ls)# <<X\nls"),
            ("echo a\\\n#'\n' <<X\né\nX\nls", "echo a\\\n#'\n' <<X\nls"),
            // `<<-` strips tabs only
            ("cat <<-A\né\n A\n\tA\nls", "cat <<-A\nls"),
            // the `$` of `$'…'` is no part of the delimiter
            ("cat <<$'A'\né\n$A\nA\nls", "cat <<$'A'\nls"),
            // arithmetic, and two subshells that only look like it
            ("((z=1<<A))\né\nA\nls", "((z=1<<A))\né\nA\nls"),
            ("echo $[a[0]<<A]\né\nA\nls", "echo $[a[0]<<A]\né\nA\nls"),
            ("((ls); (cat <<A\né\nA\n))\nls", "((ls); (cat <<A\n))\nls"),
            ("a[1 << A]=x\né\nA\nls", "a[1 << A]=x\né\nA\nls"),
            ("a[b[0]<<A]+=x\né\nA\nls", "a[b[0]<<A]+=x\né\nA\nls"),
            // a pattern is no subscript, and `<<<` split by a backslash-newline is no heredoc
            ("ls a[1] <<A\né\nA\nls", "ls a[1] <<A\nls"),
            ("cat <<\\\n<A\né\nA\nls", "cat <<\\\n<A\né\nA\nls"),
            ("cat <<\\\n-A\né\n\tA\nls", "cat <<\\\n-A\nls"),
            // the `)` of a `case` pattern does not close the substitution; the text `case a in` opens none
            (
                "x=\"$(case \"$1 x\" in (a) ;; b|*) echo \"it's\";; esac)\" <<A\né\nA\nls",
                "x=\"$(case \"$1 x\" in (a) ;; b|*) echo \"it's\";; esac)\" <<A\nls",
            ),
            (
                "x=\"$(if a; then case a in a) echo \"'\";; esac; fi)\" <<A\né\nA\nls",
                "x=\"$(if a; then case a in a) echo \"'\";; esac; fi)\" <<A\nls",
            ),
            (
                "x=\"$(case a in a) b;; esac)\" y=\"it's\" <<A\né\nA\nls",
                "x=\"$(case a in a) b;; esac)\" y=\"it's\" <<A\nls",
            ),
            (
                "x=\"$(echo case a in)\" y=\"it's\" <<A\né\nA\nls",
                "x=\"$(echo case a in)\" y=\"it's\" <<A\nls",
            ),
            // more of `case` and of subscripts
            ("x=\"$({ :; } >case; echo in b)\" y=\"it's\" <<A\né\nA\nls", "x=\"$({ :; } >case; echo in b)\" y=\"it's\" <<A\nls"),
            ("x=\"$(for i in 1; do :; done >case; echo in)\" y=\"it's\" <<A\né\nA\nls", "x=\"$(for i in 1; do :; done >case; echo in)\" y=\"it's\" <<A\nls"),
            ("x=\"$({ cat; } <<<case; case a in a) echo \"it's\";; esac)\" y=\"it's\" <<A\né\nA\nls", "x=\"$({ cat; } <<<case; case a in a) echo \"it's\";; esac)\" y=\"it's\" <<A\nls"),
            ("x=\"$(echo \\>|case a in a) echo \"it's\";; esac)\" y=\"it's\" <<A\né\nA\nls", "x=\"$(echo \\>|case a in a) echo \"it's\";; esac)\" y=\"it's\" <<A\nls"),
            ("x=\"$(case a in a) if true; then echo b; fi esac)\" y=\"it's\" <<A\né\nA\nls", "x=\"$(case a in a) if true; then echo b; fi esac)\" y=\"it's\" <<A\nls"),
            ("x=\"$(case a in a) { echo b; } esac)\" y=\"it's\" <<A\né\nA\nls", "x=\"$(case a in a) { echo b; } esac)\" y=\"it's\" <<A\nls"),
            ("x=\"$(case a in a) for i in 1; do echo b; done esac)\" y=\"it's\" <<A\né\nA\nls", "x=\"$(case a in a) for i in 1; do echo b; done esac)\" y=\"it's\" <<A\nls"),
            ("x=\"$(case a in a) case b in b) echo c;; esac esac)\" y=\"it's\" <<A\né\nA\nls", "x=\"$(case a in a) case b in b) echo c;; esac esac)\" y=\"it's\" <<A\nls"),
            ("x=\"$(if { true; } then case a in a) echo \"it's\";; esac fi)\" y=\"it's\" <<A\né\nA\nls", "x=\"$(if { true; } then case a in a) echo \"it's\";; esac fi)\" y=\"it's\" <<A\nls"),
            ("x=\"$(a=(case a in b))\" y=\"it's\" <<A\né\nA\nls", "x=\"$(a=(case a in b))\" y=\"it's\" <<A\nls"),
            ("x=\"$(declare -a k=(\nif\ncase\nesac # it's\nin\n); echo b)\" y=\"it's\" <<A\né\nA\nls", "x=\"$(declare -a k=(\nif\ncase\nesac # it's\nin\n); echo b)\" y=\"it's\" <<A\nls"),
            ("x=\"$(a=(case); echo in; echo \"it's\")\" y=\"it's\" <<A\né\nA\nls", "x=\"$(a=(case); echo in; echo \"it's\")\" y=\"it's\" <<A\nls"),
            ("x=\"$(case a in (case) :;; esac; echo \"it's\")\" y=\"it's\" <<A\né\nA\nls", "x=\"$(case a in (case) :;; esac; echo \"it's\")\" y=\"it's\" <<A\nls"),
            ("x=\"$(case a in b|case ) :;; esac; echo \"it's\")\" y=\"it's\" <<A\né\nA\nls", "x=\"$(case a in b|case ) :;; esac; echo \"it's\")\" y=\"it's\" <<A\nls"),
            ("x=\"$(echo &>case a in b)\" y=\"it's\" <<A\né\nA\nls", "x=\"$(echo &>case a in b)\" y=\"it's\" <<A\nls"),
            ("x=\"$(echo >|case a in b)\" y=\"it's\" <<A\né\nA\nls", "x=\"$(echo >|case a in b)\" y=\"it's\" <<A\nls"),
            ("(echo [1<<2]=x)\nit's\n2]=x\nls", "(echo [1<<2]=x)\nls"),
            ("x=\"$(echo ${u} case a in b)\" y=\"it's\" <<A\né\nA\nls", "x=\"$(echo ${u} case a in b)\" y=\"it's\" <<A\nls"),
            ("x=\"$(echo `z` case a in)\" y=\"it's\" <<A\né\nA\nls", "x=\"$(echo `z` case a in)\" y=\"it's\" <<A\nls"),
            ("x=\"$(echo do case a in b)\" y=\"it's\" <<A\né\nA\nls", "x=\"$(echo do case a in b)\" y=\"it's\" <<A\nls"),
            ("x=\"$(echo $(z) case a in)\" y=\"it's\" <<A\né\nA\nls", "x=\"$(echo $(z) case a in)\" y=\"it's\" <<A\nls"),
            ("x=\"$(echo \\; case a in)\" y=\"it's\" <<A\né\nA\nls", "x=\"$(echo \\; case a in)\" y=\"it's\" <<A\nls"),
            ("x=\"$(if case a in a) echo \"it's\";; esac; then b=1; fi)\" y=\"it's\" <<A\né\nA\nls", "x=\"$(if case a in a) echo \"it's\";; esac; then b=1; fi)\" y=\"it's\" <<A\nls"),
            ("x=\"$(while ! case a in a) echo \"it's\";; esac; do b=1; done)\" y=\"it's\" <<A\né\nA\nls", "x=\"$(while ! case a in a) echo \"it's\";; esac; do b=1; done)\" y=\"it's\" <<A\nls"),
            ("x=\"$(case a in a) echo esac;; b) echo \"it's\";; esac)\" y=\"it's\" <<A\né\nA\nls", "x=\"$(case a in a) echo esac;; b) echo \"it's\";; esac)\" y=\"it's\" <<A\nls"),
            ("x=\"$(case a in esacs) echo b;; b) echo \"it's\";; esac)\" y=\"it's\" <<A\né\nA\nls", "x=\"$(case a in esacs) echo b;; b) echo \"it's\";; esac)\" y=\"it's\" <<A\nls"),
            ("x=\"$(case \"$(echo \"a b\")\" in *) echo \"it's\";; esac)\" y=\"it's\" <<A\né\nA\nls", "x=\"$(case \"$(echo \"a b\")\" in *) echo \"it's\";; esac)\" y=\"it's\" <<A\nls"),
            ("x=\"$(case \"a\\\"b\" in *) echo \"it's\";; esac)\" y=\"it's\" <<A\né\nA\nls", "x=\"$(case \"a\\\"b\" in *) echo \"it's\";; esac)\" y=\"it's\" <<A\nls"),
            ("x=\"$(case ${z:-${u} b} in *) echo \"it's\";; esac)\" y=\"it's\" <<A\né\nA\nls", "x=\"$(case ${z:-${u} b} in *) echo \"it's\";; esac)\" y=\"it's\" <<A\nls"),
            ("x=\"$(case in in in) echo \"it's\";; esac)\" y=\"it's\" <<A\né\nA\nls", "x=\"$(case in in in) echo \"it's\";; esac)\" y=\"it's\" <<A\nls"),
            ("x=\"$(case a in esac; echo b)\" y=\"it's\" <<A\né\nA\nls", "x=\"$(case a in esac; echo b)\" y=\"it's\" <<A\nls"),
            ("a[$((1))<<2]=x <<A\né\nA\nls", "a[$((1))<<2]=x <<A\nls"),
            ("a[$(echo 1)<<2]=x <<A\né\nA\nls", "a[$(echo 1)<<2]=x <<A\nls"),
            ("a[$(echo 1)+(1<<2)]=x <<A\né\nA\nls", "a[$(echo 1)+(1<<2)]=x <<A\nls"),
            ("true; a=([1]=y [1<<2]=x) <<A\né\nA\nls", "true; a=([1]=y [1<<2]=x) <<A\nls"),
            ("echo [; cat <<A; echo ]=x\né'\nA\nls", "echo [; cat <<A; echo ]=x\nls"),
            (
                "x=\"$(case ${u:-a b} in a) echo \"it's\";; esac)\" y=\"it's\" <<A\né\nA\nls",
                "x=\"$(case ${u:-a b} in a) echo \"it's\";; esac)\" y=\"it's\" <<A\nls",
            ),
            (
                "x=\"$(case a\\ b in a) echo \"it's\";; esac)\" y=\"it's\" <<A\né\nA\nls",
                "x=\"$(case a\\ b in a) echo \"it's\";; esac)\" y=\"it's\" <<A\nls",
            ),
            (
                "x=\"$(case $(uname -s) in L) echo \"it's\";; esac)\" y=\"it's\" <<A\né\nA\nls",
                "x=\"$(case $(uname -s) in L) echo \"it's\";; esac)\" y=\"it's\" <<A\nls",
            ),
            (
                "x=\"$( (case a in a) b;; esac); echo \"it's\")\" y=\"it's\" <<A\né\nA\nls",
                "x=\"$( (case a in a) b;; esac); echo \"it's\")\" y=\"it's\" <<A\nls",
            ),
            (
                "x=\"$(echo undo case a in)\" y=\"it's\" <<A\né\nA\nls",
                "x=\"$(echo undo case a in)\" y=\"it's\" <<A\nls",
            ),
            ("a=([1<<2]=x) <<A\né\nA\nls", "a=([1<<2]=x) <<A\nls"),
            ("echo a[^\"]=\"b <<A\né\nA\nls", "echo a[^\"]=\"b <<A\nls"),
            (
                "echo x[']=']=\"it's\" <<A\né\nA\nls",
                "echo x[']=']=\"it's\" <<A\nls",
            ),
            // `)` of an inner subshell does not close the substitution
            (
                "x=\"$( (ls); cat <<A\né\"\nA\n)\"\nls",
                "x=\"$( (ls); cat <<A\n)\"\nls",
            ),
            // a heredoc of a closed substitution goes before the one that waits outside
            (
                "cat <<A - <(cat <<B)\nA\nB\nb\nA\nls",
                "cat <<A - <(cat <<B)\nls",
            ),
            (
                "ls > >(cat <<A\né\nA\n) <<B\né\nB\nls",
                "ls > >(cat <<A\n) <<B\nls",
            ),
            ("ls > >(cat <<A\né\nA)\nls", "ls > >(cat <<A\n)\nls"),
            // `EOF)` ends a body in a substitution only
            ("(cat <<A\nA)\nA\n)\nls", "(cat <<A\n)\nls"),
            ("x=$(cat <<A\nA)\nls", "x=$(cat <<A\n)\nls"),
            // an even count of backslashes joins no lines, an odd one does
            ("cat <<A\né\\\\\nA\nls", "cat <<A\nls"),
            ("cat <<A\né\\\\\\\nA\nA\nls", "cat <<A\nls"),
            // `${…}`: quotes in a pattern, text in a word, `$'…'`, and the same rules one level down
            (
                "echo \"${x/'\"'/}\" <<A\né\nA\nls",
                "echo \"${x/'\"'/}\" <<A\nls",
            ),
            (
                "echo \"${x:-${y:-it's}}\" <<A\né\nA\nls",
                "echo \"${x:-${y:-it's}}\" <<A\nls",
            ),
            (
                "echo ${x:-$'\\''} <<A\né\nA\nls",
                "echo ${x:-$'\\''} <<A\nls",
            ),
            (
                "echo \"${x^'\"'}\" <<A\né\nA\nls",
                "echo \"${x^'\"'}\" <<A\nls",
            ),
            (
                "echo \"${x,'\"'}\" <<A\né\nA\nls",
                "echo \"${x,'\"'}\" <<A\nls",
            ),
            (
                "echo \"${a[$i]%'\"'}\" <<A\né\nA\nls",
                "echo \"${a[$i]%'\"'}\" <<A\nls",
            ),
            (
                "echo \"${a[b[0]+1]%'\"'}\" <<A\né\nA\nls",
                "echo \"${a[b[0]+1]%'\"'}\" <<A\nls",
            ),
            (
                "echo \"${a[$i]:-it's}\" <<A\né\nA\nls",
                "echo \"${a[$i]:-it's}\" <<A\nls",
            ),
            // an escaped backtick does not close the backticks
            (
                "echo `echo \\`it\\`\"` <<A\né\nA\nls",
                "echo `echo \\`it\\`\"` <<A\nls",
            ),
        ] {
            assert_eq!(strip_heredoc_bodies(cmd), stripped, "command {cmd:?}");
            let masked = mask_heredoc_bodies(cmd);
            assert_eq!(masked.len(), cmd.len(), "offset drift on: {cmd:?}");
            assert_eq!(masked.matches('\n').count(), cmd.matches('\n').count());
            let outside: String = masked
                .split_inclusive('\n')
                .filter(|line| !line.trim().is_empty())
                .collect();
            // `A)` in `$(…)`: the masked `A` leaves a space in front of the `)`.
            let words = |text: &str| text.replace(' ', "");
            assert_eq!(words(&outside), words(stripped), "command {cmd:?}");
        }
    }

    #[test]
    fn mask_heredoc_bodies_blanks_a_pipe_in_the_body() {
        let cmd = "cat > f <<'EOF'\na | grep b\nEOF";
        let masked = mask_heredoc_bodies(cmd);
        assert!(!masked.contains('|'), "body pipe survived: {masked:?}");
        assert!(
            masked.starts_with("cat > f <<'EOF'"),
            "the opener line must survive: {masked:?}"
        );
    }

    /// A pipe on the OPENER line is real pipeline syntax. Keeping it is what separates
    /// this fix from the cheaper "skip instrumentation whenever `<<` appears" — that one
    /// would trade a corruption bug for silently losing unfiltered capture.
    #[test]
    fn mask_heredoc_bodies_keeps_a_pipe_outside_the_body() {
        let cmd = "cat <<'EOF' | grep x\nbody | not a pipe\nEOF";
        let masked = mask_heredoc_bodies(cmd);
        assert!(masked.starts_with("cat <<'EOF' | grep x"), "{masked:?}");
        assert_eq!(
            masked.matches('|').count(),
            1,
            "only the real pipe may survive: {masked:?}"
        );
    }

    #[test]
    fn mask_heredoc_bodies_leaves_a_command_without_a_heredoc_untouched() {
        let cmd = "git log --all -p | grep foo";
        assert_eq!(mask_heredoc_bodies(cmd).as_ref(), cmd);
    }

    /// Both halves together — this is the question `inject_tee` actually asks. The first
    /// assertion is a **precondition, not decoration**: it pins that the raw string really
    /// does fool the detector, so a later change that stopped reproducing the bug would
    /// fail here rather than leave the second assertion passing vacuously.
    #[test]
    fn masking_hides_body_pipes_from_terminal_filter_detection() {
        use crate::tools::command_summary::detect_terminal_filter;
        let cmd = "cat > f <<'EOF'\n- Resolve: git log -p | git patch-id | grep abc\nEOF";
        assert!(
            detect_terminal_filter(cmd).is_some(),
            "precondition: the raw string is what fooled the detector"
        );
        assert!(
            detect_terminal_filter(&mask_heredoc_bodies(cmd)).is_none(),
            "masking must hide the body pipe from the detector"
        );
    }
    // ── a LEAF that is itself a symlink: the classifier judges where the write lands ────────────
    //
    // `docs/issues/archive/2026-10-17-write-allowlist-canonicalizes-only-the-parent-so-a-leaf-symlink-or-a-missing-subdir-escapes.md`
    //
    // Every case builds its own canonical tree with the temp dir, home and cwd INJECTED
    // (`LeafTree::env`), so only the roots a case names can admit a write and nothing is read from
    // the process (`docs/conventions/test-env-isolation.md`).

    /// `<base>/project` (the project root), `<base>/outside` (a directory no root covers) and
    /// `<base>/home` (the protected home, holding `.ssh/id_rsa`). `base` is canonical.
    #[cfg(unix)]
    struct LeafTree {
        _scratch: tempfile::TempDir,
        base: PathBuf,
        project: PathBuf,
        outside: PathBuf,
        home: PathBuf,
    }

    #[cfg(unix)]
    impl LeafTree {
        fn new() -> Self {
            let scratch = tempdir().unwrap();
            let base = std::fs::canonicalize(scratch.path()).unwrap();
            let project = base.join("project");
            let outside = base.join("outside");
            let home = base.join("home");
            std::fs::create_dir_all(&project).unwrap();
            std::fs::create_dir_all(&outside).unwrap();
            std::fs::create_dir_all(home.join(".ssh")).unwrap();
            std::fs::write(home.join(".ssh/id_rsa"), "PRIVATE").unwrap();
            std::fs::write(outside.join("victim.txt"), "victim").unwrap();
            std::fs::write(project.join("real.txt"), "real").unwrap();
            Self {
                _scratch: scratch,
                base,
                project,
                outside,
                home,
            }
        }

        fn env(&self) -> WriteEnv {
            env_of(&self.base.join("no-temp"), Some(&self.home), None)
        }

        fn classify(&self, target: &Path, session_roots: &[PathBuf]) -> WritePathDecision {
            classify_write_path_in(
                target.to_str().unwrap(),
                &self.project,
                &default_config(),
                session_roots,
                &self.env(),
            )
        }
    }

    #[cfg(unix)]
    fn symlink(to: impl AsRef<Path>, at: &Path) {
        std::os::unix::fs::symlink(to.as_ref(), at).unwrap();
    }

    #[cfg(unix)]
    fn assert_denied_as_protected(decision: &WritePathDecision, what: &str) {
        assert!(
            matches!(decision, WritePathDecision::Denied(m) if m.contains("protected location")),
            "{what} must be a deny-list refusal, got: {decision:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_leaf_link_to_a_deny_listed_file_is_refused_whatever_roots_are_approved() {
        // `<root>/leaf -> ~/.ssh/id_rsa`: the leaf kept its in-root spelling, so the deny list never
        // saw `~/.ssh`. The deny list wins over every root, so approving the project, the key's own
        // directory or an unrelated directory changes nothing. The second victim does not exist: the
        // link dangles into the deny-listed directory.
        let t = LeafTree::new();
        let existing = t.home.join(".ssh/id_rsa");
        let missing = t.home.join(".ssh/new_key");
        for (name, victim) in [("to-existing", &existing), ("to-missing", &missing)] {
            let leaf = t.project.join(name);
            symlink(victim, &leaf);
            for roots in [
                vec![],
                vec![t.project.clone()],
                vec![t.home.join(".ssh")],
                vec![t.outside.clone()],
            ] {
                let decision = t.classify(&leaf, &roots);
                assert_denied_as_protected(&decision, &format!("{name} with roots {roots:?}"));
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_leaf_link_into_the_deny_list_through_a_symlinked_directory_is_refused() {
        // The link names `<project>/ssh/id_rsa`, and `<project>/ssh` is itself a link to `~/.ssh`:
        // the landing has to be resolved through the link's own parent too.
        let t = LeafTree::new();
        symlink(t.home.join(".ssh"), &t.project.join("ssh"));
        let leaf = t.project.join("leaf");
        symlink(t.project.join("ssh/id_rsa"), &leaf);
        assert_denied_as_protected(&t.classify(&leaf, &[]), "a link through a linked directory");
    }

    #[cfg(unix)]
    #[test]
    fn a_leaf_link_to_a_file_inside_the_root_is_allowed_under_the_link_spelling() {
        // Allowed, and the path carried is the LINK, not its target: the writers replace a link with
        // a regular file (`a_target_that_is_a_symlink_is_replaced_not_written_through`), so
        // handing them the target would turn "replace the link" into "rewrite the target".
        let t = LeafTree::new();
        let absolute = t.project.join("abs-link");
        symlink(t.project.join("real.txt"), &absolute);
        let relative = t.project.join("rel-link");
        symlink("real.txt", &relative);
        for leaf in [&absolute, &relative] {
            let decision = t.classify(leaf, &[]);
            assert!(
                matches!(&decision, WritePathDecision::Allowed(p) if p == leaf),
                "{leaf:?} must be allowed as itself, got: {decision:?}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_leaf_link_to_a_file_outside_every_root_is_allowed_as_the_link_and_asks_for_no_approval() {
        // POLICY (pending the user's confirmation, see the issue): a link whose end is outside
        // every root and not deny-listed is judged by the link's own location. Every writer but
        // one REPLACES the link and never touches the landing, so an `@ack_*` that approved the
        // landing's directory would grant a session root for a write that does not happen there
        // (`create_file` on `pw -> /etc/passwd` once ended with `["/etc"]` approved). `edit_code`
        // rename writes THROUGH the link and is gated by the second look in `fs`, not here.
        // The ends cover a file in the home directory (once reported as "directly in the home
        // directory") and a missing file below a missing directory.
        let t = LeafTree::new();
        let victim = t.outside.join("victim.txt");
        let absolute = t.project.join("abs-link");
        symlink(&victim, &absolute);
        let relative = t.project.join("rel-link");
        symlink("../outside/victim.txt", &relative);
        let in_home = t.project.join("home-link");
        symlink(t.home.join(".rc"), &in_home);
        let missing = t.project.join("missing-link");
        symlink(t.outside.join("nodir/deep/x.txt"), &missing);
        for leaf in [&absolute, &relative, &in_home, &missing] {
            let decision = t.classify(leaf, &[]);
            assert!(
                matches!(&decision, WritePathDecision::Allowed(p) if p == leaf),
                "{leaf:?} must be allowed as the link, with no approval to offer, got: {decision:?}"
            );
        }
        // The project-relative RAW path (the form the tools receive) is the same question.
        let decision = t.classify(Path::new("abs-link"), &[]);
        assert!(
            matches!(&decision, WritePathDecision::Allowed(p) if *p == absolute),
            "a project-relative raw path must be judged the same way, got: {decision:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_dangling_leaf_link_is_denied_only_when_the_path_it_names_is_deny_listed() {
        // A write through a dangling link would CREATE its target, so the path it names is
        // resolved through its deepest existing ancestor and the deny list is asked of that.
        // Anywhere else it is the link that gets replaced (see the policy test above).
        let t = LeafTree::new();
        let allowed: [(&str, PathBuf); 3] = [
            ("missing-file", t.outside.join("missing.txt")),
            ("missing-dirs", t.outside.join("nodir/deep/x.txt")),
            ("missing-inside", t.project.join("nodir/new.txt")),
        ];
        for (name, target) in allowed {
            let leaf = t.project.join(name);
            symlink(&target, &leaf);
            let decision = t.classify(&leaf, &[]);
            assert!(
                matches!(&decision, WritePathDecision::Allowed(p) if *p == leaf),
                "{name}: must be allowed as the link, got: {decision:?}"
            );
        }
        let denied: [(&str, PathBuf); 3] = [
            ("deny-missing-file", t.home.join(".ssh/new_key")),
            ("deny-missing-dirs", t.home.join(".ssh/nodir/deep/k")),
            ("deny-relative", PathBuf::from("../home/.ssh/new_key")),
        ];
        for (name, target) in denied {
            let leaf = t.project.join(name);
            symlink(&target, &leaf);
            assert_denied_as_protected(&t.classify(&leaf, &[]), name);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_leaf_link_chain_is_followed_to_its_end() {
        let t = LeafTree::new();
        let victim = t.outside.join("victim.txt");

        // a -> b -> outside/victim.txt: out of the roots, not deny-listed, so the link itself
        // is what is judged (policy test above)
        symlink(&victim, &t.project.join("b1"));
        symlink("b1", &t.project.join("a1"));
        let decision = t.classify(&t.project.join("a1"), &[]);
        assert!(
            matches!(&decision, WritePathDecision::Allowed(p) if *p == t.project.join("a1")),
            "a chain out of the roots is allowed as its first link, got: {decision:?}"
        );

        // a -> b -> project/real.txt stays in the root
        symlink(t.project.join("real.txt"), &t.project.join("b2"));
        symlink("b2", &t.project.join("a2"));
        let decision = t.classify(&t.project.join("a2"), &[]);
        assert!(
            matches!(&decision, WritePathDecision::Allowed(p) if *p == t.project.join("a2")),
            "an in-root chain must be allowed as its first link, got: {decision:?}"
        );

        // a -> b -> ~/.ssh/id_rsa: only the LAST hop is deny-listed, and only following the chain
        // past its first hop finds it
        symlink(t.home.join(".ssh/id_rsa"), &t.project.join("b3"));
        symlink("b3", &t.project.join("a3"));
        assert_denied_as_protected(
            &t.classify(&t.project.join("a3"), &[]),
            "a chain's last hop",
        );

        // The decision is about where the write LANDS: an intermediate hop outside the roots is
        // not written (a replace touches only the first link, a write-through only the end).
        symlink(t.project.join("real.txt"), &t.outside.join("mid"));
        symlink(t.outside.join("mid"), &t.project.join("a4"));
        let decision = t.classify(&t.project.join("a4"), &[]);
        assert!(
            matches!(&decision, WritePathDecision::Allowed(p) if *p == t.project.join("a4")),
            "an intermediate hop outside the roots is not the landing, got: {decision:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_relative_hop_resolves_against_the_directory_of_the_link_that_names_it() {
        // `project/sub/hop -> ../real.txt` is `project/real.txt`; `project/sub/far ->
        // ../../home/.ssh/id_rsa` is `<base>/home/.ssh/id_rsa`, which is deny-listed. Resolving
        // either against the project root, or against the link the chain started from, lands
        // somewhere else (`<base>/../home/...` is not in the deny list).
        let t = LeafTree::new();
        std::fs::create_dir(t.project.join("sub")).unwrap();
        symlink("../real.txt", &t.project.join("sub/hop"));
        symlink("sub/hop", &t.project.join("near"));
        let decision = t.classify(&t.project.join("near"), &[]);
        assert!(
            matches!(&decision, WritePathDecision::Allowed(p) if *p == t.project.join("near")),
            "a relative hop inside a subdirectory must land on real.txt, got: {decision:?}"
        );

        symlink("../../home/.ssh/id_rsa", &t.project.join("sub/far"));
        symlink("sub/far", &t.project.join("distant"));
        assert_denied_as_protected(
            &t.classify(&t.project.join("distant"), &[]),
            "a relative hop out of a subdirectory",
        );
    }

    /// Run `classify` on its own thread so a loop that is not bounded fails the test instead of
    /// hanging the suite.
    #[cfg(unix)]
    fn classify_with_deadline(t: &LeafTree, target: &Path) -> WritePathDecision {
        classify_with_deadline_in(t, target, &t.base.join("no-temp"), None)
    }

    /// `classify_with_deadline` with the temp dir and the cwd root injected.
    #[cfg(unix)]
    fn classify_with_deadline_in(
        t: &LeafTree,
        target: &Path,
        temp: &Path,
        cwd: Option<&Path>,
    ) -> WritePathDecision {
        let (tx, rx) = std::sync::mpsc::channel();
        let (target, project, home, temp, cwd) = (
            target.to_path_buf(),
            t.project.clone(),
            t.home.clone(),
            temp.to_path_buf(),
            cwd.map(Path::to_path_buf),
        );
        std::thread::spawn(move || {
            let env = env_of(&temp, Some(&home), cwd.as_deref());
            let decision = classify_write_path_in(
                target.to_str().unwrap(),
                &project,
                &default_config(),
                &[],
                &env,
            );
            let _ = tx.send(decision);
        });
        rx.recv_timeout(std::time::Duration::from_secs(20))
            .expect("the classifier must terminate on a symlink loop")
    }

    #[cfg(unix)]
    #[test]
    fn a_leaf_link_loop_is_refused_and_does_not_hang() {
        let t = LeafTree::new();
        symlink("self", &t.project.join("self"));
        symlink("two-b", &t.project.join("two-a"));
        symlink("two-a", &t.project.join("two-b"));
        for name in ["self", "two-a"] {
            let decision = classify_with_deadline(&t, &t.project.join(name));
            assert!(
                matches!(&decision, WritePathDecision::Denied(m) if m.contains("symbolic link")),
                "{name}: a loop has no landing and must be a hard denial, got: {decision:?}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_leaf_link_chain_is_followed_for_exactly_the_hop_limit() {
        // `k` links in a row, the last one naming `real.txt`. The limit is a count of links
        // followed: `MAX_LEAF_LINK_HOPS` resolve, one more does not.
        let t = LeafTree::new();
        let chain = |name: &str, k: usize| {
            let first = format!("{name}0");
            for i in 0..k {
                let at = t.project.join(format!("{name}{i}"));
                if i + 1 == k {
                    symlink("real.txt", &at);
                } else {
                    symlink(format!("{name}{}", i + 1), &at);
                }
            }
            t.project.join(first)
        };
        let at_limit = chain("fits", MAX_LEAF_LINK_HOPS);
        let decision = t.classify(&at_limit, &[]);
        assert!(
            matches!(&decision, WritePathDecision::Allowed(p) if *p == at_limit),
            "a chain of {MAX_LEAF_LINK_HOPS} links must resolve, got: {decision:?}"
        );
        // The limit is not free to shrink: 40 is what the kernel itself follows (`MAXSYMLINKS`), so
        // a chain of that depth that works everywhere else must not be refused here. A literal, on
        // purpose: the assertions around it move with the constant, this one does not.
        let kernel_depth = chain("kernel", 40);
        let decision = t.classify(&kernel_depth, &[]);
        assert!(
            matches!(&decision, WritePathDecision::Allowed(p) if *p == kernel_depth),
            "a chain of 40 links must resolve, got: {decision:?}"
        );
        let over = chain("over", MAX_LEAF_LINK_HOPS + 1);
        let decision = t.classify(&over, &[]);
        assert!(
            matches!(&decision, WritePathDecision::Denied(m) if m.contains("symbolic link")),
            "a chain of {} links must be refused, got: {decision:?}",
            MAX_LEAF_LINK_HOPS + 1
        );
        // And not free to GROW past the kernel's depth either, by one: a literal again.
        let past_kernel_depth = chain("past", 41);
        let decision = t.classify(&past_kernel_depth, &[]);
        assert!(
            matches!(&decision, WritePathDecision::Denied(m) if m.contains("symbolic link")),
            "a chain of 41 links must be refused, got: {decision:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_leaf_link_whose_target_sits_under_a_symlinked_directory_resolves_through_it() {
        // `project/dirlink -> home/.ssh` (a directory), then leaves naming `project/dirlink/...`:
        // the spelling is in-root, the landing is in the deny list. The third leaf also dangles
        // below the linked directory.
        let t = LeafTree::new();
        symlink(t.home.join(".ssh"), &t.project.join("dirlink"));
        symlink(t.project.join("dirlink/id_rsa"), &t.project.join("abs"));
        symlink("dirlink/id_rsa", &t.project.join("rel"));
        symlink(
            t.project.join("dirlink/nodir/x.txt"),
            &t.project.join("below"),
        );
        for name in ["abs", "rel", "below"] {
            assert_denied_as_protected(&t.classify(&t.project.join(name), &[]), name);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_leaf_link_is_allowed_with_or_without_an_approval_of_its_end_and_never_past_the_deny_list()
    {
        // The link is what is judged (policy test above), so approving its end's directory
        // neither changes the answer nor is ever asked for. The deny list still wins over a
        // session root and over `extra_write_roots` that cover the end.
        let t = LeafTree::new();
        let to_victim = t.project.join("to-victim");
        symlink(t.outside.join("victim.txt"), &to_victim);
        let to_key = t.project.join("to-key");
        symlink(t.home.join(".ssh/id_rsa"), &to_key);

        for roots in [vec![], vec![t.outside.clone()]] {
            let decision = t.classify(&to_victim, &roots);
            assert!(
                matches!(&decision, WritePathDecision::Allowed(p) if *p == to_victim),
                "roots {roots:?}: must be allowed as the link, got: {decision:?}"
            );
        }
        let config = PathSecurityConfig {
            extra_write_roots: vec![t.outside.clone(), t.home.join(".ssh")],
            ..Default::default()
        };
        for (leaf, ok) in [(&to_victim, true), (&to_key, false)] {
            let decision =
                classify_write_path_in(leaf.to_str().unwrap(), &t.project, &config, &[], &t.env());
            if ok {
                assert!(
                    matches!(&decision, WritePathDecision::Allowed(p) if p == leaf),
                    "{leaf:?} with extra roots, got: {decision:?}"
                );
            } else {
                assert_denied_as_protected(&decision, "a link to the deny list under extra roots");
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_spelled_outside_the_roots_stays_refused_when_it_points_inside() {
        // The link ITSELF is what a replacing writer overwrites, so a link outside the roots (or in
        // the deny list) is refused for where it lives, whatever it points at.
        let t = LeafTree::new();
        let outside_link = t.outside.join("ln");
        symlink(t.project.join("real.txt"), &outside_link);
        let decision = t.classify(&outside_link, &[]);
        assert!(
            matches!(&decision, WritePathDecision::OutsideRoot { resolved } if *resolved == outside_link),
            "a link outside the roots must be refused at its own location, got: {decision:?}"
        );

        let ssh_link = t.home.join(".ssh/ln");
        symlink(t.project.join("real.txt"), &ssh_link);
        assert_denied_as_protected(
            &t.classify(&ssh_link, &[t.home.join(".ssh")]),
            "a link inside the deny list",
        );
    }

    /// A file directly in the home cannot be made writable by an approval (every directory that
    /// contains it is refused as too broad), so the one route to it is the OPERATOR's own config: an
    /// absolute path in `security.extra_write_roots`. That route must admit exactly the file named,
    /// existing or not yet created (`~/.vimrc` on a fresh machine), and nothing next to it.
    /// `docs/issues/archive/2026-10-17-a-write-directly-in-home-has-no-working-approve-write-remedy.md`
    #[cfg(unix)]
    #[test]
    fn an_extra_write_root_naming_one_file_in_the_home_admits_that_file_alone() {
        let t = LeafTree::new();
        let bashrc = t.home.join(".bashrc");
        let vimrc = t.home.join(".vimrc"); // not created: a first write must work too
        std::fs::write(&bashrc, "# rc\n").unwrap();
        let config = PathSecurityConfig {
            extra_write_roots: vec![bashrc.clone(), vimrc.clone()],
            ..Default::default()
        };
        let classify = |p: &Path| {
            classify_write_path_in(p.to_str().unwrap(), &t.project, &config, &[], &t.env())
        };

        for named in [&bashrc, &vimrc] {
            let decision = classify(named);
            assert!(
                matches!(&decision, WritePathDecision::Allowed(p) if p == named),
                "{named:?} is listed, so it must be allowed, got: {decision:?}"
            );
        }
        // Neighbours: another file in the home, and a name that merely starts the same. None is
        // listed, so none may be admitted.
        for other in [
            t.home.join("notes.txt"),
            t.home.join(".bash_profile"),
            t.home.join(".bashrc2"),
        ] {
            let decision = classify(&other);
            assert!(
                matches!(&decision, WritePathDecision::OutsideRoot { .. }),
                "{other:?} is not listed and must stay outside the roots, got: {decision:?}"
            );
        }
        // KNOWN, pinned so the documentation stays true: a root is a path PREFIX, so a path BELOW a
        // listed entry is admitted too. For an existing file the write itself then fails (ENOTDIR);
        // for a listed name that does not exist yet, a directory of that name could be created. That
        // costs the operator that one dotfile and reaches nothing else.
        let below = bashrc.join("x");
        let decision = classify(&below);
        assert!(
            matches!(&decision, WritePathDecision::Allowed(p) if *p == below),
            "a path below a listed entry is admitted by prefix, got: {decision:?}"
        );
    }

    /// The deny list asks first and `extra_write_roots` cannot unlock it, so listing a file in the
    /// home never reaches `~/.ssh`, whether the entry names a key or the directory itself.
    #[cfg(unix)]
    #[test]
    fn a_file_entry_in_the_home_never_unlocks_the_deny_list() {
        let t = LeafTree::new();
        let config = PathSecurityConfig {
            extra_write_roots: vec![
                t.home.join(".bashrc"),
                t.home.join(".ssh/id_rsa"),
                t.home.join(".ssh"),
            ],
            ..Default::default()
        };
        for target in [t.home.join(".ssh/id_rsa"), t.home.join(".ssh/config")] {
            let decision = classify_write_path_in(
                target.to_str().unwrap(),
                &t.project,
                &config,
                &[],
                &t.env(),
            );
            assert_denied_as_protected(&decision, "an extra root that names the deny list");
        }
    }

    /// The denial for a file directly in the home (or in `/`, or above a home) says no APPROVAL can
    /// make the write possible. That is true, and it left the caller with no way forward. The
    /// operator's route exists, so the text must name it.
    #[test]
    fn the_too_broad_denial_names_the_operators_route() {
        let home = PathBuf::from("/h/u");
        for (raw, dir) in [
            ("/h/u/.bashrc", PathBuf::from("/h/u")),
            ("/h/x", PathBuf::from("/h")),
            ("/x", PathBuf::from("/")),
        ] {
            let msg = too_broad_directory_denial_in(raw, &dir, std::slice::from_ref(&home))
                .unwrap_or_else(|| panic!("{raw}: expected a denial"));
            assert!(
                msg.contains("extra_write_roots") && msg.contains("project.toml"),
                "{raw}: the denial must name the operator's config route, got: {msg}"
            );
        }
    }

    /// A NEW folder directly in the home is the other thing an operator wants to create. It needs no
    /// config: the file's directory is a subdirectory of the home, which an approval accepts even
    /// though the directory does not exist yet. So the write is offered an approval, not refused.
    /// (An empty folder with no file in it is not a write; `run_command` makes it.)
    #[cfg(unix)]
    #[test]
    fn a_file_in_a_new_folder_directly_in_the_home_can_be_approved() {
        let t = LeafTree::new();
        let target = t.home.join("projects/new/a.txt");
        let decision = t.classify(&target, &[]);
        let WritePathDecision::OutsideRoot { resolved } = &decision else {
            panic!("a file in a new home subfolder must be offered an approval, got: {decision:?}");
        };
        let dir = resolved.parent().unwrap();
        assert!(!dir.exists(), "the folder does not exist yet");
        let approved = validate_approve_path_in(
            dir.to_str().unwrap(),
            &t.project,
            std::slice::from_ref(&t.home),
        );
        assert!(
            approved.is_ok(),
            "the new folder must be approvable, got: {approved:?}"
        );
        // And once approved it admits the file, so the second call writes it.
        let after = t.classify(&target, &[approved.unwrap()]);
        assert!(
            matches!(&after, WritePathDecision::Allowed(p) if *p == target),
            "an approved new folder must admit its file, got: {after:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_leaf_link_whose_target_has_an_unresolvable_dotdot_is_refused() {
        // `nodir` does not exist, so `nodir/../../x` cannot be collapsed; `starts_with` would
        // match a root that the `..` escapes.
        let t = LeafTree::new();
        let leaf = t.project.join("leaf");
        symlink(t.project.join("nodir/../../x"), &leaf);
        let decision = t.classify(&leaf, &[]);
        assert!(
            matches!(&decision, WritePathDecision::Denied(m) if m.contains("'..'")),
            "an unresolved '..' in the landing must be a hard denial, got: {decision:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_leaf_that_is_not_a_link_is_classified_as_before() {
        let t = LeafTree::new();
        let inside_file = t.project.join("real.txt");
        let inside_missing = t.project.join("new.txt");
        let inside_dir = t.project.join("a-dir");
        std::fs::create_dir(&inside_dir).unwrap();
        for leaf in [&inside_file, &inside_missing, &inside_dir] {
            let decision = t.classify(leaf, &[]);
            assert!(
                matches!(&decision, WritePathDecision::Allowed(p) if p == leaf),
                "{leaf:?} must be allowed as itself, got: {decision:?}"
            );
        }
        let outside_file = t.outside.join("victim.txt");
        let decision = t.classify(&outside_file, &[]);
        assert!(
            matches!(&decision, WritePathDecision::OutsideRoot { resolved } if *resolved == outside_file),
            "a regular file outside the roots must be refused, got: {decision:?}"
        );
        assert_denied_as_protected(
            &t.classify(&t.home.join(".ssh/id_rsa"), &[]),
            "a regular deny-listed file",
        );
        // A leaf below a regular file (ENOTDIR on the lstat) is not a link either.
        let decision = t.classify(&inside_file.join("below"), &[]);
        assert!(
            matches!(&decision, WritePathDecision::Allowed(p) if *p == inside_file.join("below")),
            "a path below a regular file keeps its old answer, got: {decision:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_root_profile_still_classifies_a_leaf_link_as_itself() {
        // `SecurityProfile::Root` is the "no restrictions" profile and returns before the
        // allowlist; it is not given a deny list by this change.
        let t = LeafTree::new();
        let leaf = t.project.join("leaf");
        symlink(t.home.join(".ssh/id_rsa"), &leaf);
        let config = PathSecurityConfig {
            profile: SecurityProfile::Root,
            ..Default::default()
        };
        let decision =
            classify_write_path_in(leaf.to_str().unwrap(), &t.project, &config, &[], &t.env());
        assert!(
            matches!(&decision, WritePathDecision::Allowed(p) if *p == leaf),
            "the Root profile must be unchanged, got: {decision:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_link_outside_the_roots_to_the_deny_list_is_denied_not_offered_an_approval() {
        // `outside/ln -> ~/.ssh/id_rsa`, the link spelled outside every root. Two checks refuse it
        // and they must be asked in this order: if the roots were asked first the answer would be
        // `OutsideRoot`, which the ack layer turns into an `@ack_*` handle for a key file.
        let t = LeafTree::new();
        let ln = t.outside.join("ln");
        symlink(t.home.join(".ssh/id_rsa"), &ln);
        for roots in [vec![], vec![t.outside.clone()]] {
            let decision = t.classify(&ln, &roots);
            assert_denied_as_protected(
                &decision,
                &format!("a link to the deny list, roots {roots:?}"),
            );
            assert!(
                matches!(&decision, WritePathDecision::Denied(m) if !m.contains("(path=\"@ack")),
                "a hard denial must not name an approval: {decision:?}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_leaf_link_in_the_temp_root_or_the_cwd_root_is_judged_like_one_in_the_project() {
        // The temp dir and the server's cwd are write roots too. In each: a link out of every root
        // is allowed as the link (policy test above), a link into the deny list is denied, and a
        // loop is denied.
        let t = LeafTree::new();
        let temp = t.base.join("temp");
        let cwd = t.base.join("cwd");
        std::fs::create_dir(&temp).unwrap();
        std::fs::create_dir(&cwd).unwrap();
        let env = env_of(&temp, Some(&t.home), Some(&cwd));
        for (kind, dir) in [("temp", &temp), ("cwd", &cwd)] {
            let out = dir.join("out");
            symlink(t.outside.join("victim.txt"), &out);
            let key = dir.join("key");
            symlink(t.home.join(".ssh/id_rsa"), &key);
            let looped = dir.join("loop");
            symlink("loop", &looped);
            let classify = |target: &Path| {
                classify_write_path_in(
                    target.to_str().unwrap(),
                    &t.project,
                    &default_config(),
                    &[],
                    &env,
                )
            };
            let decision = classify(&out);
            assert!(
                matches!(&decision, WritePathDecision::Allowed(p) if *p == out),
                "{kind}: a link out of the roots must be allowed as the link, got: {decision:?}"
            );
            assert_denied_as_protected(
                &classify(&key),
                &format!("{kind}: a link to the deny list"),
            );
            let decision = classify_with_deadline_in(&t, &looped, &temp, Some(&cwd));
            assert!(
                matches!(&decision, WritePathDecision::Denied(m) if m.contains("symbolic link")),
                "{kind}: a loop must be denied, got: {decision:?}"
            );
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_leaf_link_that_cannot_be_read_is_refused() {
        // `/proc/1/cwd` is a symlink an unprivileged process can `lstat` but not `readlink`
        // (EACCES), so a link the classifier SEES but cannot follow, without any race. It is
        // refused rather than judged by its own name. The premise does not hold as root, or on a
        // procfs that lets this process read it, and then there is nothing to classify: the test
        // returns, SILENTLY (the harness hides the output of a passing test, so the line below is
        // only seen with `--nocapture`), and the `read_link` failure arm goes untested. Setting
        // `CODESCOUT_REQUIRE_UNREADABLE_LINK_TEST` makes that case a failure instead, for a lane
        // that must not run as root.
        let p = Path::new("/proc/1/cwd");
        let is_link = std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink());
        if !is_link || std::fs::read_link(p).is_ok() {
            let why = format!(
                "a_leaf_link_that_cannot_be_read_is_refused: /proc/1/cwd is {} for this process \
                 (root, or a procfs that allows it), so there is no unreadable link to classify",
                if is_link { "readable" } else { "not a symlink" }
            );
            assert!(
                std::env::var_os("CODESCOUT_REQUIRE_UNREADABLE_LINK_TEST").is_none(),
                "{why}, and CODESCOUT_REQUIRE_UNREADABLE_LINK_TEST forbids skipping"
            );
            eprintln!("SKIPPED {why}");
            return;
        }
        let t = LeafTree::new();
        let decision = t.classify(p, &[]);
        assert!(
            matches!(&decision, WritePathDecision::Denied(m) if m.contains("could not be read")),
            "a link that cannot be read must be a hard denial, got: {decision:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_refusal_through_a_link_names_the_link_and_where_it_lands() {
        // The text of each refusal for a link says it is a link; the deny-list one also names the
        // end. Without that a reader is told that the path they typed is protected, or outside the
        // project, when it is an in-project name.
        let t = LeafTree::new();
        let key = t.project.join("key");
        symlink(t.home.join(".ssh/id_rsa"), &key);
        let looped = t.project.join("loop");
        symlink("loop", &looped);
        let dotdot = t.project.join("dotdot");
        symlink(t.project.join("nodir/../../x"), &dotdot);

        let message = |leaf: &Path| match t.classify(leaf, &[]) {
            WritePathDecision::Denied(m) => m,
            other => panic!("{leaf:?} must be denied, got: {other:?}"),
        };
        let m = message(&key);
        let expected = format!(
            "'{}' is a symbolic link to '{}'",
            key.display(),
            t.home.join(".ssh/id_rsa").display()
        );
        assert!(m.contains(&expected), "expected {expected:?} in: {m}");
        let m = match classify_with_deadline(&t, &looped) {
            WritePathDecision::Denied(m) => m,
            other => panic!("{looped:?} must be denied, got: {other:?}"),
        };
        let expected = format!("'{}' is a symbolic link", looped.display());
        assert!(m.contains(&expected), "expected {expected:?} in: {m}");
        let m = message(&dotdot);
        let expected = format!(
            "'{}' is a symbolic link whose target contains '..'",
            dotdot.display()
        );
        assert!(m.contains(&expected), "expected {expected:?} in: {m}");
    }
}
/// The `.git` pointer file and the `gitdir` files under `.git/worktrees/` are read by the
/// worktree detection on tool calls; none of them is guaranteed to be a regular file.
/// docs/issues/2026-10-20-reads-of-repository-files-that-remain-unbounded-after-the-config-loader-fix.md
#[cfg(all(test, unix))]
mod git_pointer_read_tests {
    use super::*;
    use crate::util::fs::special_file_fixtures::{make_fifo, within_deadline};

    const POINTER: &str = "gitdir: /somewhere/main/.git/worktrees/feat\n";

    fn extend_sparse(path: &Path) {
        let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
        file.set_len(crate::util::fs::MAX_GIT_POINTER_BYTES + 1)
            .unwrap();
    }

    /// `worktree_main_root` has no type check of its own and runs on every usage row and every
    /// activation: a `.git` FIFO, or a link to one, held all of them.
    #[test]
    fn a_fifo_dot_git_has_no_main_root_and_is_not_a_linked_worktree() {
        for linked in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let dot_git = dir.path().join(".git");
            if linked {
                let fifo = dir.path().join("elsewhere-pipe");
                make_fifo(&fifo);
                std::os::unix::fs::symlink(&fifo, &dot_git).unwrap();
            } else {
                make_fifo(&dot_git);
            }
            let root = dir.path().to_path_buf();
            let (main, is_wt) = within_deadline("worktree_main_root, .git a FIFO", move || {
                let _keep = dir;
                (worktree_main_root(&root), is_linked_worktree(&root))
            });
            assert_eq!(main, None, "linked={linked}");
            assert!(!is_wt, "linked={linked}");
        }
    }

    /// Control: a regular pointer gives the main root and a linked worktree; a pointer that is a
    /// link to a regular file is followed, as before; missing and invalid UTF-8 give nothing.
    #[test]
    fn a_regular_dot_git_pointer_is_still_read() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(".git"), POINTER).unwrap();
        assert_eq!(
            worktree_main_root(dir.path()),
            Some(PathBuf::from("/somewhere/main"))
        );
        assert!(is_linked_worktree(dir.path()));

        let linked = tempfile::tempdir().unwrap();
        let real = linked.path().join("real-pointer");
        std::fs::write(&real, POINTER).unwrap();
        std::os::unix::fs::symlink(&real, linked.path().join(".git")).unwrap();
        assert_eq!(
            worktree_main_root(linked.path()),
            Some(PathBuf::from("/somewhere/main"))
        );

        let empty = tempfile::tempdir().unwrap();
        assert_eq!(worktree_main_root(empty.path()), None, "missing");
        std::fs::write(empty.path().join(".git"), [0xff, 0xfe]).unwrap();
        assert_eq!(worktree_main_root(empty.path()), None, "invalid UTF-8");
        assert!(!is_linked_worktree(empty.path()));
    }

    /// A linked worktree of a SUBMODULE has the pointer
    /// `gitdir: <super>/.git/modules/<sub>/worktrees/<name>`. Its main checkout is the submodule,
    /// not the superproject, and the pointer does not name the submodule's work tree, so there is
    /// no main root to give. The old split at the first `.git` component answered `<super>`.
    #[test]
    fn a_submodule_worktree_pointer_gives_no_main_root() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(".git"),
            "gitdir: /somewhere/super/.git/modules/sub/worktrees/feat\n",
        )
        .unwrap();
        assert_eq!(worktree_main_root(dir.path()), None);
    }

    /// `worktree.useRelativePaths` makes git write a pointer relative to the directory of the
    /// `.git` file, which is the worktree root. The main root is that pointer resolved there, an
    /// absolute path, never the relative prefix (`..`) the old split returned.
    #[test]
    fn a_relative_pointer_is_resolved_against_the_worktree_root() {
        let base = tempfile::tempdir().unwrap();
        let wt = base.path().join("wt");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(wt.join(".git"), "gitdir: ../main/.git/worktrees/feat\n").unwrap();
        assert_eq!(
            worktree_main_root(&wt),
            Some(base.path().join("main")),
            "a relative pointer resolves to the absolute main root"
        );

        let nested = base.path().join("main/.worktrees/feat");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(nested.join(".git"), "gitdir: ../../.git/worktrees/feat\n").unwrap();
        assert_eq!(worktree_main_root(&nested), Some(base.path().join("main")));
    }

    /// Only the exact shape `<main>/.git/worktrees/<name>` names a main root.
    #[test]
    fn a_pointer_that_is_not_a_worktree_admin_dir_gives_no_main_root() {
        for pointer in [
            "gitdir: ../x\n",
            "gitdir: /somewhere/main/.git\n",
            "gitdir: /somewhere/main/.git/worktrees\n",
            "gitdir: /somewhere/main/.git/worktrees/feat/extra\n",
            "gitdir: /somewhere/main.git/worktrees/feat\n",
        ] {
            let dir = tempfile::tempdir().unwrap();
            std::fs::write(dir.path().join(".git"), pointer).unwrap();
            assert_eq!(worktree_main_root(dir.path()), None, "{pointer:?}");
        }
    }

    /// A normal checkout: `.git` is a directory. No main root, not a linked worktree, and no
    /// hang or error. (The silence of the log is asserted in `util::fs`.)
    #[test]
    fn a_directory_dot_git_has_no_main_root_and_is_not_a_linked_worktree() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        assert_eq!(worktree_main_root(dir.path()), None);
        assert!(!is_linked_worktree(dir.path()));
    }

    /// A pointer over the limit is no pointer. It starts with a valid one and is then extended
    /// sparse, so only the length check refuses it.
    #[test]
    fn an_oversized_dot_git_pointer_is_no_pointer() {
        let dir = tempfile::tempdir().unwrap();
        let dot_git = dir.path().join(".git");
        std::fs::write(&dot_git, POINTER).unwrap();
        assert!(is_linked_worktree(dir.path()), "control");
        extend_sparse(&dot_git);
        assert!(!is_linked_worktree(dir.path()));
        assert_eq!(worktree_main_root(dir.path()), None);
    }

    /// An entry whose `gitdir` is a FIFO registers nothing and does not hold the listing; the
    /// regular entry beside it is still listed.
    #[test]
    fn a_fifo_gitdir_entry_is_skipped_and_the_listing_goes_on() {
        let dir = tempfile::tempdir().unwrap();
        let wt_root = tempfile::tempdir().unwrap();
        let admin = dir.path().join(".git").join("worktrees");
        std::fs::create_dir_all(admin.join("bad")).unwrap();
        std::fs::create_dir_all(admin.join("good")).unwrap();
        make_fifo(&admin.join("bad").join("gitdir"));
        std::fs::write(
            admin.join("good").join("gitdir"),
            format!("{}/.git\n", wt_root.path().display()),
        )
        .unwrap();
        let root = dir.path().to_path_buf();
        let got = within_deadline("list_git_worktrees, a gitdir FIFO", move || {
            let _keep = dir;
            list_git_worktrees(&root)
        });
        assert_eq!(got, vec![wt_root.path().to_path_buf()]);
    }
}
