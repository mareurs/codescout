//! The rules of a repository's constitution: the live entries of its `constitution` box collection.
//!
//! One entry is one rule. The entry's title is the rule's title, its body is the rule text, and its
//! optional list field `paths` holds the globs that scope it. An entry whose status is `active`
//! counts; every other status (`superseded`) does not. A repository with no `constitution`
//! collection has no rules.

use std::path::Path;

use anyhow::Result;
use serde_json::Value;

use crate::librarian::lifecycle::collection::{load_collection_lenient, CollectionLoadError};
use crate::librarian::read_door;
use crate::markdown::frontmatter;

#[derive(Debug, Clone, serde::Serialize)]
pub struct MatchedRule {
    pub id: String,
    pub tracker_id: String,
    pub title: String,
    pub rule: String,
}

/// Whether `root` holds a `constitution` collection that can be read, with or without rules in it.
pub fn has_constitution(root: &Path) -> bool {
    load_collection_lenient(root, COLLECTION).is_ok()
}

/// Finds active, path-scoped constitution rules whose `paths` glob-match
/// `path`. Path-less (global) rules are never returned — they're surfaced
/// through a different channel (UserPromptSubmit), not this one.
pub fn find_matching_rules(root: &Path, path: &str) -> Result<Vec<MatchedRule>> {
    let target = Path::new(path);
    Ok(active_rules(root)?
        .into_iter()
        .filter_map(|r| {
            let patterns = r.paths?; // global rule — not this channel's concern
            let mut builder = globset::GlobSetBuilder::new();
            for p in &patterns {
                if let Ok(g) = globset::Glob::new(p) {
                    builder.add(g);
                }
            }
            let is_match = builder
                .build()
                .map(|set| set.is_match(target))
                .unwrap_or(false);
            is_match.then_some(r.rule)
        })
        .collect())
}

/// Finds active, path-less (global) constitution rules — the companion of
/// `find_matching_rules`. A rule with no `paths` field is always relevant
/// regardless of what's being touched (e.g. "never commit secrets"); it is
/// surfaced through a session-level channel (UserPromptSubmit), not a
/// tool-call-targeted one, so this function ignores `paths` entirely and
/// returns every active rule that *lacks* it.
pub fn find_global_rules(root: &Path) -> Result<Vec<MatchedRule>> {
    Ok(active_rules(root)?
        .into_iter()
        .filter(|r| r.paths.is_none())
        .map(|r| r.rule)
        .collect())
}

/// The `constitution` collection a repository's rules live in: a bare collection name.
const COLLECTION: &str = "constitution";
/// The status of a rule in force. Any other status keeps it out.
const STATUS_ACTIVE: &str = "active";
/// The list field that scopes a rule to globs. A rule without it is global.
const FIELD_PATHS: &str = "paths";

/// An active rule and its scope: `None` is a global rule, `Some` a path-scoped one.
struct ActiveRule {
    rule: MatchedRule,
    paths: Option<Vec<String>>,
}

/// The active entries of the `constitution` collection under `root`. A repository with no such
/// collection has none. An entry file that cannot be read gives no rule.
fn active_rules(root: &Path) -> Result<Vec<ActiveRule>> {
    let loaded = match load_collection_lenient(root, COLLECTION) {
        Ok(loaded) => loaded,
        Err(CollectionLoadError::NotFound(_)) => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut rules = Vec::new();
    let door = read_door::for_project(root);
    for node in &loaded.node().entries {
        if node.archived || node.meta.status != STATUS_ACTIVE {
            continue;
        }
        let Ok(text) = door.text(&root.join(&node.rel_path)) else {
            continue;
        };
        let body = frontmatter::parse(&text)
            .map(|(_, body)| body.trim().to_string())
            .unwrap_or_default();
        let paths = node
            .meta
            .fields
            .get(FIELD_PATHS)
            .and_then(Value::as_array)
            .map(|globs| {
                globs
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            });
        rules.push(ActiveRule {
            rule: MatchedRule {
                id: node.key.to_string(),
                tracker_id: loaded.address.readme_key().to_string(),
                title: node.meta.title.clone(),
                rule: body,
            },
            paths,
        });
    }
    Ok(rules)
}

#[cfg(test)]
mod tests {
    use super::*;

    const README: &str = "---\ntitle: Constitution\nlifetime: ledger\nentry_kinds: [rule]\nfields:\n  paths:\n    type: list\nstatuses: {active: open, superseded: terminal}\ninitial_status: active\n---\n";

    /// A repository root holding the `constitution` collection with these entries:
    /// `(stem, status, the extra frontmatter lines, the body)`.
    fn repo(entries: &[(&str, &str, &str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let coll = dir.path().join("docs/boxes/constitution/constitution");
        std::fs::create_dir_all(&coll).unwrap();
        std::fs::write(coll.join("readme.md"), README).unwrap();
        for (stem, status, extra, body) in entries {
            std::fs::write(
                coll.join(format!("{stem}.md")),
                format!("---\nentry_kind: rule\ntitle: Title of {stem}\nstatus: {status}\nstatus_since: 2026-11-26\ncreated: 2026-11-26\n{extra}---\n\n{body}\n"),
            )
            .unwrap();
        }
        dir
    }

    #[test]
    fn matches_path_scoped_rule_on_glob_hit() {
        let dir = repo(&[(
            "c-1",
            "active",
            "paths: ['**/solver/**']\n",
            "Never disable a constraint via weight 0.",
        )]);
        let hits = find_matching_rules(dir.path(), "src/solver/PinningEngine.kt").unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, "c-1");
        assert_eq!(hits[0].title, "Title of c-1");
        assert_eq!(hits[0].rule, "Never disable a constraint via weight 0.");
    }

    #[test]
    fn skips_non_matching_path() {
        let dir = repo(&[("c-1", "active", "paths: ['**/solver/**']\n", "R")]);
        assert!(find_matching_rules(dir.path(), "src/ui/Button.kt")
            .unwrap()
            .is_empty());
    }

    #[test]
    fn skips_global_path_less_rules() {
        let dir = repo(&[("c-1", "active", "", "R")]);
        assert!(find_matching_rules(dir.path(), "anything.txt")
            .unwrap()
            .is_empty());
    }

    #[test]
    fn matches_only_path_scoped_rule_when_the_collection_has_mixed_rules() {
        let dir = repo(&[
            ("c-1", "active", "paths: ['**/solver/**']\n", "R1"),
            ("c-2", "active", "", "R2"),
        ]);
        let hits = find_matching_rules(dir.path(), "src/solver/x.kt").unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, "c-1");
    }

    #[test]
    fn malformed_glob_in_one_rule_does_not_panic_or_match() {
        let dir = repo(&[
            ("c-1", "active", "paths: ['[invalid']\n", "R1"),
            ("c-2", "active", "paths: ['src/**/*.kt']\n", "R2"),
        ]);
        let hits = find_matching_rules(dir.path(), "src/solver/PinningEngine.kt").unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, "c-2");
    }

    #[test]
    fn skips_superseded_rules() {
        let dir = repo(&[("c-1", "superseded", "paths: ['**/solver/**']\n", "R")]);
        assert!(find_matching_rules(dir.path(), "src/solver/x.kt")
            .unwrap()
            .is_empty());
        assert!(find_global_rules(dir.path()).unwrap().is_empty());
    }

    #[test]
    fn find_global_rules_returns_only_path_less_rules() {
        let dir = repo(&[
            ("c-1", "active", "paths: ['**/solver/**']\n", "R1"),
            ("c-2", "active", "", "Never commit secrets."),
        ]);
        let hits = find_global_rules(dir.path()).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, "c-2");
        assert_eq!(hits[0].rule, "Never commit secrets.");
    }

    #[test]
    fn a_repository_without_a_constitution_collection_has_no_rules() {
        let dir = tempfile::tempdir().unwrap();
        assert!(find_matching_rules(dir.path(), "src/x.kt")
            .unwrap()
            .is_empty());
        assert!(find_global_rules(dir.path()).unwrap().is_empty());
    }
}
