//! The core verbs on the key of a box of several collections (or of none): `codescout box
//! <box> <verb>`.
//!
//! A box of one collection never reaches this module: [`names::aim`] hands that collection to the
//! path of a collection. Here, `list`, `find`, `check`, `decisions` and `timeline` (with no entry
//! named) run over every collection, each row naming its address; the entry verbs find the entry
//! they name in one collection of the box and run there; an own verb runs in the one collection
//! that has it; `end` needs a collection. `add` is routed by its kind in [`write::add`]. Every
//! refusal to choose names the command for each collection, so the next call is one copy away.

use std::path::Path;

use anyhow::Result;
use serde_json::{json, Value};

use super::write::is_json_arg;
use super::{names, not_done, read, Outcome};
use crate::librarian::lifecycle::address::Address;
use crate::librarian::lifecycle::collection::load_collection_lenient;

/// The core verbs that act on one entry, which a box key routes to the collection that holds it.
const ENTRY_VERBS: &[&str] = &[
    "show",
    "now",
    "edit",
    "close",
    "supersede",
    "reaffirm",
    "promote",
    "timeline",
    "decisions",
];

/// Where a verb on a box key goes.
#[derive(Debug)]
pub(super) enum Routed {
    /// To the collection at this address; the text is the one line that says why it went there.
    To(Address, String),
    /// Answered here, without a collection.
    Done(Outcome),
}

/// `why`, then the command of `verb` for each of `collections`: the refusal to choose.
pub(super) fn name_one(why: &str, collections: &[&Address], verb: &str) -> String {
    let lines: Vec<String> = collections
        .iter()
        .map(|a| format!("codescout box {a} {verb}"))
        .collect();
    format!("{why}; name the collection: {}", lines.join(", "))
}

/// The refusal for a box that holds no collection.
fn empty_box(key: &str) -> String {
    format!(
        "box `{key}` holds no collection; a collection is a folder docs/boxes/{key}/<collection>/ \
         with a readme"
    )
}

/// The words of `args` that can name an entry: not a flag, not the JSON slot.
fn words(args: &[String]) -> Vec<&str> {
    args.iter()
        .map(String::as_str)
        .filter(|a| !a.starts_with('-') && !is_json_arg(a))
        .collect()
}

/// The collection of `collections` that holds the entry `args` names for `verb`. An entry key is
/// unique in the repository, so a word of `args` that is the key of an entry file of one
/// collection decides. Otherwise the first word is read as `show` reads it (a key, or a fragment of
/// a key or a title: [`read::resolve`]), and the one collection where it fits one entry decides.
/// A tie inside any collection is refused with that collection's candidates, and no fit or a fit in
/// several collections is a refusal that names the command per collection.
fn entry_home<'a>(
    root: &Path,
    key: &str,
    collections: &'a [Address],
    verb: &str,
    args: &[String],
) -> Result<(&'a Address, String), String> {
    let all: Vec<&Address> = collections.iter().collect();
    let words = words(args);
    let by_key: Vec<&Address> = collections
        .iter()
        .filter(|a| {
            words.iter().any(|w| {
                names::plain_name(w).is_ok() && root.join(a.dir()).join(format!("{w}.md")).is_file()
            })
        })
        .collect();
    match by_key.as_slice() {
        [one] => return Ok((one, format!("the entry is in {one}"))),
        [] => {}
        many => {
            return Err(name_one(
                &format!(
                    "the entries this call names are in {} collections of box `{key}`",
                    many.len()
                ),
                many,
                verb,
            ))
        }
    }
    let Some(wanted) = words.first() else {
        return Err(name_one(
            &format!("`{verb}` names an entry, and box `{key}` holds several collections"),
            &all,
            verb,
        ));
    };
    // Per collection, as `show` reads the word: no fit, one entry, or a tie of several. A tie in
    // any collection refuses, whatever the others hold: a write never guesses its entry.
    let mut fits: Vec<&Address> = Vec::new();
    for a in collections {
        let Ok(loaded) = load_collection_lenient(root, &a.to_string()) else {
            continue;
        };
        let rows = read::rows(&loaded);
        match read::matching_pool(&rows, wanted) {
            None => {}
            Some(pool) if pool.len() == 1 => fits.push(a),
            Some(_) => {
                let why = read::resolve(&rows, wanted, &a.to_string())
                    .err()
                    .unwrap_or_default();
                return Err(format!(
                    "in {a}: {why}; name the entry by its key: codescout box {a} {verb} <key>"
                ));
            }
        }
    }
    match fits.as_slice() {
        [one] => Ok((one, format!("{wanted:?} is an entry of {one}"))),
        [] => Err(name_one(
            &format!("no collection of box `{key}` holds an entry {wanted:?}"),
            &all,
            // A decision that `supersede` replaces may live in another box: the new one is
            // filed in the collection named.
            if verb == "supersede" { verb } else { "list" },
        )),
        many => Err(name_one(
            &format!(
                "{wanted:?} fits an entry in {} collections of box `{key}`",
                many.len()
            ),
            many,
            verb,
        )),
    }
}

/// The one collection of `collections` that has the own verb `verb`, or the refusal that names it
/// per collection that has it (or, when none has it, every collection's open view).
fn verb_home<'a>(
    root: &Path,
    key: &str,
    collections: &'a [Address],
    verb: &str,
) -> Result<&'a Address, String> {
    let has: Vec<&Address> = collections
        .iter()
        .filter(|a| names::script(root, Some(a), verb).is_some())
        .collect();
    match has.as_slice() {
        [one] => Ok(one),
        [] => {
            // A natural verb is rewritten for a call that names one collection, so a box key of
            // several names the collections whose types have it.
            let typed: Vec<&Address> = collections
                .iter()
                .filter(|a| names::natural_verbs(root, a).contains_key(verb))
                .collect();
            if !typed.is_empty() {
                return Err(name_one(
                    &format!("box `{key}` holds several collections, and `{verb}` runs in one"),
                    &typed,
                    &format!("{verb} <entry>"),
                ));
            }
            Err(format!(
                "no collection of box `{key}` has the verb `{verb}`; open one to see its verbs: {}",
                collections
                    .iter()
                    .map(|a| format!("codescout box {a}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        }
        many => Err(name_one(
            &format!(
                "{} collections of box `{key}` have the verb `{verb}`",
                many.len()
            ),
            many,
            verb,
        )),
    }
}

/// Where `verb` with `args` on the box `key` goes: an entry verb to the collection that holds the
/// entry, an own verb to the collection that has it; `end` needs a collection and is refused. A
/// read over every collection is not routed here ([`reads_over`]).
pub(super) fn route(
    root: &Path,
    key: &str,
    collections: &[Address],
    verb: &str,
    args: &[String],
    json: bool,
) -> Routed {
    if collections.is_empty() {
        return Routed::Done(not_done(json, &empty_box(key)));
    }
    let all: Vec<&Address> = collections.iter().collect();
    let found = match verb {
        "end" => Err(name_one(
            &format!(
                "box `{key}` holds {} collections, and `end` ends one",
                collections.len()
            ),
            &all,
            "end",
        )),
        "add" => Err(name_one(
            &format!("box `{key}` holds several collections; `add` files by its kind"),
            &all,
            "add",
        )),
        v if ENTRY_VERBS.contains(&v) => entry_home(root, key, collections, v, args),
        v => verb_home(root, key, collections, v)
            .map(|a| (a, format!("the verb `{v}` is the verb of {a}"))),
    };
    match found {
        Ok((address, why)) => Routed::To(address.clone(), why),
        Err(why) => Routed::Done(not_done(json, &why)),
    }
}

/// Whether `verb` on a box key reads every collection instead of being routed: `list`, `find` and
/// `check`, and `decisions` and `timeline` when no word of `args` names an entry.
pub(super) fn reads_over(verb: &str, args: &[String]) -> bool {
    match verb {
        "list" | "find" | "check" | "graph" => true,
        "decisions" => true,
        "timeline" => !args
            .iter()
            .any(|a| a == "--entry" || a.starts_with("--entry=")),
        _ => false,
    }
}

/// `run` for each of `collections`, as one answer. Text: every line of a collection's answer starts
/// with its address. JSON: `{"shown": true, "box": <key>, "collections": [<address> and that
/// collection's object]}`. The code is the highest of the codes, so a finding or a refusal of one
/// collection is not hidden by the others.
pub(super) fn over_each(
    key: &str,
    collections: &[Address],
    json: bool,
    mut run: impl FnMut(&Address) -> Result<Outcome>,
) -> Outcome {
    if collections.is_empty() {
        return not_done(json, &empty_box(key));
    }
    let mut code = 0;
    let mut text = String::new();
    let mut items: Vec<Value> = Vec::new();
    for address in collections {
        let out = run(address).unwrap_or_else(|e| super::not_shown(json, &super::one_line(&e)));
        code = code.max(out.code);
        if json {
            let mut item = match serde_json::from_str::<Value>(out.stdout.trim()) {
                Ok(Value::Object(map)) => Value::Object(map),
                _ => json!({"output": out.stdout}),
            };
            item["address"] = json!(address.to_string());
            items.push(item);
        } else {
            for line in out.stdout.lines() {
                text.push_str(&format!("{address}  {line}\n"));
            }
        }
    }
    let stdout = if json {
        format!(
            "{}\n",
            json!({"shown": true, "box": key, "collections": items})
        )
    } else {
        text
    };
    Outcome { code, stdout }
}

/// The lines `help` adds for the box `key`: one per collection, with its kinds.
pub(super) fn help_lines(root: &Path, key: &str, collections: &[Address]) -> String {
    if collections.is_empty() {
        return format!("{}\n", empty_box(key));
    }
    let mut text = format!(
        "box {key} holds {} collections; a verb on the box runs over them, or in the one that holds its entry or its kind:\n",
        collections.len()
    );
    for a in collections {
        let kinds = match load_collection_lenient(root, &a.to_string()) {
            Ok(loaded) if !loaded.schema().entry_kinds.is_empty() => {
                format!("kinds {}", loaded.schema().entry_kinds.join(", "))
            }
            Ok(_) => "no kinds".to_string(),
            Err(e) => format!("cannot be loaded: {}", read::clipped(&e.to_string())),
        };
        text.push_str(&format!("  codescout box {a}  {kinds}\n"));
    }
    text
}

/// The text of `help` on the box `key`: the card and one line per collection with its kinds; a
/// core verb's usage; a script verb's docstring from the one collection that has it, or what the
/// collections have when none or several do.
pub(super) fn help_text(
    root: &Path,
    key: &str,
    collections: &[Address],
    verb: Option<&str>,
) -> Result<String> {
    match verb {
        None => Ok(format!(
            "{}{}",
            super::core::CARD,
            help_lines(root, key, collections)
        )),
        Some(v) if super::core::is_core(v) => super::core::help_text(root, None, Some(v)),
        Some(v) => match verb_home(root, key, collections, v) {
            Ok(address) => super::core::help_text(root, Some(&address.to_string()), Some(v)),
            Err(why) => Ok(format!("{why}\n")),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::lifecycle::testkit::k;

    fn a(b: &str, c: &str) -> Address {
        Address {
            box_key: k(b),
            collection: crate::librarian::lifecycle::address::CollectionPath::single(k(c)),
        }
    }

    const LEDGER: &str = "---\ntitle: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\n";

    fn checkout() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        for (rel, text) in [
            ("docs/boxes/q/one/readme.md", LEDGER.to_string()),
            ("docs/boxes/q/two/readme.md", LEDGER.to_string()),
            (
                "docs/boxes/q/one/2026-11-20-alpha.md",
                "---\nentry_kind: f\ntitle: Alpha thing\nstatus: open\nstatus_since: 2026-11-20\ncreated: 2026-11-20\n---\n".to_string(),
            ),
            (
                "docs/boxes/q/two/2026-11-21-beta.md",
                "---\nentry_kind: f\ntitle: Beta thing\nstatus: open\nstatus_since: 2026-11-21\ncreated: 2026-11-21\n---\n".to_string(),
            ),
        ] {
            let path = d.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        d
    }

    fn strings(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn an_entry_verb_goes_to_the_collection_that_holds_the_entry() {
        let d = checkout();
        let cols = [a("q", "one"), a("q", "two")];
        for (args, home) in [
            (&["2026-11-21-beta"][..], "q/two"),
            (&["2026-11-20-alpha", "--full"][..], "q/one"),
            // A fragment of a title fits one entry of one collection.
            (&["beta"][..], "q/two"),
        ] {
            match route(d.path(), "q", &cols, "show", &strings(args), false) {
                Routed::To(address, _) => assert_eq!(address.to_string(), home, "{args:?}"),
                Routed::Done(out) => panic!("{args:?}: {out:?}"),
            }
        }
        // A fragment that fits an entry of each is a refusal naming both commands.
        let Routed::Done(out) = route(d.path(), "q", &cols, "show", &strings(&["thing"]), false)
        else {
            panic!("a tie must not be routed");
        };
        assert_eq!(out.code, 2);
        assert!(
            out.stdout.contains("codescout box q/one show")
                && out.stdout.contains("codescout box q/two show"),
            "{out:?}"
        );
        // A name no collection holds names every collection's list.
        let Routed::Done(out) = route(d.path(), "q", &cols, "close", &strings(&["nope"]), false)
        else {
            panic!("a miss must not be routed");
        };
        assert!(
            out.stdout.contains("codescout box q/one list")
                && out.stdout.contains("codescout box q/two list"),
            "{out:?}"
        );
    }

    // mutation: count a collection where the fragment ties as no fit (the old `resolve(..).is_ok()`).
    #[test]
    fn a_tie_inside_one_collection_refuses_even_when_another_collection_fits_one() {
        let d = checkout();
        // `one` holds two live entries that fit `cache`, `two` holds one.
        for (rel, title) in [
            ("docs/boxes/q/one/2026-11-22-cache-a.md", "Cache a"),
            ("docs/boxes/q/one/2026-11-22-cache-b.md", "Cache b"),
            ("docs/boxes/q/two/2026-11-22-cache-c.md", "Cache c"),
        ] {
            std::fs::write(
                d.path().join(rel),
                format!("---\nentry_kind: f\ntitle: {title}\nstatus: open\nstatus_since: 2026-11-22\ncreated: 2026-11-22\n---\n"),
            )
            .unwrap();
        }
        let cols = [a("q", "one"), a("q", "two")];
        let Routed::Done(out) = route(
            d.path(),
            "q",
            &cols,
            "close",
            &strings(&["cache", "done"]),
            false,
        ) else {
            panic!("a tie in one collection must not be routed to another");
        };
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.contains("q/one")
                && out.stdout.contains("2026-11-22-cache-a")
                && out.stdout.contains("2026-11-22-cache-b"),
            "the tied collection and its candidates are named: {out:?}"
        );
        // The control: a key decides, wherever the tie is.
        match route(
            d.path(),
            "q",
            &cols,
            "close",
            &strings(&["2026-11-22-cache-c", "done"]),
            false,
        ) {
            Routed::To(address, _) => assert_eq!(address.to_string(), "q/two"),
            Routed::Done(out) => panic!("{out:?}"),
        }
    }

    #[test]
    fn end_on_a_box_of_several_collections_names_each() {
        let d = checkout();
        let cols = [a("q", "one"), a("q", "two")];
        let Routed::Done(out) = route(d.path(), "q", &cols, "end", &[], false) else {
            panic!("end must not be routed");
        };
        assert_eq!(out.code, 2);
        assert!(
            out.stdout.contains("codescout box q/one end")
                && out.stdout.contains("codescout box q/two end"),
            "{out:?}"
        );
    }

    #[test]
    fn an_own_verb_runs_in_the_one_collection_that_has_it_and_two_refuse() {
        let d = checkout();
        let cols = [a("q", "one"), a("q", "two")];
        let boxes = d.path().join("docs/boxes/q");
        for c in ["one", "two"] {
            std::fs::create_dir_all(boxes.join(c).join("scripts")).unwrap();
        }
        std::fs::write(boxes.join("one/scripts/file.py"), "\"\"\"File.\"\"\"\n").unwrap();
        match route(d.path(), "q", &cols, "file", &[], false) {
            Routed::To(address, _) => assert_eq!(address.to_string(), "q/one"),
            Routed::Done(out) => panic!("{out:?}"),
        }
        std::fs::write(boxes.join("two/scripts/file.py"), "\"\"\"File.\"\"\"\n").unwrap();
        let Routed::Done(out) = route(d.path(), "q", &cols, "file", &[], false) else {
            panic!("two collections with the verb must refuse");
        };
        assert!(
            out.stdout.contains("codescout box q/one file")
                && out.stdout.contains("codescout box q/two file"),
            "{out:?}"
        );
    }

    #[test]
    fn over_each_names_the_address_on_every_line_and_keeps_the_highest_code() {
        let cols = [a("q", "one"), a("q", "two")];
        let out = over_each("q", &cols, false, |address| {
            Ok(Outcome {
                code: if address.collection.leaf().as_str() == "two" {
                    1
                } else {
                    0
                },
                stdout: format!("row of {address}\nfooter\n"),
            })
        });
        assert_eq!(out.code, 1);
        assert_eq!(
            out.stdout,
            "q/one  row of q/one\nq/one  footer\nq/two  row of q/two\nq/two  footer\n"
        );
        let out = over_each("q", &cols, true, |_| {
            Ok(Outcome {
                code: 0,
                stdout: "{\"shown\":true,\"n\":1}\n".to_string(),
            })
        });
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(v["box"], "q");
        assert_eq!(v["collections"][1]["address"], "q/two");
        assert_eq!(v["collections"][1]["n"], 1);
    }
}
