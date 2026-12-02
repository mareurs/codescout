//! `codescout transcripts sync|search`: extract, index and search the typed text of past sessions.

use crate::transcripts::search::{search, SearchArgs};
use crate::transcripts::sync::sync_all;
use crate::transcripts::Speaker;
use anyhow::Context;
use clap::Subcommand;
use std::path::{Path, PathBuf};

const PROJECT_TOML: &str = "[project]\nname = \"transcripts\"\nlanguages = [\"markdown\"]\n\n[embeddings]\nmodel = \"CodeRankEmbed\"\n\n[ignored_paths]\npatterns = [\".meta/**\"]\n";

#[derive(Debug, Subcommand)]
pub enum Verb {
    /// Extract new session text, then index it (prints one JSON object).
    Sync {
        /// Extract only; skip the index run.
        #[arg(long)]
        no_index: bool,
    },
    /// Search the indexed text by meaning (prints one JSON object with `hits`).
    Search {
        /// What to look for, in plain words.
        query: String,
        /// Substring of the project directory name.
        #[arg(long)]
        project: Option<String>,
        /// Exact config directory name, such as `.claude-albert`.
        #[arg(long)]
        profile: Option<String>,
        /// Prefix of the session id.
        #[arg(long)]
        session: Option<String>,
        /// Who typed it: `operator` or `agent`.
        #[arg(long)]
        speaker: Option<String>,
        /// ISO date or time; matches from the start of the period given.
        #[arg(long)]
        since: Option<String>,
        /// ISO date or time; matches to the end of the period given.
        #[arg(long)]
        until: Option<String>,
        /// Most hits to return.
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },
}

/// `operator|user|human` and `agent|assistant`, case-insensitive.
pub fn parse_speaker(s: &str) -> Option<Speaker> {
    match s.to_ascii_lowercase().as_str() {
        "operator" | "user" | "human" => Some(Speaker::Operator),
        "agent" | "assistant" => Some(Speaker::Agent),
        _ => None,
    }
}

/// `CODESCOUT_TRANSCRIPTS_DIR`, else `<local data dir>/codescout/transcripts`.
pub fn output_dir() -> anyhow::Result<PathBuf> {
    if let Some(d) = std::env::var_os("CODESCOUT_TRANSCRIPTS_DIR") {
        return Ok(PathBuf::from(d));
    }
    dirs::data_local_dir()
        .map(|d| d.join("codescout").join("transcripts"))
        .context("this platform has no local data directory; set CODESCOUT_TRANSCRIPTS_DIR")
}

/// `CODESCOUT_TRANSCRIPTS_ROOTS` (a path list), else the `projects` directories of the
/// `.claude*` profiles in the home directory.
pub fn default_roots() -> Vec<PathBuf> {
    if let Some(v) = std::env::var_os("CODESCOUT_TRANSCRIPTS_ROOTS") {
        return std::env::split_paths(&v).collect();
    }
    dirs::home_dir()
        .map(|h| default_roots_in(&h))
        .unwrap_or_default()
}

/// The `projects` directory of each `.claude` or `.claude-*` entry of `home`, sorted.
pub fn default_roots_in(home: &Path) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = std::fs::read_dir(home)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let n = e.file_name();
            let n = n.to_string_lossy();
            n == ".claude" || n.starts_with(".claude-")
        })
        .map(|e| e.path().join("projects"))
        .filter(|p| p.is_dir())
        .collect();
    roots.sort();
    roots
}

/// Create `out` and its `.codescout/project.toml` (never overwriting an existing one).
pub fn ensure_project(out: &Path) -> anyhow::Result<()> {
    let mut b = std::fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        b.mode(0o700);
    }
    b.create(out)
        .with_context(|| format!("create {}", out.display()))?;
    let dir = out.join(".codescout");
    std::fs::create_dir_all(&dir).with_context(|| format!("create {}", dir.display()))?;
    let file = dir.join("project.toml");
    if !file.exists() {
        std::fs::write(&file, PROJECT_TOML).with_context(|| format!("write {}", file.display()))?;
    }
    Ok(())
}

pub async fn run(verb: Verb) -> anyhow::Result<()> {
    match verb {
        Verb::Sync { no_index } => {
            let out = output_dir()?;
            ensure_project(&out)?;
            let roots = default_roots();
            let report = sync_all(&out, &roots)?;
            let index = if no_index {
                None
            } else {
                Some(crate::cli::index::index_project(&out, false).await?)
            };
            println!(
                "{}",
                serde_json::json!({"extracted": report, "index": index})
            );
        }
        Verb::Search {
            query,
            project,
            profile,
            session,
            speaker,
            since,
            until,
            limit,
        } => {
            let speaker = match speaker {
                None => None,
                Some(s) => Some(parse_speaker(&s).with_context(|| {
                    format!("unknown speaker `{s}`: use `operator` or `agent`")
                })?),
            };
            let out = output_dir()?;
            if !out.join(".codescout").join("project.toml").is_file() {
                println!(
                    "{}",
                    serde_json::json!({
                        "hits": [],
                        "note": format!(
                            "no transcript index at {}: run `codescout transcripts sync`",
                            out.display()
                        ),
                    })
                );
                return Ok(());
            }
            let args = SearchArgs {
                query,
                project,
                profile,
                session,
                speaker,
                since,
                until,
                limit,
            };
            let outcome = search(&out, &args).await?;
            let mut v = serde_json::json!({"hits": outcome.hits});
            if let Some(note) = outcome.note(&args) {
                v["note"] = note.into();
            }
            println!("{v}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_speaker_accepts_the_aliases_case_insensitively() {
        for s in ["operator", "USER", "Human"] {
            assert_eq!(parse_speaker(s), Some(Speaker::Operator), "{s}");
        }
        for s in ["agent", "Assistant", "AGENT"] {
            assert_eq!(parse_speaker(s), Some(Speaker::Agent), "{s}");
        }
        assert_eq!(parse_speaker("robot"), None);
        assert_eq!(parse_speaker(""), None);
    }

    #[test]
    fn ensure_project_leaves_an_existing_file_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join(".codescout");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("project.toml"), "custom = true\n").unwrap();
        ensure_project(tmp.path()).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("project.toml")).unwrap(),
            "custom = true\n"
        );
    }

    #[test]
    fn default_roots_lists_claude_profile_projects_directories() {
        let home = tempfile::tempdir().unwrap();
        for d in [".claude", ".claude-albert", ".other"] {
            std::fs::create_dir_all(home.path().join(d).join("projects")).unwrap();
        }
        std::fs::create_dir_all(home.path().join(".claude-x")).unwrap();
        assert_eq!(
            default_roots_in(home.path()),
            vec![
                home.path().join(".claude").join("projects"),
                home.path().join(".claude-albert").join("projects"),
            ]
        );
    }
}
