//! Resolve the caller's current project from the MCP server's working
//! directory and the configured workspace roots / umbrellas.
//!
//! "Current project" = the deepest directory that:
//!   1. Is an ancestor of (or equal to) `cwd`,
//!   2. Lies under one of the workspace `roots`,
//!   3. Looks like an independent project (`.git` directory present), OR
//!      the root path itself when no `.git` ancestor is found.
//!
//! The result drives default scoping for listing tools so that, by default,
//! they only return artifacts belonging to the project the agent is working
//! in — not every doc across every repo on disk.

use std::path::{Path, PathBuf};

use crate::librarian::workspace::{Umbrella, WorkspaceConfig};
/// Worktree detection lives beside worktree enumeration in `util::path_security`
/// so the core tools reach it without depending on `librarian` — `tools::config` needs
/// the same two facts to report a worktree activation.
pub(crate) use crate::util::path_security::{is_linked_worktree, worktree_main_root};

#[derive(Debug, Clone)]
pub struct CurrentProject {
    /// Absolute path of the active project (canonicalized).
    pub abs_path: PathBuf,
    /// Nearest enclosing `.git/` ancestor; falls back to abs_path.
    pub git_root: PathBuf,
    /// Main checkout root when `git_root` is a *linked* git worktree
    /// (`git worktree add`); `None` for a plain checkout. Drives the
    /// overlay reads in `librarian::tools`.
    pub main_root: Option<PathBuf>,
    /// Umbrella name if this project is a descendant of any umbrella member.
    pub umbrella: Option<String>,
}

/// The linked git worktree `root` lies in, as `(checkout, main)`: the top folder of the worktree
/// and of its main checkout, both canonical when they exist. `None` for a main checkout, a
/// submodule, a folder outside git, or a worktree whose main checkout the `.git` pointer does not
/// name. The one worktree test, which `resolve` and the box write route both ask.
pub(crate) fn linked_checkout(root: &Path) -> Option<(PathBuf, PathBuf)> {
    let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let checkout = lookup_git_root(&root).unwrap_or(root);
    if !is_linked_worktree(&checkout) {
        return None;
    }
    let main = worktree_main_root(&checkout)?;
    let main = std::fs::canonicalize(&main).unwrap_or(main);
    Some((checkout, main))
}

pub fn resolve(active_path: &Path, ws: &WorkspaceConfig) -> Option<CurrentProject> {
    let abs_path = std::fs::canonicalize(active_path).ok()?;
    let (git_root, main_root) = match linked_checkout(&abs_path) {
        Some((checkout, main)) => (checkout, Some(main)),
        None => (
            lookup_git_root(&abs_path).unwrap_or_else(|| abs_path.clone()),
            None,
        ),
    };
    // Umbrella membership is a property of the PROJECT, not the checkout —
    // resolve it against the main root so worktree sessions keep umbrella scope.
    let umbrella = lookup_umbrella(main_root.as_deref().unwrap_or(&abs_path), ws);
    Some(CurrentProject {
        abs_path,
        git_root,
        main_root,
        umbrella,
    })
}

/// The current project for one call. An explicit `LIBRARIAN_CWD` (`env_cwd`) is taken as given.
/// The process cwd is a place the shell happens to be in, so it resolves to the repository root at
/// or above it: a call from `docs/issues` must find the same collections as one from the root.
pub fn current_project_for(
    env_cwd: Option<PathBuf>,
    process_cwd: Option<PathBuf>,
    ws: &WorkspaceConfig,
) -> Option<CurrentProject> {
    match env_cwd {
        Some(cwd) => resolve(&cwd, ws),
        None => {
            let cwd = process_cwd?;
            let start = std::fs::canonicalize(&cwd).ok()?;
            resolve(&lookup_git_root(&start).unwrap_or(start), ws)
        }
    }
}

pub fn lookup_git_root(start: &Path) -> Option<PathBuf> {
    let mut cur = start;
    loop {
        if cur.join(".git").exists() {
            return Some(cur.to_path_buf());
        }
        cur = cur.parent()?;
    }
}

pub fn lookup_umbrella(abs_path: &Path, ws: &WorkspaceConfig) -> Option<String> {
    lookup_umbrella_in(abs_path, &ws.umbrellas)
}

/// Return the name of the first umbrella in `umbrellas` whose member set
/// contains `abs_path` (by path-prefix). The slice-based twin of
/// [`lookup_umbrella`], so callers can resolve against a merged list.
pub fn lookup_umbrella_in(abs_path: &Path, umbrellas: &[Umbrella]) -> Option<String> {
    umbrellas.iter().find_map(|u| {
        u.members
            .iter()
            .any(|m| abs_path.starts_with(m))
            .then(|| u.name.clone())
    })
}

/// Resolve the umbrella for `abs_path`, preferring project-local declarations
/// over the machine-global registry. A project's own `.codescout/workspace.toml`
/// expresses the owning project's explicit, colocated intent, so it wins; the
/// global registry (`~/.config/librarian/workspace.toml`) is the fallback for
/// peer/cross-linked projects that have no single owner.
pub fn resolve_umbrella(
    abs_path: &Path,
    project_local: &[Umbrella],
    global: &[Umbrella],
) -> Option<String> {
    lookup_umbrella_in(abs_path, project_local).or_else(|| lookup_umbrella_in(abs_path, global))
}

/// The workspace a call reads umbrellas from: `global` with the umbrellas of the project's own
/// `.codescout/workspace.toml` (`project_root`) in front of the global ones. One list serves both
/// the umbrella's name ([`lookup_umbrella`]) and its members (`umbrella_of`), so a name the project
/// file alone declares has members too. `global` itself when the project declares none. The server
/// (`derive_ctx`) and the CLI (`build_tool_context_with`) both build their context from it.
pub fn workspace_with_project_umbrellas(
    project_root: &Path,
    global: &std::sync::Arc<WorkspaceConfig>,
) -> std::sync::Arc<WorkspaceConfig> {
    let mut umbrellas = load_project_umbrellas(project_root);
    if umbrellas.is_empty() {
        return std::sync::Arc::clone(global);
    }
    let mut merged = (**global).clone();
    umbrellas.extend(merged.umbrellas);
    merged.umbrellas = umbrellas;
    std::sync::Arc::new(merged)
}

/// Load project-local umbrellas from a project's own `.codescout/workspace.toml`.
/// Only the `[[umbrella]]` array is read; codescout's own sections (`[workspace]`,
/// `[[project]]`, ...) are ignored. A missing or unparseable file yields an empty
/// list, so a project without local umbrellas simply falls through to the global
/// registry.
pub fn load_project_umbrellas(project_root: &Path) -> Vec<Umbrella> {
    // A minimal view over the project's .codescout/workspace.toml: no
    // deny_unknown_fields, so codescout's own [workspace]/[[project]]/... are
    // ignored and only [[umbrella]] is extracted.
    #[derive(serde::Deserialize, Default)]
    struct ProjectUmbrellas {
        #[serde(default, rename = "umbrella")]
        umbrellas: Vec<Umbrella>,
    }
    let path = project_root.join(".codescout").join("workspace.toml");
    // Through the read door, judged against the project; a refused file reads as absent.
    crate::librarian::read_door::for_project(project_root)
        .text(&path)
        .ok()
        .and_then(|s| toml::from_str::<ProjectUmbrellas>(&s).ok())
        .map(|p| p.umbrellas)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::workspace::Umbrella;
    use tempfile::TempDir;

    #[test]
    fn resolve_from_active_path_returns_self() {
        let tmp = TempDir::new().unwrap();
        let p = tmp.path().to_path_buf();
        let ws = WorkspaceConfig::default();
        let cp = resolve(&p, &ws).unwrap();
        assert_eq!(cp.abs_path, std::fs::canonicalize(&p).unwrap());
    }

    #[test]
    fn resolve_finds_git_root_when_nested() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join(".git")).unwrap();
        let nested = tmp.path().join("a/b/c");
        std::fs::create_dir_all(&nested).unwrap();
        let cp = resolve(&nested, &WorkspaceConfig::default()).unwrap();
        assert_eq!(cp.git_root, std::fs::canonicalize(tmp.path()).unwrap());
    }

    #[test]
    fn resolve_falls_back_to_abs_path_when_no_git() {
        let tmp = TempDir::new().unwrap();
        let p = tmp.path().to_path_buf();
        let cp = resolve(&p, &WorkspaceConfig::default()).unwrap();
        assert_eq!(cp.git_root, cp.abs_path);
    }

    #[test]
    fn resolve_returns_none_for_non_existent_path() {
        let p = std::path::Path::new("/nonexistent/zzz/qqq");
        assert!(resolve(p, &WorkspaceConfig::default()).is_none());
    }

    #[test]
    fn is_linked_worktree_detects_worktree_not_submodule_or_main() {
        let tmp = TempDir::new().unwrap();
        // Linked worktree: .git is a FILE → gitdir: .../worktrees/<name>
        let wt = tmp.path().join("wt");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(
            wt.join(".git"),
            format!(
                "gitdir: {}/main/.git/worktrees/feat\n",
                tmp.path().display()
            ),
        )
        .unwrap();
        assert!(is_linked_worktree(&wt), "linked worktree detected");

        // Submodule: .git file → gitdir: .../modules/<name> (NOT a worktree)
        let sub = tmp.path().join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(
            sub.join(".git"),
            format!(
                "gitdir: {}/super/.git/modules/libfoo\n",
                tmp.path().display()
            ),
        )
        .unwrap();
        assert!(
            !is_linked_worktree(&sub),
            "submodule root is not a worktree"
        );

        // Main checkout: .git is a DIRECTORY
        let main = tmp.path().join("main");
        std::fs::create_dir_all(main.join(".git")).unwrap();
        assert!(
            !is_linked_worktree(&main),
            "main checkout is not a worktree"
        );

        // No .git at all
        let plain = tmp.path().join("plain");
        std::fs::create_dir_all(&plain).unwrap();
        assert!(!is_linked_worktree(&plain), "non-git dir is not a worktree");
    }

    /// The primitive above is handed a PLAIN path. Every real caller hands it a
    /// CANONICALIZED one — `resolve()` canonicalizes before calling, and so does
    /// `activate_project`. On Windows canonicalization yields the verbatim `\\?\C:\…`
    /// form, and a detector that quietly answers `false` for it would leave every
    /// worktree activation reporting nothing, silently, on that platform only.
    ///
    /// Added while chasing exactly that: the primitive passed under wine while four
    /// worktree-reporting tests failed, and the canonicalized form was the one
    /// difference between them.
    #[test]
    fn is_linked_worktree_survives_canonicalization() {
        let tmp = TempDir::new().unwrap();
        let wt = tmp.path().join("main/.worktrees/feat");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(
            wt.join(".git"),
            format!(
                "gitdir: {}/main/.git/worktrees/feat\n",
                tmp.path().display()
            ),
        )
        .unwrap();

        assert!(is_linked_worktree(&wt), "plain path must be detected");

        let canon = std::fs::canonicalize(&wt).unwrap();
        assert!(
            is_linked_worktree(&canon),
            "the canonicalized form is what every real caller passes: {canon:?}"
        );
        assert!(
            worktree_main_root(&canon).is_some(),
            "main-root derivation must survive canonicalization too: {canon:?}"
        );
    }

    #[test]
    fn worktree_main_root_from_gitdir_pointer() {
        let tmp = TempDir::new().unwrap();
        let wt = tmp.path().join("main/.worktrees/feat");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(
            wt.join(".git"),
            format!(
                "gitdir: {}/main/.git/worktrees/feat\n",
                tmp.path().display()
            ),
        )
        .unwrap();
        let main = worktree_main_root(&wt).unwrap();
        assert_eq!(main, tmp.path().join("main"));
    }

    #[test]
    fn worktree_main_root_returns_none_for_non_worktree() {
        let tmp = TempDir::new().unwrap();
        // Main checkout: no .git file (it's a directory) -> read_to_string fails.
        let main = tmp.path().join("main");
        std::fs::create_dir_all(main.join(".git")).unwrap();
        assert!(worktree_main_root(&main).is_none());

        // No .git at all.
        let plain = tmp.path().join("plain");
        std::fs::create_dir_all(&plain).unwrap();
        assert!(worktree_main_root(&plain).is_none());
    }

    #[test]
    fn umbrella_lookup_includes_descendants() {
        let tmp = TempDir::new().unwrap();
        let umb_root = tmp.path().to_path_buf();
        let nested = umb_root.join("sub");
        std::fs::create_dir_all(&nested).unwrap();
        let ws = WorkspaceConfig {
            roots: vec![],
            ignore: vec![],
            rules: vec![],
            umbrellas: vec![Umbrella {
                name: "team".into(),
                members: vec![std::fs::canonicalize(&umb_root).unwrap()],
            }],
        };
        let cp = resolve(&nested, &ws).unwrap();
        assert_eq!(cp.umbrella, Some("team".to_string()));
    }

    #[test]
    fn resolve_umbrella_prefers_project_local_over_global() {
        let p = Path::new("/home/x/proj");
        let local = vec![Umbrella {
            name: "local".into(),
            members: vec!["/home/x/proj".into()],
        }];
        let global = vec![Umbrella {
            name: "global".into(),
            members: vec!["/home/x".into()],
        }];
        assert_eq!(
            resolve_umbrella(p, &local, &global).as_deref(),
            Some("local"),
            "project-local umbrella must win when both match"
        );
    }

    #[test]
    fn resolve_umbrella_falls_back_to_global() {
        let p = Path::new("/home/x/proj");
        let local = vec![Umbrella {
            name: "unrelated".into(),
            members: vec!["/elsewhere".into()],
        }];
        let global = vec![Umbrella {
            name: "global".into(),
            members: vec!["/home/x".into()],
        }];
        assert_eq!(
            resolve_umbrella(p, &local, &global).as_deref(),
            Some("global"),
            "global registry is the fallback when no project-local umbrella matches"
        );
    }

    #[test]
    fn resolve_umbrella_none_when_neither_matches() {
        let p = Path::new("/home/x/proj");
        let local = vec![Umbrella {
            name: "a".into(),
            members: vec!["/no/a".into()],
        }];
        let global = vec![Umbrella {
            name: "b".into(),
            members: vec!["/no/b".into()],
        }];
        assert_eq!(resolve_umbrella(p, &local, &global), None);
    }

    #[test]
    fn load_project_umbrellas_reads_umbrella_ignoring_other_sections() {
        let tmp = TempDir::new().unwrap();
        let cs = tmp.path().join(".codescout");
        std::fs::create_dir_all(&cs).unwrap();
        // A real project workspace.toml also carries codescout's own sections;
        // the loader must read [[umbrella]] and ignore the rest (no deny_unknown).
        std::fs::write(
            cs.join("workspace.toml"),
            r#"
    [workspace]
    name = "hub"

    [[project]]
    id = "hub"
    root = "."

    [[umbrella]]
    name = "hub-and-spokes"
    members = ["/a", "/b"]
    "#,
        )
        .unwrap();
        let u = load_project_umbrellas(tmp.path());
        assert_eq!(u.len(), 1);
        assert_eq!(u[0].name, "hub-and-spokes");
        assert_eq!(u[0].members.len(), 2);
    }

    #[test]
    fn load_project_umbrellas_empty_when_file_absent() {
        let tmp = TempDir::new().unwrap();
        assert!(load_project_umbrellas(tmp.path()).is_empty());
    }

    #[test]
    fn resolve_populates_main_root_for_linked_worktree() {
        let tmp = TempDir::new().unwrap();
        let main = tmp.path().join("main");
        std::fs::create_dir_all(main.join(".git/worktrees/feat")).unwrap();
        let wt = tmp.path().join("wt");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(
            wt.join(".git"),
            format!("gitdir: {}/.git/worktrees/feat\n", main.display()),
        )
        .unwrap();
        let ws = WorkspaceConfig::default();
        let cp = resolve(&wt, &ws).unwrap();
        assert_eq!(
            cp.main_root.as_deref(),
            Some(std::fs::canonicalize(&main).unwrap().as_path())
        );
    }

    #[test]
    fn linked_checkout_agrees_with_resolve_and_the_box_route() {
        let tmp = TempDir::new().unwrap();
        let main = tmp.path().join("main");
        std::fs::create_dir_all(main.join(".git/worktrees/feat")).unwrap();
        let wt = tmp.path().join("wt");
        std::fs::create_dir_all(wt.join("sub")).unwrap();
        std::fs::write(
            wt.join(".git"),
            format!("gitdir: {}/.git/worktrees/feat\n", main.display()),
        )
        .unwrap();
        let (checkout, canon_main) = linked_checkout(&wt.join("sub")).unwrap();
        assert_eq!(checkout, std::fs::canonicalize(&wt).unwrap());
        let cp = resolve(&wt, &WorkspaceConfig::default()).unwrap();
        assert_eq!(cp.git_root, checkout);
        assert_eq!(cp.main_root.as_deref(), Some(canon_main.as_path()));
        let lw = crate::memory::intent::boxes::linked_worktree(&wt).unwrap();
        assert_eq!((lw.checkout, lw.main), (checkout, canon_main));
        // A plain repo is not a linked checkout.
        let plain = tmp.path().join("plain");
        std::fs::create_dir_all(plain.join(".git")).unwrap();
        assert!(linked_checkout(&plain).is_none());
    }

    #[test]
    fn resolve_main_root_none_for_plain_repo() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join(".git")).unwrap();
        let ws = WorkspaceConfig::default();
        let cp = resolve(tmp.path(), &ws).unwrap();
        assert!(cp.main_root.is_none());
    }

    #[test]
    fn umbrella_resolves_via_main_root_from_worktree() {
        let tmp = TempDir::new().unwrap();
        let main = tmp.path().join("main");
        std::fs::create_dir_all(main.join(".git/worktrees/feat")).unwrap();
        let wt = tmp.path().join("wt");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(
            wt.join(".git"),
            format!("gitdir: {}/.git/worktrees/feat\n", main.display()),
        )
        .unwrap();
        let canon_main = std::fs::canonicalize(&main).unwrap();
        let ws = WorkspaceConfig {
            umbrellas: vec![Umbrella {
                name: "u".into(),
                members: vec![canon_main.clone()],
            }],
            ..Default::default()
        };
        let cp = resolve(&wt, &ws).unwrap();
        assert_eq!(cp.umbrella.as_deref(), Some("u"));
    }

    // mutation: skip the walk to the git root for the process cwd; apply the walk to an explicit
    // `LIBRARIAN_CWD` too; take the nearest `.git` below the repository instead of the nearest above.
    #[test]
    fn a_process_cwd_in_a_subfolder_resolves_to_the_repository_root() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join(".git")).unwrap();
        let sub = tmp.path().join("docs/issues");
        std::fs::create_dir_all(&sub).unwrap();
        let cp = current_project_for(None, Some(sub), &WorkspaceConfig::default()).unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap();
        assert_eq!(cp.abs_path, root);
        assert_eq!(cp.git_root, root);
    }

    #[test]
    fn an_explicit_cwd_is_taken_as_given_even_in_a_subfolder() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join(".git")).unwrap();
        let sub = tmp.path().join("docs/issues");
        std::fs::create_dir_all(&sub).unwrap();
        let cp = current_project_for(
            Some(sub.clone()),
            Some(tmp.path().to_path_buf()),
            &WorkspaceConfig::default(),
        )
        .unwrap();
        assert_eq!(cp.abs_path, std::fs::canonicalize(&sub).unwrap());
    }

    #[test]
    fn a_process_cwd_outside_any_repository_stays_itself() {
        let tmp = TempDir::new().unwrap();
        let sub = tmp.path().join("a");
        std::fs::create_dir_all(&sub).unwrap();
        let cp = current_project_for(None, Some(sub.clone()), &WorkspaceConfig::default()).unwrap();
        assert_eq!(cp.abs_path, std::fs::canonicalize(&sub).unwrap());
    }
}
