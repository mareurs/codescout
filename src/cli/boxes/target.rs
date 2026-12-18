//! The target branch: the branch finished work merges into. One resolver names it for the verbs
//! that read it (`box mv`, `box relayout`, `box merge-entry`, the drift guard).
//!
//! Resolution order: the override `target` in table `[branch]` of `.codescout/box/roles.toml`;
//! else the branch `refs/remotes/origin/HEAD` names (the local branch of that name when it
//! exists, else `origin/<name>`); else none. With none, the verbs that read it stay off.

use std::fmt;
use std::path::Path;

use anyhow::Result;
use serde_json::json;

use super::commit::Git;
use super::roles;
use super::{BoxArgs, Outcome};

/// Where the name of the target branch came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TargetSource {
    /// The `target` of table `[branch]` in `.codescout/box/roles.toml`.
    Override,
    /// `refs/remotes/origin/HEAD`.
    OriginHead,
}

impl fmt::Display for TargetSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            TargetSource::Override => "override",
            TargetSource::OriginHead => "origin/HEAD",
        })
    }
}

/// The branch finished work merges into, and where its name came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TargetBranch {
    /// A local branch name, or `origin/<name>` when only the remote branch exists.
    pub branch: String,
    pub source: TargetSource,
}

/// The remote the target is read from.
const REMOTE: &str = "origin";

/// The branch `refs/remotes/origin/HEAD` names, as a plain name (`dev`); `None` when the ref is
/// missing, is not a symbolic ref or points outside `refs/remotes/origin/`. The full ref is read:
/// `--short` answers `remotes/origin/dev` when a local branch `origin/dev` exists. An error is a
/// failure to start `git`.
fn origin_head_name(git: &Git) -> Result<Option<String>> {
    let out = git.run(&["symbolic-ref", "refs/remotes/origin/HEAD"], None)?;
    if !out.status.success() {
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let name = text
        .strip_prefix(&format!("refs/remotes/{REMOTE}/"))
        .map(str::to_string);
    Ok(name.filter(|n| !n.is_empty()))
}

/// The target branch of the repository at `root`; `None` when neither the override nor
/// `origin/HEAD` names one. An error is a roles file that exists and cannot be read or does not
/// parse (the answer would otherwise fall through to `origin/HEAD` as if the project had said
/// nothing), or a failure to start `git`.
pub(crate) fn resolve_target(root: &Path) -> Result<Option<TargetBranch>> {
    if let Some(branch) = roles::target_override(root)? {
        return Ok(Some(TargetBranch {
            branch,
            source: TargetSource::Override,
        }));
    }
    let git = Git::new(root);
    let Some(name) = origin_head_name(&git)? else {
        return Ok(None);
    };
    let local = git.succeeds(
        &[
            "show-ref",
            "--verify",
            "--quiet",
            &format!("refs/heads/{name}"),
        ],
        None,
    )?;
    let branch = if local {
        name
    } else {
        format!("{REMOTE}/{name}")
    };
    Ok(Some(TargetBranch {
        branch,
        source: TargetSource::OriginHead,
    }))
}

/// `Some(<the branch origin/HEAD names>)` when `t` is the override and `origin/HEAD` names another
/// branch; `None` otherwise, also when the repository has no `origin/HEAD`.
pub(crate) fn override_differs(root: &Path, t: &TargetBranch) -> Result<Option<String>> {
    if t.source != TargetSource::Override {
        return Ok(None);
    }
    let Some(name) = origin_head_name(&Git::new(root))? else {
        return Ok(None);
    };
    let same = t.branch == name || t.branch == format!("{REMOTE}/{name}");
    Ok((!same).then_some(name))
}

/// How the target reads in a line: `dev (origin/HEAD)`, `main (override)` or, when the override
/// is not the branch `origin/HEAD` names, `main (override; origin/HEAD is dev)`.
fn describe(root: &Path, t: &TargetBranch) -> String {
    match override_differs(root, t) {
        Ok(Some(head)) => format!("{} ({}; {REMOTE}/HEAD is {head})", t.branch, t.source),
        _ => format!("{} ({})", t.branch, t.source),
    }
}

/// The target as the `state:` line of the root view says it: `dev (origin/HEAD)`, or `none` when
/// nothing names one. The view says so once, so a session that sees no target knows the guard and
/// the `box mv` limit are off.
pub(super) fn state_text(root: &Path) -> String {
    match resolve_target(root) {
        Ok(Some(t)) => describe(root, &t),
        Ok(None) => "none".to_string(),
        Err(e) => format!("unknown ({e:#})"),
    }
}

/// The usage of `codescout box target`, the answer of every spelling of its help.
pub(super) const USAGE: &str = concat!(
    "codescout box target [--json]\n",
    "  The branch finished work merges into: the `target` of table `[branch]` in\n",
    "  .codescout/box/roles.toml, else the branch refs/remotes/origin/HEAD names (the local branch\n",
    "  of that name when it exists, else origin/<name>), else none.\n",
    "  --json  {\"target\": <branch or null>, \"source\": \"override\" | \"origin/HEAD\" | null}\n",
);

/// Whether the call asks for the help of `target`: `--help` the parser took, or `--help` or `-h`
/// among the words after the key.
pub(super) fn asks_for_help(args: &BoxArgs) -> bool {
    args.key.as_deref() == Some("target")
        && (args.help
            || args
                .verb
                .iter()
                .chain(args.args.iter())
                .any(|a| super::is_help_word(a)))
}

/// `codescout box target`: the target branch and where its name came from. `args` are the words
/// after the key; the only one it knows is `--json`, and any other is refused.
pub(super) fn run(root: &Path, args: &[String], json: bool) -> Result<Outcome> {
    let (rest, json) = super::read::without_json(args, json);
    if let Some(word) = rest.first() {
        return Ok(super::not_done(
            json,
            &format!("target takes no argument but --json, got {word:?}"),
        ));
    }
    let target = match resolve_target(root) {
        Ok(target) => target,
        Err(e) => {
            return Ok(super::not_done(
                json,
                &format!("the target is unknown: {e:#}"),
            ))
        }
    };
    let stdout = match (&target, json) {
        (Some(t), true) => format!(
            "{}\n",
            json!({"target": t.branch, "source": t.source.to_string()})
        ),
        (None, true) => format!("{}\n", json!({"target": null, "source": null})),
        (Some(t), false) => format!("target: {}\n", describe(root, t)),
        (None, false) => format!(
            "target: none (no override in {}, no {REMOTE}/HEAD)\n",
            roles::ROLES_FILE
        ),
    };
    Ok(Outcome { code: 0, stdout })
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::commit::tests::{repo_with_readme, T};
    use super::*;
    use crate::cli::boxes::{evaluate, BoxArgs};

    /// A repository on `main` with a bare `origin` that holds the branch `dev`, whose `HEAD`
    /// names `dev`; `local_dev` makes the local branch `dev` too, `roles` writes the roles file.
    pub(in crate::cli::boxes) struct Fixture {
        pub(in crate::cli::boxes) t: T,
        _origin: tempfile::TempDir,
    }

    pub(in crate::cli::boxes) fn fixture(
        origin_head: bool,
        local_dev: bool,
        roles: Option<&str>,
    ) -> Fixture {
        let t = repo_with_readme("---\ntitle: L\n---\n");
        let origin = tempfile::tempdir().unwrap();
        let bare = origin.path().to_str().unwrap().to_string();
        // No push: this module never pushes (`nothing_in_this_module_pushes` scans for the word).
        t.g(&["clone", "--bare", "-q", ".", &bare]);
        t.g(&["-C", &bare, "branch", "dev", "main"]);
        t.g(&["remote", "add", "origin", &bare]);
        t.g(&["fetch", "-q", "origin"]);
        // A fetch of a recent git makes `origin/HEAD` itself (`remote.origin.followRemoteHEAD`).
        if origin_head {
            t.g(&["remote", "set-head", "origin", "dev"]);
        } else {
            t.g(&["remote", "set-head", "origin", "-d"]);
        }
        if local_dev {
            t.g(&["branch", "dev"]);
        }
        if let Some(roles) = roles {
            t.write(".codescout/box/roles.toml", roles);
        }
        Fixture { t, _origin: origin }
    }

    fn the_verb(f: &Fixture, json: bool) -> crate::cli::boxes::Outcome {
        let args = BoxArgs {
            key: Some("target".into()),
            verb: None,
            args: Vec::new(),
            project: Some(f.t.repo.path().to_path_buf()),
            json,
            help: false,
            root_form: false,
        };
        evaluate(
            &args,
            f.t.repo.path(),
            chrono::NaiveDate::from_ymd_opt(2026, 12, 18).unwrap(),
            Err("no binary in a unit test"),
        )
    }

    // mutation: `resolve_target` reads `origin/HEAD` before the override.
    #[test]
    fn the_override_wins_over_origin_head() {
        let f = fixture(true, true, Some("[branch]\ntarget = \"main\"\n"));
        let t = resolve_target(f.t.repo.path()).unwrap().unwrap();
        assert_eq!(t.branch, "main");
        assert_eq!(t.source, TargetSource::Override);
        assert_eq!(
            override_differs(f.t.repo.path(), &t).unwrap().as_deref(),
            Some("dev")
        );
    }

    // mutation: `resolve_target` returns the remote name even when the local branch exists.
    #[test]
    fn origin_head_names_the_local_branch() {
        let f = fixture(true, true, None);
        let t = resolve_target(f.t.repo.path()).unwrap().unwrap();
        assert_eq!(t.branch, "dev");
        assert_eq!(t.source, TargetSource::OriginHead);
        assert_eq!(override_differs(f.t.repo.path(), &t).unwrap(), None);
    }

    // mutation: `resolve_target` names the local branch without asking that it exists.
    #[test]
    fn origin_head_without_a_local_branch_names_the_remote() {
        let f = fixture(true, false, None);
        let t = resolve_target(f.t.repo.path()).unwrap().unwrap();
        assert_eq!(t.branch, "origin/dev");
        assert_eq!(t.source, TargetSource::OriginHead);
    }

    // mutation: `resolve_target` guesses `main` or `master` when nothing names the target.
    #[test]
    fn no_override_and_no_origin_head_is_none() {
        let f = fixture(false, true, None);
        assert_eq!(resolve_target(f.t.repo.path()).unwrap(), None);
    }

    // mutation: `resolve_target` strips `origin/` from the `--short` form of `origin/HEAD`, which
    // reads `remotes/origin/dev` when a local branch `origin/dev` exists.
    #[test]
    fn a_local_branch_named_origin_dev_does_not_change_what_origin_head_names() {
        let f = fixture(true, false, None);
        f.t.g(&["branch", "origin/dev"]);
        let t = resolve_target(f.t.repo.path()).unwrap().unwrap();
        assert_eq!(t.branch, "origin/dev");
        assert_eq!(t.source, TargetSource::OriginHead);
        f.t.g(&["branch", "dev"]);
        let t = resolve_target(f.t.repo.path()).unwrap().unwrap();
        assert_eq!(t.branch, "dev");
    }

    // mutation: a roles file that does not parse is read as "no override", so the answer falls
    // through to `origin/HEAD` (or to "none, no override") as if the project had said nothing.
    #[test]
    fn a_roles_file_that_does_not_parse_makes_the_target_unknown_and_says_why() {
        let f = fixture(true, true, Some("[branch\ntarget = \"main\"\n"));
        let root = f.t.repo.path();
        let err = resolve_target(root).unwrap_err().to_string();
        assert!(
            err.contains(".codescout/box/roles.toml does not parse"),
            "{err}"
        );
        let state = state_text(root);
        assert!(
            state.starts_with("unknown (.codescout/box/roles.toml does not parse"),
            "{state}"
        );
        for json in [false, true] {
            let out = the_verb(&f, json);
            assert_eq!(out.code, 2, "{out:?}");
            assert!(out.stdout.contains("the target is unknown"), "{out:?}");
            assert!(out.stdout.contains(".codescout/box/roles.toml"), "{out:?}");
            assert!(!out.stdout.contains("none"), "{out:?}");
        }
        // Without an origin/HEAD the answer is the same, not "none".
        let bare = fixture(false, true, Some("[branch\n"));
        assert!(resolve_target(bare.t.repo.path()).is_err());
    }

    // mutation: `is_uninitialized_box_read` does not exempt `target`, so `box target --json` is
    // refused with "no boxes in this repository" in a repository that has none.
    #[test]
    fn target_json_is_not_refused_in_a_repository_with_no_boxes() {
        let dir = tempfile::tempdir().unwrap();
        let call = |key: &str| BoxArgs {
            key: Some(key.into()),
            verb: None,
            args: Vec::new(),
            project: None,
            json: true,
            help: false,
            root_form: false,
        };
        assert!(!crate::cli::boxes::is_uninitialized_box_read(
            &call("target"),
            dir.path()
        ));
        // The same call under a key that reads boxes is refused: the exemption is for `target` only.
        assert!(crate::cli::boxes::is_uninitialized_box_read(
            &call("changes"),
            dir.path()
        ));
    }

    // mutation: an override that equals the branch `origin/HEAD` names is reported as differing.
    #[test]
    fn an_override_that_matches_origin_head_does_not_differ() {
        let f = fixture(true, true, Some("[branch]\ntarget = \"dev\"\n"));
        let t = resolve_target(f.t.repo.path()).unwrap().unwrap();
        assert_eq!(t.source, TargetSource::Override);
        assert_eq!(override_differs(f.t.repo.path(), &t).unwrap(), None);
    }

    // mutation: the verb prints the source before the branch, or leaves the keys out of order.
    #[test]
    fn box_target_json_names_branch_and_source() {
        let f = fixture(true, true, None);
        let out = the_verb(&f, true);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout,
            "{\"target\":\"dev\",\"source\":\"origin/HEAD\"}\n"
        );
        let none = fixture(false, true, None);
        assert_eq!(
            the_verb(&none, true).stdout,
            "{\"target\":null,\"source\":null}\n"
        );
    }

    // mutation: the text answer drops the source, or says nothing of why there is no target.
    #[test]
    fn box_target_text_names_the_source_or_why_there_is_none() {
        let f = fixture(true, true, None);
        assert_eq!(the_verb(&f, false).stdout, "target: dev (origin/HEAD)\n");
        let none = fixture(false, true, None);
        assert_eq!(
            the_verb(&none, false).stdout,
            "target: none (no override in .codescout/box/roles.toml, no origin/HEAD)\n"
        );
        let differs = fixture(true, true, Some("[branch]\ntarget = \"main\"\n"));
        assert_eq!(
            the_verb(&differs, false).stdout,
            "target: main (override; origin/HEAD is dev)\n"
        );
    }

    // mutation: a request for the help of `target` runs the verb, or the usage is not the one help prints.
    #[test]
    fn box_target_help_is_its_usage() {
        let f = fixture(true, true, None);
        let args = BoxArgs {
            key: Some("target".into()),
            verb: None,
            args: Vec::new(),
            project: Some(f.t.repo.path().to_path_buf()),
            json: false,
            help: true,
            root_form: false,
        };
        let out = evaluate(
            &args,
            f.t.repo.path(),
            chrono::NaiveDate::from_ymd_opt(2026, 12, 18).unwrap(),
            Err("no binary in a unit test"),
        );
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.contains(USAGE), "{}", out.stdout);
    }
}
