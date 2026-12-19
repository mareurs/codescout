use anyhow::{Context, Result};
use globset::{Glob, GlobMatcher};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleFile {
    #[serde(default, rename = "rule")]
    pub rules: Vec<Rule>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub glob: String,
    pub kind: String,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub time_scope: Option<String>,
    /// Tags applied to every artifact matching this rule. Merged (union) with
    /// any frontmatter `tags` at index time — rule tags never overwrite, only add.
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct CompiledRule {
    pub matcher: GlobMatcher,
    pub kind: String,
    pub status: Option<String>,
    pub time_scope: Option<String>,
    pub tags: Vec<String>,
}

pub fn compile_rules(rules: &[Rule]) -> Result<Vec<CompiledRule>> {
    rules
        .iter()
        .map(|r| {
            let matcher = Glob::new(&r.glob)
                .with_context(|| format!("invalid glob: {}", r.glob))?
                .compile_matcher();
            Ok(CompiledRule {
                matcher,
                kind: r.kind.clone(),
                status: r.status.clone(),
                time_scope: r.time_scope.clone(),
                tags: r.tags.clone(),
            })
        })
        .collect()
}

pub fn load_rules(toml_str: &str) -> Result<Vec<CompiledRule>> {
    let file: RuleFile = toml::from_str(toml_str).context("parsing classification rules")?;
    compile_rules(&file.rules)
}

/// Built-in fallback rules appended after user-supplied rules.
///
/// User rules win because `classify` is first-match. These cover common
/// repo conventions that aren't worth re-declaring per workspace:
/// CHANGELOG, top-level docs, issue trackers, src-tree prompt files, and the
/// workflow directories (specs, plans, research, audits, handoffs, runbooks,
/// ADRs, roadmap, manual, trackers, boxes) — without those a fresh project's specs and
/// plans land as `kind: unknown` and `find(kind=...)` cannot see them.
/// Every entry must be commonly recognizable across the projects we expect
/// to index. Keep the list tight — broad globs cause misclassification.
pub const DEFAULT_RULES_TOML: &str = r#"
[[rule]]
glob = "**/CHANGELOG.md"
kind = "doc"

[[rule]]
glob = "**/CONTRIBUTING.md"
kind = "doc"

[[rule]]
glob = "**/docs/ARCHITECTURE.md"
kind = "doc"

[[rule]]
glob = "**/docs/QUICK-START.md"
kind = "doc"

[[rule]]
glob = "**/docs/QUICKSTART.md"
kind = "doc"

[[rule]]
glob = "**/docs/concepts/**/*.md"
kind = "doc"

[[rule]]
glob = "**/docs/configuration/**/*.md"
kind = "doc"

[[rule]]
glob = "**/docs/experimental/**/*.md"
kind = "doc"

[[rule]]
glob = "**/docs/trackers/archive/**/*.md"
kind = "tracker"
status = "archived"

[[rule]]
glob = "**/docs/issues/archive/**/*.md"
kind = "tracker"
status = "archived"

[[rule]]
glob = "**/docs/issues/**/*.md"
kind = "tracker"
status = "active"

[[rule]]
glob = "**/docs/TODO-*.md"
kind = "tracker"
status = "active"

[[rule]]
glob = "**/docs/TODO/*.md"
kind = "tracker"
status = "active"

[[rule]]
glob = "**/docs/review-*.md"
kind = "memory"
time_scope = "dated_snapshot"

[[rule]]
glob = "**/prompts/*.md"
kind = "doc"

[[rule]]
glob = "**/src/**/prompts/*.md"
kind = "doc"

[[rule]]
glob = "**/crates/**/prompts/*.md"
kind = "doc"

[[rule]]
glob = "**/docs/superpowers/specs/*.md"
kind = "spec"
status = "active"

[[rule]]
glob = "**/docs/superpowers/plans/*.md"
kind = "plan"

[[rule]]
glob = "**/docs/research/*.md"
kind = "memory"
time_scope = "dated_snapshot"

[[rule]]
glob = "**/docs/audits/*.md"
kind = "audit"

[[rule]]
glob = "**/docs/handoffs/*.md"
kind = "handoff"

[[rule]]
glob = "**/docs/runbooks/*.md"
kind = "runbook"

[[rule]]
glob = "**/ROADMAP.md"
kind = "roadmap"

[[rule]]
glob = "**/docs/manual/**/*.md"
kind = "doc"

[[rule]]
glob = "**/docs/trackers/**/*.md"
kind = "tracker"
status = "active"

[[rule]]
glob = "**/docs/boxes/**/*.md"
kind = "tracker"
status = "active"
"#;

/// Compile the built-in default rules. Errors only on programmer mistake
/// (a malformed glob in `DEFAULT_RULES_TOML`).
pub fn default_rules() -> Result<Vec<CompiledRule>> {
    load_rules(DEFAULT_RULES_TOML)
}

/// Path of the per-project classifier overrides file, relative to the
/// project directory. Projects can ship their own rules without polluting
/// the global workspace.toml. Rules from this file are layered ABOVE
/// workspace rules and defaults.
pub const PROJECT_RULES_REL: &str = ".codescout/librarian.toml";

/// Load per-project classifier rules from `<project_path>/.codescout/librarian.toml`.
///
/// Returns `Ok(vec![])` when the file is absent — per-project rules are
/// optional. Errors only on parse / glob compilation failure (so a broken
/// override surfaces loudly rather than silently falling back).
pub fn load_project_rules(project_path: &std::path::Path) -> Result<Vec<CompiledRule>> {
    let path = project_path.join(PROJECT_RULES_REL);
    if !path.exists() {
        return Ok(Vec::new());
    }
    // Through the read door, judged against the project: a rules file that is a link out of the
    // repository is refused (an error, like a parse failure: a broken override is loud).
    let s = crate::librarian::read_door::for_project(project_path)
        .text(&path)
        .map_err(crate::librarian::read_door::ReadError::into_anyhow)
        .with_context(|| format!("reading project rules at {}", path.display()))?;
    load_rules(&s)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Classification {
    pub kind: String,
    pub status: Option<String>,
    pub time_scope: Option<String>,
    pub tags: Vec<String>,
}

pub fn classify(rules: &[CompiledRule], rel_path: &str) -> Option<Classification> {
    for r in rules {
        if r.matcher.is_match(rel_path) {
            return Some(Classification {
                kind: r.kind.clone(),
                status: r.status.clone(),
                time_scope: r.time_scope.clone(),
                tags: r.tags.clone(),
            });
        }
    }
    None
}

/// Whether `rel_path` is a **record**: a file that states what was true when it was written, so a
/// rewrite of the paths it names rewrites history. A rule marks it `status = "archived"` (an archive
/// folder) or `time_scope = "dated_snapshot"` (a research report, a review, and any path a project
/// declares so in `.codescout/librarian.toml`). A path that no rule matches is not a record.
///
/// `doc(move)` lists the records among the files that cite the old path
/// (`inbound_citations_recorded`): their citations stay as they are.
pub fn is_record(rules: &[CompiledRule], rel_path: &str) -> bool {
    classify(rules, rel_path).is_some_and(|c| {
        c.status.as_deref() == Some("archived") || c.time_scope.as_deref() == Some("dated_snapshot")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> &'static str {
        r#"
[[rule]]
glob = "**/docs/superpowers/specs/*.md"
kind = "spec"
status = "active"

[[rule]]
glob = "**/docs/research/*.md"
kind = "memory"
time_scope = "dated_snapshot"

[[rule]]
glob = "**/ROADMAP.md"
kind = "roadmap"
"#
    }

    #[test]
    fn load_rules_parses_multiple() {
        let rules = load_rules(sample()).unwrap();
        assert_eq!(rules.len(), 3);
        assert_eq!(rules[0].kind, "spec");
    }

    #[test]
    fn classify_matches_spec() {
        let rules = load_rules(sample()).unwrap();
        let c = classify(&rules, "docs/superpowers/specs/foo.md").unwrap();
        assert_eq!(c.kind, "spec");
        assert_eq!(c.status.as_deref(), Some("active"));
    }
    #[test]
    fn classify_propagates_rule_tags() {
        let toml = r#"
    [[rule]]
    glob = "src/**/*.md"
    kind = "doc"
    tags = ["codescout"]
    "#;
        let rules = load_rules(toml).unwrap();
        // A src-tree template that has no `prompts/` segment — the case that
        // previously fell through to kind=unknown.
        let c = classify(
            &rules,
            "src/librarian/tools/legibility_scan/render_prompt.md",
        )
        .unwrap();
        assert_eq!(c.kind, "doc");
        assert_eq!(c.tags, vec!["codescout".to_string()]);
    }

    #[test]
    fn classify_tags_default_empty_when_rule_omits_them() {
        // Rules that don't declare `tags` yield an empty tag set, not a panic.
        let rules = load_rules(sample()).unwrap();
        let c = classify(&rules, "docs/superpowers/specs/foo.md").unwrap();
        assert!(c.tags.is_empty());
    }

    #[test]
    fn classify_matches_memory_with_time_scope() {
        let rules = load_rules(sample()).unwrap();
        let c = classify(&rules, "docs/research/2026-01-01-foo.md").unwrap();
        assert_eq!(c.kind, "memory");
        assert_eq!(c.time_scope.as_deref(), Some("dated_snapshot"));
    }

    #[test]
    fn classify_first_match_wins() {
        let toml = r#"
[[rule]]
glob = "**/docs/*.md"
kind = "doc"

[[rule]]
glob = "**/docs/superpowers/specs/*.md"
kind = "spec"
"#;
        let rules = load_rules(toml).unwrap();
        let c = classify(&rules, "docs/superpowers/specs/x.md").unwrap();
        assert_eq!(c.kind, "doc", "earlier rule must win");
    }

    /// A record is an archived file or a dated snapshot, by the first rule that matches; a live
    /// file and a path no rule matches are not records. A project rule above the defaults declares
    /// more records, whatever the file type (an audit log is no markdown).
    #[test]
    fn a_record_is_an_archived_file_or_a_dated_snapshot_by_the_first_matching_rule() {
        let mut rules = load_rules(
            r#"
[[rule]]
glob = "**/.codescout/audit/*.jsonl"
kind = "audit"
time_scope = "dated_snapshot"

[[rule]]
glob = "**/docs/issues/archive/keep-me.md"
kind = "tracker"
status = "active"
"#,
        )
        .unwrap();
        rules.extend(default_rules().unwrap());
        let record = |p: &str| is_record(&rules, p);

        assert!(record("docs/issues/archive/2026-01-01-a.md"), "archived");
        assert!(record("docs/trackers/archive/b.md"), "archived");
        assert!(record("docs/research/2026-01-01-r.md"), "dated snapshot");
        assert!(record(".codescout/audit/2026-12.jsonl"), "a project rule");
        assert!(!record("docs/issues/2026-01-01-live.md"), "live");
        assert!(!record("src/thing.rs"), "no rule matches");
        assert!(
            !record("docs/issues/archive/keep-me.md"),
            "the first matching rule wins: a project rule can make an archived file live"
        );
    }

    #[test]
    fn classify_returns_none_for_unknown() {
        let rules = load_rules(sample()).unwrap();
        assert!(classify(&rules, "random/path.md").is_none());
    }

    #[test]
    fn load_rules_rejects_bad_glob() {
        let toml = "[[rule]]\nglob = \"[\"\nkind = \"spec\"\n";
        assert!(load_rules(toml).is_err());
    }

    #[test]
    fn default_rules_compile() {
        let rules = default_rules().expect("DEFAULT_RULES_TOML must compile");
        assert!(!rules.is_empty());
    }

    #[test]
    fn default_rules_classify_changelog() {
        let rules = default_rules().unwrap();
        let c = classify(&rules, "CHANGELOG.md").unwrap();
        assert_eq!(c.kind, "doc");
    }

    #[test]
    fn default_rules_classify_issues_dir() {
        let rules = default_rules().unwrap();
        let c = classify(&rules, "code-explorer/docs/issues/foo.md").unwrap();
        assert_eq!(c.kind, "tracker");
        assert_eq!(c.status.as_deref(), Some("active"));
    }

    #[test]
    fn default_rules_classify_todo_files() {
        let rules = default_rules().unwrap();
        let c = classify(&rules, "code-explorer/docs/TODO-tool-misbehaviors.md").unwrap();
        assert_eq!(c.kind, "tracker");
    }

    #[test]
    fn default_rules_classify_review_dated() {
        let rules = default_rules().unwrap();
        let c = classify(&rules, "code-explorer/docs/review-2026-03-05.md").unwrap();
        assert_eq!(c.kind, "memory");
        assert_eq!(c.time_scope.as_deref(), Some("dated_snapshot"));
    }

    #[test]
    fn default_rules_classify_src_prompts() {
        let rules = default_rules().unwrap();
        let c = classify(&rules, "code-explorer/src/prompts/server_instructions.md").unwrap();
        assert_eq!(c.kind, "doc");
    }

    #[test]
    fn default_rules_classify_the_workflow_directories() {
        // (path, kind, status, time_scope)
        let table: &[(&str, &str, Option<&str>, Option<&str>)] = &[
            ("docs/superpowers/specs/a.md", "spec", Some("active"), None),
            ("docs/superpowers/plans/b.md", "plan", None, None),
            (
                "docs/research/2026-01-01-c.md",
                "memory",
                None,
                Some("dated_snapshot"),
            ),
            ("docs/audits/d.md", "audit", None, None),
            ("docs/handoffs/e.md", "handoff", None, None),
            ("docs/runbooks/f.md", "runbook", None, None),
            ("ROADMAP.md", "roadmap", None, None),
            ("docs/manual/sub/h.md", "doc", None, None),
            ("docs/trackers/sub/t.md", "tracker", Some("active"), None),
            ("docs/boxes/b/c/2026-e.md", "tracker", Some("active"), None),
            ("docs/boxes/b/c/readme.md", "tracker", Some("active"), None),
        ];
        let rules = default_rules().unwrap();
        for (path, kind, status, time_scope) in table {
            let c = classify(&rules, path)
                .unwrap_or_else(|| panic!("{path}: no built-in rule matched"));
            assert_eq!(c.kind, *kind, "{path}: kind");
            assert_eq!(c.status.as_deref(), *status, "{path}: status");
            assert_eq!(c.time_scope.as_deref(), *time_scope, "{path}: time_scope");
        }
        // Control: a path no rule names stays unclassified.
        assert!(classify(&rules, "docs/misc/notes.md").is_none());
    }
    #[test]
    fn default_rules_mark_the_archive_directories_archived() {
        // An archive file with no `status:` of its own must not be stamped `active` by the
        // tracker rules that cover its parent directory (first match wins).
        let rules = default_rules().unwrap();
        for path in [
            "docs/trackers/archive/old.md",
            "proj/docs/trackers/archive/sub/old.md",
            "docs/issues/archive/2026-01-01-old.md",
        ] {
            let c = classify(&rules, path).unwrap_or_else(|| panic!("{path}: no rule matched"));
            assert_eq!(c.kind, "tracker", "{path}: kind");
            assert_eq!(c.status.as_deref(), Some("archived"), "{path}: status");
        }
        // Control: the live directories keep `active`.
        for path in ["docs/trackers/live.md", "docs/issues/2026-01-01-open.md"] {
            let c = classify(&rules, path).unwrap();
            assert_eq!(c.status.as_deref(), Some("active"), "{path}: status");
        }
    }

    #[test]
    fn user_rules_override_defaults_when_concatenated() {
        let mut user = load_rules(
            r#"
[[rule]]
glob = "**/CHANGELOG.md"
kind = "spec"
"#,
        )
        .unwrap();
        user.extend(default_rules().unwrap());
        let c = classify(&user, "CHANGELOG.md").unwrap();
        assert_eq!(c.kind, "spec", "user rule must win when listed first");
    }

    #[test]
    fn load_project_rules_returns_empty_when_file_absent() {
        let tmp = tempfile::tempdir().unwrap();
        let r = load_project_rules(tmp.path()).unwrap();
        assert!(r.is_empty());
    }

    #[test]
    fn load_project_rules_parses_present_file() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join(".codescout");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("librarian.toml"),
            r#"
[[rule]]
glob = "**/notes/*.md"
kind = "memory"
"#,
        )
        .unwrap();
        let r = load_project_rules(tmp.path()).unwrap();
        assert_eq!(r.len(), 1);
        let c = classify(&r, "notes/x.md").unwrap();
        assert_eq!(c.kind, "memory");
    }

    #[test]
    fn load_project_rules_errors_on_bad_toml() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join(".codescout");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("librarian.toml"),
            "[[rule]]\nglob = \"[\"\nkind = \"x\"\n",
        )
        .unwrap();
        assert!(load_project_rules(tmp.path()).is_err());
    }
}
