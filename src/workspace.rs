use std::path::{Path, PathBuf};

/// Sentinel project ID used when no specific sub-project claims a file or
/// when the root of the workspace has no build manifest.
pub const ROOT_PROJECT_ID: &str = "root";

/// A project discovered by manifest walk during onboarding.
#[derive(Debug, Clone)]
pub struct DiscoveredProject {
    pub id: String,
    pub relative_root: PathBuf,
    pub languages: Vec<String>,
    pub manifest: Option<String>,
}

/// Read up to `max_bytes` of a file as UTF-8. Used for manifest reads where
/// an unbounded `read_to_string` would DoS if the file is pathologically large.
/// Returns `Err` if the file cannot be opened or if the truncated bytes are
/// not valid UTF-8 — both are treated as "skip this manifest" by callers.
fn read_file_capped(path: &Path, max_bytes: u64) -> std::io::Result<String> {
    use std::io::Read;
    let f = std::fs::File::open(path)?;
    let mut buf = String::new();
    f.take(max_bytes).read_to_string(&mut buf)?;
    Ok(buf)
}

/// The name of a directory whose own name is not UTF-8.
const UNNAMED: &str = "unnamed";

/// The name of the directory at `path`, as an id is made from it.
fn directory_name(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(UNNAMED)
        .to_string()
}

/// The workspace's name in the ids of its members. A linked worktree has a directory name of its
/// own; its members keep the ids they have in the main checkout, because their memories lie under
/// those ids.
fn checkout_name(workspace_root: &Path) -> String {
    crate::util::path_security::worktree_main_root(workspace_root)
        .and_then(|main| Some(main.file_name()?.to_str()?.to_string()))
        .unwrap_or_else(|| directory_name(workspace_root))
}

/// A member's path as an id: `-` for `/`.
fn path_id(relative_root: &Path) -> String {
    crate::util::fs::to_forward_slash(relative_root).replace('/', "-")
}

/// The first id for a member that is not `taken`: its directory's name, its path with `-` for
/// `/`, that path after the name of the workspace, then the same with a number.
///
/// The path alone is not enough: for a member directly below the root it is the name again.
fn unused_member_id(
    name: String,
    relative_root: &Path,
    workspace_name: &str,
    taken: impl Fn(&str) -> bool,
) -> String {
    let path_id = path_id(relative_root);
    let full_id = format!("{workspace_name}-{path_id}");
    let mut id = name;
    let mut fallbacks = [path_id, full_id.clone()]
        .into_iter()
        .chain((2..).map(|n| format!("{full_id}-{n}")));
    while taken(&id) {
        id = fallbacks.next().expect("the numbers do not end");
    }
    id
}

/// Walk the workspace root for build manifests and return discovered sub-projects.
///
/// Every id is unique. The names of the root are never the id of a member, whether or not the
/// root has a manifest: `ROOT_PROJECT_ID`, and the directory's name, under which the root is
/// listed and its index is stored.
pub fn discover_projects(
    workspace_root: &Path,
    max_depth: usize,
    exclude: &[String],
) -> Vec<DiscoveredProject> {
    let mut found = manifest_projects(workspace_root, max_depth, exclude, |_| true);

    // File-content dominance pass (after the manifest-based domination logic, so
    // it doesn't perturb project detection). Each project's `languages` should
    // reflect its actual file mix (dominance-ordered), not just its build
    // manifest — a polyglot root whose manifest ≠ dominant language (e.g. a
    // Python repo keeping package.json for tooling) was mislabeled. Manifest-only
    // dirs (empty scan) keep their manifest langs unchanged.
    // (2026-06-03-project-languages-from-manifest-not-files)
    for p in &mut found {
        let dominance =
            scan_languages_by_dominance(&workspace_root.join(&p.relative_root)).languages;
        if !dominance.is_empty() {
            p.languages = merge_languages(dominance, &p.languages);
        }
    }

    // Ensure root project is first
    if let Some(root_idx) = found
        .iter()
        .position(|p| p.relative_root == std::path::Path::new("."))
    {
        if root_idx != 0 {
            let root = found.remove(root_idx);
            found.insert(0, root);
        }
    }

    found
}

/// The projects [`discover_projects`] lists, with their ids, shallowest first and with the
/// languages of the manifest only. The walk enters a directory below the root only when `enters`
/// accepts its path relative to the root; the result describes the directories it entered.
fn manifest_projects(
    workspace_root: &Path,
    max_depth: usize,
    exclude: &[String],
    enters: impl Fn(&Path) -> bool + Send + Sync + 'static,
) -> Vec<DiscoveredProject> {
    let manifests: &[(&str, &[&str])] = &[
        ("Cargo.toml", &["rust"]),
        ("build.gradle.kts", &["kotlin", "java"]),
        ("build.gradle", &["kotlin", "java"]),
        ("go.mod", &["go"]),
        ("pom.xml", &["java"]),
        ("CMakeLists.txt", &["c", "cpp"]),
        ("mix.exs", &["elixir"]),
        ("Gemfile", &["ruby"]),
    ];
    let conditional_manifests: &[(&str, &[&str])] = &[
        ("package.json", &["typescript", "javascript"]),
        ("pyproject.toml", &["python"]),
        ("setup.py", &["python"]),
        ("requirements.txt", &["python"]),
    ];

    let mut manifest_dirs: std::collections::BTreeMap<PathBuf, (String, Vec<String>)> =
        std::collections::BTreeMap::new();

    let walker = ignore::WalkBuilder::new(workspace_root)
        .hidden(true)
        .git_ignore(true)
        .max_depth(Some(max_depth + 1))
        .filter_entry({
            let root = workspace_root.to_path_buf();
            move |entry| {
                entry.depth() == 0
                    || !entry.file_type().is_some_and(|t| t.is_dir())
                    || enters(entry.path().strip_prefix(&root).unwrap_or(entry.path()))
            }
        })
        .build();

    for entry in walker.flatten() {
        if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().to_string();
        let dir = entry.path().parent().unwrap_or(entry.path()).to_path_buf();

        let rel_dir = dir.strip_prefix(workspace_root).unwrap_or(&dir);

        // Skip excluded directories
        if exclude.iter().any(|ex| {
            rel_dir
                .components()
                .any(|c| c.as_os_str().to_string_lossy() == *ex)
        }) {
            continue;
        }

        // Skip node_modules explicitly (ignore crate won't skip without .gitignore)
        if rel_dir
            .components()
            .any(|c| c.as_os_str() == "node_modules")
        {
            continue;
        }

        // Check unconditional manifests
        for (manifest_name, langs) in manifests {
            if file_name == *manifest_name && !manifest_dirs.contains_key(&dir) {
                manifest_dirs.insert(
                    dir.clone(),
                    (
                        manifest_name.to_string(),
                        langs.iter().map(|s| s.to_string()).collect(),
                    ),
                );
                break;
            }
        }

        // Check conditional manifests
        for (manifest_name, langs) in conditional_manifests {
            if file_name != *manifest_name || manifest_dirs.contains_key(&dir) {
                continue;
            }
            if *manifest_name == "package.json" {
                // Cap read at 1 MiB — matches config-file cap. A package.json
                // above this is pathological and would otherwise DoS agent
                // startup (discover_projects is called on every Agent::new /
                // activate, so a large manifest pays on every activation).
                if let Ok(content) = read_file_capped(entry.path(), 1024 * 1024) {
                    if let Ok(json) = serde_json::from_str::<serde_json::Value>(&content) {
                        let has_scripts = json
                            .get("scripts")
                            .and_then(|v| v.as_object())
                            .map(|o| !o.is_empty())
                            .unwrap_or(false);
                        let has_main = json.get("main").is_some() || json.get("module").is_some();
                        if !has_scripts && !has_main {
                            continue;
                        }
                    } else {
                        continue;
                    }
                } else {
                    continue;
                }
            }
            if *manifest_name == "requirements.txt" && dir.join("pyproject.toml").exists() {
                continue;
            }
            manifest_dirs.insert(
                dir.clone(),
                (
                    manifest_name.to_string(),
                    langs.iter().map(|s| s.to_string()).collect(),
                ),
            );
            break;
        }
    }

    let workspace_name = directory_name(workspace_root);
    let checkout_name = checkout_name(workspace_root);

    // Sort by depth so shallower (parent) projects come first
    let mut dirs: Vec<_> = manifest_dirs.into_iter().collect();
    dirs.sort_by_key(|(p, _)| p.components().count());

    let mut found: Vec<DiscoveredProject> = Vec::new();
    let mut found_roots: Vec<PathBuf> = Vec::new();

    for (dir, (manifest, languages)) in dirs {
        let rel = dir.strip_prefix(workspace_root).unwrap_or(&dir);
        let rel_path = if rel.as_os_str().is_empty() {
            PathBuf::from(".")
        } else {
            rel.to_path_buf()
        };

        // Skip if dominated by a shallower project with matching language
        let dominated = found_roots.iter().any(|existing| {
            if rel_path == std::path::Path::new(".") || existing == std::path::Path::new(".") {
                return false;
            }
            rel_path.starts_with(existing)
                && found.iter().any(|p| {
                    p.relative_root == *existing
                        && p.languages.iter().any(|l| languages.contains(l))
                })
        });
        if dominated {
            continue;
        }

        let id = if rel_path == std::path::Path::new(".") {
            workspace_name.clone()
        } else {
            directory_name(&rel_path)
        };

        let final_id = if rel_path == std::path::Path::new(".") {
            id
        } else {
            unused_member_id(id, &rel_path, &checkout_name, |candidate| {
                candidate == ROOT_PROJECT_ID
                    || candidate == checkout_name
                    || found.iter().any(|p| p.id == candidate)
            })
        };

        found_roots.push(rel_path.clone());
        found.push(DiscoveredProject {
            id: final_id,
            relative_root: rel_path,
            languages,
            manifest: Some(manifest),
        });
    }

    found
}
/// Add the `[[project]]` entries a user declared in `workspace.toml` to the manifest-walk
/// result, so a directory with no build manifest (or one the walk cannot see) can be a member.
///
/// The walk stays the authority: a declared entry never renames or replaces a discovered
/// project. Onboarding writes every discovered project back into `workspace.toml` as a
/// `[[project]]` snapshot, so an entry that names a discovered root is the expected case and
/// changes nothing.
///
/// A declared entry is skipped, never repaired, unless its root is a relative path to an
/// existing directory that stays inside the workspace and is not named by `exclude`, and its
/// id is unused and names no path. A mis-rooted file once declared eight roots that did not
/// exist, and each became a memory directory
/// (`docs/issues/archive/2026-08-08-workspace-toml-mis-rooted-declared-sibling-repos-as-projects.md`).
/// Each skip is logged, because a member that silently fails to appear is the defect this
/// function exists to end.
pub fn merge_declared_projects(
    workspace_root: &Path,
    discovered: Vec<DiscoveredProject>,
    declared: &[crate::config::workspace::ProjectEntry],
    exclude: &[String],
) -> Vec<DiscoveredProject> {
    let mut projects = add_declared_projects(workspace_root, discovered, declared, exclude);
    for p in &mut projects {
        // Only a declared entry has no manifest.
        if p.manifest.is_none() && p.languages.is_empty() {
            p.languages =
                scan_languages_by_dominance(&workspace_root.join(&p.relative_root)).languages;
        }
    }
    projects
}

/// [`merge_declared_projects`] without the language scan of an entry that names no language.
fn add_declared_projects(
    workspace_root: &Path,
    mut discovered: Vec<DiscoveredProject>,
    declared: &[crate::config::workspace::ProjectEntry],
    exclude: &[String],
) -> Vec<DiscoveredProject> {
    let canonical_root =
        std::fs::canonicalize(workspace_root).unwrap_or_else(|_| workspace_root.to_path_buf());

    for entry in declared {
        let skip = |why: &str| {
            tracing::warn!(
                id = %entry.id,
                root = %entry.root,
                "workspace.toml [[project]] entry is not a member: {why}"
            );
        };

        // The workspace root itself, declared as `root = "."`. Onboarding snapshots the root
        // project this way, and the walk already supplies it as the first member, so when it
        // found one the entry is the expected snapshot: nothing to merge, nothing to report.
        // A root the walk did NOT find is still refused below, and still logged.
        if names_the_workspace_root(&entry.root)
            && discovered
                .iter()
                .any(|p| p.relative_root == std::path::Path::new("."))
        {
            continue;
        }

        let Some(relative_root) = declared_relative_root(&entry.root) else {
            skip("its root is not a relative path below the workspace root");
            continue;
        };
        if relative_root.components().any(|c| {
            exclude
                .iter()
                .any(|ex| c.as_os_str().to_string_lossy() == *ex)
        }) {
            skip("its root is named by exclude_projects");
            continue;
        }
        // The canonical path decides, so a link that leaves the workspace is refused.
        let inside = std::fs::canonicalize(workspace_root.join(&relative_root))
            .map(|abs| abs.is_dir() && abs != canonical_root && abs.starts_with(&canonical_root))
            .unwrap_or(false);
        if !inside {
            skip("its root is not an existing directory inside the workspace");
            continue;
        }
        if discovered.iter().any(|p| p.relative_root == relative_root) {
            // The expected case for an onboarding snapshot: the walk already found it.
            continue;
        }
        let id_is_usable = !entry.id.is_empty()
            && !entry.id.contains(['/', '\\'])
            && entry.id != "."
            && entry.id != ".."
            && entry.id != ROOT_PROJECT_ID
            && !discovered.iter().any(|p| p.id == entry.id);
        if !id_is_usable {
            skip("its id is empty, names a path, is reserved or is already used");
            continue;
        }

        discovered.push(DiscoveredProject {
            id: entry.id.clone(),
            relative_root,
            languages: entry.languages.clone(),
            manifest: None,
        });
    }
    discovered
}

/// The id and the relative root of the member at `member`, as [`discover_projects`] with
/// [`merge_declared_projects`] lists it, without the walk of the whole workspace. Both paths are
/// canonical.
///
/// Whether the walk lists a directory depends on the directories above it only, so the first read
/// enters just those, and a directory that is neither listed nor declared costs nothing more. The
/// id also depends on the members that come first, because a repeated name gets a longer id. So
/// for any other directory a second read enters every directory above the deepest level that can
/// hold such a rival, and on that level only one whose name fits the id or that an entry declares.
/// It scans no languages.
pub(crate) fn member_at(
    workspace_root: &Path,
    member: &Path,
    max_depth: usize,
    exclude: &[String],
    declared: &[crate::config::workspace::ProjectEntry],
) -> Option<(String, PathBuf)> {
    let relative = member.strip_prefix(workspace_root).ok()?.to_path_buf();
    if relative.as_os_str().is_empty() {
        return None;
    }

    let path = relative.clone();
    let on_the_path = manifest_projects(workspace_root, max_depth, exclude, move |dir| {
        path.starts_with(dir)
    });
    if on_the_path.iter().any(|p| p.relative_root == relative) {
        // Shallower projects get their ids first, so no rival lies below the member's level.
        let level = relative.components().count();
        let ids = [
            directory_name(&relative),
            format!("{}-{}", checkout_name(workspace_root), path_id(&relative)),
        ];
        return manifest_projects(workspace_root, level, exclude, move |dir| {
            dir.components().count() < level || can_take_an_id_of(dir, &ids)
        })
        .into_iter()
        .find(|p| p.relative_root == relative)
        .map(|p| (p.id, p.relative_root));
    }

    // Not on the walk: only a declared entry can make it a member. An entry is skipped when its id
    // or its root is in use, by a project of the walk or by an earlier entry, so the read enters
    // each directory that can hold a project with an id or a root of any entry.
    let is_member = |root: &Path| {
        std::fs::canonicalize(workspace_root.join(root)).is_ok_and(|abs| abs == member)
    };
    let roots: Vec<PathBuf> = declared
        .iter()
        .filter_map(|e| declared_relative_root(&e.root))
        .collect();
    if !roots.iter().any(|root| is_member(root)) {
        return None;
    }
    let ids: Vec<String> = declared.iter().map(|e| e.id.clone()).collect();
    let found = manifest_projects(workspace_root, max_depth, exclude, move |dir| {
        dir.components().count() < max_depth
            || can_take_an_id_of(dir, &ids)
            || roots.iter().any(|root| root == dir)
    });
    add_declared_projects(workspace_root, found, declared, exclude)
        .into_iter()
        .find(|p| is_member(&p.relative_root))
        .map(|p| (p.id, p.relative_root))
}

/// Can the project at `dir` get one of `ids`, or one of them with a number? Every id of
/// [`unused_member_id`] is the directory's name, or ends with `-` and that name, and can have a
/// number after it. The names are compared without a final number and with `-` for `\\`, as
/// [`path_id`] writes it. A name that is not UTF-8 is `unnamed` in one id and lossy text in the
/// next, so both that directory and one called `unnamed` are accepted. To accept a directory too
/// many is harmless: it is read and gets an id nobody asked for.
fn can_take_an_id_of(dir: &Path, ids: &[String]) -> bool {
    fn comparable(name: &str) -> String {
        name.replace('\\', "-")
            .trim_end_matches(|c: char| c == '-' || c.is_ascii_digit())
            .to_string()
    }
    let Some(name) = dir.file_name().and_then(|n| n.to_str()) else {
        return true;
    };
    let name = comparable(name);
    name.is_empty()
        || name == UNNAMED
        || ids.iter().any(|id| {
            comparable(id)
                .strip_suffix(&name)
                .is_some_and(|before| before.is_empty() || before.ends_with('-'))
        })
}

/// A declared root as a clean relative path, or `None` when it cannot name a directory below
/// the workspace root: empty, `.`, absolute, a drive path, or containing `..`.
///
/// Both separators are accepted because the file is written with forward slashes but hand
/// edited on every platform.
fn declared_relative_root(raw: &str) -> Option<PathBuf> {
    let unified = raw.replace('\\', "/");
    if unified.starts_with('/') {
        return None;
    }
    let mut clean = PathBuf::new();
    for part in unified.split('/').filter(|s| !s.is_empty() && *s != ".") {
        if part == ".." || part.contains(':') {
            return None;
        }
        clean.push(part);
    }
    (!clean.as_os_str().is_empty()).then_some(clean)
}
/// Does a declared root name the workspace root itself: non-empty, relative, and nothing but `.`
/// components (`.`, `./`, `.\`)? An empty string, an absolute path and anything with a real
/// component do not. Kept apart from [`declared_relative_root`], which answers a different
/// question (a directory BELOW the root) and returns `None` for all of these.
fn names_the_workspace_root(raw: &str) -> bool {
    let unified = raw.replace('\\', "/");
    !unified.is_empty()
        && !unified.starts_with('/')
        && unified
            .split('/')
            .all(|part| part.is_empty() || part == ".")
}

/// What [`scan_languages_by_dominance`] found, and whether a bound ended the walk.
pub(crate) struct LanguageScan {
    /// Source languages, most files first.
    pub languages: Vec<String>,
    /// `true` when the file cap or the visit cap ended the walk with entries left, so the
    /// ranking comes from a prefix of the tree (sorted path order) and may name the wrong
    /// dominant language, or none.
    pub truncated: bool,
}

/// Source languages in `dir`, ordered by file-count dominance (most files
/// first). Bounded — `discover_projects` runs on every `Agent::new` / activate,
/// so the walk is depth- and count-capped and gitignore-aware. Ties broken
/// alphabetically for deterministic output. `truncated` says that a count cap ended the walk.
/// (2026-06-03-project-languages-from-manifest-not-files)
pub(crate) fn scan_languages_by_dominance(dir: &Path) -> LanguageScan {
    // cap-class: RESULT_CAP workspace.scan_depth — probed
    const MAX_DEPTH: usize = 6;
    // cap-class: RESULT_CAP workspace.scan_files — probed
    const FILE_CAP: usize = 1000;
    // Entries visited, so a tree of unrecognised files still ends. The scan cap
    // above counts source files only: markup and unknown files must not use it up.
    // cap-class: RESULT_CAP workspace.scan_visits — probed
    const VISIT_CAP: usize = 20_000;
    let mut counts: std::collections::HashMap<&'static str, usize> =
        std::collections::HashMap::new();
    let walker = ignore::WalkBuilder::new(dir)
        .hidden(true)
        .git_ignore(true)
        .max_depth(Some(MAX_DEPTH))
        .sort_by_file_name(|a, b| a.cmp(b))
        .build();
    let mut scanned = 0usize;
    let mut truncated = false;
    for (visited, entry) in walker.flatten().enumerate() {
        if scanned >= FILE_CAP || visited >= VISIT_CAP {
            // An entry is left: the walk yielded one more after the cap was reached.
            truncated = true;
            break;
        }
        if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        if entry
            .path()
            .components()
            .any(|c| c.as_os_str() == "node_modules")
        {
            continue;
        }
        if let Some(lang) = crate::ast::detect_language(entry.path()) {
            if lang != "markdown" {
                scanned += 1;
            }
            *counts.entry(lang).or_default() += 1;
        }
    }
    let mut pairs: Vec<(&'static str, usize)> = counts.into_iter().collect();
    pairs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    LanguageScan {
        languages: pairs.into_iter().map(|(l, _)| l.to_string()).collect(),
        truncated,
    }
}

/// The dominant programming language in `dir` for `primary_language`, skipping
/// documentation/markup kinds that should never be a project's primary language, and whether
/// a count cap cut the scan short (see [`LanguageScan::truncated`]).
pub(crate) fn dominant_language(dir: &Path) -> (Option<String>, bool) {
    const SKIP: &[&str] = &["markdown"];
    let scan = scan_languages_by_dominance(dir);
    let language = scan
        .languages
        .into_iter()
        .find(|l| !SKIP.contains(&l.as_str()));
    (language, scan.truncated)
}

/// Merge file-dominance languages (ordered, most files first) with
/// manifest-declared languages: dominance first, manifest langs appended as a
/// fallback so manifest-only dirs (no source files) still resolve. Order-
/// preserving and de-duplicated.
fn merge_languages(dominance: Vec<String>, manifest: &[String]) -> Vec<String> {
    let mut out = dominance;
    for m in manifest {
        if !out.iter().any(|l| l == m) {
            out.push(m.clone());
        }
    }
    out
}

/// Lexically collapse `.` / `..` components in a path without touching the
/// filesystem. Used to prevent prefix-match bypass in `resolve_project_for_path`
/// — without this, `/workspace/project/../../etc/passwd` would lexically
/// start-with `/workspace/project` and be incorrectly attributed to the project.
///
/// Does not resolve symlinks; if the path exists, prefer `std::fs::canonicalize`.
fn lexically_normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::ParentDir => {
                // Pop a Normal component; otherwise preserve the `..` (e.g. a
                // path starting with `../` has nothing to pop).
                if !matches!(
                    out.components().next_back(),
                    Some(std::path::Component::Normal(_))
                ) {
                    out.push("..");
                } else {
                    out.pop();
                }
            }
            std::path::Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Where a workspace member's memory lives.
///
/// - The root project (`relative_root` is `.`): `<workspace>/.codescout/memories`.
/// - A member that is its own git repository: `<member>/.codescout/memories`. It owns its
///   history, so its memory must not be written into the parent checkout. A `.git` FILE counts
///   too: a submodule or a linked worktree has one. This is also where a by-path activation of
///   that member already reads.
/// - Any other member, or an id no project owns (`relative_root` is `None`; the caller must
///   have validated it, see `Workspace::memory_dir_for_project`):
///   `<workspace>/.codescout/projects/<id>/memories`.
///
/// docs/issues/archive/2026-10-28-a-nested-git-repo-cannot-join-a-workspace-as-a-project-and-pinned-onboarding-mixes-in-the-home-workspace.md
pub fn member_memory_dir(
    workspace_root: &Path,
    project_id: &str,
    relative_root: Option<&Path>,
) -> PathBuf {
    if relative_root == Some(Path::new(".")) {
        return workspace_root.join(".codescout").join("memories");
    }
    if let Some(rel) = relative_root {
        let member_root = workspace_root.join(rel);
        if member_root.join(".git").exists() {
            return member_root.join(".codescout").join("memories");
        }
    }
    workspace_root
        .join(".codescout")
        .join("projects")
        .join(project_id)
        .join("memories")
}

/// A workspace member with two names: the id its workspace gives it, and the name that a server
/// started in its directory uses. The memory points and the code index are filed under a name, so
/// each side misses what the other one filed; the code index of a git submodule has
/// neither name in its key ([`Self::indexes_under_the_parent`]). codescout does not choose: it names
/// the fix.
/// docs/boxes/quality/bugs/2026-12-29-a-declared-workspace-member-whose-id-differs-from-its.md
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TwoNames {
    pub root: PathBuf,
    /// The id in the workspace.
    pub id: String,
    /// The name in the member's own `project.toml`, or that of its directory without the file.
    pub name: String,
}

impl TwoNames {
    /// `None` when `root` calls itself `id` too, when its `project.toml` gives no name (the loader
    /// refuses such a file), and at the root of a linked worktree, which takes its name from the
    /// main checkout (not when `main_twin` finds none, as for a bare repository). A member below
    /// that root takes it from its own directory in the worktree.
    pub fn of(root: &Path, id: &str) -> Option<Self> {
        // `--project .` has no name of its own.
        let root = std::fs::canonicalize(root).ok()?;
        if crate::memory::checkout::main_twin(&root).is_some_and(|twin| twin.is_root) {
            return None;
        }
        let name = if Self::file(&root).exists() {
            // The name only: `load_or_default` can scan the directory for its languages.
            let file = crate::config::project::ProjectConfig::read_project_toml_table(&root)?;
            file.get("project")?.get("name")?.as_str()?.to_string()
        } else {
            root.file_name()?.to_str()?.to_string()
        };
        (name != id).then(|| Self {
            root,
            id: id.to_string(),
            name,
        })
    }

    fn file(root: &Path) -> PathBuf {
        root.join(".codescout").join("project.toml")
    }

    /// Whether `codescout index` files the code of this root under neither of the two names: a root
    /// whose `.git` is a pointer file (a submodule, a worktree of a bare repository) gets the key
    /// `<parent>@<git name>` ([`crate::prompts::WorktreeInfo::name`]), so one name for the member
    /// does not change its code index.
    fn indexes_under_the_parent(&self) -> bool {
        crate::prompts::detect_worktree_info(&self.root)
            .and_then(|info| info.main_repo)
            .is_some()
    }

    /// The edit that gives the member one name, and what must run after it.
    pub fn edit(&self) -> String {
        let Self { root, id, name } = self;
        let file = Self::file(root);
        let verb = if file.exists() { "set" } else { "create" };
        let file = file.display();
        // In the shared code store, an index built in a member of a linked worktree is refused while
        // the main checkout's member has the name, and else takes the name from it.
        let keeps_index =
            self.indexes_under_the_parent() || crate::memory::checkout::main_twin(root).is_some();
        let index = if keeps_index {
            ""
        } else {
            " and `codescout index`"
        };
        format!(
            "{verb} `name = \"{id}\"` under `[project]` in {file}, then run `codescout \
             migrate-memories --in-place`{index} there. What is filed under `{name}` \
             stays and is not read there again: topics come back from their files, a remembered fact \
             must be remembered again."
        )
    }

    /// What is wrong, and [`Self::edit`].
    pub fn note(&self) -> String {
        let Self { id, name, .. } = self;
        let edit = self.edit();
        let filed = if self.indexes_under_the_parent() {
            "Memory points are filed under a name, so each side misses those that the other one \
             filed."
        } else {
            "Memory points and the code index are filed under a name, so each side misses what the \
             other one filed."
        };
        format!(
            "this project has two names: its workspace calls it `{id}`, and a server started in its \
             directory calls it `{name}`. {filed} For one name, {edit} With sqlite-vec and no \
             shared `CODESCOUT_SQLITE_DIR`, each directory also has its own store of memory points, and \
             one name does not join those."
        )
    }
}

/// Resolve which project a file path belongs to using longest-prefix match.
///
/// The input path is lexically normalized (`..` collapsed) before the prefix
/// check so that traversal attempts like `project/../../etc/passwd` cannot
/// lexically match a project root. Callers downstream that read/write the
/// returned project's files must still re-validate the original `file_path`
/// with `path_security` — this function only classifies, it does not gate I/O.
pub fn resolve_project_for_path<'a>(
    projects: &'a [DiscoveredProject],
    workspace_root: &Path,
    file_path: &Path,
) -> Option<&'a DiscoveredProject> {
    let abs_file = if file_path.is_relative() {
        workspace_root.join(file_path)
    } else {
        file_path.to_path_buf()
    };
    let abs_file = lexically_normalize(&abs_file);

    projects
        .iter()
        .filter(|p| {
            let project_abs = if p.relative_root == std::path::Path::new(".") {
                workspace_root.to_path_buf()
            } else {
                workspace_root.join(&p.relative_root)
            };
            let project_abs = lexically_normalize(&project_abs);
            abs_file.starts_with(&project_abs)
        })
        .max_by_key(|p| p.relative_root.components().count())
}

/// State of a project within the workspace.
pub enum ProjectState {
    /// Not yet activated — LSP not started, config not loaded.
    Dormant,
    /// Fully activated with config, memory, LSP running.
    Activated(Box<crate::agent::ActiveProject>),
}

/// A project within the workspace — discovered metadata + runtime state.
pub struct Project {
    pub discovered: DiscoveredProject,
    pub state: ProjectState,
}

impl Project {
    pub fn new_dormant(discovered: DiscoveredProject) -> Self {
        Self {
            discovered,
            state: ProjectState::Dormant,
        }
    }
}

/// The top-level workspace containing all discovered projects.
pub struct Workspace {
    pub root: PathBuf,
    pub projects: Vec<Project>,
    /// Currently focused project ID (used by require_project_root).
    pub focused: Option<String>,
}

impl Workspace {
    pub fn new(root: PathBuf, projects: Vec<Project>) -> Self {
        // Focus defaults to the root project if present, else first project
        let focused = projects
            .iter()
            .find(|p| p.discovered.relative_root == std::path::Path::new("."))
            .or_else(|| projects.first())
            .map(|p| p.discovered.id.clone());
        Self {
            root,
            projects,
            focused,
        }
    }

    /// Return the absolute root path of the focused project.
    pub fn focused_project_root(&self) -> anyhow::Result<PathBuf> {
        let id = self
            .focused
            .as_deref()
            .ok_or_else(|| anyhow::anyhow!("No focused project"))?;
        self.project_root_by_id(id)
    }

    /// Return the absolute root path for a project by ID.
    pub fn project_root_by_id(&self, id: &str) -> anyhow::Result<PathBuf> {
        let project = self
            .projects
            .iter()
            .find(|p| p.discovered.id == id)
            .ok_or_else(|| anyhow::anyhow!("Project '{}' not found in workspace", id))?;
        let abs = if project.discovered.relative_root == std::path::Path::new(".") {
            self.root.clone()
        } else {
            self.root.join(&project.discovered.relative_root)
        };
        Ok(abs)
    }

    /// Resolve root: explicit project ID > file hint > focused project.
    pub fn resolve_root(
        &self,
        project: Option<&str>,
        file_hint: Option<&Path>,
    ) -> anyhow::Result<PathBuf> {
        match (project, file_hint) {
            (Some(id), _) => self.project_root_by_id(id),
            (None, Some(path)) => {
                // Longest-prefix match
                let discovered: Vec<_> =
                    self.projects.iter().map(|p| p.discovered.clone()).collect();
                let result = resolve_project_for_path(&discovered, &self.root, path);
                match result {
                    Some(p) => self.project_root_by_id(&p.id),
                    None => self.focused_project_root(),
                }
            }
            (None, None) => self.focused_project_root(),
        }
    }

    /// Return the focused project, if any.
    pub fn focused_active(&self) -> Option<&Project> {
        let id = self.focused.as_deref()?;
        self.projects.iter().find(|p| p.discovered.id == id)
    }

    pub fn focused_active_mut(&mut self) -> Option<&mut Project> {
        // borrow-checker: clone here to release the immutable borrow on self.focused
        // before mutably iterating self.projects.
        let id = self.focused.clone()?;
        self.projects.iter_mut().find(|p| p.discovered.id == id)
    }

    /// Whether `project_id` names a project of this workspace.
    ///
    /// `memory_dir_for_project` cannot answer this — a lookup miss and a known
    /// non-root project both take its `else` branch — so any caller that accepts
    /// an id from tool input must check here FIRST. Skipping the check is how a
    /// typo silently earned its own `projects/<id>/memories` tree, and how `read`
    /// came to answer "no memory topics exist yet" for a project that never
    /// existed. Measured 2026-08-08; see
    /// `docs/issues/archive/2026-08-08-memory-dir-for-project-materializes-any-id.md`.
    pub fn has_project(&self, project_id: &str) -> bool {
        self.projects.iter().any(|p| p.discovered.id == project_id)
    }

    /// Switch focus to a project by ID.
    ///
    /// Rejects an unknown id. That, plus `Workspace::new` seeding `focused` from
    /// `projects`, is what makes `self.focused` always a real project id — and it
    /// is why `resolve_memory_dir` validates only the caller-supplied id and
    /// leaves the `focused` fallback alone.
    pub fn set_focused(&mut self, project_id: &str) -> anyhow::Result<()> {
        if self.has_project(project_id) {
            self.focused = Some(project_id.to_string());
            Ok(())
        } else {
            Err(anyhow::anyhow!(
                "Project '{}' not found in workspace",
                project_id
            ))
        }
    }

    /// Return all project IDs in the workspace.
    pub fn project_ids(&self) -> Vec<String> {
        self.projects
            .iter()
            .map(|p| p.discovered.id.clone())
            .collect()
    }

    /// Memory directory for a project. Root project -> workspace-level; a member that is its
    /// own git repository -> that member's own `.codescout/memories`; any other member ->
    /// per-project under the workspace. The layout rule lives in [`member_memory_dir`], which
    /// onboarding also calls, so the two cannot disagree.
    ///
    /// PRECONDITION: `project_id` must name a real project — check `has_project`
    /// first. This function cannot enforce it. A lookup miss and a known non-root
    /// project both take the workspace-layout branch, so an unknown id resolves to a
    /// plausible-looking `projects/<id>/memories` path that no project owns, and
    /// `MemoryStore::from_dir` then creates it on read as well as on write.
    ///
    /// An earlier fix stopped unknown ids from co-mingling into the root memory
    /// dir — right, but it routed them here instead of rejecting them, trading a
    /// co-mingling bug for a directory-littering one plus a `read` that reports a
    /// non-existent project as merely empty. Validation now lives in
    /// `resolve_memory_dir`; see
    /// `docs/issues/archive/2026-08-08-memory-dir-for-project-materializes-any-id.md`.
    pub fn memory_dir_for_project(&self, project_id: &str) -> PathBuf {
        let relative_root = self
            .projects
            .iter()
            .find(|p| p.discovered.id == project_id)
            .map(|p| p.discovered.relative_root.as_path());
        member_memory_dir(&self.root, project_id, relative_root)
    }
}

/// Helper to extract `&ActiveProject` from a focused project's activated state.
impl Project {
    pub fn as_active(&self) -> Option<&crate::agent::ActiveProject> {
        match &self.state {
            ProjectState::Activated(ap) => Some(ap.as_ref()),
            ProjectState::Dormant => None,
        }
    }

    pub fn as_active_mut(&mut self) -> Option<&mut crate::agent::ActiveProject> {
        match &mut self.state {
            ProjectState::Activated(ap) => Some(ap.as_mut()),
            ProjectState::Dormant => None,
        }
    }
}

/// Normalize a relative path reference against a base directory without touching
/// the filesystem (handles `../` components manually).
///
/// # Security
///
/// **NOT a filesystem-safe path normalizer.** This function intentionally
/// permits escaping `base` (e.g. `..` components that rise above it), because
/// it exists to resolve cross-project dependency paths in manifest files —
/// a Cargo workspace member may legitimately reference `../sibling-crate`,
/// which resolves to workspace-root/sibling-crate (above `base = project_root`).
///
/// The result is used only as a lookup key against a closed set of known
/// projects (`project_by_abs` in `infer_depends_on`). Unknown paths silently
/// miss the lookup and are discarded — they never reach an I/O sink.
///
/// **Callers wiring this to a filesystem read/write, shell command, or any
/// other capability that acts on the path MUST re-validate with `path_security`
/// (or equivalent) before using the result.** Keep this function private;
/// making it `pub` creates a cross-crate footgun.
fn normalize_path(base: &Path, relative: &str) -> PathBuf {
    let mut result = base.to_path_buf();
    for component in Path::new(relative).components() {
        match component {
            std::path::Component::ParentDir => {
                result.pop();
            }
            std::path::Component::Normal(c) => result.push(c),
            std::path::Component::CurDir => {}
            _ => result.push(component),
        }
    }
    result
}

/// Read one of a discovered sub-project's manifests as text, or `None` when it cannot be used.
/// A project directory holds one manifest that made it a project; the others (a `requirements.txt`
/// beside a `Cargo.toml`, a `settings.gradle`) are whatever the repository put there, so a name can
/// be a link to a FIFO or a device and a plain read would hold the onboarding. The read is a
/// bounded regular-file read ([`crate::util::fs::read_regular_config_text`]); absent, refused,
/// oversized and non-UTF-8 are all "skip this manifest", as a failed read always was. The reason
/// (never the content) goes to the debug log.
fn read_manifest(path: &Path) -> Option<String> {
    match crate::util::fs::read_regular_config_text(path) {
        Ok(text) => Some(text),
        Err(e) => {
            if !e.is_not_found() {
                tracing::debug!("manifest {} skipped: {e}", path.display());
            }
            None
        }
    }
}

/// Parse Cargo.toml `[dependencies]` / `[dev-dependencies]` for `path = "..."` entries.
fn deps_from_cargo(project_root: &Path) -> Vec<String> {
    let Some(content) = read_manifest(&project_root.join("Cargo.toml")) else {
        return vec![];
    };
    let Ok(table) = toml::from_str::<toml::Value>(&content) else {
        return vec![];
    };
    let mut paths = vec![];
    for section in &["dependencies", "dev-dependencies", "build-dependencies"] {
        if let Some(deps) = table.get(section).and_then(|v| v.as_table()) {
            for dep in deps.values() {
                if let Some(p) = dep.get("path").and_then(|v| v.as_str()) {
                    paths.push(p.to_string());
                }
            }
        }
    }
    paths
}

/// Parse package.json for `"file:../..."` or `"workspace:../..."` dependency values.
fn deps_from_npm(project_root: &Path) -> Vec<String> {
    let Some(content) = read_manifest(&project_root.join("package.json")) else {
        return vec![];
    };
    let Ok(pkg) = serde_json::from_str::<serde_json::Value>(&content) else {
        return vec![];
    };
    let mut paths = vec![];
    for section in &["dependencies", "devDependencies", "peerDependencies"] {
        if let Some(deps) = pkg.get(section).and_then(|v| v.as_object()) {
            for val in deps.values() {
                if let Some(s) = val.as_str() {
                    if let Some(path) = s
                        .strip_prefix("file:")
                        .or_else(|| s.strip_prefix("workspace:"))
                    {
                        if path.starts_with("../") || path.starts_with("./") {
                            paths.push(path.to_string());
                        }
                    }
                }
            }
        }
    }
    paths
}

/// Parse pyproject.toml for `{path = "..."}` dependency entries.
fn deps_from_pyproject(project_root: &Path) -> Vec<String> {
    let Some(content) = read_manifest(&project_root.join("pyproject.toml")) else {
        return vec![];
    };
    let Ok(table) = toml::from_str::<toml::Value>(&content) else {
        return vec![];
    };
    let mut paths = vec![];
    // poetry: [tool.poetry.dependencies]
    for dep in table
        .get("tool")
        .and_then(|t| t.get("poetry"))
        .and_then(|p| p.get("dependencies"))
        .and_then(|d| d.as_table())
        .into_iter()
        .flat_map(|t| t.values())
    {
        if let Some(p) = dep.get("path").and_then(|v| v.as_str()) {
            paths.push(p.to_string());
        }
    }
    // PEP 517 / uv: [dependencies] with path entries (less common but handle it)
    for dep in table
        .get("project")
        .and_then(|p| p.get("dependencies"))
        .and_then(|d| d.as_array())
        .into_iter()
        .flatten()
    {
        if let Some(s) = dep.as_str() {
            // Editable path dep: "my-pkg @ file:../sibling" or just "../sibling"
            if let Some(rest) = s.find("@ file:").map(|i| &s[i + 7..]) {
                if rest.starts_with("../") || rest.starts_with("./") {
                    paths.push(rest.to_string());
                }
            }
        }
    }
    paths
}

/// Parse requirements.txt for `-e ../sibling` editable installs.
fn deps_from_requirements(project_root: &Path) -> Vec<String> {
    let Some(content) = read_manifest(&project_root.join("requirements.txt")) else {
        return vec![];
    };
    content
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            let path = line.strip_prefix("-e ")?;
            if path.starts_with("../") || path.starts_with("./") {
                Some(path.to_string())
            } else {
                None
            }
        })
        .collect()
}

/// Parse settings.gradle / settings.gradle.kts for `includeBuild("../sibling")`.
fn deps_from_gradle(project_root: &Path) -> Vec<String> {
    let content = ["settings.gradle.kts", "settings.gradle"]
        .iter()
        .find_map(|f| read_manifest(&project_root.join(f)))
        .unwrap_or_default();

    let mut paths = vec![];
    for line in content.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("includeBuild(") {
            // Extract quoted string: includeBuild("../sibling")
            let inner = rest.trim_end_matches(')').trim();
            let path = inner
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .or_else(|| inner.strip_circumfix('\'', '\''));
            if let Some(p) = path {
                if p.starts_with("../") || p.starts_with("./") {
                    paths.push(p.to_string());
                }
            }
        }
    }
    paths
}

/// Infer cross-project dependencies for a single project from its manifest files.
///
/// Returns a sorted, deduplicated list of project IDs that `project_root` depends on,
/// based on path references found in Cargo.toml, package.json, pyproject.toml,
/// requirements.txt, and settings.gradle(.kts).
///
/// Only same-workspace references are returned — external paths are silently ignored.
pub fn infer_depends_on(
    project_root: &Path,
    workspace_root: &Path,
    all_projects: &[DiscoveredProject],
) -> Vec<String> {
    // Build a map: canonical absolute root → project id
    let project_by_abs: std::collections::HashMap<PathBuf, &str> = all_projects
        .iter()
        .map(|p| (workspace_root.join(&p.relative_root), p.id.as_str()))
        .collect();

    let raw_paths: Vec<String> = [
        deps_from_cargo(project_root),
        deps_from_npm(project_root),
        deps_from_pyproject(project_root),
        deps_from_requirements(project_root),
        deps_from_gradle(project_root),
    ]
    .into_iter()
    .flatten()
    .collect();

    let mut deps = std::collections::BTreeSet::new();
    for raw in raw_paths {
        let abs = normalize_path(project_root, &raw);
        if let Some(&id) = project_by_abs.get(&abs) {
            // Don't add self-references
            if abs != *project_root {
                deps.insert(id.to_string());
            }
        }
    }
    deps.into_iter().collect()
}

#[cfg(test)]
mod two_names_tests {
    use super::TwoNames;

    /// `<tmp>/member`, with `project.toml` when a text is given.
    fn member(project_toml: Option<&str>) -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap().join("member");
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        if let Some(text) = project_toml {
            std::fs::write(root.join(".codescout/project.toml"), text).unwrap();
        }
        (dir, root)
    }

    #[test]
    fn a_member_has_two_names_when_its_own_name_is_not_its_id() {
        for (toml, id, name) in [
            (Some("[project]\nname = \"own\"\n"), "id", Some("own")),
            (Some("[project]\nname = \"id\"\n"), "id", None),
            (None, "id", Some("member")),
            (None, "member", None),
            (Some("not toml"), "id", None),
            (Some("[security]\n"), "id", None),
            (Some(""), "id", None),
        ] {
            let (_dir, root) = member(toml);
            for spelling in [root.clone(), root.join(".codescout/..")] {
                let found = TwoNames::of(&spelling, id).map(|two| two.name);
                assert_eq!(found.as_deref(), name, "{toml:?} {id} {spelling:?}");
            }
        }
    }

    // mutation: drop the `main_twin` check of `TwoNames::of`, or its `is_root`.
    #[test]
    fn the_root_of_a_linked_worktree_has_no_second_name_and_a_member_in_it_can_have_one() {
        let (dir, root) = member(None);
        let meta = dir.path().join("main/.git/worktrees/member");
        std::fs::create_dir_all(&meta).unwrap();
        std::fs::write(meta.join("HEAD"), "ref: refs/heads/x\n").unwrap();
        std::fs::write(root.join(".git"), format!("gitdir: {}\n", meta.display())).unwrap();
        assert!(crate::memory::checkout::main_twin(&root).is_some());

        assert_eq!(TwoNames::of(&root, "id"), None);

        let inside = root.join("inside");
        std::fs::create_dir_all(inside.join(".codescout")).unwrap();
        std::fs::write(
            inside.join(".codescout/project.toml"),
            "[project]\nname = \"own\"\n",
        )
        .unwrap();
        assert_eq!(TwoNames::of(&inside, "own"), None);
        let two = TwoNames::of(&inside, "id").unwrap();
        assert_eq!((&two.root, two.name.as_str()), (&inside, "own"));
        assert!(!two.edit().contains("codescout index"), "{}", two.edit());

        // Git does not carry an ignored `project.toml` into the worktree, and main's is not read.
        let in_main = dir.path().join("main/inside/.codescout");
        std::fs::create_dir_all(&in_main).unwrap();
        std::fs::write(in_main.join("project.toml"), "[project]\nname = \"id\"\n").unwrap();
        std::fs::remove_file(inside.join(".codescout/project.toml")).unwrap();
        let two = TwoNames::of(&inside, "id").unwrap();
        assert_eq!(two.name, "inside");
        assert!(two.edit().starts_with("create `name = \"id\"`"));
    }

    // mutation: leave `indexes_under_the_parent` out of `note` or out of `edit`.
    // docs/boxes/runtime/residuals/2026-12-30-twonames-note-is-partly-false-for-a-git-submodule.md
    #[test]
    fn the_note_of_a_submodule_names_the_memory_points_only() {
        let both = "Memory points and the code index are filed under a name";
        for (gitdir, one_index) in [
            // As `git submodule add` writes it, and as older versions of git did.
            (Some("../.git/modules/member"), true),
            (Some("/super/.git/modules/member"), true),
            (None, false),
        ] {
            let (_dir, root) = member(None);
            match gitdir {
                Some(gitdir) => {
                    std::fs::write(root.join(".git"), format!("gitdir: {gitdir}\n")).unwrap()
                }
                None => std::fs::create_dir(root.join(".git")).unwrap(),
            }
            let note = TwoNames::of(&root, "id").unwrap().note();
            assert_eq!(note.contains(both), !one_index, "{gitdir:?}: {note}");
            assert_eq!(
                note.contains("Memory points are filed under a name"),
                one_index,
                "{gitdir:?}: {note}"
            );
            assert_eq!(
                note.contains("`codescout index`"),
                !one_index,
                "{gitdir:?}: {note}"
            );
            assert!(note.contains("migrate-memories --in-place"), "{note}");
        }
    }

    #[test]
    fn the_note_names_the_file_the_line_and_what_stays_behind() {
        for (toml, verb) in [
            (Some("[project]\nname = \"own\"\n"), "set"),
            (None, "create"),
        ] {
            let (_dir, root) = member(toml);
            let two = TwoNames::of(&root, "id").unwrap();
            let note = two.note();
            let file = root.join(".codescout").join("project.toml");
            for part in [
                verb,
                "name = \"id\"",
                "[project]",
                &file.display().to_string(),
                "codescout migrate-memories --in-place",
                "codescout index",
                &format!("under `{}`", two.name),
                "one name does not join those",
            ] {
                assert!(note.contains(part), "{part}: {note}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn resolve_project_for_path_rejects_dotdot_escape() {
        // Regression for S3: lexical starts_with without normalization would
        // attribute `/workspace/project-a/../../etc/passwd` to `project-a`
        // because the string prefix matches. After normalization the path
        // collapses to `/etc/passwd` and no project prefix matches.
        use std::path::PathBuf;
        let workspace = PathBuf::from("/workspace");
        let projects = vec![DiscoveredProject {
            id: "project-a".into(),
            relative_root: PathBuf::from("project-a"),
            languages: vec!["rust".into()],
            manifest: Some("Cargo.toml".into()),
        }];
        let escaped = PathBuf::from("/workspace/project-a/../../etc/passwd");
        let resolved = resolve_project_for_path(&projects, &workspace, &escaped);
        assert!(
            resolved.is_none(),
            "escape path must not match any project, got {:?}",
            resolved.map(|p| &p.id)
        );

        // Sanity: a real file inside the project still resolves.
        let legit = PathBuf::from("/workspace/project-a/src/main.rs");
        assert_eq!(
            resolve_project_for_path(&projects, &workspace, &legit).map(|p| p.id.as_str()),
            Some("project-a")
        );
    }

    #[test]
    fn discover_single_project_repo() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("Cargo.toml"), "[package]\nname = \"test\"").unwrap();
        fs::create_dir_all(dir.path().join("src")).unwrap();
        fs::write(dir.path().join("src/main.rs"), "fn main() {}").unwrap();

        let projects = discover_projects(dir.path(), 3, &[]);
        assert_eq!(projects.len(), 1);
        assert_eq!(
            projects[0].id,
            dir.path().file_name().unwrap().to_str().unwrap()
        );
        assert_eq!(projects[0].relative_root, std::path::Path::new("."));
        assert_eq!(projects[0].manifest, Some("Cargo.toml".to_string()));
    }

    #[test]
    fn dominant_language_ignores_markdown_when_spending_the_file_cap() {
        // 1100 markdown files sort before the sources; they must not use up the
        // scan cap, or the manifest language loses to whatever the cap saw.
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("Cargo.toml"), "[package]\nname = \"t\"").unwrap();
        let src = dir.path().join("b_src");
        fs::create_dir_all(&src).unwrap();
        for i in 0..5 {
            fs::write(src.join(format!("m{i}.rs")), "fn main() {}").unwrap();
        }
        for i in 0..2 {
            fs::write(src.join(format!("s{i}.py")), "x = 1").unwrap();
        }
        let docs = dir.path().join("a_docs");
        fs::create_dir_all(&docs).unwrap();
        for i in 0..1100 {
            fs::write(docs.join(format!("n{i}.md")), "# n").unwrap();
        }
        assert_eq!(
            dominant_language(dir.path()).0.as_deref(),
            Some("rust"),
            "languages: {:?}",
            scan_languages_by_dominance(dir.path()).languages
        );
        // The field the activation response shows (the reported friction: "primary
        // language python for this Rust repository").
        let hints = crate::mcp_resources::project_hints::probe_project_hints(dir.path(), &[]);
        assert_eq!(hints.primary_language.as_deref(), Some("rust"));
        assert!(!hints.language_scan_partial);
    }

    /// `n` files named `a{i}.rs`, then one `z.py`, in a fresh directory.
    fn tree_of_rust_files_then_one_python_file(n: usize) -> tempfile::TempDir {
        let dir = tempdir().unwrap();
        for i in 0..n {
            fs::write(dir.path().join(format!("a{i:04}.rs")), "fn f() {}").unwrap();
        }
        fs::write(dir.path().join("z.py"), "x = 1").unwrap();
        dir
    }

    #[test]
    fn a_scan_cut_by_the_file_cap_says_so_in_the_project_hints() {
        // 1000 source files fill the cap; `z.py` is the entry left over, so the ranking
        // comes from a prefix of the tree.
        let dir = tree_of_rust_files_then_one_python_file(1000);
        let scan = scan_languages_by_dominance(dir.path());
        assert!(scan.truncated);
        assert_eq!(scan.languages, vec!["rust".to_string()]);
        let hints = crate::mcp_resources::project_hints::probe_project_hints(dir.path(), &[]);
        let v = serde_json::to_value(&hints).unwrap();
        assert_eq!(v["language_scan_partial"], serde_json::json!(true));
    }

    #[test]
    fn a_scan_that_reaches_every_file_before_the_cap_is_not_partial() {
        // 999 source files and `z.py` make 1000: the cap is reached by the last entry and
        // nothing is left over, so the scan is whole and the field is absent.
        let dir = tree_of_rust_files_then_one_python_file(999);
        let scan = scan_languages_by_dominance(dir.path());
        assert!(!scan.truncated);
        assert_eq!(
            scan.languages,
            vec!["rust".to_string(), "python".to_string()]
        );
        let hints = crate::mcp_resources::project_hints::probe_project_hints(dir.path(), &[]);
        let v = serde_json::to_value(&hints).unwrap();
        assert!(v.get("language_scan_partial").is_none(), "{v}");
    }

    #[test]
    fn language_scan_stops_after_the_visit_cap_on_a_tree_of_unrecognised_files() {
        // 20_001 unrecognised files sort before the one source file: the scan must
        // end at its visit cap without reaching it. Without that bound the tree
        // would be walked to the end and report rust. The scan says it was cut.
        let dir = tempdir().unwrap();
        let junk = dir.path().join("a_junk");
        fs::create_dir_all(&junk).unwrap();
        for i in 0..20_001 {
            fs::write(junk.join(format!("f{i}.dat")), "").unwrap();
        }
        let src = dir.path().join("b_src");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("m.rs"), "fn main() {}").unwrap();
        let scan = scan_languages_by_dominance(dir.path());
        assert_eq!(scan.languages, Vec::<String>::new());
        assert!(scan.truncated);
        let hints = crate::mcp_resources::project_hints::probe_project_hints(dir.path(), &[]);
        let v = serde_json::to_value(&hints).unwrap();
        assert_eq!(v["language_scan_partial"], serde_json::json!(true));
    }

    #[test]
    fn discover_multi_project_repo() {
        let dir = tempdir().unwrap();
        // Root: Kotlin
        fs::write(dir.path().join("build.gradle.kts"), "").unwrap();
        // Sub: TypeScript
        let mcp = dir.path().join("mcp-server");
        fs::create_dir_all(&mcp).unwrap();
        fs::write(mcp.join("package.json"), r#"{"scripts":{"build":"tsc"}}"#).unwrap();
        // Sub: Python
        let py = dir.path().join("python-services");
        fs::create_dir_all(&py).unwrap();
        fs::write(py.join("requirements.txt"), "flask\n").unwrap();

        let projects = discover_projects(dir.path(), 3, &[]);
        assert_eq!(projects.len(), 3);

        // Root project first
        assert_eq!(projects[0].relative_root, std::path::Path::new("."));
        assert_eq!(projects[0].manifest, Some("build.gradle.kts".to_string()));

        // Sub-projects sorted by id
        let ids: Vec<&str> = projects.iter().map(|p| p.id.as_str()).collect();
        assert!(ids.contains(&"mcp-server"));
        assert!(ids.contains(&"python-services"));
    }

    #[test]
    fn skips_node_modules_manifests() {
        let dir = tempdir().unwrap();
        // Root has a real project (non-empty scripts)
        fs::write(
            dir.path().join("package.json"),
            r#"{"scripts":{"test":"jest"}}"#,
        )
        .unwrap();
        let nm = dir.path().join("node_modules").join("dep");
        fs::create_dir_all(&nm).unwrap();
        fs::write(nm.join("package.json"), r#"{"name":"dep"}"#).unwrap();

        let projects = discover_projects(dir.path(), 3, &[]);
        assert_eq!(projects.len(), 1); // only root, not node_modules/dep
    }

    #[test]
    fn respects_exclude_list() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("build.gradle.kts"), "").unwrap();
        let tools = dir.path().join("tools");
        fs::create_dir_all(&tools).unwrap();
        fs::write(tools.join("requirements.txt"), "click\n").unwrap();

        let projects = discover_projects(dir.path(), 3, &["tools".to_string()]);
        assert_eq!(projects.len(), 1); // tools excluded
    }

    #[test]
    fn max_depth_limits_discovery() {
        let dir = tempdir().unwrap();
        // Manifest at depth 4 — should be skipped with max_depth=3
        let deep = dir
            .path()
            .join("a")
            .join("b")
            .join("c")
            .join("deep-service");
        fs::create_dir_all(&deep).unwrap();
        fs::write(deep.join("Cargo.toml"), "[package]\nname = \"deep\"").unwrap();

        let projects = discover_projects(dir.path(), 3, &[]);
        assert!(
            projects.is_empty(),
            "manifest at depth 4 should be skipped with max_depth=3"
        );

        // But discoverable with max_depth=5
        let projects = discover_projects(dir.path(), 5, &[]);
        assert_eq!(projects.len(), 1);
    }

    #[test]
    fn id_collision_is_deduplicated() {
        let dir = tempdir().unwrap();
        // Two subdirectories named "api" at different paths
        let svc_api = dir.path().join("services").join("api");
        fs::create_dir_all(&svc_api).unwrap();
        fs::write(svc_api.join("Cargo.toml"), "[package]\nname = \"svc-api\"").unwrap();

        let tools_api = dir.path().join("tools").join("api");
        fs::create_dir_all(&tools_api).unwrap();
        fs::write(
            tools_api.join("Cargo.toml"),
            "[package]\nname = \"tools-api\"",
        )
        .unwrap();

        let projects = discover_projects(dir.path(), 3, &[]);
        let ids: Vec<&str> = projects.iter().map(|p| p.id.as_str()).collect();
        // IDs must be unique — one gets the plain name, other gets path-based name
        assert_eq!(ids.len(), 2);
        assert_ne!(ids[0], ids[1], "IDs must be unique: got {:?}", ids);
    }

    /// The id of each project in a workspace directory `name` that holds a manifest in each of
    /// `dirs` (`.` is the root), as `(relative root, id)` pairs.
    fn ids_in(parent: &Path, name: &str, dirs: &[&str]) -> Vec<(String, String)> {
        let root = parent.join(name);
        fs::create_dir_all(&root).unwrap();
        for dir in dirs {
            fs::create_dir_all(root.join(dir)).unwrap();
            fs::write(root.join(dir).join("go.mod"), "module m\n").unwrap();
        }
        discover_projects(&root, 3, &[])
            .into_iter()
            .map(|p| (crate::util::fs::to_forward_slash(&p.relative_root), p.id))
            .collect()
    }

    fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
        expected
            .iter()
            .map(|(root, id)| (root.to_string(), id.to_string()))
            .collect()
    }

    /// The path of a member directly below the root is its name again, so the path alone does
    /// not tell it from a root of that name.
    #[test]
    fn a_member_named_like_the_root_directory_gets_an_id_of_its_own() {
        let dir = tempdir().unwrap();
        assert_eq!(
            ids_in(dir.path(), "shop", &[".", "api", "shop"]),
            pairs(&[(".", "shop"), ("api", "api"), ("shop", "shop-shop")])
        );
    }

    /// The root's index is stored under the directory's name even when the root has no manifest,
    /// and the id must not change on the day the root gets one.
    #[test]
    fn a_member_named_like_a_root_without_a_manifest_gets_the_same_id() {
        let dir = tempdir().unwrap();
        assert_eq!(
            ids_in(dir.path(), "shop", &["shop"]),
            pairs(&[("shop", "shop-shop")])
        );
    }

    /// The loaders give a root without a manifest the id `ROOT_PROJECT_ID`.
    #[test]
    fn a_member_directory_named_root_does_not_get_the_id_of_the_synthesized_root() {
        let dir = tempdir().unwrap();
        assert_eq!(
            ids_in(dir.path(), "shop", &["root"]),
            pairs(&[("root", "shop-root")])
        );
    }

    /// `a/b-c` and `a-b/c` have the same path once `/` is written as `-`.
    #[test]
    fn members_whose_dashed_paths_are_equal_get_different_ids() {
        let dir = tempdir().unwrap();
        let ids = ids_in(
            dir.path(),
            "shop",
            &["c", "b-c", "a/b-c", "a-b/c", "shop-a-b-c"],
        );
        let unique: std::collections::BTreeSet<_> = ids.iter().map(|(_, id)| id).collect();
        assert_eq!((ids.len(), unique.len()), (5, 5), "{ids:?}");
    }

    /// The memory of a member lies under its id in a tracked folder, so a linked worktree must
    /// give the member the id the main checkout gives it.
    #[test]
    fn a_linked_worktree_gives_a_member_the_id_of_the_main_checkout() {
        let dir = tempdir().unwrap();
        let main = dir.path().join("shop");
        let tree = dir.path().join("feature");
        let admin = main.join(".git/worktrees/feature");
        fs::create_dir_all(&admin).unwrap();
        fs::create_dir_all(&tree).unwrap();
        fs::write(tree.join(".git"), format!("gitdir: {}\n", admin.display())).unwrap();
        assert_eq!(
            ids_in(dir.path(), "feature", &[".", "shop"]),
            pairs(&[(".", "feature"), ("shop", "shop-shop")])
        );
    }

    fn declared(
        id: &str,
        root: &str,
        languages: &[&str],
    ) -> crate::config::workspace::ProjectEntry {
        crate::config::workspace::ProjectEntry {
            id: id.to_string(),
            root: root.to_string(),
            languages: languages.iter().map(|s| s.to_string()).collect(),
            depends_on: vec![],
        }
    }

    #[test]
    fn a_declared_manifestless_root_becomes_a_member() {
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("addon")).unwrap();
        fs::write(dir.path().join("addon/addon.py"), "print('x')").unwrap();

        let merged = merge_declared_projects(
            dir.path(),
            vec![],
            &[declared("thecrew", "addon", &["python"])],
            &[],
        );

        assert_eq!(merged.len(), 1, "got {merged:?}");
        assert_eq!(merged[0].id, "thecrew");
        assert_eq!(merged[0].relative_root, PathBuf::from("addon"));
        assert_eq!(merged[0].languages, vec!["python".to_string()]);
        assert_eq!(merged[0].manifest, None);
    }

    #[test]
    fn a_declared_member_without_languages_gets_them_from_its_files() {
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("addon")).unwrap();
        fs::write(dir.path().join("addon/addon.py"), "print('x')").unwrap();

        let merged = merge_declared_projects(
            dir.path(),
            vec![],
            &[declared("thecrew", "addon", &[])],
            &[],
        );

        assert_eq!(merged[0].languages, vec!["python".to_string()]);
    }

    #[test]
    fn a_discovered_project_is_never_renamed_by_a_declared_entry_for_its_root() {
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("svc")).unwrap();
        let found = vec![make_project("svc", "svc")];

        let merged = merge_declared_projects(
            dir.path(),
            found,
            &[declared("other", "svc", &["rust"])],
            &[],
        );

        let ids: Vec<&str> = merged.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, vec!["svc"]);
    }

    #[test]
    fn a_declared_root_that_cannot_be_a_member_is_skipped() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("a_file"), "x").unwrap();
        let outside = tempdir().unwrap();
        let absolute = outside.path().to_string_lossy().into_owned();

        for (label, root) in [
            ("absolute", absolute.as_str()),
            ("parent escape", "../elsewhere"),
            ("embedded parent", "a/../../elsewhere"),
            ("missing", "no-such-dir"),
            ("a file", "a_file"),
            ("empty", ""),
            ("the workspace root", "."),
        ] {
            let merged = merge_declared_projects(
                dir.path(),
                vec![],
                &[declared("x", root, &["python"])],
                &[],
            );
            assert!(
                merged.is_empty(),
                "{label} root {root:?} became a member: {merged:?}"
            );
        }
    }
    /// Run `f` and return everything it logged at WARN or above, as text. The callsite interest
    /// cache is rebuilt when a new dispatcher is registered, so a callsite another test already hit
    /// without a subscriber is still seen here. The control test below fails if that ever stops
    /// holding, so a silent capture cannot make a "no warning" assertion pass.
    fn warnings_logged_by(f: impl FnOnce()) -> String {
        use std::sync::{Arc, Mutex};

        #[derive(Clone)]
        struct SharedBuf(Arc<Mutex<Vec<u8>>>);
        impl std::io::Write for SharedBuf {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(bytes);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for SharedBuf {
            type Writer = SharedBuf;
            fn make_writer(&'a self) -> SharedBuf {
                self.clone()
            }
        }

        let buf = SharedBuf(Arc::new(Mutex::new(Vec::new())));
        let subscriber = tracing_subscriber::fmt()
            .with_writer(buf.clone())
            .with_ansi(false)
            .with_max_level(tracing::Level::WARN)
            .finish();
        tracing::subscriber::with_default(subscriber, f);
        let bytes = buf.0.lock().unwrap().clone();
        String::from_utf8(bytes).unwrap()
    }

    /// Onboarding writes every discovered project back into `workspace.toml`, the workspace root
    /// included, as `root = "."`. The walk already supplies that project, so the entry is the
    /// expected snapshot and changes nothing. It used to be logged as "not a member: its root is not a
    /// relative path below the workspace root" on every load of an onboarded project.
    #[test]
    fn a_declared_entry_for_the_discovered_workspace_root_is_not_reported_as_a_mistake() {
        let dir = tempdir().unwrap();
        let found = vec![make_project("codescout", ".")];

        let mut merged = Vec::new();
        let logged = warnings_logged_by(|| {
            merged = merge_declared_projects(
                dir.path(),
                found,
                &[declared("codescout", ".", &["rust"])],
                &[],
            );
        });

        let ids: Vec<&str> = merged.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, vec!["codescout"], "the snapshot changed the members");
        assert!(
            !logged.contains("is not a member"),
            "the root snapshot was reported as a mistake: {logged}"
        );
    }

    /// The control. Without it, "never warn about a `.` entry" passes the test above, and so does a
    /// capture that records nothing. A `.` entry for a root the walk did NOT find is still skipped and
    /// still logged: it names no member, and a user who wrote it should be told.
    #[test]
    fn a_declared_workspace_root_the_walk_did_not_find_is_still_reported() {
        let dir = tempdir().unwrap();

        let mut merged = Vec::new();
        let logged = warnings_logged_by(|| {
            merged = merge_declared_projects(
                dir.path(),
                vec![],
                &[declared("codescout", ".", &["rust"])],
                &[],
            );
        });

        assert!(merged.is_empty(), "became a member: {merged:?}");
        assert!(
            logged.contains("is not a member"),
            "an unexplained root entry was not reported (or the capture saw nothing): {logged:?}"
        );
    }
    /// The helper's edges. `""` and `"/"` must NOT count as the workspace root: the first is the
    /// "empty" skip, the second an absolute path that would name the filesystem root. A real
    /// component, even behind a `.`, is a directory below the root and goes the normal route.
    #[test]
    fn only_dot_components_name_the_workspace_root() {
        for (raw, want) in [
            (".", true),
            ("./", true),
            ("./.", true),
            (".\\", true),
            ("", false),
            ("/", false),
            ("..", false),
            ("./sub", false),
            ("sub/.", false),
            ("../x", false),
        ] {
            assert_eq!(names_the_workspace_root(raw), want, "root {raw:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_declared_root_that_is_a_link_out_of_the_workspace_is_skipped() {
        let dir = tempdir().unwrap();
        let outside = tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join("linked")).unwrap();

        let merged = merge_declared_projects(
            dir.path(),
            vec![],
            &[declared("linked", "linked", &["python"])],
            &[],
        );

        assert!(
            merged.is_empty(),
            "a link out of the workspace became a member: {merged:?}"
        );
    }

    #[test]
    fn a_declared_id_that_is_taken_or_names_a_path_is_skipped() {
        let dir = tempdir().unwrap();
        for d in ["one", "two", "three", "four"] {
            fs::create_dir_all(dir.path().join(d)).unwrap();
        }
        let found = vec![make_project("taken", "one")];

        let merged = merge_declared_projects(
            dir.path(),
            found,
            &[
                declared("taken", "two", &[]),
                declared("a/b", "three", &[]),
                declared("..", "four", &[]),
                declared("", "four", &[]),
            ],
            &[],
        );

        let ids: Vec<&str> = merged.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, vec!["taken"], "got {merged:?}");
    }

    #[test]
    fn a_root_declared_twice_is_one_member_and_the_first_id_wins() {
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("addon")).unwrap();

        let merged = merge_declared_projects(
            dir.path(),
            vec![],
            &[
                declared("first", "addon", &[]),
                declared("second", "./addon/", &[]),
            ],
            &[],
        );

        let ids: Vec<&str> = merged.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, vec!["first"]);
    }

    #[test]
    fn exclude_projects_applies_to_declared_roots_too() {
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("tests/fixtures/a")).unwrap();

        let merged = merge_declared_projects(
            dir.path(),
            vec![],
            &[declared("a", "tests/fixtures/a", &["rust"])],
            &["fixtures".to_string()],
        );

        assert!(
            merged.is_empty(),
            "an excluded root became a member: {merged:?}"
        );
    }
    #[test]
    fn a_declared_id_may_not_be_the_id_of_the_synthesized_root_project() {
        // When no manifest sits at the workspace root, the loader inserts a root project whose
        // id is `ROOT_PROJECT_ID`. A declared member with that id would make two projects
        // answer to one id.
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("addon")).unwrap();

        let merged = merge_declared_projects(
            dir.path(),
            vec![],
            &[declared(ROOT_PROJECT_ID, "addon", &[])],
            &[],
        );

        assert!(
            merged.is_empty(),
            "a member took the root project's id: {merged:?}"
        );
    }

    #[test]
    fn resolve_project_from_path_uses_longest_prefix() {
        let dir = tempdir().unwrap();
        let projects = vec![
            DiscoveredProject {
                id: ROOT_PROJECT_ID.into(),
                relative_root: ".".into(),
                languages: vec!["kotlin".into()],
                manifest: Some("build.gradle.kts".into()),
            },
            DiscoveredProject {
                id: "mcp-server".into(),
                relative_root: "mcp-server".into(),
                languages: vec!["typescript".into()],
                manifest: Some("package.json".into()),
            },
        ];

        // File inside mcp-server → resolves to mcp-server
        let result = resolve_project_for_path(
            &projects,
            dir.path(),
            &dir.path().join("mcp-server/src/index.ts"),
        );
        assert_eq!(result.unwrap().id, "mcp-server");

        // File at root → resolves to root
        let result = resolve_project_for_path(
            &projects,
            dir.path(),
            &dir.path().join("src/main/kotlin/App.kt"),
        );
        assert_eq!(result.unwrap().id, ROOT_PROJECT_ID);
    }

    // ── infer_depends_on tests ──────────────────────────────────────────────

    fn make_project(id: &str, relative_root: &str) -> DiscoveredProject {
        DiscoveredProject {
            id: id.to_string(),
            relative_root: PathBuf::from(relative_root),
            languages: vec![],
            manifest: None,
        }
    }

    /// The discriminating case `memory_dir_for_project` collapses: an id that is
    /// absent and an id that is present-but-not-root both take its `else` branch,
    /// so only `has_project` can tell them apart. A mutation flipping either arm
    /// of `has_project` must fail here.
    #[test]
    fn has_project_distinguishes_unknown_id_from_known_non_root_project() {
        let dir = tempdir().unwrap();
        let ws = Workspace::new(
            dir.path().to_path_buf(),
            vec![
                Project::new_dormant(make_project(ROOT_PROJECT_ID, ".")),
                Project::new_dormant(make_project("mcp-server", "mcp-server")),
            ],
        );

        assert!(ws.has_project(ROOT_PROJECT_ID), "root project is a project");
        assert!(
            ws.has_project("mcp-server"),
            "declared sub-project is a project"
        );
        assert!(
            !ws.has_project("mcp-serverr"),
            "a typo is NOT a project — this is the whole point"
        );
        assert!(!ws.has_project(""), "empty id is not a project");

        // The collapse being guarded against: both of these produce a
        // `projects/<id>/memories` path, and the paths are indistinguishable in
        // shape, so a caller cannot use the return value to detect the typo.
        let known = ws.memory_dir_for_project("mcp-server");
        let typo = ws.memory_dir_for_project("mcp-serverr");
        assert!(known.starts_with(dir.path().join(".codescout").join("projects")));
        assert!(typo.starts_with(dir.path().join(".codescout").join("projects")));
        assert_ne!(known, typo);

        // And the root project does NOT land under projects/ — the branch that
        // makes the `else` arm reachable for everything else.
        assert_eq!(
            ws.memory_dir_for_project(ROOT_PROJECT_ID),
            dir.path().join(".codescout").join("memories")
        );
    }
    /// A member that is its own git repository keeps its memory in its own `.codescout/`, not in
    /// the parent checkout. Its memory would otherwise be written into a repository that does not
    /// own it. A `.git` FILE counts too: a submodule or a linked worktree has one.
    #[test]
    fn a_member_with_its_own_git_repo_keeps_its_memory_in_its_own_directory() {
        let dir = tempdir().unwrap();
        let nested = dir.path().join("remote-fixes").join("addon");
        fs::create_dir_all(nested.join(".git")).unwrap();
        let plain = dir.path().join("plain");
        fs::create_dir_all(&plain).unwrap();
        let linked = dir.path().join("linked");
        fs::create_dir_all(&linked).unwrap();
        fs::write(linked.join(".git"), "gitdir: ../elsewhere\n").unwrap();
        let ws = Workspace::new(
            dir.path().to_path_buf(),
            vec![
                Project::new_dormant(make_project(ROOT_PROJECT_ID, ".")),
                Project::new_dormant(make_project("addon", "remote-fixes/addon")),
                Project::new_dormant(make_project("plain", "plain")),
                Project::new_dormant(make_project("linked", "linked")),
            ],
        );

        assert_eq!(
            ws.memory_dir_for_project("addon"),
            nested.join(".codescout").join("memories")
        );
        assert_eq!(
            ws.memory_dir_for_project("linked"),
            linked.join(".codescout").join("memories"),
            "a `.git` file marks a repository too"
        );
        assert_eq!(
            ws.memory_dir_for_project("plain"),
            dir.path()
                .join(".codescout")
                .join("projects")
                .join("plain")
                .join("memories"),
            "a member without its own repository keeps the workspace layout"
        );
        assert_eq!(
            ws.memory_dir_for_project(ROOT_PROJECT_ID),
            dir.path().join(".codescout").join("memories"),
            "the root project is unchanged even when it is a repository"
        );
    }

    /// `focused` is the reason `resolve_memory_dir` validates only the
    /// caller-supplied id. If either of these ever fails, that narrowing is
    /// wrong and the `focused` fallback needs validating too.
    #[test]
    fn focused_is_always_a_real_project_id() {
        let dir = tempdir().unwrap();
        let mut ws = Workspace::new(
            dir.path().to_path_buf(),
            vec![
                Project::new_dormant(make_project(ROOT_PROJECT_ID, ".")),
                Project::new_dormant(make_project("mcp-server", "mcp-server")),
            ],
        );

        let seeded = ws.focused.clone().expect("new() seeds focus");
        assert!(
            ws.has_project(&seeded),
            "Workspace::new must seed focus from projects, got {seeded}"
        );

        assert!(
            ws.set_focused("nope").is_err(),
            "unknown id must be refused"
        );
        assert_eq!(
            ws.focused.as_deref(),
            Some(seeded.as_str()),
            "a refused set_focused must not mutate focus"
        );

        ws.set_focused("mcp-server").unwrap();
        assert_eq!(ws.focused.as_deref(), Some("mcp-server"));
    }

    #[test]
    fn infer_depends_on_cargo_path_dep() {
        let dir = tempdir().unwrap();
        let ws = dir.path();
        let api = ws.join("api");
        let shared = ws.join("shared");
        fs::create_dir_all(&api).unwrap();
        fs::create_dir_all(&shared).unwrap();
        fs::write(
            api.join("Cargo.toml"),
            "[package]\nname = \"api\"\n\n[dependencies]\nshared = { path = \"../shared\" }\n",
        )
        .unwrap();
        let projects = vec![make_project("api", "api"), make_project("shared", "shared")];
        let deps = infer_depends_on(&api, ws, &projects);
        assert_eq!(deps, vec!["shared"]);
    }

    #[test]
    fn infer_depends_on_npm_workspace_protocol() {
        let dir = tempdir().unwrap();
        let ws = dir.path();
        let web = ws.join("web");
        let ui = ws.join("ui");
        fs::create_dir_all(&web).unwrap();
        fs::create_dir_all(&ui).unwrap();
        fs::write(
            web.join("package.json"),
            r#"{"name":"web","scripts":{"build":"tsc"},"dependencies":{"@app/ui":"workspace:../ui"}}"#,
        )
        .unwrap();
        let projects = vec![make_project("web", "web"), make_project("ui", "ui")];
        let deps = infer_depends_on(&web, ws, &projects);
        assert_eq!(deps, vec!["ui"]);
    }

    #[test]
    fn infer_depends_on_requirements_txt_editable() {
        let dir = tempdir().unwrap();
        let ws = dir.path();
        let svc = ws.join("svc");
        let lib = ws.join("lib");
        fs::create_dir_all(&svc).unwrap();
        fs::create_dir_all(&lib).unwrap();
        fs::write(svc.join("requirements.txt"), "-e ../lib\nrequests==2.31\n").unwrap();
        let projects = vec![make_project("svc", "svc"), make_project("lib", "lib")];
        let deps = infer_depends_on(&svc, ws, &projects);
        assert_eq!(deps, vec!["lib"]);
    }

    #[test]
    fn infer_depends_on_gradle_include_build() {
        let dir = tempdir().unwrap();
        let ws = dir.path();
        let app = ws.join("app");
        let core = ws.join("core");
        fs::create_dir_all(&app).unwrap();
        fs::create_dir_all(&core).unwrap();
        fs::write(
            app.join("settings.gradle.kts"),
            "includeBuild(\"../core\")\n",
        )
        .unwrap();
        let projects = vec![make_project("app", "app"), make_project("core", "core")];
        let deps = infer_depends_on(&app, ws, &projects);
        assert_eq!(deps, vec!["core"]);
    }

    #[test]
    fn infer_depends_on_no_manifests_returns_empty() {
        let dir = tempdir().unwrap();
        let ws = dir.path();
        let a = ws.join("a");
        fs::create_dir_all(&a).unwrap();
        let projects = vec![make_project("a", "a"), make_project("b", "b")];
        let deps = infer_depends_on(&a, ws, &projects);
        assert!(deps.is_empty());
    }

    #[test]
    fn infer_depends_on_ignores_external_paths() {
        let dir = tempdir().unwrap();
        let ws = dir.path();
        let api = ws.join("api");
        fs::create_dir_all(&api).unwrap();
        // References a path outside the workspace
        fs::write(
            api.join("Cargo.toml"),
            "[package]\nname = \"api\"\n\n[dependencies]\nexternal = { path = \"../../outside\" }\n",
        )
        .unwrap();
        let projects = vec![make_project("api", "api")];
        let deps = infer_depends_on(&api, ws, &projects);
        assert!(deps.is_empty());
    }

    #[test]
    fn package_json_without_scripts_or_main_is_skipped() {
        let dir = tempdir().unwrap();
        let sub = dir.path().join("data");
        fs::create_dir_all(&sub).unwrap();
        // package.json with no scripts/main/module — not a real project
        fs::write(
            sub.join("package.json"),
            r#"{"name":"data","version":"1.0"}"#,
        )
        .unwrap();

        let projects = discover_projects(dir.path(), 3, &[]);
        assert!(projects.is_empty());
    }
    #[test]
    fn polyglot_root_languages_reflect_file_dominance() {
        // Regression (2026-06-03-project-languages-from-manifest-not-files): a
        // Python-dominant repo keeping a package.json for tooling was labeled
        // typescript/javascript with Python DROPPED entirely (python is not in the
        // package.json manifest langs). languages must reflect the actual file mix.
        let dir = tempdir().unwrap();
        fs::write(
            dir.path().join("package.json"),
            r#"{"name":"poly","scripts":{"build":"tsc"}}"#,
        )
        .unwrap();
        fs::create_dir_all(dir.path().join("src")).unwrap();
        for n in 0..4 {
            fs::write(
                dir.path().join(format!("src/mod{n}.py")),
                "def f():\n    pass\n",
            )
            .unwrap();
        }
        fs::write(dir.path().join("src/util.ts"), "export const x = 1;\n").unwrap();

        let projects = discover_projects(dir.path(), 3, &[]);
        assert_eq!(
            projects.len(),
            1,
            "expected single root project: {:?}",
            projects
        );
        // Manifest detection unchanged — package.json is the only manifest present.
        assert_eq!(projects[0].manifest, Some("package.json".to_string()));
        let langs = &projects[0].languages;
        // Pre-fix: ["typescript","javascript"] — python dropped. Post-fix: python
        // leads (4 .py vs 1 .ts), with manifest langs unioned as fallback.
        assert_eq!(
            langs.first().map(String::as_str),
            Some("python"),
            "python should lead: {:?}",
            langs
        );
        assert!(
            langs.iter().any(|l| l == "python"),
            "python must be present (was dropped pre-fix): {:?}",
            langs
        );
        assert!(
            langs.iter().any(|l| l == "typescript"),
            "manifest lang retained as fallback: {:?}",
            langs
        );
        assert_eq!(dominant_language(dir.path()).0.as_deref(), Some("python"));
    }
}
/// A discovered sub-project's sibling manifests are repository content: any of them can be a link
/// to a FIFO or a device. Each `deps_from_*` reader is driven with one in place of its file.
/// docs/issues/2026-10-20-reads-of-repository-files-that-remain-unbounded-after-the-config-loader-fix.md
#[cfg(all(test, unix))]
mod bounded_manifest_tests {
    use super::*;
    use crate::util::fs::special_file_fixtures::{make_fifo, within_deadline};

    type Reader = fn(&Path) -> Vec<String>;

    /// (file name, reader, a body that names `../foo`).
    const READERS: &[(&str, Reader, &str)] = &[
        (
            "Cargo.toml",
            deps_from_cargo,
            "[dependencies]\nfoo = { path = \"../foo\" }\n",
        ),
        (
            "package.json",
            deps_from_npm,
            "{\"dependencies\":{\"foo\":\"file:../foo\"}}",
        ),
        (
            "pyproject.toml",
            deps_from_pyproject,
            "[tool.poetry.dependencies]\nfoo = { path = \"../foo\" }\n",
        ),
        ("requirements.txt", deps_from_requirements, "-e ../foo\n"),
        (
            "settings.gradle.kts",
            deps_from_gradle,
            "includeBuild(\"../foo\")\n",
        ),
        (
            "settings.gradle",
            deps_from_gradle,
            "includeBuild('../foo')\n",
        ),
    ];

    fn foo() -> Vec<String> {
        vec!["../foo".to_string()]
    }

    fn read_in_time(what: &str, reader: Reader, root: &Path) -> Vec<String> {
        let root = root.to_path_buf();
        within_deadline(what, move || reader(&root))
    }

    /// A FIFO, and a link to one, in place of the manifest held the onboarding. It is skipped.
    #[test]
    fn a_fifo_or_a_link_to_one_in_place_of_a_manifest_is_skipped_and_never_a_hang() {
        for (name, reader, _) in READERS {
            for linked in [false, true] {
                let dir = tempfile::tempdir().unwrap();
                let file = dir.path().join(name);
                if linked {
                    let fifo = dir.path().join("elsewhere-pipe");
                    make_fifo(&fifo);
                    std::os::unix::fs::symlink(&fifo, &file).unwrap();
                } else {
                    make_fifo(&file);
                }
                let got = read_in_time(&format!("{name} a FIFO"), *reader, dir.path());
                assert!(got.is_empty(), "{name} linked={linked}: {got:?}");
            }
        }
    }

    /// Control: regular files, and links to them, are read as before.
    #[test]
    fn a_regular_manifest_and_a_link_to_one_are_still_read() {
        for (name, reader, body) in READERS {
            let dir = tempfile::tempdir().unwrap();
            std::fs::write(dir.path().join(name), body).unwrap();
            assert_eq!(reader(dir.path()), foo(), "{name}");

            let linked = tempfile::tempdir().unwrap();
            let real = linked.path().join("real-manifest");
            std::fs::write(&real, body).unwrap();
            std::os::unix::fs::symlink(&real, linked.path().join(name)).unwrap();
            assert_eq!(reader(linked.path()), foo(), "{name} linked");
        }
    }

    /// Exactly at the limit is read; one byte over is skipped. The padding is whitespace, so the
    /// plain read would parse the over-limit file and find `../foo`.
    #[test]
    fn a_manifest_at_the_limit_is_read_and_one_byte_over_is_skipped() {
        let limit = crate::util::fs::MAX_CONFIG_FILE_BYTES as usize;
        for (name, reader, body) in READERS {
            let dir = tempfile::tempdir().unwrap();
            let file = dir.path().join(name);
            let mut padded = (*body).to_string();
            padded.push_str(&" ".repeat(limit - padded.len()));
            std::fs::write(&file, &padded).unwrap();
            assert_eq!(reader(dir.path()), foo(), "{name} at the limit");
            padded.push(' ');
            std::fs::write(&file, &padded).unwrap();
            assert!(reader(dir.path()).is_empty(), "{name} over the limit");
        }
    }

    /// Missing and invalid UTF-8 give nothing, as a failed read always did.
    #[test]
    fn missing_and_invalid_manifests_give_nothing() {
        for (name, reader, _) in READERS {
            let dir = tempfile::tempdir().unwrap();
            assert!(reader(dir.path()).is_empty(), "{name} missing");
            std::fs::write(dir.path().join(name), [0xff, 0xfe]).unwrap();
            assert!(reader(dir.path()).is_empty(), "{name} invalid");
        }
    }

    /// The Gradle fall-through is unchanged: an unusable `settings.gradle.kts` still leaves
    /// `settings.gradle` to be tried, and two unusable ones leave nothing.
    #[test]
    fn an_unusable_kts_settings_file_still_falls_through_to_settings_gradle() {
        let dir = tempfile::tempdir().unwrap();
        make_fifo(&dir.path().join("settings.gradle.kts"));
        std::fs::write(
            dir.path().join("settings.gradle"),
            "includeBuild('../foo')\n",
        )
        .unwrap();
        assert_eq!(
            read_in_time("kts FIFO, groovy regular", deps_from_gradle, dir.path()),
            foo()
        );

        let both = tempfile::tempdir().unwrap();
        make_fifo(&both.path().join("settings.gradle.kts"));
        make_fifo(&both.path().join("settings.gradle"));
        assert!(read_in_time("both FIFOs", deps_from_gradle, both.path()).is_empty());
    }
}

#[cfg(test)]
mod member_lookup_tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    /// The member list of the server: the whole walk and the declared entries.
    fn listed(
        root: &Path,
        depth: usize,
        exclude: &[String],
        declared: &[crate::config::workspace::ProjectEntry],
    ) -> Vec<DiscoveredProject> {
        let walked = discover_projects(root, depth, exclude);
        merge_declared_projects(root, walked, declared, exclude)
    }

    /// The first project of `list` whose directory is `member`.
    fn at(list: &[DiscoveredProject], root: &Path, member: &Path) -> Option<(String, PathBuf)> {
        list.iter()
            .find(|p| fs::canonicalize(root.join(&p.relative_root)).unwrap() == member)
            .map(|p| (p.id.clone(), p.relative_root.clone()))
    }

    /// Workspaces made from few names that collide in every way an id can: a repeated name, a name
    /// that is another member's path or full path, a number at the end, the name of the workspace
    /// and `root`. Every directory of each must get the answer of the whole walk.
    // mutation: answer from the first read, or make `can_take_an_id_of` always `false`.
    #[test]
    fn a_member_lookup_answers_as_the_whole_walk_does() {
        const NAMES: [&str; 9] = [
            "a", "b", "a-b", "b-a", "ws-a", "ws-a-b", "a-2", "ws", "root",
        ];
        const MANIFESTS: [(&str, &str); 4] = [
            ("Cargo.toml", ""),
            ("go.mod", ""),
            ("package.json", r#"{"main":"x.js"}"#),
            ("package.json", "{}"),
        ];
        // A fixed sequence (an LCG), so a failure repeats.
        let mut state = 7u64;
        let mut pick = move |n: usize| {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 33) as usize % n
        };
        let (mut walked, mut renamed, mut declared_members, mut others) = (0, 0, 0, 0);
        for round in 0..60 {
            let host = tempdir().unwrap();
            let root = fs::canonicalize(host.path()).unwrap().join("ws");
            fs::create_dir(&root).unwrap();
            if pick(2) == 0 {
                fs::write(root.join("go.mod"), "").unwrap();
            }
            if pick(3) == 0 {
                fs::create_dir(root.join(".git")).unwrap();
                fs::write(root.join(".gitignore"), "/a/b\nb-a/\n").unwrap();
            }
            let mut dirs = std::collections::BTreeSet::new();
            for _ in 0..12 {
                let mut dir = PathBuf::new();
                for _ in 0..1 + pick(4) {
                    dir.push(NAMES[pick(NAMES.len())]);
                    dirs.insert(dir.clone());
                }
                fs::create_dir_all(root.join(&dir)).unwrap();
                if pick(4) > 0 {
                    let (name, text) = MANIFESTS[pick(MANIFESTS.len())];
                    fs::write(root.join(&dir).join(name), text).unwrap();
                }
            }
            let dirs: Vec<PathBuf> = dirs.into_iter().collect();
            let declared: Vec<_> = (0..pick(6))
                .map(|_| crate::config::workspace::ProjectEntry {
                    id: NAMES[pick(NAMES.len())].to_string(),
                    root: crate::util::fs::to_forward_slash(&dirs[pick(dirs.len())]),
                    languages: vec![],
                    depends_on: vec![],
                })
                .collect();
            let exclude: Vec<String> = (0..pick(2)).map(|_| NAMES[pick(4)].to_string()).collect();
            let depth = pick(5);
            let list = listed(&root, depth, &exclude, &declared);
            for dir in &dirs {
                let member = root.join(dir);
                let expected = at(&list, &root, &member);
                assert_eq!(
                    member_at(&root, &member, depth, &exclude, &declared),
                    expected,
                    "round {round}, {dir:?} of {dirs:?}, depth {depth}, exclude {exclude:?}, \
                     declared {declared:?}"
                );
                let on_walk = list
                    .iter()
                    .any(|p| p.relative_root == *dir && p.manifest.is_some());
                match expected {
                    Some((id, _)) if on_walk && !dir.ends_with(&id) => renamed += 1,
                    Some(_) if on_walk => walked += 1,
                    Some(_) => declared_members += 1,
                    None => others += 1,
                }
            }
        }
        // The control: the workspaces held each kind of directory many times.
        assert!(
            walked > 50 && renamed > 50 && declared_members > 20 && others > 50,
            "{walked} {renamed} {declared_members} {others}"
        );
    }

    /// The layouts the generated workspaces almost never hold: a rival on the member's own level
    /// whose name is not the member's id.
    // mutation: compare whole names in `can_take_an_id_of`; do not trim the number there; drop
    // `name.is_empty()` there; do not enter the declared roots.
    #[test]
    fn a_member_lookup_sees_a_rival_whose_name_is_not_the_id() {
        // The control: a name that only occurs in the id is no rival, so it is not entered.
        for name in ["s50", "sv", "vc", "group"] {
            let ids = ["svc".to_string(), "ws-group-svc".to_string()];
            assert!(!can_take_an_id_of(Path::new(name), &ids), "{name}");
        }
        let entry = |id: &str, root: &str| crate::config::workspace::ProjectEntry {
            id: id.into(),
            root: root.into(),
            languages: vec![],
            depends_on: vec![],
        };
        for (projects, declared, member, id) in [
            // `a/b` is `a-b`, by its path.
            (&["b", "a/b", "c/a-b"][..], vec![], "c/a-b", "c-a-b"),
            // `b/ws-x-a-2` holds the first number that `x/a` tries.
            (
                &["a", "b/x-a", "b/ws-x-a", "b/ws-x-a-2", "x/a"],
                vec![],
                "x/a",
                "ws-x-a-3",
            ),
            // `q/2` is `q-2`, and nothing of its name is left without the number.
            (&["a/2", "q/2", "x/q-2"], vec![], "x/q-2", "x-q-2"),
            // The walk finds `x/deep`, so the first entry does not take the id `svc`.
            (
                &["x/deep"],
                vec![entry("svc", "x/deep"), entry("svc", "addon")],
                "addon",
                "svc",
            ),
        ] {
            let host = tempdir().unwrap();
            let root = fs::canonicalize(host.path()).unwrap().join("ws");
            for project in projects {
                fs::create_dir_all(root.join(project)).unwrap();
                fs::write(root.join(project).join("go.mod"), "").unwrap();
            }
            let path = root.join(member);
            fs::create_dir_all(&path).unwrap();
            let expected = Some((id.to_string(), PathBuf::from(member)));
            let list = listed(&root, 2, &[], &declared);
            assert_eq!(at(&list, &root, &path), expected, "the control");
            assert_eq!(member_at(&root, &path, 2, &[], &declared), expected);
        }
    }

    /// A path id is not always made of the names in it: `\\` becomes `-`, and a name that is not
    /// UTF-8 is `unnamed` as a name and lossy text in a path.
    // mutation: compare the names as they are in `can_take_an_id_of`; reject `unnamed` there, or a
    // name that is not UTF-8.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_member_lookup_sees_a_rival_whose_name_changes_in_the_id() {
        use std::os::unix::ffi::OsStrExt;
        let not_utf8 = Path::new(std::ffi::OsStr::from_bytes(b"p/\xff"));
        let backslash = [Path::new("o/x\\y"), Path::new("p/x\\y")];
        for (projects, member, id) in [
            (&backslash[..], "q/p-x-y", "q-p-x-y"),
            (
                &[Path::new("a/unnamed"), not_utf8],
                "q/p-\u{fffd}",
                "q-p-\u{fffd}",
            ),
            (&[not_utf8], "q/unnamed", "q-unnamed"),
        ] {
            let host = tempdir().unwrap();
            let root = fs::canonicalize(host.path()).unwrap().join("ws");
            let path = root.join(member);
            for project in projects.iter().map(|p| root.join(p)).chain([path.clone()]) {
                fs::create_dir_all(&project).unwrap();
                fs::write(project.join("go.mod"), "").unwrap();
            }
            let expected = Some((id.to_string(), PathBuf::from(member)));
            assert_eq!(at(&listed(&root, 2, &[], &[]), &root, &path), expected);
            assert_eq!(member_at(&root, &path, 2, &[], &[]), expected);
        }
    }

    /// In a linked worktree the longest id starts with the name of the main checkout.
    // mutation: use `directory_name` for `checkout_name` in `member_at`.
    #[test]
    fn a_member_lookup_in_a_linked_worktree_uses_the_name_of_the_main_checkout() {
        let host = tempdir().unwrap();
        let host = fs::canonicalize(host.path()).unwrap();
        let (main, root) = (host.join("main"), host.join("feature"));
        let admin = main.join(".git/worktrees/feature");
        fs::create_dir_all(&admin).unwrap();
        for project in ["a", "b/q-a", "b/main-q-a", "q/a"] {
            fs::create_dir_all(root.join(project)).unwrap();
            fs::write(root.join(project).join("go.mod"), "").unwrap();
        }
        fs::write(root.join(".git"), format!("gitdir: {}\n", admin.display())).unwrap();

        let member = root.join("q/a");
        let expected = Some(("main-q-a-2".to_string(), PathBuf::from("q/a")));
        assert_eq!(at(&listed(&root, 2, &[], &[]), &root, &member), expected);
        assert_eq!(member_at(&root, &member, 2, &[], &[]), expected);
    }

    /// The directories a walk of `root` entered, for a rule that says which to enter.
    #[test]
    fn the_manifest_walk_enters_only_the_directories_its_rule_accepts() {
        let dir = tempdir().unwrap();
        for project in ["a", "b", "b/c"] {
            fs::create_dir_all(dir.path().join(project)).unwrap();
            fs::write(dir.path().join(project).join("go.mod"), "").unwrap();
        }
        let ids = |enters: fn(&Path) -> bool| -> Vec<String> {
            manifest_projects(dir.path(), 3, &[], enters)
                .into_iter()
                .map(|p| p.id)
                .collect()
        };
        assert_eq!(ids(|dir| dir == Path::new("a")), ["a"]);
        assert_eq!(
            ids(|_| true),
            ["a", "b"],
            "`b` covers `b/c`, in one language"
        );
    }

    /// A declared entry whose root is a link to the member: the walk does not follow the link.
    #[cfg(unix)]
    #[test]
    fn a_member_lookup_follows_a_declared_link_to_the_member() {
        let host = tempdir().unwrap();
        let root = fs::canonicalize(host.path()).unwrap();
        fs::create_dir_all(root.join("real/addon")).unwrap();
        std::os::unix::fs::symlink(root.join("real/addon"), root.join("link")).unwrap();
        let member = root.join("real/addon");
        let declared = [crate::config::workspace::ProjectEntry {
            id: "linked".into(),
            root: "link".into(),
            languages: vec![],
            depends_on: vec![],
        }];
        let found = member_at(&root, &member, 3, &[], &declared);
        assert_eq!(found, Some(("linked".into(), "link".into())));
        assert_eq!(found, at(&listed(&root, 3, &[], &declared), &root, &member));

        fs::write(member.join("go.mod"), "").unwrap();
        let found = member_at(&root, &member, 3, &[], &declared);
        assert_eq!(found, Some(("addon".into(), "real/addon".into())));
        assert_eq!(found, at(&listed(&root, 3, &[], &declared), &root, &member));
    }
}
