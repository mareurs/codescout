//! `codescout onboard`: runs `Onboarding` from the shell and prints its answer.

use std::path::PathBuf;

use clap::Args;

/// Arguments of `codescout onboard`.
#[derive(Debug, Args)]
pub struct OnboardArgs {
    /// Project root path (defaults to CWD)
    #[arg(short, long)]
    pub project: Option<PathBuf>,

    /// Set the repo name (lowercase letters, digits, hyphens); writes .codescout/repo.toml at the git root
    #[arg(long, value_name = "NAME")]
    pub repo_name: Option<String>,
}

/// Onboard the project, or set its repo name, and print the text the tool answers.
pub async fn run(args: OnboardArgs) -> anyhow::Result<()> {
    let root = args
        .project
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."));
    let input = match args.repo_name {
        Some(name) => serde_json::json!({ "repo_name": name }),
        None => serde_json::json!({}),
    };
    let ctx = crate::cli::tool_ctx::server_tool_ctx(&root).await?;
    let (blocks, _) = crate::tools::Onboarding.answer_blocks(input, &ctx).await?;
    for block in blocks {
        if let Some(text) = block.as_text() {
            println!("{}", text.text);
        }
    }
    Ok(())
}
