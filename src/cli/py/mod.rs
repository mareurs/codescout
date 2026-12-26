//! `codescout py`: run a Python script in the project's own environment.
//!
//! `run.rs` parses the command line and runs the script; `env.rs` builds and checks the
//! per-project environment, kept outside every checkout under `<state dir>/codescout/venvs/`;
//! `out.rs` writes the runner's own lines and says what a stream that cannot take them costs;
//! `signals.rs` sends the signals that reach the runner on to the child it waits for;
//! `stamp_key.rs` holds the per-user key the
//! environment's stamp is made with. `codescout.py` is the helper module the scripts import,
//! embedded in the binary as [`MODULE_TEXT`]: standard-library Python, with one method on `_Doc`
//! for each action that `doc` advertises; the step-lock test below keeps the two lists equal.

mod env;
mod out;
mod run;
pub(crate) mod signals;
mod stamp_key;

use std::path::PathBuf;

pub(crate) use env::find_on_path;
pub use run::RUNNER_FAILURE_EXIT;

/// The text of `codescout.py`.
pub(crate) const MODULE_TEXT: &str = include_str!("codescout.py");
/// The arguments of `codescout py`: the project option, then the words after it. What the words
/// mean is decided by the first one (`run.rs`).
#[derive(Debug, clap::Args)]
pub struct PyArgs {
    /// The project whose environment runs the script (default: the current directory).
    #[arg(long)]
    pub project: Option<PathBuf>,
    /// A script path, `-`, `add <package>...`, `sync`, `status [--json]` or `clean`, then
    /// arguments.
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    pub rest: Vec<String>,
}

/// Runs the command and exits the process with its code when that is not `0`.
pub async fn run(args: PyArgs) -> anyhow::Result<()> {
    let code = run::execute(&args);
    if code != 0 {
        std::process::exit(code);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::MODULE_TEXT;
    use crate::librarian::tools::artifact::callable_actions;

    /// The names of the `_Doc` methods written as `    def <name>(self, **args):`.
    fn action_methods() -> Vec<&'static str> {
        MODULE_TEXT
            .lines()
            .filter_map(|line| {
                line.strip_prefix("    def ")?
                    .strip_suffix("(self, **args):")
            })
            .collect()
    }

    #[test]
    fn the_module_has_a_method_for_every_advertised_doc_action() {
        let actions = callable_actions();
        assert!(!actions.is_empty(), "doc has no callable actions");
        for name in actions {
            let signature = format!("    def {name}(self, **args):");
            assert!(
                MODULE_TEXT.contains(&signature),
                "codescout.py has no `{signature}` for the doc action `{name}`"
            );
        }
        for method in action_methods() {
            assert!(
                actions.iter().any(|a| a == method),
                "codescout.py defines `_Doc.{method}`, which is not a doc action"
            );
        }
    }
}
