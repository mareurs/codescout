//! The `codescout` Python module that `codescout py` scripts import, embedded in the binary.
//!
//! `codescout.py` is standard-library Python. It has one method on `_Doc` for each action that
//! `doc` advertises; the step-lock test below keeps the two lists equal.

mod env;

/// The text of `codescout.py`.
// Nothing outside the step-lock test reads it until the runner writes it into the environment.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "read by the runner, which is not written yet")
)]
pub(crate) const MODULE_TEXT: &str = include_str!("codescout.py");

#[cfg(test)]
mod tests {
    use super::MODULE_TEXT;
    use crate::librarian::tools::artifact::advertised_actions;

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
        let actions = advertised_actions();
        assert!(!actions.is_empty(), "doc advertises no actions");
        for name in actions {
            let signature = format!("    def {name}(self, **args):");
            assert!(
                MODULE_TEXT.contains(&signature),
                "codescout.py has no `{signature}` for the advertised doc action `{name}`"
            );
        }
        for method in action_methods() {
            assert!(
                actions.iter().any(|a| a == method),
                "codescout.py defines `_Doc.{method}`, which is not an advertised doc action"
            );
        }
    }
}
