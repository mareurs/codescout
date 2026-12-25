//! `codescout release`: names the installed build in the release marker.

use std::ffi::OsStr;
use std::path::Path;

use anyhow::{bail, Context};
use clap::{Args, Subcommand};

use crate::cli::py::find_on_path;
use crate::launcher::marker;

#[derive(Debug, Args)]
pub struct ReleaseArgs {
    #[command(subcommand)]
    pub action: ReleaseAction,
}

#[derive(Debug, Subcommand)]
pub enum ReleaseAction {
    /// Mark the binary that runs this command as the installed release. Refused when it is not
    /// the `codescout` on the PATH.
    Mark {
        /// The commit the binary was built from (default: the one built into it)
        #[arg(long)]
        git_sha: Option<String>,
    },
}

const PROGRAM: &str = if cfg!(windows) {
    "codescout.exe"
} else {
    "codescout"
};

pub fn run(args: ReleaseArgs) -> anyhow::Result<()> {
    match args.action {
        ReleaseAction::Mark { git_sha } => {
            let path = marker::default_path()
                .context("not marked: no state folder; set XDG_STATE_HOME or HOME")?;
            mark(&path, git_sha.as_deref())
        }
    }
}

fn mark(marker_path: &Path, git_sha: Option<&str>) -> anyhow::Result<()> {
    let running = std::env::current_exe()
        .and_then(|exe| exe.canonicalize())
        .context("not marked: cannot resolve the binary that runs this command")?;
    require_on_path(&running, std::env::var_os("PATH").as_deref())?;
    let git_sha = git_sha.unwrap_or(env!("CODESCOUT_GIT_SHA"));
    marker::write(marker_path, &running, git_sha)?;
    println!("marked {git_sha} as the installed release");
    Ok(())
}

/// Refuses unless `running`, a canonical path, is the file that `codescout` on `path_var`
/// resolves to.
fn require_on_path(running: &Path, path_var: Option<&OsStr>) -> anyhow::Result<()> {
    let Some(found) = find_on_path(path_var, &[PROGRAM]) else {
        bail!(
            "not marked: this command runs {}, and there is no `codescout` on the PATH",
            running.display()
        );
    };
    if found.canonicalize().ok().as_deref() != Some(running) {
        bail!(
            "not marked: this command runs {}, but `codescout` on the PATH is {}",
            running.display(),
            found.display()
        );
    }
    Ok(())
}
