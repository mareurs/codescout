use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceConfig {
    pub workspace: WorkspaceSection,
    #[serde(default)]
    pub exclude_projects: Vec<String>,
    #[serde(default, rename = "project")]
    pub projects: Vec<ProjectEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceSection {
    pub name: String,
    #[serde(default = "default_discovery_depth")]
    pub discovery_max_depth: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectEntry {
    pub id: String,
    pub root: String,
    #[serde(default)]
    pub languages: Vec<String>,
    #[serde(default)]
    pub depends_on: Vec<String>,
}

fn default_discovery_depth() -> usize {
    3
}

/// Return the canonical path to the workspace config file for a given project root.
pub fn workspace_config_path(root: &std::path::Path) -> std::path::PathBuf {
    root.join(".codescout").join("workspace.toml")
}

/// The project's `.codescout/workspace.toml`, or `None` when it is absent, cannot be read, or
/// is not a valid workspace config (every caller treats those alike and falls back).
///
/// The file is repository content and can be a link to anything, so it is read as a bounded
/// regular file ([`crate::util::fs::read_regular_config_text`]): a FIFO or a device is `None`
/// and cannot hold the caller.
pub fn load_workspace_config(root: &std::path::Path) -> Option<WorkspaceConfig> {
    let text = crate::util::fs::read_regular_config_text(&workspace_config_path(root)).ok()?;
    toml::from_str(&text).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deserialize_workspace_config() {
        // Note: exclude_projects must appear before any [section] headers in TOML
        // because after a [section] header, bare keys belong to that section.
        let toml_str = r#"
exclude_projects = ["node_modules", "build"]

[workspace]
name = "edproj-backend"
discovery_max_depth = 4

[[project]]
id = "mcp-server"
root = "mcp-server"
languages = ["typescript"]
depends_on = ["edproj-backend"]
"#;
        let config: WorkspaceConfig = toml::from_str(toml_str).unwrap();
        assert_eq!(config.workspace.name, "edproj-backend");
        assert_eq!(config.workspace.discovery_max_depth, 4);
        assert_eq!(config.exclude_projects, vec!["node_modules", "build"]);
        assert_eq!(config.projects.len(), 1);
        assert_eq!(config.projects[0].id, "mcp-server");
        assert_eq!(config.projects[0].depends_on, vec!["edproj-backend"]);
    }

    #[test]
    fn defaults_are_sensible() {
        let toml_str = r#"
[workspace]
name = "test"
"#;
        let config: WorkspaceConfig = toml::from_str(toml_str).unwrap();
        assert_eq!(config.workspace.discovery_max_depth, 3);
        assert!(config.exclude_projects.is_empty());
        assert!(config.projects.is_empty());
    }

    /// Onboarding once wrote a `[resources]` table that nothing applied. A file that still has it
    /// loads whole, whatever the table holds, and the table is not kept.
    #[test]
    fn an_old_file_with_a_resources_table_loads_and_the_table_is_dropped() {
        for value in ["3", "\"many\""] {
            let dir = tempfile::tempdir().unwrap();
            std::fs::create_dir(dir.path().join(".codescout")).unwrap();
            std::fs::write(
                workspace_config_path(dir.path()),
                format!(
                    "[workspace]\nname = \"old\"\n\n\
                     [resources]\nmax_lsp_clients = {value}\nidle_timeout_secs = 300\n\n\
                     [[project]]\nid = \"a\"\nroot = \"a\"\n"
                ),
            )
            .unwrap();

            let config = load_workspace_config(dir.path())
                .unwrap_or_else(|| panic!("max_lsp_clients = {value}: the file must load"));

            assert_eq!(config.workspace.name, "old");
            assert_eq!(config.projects.len(), 1);
            let written = toml::to_string_pretty(&config).unwrap();
            assert!(!written.contains("resources"), "{written}");
        }
    }
}
