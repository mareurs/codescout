//! The one help grammar of the CLI: a final `help` word asks for the help of the command before it.
//!
//! `codescout box help` and `codescout doc help find` already work, because their commands (or
//! clap, for a group) answer the word. A leaf command such as `index` or `hot-view` does not:
//! `codescout index help` is an argument error. [`rewrite_trailing_help`] turns that final word
//! into `--help` before the arguments are parsed, so `S help` gives what `S --help` gives on every
//! command.

use clap::Command;
use std::ffi::OsString;

/// Replace a final `help` with `--help` when it asks for the help of a leaf command.
///
/// `args[0]` is the binary name. The arguments come back unchanged unless all of these hold:
/// - the words before `help` walk down the subcommands of `root` and end on a command that has
///   no subcommands (a group is left to clap, which answers `group help [name]` itself);
/// - that command kept clap's help flag. A command that switched it off, as `box` does, owns its
///   `help` word, and `box help` prints its own card;
/// - `help` is the last argument and not the leaf's own name;
/// - no `--` stands between the leaf and `help`, so `hot-view -- help` still names a collection;
/// - the argument before `help` is not an option that takes a value (`--project help`);
/// - nothing between the leaf and `help` is a positional word: in `call doc help` the `help` is
///   the second word of a command that reads positionals (`call <tool> help`), and a script run
///   by `py` reads its own arguments, so neither may lose that word to clap's help flag.
pub fn rewrite_trailing_help(root: &Command, mut args: Vec<OsString>) -> Vec<OsString> {
    let n = args.len();
    if n < 3 || args[n - 1] != "help" {
        return args;
    }
    let mut cmd = root;
    let mut leaf_at = 0;
    let mut i = 1;
    while i < n {
        let Some(word) = args[i].to_str() else {
            return args;
        };
        if word == "--" {
            break;
        }
        if word.starts_with('-') {
            if takes_a_value_next(cmd, word) {
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        match cmd.find_subcommand(word) {
            Some(sub) => {
                cmd = sub;
                leaf_at = i;
                i += 1;
            }
            None => break,
        }
    }
    if leaf_at == 0 || leaf_at >= n - 1 || cmd.has_subcommands() || cmd.is_disable_help_flag_set() {
        return args;
    }
    let mut between = args[leaf_at + 1..n - 1].iter();
    while let Some(a) = between.next() {
        let Some(word) = a.to_str() else {
            return args;
        };
        // `--`, `-` and any word that is not an option are positionals of the leaf.
        if word == "--" || !word.starts_with('-') || word == "-" {
            return args;
        }
        if takes_a_value_next(cmd, word) && between.next().is_none() {
            // The option's value is the final `help` itself (`--project help`).
            return args;
        }
    }
    args[n - 1] = OsString::from("--help");
    args
}

/// Whether `word` is an option of `cmd` that reads its value from the next argument.
fn takes_a_value_next(cmd: &Command, word: &str) -> bool {
    if word.contains('=') {
        return false;
    }
    let long = word.strip_prefix("--");
    let short = word
        .strip_prefix('-')
        .filter(|s| s.chars().count() == 1)
        .and_then(|s| s.chars().next());
    cmd.get_arguments().any(|arg| {
        arg.get_action().takes_values()
            && ((long.is_some() && arg.get_long() == long)
                || (short.is_some() && arg.get_short() == short))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::{Arg, ArgAction, Command};
    use std::ffi::OsString;

    /// Root `t` with a leaf (`leaf`), a group (`group`) and a command that owns its `help` word
    /// (`own`, which switched clap's help flag off, as `box` does).
    fn cmd() -> Command {
        let mut c = Command::new("t")
            .arg(Arg::new("client").long("client").num_args(1).global(true))
            .subcommand(
                Command::new("leaf")
                    .arg(Arg::new("key"))
                    .arg(Arg::new("project").long("project").num_args(1))
                    .arg(Arg::new("json").long("json").action(ArgAction::SetTrue)),
            )
            .subcommand(Command::new("group").subcommand(Command::new("inner")))
            .subcommand(
                Command::new("own")
                    .disable_help_flag(true)
                    .arg(Arg::new("key")),
            );
        c.build();
        c
    }

    fn run(args: &[&str]) -> Vec<String> {
        let args: Vec<OsString> = args.iter().map(OsString::from).collect();
        rewrite_trailing_help(&cmd(), args)
            .into_iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    fn same(args: &[&str]) {
        assert_eq!(run(args), args, "must be unchanged");
    }

    #[test]
    fn leaf_help_becomes_flag() {
        assert_eq!(run(&["t", "leaf", "help"]), ["t", "leaf", "--help"]);
    }

    #[test]
    fn leaf_after_flags_help_becomes_flag() {
        assert_eq!(
            run(&["t", "leaf", "--json", "help"]),
            ["t", "leaf", "--json", "--help"]
        );
    }

    #[test]
    fn group_is_left_to_clap() {
        same(&["t", "group", "help"]);
        same(&["t", "help", "leaf"]);
    }

    #[test]
    fn own_help_command_is_exempt() {
        same(&["t", "own", "help"]);
    }

    #[test]
    fn help_not_last_is_unchanged() {
        same(&["t", "leaf", "help", "x"]);
    }

    #[test]
    fn double_dash_keeps_help_as_a_value() {
        same(&["t", "leaf", "--", "help"]);
    }
    #[test]
    fn a_positional_before_help_is_not_rewritten() {
        same(&["t", "leaf", "doc", "help"]);
        same(&["t", "leaf", "--json", "doc", "help"]);
        // A script read from stdin (`py - help`) keeps its `help` argument.
        same(&["t", "leaf", "-", "help"]);
        assert_eq!(
            run(&["t", "leaf", "--project", ".", "help"]),
            ["t", "leaf", "--project", ".", "--help"]
        );
    }

    #[test]
    fn a_value_of_an_option_is_not_rewritten() {
        same(&["t", "leaf", "--project", "help"]);
        assert_eq!(
            run(&["t", "leaf", "--project=.", "help"]),
            ["t", "leaf", "--project=.", "--help"]
        );
    }

    #[test]
    fn root_alone_is_unchanged() {
        same(&["t", "help"]);
        same(&["t"]);
    }

    #[test]
    fn global_value_flag_before_or_after_subcommand_is_respected() {
        assert_eq!(
            run(&["t", "--client", "own", "leaf", "help"]),
            ["t", "--client", "own", "leaf", "--help"]
        );
        assert_eq!(
            run(&["t", "leaf", "--client", "ci", "help"]),
            ["t", "leaf", "--client", "ci", "--help"]
        );
        same(&["t", "--client", "help"]);
        same(&["t", "leaf", "--client", "help"]);
    }
}
