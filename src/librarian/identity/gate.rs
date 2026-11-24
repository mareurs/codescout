//! The key-space uniqueness gate, pure.
//!
//! [`check_tree`] turns the git-root-relative `.md` paths of one tree and a [`KeySpace`]
//! into a [`GateReport`]: which paths are outside the key space, and what is wrong with the
//! keys of the rest. It reads nothing; the caller lists the files (a commit hook lists
//! `HEAD`'s tree and the staged index) and loads the key-space file from the same tree.
//!
//! A path outside the key space has no key and takes no part in uniqueness. Only the paths
//! inside are indexed, with empty text: the gate asks about keys, not about tokens.
//!
//! [`GateReport::new_since`] compares two reports so a hook can refuse only the problems a
//! commit introduces: a collision between two files that were already colliding at `HEAD`
//! is not new.

use std::collections::{BTreeSet, HashMap, HashSet};

use super::index::{DocInput, IndexProblem, KeyIndex};
use super::key::{components, folder_of, is_folder_index, Key, KeyError};
use super::key_space::{KeySpace, KEY_SPACE_FILE_REL};
use super::repo_name::RepoName;

/// What [`check_tree`] found in one tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GateReport {
    /// How many distinct paths are inside the key space.
    pub in_space: usize,
    /// The paths outside the key space, sorted. They have no key.
    pub outside: Vec<String>,
    /// What is wrong with the keys inside: invalid keys by path, then collisions by key, then
    /// partial folder exclusions by folder.
    pub problems: Vec<GateProblem>,
}

/// One thing wrong with the document keys of a tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GateProblem {
    /// A path inside the key space that gives no valid key.
    InvalidKey(KeyError),
    /// Two or more paths inside the key space with one key; `rel_paths` lists them all, sorted.
    DuplicateKey { key: Key, rel_paths: Vec<String> },
    /// A folder index (`readme.md`) is outside the key space while a file it would own is
    /// inside it: a file at any depth under the folder, or, for the repo root, a file beside
    /// the index. `folder` is the folder, relative to the git root and normalised (`""` is the
    /// git root). Those files would silently fall to the next index up, so the gate asks for
    /// the whole folder instead.
    PartialFolderExclusion { folder: String },
}

impl GateProblem {
    /// The path an invalid key was reported for, as the error carries it.
    fn invalid_path(&self) -> Option<&str> {
        match self {
            GateProblem::InvalidKey(e) => Some(match e {
                KeyError::NotMarkdown(p) => p,
                KeyError::NonCanonical { rel_path, .. } | KeyError::HexShaped { rel_path, .. } => {
                    rel_path
                }
            }),
            GateProblem::DuplicateKey { .. } | GateProblem::PartialFolderExclusion { .. } => None,
        }
    }

    /// For an invalid key, the name it is counted under in [`GateReport::new_since`]: the last
    /// component of the offending path, normalised as `key::components` reads a path. A folder
    /// index (`readme.md`) is counted under its folder's name instead, because that name is its key.
    fn invalid_file_name(&self) -> Option<String> {
        let path = self.invalid_path()?;
        let mut parts = components(path);
        let last = parts.pop()?;
        if is_folder_index(path) {
            if let Some(folder) = parts.pop() {
                return Some(folder);
            }
        }
        Some(last)
    }

    /// One line that names what is wrong and how to fix it.
    pub fn render(&self) -> String {
        match self {
            GateProblem::InvalidKey(e) => e.to_string(),
            GateProblem::DuplicateKey { key, rel_paths } => format!(
                "the key {key} is held by {} documents ({}); rename all but one, or exclude a \
                 subtree in {KEY_SPACE_FILE_REL}",
                rel_paths.len(),
                rel_paths.join(", ")
            ),
            GateProblem::PartialFolderExclusion { folder } => {
                let place = if folder.is_empty() {
                    "the repo root".to_string()
                } else {
                    format!("the folder {folder:?}")
                };
                format!(
                    "the readme.md of {place} is outside the key space while files under that folder \
                     are inside it; exclude the whole folder in {KEY_SPACE_FILE_REL}, or none of it"
                )
            }
        }
    }
}

impl From<IndexProblem> for GateProblem {
    fn from(p: IndexProblem) -> GateProblem {
        match p {
            IndexProblem::InvalidKey(e) => GateProblem::InvalidKey(e),
            IndexProblem::DuplicateKey { key, rel_paths } => {
                GateProblem::DuplicateKey { key, rel_paths }
            }
        }
    }
}

impl GateReport {
    /// The problems in `self` that `before` does not have. Identity is by count, so a commit
    /// that only moves a file that already has a problem introduces none.
    ///
    /// - A collision is new when its key does not collide in `before`, or when it has more
    ///   members than that collision had. Equal or fewer (a member deleted, renamed away,
    ///   swapped for another, or moved) is unchanged.
    /// - An invalid key is counted under its file name (the last path component), or under its
    ///   folder's name for a folder index. It is new only when `self` has more invalid keys with
    ///   that name than `before` has: a pure move keeps the count, a second file of that name
    ///   raises it, and a different name is a different problem. When the count grows, the
    ///   problems whose path `before` did not have are the new ones, so the refusal names the
    ///   added file and not an older one that happens to sort later.
    /// - A partial exclusion is the same problem when it is the same folder.
    pub fn new_since(&self, before: &GateReport) -> Vec<&GateProblem> {
        let mut members_before: HashMap<&Key, usize> = HashMap::new();
        let mut invalid_before: HashMap<String, usize> = HashMap::new();
        let mut invalid_paths_before: HashSet<String> = HashSet::new();
        let mut folders_before: HashSet<&str> = HashSet::new();
        for p in &before.problems {
            match p {
                GateProblem::DuplicateKey { key, rel_paths } => {
                    members_before.insert(key, rel_paths.len());
                }
                GateProblem::PartialFolderExclusion { folder } => {
                    folders_before.insert(folder);
                }
                GateProblem::InvalidKey(_) => {
                    if let Some(name) = p.invalid_file_name() {
                        *invalid_before.entry(name).or_default() += 1;
                    }
                    if let Some(path) = p.invalid_path() {
                        invalid_paths_before.insert(components(path).join("/"));
                    }
                }
            }
        }
        // How many invalid keys of each name `self` gained over `before`.
        let mut invalid_now: HashMap<String, usize> = HashMap::new();
        for p in &self.problems {
            if let Some(name) = p.invalid_file_name() {
                *invalid_now.entry(name).or_default() += 1;
            }
        }
        let mut granted: HashMap<String, usize> = HashMap::new();
        self.problems
            .iter()
            .filter(|p| match p {
                GateProblem::DuplicateKey { key, rel_paths } => members_before
                    .get(key)
                    .is_none_or(|was| rel_paths.len() > *was),
                GateProblem::PartialFolderExclusion { folder } => {
                    !folders_before.contains(folder.as_str())
                }
                GateProblem::InvalidKey(_) => match p.invalid_file_name() {
                    Some(name) => {
                        let gained = invalid_now[&name]
                            .saturating_sub(invalid_before.get(&name).copied().unwrap_or(0));
                        let path = p
                            .invalid_path()
                            .map(|p| components(p).join("/"))
                            .unwrap_or_default();
                        let given = granted.entry(name).or_default();
                        if *given < gained && !invalid_paths_before.contains(&path) {
                            *given += 1;
                            true
                        } else {
                            false
                        }
                    }
                    None => true,
                },
            })
            .collect()
    }
}

/// The folders whose folder index is outside the key space while a document the index would
/// own is inside it. Below the root that is any inside path under the folder, at any depth: a
/// document in a subfolder with no index of its own would otherwise fall to the next index up
/// the nearest-index walk. A root index owns every document in the repo, so excluding it is
/// ordinary; there only a same-directory sibling counts.
fn partial_exclusions(outside: &[&str], inside: &[&str]) -> BTreeSet<String> {
    let inside: Vec<String> = inside.iter().map(|p| components(p).join("/")).collect();
    outside
        .iter()
        .filter(|p| is_folder_index(p))
        .map(|p| folder_of(p))
        .filter(|folder| {
            if folder.is_empty() {
                inside.iter().any(|p| !p.contains('/'))
            } else {
                let under = format!("{folder}/");
                inside.iter().any(|p| p.starts_with(&under))
            }
        })
        .collect()
}

/// Check the keys of `md_files`, the git-root-relative `.md` paths of one tree.
///
/// The result does not depend on the order of `md_files`, and a path listed twice counts once.
/// "Twice" means the same string: the paths must already be normalised, because `a/x.md` and
/// `./a/x.md` are two entries that name one file and are reported as a duplicate of each other.
pub fn check_tree(this_repo: RepoName, space: &KeySpace, md_files: &[String]) -> GateReport {
    let files: BTreeSet<&str> = md_files.iter().map(String::as_str).collect();
    let (outside, inside): (Vec<&str>, Vec<&str>) =
        files.into_iter().partition(|p| space.is_outside(p));

    let index = KeyIndex::build(
        this_repo,
        inside.iter().map(|p| DocInput {
            rel_path: p.to_string(),
            text: String::new(),
        }),
    );
    let mut problems: Vec<GateProblem> = index
        .problems()
        .iter()
        .cloned()
        .map(GateProblem::from)
        .collect();

    let partial = partial_exclusions(&outside, &inside);
    problems.extend(
        partial
            .into_iter()
            .map(|folder| GateProblem::PartialFolderExclusion { folder }),
    );

    GateReport {
        in_space: inside.len(),
        outside: outside.into_iter().map(str::to_string).collect(),
        problems,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> RepoName {
        RepoName::parse("codescout").unwrap()
    }
    fn files(paths: &[&str]) -> Vec<String> {
        paths.iter().map(|p| p.to_string()).collect()
    }
    fn check(exclude: &[&str], paths: &[&str]) -> GateReport {
        let space = KeySpace::from_patterns(exclude).unwrap();
        check_tree(repo(), &space, &files(paths))
    }
    fn dup(key: &str, paths: &[&str]) -> GateProblem {
        GateProblem::DuplicateKey {
            key: Key::parse(key).unwrap(),
            rel_paths: files(paths),
        }
    }

    #[test]
    fn outside_paths_are_listed_and_take_no_part_in_uniqueness() {
        let paths = ["contrib/pi/notes.md", "docs/notes.md"];
        let r = check(&["contrib"], &paths);
        assert_eq!(r.problems, vec![]);
        assert_eq!(r.outside, files(&["contrib/pi/notes.md"]));
        assert_eq!(r.in_space, 1);
        // Control: with nothing excluded the same two files collide.
        let r = check(&[], &paths);
        assert_eq!(
            r.problems,
            vec![dup("notes", &["contrib/pi/notes.md", "docs/notes.md"])]
        );
        assert_eq!((r.in_space, r.outside.len()), (2, 0));
    }

    #[test]
    fn a_collision_inside_the_space_is_reported_with_every_path() {
        let r = check(&[], &["c/DUP.md", "a/dup.md", "docs/unique.md", "b/dup.md"]);
        assert_eq!(
            r.problems,
            vec![dup("dup", &["a/dup.md", "b/dup.md", "c/DUP.md"])]
        );
        assert_eq!(r.in_space, 4);
        // The result does not depend on the order of the input.
        let reversed = check(&[], &["b/dup.md", "docs/unique.md", "a/dup.md", "c/DUP.md"]);
        assert_eq!(reversed, r);
        // A path listed twice counts once and does not collide with itself.
        let twice = check(&[], &["a/dup.md", "a/dup.md"]);
        assert_eq!((twice.in_space, twice.problems), (1, vec![]));
    }

    #[test]
    fn a_box_readme_and_its_same_named_collection_do_not_collide() {
        let r = check(
            &[],
            &[
                "docs/boxes/bugs/readme.md",
                "docs/boxes/bugs/bugs/readme.md",
            ],
        );
        assert_eq!(r.problems, vec![]);
        assert_eq!(r.in_space, 2);
    }

    #[test]
    fn a_joined_readme_key_collision_is_a_duplicate() {
        let r = check(
            &[],
            &["docs/boxes/a-b/c/readme.md", "docs/boxes/a/b-c/readme.md"],
        );
        assert_eq!(
            r.problems,
            vec![dup(
                "a-b-c",
                &["docs/boxes/a-b/c/readme.md", "docs/boxes/a/b-c/readme.md"]
            )]
        );
    }

    #[test]
    fn a_non_canonical_name_is_reported_not_skipped() {
        let r = check(&[], &["docs/v1.2-notes.md", "docs/Ünïcode Notes.md"]);
        assert_eq!(r.in_space, 2);
        assert_eq!(r.problems.len(), 2, "{:?}", r.problems);
        let invalid: Vec<&str> = r
            .problems
            .iter()
            .map(|p| match p {
                GateProblem::InvalidKey(KeyError::NonCanonical { rel_path, .. }) => {
                    rel_path.as_str()
                }
                other => panic!("expected a NonCanonical invalid key, got {other:?}"),
            })
            .collect();
        assert_eq!(invalid, ["docs/v1.2-notes.md", "docs/Ünïcode Notes.md"]);
    }

    #[test]
    fn an_excluded_folder_index_beside_included_siblings_is_a_partial_exclusion() {
        let paths = [
            "docs/x/readme.md",
            "docs/x/a.md",
            "docs/x/b.md",
            "docs/y/readme.md",
        ];
        let r = check(&["docs/x/readme.md"], &paths);
        assert_eq!(
            r.problems,
            vec![GateProblem::PartialFolderExclusion {
                folder: "docs/x".into()
            }],
            "reported once for the folder, not once per sibling"
        );
        assert_eq!(r.outside, files(&["docs/x/readme.md"]));
        // The whole folder excluded is a clean exclusion.
        assert_eq!(check(&["docs/x"], &paths).problems, vec![]);
        // An excluded sibling with the index inside is not a partial exclusion of the index.
        assert_eq!(check(&["docs/x/a.md"], &paths).problems, vec![]);
        // The index is the only document of its folder: nothing is left behind.
        assert_eq!(check(&["docs/y/readme.md"], &paths).problems, vec![]);
        // The readme name is matched case-insensitively, and the root is a folder too.
        let r = check(&["README.md"], &["README.md", "notes.md"]);
        assert_eq!(
            r.problems,
            vec![GateProblem::PartialFolderExclusion { folder: "".into() }]
        );
    }

    #[test]
    fn an_excluded_folder_index_beside_a_deeper_included_file_is_a_partial_exclusion() {
        // `sub` has no index of its own: `a.md` would fall to `docs/readme.md` by the
        // nearest-index walk once `docs/x/readme.md` is gone.
        let paths = [
            "docs/readme.md",
            "docs/x/readme.md",
            "docs/x/sub/a.md",
            "docs/x/sub/deeper/b.md",
        ];
        let r = check(&["docs/x/readme.md"], &paths);
        assert_eq!(
            r.problems,
            vec![GateProblem::PartialFolderExclusion {
                folder: "docs/x".into()
            }],
            "one problem for the folder, not one per file"
        );
        // A folder whose name only shares a prefix with the excluded one is not under it.
        let r = check(
            &["docs/x/readme.md"],
            &["docs/x/readme.md", "docs/xylophone/a.md"],
        );
        assert_eq!(r.problems, vec![]);
    }

    #[test]
    fn a_whole_subtree_exclusion_reports_every_excluded_path() {
        let paths = [
            "docs/readme.md",
            "docs/x/readme.md",
            "docs/x/a.md",
            "docs/x/sub/b.md",
        ];
        let r = check(&["docs/x"], &paths);
        assert_eq!(r.problems, vec![]);
        assert_eq!(
            r.outside,
            vec!["docs/x/a.md", "docs/x/readme.md", "docs/x/sub/b.md"]
        );
        assert_eq!(r.in_space, 1);
    }

    #[test]
    fn two_excluded_folder_indexes_in_one_folder_are_one_partial_exclusion() {
        let paths = ["docs/x/README.md", "docs/x/readme.md", "docs/x/a.md"];
        // Both indexes and the file are excluded: clean.
        assert_eq!(check(&["docs/x"], &paths).problems, vec![]);
        // Only the two indexes are excluded: one problem for the folder, not one per index.
        let r = check(&["docs/x/README.md", "docs/x/readme.md"], &paths);
        assert_eq!(
            r.problems,
            vec![GateProblem::PartialFolderExclusion {
                folder: "docs/x".into()
            }]
        );
    }

    #[test]
    fn two_spellings_of_one_path_are_two_entries_that_collide() {
        // `check_tree` dedupes by the exact string, so a caller must normalise first.
        let r = check(&[], &["a/x.md", "./a/x.md"]);
        assert!(
            matches!(r.problems.as_slice(), [GateProblem::DuplicateKey { rel_paths, .. }] if rel_paths.len() == 2),
            "{:?}",
            r.problems
        );
    }

    #[test]
    fn an_excluded_folder_index_with_its_whole_subtree_excluded_is_clean() {
        let paths = [
            "docs/readme.md",
            "docs/x/readme.md",
            "docs/x/a.md",
            "docs/x/sub/b.md",
        ];
        assert_eq!(check(&["docs/x"], &paths).problems, vec![]);
        // Control: leaving one deeper file inside is a partial exclusion.
        let r = check(&["docs/x/readme.md", "docs/x/a.md"], &paths);
        assert_eq!(
            r.problems,
            vec![GateProblem::PartialFolderExclusion {
                folder: "docs/x".into()
            }]
        );
    }

    #[test]
    fn an_excluded_root_index_with_only_deeper_files_inside_is_not_flagged() {
        let r = check(&["README.md"], &["README.md", "docs/a.md", "docs/sub/b.md"]);
        assert_eq!(r.problems, vec![]);
        assert_eq!(r.outside, files(&["README.md"]));
    }

    #[test]
    fn new_since_ignores_a_problem_that_is_unchanged() {
        let before = check(&[], &["a/x.md", "b/x.md", "docs/y.md"]);
        // Editing one of the colliding files, or adding an unrelated one, changes no problem.
        let after = check(&[], &["a/x.md", "b/x.md", "docs/y.md", "docs/z.md"]);
        assert_eq!(before.problems.len(), 1);
        assert_eq!(after.new_since(&before), Vec::<&GateProblem>::new());
        // Control: against a clean report the same collision is new.
        let clean = check(&[], &["a/x.md", "docs/y.md"]);
        assert_eq!(
            after.new_since(&clean),
            vec![&dup("x", &["a/x.md", "b/x.md"])]
        );
    }

    #[test]
    fn new_since_compares_invalid_keys_by_file_name_and_folders_by_name() {
        let paths = ["docs/Bad Name.md", "docs/x/readme.md", "docs/x/a.md"];
        let before = check(&["docs/x/readme.md"], &paths);
        assert_eq!(before.problems.len(), 2);
        assert_eq!(before.new_since(&before), Vec::<&GateProblem>::new());
        // A second bad name and a second partial folder are new; the first two are not.
        let after = check(
            &["docs/x/readme.md", "docs/z/readme.md"],
            &[
                "docs/Bad Name.md",
                "docs/Other Bad.md",
                "docs/x/readme.md",
                "docs/x/a.md",
                "docs/z/readme.md",
                "docs/z/b.md",
            ],
        );
        let new: Vec<String> = after
            .new_since(&before)
            .iter()
            .map(|p| p.render())
            .collect();
        assert_eq!(new.len(), 2, "{new:?}");
        assert!(new.iter().any(|l| l.contains("Other Bad.md")), "{new:?}");
        assert!(new.iter().any(|l| l.contains("docs/z")), "{new:?}");
    }

    #[test]
    fn new_since_counts_a_folder_index_under_its_folder_not_under_its_file_name() {
        // A readme's key is its folder's name, so two readmes in two bad folders are two problems
        // even though both files are called `readme.md`.
        let before = check(&[], &["docs/Bad A/readme.md"]);
        assert_eq!(before.problems.len(), 1, "{:?}", before.problems);
        // Fixing one bad folder while adding another is a new problem.
        let renamed_to_another_bad = check(&[], &["docs/Bad B/readme.md"]);
        assert_eq!(
            renamed_to_another_bad.new_since(&before).len(),
            1,
            "{:?}",
            renamed_to_another_bad.problems
        );
        // A pure move of the same bad folder introduces nothing.
        let moved = check(&[], &["other/Bad A/readme.md"]);
        assert_eq!(moved.new_since(&before), Vec::<&GateProblem>::new());
    }

    #[test]
    fn new_since_names_the_added_file_not_an_older_one_that_sorts_later() {
        let before = check(&[], &["b/Bad Name.md"]);
        // `a/Bad Name.md` is the new file and sorts before the old one.
        let after = check(&[], &["a/Bad Name.md", "b/Bad Name.md"]);
        let new: Vec<String> = after
            .new_since(&before)
            .iter()
            .map(|p| p.render())
            .collect();
        assert_eq!(new.len(), 1, "{new:?}");
        assert!(
            new[0].contains("a/Bad Name.md"),
            "named the wrong file: {new:?}"
        );
    }

    #[test]
    fn new_since_reports_a_collision_that_gains_a_member() {
        let before = check(&[], &["a/x.md", "b/x.md"]);
        let after = check(&[], &["a/x.md", "b/x.md", "c/x.md"]);
        assert_eq!(
            after.new_since(&before),
            vec![&dup("x", &["a/x.md", "b/x.md", "c/x.md"])]
        );
    }
    #[test]
    fn new_since_ignores_a_collision_that_loses_a_member() {
        let before = check(&[], &["a/x.md", "b/x.md", "c/x.md"]);
        let after = check(&[], &["a/x.md", "b/x.md"]);
        assert_eq!(before.problems.len(), 1);
        assert_eq!(after.problems.len(), 1, "still a collision, only smaller");
        assert_eq!(after.new_since(&before), Vec::<&GateProblem>::new());
    }

    #[test]
    fn new_since_ignores_a_collision_that_swaps_a_member_for_another() {
        // Equal member count: a delete plus an add of the same key is unchanged (R11).
        let before = check(&[], &["a/x.md", "b/x.md"]);
        let after = check(&[], &["a/x.md", "c/x.md"]);
        assert_eq!(after.problems.len(), 1, "still a collision of two");
        assert_eq!(after.new_since(&before), Vec::<&GateProblem>::new());
    }
    #[test]
    fn a_pure_move_of_a_colliding_file_is_not_a_new_problem() {
        let before = check(&[], &["a/x.md", "b/x.md", "c/x.md"]);
        let after = check(&[], &["a/x.md", "b/x.md", "d/x.md"]);
        assert_eq!(after.problems.len(), 1);
        assert_eq!(after.new_since(&before), Vec::<&GateProblem>::new());
    }
    #[test]
    fn a_pure_move_of_an_invalid_name_file_is_not_a_new_problem() {
        let before = check(&[], &["a/Bad Name.md"]);
        let after = check(&[], &["b/Bad Name.md"]);
        assert_eq!(before.problems.len(), 1);
        assert_eq!(after.problems.len(), 1);
        assert_eq!(after.new_since(&before), Vec::<&GateProblem>::new());
    }
    #[test]
    fn a_second_file_with_an_existing_invalid_name_is_new() {
        let before = check(&[], &["a/Bad Name.md"]);
        let after = check(&[], &["a/Bad Name.md", "b/Bad Name.md"]);
        let new = after.new_since(&before);
        assert_eq!(new.len(), 1, "{new:?}");
        assert!(new[0].render().contains("b/Bad Name.md"), "{new:?}");
    }
    #[test]
    fn a_different_invalid_name_is_new() {
        let before = check(&[], &["a/Bad Name.md"]);
        let after = check(&[], &["a/Bad Name.md", "a/Other Bad.md"]);
        let new = after.new_since(&before);
        assert_eq!(new.len(), 1, "{new:?}");
        assert!(new[0].render().contains("Other Bad.md"), "{new:?}");
    }

    #[test]
    fn new_since_reports_a_staged_file_that_collides_with_an_unchanged_one() {
        let at_head = check(&[], &["docs/old.md", "a/x.md"]);
        let staged = check(&[], &["docs/old.md", "a/x.md", "b/x.md"]);
        let new = staged.new_since(&at_head);
        assert_eq!(new, vec![&dup("x", &["a/x.md", "b/x.md"])]);
        let line = new[0].render();
        assert!(
            line.contains("a/x.md") && line.contains("b/x.md"),
            "the line names both paths: {line}"
        );
        // Control: a collision between two unchanged files is not new.
        let unchanged = check(&[], &["a/x.md", "b/x.md"]);
        let staged = check(&[], &["a/x.md", "b/x.md", "docs/fresh.md"]);
        assert_eq!(staged.new_since(&unchanged), Vec::<&GateProblem>::new());
    }

    #[test]
    fn un_excluding_a_tree_in_the_key_space_file_reports_the_problems_it_creates() {
        let paths = ["contrib/x.md", "docs/x.md", "contrib/Bad Name.md"];
        let at_head = check(&["contrib"], &paths);
        assert_eq!(at_head.problems, vec![]);
        // The commit touches only the key-space file: same tree, narrower exclusion.
        let staged = check(&[], &paths);
        let new = staged.new_since(&at_head);
        assert_eq!(new.len(), 2, "{new:?}");
        assert!(new.contains(&&dup("x", &["contrib/x.md", "docs/x.md"])));
        assert!(new.iter().any(|p| matches!(p, GateProblem::InvalidKey(_))));
        // Widening the exclusion creates nothing.
        assert_eq!(at_head.new_since(&staged), Vec::<&GateProblem>::new());
    }

    #[test]
    fn an_empty_tree_is_clean() {
        let r = check_tree(repo(), &KeySpace::empty(), &[]);
        assert_eq!(
            r,
            GateReport {
                in_space: 0,
                outside: vec![],
                problems: vec![]
            }
        );
        assert_eq!(r.new_since(&r), Vec::<&GateProblem>::new());
    }

    #[test]
    fn render_is_one_line_with_the_remedy_for_each_problem() {
        let r = check(
            &["docs/x/readme.md"],
            &[
                "a/x.md",
                "b/x.md",
                "docs/Bad Name.md",
                "docs/x/readme.md",
                "docs/x/a.md",
            ],
        );
        assert_eq!(r.problems.len(), 3, "{:?}", r.problems);
        for p in &r.problems {
            let line = p.render();
            assert!(!line.contains('\n'), "{line}");
            assert!(!line.is_empty());
        }
        let lines: Vec<String> = r.problems.iter().map(GateProblem::render).collect();
        assert!(lines[0].contains("rename the file"), "{}", lines[0]);
        assert!(
            lines[1].contains("rename all but one") && lines[1].contains(KEY_SPACE_FILE_REL),
            "{}",
            lines[1]
        );
        assert!(
            lines[2].contains("docs/x") && lines[2].contains("exclude the whole folder"),
            "{}",
            lines[2]
        );
    }
}
