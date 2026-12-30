//! Path resolution, glob expansion, and LSP-client acquisition.
//!
//! Moved from `src/tools/symbol/path_helpers.rs` (Phase 6.2). All helpers
//! take `&Agent` or `(&Agent, &dyn LspProvider)` instead of `&ToolContext`.

use std::path::{Component, Path, PathBuf};

use serde_json::Value;

use crate::agent::Agent;
use crate::ast;
use crate::error::RecoverableError;
use crate::lsp::LspProvider;
use crate::tools::blocking::{next_entry, run_blocking_until_dropped};
use crate::usage::completeness_cause::Cause;
use crate::util::fs::{display_path, relative_display_path, strip_verbatim};

/// Lightweight timer for recording LSP first-response latency.
/// Start before the LSP call, then call `.record()` on success.
/// If the LSP call fails and the function returns early, the timer
/// is simply dropped — no timing is recorded.
pub(crate) struct LspTimer {
    start: std::time::Instant,
}

impl LspTimer {
    pub(crate) fn start() -> Self {
        Self {
            start: std::time::Instant::now(),
        }
    }

    pub(crate) async fn record(self, lsp: &dyn LspProvider, lang: &str, root: &Path) {
        lsp.record_first_response(lang, root, self.start.elapsed().as_millis() as i64)
            .await;
    }
}

pub(crate) fn is_glob(path: &str) -> bool {
    path.contains(['*', '?', '['])
}

/// Resolves a relative read path against the workspace named by
/// `workspace_override` (resident-on-demand) rather than the session default.
/// Pass `None` for the default.
///
/// Without this, an overview/read pinned with `workspace=` would resolve the
/// path against the *active* project and miss the pinned one (the per-request
/// pinning gap that `read_file` already closed; see
/// `read_file_honors_workspace_override_pin`).
pub(crate) async fn resolve_read_path_for(
    agent: &Agent,
    workspace_override: Option<&Path>,
    relative_path: &str,
) -> anyhow::Result<PathBuf> {
    if relative_path == "." || relative_path.is_empty() {
        return agent.require_project_root_for(workspace_override).await;
    }
    let project_root = agent.project_root_for(workspace_override).await;
    let security = agent.security_config_for(workspace_override).await;
    let full = crate::util::path_security::validate_read_path(
        relative_path,
        project_root.as_deref(),
        &security,
    )?;
    if !full.exists() {
        let mut hint = String::from(
            "Use tree to explore the directory structure, \
                 or symbols(path) to list symbols in a file or directory.",
        );
        if let Some(neighbours) = describe_neighbours_of_missing(&full) {
            hint.push(' ');
            hint.push_str(&neighbours);
        }
        return Err(RecoverableError::with_hint(
            format!("path not found: {}", full.display()),
            hint,
        )
        .into());
    }
    Ok(full)
}
/// What exists next to a path that does not exist, named so the caller can correct the path
/// without a second call. It says only what it found: the nearest existing directory and, in
/// it, the entries that share a stem with the first missing component (a file that became a
/// directory, or the reverse) or that share a long name prefix with it (a guessed slug).
/// It returns `None` when no ancestor is a directory.
pub(crate) fn describe_neighbours_of_missing(missing: &Path) -> Option<String> {
    // cap-class: NOT_A_CAP — bounds the directory scan that builds a hint sentence; the error is the same with or without a neighbour named
    const MAX_SCANNED: usize = 20_000;
    // cap-class: NOT_A_CAP — bounds how many neighbour names the hint lists; the sentence says "closest", so it never claims a complete list
    const MAX_NAMED: usize = 3;
    const MIN_SHARED_PREFIX: usize = 6;

    let mut first_missing = missing;
    let mut ancestor = missing.parent()?;
    while !ancestor.is_dir() {
        first_missing = ancestor;
        ancestor = ancestor.parent()?;
    }
    let wanted = first_missing.file_name()?.to_string_lossy().into_owned();
    let wanted_stem = first_missing
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| wanted.clone());

    let mut same_stem: Vec<String> = Vec::new();
    let mut close: Vec<(usize, String)> = Vec::new();
    for entry in std::fs::read_dir(ancestor)
        .ok()?
        .take(MAX_SCANNED)
        .flatten()
    {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == wanted {
            continue;
        }
        let shown = if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            format!("{name}/")
        } else {
            name.clone()
        };
        let stem = Path::new(&name)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| name.clone());
        if stem == wanted_stem || name == wanted_stem {
            same_stem.push(shown);
            continue;
        }
        let shared = name
            .chars()
            .zip(wanted.chars())
            .take_while(|(a, b)| a == b)
            .count();
        if shared >= MIN_SHARED_PREFIX {
            close.push((shared, shown));
        }
    }
    same_stem.sort();
    close.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

    let mut out = format!("Nearest existing directory: {}.", ancestor.display());
    if !same_stem.is_empty() {
        same_stem.truncate(MAX_NAMED);
        out.push_str(&format!(
            " It holds {} with the same stem as `{wanted}`.",
            same_stem.join(", ")
        ));
    } else if !close.is_empty() {
        let names: Vec<String> = close.into_iter().take(MAX_NAMED).map(|(_, n)| n).collect();
        out.push_str(&format!(
            " The names in it closest to `{wanted}` are {}.",
            names.join(", ")
        ));
    }
    Some(out)
}

/// What a write tool must hold of the file a LEAF symlink resolves to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinkTarget {
    /// The write REPLACES the link with a regular file (`atomic_write` renames over it), so
    /// nothing is written to the target. The exposure is the READ the tool does first: it reads
    /// the target's bytes through the link, can echo them in an error, and a successful edit
    /// copies them into the project. So the target must pass the READ deny-list, exactly as it
    /// would for `read_file`.
    ReadableByTools,
    /// The write FOLLOWS the link (a raw `fs::write`), so the target must be somewhere a write
    /// could be approved: inside the project, an extra or session root, or the temp dir, and not
    /// deny-listed.
    Writable,
}

/// Validate what a write target's LEAF symlink resolves to, when it is one.
///
/// `validate_write_path` judges a leaf link by the deny list (of the link's own location AND of
/// where the chain ends) and by the roots of the link's OWN location only: every writer but one
/// replaces the link and never touches its end, so the roots have nothing to say about the end.
/// It hands back the link's own spelling, `<root>/leaf -> /elsewhere/file` included when allowed.
/// This look is therefore two different things, by policy:
///
/// - [`LinkTarget::Writable`], used by `edit_code` rename, which writes THROUGH the link
///   (`std::fs::write`): the ONLY check that the end is inside a write root. Delete it and a rename
///   writes anywhere a link points that the deny list does not name.
/// - [`LinkTarget::ReadableByTools`], used by `write_ack::resolve_write_or_capture` and
///   `resolve_write_path_for`: defence in depth, UNTESTED. The classifier already refuses a deny-listed
///   end, no input is known that it allows and this refuses, and mutants that discard the result at
///   either call site survive the whole lib suite. It stays for the window in which a link is
///   re-pointed between the classifier and the read, a window that is real (the review's racing
///   thread flipped a link 142628 times in 8 s and 3922 refusals came from this look alone) and that no
///   deterministic test reaches without a seam between the two looks.
///
/// Both run the resolved target through the existing public validators
/// ([`validate_read_path`](crate::util::path_security::validate_read_path),
/// [`validate_write_path`](crate::util::path_security::validate_write_path)).
///
/// Not shown redundant, so not removed: nothing proves the `ReadableByTools` read deny-list is a
/// subset of what the classifier's two-form deny list covers on every filesystem shape.
///
/// A target that is not a link, or a path that does not exist, is `Ok`. A dangling link is `Ok`
/// under [`LinkTarget::ReadableByTools`] (nothing can be read through it and `atomic_write`
/// replaces it) and refused under [`LinkTarget::Writable`] with a clearer message than the one the
/// caller would give (a write would CREATE its target wherever it points). At its only caller,
/// rename, that arm decides nothing: the pre-image read that follows fails on a dangling link
/// first. It is not a reason the look matters.
///
/// docs/issues/2026-10-17-edit-file-on-a-leaf-symlink-to-a-deny-listed-path-reads-and-copies-the-file.md
pub(crate) fn validate_leaf_link_target(
    resolved: &Path,
    root: &Path,
    security: &crate::util::path_security::PathSecurityConfig,
    session_roots: &[PathBuf],
    policy: LinkTarget,
) -> anyhow::Result<()> {
    let Ok(meta) = std::fs::symlink_metadata(resolved) else {
        return Ok(());
    };
    if !meta.file_type().is_symlink() {
        return Ok(());
    }
    let Ok(target) = std::fs::canonicalize(resolved) else {
        return match policy {
            LinkTarget::ReadableByTools => Ok(()),
            LinkTarget::Writable => anyhow::bail!(
                "write denied: '{}' is a dangling symbolic link, so a write would create its \
                 target somewhere this tool cannot check. Remove the link or write to a path \
                 that is not a link.",
                resolved.display()
            ),
        };
    };
    let target_str = target.to_string_lossy();
    let checked = match policy {
        LinkTarget::ReadableByTools => {
            crate::util::path_security::validate_read_path(&target_str, Some(root), security)
                .map(|_| ())
        }
        LinkTarget::Writable => crate::util::path_security::validate_write_path(
            &target_str,
            root,
            security,
            session_roots,
        )
        .map(|_| ()),
    };
    checked.map_err(|e| {
        anyhow::anyhow!(
            "{e} — reached through the symbolic link '{}'",
            resolved.display()
        )
    })
}

/// Resolve a path for writing, with security validation, against the
/// workspace named by `workspace_override` (resident-on-demand) rather than
/// the session default. Pass `None` for the default.
pub(crate) async fn resolve_write_path_for(
    agent: &Agent,
    workspace_override: Option<&Path>,
    relative_path: &str,
) -> anyhow::Result<PathBuf> {
    let root = agent.require_project_root_for(workspace_override).await?;
    let security = agent.security_config_for(workspace_override).await;
    let session_roots = agent
        .session_write_roots_snapshot_for(workspace_override)
        .await;
    let resolved = crate::util::path_security::validate_write_path(
        relative_path,
        &root,
        &security,
        &session_roots,
    )?;
    // The classifier refuses a link into the deny list but hands back the link's own spelling, and
    // the edit tools read the target through it, so look again at the point of use. UNTESTED defence
    // in depth (a mutant that discards the result survives the lib suite). See
    // `validate_leaf_link_target`.
    validate_leaf_link_target(
        &resolved,
        &root,
        &security,
        &session_roots,
        LinkTarget::ReadableByTools,
    )?;
    Ok(resolved)
}

/// Resolve which library directories to search for a given scope.
/// Returns `(library_name, absolute_root_path)` pairs.
/// For `Scope::Library(name)`, returns a `RecoverableError` if the library
/// lacks local source code. Other scopes silently skip source-unavailable entries.
pub(crate) async fn resolve_library_roots(
    scope: &crate::library::scope::Scope,
    agent: &crate::agent::Agent,
    workspace_override: Option<&std::path::Path>,
) -> anyhow::Result<Vec<(String, PathBuf)>> {
    let registry = match agent
        .with_project_at(workspace_override, |p| Ok(p.library_registry.clone()))
        .await
    {
        Ok(r) => r,
        Err(_) => return Ok(vec![]),
    };

    let matched: Vec<&crate::library::registry::LibraryEntry> = registry
        .all()
        .iter()
        .filter(|entry| scope.includes_library(&entry.name))
        .collect();

    // Only check source_available for explicit single-library scope.
    // Scope::All and Scope::Libraries are used for classification (references)
    // and must silently skip source-unavailable entries rather than erroring.
    if let crate::library::scope::Scope::Library(_) = scope {
        let unavailable: Vec<&str> = matched
            .iter()
            .filter(|e| !e.source_available)
            .map(|e| e.name.as_str())
            .collect();
        if !unavailable.is_empty() {
            let names = unavailable.join(", ");
            return Err(RecoverableError::with_hint(
                format!(
                    "Library source code is not available locally for: {}",
                    names,
                ),
                "To browse library source, download it using the project's build tool \
                 (e.g. ./gradlew dependencies, mvn dependency:sources), then call \
                 workspace(action='register_library', path=\"/path/to/source\", name, language) and retry.",
            )
            .into());
        }
    }

    // Filter out source-unavailable entries for non-error scopes
    Ok(matched
        .iter()
        .filter(|entry| entry.source_available)
        .map(|entry| (entry.name.clone(), entry.path.clone()))
        .collect())
}

/// Format a file path relative to a library root for display.
/// Returns `lib:<name>/<relative_path>` or the absolute path as fallback.
pub(crate) fn format_library_path(lib_name: &str, lib_root: &Path, file_path: &Path) -> String {
    file_path
        .strip_prefix(lib_root)
        .map(|rel| format!("lib:{}/{}", lib_name, display_path(rel)))
        .unwrap_or_else(|_| display_path(file_path))
}

/// Classify a reference path as project, library, or external.
/// Returns (classification_tag, display_path).
///
/// Every root is compared without its Windows verbatim marker: roots arrive
/// canonicalized (`\\?\C:\…`) and reference paths arrive from `file://` URIs
/// (`C:\…`), which never `starts_with` each other (`fed1c5731a623c30`).
pub(crate) fn classify_reference_path(
    path: &Path,
    project_root: &Path,
    library_roots: &[(String, PathBuf)],
) -> (String, String) {
    use crate::util::fs::strip_verbatim;
    // Only the ROOTS are stripped: `path` comes from a URI, which cannot carry the marker.
    let project_root = strip_verbatim(project_root);
    if path.starts_with(&project_root) {
        (
            "project".to_string(),
            relative_display_path(path, &project_root),
        )
    } else if let Some((name, lib_root)) = library_roots
        .iter()
        .map(|(name, root)| (name, strip_verbatim(root)))
        .find(|(_, r)| path.starts_with(r))
    {
        (
            "lib:".to_string() + name,
            format_library_path(name, &lib_root, path),
        )
    } else {
        ("external".to_string(), display_path(path))
    }
}

/// The first hidden (dot) directory in the literal prefix of a glob, before its first wildcard:
/// `.wt` for `.wt/src/*.rs`. The glob walk skips hidden entries, so a glob that points into one
/// matches nothing although the files read by their own path (bug 5aa8fd12265f6a7d). A hidden
/// directory behind a wildcard (`**/.wt/x.rs`) is not found here, and keeps the generic advice.
fn hidden_directory_in_glob_prefix(pattern: &str) -> Option<&str> {
    let segments: Vec<&str> = pattern.split('/').collect();
    // The last segment names a file or a pattern, not a directory.
    for segment in &segments[..segments.len().saturating_sub(1)] {
        if segment.contains(['*', '?', '[', '{']) {
            return None;
        }
        if segment.len() > 1 && segment.starts_with('.') && *segment != ".." {
            return Some(segment);
        }
    }
    None
}

/// `glob` relative to `root`, in the form of the paths that the matcher sees: no root in front, no
/// `.` between two `/`, no doubled or trailing `/`. A `..` stays, and such a glob matches nothing.
/// `None` for an absolute glob that does not start with `root`.
fn glob_below_root(glob: &str, root: &Path) -> Option<String> {
    let glob = Path::new(glob);
    let below = [root, &strip_verbatim(root)]
        .iter()
        .find_map(|root| glob.strip_prefix(root).ok())
        .unwrap_or(glob);
    if below.is_absolute() {
        return None;
    }
    let parts: Vec<_> = below
        .components()
        .filter(|part| *part != Component::CurDir)
        .map(|part| part.as_os_str().to_string_lossy())
        .collect();
    Some(parts.join("/"))
}

/// The directory that each match of `pattern` lies in: what comes before the first glob character,
/// up to the last `/`. Empty when a match can lie anywhere below the root.
fn literal_dir(pattern: &str) -> &str {
    pattern
        .split(['*', '?', '[', '{', '\\'])
        .next()
        .and_then(|literal| literal.rsplit_once('/'))
        .map_or("", |(dir, _)| dir)
}

/// An explicit glob into a registered hidden worktree starts its walk there.
/// The matcher still sees paths relative to the original project.
fn named_hidden_worktree(root: &Path, pattern: &str) -> Option<PathBuf> {
    hidden_directory_in_glob_prefix(pattern)?;
    let prefix = root.join(literal_dir(pattern));
    crate::util::path_security::list_git_worktrees(root)
        .into_iter()
        .filter(|worktree| {
            worktree != root && worktree.starts_with(root) && prefix.starts_with(worktree)
        })
        .filter(|worktree| {
            worktree
                .canonicalize()
                .is_ok_and(|real| real != root && real.starts_with(root))
        })
        .max_by_key(|worktree| worktree.components().count())
}

/// What a glob matched, and what its walk could not read.
#[derive(Debug)]
pub(crate) struct GlobFiles {
    /// The matched files, sorted.
    pub(crate) files: Vec<PathBuf>,
    /// The directory that each match of the glob lies in.
    pub(crate) base: PathBuf,
    /// Entries above or below `base` that the walk could not read.
    pub(crate) unread: usize,
}

/// Whether the entry that `error` could not read lies above or below `base`, the directory that
/// each match of a glob lies in. The walk of a glob starts above `base`, so it also fails on
/// entries beside it, and those hide no match. The rest of the glob is not looked at:
/// `{src,docs}/*.md` has the root as its base, so there each unread entry counts.
fn may_hide_a_match(error: &ignore::Error, base: &Path) -> bool {
    match error {
        ignore::Error::WithPath { path, .. } => path.starts_with(base) || base.starts_with(path),
        _ => true,
    }
}

/// Override-aware twin of [`resolve_glob`]: expands against the workspace named
/// by `workspace_override` (resident-on-demand) rather than the session default.
///
/// The walk runs off the async worker and stops when the call is dropped.
pub(crate) async fn resolve_glob_for(
    agent: &Agent,
    workspace_override: Option<&Path>,
    path_or_glob: &str,
) -> anyhow::Result<GlobFiles> {
    let root = agent.require_project_root_for(workspace_override).await?;

    if !is_glob(path_or_glob) {
        let full = resolve_read_path_for(agent, workspace_override, path_or_glob).await?;
        return Ok(GlobFiles {
            files: vec![full.clone()],
            base: full,
            unread: 0,
        });
    }

    let Some(below_root) = glob_below_root(path_or_glob, &root) else {
        return Err(RecoverableError::with_hint(
            format!("no files matched glob pattern: {}", path_or_glob),
            format!(
                "The glob is absolute and does not start with the project root `{}`. Give it relative to that root. For another project, pass its root as workspace=<absolute path>.",
                strip_verbatim(&root).display()
            ),
        )
        .into());
    };
    let below_root = below_root.as_str();

    // Glob expansion
    let glob = globset::GlobBuilder::new(below_root)
        .literal_separator(false)
        .build()
        .map_err(|e| {
            RecoverableError::with_hint(
                format!("invalid glob pattern '{}': {}", path_or_glob, e),
                "Check glob syntax: use * for any segment, ** for recursive, ? for single char.",
            )
        })?;
    let matcher = glob.compile_matcher();

    let worktree = named_hidden_worktree(&root, below_root);
    // Collected again, so the trailing `/` of a join with nothing does not reach a message.
    let base: PathBuf = root.join(literal_dir(below_root)).components().collect();
    let mut walker = ignore::WalkBuilder::new(worktree.as_deref().unwrap_or(&root))
        .hidden(true)
        .git_ignore(true)
        .build();
    let (walk_root, walk_base) = (root.clone(), base.clone());
    let (files, unread) = run_blocking_until_dropped(move |stop| {
        let mut files = vec![];
        let mut unread = 0;
        while let Some(entry) = next_entry(&mut walker, stop) {
            let entry = match entry {
                Ok(entry) => entry,
                Err(e) => {
                    tracing::warn!(error = %e, "glob: walk entry unreadable");
                    unread += usize::from(may_hide_a_match(&e, &walk_base));
                    continue;
                }
            };
            if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
                continue;
            }
            if let Ok(rel) = entry.path().strip_prefix(&walk_root) {
                if matcher.is_match(rel) {
                    files.push(entry.into_path());
                }
            }
        }
        files.sort();
        (files, unread)
    })
    .await?;

    if files.is_empty() {
        let hint = if let Some(worktree) = worktree {
            format!(
                "The glob searched the worktree `{}` and skips hidden directories and git-ignored entries. Use an exact file path or list the worktree with tree.",
                display_path(worktree.strip_prefix(&root).unwrap_or(&worktree))
            )
        } else {
            match hidden_directory_in_glob_prefix(below_root) {
                Some(dir) => format!(
                    "The glob walk skips hidden (dot) directories and git-ignored entries, and `{dir}` is hidden: its files read by their own path, or list them with tree."
                ),
                None => "Try a broader pattern or use tree to verify the path exists.".to_string(),
            }
        };
        let hint = if unread > 0 {
            // Here and not in the closure: the sink is a task-local.
            crate::usage::completeness_cause::record(Cause::WalkIncomplete);
            format!(
                "The walk under {} could not read {unread} entr{}, so this does not prove that no file matches: check for unreadable directories. {hint}",
                base.display(),
                if unread == 1 { "y" } else { "ies" },
            )
        } else {
            hint
        };
        return Err(RecoverableError::with_hint(
            format!("no files matched glob pattern: {}", path_or_glob),
            hint,
        )
        .into());
    }
    Ok(GlobFiles {
        files,
        base,
        unread,
    })
}

/// Aliases agents habitually reach for when they mean `path`. Unifying the
/// path-param surface on one set means any alias an agent learns works on every
/// path-bearing tool. usage.db shows `file_path` (the native Read/Write
/// signature) is by far the most common miss; `relative_path`/`file` predate it.
pub(crate) const PATH_PARAM_ALIASES: &[&str] = &["file_path", "relative_path", "file"];

/// The same accept-set as [`PATH_PARAM_ALIASES`], as `(received, canonical)`
/// pairs for `Tool::param_aliases`. Derived from one list by hand rather than
/// generated, because `param_aliases` must be `&'static` and a const fn cannot
/// build it; `path_aliases_and_alias_map_agree` (below) pins the two together.
pub(crate) const PATH_PARAM_ALIAS_MAP: crate::tools::param_alias::AliasMap = &[
    ("file_path", "path"),
    ("relative_path", "path"),
    ("file", "path"),
];

/// Extract an optional file path parameter from input, accepting "path" plus
/// the `PATH_PARAM_ALIASES` (`file_path`, `relative_path`, `file`).
pub(crate) fn get_path_param(input: &Value, required: bool) -> anyhow::Result<Option<&str>> {
    match input["path"]
        .as_str()
        .or_else(|| PATH_PARAM_ALIASES.iter().find_map(|a| input.get(*a).and_then(|v| v.as_str())))
    {
        Some(p) => Ok(Some(p)),
        None if required => Err(RecoverableError::with_hint(
            "missing 'path' parameter",
            "Pass the file path, e.g. path=\"src/foo.rs\" — 'file_path' is also accepted. There is no implicit current file; every call needs the path.",
        )
        .into()),
        None => Ok(None),
    }
}

/// Extract a required file path parameter from input. Returns `&str` directly.
/// Accepts "path" plus `PATH_PARAM_ALIASES` — same aliases as `get_path_param`.
pub(crate) fn require_path_param(input: &Value) -> anyhow::Result<&str> {
    input["path"]
        .as_str()
        .or_else(|| PATH_PARAM_ALIASES.iter().find_map(|a| input.get(*a).and_then(|v| v.as_str())))
        .ok_or_else(|| {
            RecoverableError::with_hint(
                "missing 'path' parameter",
                "Pass the file path, e.g. path=\"src/foo.rs\" — 'file_path' is also accepted. There is no implicit current file; every call needs the path.",
            )
            .into()
        })
}

/// Return a `RecoverableError` if the path looks like a markdown file,
/// directing the caller to `edit_file`'s heading grammar instead (reads go through
/// `read_file`, which is heading-addressed by default on markdown paths).
pub(crate) fn guard_not_markdown(path: &Path) -> anyhow::Result<()> {
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        if ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown") {
            return Err(RecoverableError::with_hint(
                "symbol tools do not support markdown files",
                "Use edit_file(path, heading, action, content) for section-level edits, \
                 or plain old_string/new_string for literal string replacements in markdown.",
            )
            .into());
        }
    }
    Ok(())
}

/// Detect language from path and get an LSP client, or error if unavailable.
///
/// Returns `(client, lsp_language_id)` where `lsp_language_id` is the identifier
/// expected by `textDocument/didOpen` (e.g. `"typescriptreact"` for `.tsx` files).
pub(crate) async fn get_lsp_client(
    agent: &Agent,
    lsp: &dyn LspProvider,
    path: &Path,
    workspace_override: Option<&Path>,
) -> anyhow::Result<(std::sync::Arc<dyn crate::lsp::LspClientOps>, String)> {
    let lang = ast::detect_language(path).ok_or_else(|| {
        RecoverableError::with_hint(
            format!("unsupported file type: {:?}", path),
            "LSP symbol analysis supports: rust, python, typescript, tsx, \
             javascript, jsx, go, java, kotlin, c, cpp, csharp, ruby. \
             Use symbols(path) for a tree-sitter fallback on other file types.",
        )
    })?;
    let root = agent.require_project_root_for(workspace_override).await?;
    // A missing file is the usual shape of "this file lives in another checkout": the path was
    // resolved against a root that is not the one the caller meant. Say so here, with the
    // `workspace=` remedy, before the language server fails with `Failed to read file for didOpen`.
    if !path.exists() {
        return Err(RecoverableError::with_hint(
            format!(
                "file not found: '{}' (searched under {})",
                path.display(),
                root.display()
            ),
            crate::tools::read_file::not_found_hint(path),
        )
        .into());
    }
    // A file inside a linked worktree of the project belongs to a server rooted at that worktree:
    // the server rooted at `root` excludes `.worktrees`, so it would answer `null` for ever.
    let root = crate::util::path_security::lsp_root_for(&root, path);
    let mux_override = agent.lsp_mux_override(workspace_override, lang).await;
    let client = lsp.get_or_start(lang, &root, mux_override).await?;
    let language_id = crate::lsp::servers::lsp_language_id(lang);
    Ok((client, language_id.to_string()))
}

/// Returns `true` for transient LSP-mux infrastructure errors that warrant
/// a single retry with a freshly-spawned client.
///
/// Covers three failure modes:
/// 1. mux process gone — "Mux connection lost" / "Failed to spawn mux process"
/// 2. server-side disconnect — "LSP server disconnected" from
///    `LspClient::drain_pending_disconnect`, surfaced when a request was
///    pending at the moment the server died (most common with the Kotlin LSP
///    eviction cycle). The bug file this used to cite was pruned as a
///    duplicate in `c6184884`; the codescout memory `gotchas` (LSP section) is
///    the canonical account of the concurrent-instance failures, per CLAUDE.md.
/// 3. the client died between `get_or_start` and the request, which was never sent —
///    "LSP server is not running"
pub(crate) fn is_mux_disconnect(e: &anyhow::Error) -> bool {
    let s = e.to_string();
    s.contains("Mux connection lost")
        || s.contains("Failed to spawn mux process")
        || s.contains("LSP server disconnected")
        || s.contains(crate::lsp::client::SERVER_NOT_RUNNING)
}

/// Run an LSP operation; on a transient mux disconnect, refetch a fresh
/// client (the manager evicts dead clients on `is_alive() == false`) and
/// retry once.
///
/// Designed for read-only LSP requests (hover, goto_definition, references).
/// The closure may be called twice — keep it idempotent.
pub(crate) async fn retry_on_mux_disconnect<F, Fut, T>(
    agent: &Agent,
    lsp: &dyn LspProvider,
    path: &Path,
    workspace_override: Option<&Path>,
    initial_client: std::sync::Arc<dyn crate::lsp::LspClientOps>,
    initial_lang: String,
    op: F,
) -> anyhow::Result<T>
where
    F: Fn(std::sync::Arc<dyn crate::lsp::LspClientOps>, String) -> Fut,
    Fut: std::future::Future<Output = anyhow::Result<T>>,
{
    match op(initial_client, initial_lang).await {
        Err(e) if is_mux_disconnect(&e) => {
            tracing::warn!("LSP mux disconnect, retrying once: {}", e);
            let (client, lang) = get_lsp_client(agent, lsp, path, workspace_override).await?;
            op(client, lang).await
        }
        other => other,
    }
}

/// Convert a `file://` URI string to a filesystem path.
///
/// Delegates to [`crate::util::file_address::FileAddress::from_uri_str`].
pub(crate) fn uri_to_path(uri: &str) -> Option<PathBuf> {
    crate::util::file_address::FileAddress::from_uri_str(uri)
        .map(crate::util::file_address::FileAddress::into_path)
}

/// Returns `true` if any component of `path` is a well-known build-artifact directory.
/// Used by `references` to suppress noise from generated/vendored code.
pub(crate) fn path_in_excluded_dir(path: &std::path::Path) -> bool {
    const EXCLUDED: &[&str] = &[
        "target",
        "node_modules",
        ".git",
        "dist",
        "build",
        "out",
        "__pycache__",
        ".mypy_cache",
        ".pytest_cache",
        "vendor",
        ".gradle",
        ".idea",
        ".vscode",
    ];
    path.components().any(|c| {
        if let std::path::Component::Normal(name) = c {
            EXCLUDED.iter().any(|&ex| name == std::ffi::OsStr::new(ex))
        } else {
            false
        }
    })
}

/// Check if a path is outside the project root. If so, attempt to discover
/// and register the library. Returns the source tag.
///
/// The containment test compares marker-free spellings: `project_root` is the canonical
/// `\\?\C:\…` on Windows while a language server reports `C:\…` (a `file://` URI cannot carry the
/// marker), and `Path::starts_with` would treat the project's own file as external, register its
/// directory as a library and tag it `lib:<dir>`
/// (`docs/issues/archive/2026-11-07-symbol-at-tags-a-project-file-with-the-first-path-less-library-in-the-registry.md`).
pub(crate) async fn tag_external_path(
    path: &std::path::Path,
    project_root: &std::path::Path,
    agent: &crate::agent::Agent,
    workspace_override: Option<&std::path::Path>,
) -> String {
    if crate::util::fs::strip_verbatim(path)
        .starts_with(crate::util::fs::strip_verbatim(project_root))
    {
        return "project".to_string();
    }

    // Check if already registered
    let registered = agent
        .with_project_at(workspace_override, |p| {
            Ok(p.library_registry
                .is_library_path(path)
                .map(|entry| entry.name.clone()))
        })
        .await;
    if let Ok(Some(name)) = registered {
        return format!("lib:{name}");
    }

    // Attempt auto-discovery
    if let Some(discovered) = crate::library::discovery::discover_library_root(path) {
        let name = discovered.name.clone();
        // Best-effort: no project to register in leaves the tag as it is.
        let _ = agent
            .with_project_at_mut(workspace_override, |project| {
                project.library_registry.register(
                    discovered.name,
                    discovered.path,
                    discovered.language,
                    crate::library::registry::DiscoveryMethod::LspFollowThrough,
                    true,
                );
                // Best-effort save: don't fail the tool call if this fails
                let registry_path = project.root.join(".codescout").join("libraries.json");
                let _ = project.library_registry.save(&registry_path);
                Ok(())
            })
            .await;
        format!("lib:{}", name)
    } else {
        "external".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The alias accept-set exists twice — as names (`PATH_PARAM_ALIASES`, consumed
    /// by the per-call helpers) and as pairs (`PATH_PARAM_ALIAS_MAP`, consumed by the
    /// dispatch normalizer). Adding to one and not the other is silent: the helper
    /// would accept a name the normalizer never renames, so `call()` would see the
    /// alias key and no correction would be announced.
    #[test]
    fn path_aliases_and_alias_map_agree() {
        let from_map: Vec<&str> = PATH_PARAM_ALIAS_MAP.iter().map(|(a, _)| *a).collect();
        assert_eq!(
            from_map, PATH_PARAM_ALIASES,
            "PATH_PARAM_ALIAS_MAP and PATH_PARAM_ALIASES must list the same aliases \
             in the same order"
        );
        assert!(
            PATH_PARAM_ALIAS_MAP.iter().all(|(_, c)| *c == "path"),
            "every path alias must canonicalise to \"path\""
        );
    }

    #[test]
    fn is_mux_disconnect_matches_lsp_server_disconnected() {
        // I-4: 27 edit_code errors + 16 symbols errors in the 2026-05-27 usage
        // analysis surfaced as "LSP server disconnected" — broaden the
        // classifier so retry_on_mux_disconnect catches them too.
        let e = anyhow::anyhow!("LSP server disconnected");
        assert!(is_mux_disconnect(&e));
    }

    #[test]
    fn is_mux_disconnect_matches_mux_lost() {
        let e = anyhow::anyhow!("Mux connection lost while sending textDocument/rename");
        assert!(is_mux_disconnect(&e));
    }

    #[test]
    fn is_mux_disconnect_matches_a_client_that_died_before_the_request() {
        let e = anyhow::anyhow!(crate::lsp::client::SERVER_NOT_RUNNING);
        assert!(is_mux_disconnect(&e));
    }

    #[test]
    fn is_mux_disconnect_rejects_other_errors() {
        let e = anyhow::anyhow!("invalid line range");
        assert!(!is_mux_disconnect(&e));
        let e = anyhow::anyhow!("file not found: src/foo.rs");
        assert!(!is_mux_disconnect(&e));
    }

    #[tokio::test]
    async fn resolve_read_path_for_honors_workspace_override() {
        // Per-request pin regression (docs/issues/2026-06-11-symbols-search-include-docs-and-focus):
        // the symbols overview path resolved via resolve_read_path against the
        // *active* project, so a `workspace=` pin was silently ignored. The _for
        // twin closes that, mirroring read_file's pin support.
        let dir_a = tempfile::tempdir().unwrap();
        let dir_b = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir_a.path().join(".codescout")).unwrap();
        std::fs::create_dir_all(dir_b.path().join(".codescout")).unwrap();
        std::fs::write(dir_a.path().join("only_in_a.rs"), "fn f() {}\n").unwrap();
        let root_a = std::fs::canonicalize(dir_a.path()).unwrap();

        // Default (unpinned) project is B, which has no `only_in_a.rs`.
        let agent = Agent::new(Some(dir_b.path().to_path_buf())).await.unwrap();

        // Unpinned → resolves against B → miss (the bug surface).
        assert!(
            resolve_read_path_for(&agent, None, "only_in_a.rs")
                .await
                .is_err(),
            "unpinned resolution should look in default workspace B and miss A's file"
        );
        // Pinned to A → resolves against A → hit.
        let resolved = resolve_read_path_for(&agent, Some(root_a.as_path()), "only_in_a.rs")
            .await
            .expect("a workspace-pinned resolution must find A's file");
        assert!(
            resolved.ends_with("only_in_a.rs"),
            "got: {}",
            resolved.display()
        );
    }
    /// FR-7: a `.rs` file that became a directory, a wrong name in a real directory, and a
    /// path with no existing directory below the root each name what is there, and nothing
    /// else.
    #[test]
    fn a_missing_path_names_what_exists_next_to_it() {
        let dir = tempfile::tempdir().unwrap();
        let tools = dir.path().join("src/tools");
        std::fs::create_dir_all(tools.join("run_command")).unwrap();
        std::fs::write(tools.join("grep.rs"), "").unwrap();
        std::fs::create_dir_all(dir.path().join("agent")).unwrap();
        std::fs::write(dir.path().join("agent/external.py"), "").unwrap();

        // A file that became a directory.
        let said = describe_neighbours_of_missing(&tools.join("run_command.rs")).unwrap();
        assert!(said.contains("run_command/"), "got: {said}");
        assert!(said.contains("same stem"), "got: {said}");
        assert!(said.contains("Nearest existing directory"), "got: {said}");

        // A wrong name beside the real one: the shared prefix names it.
        let said =
            describe_neighbours_of_missing(&dir.path().join("agent/external_entry.py")).unwrap();
        assert!(said.contains("external.py"), "got: {said}");
        assert!(said.contains("closest"), "got: {said}");

        // No neighbour shares a stem or a long prefix: the directory alone is named.
        let said = describe_neighbours_of_missing(&tools.join("zzz.rs")).unwrap();
        assert!(said.contains("Nearest existing directory"), "got: {said}");
        assert!(
            !said.contains("grep.rs"),
            "must not list unrelated files: {said}"
        );

        // Several levels missing: the nearest existing ancestor is named, and the first
        // missing component is the one compared.
        std::fs::create_dir_all(dir.path().join("agent_lifecycle")).unwrap();
        let said =
            describe_neighbours_of_missing(&dir.path().join("agent_lifecycles/a/b.py")).unwrap();
        assert!(
            said.contains(&format!("{}", dir.path().display())),
            "got: {said}"
        );
        assert!(said.contains("agent_lifecycle/"), "got: {said}");
    }

    /// The read-path error carries the neighbour sentence in its hint.
    #[tokio::test]
    async fn a_path_not_found_error_hint_names_the_neighbour() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        std::fs::create_dir_all(dir.path().join("src/run_command")).unwrap();
        let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
        let err = resolve_read_path_for(&agent, None, "src/run_command.rs")
            .await
            .unwrap_err();
        let rec = err.downcast_ref::<RecoverableError>().expect("recoverable");
        let hint = rec.hint().unwrap_or_default().to_string();
        assert!(hint.contains("run_command/"), "got: {hint}");
        assert!(
            hint.contains("Use tree"),
            "the generic advice stays: {hint}"
        );
    }
    /// BUG 5aa8fd12265f6a7d. A glob whose literal prefix names a hidden directory matches nothing,
    /// because the walk skips dot directories, although the files read by their own path. The
    /// zero must say why, and name the directory, instead of reading as "no such files".
    #[tokio::test]
    async fn a_glob_into_a_hidden_directory_says_the_walk_skips_it() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        std::fs::create_dir_all(dir.path().join(".wt/src")).unwrap();
        std::fs::write(dir.path().join(".wt/src/a.rs"), "fn a() {}\n").unwrap();
        let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();

        let err = resolve_glob_for(&agent, None, ".wt/src/*.rs")
            .await
            .unwrap_err();

        let rec = err.downcast_ref::<RecoverableError>().expect("recoverable");
        let hint = rec.hint().unwrap_or_default().to_string();
        assert!(
            hint.contains("hidden") && hint.contains("`.wt`"),
            "the zero must name the hidden directory the walk skipped: {hint}"
        );
        assert!(
            hint.contains("path"),
            "and say that the file reads by its own path: {hint}"
        );
    }

    /// The matcher sees paths relative to the root, so `./src/*.rs` and the absolute spelling
    /// matched nothing, and `symbols(path=".")` itself offers `./**/*`. The temp dir has a dot
    /// name on Linux: a hidden directory above the root is not one that the walk skips. An overview
    /// of `src/` offers `src//**/*`.
    // mutation: in `glob_below_root`, keep the root, keep `.`, return the glob as it is written, or
    // drop the refusal of an absolute glob; in `resolve_glob_for`, look for the hidden directory in
    // `path_or_glob`. Only Windows tells the two spellings of the root apart.
    #[tokio::test]
    async fn a_glob_matches_in_each_spelling_of_its_directory() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        std::fs::write(dir.path().join("src/a.rs"), "fn a() {}\n").unwrap();
        let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
        let root = agent.require_project_root_for(None).await.unwrap();
        let plain = crate::util::fs::strip_verbatim(&root);
        let shown = plain.display();

        for glob in [
            "src/*.rs".to_string(),
            "./src/*.rs".to_string(),
            "././src/*.rs".to_string(),
            "./**/*".to_string(),
            format!("{shown}/src/*.rs"),
            format!("{shown}/./src/*.rs"),
            format!("{shown}/**/*.rs"),
            "src//**/*.rs".to_string(),
            "src/./*.rs".to_string(),
            "src/**/".to_string(),
        ] {
            let got = resolve_glob_for(&agent, None, &glob).await;
            let got = got.unwrap_or_else(|e| panic!("{glob}: {e:?}"));
            assert_eq!(got.files, [root.join("src/a.rs")], "{glob}");
        }

        let hint_of = |glob: String| {
            let agent = &agent;
            async move {
                let err = resolve_glob_for(agent, None, &glob).await.unwrap_err();
                let hint = err.downcast_ref::<RecoverableError>().unwrap().hint();
                hint.unwrap_or_default().to_string()
            }
        };
        let hint = hint_of(format!("{shown}/src/*.kt")).await;
        assert!(hint.contains("Try a broader pattern"), "{hint}");

        // A sibling whose name starts with the name of the root is not below the root.
        let hint = hint_of(format!("{shown}-other/src/*.rs")).await;
        let named = format!("does not start with the project root `{shown}`");
        assert!(hint.contains(&named), "{hint}");
        assert!(!hint.contains("hidden"), "{hint}");
    }

    /// The two halves of "could this unread entry hold a match": where the matches of a glob lie,
    /// and whether the entry lies above or below that. An error without a path could be anywhere.
    // mutation: either side of the `||` alone, `_ => false`, or no cut at the last `/`.
    #[test]
    fn an_unread_entry_hides_a_match_only_above_or_below_the_directory_of_the_glob() {
        for (glob, dir) in [
            ("src/a/*.rs", "src/a"),
            ("src/a*/b.rs", "src"),
            ("src/{a,b}/c.rs", "src"),
            ("s*/a.rs", ""),
            ("**/*.rs", ""),
        ] {
            assert_eq!(literal_dir(glob), dir, "{glob}");
        }
        let unread = |path: Option<&str>| {
            let io = ignore::Error::Io(std::io::ErrorKind::PermissionDenied.into());
            match path {
                Some(path) => ignore::Error::WithPath {
                    path: path.into(),
                    err: Box::new(io),
                },
                None => io,
            }
        };
        for (path, hides) in [
            (Some("/p/src/a"), true),
            (Some("/p/src/a/deep"), true),
            (Some("/p/src"), true),
            (Some("/p/src/ab"), false),
            (Some("/p/docs"), false),
            (None, true),
        ] {
            let got = may_hide_a_match(&unread(path), Path::new("/p/src/a"));
            assert_eq!(got, hides, "{path:?}");
        }
    }

    /// A glob that matches nothing in a visible directory keeps the generic advice and does not
    /// blame hidden entries: that would be a false reason.
    #[tokio::test]
    async fn a_glob_with_no_match_in_a_visible_directory_does_not_blame_hidden_entries() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        std::fs::write(dir.path().join("src/a.md"), "# a\n").unwrap();
        let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();

        let err = resolve_glob_for(&agent, None, "src/*.rs")
            .await
            .unwrap_err();

        let rec = err.downcast_ref::<RecoverableError>().expect("recoverable");
        let hint = rec.hint().unwrap_or_default().to_string();
        assert!(
            !hint.contains("hidden"),
            "no hidden directory is named by this glob: {hint}"
        );
        assert!(
            hint.contains("Try a broader pattern"),
            "the generic advice stays: {hint}"
        );
    }

    #[tokio::test]
    async fn resolve_write_path_for_honors_workspace_override() {
        // BUG (docs/issues/2026-07-09-edit-code-write-path-ignores-workspace-pin):
        // edit_code's do_* methods resolved full_path via the unpinned
        // resolve_write_path, so a `workspace=` pin was silently ignored and
        // structural edits landed in the session-default project instead of
        // the pinned workspace. The _for parameter closes that, mirroring
        // resolve_read_path_for.
        let dir_a = tempfile::tempdir().unwrap();
        let dir_b = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir_a.path().join(".codescout")).unwrap();
        std::fs::create_dir_all(dir_b.path().join(".codescout")).unwrap();
        let root_a = std::fs::canonicalize(dir_a.path()).unwrap();
        let root_b = std::fs::canonicalize(dir_b.path()).unwrap();

        // Default (unpinned) project is B; pin THIS request to A.
        let agent = Agent::new(Some(dir_b.path().to_path_buf())).await.unwrap();

        let unpinned = resolve_write_path_for(&agent, None, "target.rs")
            .await
            .expect("unpinned resolution should succeed against default workspace B");
        assert!(
            unpinned.starts_with(&root_b),
            "unpinned write path must resolve against default workspace B; got {}",
            unpinned.display()
        );

        let pinned = resolve_write_path_for(&agent, Some(root_a.as_path()), "target.rs")
            .await
            .expect("pinned resolution should succeed against workspace A");
        assert!(
            pinned.starts_with(&root_a),
            "workspace=A pin must resolve the write path against A, not the \
             session-default B; got {}",
            pinned.display()
        );
    }

    // ---- validate_leaf_link_target: what a leaf symlink resolves to ---------------------------
    //
    // `validate_write_path` resolves the parent and keeps the leaf as written. These pin the
    // second look the callers now take. The deny-listed victim is `/etc/shadow` (Linux): the
    // deny list is built from `$HOME`, which a test must not mutate, and `/etc/shadow` is in it
    // regardless. It is never read — the link is refused before any read — so no privilege is
    // involved. Unix-only: needs symlinks.

    /// The controls: nothing the check is NOT for may be refused. A regular file, an absent
    /// path, a link to a harmless file inside the root, and (for the replace-the-link policy)
    /// a link to a harmless file outside the root — `atomic_write` renames over that link and
    /// never touches the victim, so refusing it would be a regression.
    #[cfg(unix)]
    #[test]
    fn a_leaf_link_check_leaves_ordinary_targets_alone() {
        let root = tempfile::tempdir().unwrap();
        let security = crate::util::path_security::PathSecurityConfig::default();
        let regular = root.path().join("regular.txt");
        std::fs::write(&regular, "x").unwrap();
        let inside = root.path().join("inside-link.txt");
        std::os::unix::fs::symlink(&regular, &inside).unwrap();
        let outside_dir = tempfile::tempdir().unwrap();
        let outside_file = outside_dir.path().join("elsewhere.txt");
        std::fs::write(&outside_file, "y").unwrap();
        let outward = root.path().join("outward-link.txt");
        std::os::unix::fs::symlink(&outside_file, &outward).unwrap();
        let dangling = root.path().join("dangling.txt");
        std::os::unix::fs::symlink(outside_dir.path().join("never"), &dangling).unwrap();

        let ok =
            |p: &Path, policy| validate_leaf_link_target(p, root.path(), &security, &[], policy);
        assert!(ok(&regular, LinkTarget::ReadableByTools).is_ok());
        assert!(ok(&regular, LinkTarget::Writable).is_ok());
        assert!(ok(&root.path().join("absent.txt"), LinkTarget::Writable).is_ok());
        assert!(ok(&inside, LinkTarget::ReadableByTools).is_ok());
        assert!(ok(&inside, LinkTarget::Writable).is_ok());
        assert!(ok(&outward, LinkTarget::ReadableByTools).is_ok());
        assert!(ok(&dangling, LinkTarget::ReadableByTools).is_ok());
    }

    /// `resolve_write_path_for` is the resolver `create_file`, `edit_file` and `edit_code` share.
    /// A dangling leaf link to a place outside every write root resolves, as the link: the writers
    /// replace a link and never write to its end, so there is nothing to approve. (This branch had
    /// refused it with an approval for the end's directory; see the policy note in the issue.)
    /// The target does not exist and is never created.
    #[cfg(unix)]
    #[tokio::test]
    async fn resolve_write_path_for_hands_back_a_leaf_link_out_of_the_write_roots_as_the_link() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join(".codescout")).unwrap();
        std::os::unix::fs::symlink("/var/ce_fs_leaf_probe/new.txt", root.path().join("leaf"))
            .unwrap();
        let agent = Agent::new(Some(root.path().to_path_buf())).await.unwrap();
        // The precondition that makes this a test of the POLICY: the end really is outside every
        // write root, so a classifier that asked the roots about it would refuse.
        let security = agent.security_config_for(None).await;
        assert!(
            matches!(
                crate::util::path_security::classify_write_path(
                    "/var/ce_fs_leaf_probe/new.txt",
                    root.path(),
                    &security,
                    &[]
                ),
                crate::util::path_security::WritePathDecision::OutsideRoot { .. }
            ),
            "precondition: /var/ce_fs_leaf_probe/new.txt must be outside the write roots here"
        );
        let resolved = resolve_write_path_for(&agent, None, "leaf")
            .await
            .expect("a link out of the write roots is judged by its own location");
        assert!(resolved.ends_with("leaf"), "got: {resolved:?}");
    }

    /// Deny-listed targets, hermetically. The deny list is built from `$HOME`, which a test must
    /// not mutate (`docs/conventions/test-env-isolation.md`), and a fixed system path such as
    /// `/etc/shadow` is absent on some hosts, where a link to it reads as DANGLING and the
    /// assertion fails for the wrong reason. So this re-executes ITS OWN binary with `HOME` set
    /// for the child only, over a fake `~/.ssh/id_rsa` that exists and is readable; the child is
    /// `fs_leaf_link_probe_child` and it exits non-zero on any failed assertion.
    #[cfg(unix)]
    #[test]
    fn a_leaf_link_to_a_deny_listed_file_is_refused_under_both_policies_in_both_spellings() {
        let fake = tempfile::tempdir().unwrap();
        let home = fake.path().join("home");
        std::fs::create_dir_all(home.join(".ssh")).unwrap();
        std::fs::write(home.join(".ssh/id_rsa"), "FAKE-KEY\n").unwrap();

        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "fs::tests::fs_leaf_link_probe_child",
                "--ignored",
                "--nocapture",
            ])
            .env("HOME", &home)
            .env("CS_FS_PROBE_HOME", &home)
            .output()
            .unwrap();

        assert!(
            out.status.success(),
            "the child probe failed:\n{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            String::from_utf8_lossy(&out.stdout).contains("1 passed"),
            "the child must actually have run: {}",
            String::from_utf8_lossy(&out.stdout)
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    #[ignore = "subprocess helper: run by a_leaf_link_to_a_deny_listed_file_is_refused_under_both_policies_in_both_spellings with a fake $HOME"]
    async fn fs_leaf_link_probe_child() {
        let home = PathBuf::from(std::env::var("HOME").unwrap());
        // This helper writes siblings of $HOME. Refuse to run on a HOME the parent test does not
        // own, so a manual `--ignored` run cannot plant fixtures beside the REAL home.
        assert_eq!(
            std::env::var("CS_FS_PROBE_HOME").ok().as_deref(),
            home.to_str(),
            "only the parent test, which owns a throwaway HOME, may run this"
        );
        let key = home.join(".ssh/id_rsa");
        assert!(key.is_file(), "the parent must have planted the fake key");
        // Siblings of the fake home, inside the directory the parent test created, so the whole
        // fixture is removed with it and the RELATIVE targets below climb only to the common
        // ancestor (a target that climbs past `/` is immune to being resolved from the wrong
        // directory, because `/..` is `/`, which is why the earlier all-the-way-up form could not
        // tell a correct resolver from a broken one).
        let base = home.parent().unwrap().to_path_buf();
        let proj_path = base.join("proj");
        std::fs::create_dir_all(proj_path.join(".codescout")).unwrap();
        std::fs::create_dir_all(proj_path.join("sub")).unwrap();
        std::fs::create_dir_all(base.join("harmless")).unwrap();
        std::fs::write(base.join("harmless/ok.txt"), "fine\n").unwrap();
        let proj_path = proj_path.as_path();
        // The link in `sub/` resolves its target against `proj/sub`: a resolver that took
        // `read_link` at face value and joined it to the project root (or the cwd) would land one
        // level off and miss the deny-list.
        std::os::unix::fs::symlink(&key, proj_path.join("abs.txt")).unwrap();
        std::os::unix::fs::symlink("../home/.ssh/id_rsa", proj_path.join("rel.txt")).unwrap();
        std::os::unix::fs::symlink("../../home/.ssh/id_rsa", proj_path.join("sub/rel.txt"))
            .unwrap();
        std::os::unix::fs::symlink("../../harmless/ok.txt", proj_path.join("sub/harmless.txt"))
            .unwrap();
        for n in ["abs.txt", "rel.txt", "sub/rel.txt", "sub/harmless.txt"] {
            assert!(
                std::fs::read_to_string(proj_path.join(n)).is_ok(),
                "precondition: {n} must resolve"
            );
        }
        let agent = Agent::new(Some(proj_path.to_path_buf())).await.unwrap();
        let security = agent.security_config_for(None).await;

        for name in ["abs.txt", "rel.txt", "sub/rel.txt"] {
            let link = proj_path.join(name);
            for policy in [LinkTarget::ReadableByTools, LinkTarget::Writable] {
                let err = validate_leaf_link_target(&link, proj_path, &security, &[], policy)
                    .expect_err(&format!("{name} {policy:?}: a link to a deny-listed file"));
                let msg = format!("{err:#}");
                assert!(
                    msg.contains("protected location"),
                    "{name} {policy:?}: {msg}"
                );
                assert!(
                    msg.contains(name),
                    "{name} {policy:?}: names the link: {msg}"
                );
            }
            let err = resolve_write_path_for(&agent, None, name)
                .await
                .expect_err(&format!("{name}: the resolver edit_code uses"));
            assert!(
                format!("{err:#}").contains("protected location"),
                "{name}: {err:#}"
            );
        }
        // Control: a RELATIVE link to a harmless file is not refused by the read policy, and the
        // resolver still hands the path back.
        validate_leaf_link_target(
            &proj_path.join("sub/harmless.txt"),
            proj_path,
            &security,
            &[],
            LinkTarget::ReadableByTools,
        )
        .expect("a harmless relative link is not a deny-list hit");
        resolve_write_path_for(&agent, None, "sub/harmless.txt")
            .await
            .expect("control: a harmless relative link still resolves");
    }

    /// The raw-write policy: the target must be writable, and a dangling link cannot be shown
    /// to be. `/etc/passwd` is outside the project, outside the temp dir and not deny-listed,
    /// so it is refused by the ROOT check and not by the deny-list.
    #[cfg(target_os = "linux")]
    #[test]
    fn writable_policy_refuses_a_link_that_leaves_the_write_roots_and_a_dangling_one() {
        // LOUD, not skipped: without this file the link below reads as dangling and the first
        // assertion would fail for the wrong reason.
        assert!(
            Path::new("/etc/passwd").is_file(),
            "/etc/passwd is missing, so this fixture cannot stand for 'a real file outside the roots'"
        );
        let root = tempfile::tempdir().unwrap();
        let security = crate::util::path_security::PathSecurityConfig::default();
        let out = root.path().join("passwd-link");
        std::os::unix::fs::symlink("/etc/passwd", &out).unwrap();
        let dangling = root.path().join("dangling");
        std::os::unix::fs::symlink(root.path().join("..").join("nowhere-1234"), &dangling).unwrap();

        let e1 = validate_leaf_link_target(&out, root.path(), &security, &[], LinkTarget::Writable)
            .expect_err("a link out of the write roots is refused");
        assert!(
            format!("{e1:#}").contains("outside the project root"),
            "{e1:#}"
        );
        let e2 =
            validate_leaf_link_target(&dangling, root.path(), &security, &[], LinkTarget::Writable)
                .expect_err("a dangling link is refused for a write that follows it");
        assert!(format!("{e2:#}").contains("dangling"), "{e2:#}");
        // The read policy has no objection to the same two links.
        assert!(validate_leaf_link_target(
            &out,
            root.path(),
            &security,
            &[],
            LinkTarget::ReadableByTools
        )
        .is_ok());
    }

    #[tokio::test]
    async fn get_lsp_client_honors_workspace_override_for_lsp_root() {
        // Per-request pin regression, defect #2
        // (docs/issues/2026-06-11-lsp-tools-ignore-workspace-pin-path): get_lsp_client
        // resolved the LSP root via the UNPINNED require_project_root(), so every
        // pinned LSP op (references/symbol_at/call_graph/edit_code) silently routed to
        // the ACTIVE project's LSP. We capture the root passed to get_or_start and
        // assert it is the PINNED workspace A, not the default project B.
        use crate::lsp::{LspClientOps, MockLspClient};

        struct RecordingProvider {
            client: std::sync::Arc<MockLspClient>,
            seen_root: std::sync::Arc<std::sync::Mutex<Option<std::path::PathBuf>>>,
        }
        #[async_trait::async_trait]
        impl LspProvider for RecordingProvider {
            async fn get_or_start(
                &self,
                _language: &str,
                workspace_root: &std::path::Path,
                _mux_override: Option<bool>,
            ) -> anyhow::Result<std::sync::Arc<dyn LspClientOps>> {
                *self.seen_root.lock().unwrap() = Some(workspace_root.to_path_buf());
                Ok(std::sync::Arc::clone(&self.client) as std::sync::Arc<dyn LspClientOps>)
            }
            async fn notify_file_changed(&self, _path: &std::path::Path) {}
            async fn shutdown_all(&self) {}
        }

        let dir_a = tempfile::tempdir().unwrap();
        let dir_b = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir_a.path().join(".codescout")).unwrap();
        std::fs::create_dir_all(dir_b.path().join(".codescout")).unwrap();
        std::fs::write(dir_a.path().join("only_in_a.rs"), "fn f() {}\n").unwrap();
        let root_a = std::fs::canonicalize(dir_a.path()).unwrap();

        // Default (unpinned) project is B; pin THIS request to A.
        let agent = Agent::new(Some(dir_b.path().to_path_buf())).await.unwrap();
        let seen_root = std::sync::Arc::new(std::sync::Mutex::new(None));
        let lsp = RecordingProvider {
            client: std::sync::Arc::new(MockLspClient::new()),
            seen_root: seen_root.clone(),
        };

        let file_a = root_a.join("only_in_a.rs");
        get_lsp_client(&agent, &lsp, &file_a, Some(root_a.as_path()))
            .await
            .expect("pinned get_lsp_client should succeed");

        assert_eq!(
            seen_root.lock().unwrap().clone(),
            Some(root_a.clone()),
            "get_lsp_client must pass the PINNED workspace A as the LSP root, not default B"
        );
    }
    /// An `LspProvider` that records the root `get_or_start` is asked for.
    struct RootRecorder {
        client: std::sync::Arc<crate::lsp::MockLspClient>,
        seen_root: std::sync::Arc<std::sync::Mutex<Option<std::path::PathBuf>>>,
    }

    #[async_trait::async_trait]
    impl LspProvider for RootRecorder {
        async fn get_or_start(
            &self,
            _language: &str,
            workspace_root: &std::path::Path,
            _mux_override: Option<bool>,
        ) -> anyhow::Result<std::sync::Arc<dyn crate::lsp::LspClientOps>> {
            *self.seen_root.lock().unwrap() = Some(workspace_root.to_path_buf());
            Ok(std::sync::Arc::clone(&self.client) as std::sync::Arc<dyn crate::lsp::LspClientOps>)
        }
        async fn notify_file_changed(&self, _path: &std::path::Path) {}
        async fn shutdown_all(&self) {}
    }

    /// A repository with one linked worktree `feat` below it, as `git worktree add .worktrees/feat`
    /// leaves it: the admin entry's `gitdir` names the worktree. Returns the guard, the repository
    /// root and the worktree root, both canonical.
    fn repo_with_linked_worktree() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let repo = std::fs::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(repo.join(".codescout")).unwrap();
        std::fs::create_dir_all(repo.join("src")).unwrap();
        std::fs::write(repo.join("src/in_main.rs"), "fn f() {}\n").unwrap();
        let wt = repo.join(".worktrees").join("feat");
        std::fs::create_dir_all(wt.join("src")).unwrap();
        std::fs::write(wt.join("src/in_wt.rs"), "fn g() {}\n").unwrap();
        let entry = repo.join(".git").join("worktrees").join("feat");
        std::fs::create_dir_all(&entry).unwrap();
        std::fs::write(entry.join("gitdir"), format!("{}/.git\n", wt.display())).unwrap();
        (dir, repo, wt)
    }

    /// The root `get_or_start` is asked for when `get_lsp_client` serves `file` with `repo` active.
    async fn root_asked_for(
        repo: &std::path::Path,
        file: &std::path::Path,
    ) -> Option<std::path::PathBuf> {
        let agent = Agent::new(Some(repo.to_path_buf())).await.unwrap();
        let seen_root = std::sync::Arc::new(std::sync::Mutex::new(None));
        let lsp = RootRecorder {
            client: std::sync::Arc::new(crate::lsp::MockLspClient::new()),
            seen_root: seen_root.clone(),
        };
        get_lsp_client(&agent, &lsp, file, None)
            .await
            .expect("get_lsp_client should succeed");
        let seen = seen_root.lock().unwrap().clone();
        seen
    }

    /// docs/issues/2026-11-18-documentsymbol-is-null-for-a-file-in-a-linked-worktree-...: the server
    /// rooted at the repository excludes `.worktrees`, so a file there got `null` for ever.
    #[tokio::test]
    async fn get_lsp_client_asks_for_the_worktree_root_for_a_file_in_a_linked_worktree() {
        let (_guard, repo, wt) = repo_with_linked_worktree();
        assert_eq!(
            root_asked_for(&repo, &wt.join("src/in_wt.rs")).await,
            Some(wt.clone()),
            "a file inside a linked worktree needs a server rooted at that worktree"
        );
    }

    /// Guard against over-routing: a file of the repository itself keeps the repository root.
    #[tokio::test]
    async fn get_lsp_client_asks_for_the_project_root_for_a_file_outside_every_worktree() {
        let (_guard, repo, _wt) = repo_with_linked_worktree();
        assert_eq!(
            root_asked_for(&repo, &repo.join("src/in_main.rs")).await,
            Some(repo.clone())
        );
    }
}
