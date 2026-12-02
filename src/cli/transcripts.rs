//! `codescout transcripts sync|search`: extract, index and search the typed text of past sessions.

use crate::transcripts::claude_code::SourceFilter;
use crate::transcripts::search::{parse_time_bound, search, SearchArgs};
use crate::transcripts::sync::sync_all;
use crate::transcripts::{Speaker, PROJECT_ID};
use anyhow::Context;
use clap::Subcommand;
use std::path::{Path, PathBuf};

/// The text of the transcripts directory's `.codescout/project.toml`.
fn project_toml() -> String {
    format!("[project]\nname = \"{PROJECT_ID}\"\nlanguages = [\"markdown\"]\n\n[embeddings]\nmodel = \"CodeRankEmbed\"\n\n[ignored_paths]\npatterns = [\".meta/**\"]\n")
}

#[derive(Debug, Subcommand)]
pub enum Verb {
    /// Extract new session text, then index it (prints one JSON object).
    Sync {
        /// Extract only; skip the index run.
        #[arg(long)]
        no_index: bool,
        /// Exact config directory name, such as `.claude-albert`.
        #[arg(long)]
        profile: Option<String>,
        /// Substring of the project directory name.
        #[arg(long)]
        project: Option<String>,
        /// Prefix of the session id.
        #[arg(long)]
        session: Option<String>,
        /// Also extract automated runs under /tmp or a .cache directory.
        #[arg(long)]
        all: bool,
    },
    /// Search the indexed text by meaning (prints one JSON object with `hits`; each hit's `file` is
    /// an absolute path and its lines are 1-based).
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
        /// ISO date or time in UTC, inclusive of the whole period given.
        #[arg(long)]
        since: Option<String>,
        /// ISO date or time in UTC, inclusive of the whole period given.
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
    if let Some(r) = roots_from(std::env::var_os("CODESCOUT_TRANSCRIPTS_ROOTS").as_deref()) {
        return r;
    }
    dirs::home_dir()
        .map(|h| default_roots_in(&h))
        .unwrap_or_default()
}

/// The non-empty entries of a roots variable's value; `None` when unset or all empty.
fn roots_from(v: Option<&std::ffi::OsStr>) -> Option<Vec<PathBuf>> {
    let r: Vec<PathBuf> = std::env::split_paths(v?)
        .filter(|p| !p.as_os_str().is_empty())
        .collect();
    (!r.is_empty()).then_some(r)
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
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&file)
    {
        Ok(mut f) => {
            use std::io::Write;
            f.write_all(project_toml().as_bytes())
                .with_context(|| format!("write {}", file.display()))?;
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e).with_context(|| format!("create {}", file.display())),
    }
    Ok(())
}

/// Extract, then index unless `no_index`. Returns the JSON to print and whether indexing failed;
/// an index failure keeps what was extracted.
async fn sync_and_index<F, Fut>(
    out: &Path,
    roots: &[PathBuf],
    filter: &SourceFilter,
    no_index: bool,
    index: F,
) -> anyhow::Result<(serde_json::Value, bool)>
where
    F: FnOnce(PathBuf) -> Fut,
    Fut: std::future::Future<Output = anyhow::Result<String>>,
{
    let report = sync_all(out, roots, filter)?;
    if no_index {
        return Ok((
            serde_json::json!({"extracted": report, "index": null}),
            false,
        ));
    }
    Ok(match index(out.to_path_buf()).await {
        Ok(s) => (serde_json::json!({"extracted": report, "index": s}), false),
        Err(e) => (
            serde_json::json!({"extracted": report, "index": null, "error": format!("{e:#}")}),
            true,
        ),
    })
}

/// Write `v` and a newline; a reader that closed the pipe early is not a failure.
fn write_json_line<W: std::io::Write>(w: &mut W, v: &serde_json::Value) -> anyhow::Result<()> {
    match writeln!(w, "{v}") {
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        Err(e) => Err(e).context("write to stdout"),
        Ok(()) => Ok(()),
    }
}

fn print_json(v: &serde_json::Value) -> anyhow::Result<()> {
    write_json_line(&mut std::io::stdout().lock(), v)
}

pub async fn run(verb: Verb) -> anyhow::Result<()> {
    match verb {
        Verb::Sync {
            no_index,
            profile,
            project,
            session,
            all,
        } => {
            let filter = SourceFilter {
                profile,
                project,
                session,
                all,
            };
            let out = output_dir()?;
            ensure_project(&out)?;
            let roots = default_roots();
            let (v, failed) = sync_and_index(&out, &roots, &filter, no_index, |o| async move {
                crate::cli::index::index_project_on(
                    &o,
                    false,
                    crate::retrieval::code_store::VectorBackend::SqliteVec,
                )
                .await
            })
            .await?;
            print_json(&v)?;
            // The report is already printed; `main` turns this error into exit status 1.
            if failed {
                anyhow::bail!("the index run failed after extraction; see `error` above");
            }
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
            let since = since
                .as_deref()
                .map(parse_time_bound)
                .transpose()
                .map_err(anyhow::Error::msg)?;
            let until = until
                .as_deref()
                .map(parse_time_bound)
                .transpose()
                .map_err(anyhow::Error::msg)?;
            let out = output_dir()?;
            if !out.join(".codescout").join("project.toml").is_file() {
                print_json(&serde_json::json!({
                    "hits": [],
                    "note": format!(
                        "no transcript index at {}: run `codescout transcripts sync`",
                        out.display()
                    ),
                }))?;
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
            print_json(&v)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FailWith(std::io::ErrorKind);
    impl std::io::Write for FailWith {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(self.0.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Err(self.0.into())
        }
    }

    #[test]
    fn a_closed_pipe_is_not_a_failure() {
        let v = serde_json::json!({"hits": []});
        assert!(write_json_line(&mut FailWith(std::io::ErrorKind::BrokenPipe), &v).is_ok());
        let mut ok = Vec::new();
        write_json_line(&mut ok, &v).unwrap();
        assert_eq!(String::from_utf8(ok).unwrap(), "{\"hits\":[]}\n");
    }

    #[test]
    fn any_other_write_error_is_reported() {
        let v = serde_json::json!({"hits": []});
        let e =
            write_json_line(&mut FailWith(std::io::ErrorKind::PermissionDenied), &v).unwrap_err();
        assert!(format!("{e:#}").contains("write to stdout"), "{e:#}");
    }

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

    #[tokio::test]
    async fn a_failed_index_still_prints_what_was_extracted() {
        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path().join("out");
        let root = tmp.path().join(".claude").join("projects");
        std::fs::create_dir_all(root.join("proj")).unwrap();
        let line = r#"{"type":"user","uuid":"00000001-0000-0000-0000-000000000000","timestamp":"2026-12-01T21:03:00.000Z","cwd":"/w","gitBranch":"main","origin":{"kind":"human"},"message":{"content":"typed text number one is long enough"}}"#;
        std::fs::write(root.join("proj").join("s1.jsonl"), format!("{line}\n")).unwrap();
        let (v, failed) =
            sync_and_index(&out, &[root], &SourceFilter::default(), false, |_| async {
                Err(anyhow::anyhow!("no embedder").context("index run"))
            })
            .await
            .unwrap();
        assert!(failed);
        assert_eq!(v["extracted"]["turns_written"], 1);
        assert!(v["index"].is_null());
        assert_eq!(v["error"], "index run: no embedder");
    }

    #[test]
    fn an_empty_roots_variable_falls_back_to_the_defaults() {
        use std::ffi::OsStr;
        assert_eq!(roots_from(None), None);
        assert_eq!(roots_from(Some(OsStr::new(""))), None);
        #[cfg(unix)]
        {
            assert_eq!(roots_from(Some(OsStr::new(":"))), None);
            assert_eq!(
                roots_from(Some(OsStr::new("/a::/b"))),
                Some(vec![PathBuf::from("/a"), PathBuf::from("/b")])
            );
        }
    }

    #[test]
    fn ensure_project_is_idempotent_under_create_new() {
        let tmp = tempfile::tempdir().unwrap();
        ensure_project(tmp.path()).unwrap();
        let f = tmp.path().join(".codescout").join("project.toml");
        let first = std::fs::read_to_string(&f).unwrap();
        assert!(first.starts_with("[project]\nname = \"transcripts\"\n"));
        ensure_project(tmp.path()).unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), first);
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
