//! The `languages` of a project whose config does not say.
//!
//! `project.languages` is what the tool list reads: `CodeScoutServer::current_capabilities`
//! hides `references`, `call_graph` and `symbol_at` when no language in it has an LSP server.
//! Onboarding writes the list into `.codescout/project.toml`, and that file is gitignored, so
//! it does not travel into a linked worktree. A project without the file, or with a file that
//! has no `languages` key, loaded with an empty list and lost those tools, while the activation
//! response listed the same project's languages one level down in its `workspace` block.
//!
//! When the merged config has no `languages` key, the list is detected from the files under the
//! root, with the bounded scan that sub-project discovery already runs on every activation.
//! A key that is present is never touched: `languages = []` is a way to switch the LSP tools off.
//! Finding A-011 (`docs/issues/archive/2026-11-17-activating-a-project-with-no-detected-languages-removes-references-call-graph-and-symbol-at.md`).

use std::path::Path;

/// Insert the detected languages under `project.languages` when the merged config has no such key.
pub(super) fn fill_absent_languages(merged: &mut toml::Value, root: &Path) {
    let Some(table) = merged.as_table_mut() else {
        return;
    };
    let project = table
        .entry("project")
        .or_insert_with(|| toml::Value::Table(toml::map::Map::new()));
    let Some(project) = project.as_table_mut() else {
        return;
    };
    if project.contains_key("languages") {
        return;
    }
    let detected = crate::workspace::scan_languages_by_dominance(root).languages;
    project.insert(
        "languages".to_string(),
        toml::Value::Array(detected.into_iter().map(toml::Value::String).collect()),
    );
}

#[cfg(test)]
mod tests {
    use crate::config::project::ProjectConfig;
    use std::path::Path;

    fn empty_global() -> toml::Value {
        toml::Value::Table(toml::map::Map::new())
    }

    fn project_with_sources() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        std::fs::write(dir.path().join("src/main.rs"), "fn main() {}\n").unwrap();
        std::fs::create_dir_all(dir.path().join("tools")).unwrap();
        std::fs::write(dir.path().join("tools/a.py"), "print(1)\n").unwrap();
        dir
    }

    fn write_project_toml(root: &Path, text: &str) {
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        std::fs::write(root.join(".codescout/project.toml"), text).unwrap();
    }

    fn languages(root: &Path) -> Vec<String> {
        ProjectConfig::load_with_global_base(root, empty_global())
            .unwrap()
            .project
            .languages
    }

    #[test]
    fn a_project_without_a_project_toml_gets_the_languages_its_files_show() {
        let dir = project_with_sources();
        let langs = languages(dir.path());
        assert!(langs.contains(&"rust".to_string()), "got: {langs:?}");
        assert!(langs.contains(&"python".to_string()), "got: {langs:?}");
    }

    #[test]
    fn a_project_toml_without_a_languages_key_gets_the_languages_its_files_show() {
        let dir = project_with_sources();
        write_project_toml(dir.path(), "[project]\nname = \"p\"\n");
        let langs = languages(dir.path());
        assert!(langs.contains(&"rust".to_string()), "got: {langs:?}");
    }

    #[test]
    fn an_explicit_empty_languages_list_stays_empty() {
        let dir = project_with_sources();
        write_project_toml(dir.path(), "[project]\nname = \"p\"\nlanguages = []\n");
        assert_eq!(languages(dir.path()), Vec::<String>::new());
    }

    #[test]
    fn declared_languages_are_kept_and_not_merged_with_detection() {
        let dir = project_with_sources();
        write_project_toml(
            dir.path(),
            "[project]\nname = \"p\"\nlanguages = [\"python\"]\n",
        );
        assert_eq!(languages(dir.path()), vec!["python".to_string()]);
    }

    #[test]
    fn a_directory_without_source_files_has_no_languages() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(languages(dir.path()), Vec::<String>::new());
    }

    #[test]
    fn the_detected_languages_include_one_the_server_can_start_an_lsp_for() {
        let dir = project_with_sources();
        let langs = languages(dir.path());
        assert!(
            langs.iter().any(|l| crate::lsp::servers::has_lsp_config(l)),
            "no detected language has an LSP config: {langs:?}"
        );
    }
}
