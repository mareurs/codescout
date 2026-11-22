//! What only the root box has: its own ledger, the words reserved at the key position, and the
//! key-less form of a call.
//!
//! The root box owns the singleton ledger [`ROOT_LEDGER`]. `codescout box <verb> [args…]`, where
//! `<verb>` is a core verb, acts on that ledger: [`root_form`] moves such a call one place, so the
//! rest of the dispatch reads it as `codescout box runtime <verb> [args…]` and only the usage row
//! tells the two apart. A root script `.codescout/scripts/<verb>.py` in the key position is no core
//! verb: it runs as a root verb, with no ledger (`as_root_verb` in the parent module).

use std::path::Path;

use super::core;
use super::new::RESERVED_KEYS;
use super::BoxArgs;
use crate::librarian::lifecycle::collection::is_live_collection;

/// The key of the root box's own ledger.
pub const ROOT_LEDGER: &str = "runtime";

/// Whether `word` is no box key: a word of [`RESERVED_KEYS`] or the name of a core verb. It reads
/// [`core::CORE`], so a core verb added there is reserved here with no second edit.
pub fn is_reserved_key(word: &str) -> bool {
    RESERVED_KEYS.contains(&word) || core::is_core(word)
}

/// `args` moved one place when its key is a core verb other than `help` (which stays `codescout box
/// help`). A root script stem is never moved here: it runs as a root verb, with no ledger.
/// The moved call has `key` [`ROOT_LEDGER`], `verb` the word, `args` the old verb (when there was
/// one) and the old arguments, and `root_form` set. Any other call comes back unchanged, so a call
/// that names a box keeps its meaning; a reserved key (`help`, `new`, `scratch`) never moves.
///
/// Flags of `box` itself (`--project`, `--json`, `--help`) go before the verb. The verb sits in the
/// key slot, so its first argument fills the verb slot, and clap still hands such a flag after that
/// first argument to `box`, not to the verb.
pub fn root_form(args: BoxArgs) -> BoxArgs {
    let Some(word) = args.key.as_deref() else {
        return args;
    };
    if RESERVED_KEYS.contains(&word) || !core::is_core(word) {
        return args;
    }
    let BoxArgs {
        key,
        verb,
        args: rest,
        project,
        json,
        help,
        root_form: _,
    } = args;
    BoxArgs {
        key: Some(ROOT_LEDGER.to_string()),
        verb: key,
        args: verb.into_iter().chain(rest).collect(),
        project,
        json,
        help,
        root_form: true,
    }
}

/// The refusal of a moved call ([`root_form`]), or `None` when it may run. A core verb that is also
/// the key of a live box is refused whatever the call asks: the reserved name wins, as `help` does,
/// but the line says so instead of acting on the root ledger. Otherwise a call that is not a help
/// request (`asks_for_help`) is refused when the root ledger is not a live collection. A call that
/// was not moved is never refused here.
pub fn refusal(args: &BoxArgs, root: &Path, asks_for_help: bool) -> Option<String> {
    if !args.root_form {
        return None;
    }
    if let Some(word) = args
        .verb
        .as_deref()
        .filter(|w| core::is_core(w) && is_live_collection(root, w))
    {
        return Some(format!(
            "{word:?} is a core verb and also the key of a box; rename the box (a core verb name is \
             reserved), or use codescout box {ROOT_LEDGER} {word}"
        ));
    }
    (!asks_for_help && !is_live_collection(root, ROOT_LEDGER)).then(|| {
        format!(
            "this repository has no root ledger; make it with: codescout box new {ROOT_LEDGER} --title Runtime"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(key: &str, verb: Option<&str>, rest: &[&str]) -> BoxArgs {
        BoxArgs {
            key: Some(key.to_string()),
            verb: verb.map(str::to_string),
            args: rest.iter().map(|s| s.to_string()).collect(),
            project: None,
            json: false,
            help: false,
            root_form: false,
        }
    }

    #[test]
    fn root_form_moves_the_call_one_place() {
        assert_eq!(
            root_form(call("add", Some("--title"), &["T"])),
            BoxArgs {
                root_form: true,
                ..call(ROOT_LEDGER, Some("add"), &["--title", "T"])
            }
        );
        // A core verb with no argument: nothing moves into the arguments.
        assert_eq!(
            root_form(call("list", None, &[])),
            BoxArgs {
                root_form: true,
                ..call(ROOT_LEDGER, Some("list"), &[])
            }
        );
        for unchanged in [
            call("frictions", Some("list"), &[]),
            call("new", Some("worklog"), &["s", "--title", "T"]),
            call("help", Some("show"), &[]),
            call("scratch", None, &[]),
            call(ROOT_LEDGER, Some("add"), &["--title", "T"]),
        ] {
            assert_eq!(root_form(unchanged.clone()), unchanged);
        }
    }
    // mutation: let `root_form` move a word that is not a core verb; the script stem then moves.
    #[test]
    fn root_form_never_moves_a_root_script_stem() {
        // A root script runs as a root verb (`as_root_verb`), so its stem stays in the key slot here,
        // whether or not the file exists: `root_form` reads only the word.
        for unchanged in [
            call("hello", Some("x"), &["y"]),
            call("measure", None, &[]),
            call("frictions", None, &[]),
        ] {
            assert_eq!(root_form(unchanged.clone()), unchanged);
        }
    }

    #[test]
    fn every_core_verb_and_every_reserved_key_is_reserved() {
        for verb in core::CORE {
            assert!(is_reserved_key(verb.name), "{}", verb.name);
        }
        for key in RESERVED_KEYS {
            assert!(is_reserved_key(key), "{key}");
        }
        assert!(!is_reserved_key(ROOT_LEDGER));
        assert!(!is_reserved_key("frictions"));
    }
}
