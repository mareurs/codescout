//! The core verbs on the key of a box of several collections (or of none): `codescout box
//! <box> <verb>`.
//!
//! A box of one collection never reaches this module: [`names::aim`] hands that collection to the
//! path of a collection. Here, `list`, `find`, `check`, `decisions` and `timeline` (with no entry
//! named) run over every collection, each row naming its address; the entry verbs find the entry
//! they name in one collection of the box and run there; an own verb runs in the one collection
//! that has it; `end` needs a collection. `add` is routed by its kind in [`write::add`]. Every
//! refusal to choose names the command for each collection, so the next call is one copy away.
//!
//! An entry verb also reads an entry written with its address (`<collection>/<entry>`,
//! `<box>/<collection>/<entry>`, `<box>/<entry>`), on a box key and on the key of one collection
//! alike: [`aimed`] removes the address, so the verb gets the entry as it reads it. When the entry is
//! in another collection than the key names, `show` answers from there inside the same box; any other
//! verb, and any other box, is refused with the command to run.

use std::path::Path;

use anyhow::Result;
use serde_json::{json, Value};

use super::write::is_json_arg;
use super::{names, not_done, read, Outcome};
use crate::librarian::identity::key::Key;
use crate::librarian::lifecycle::address::Address;
use crate::librarian::lifecycle::box_folder::collection_addresses;
use crate::librarian::lifecycle::collection::{load_collection_lenient, resolve};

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

/// Whether `arg` can name an entry: not a flag, not the JSON slot.
fn is_word(arg: &str) -> bool {
    !arg.starts_with('-') && !is_json_arg(arg)
}

/// The value of each `--entry` in `args`, with the index of the argument that holds it. It is the one
/// place where `timeline` names an entry.
fn entry_values(args: &[String]) -> Vec<(usize, &str)> {
    args.iter()
        .enumerate()
        .filter_map(|(i, arg)| match arg.strip_prefix("--entry=") {
            Some(value) => Some((i, value)),
            None => (i > 0 && args[i - 1] == "--entry" && is_word(arg)).then_some((i, arg)),
        })
        .collect()
}

/// How many of `args` the flag at `args[i]` takes with it for `verb`, itself included. `--text` is read
/// as [`super::write::text_arg_for`] reads it: a field and a source, or the text alone. A `--rel` is
/// read as `parse_rel_cli_arg` reads it: `R=K`, or `R K`.
fn flag_width(verb: &str, args: &[String], i: usize) -> usize {
    let is_value = |a: &String| !a.starts_with("--") && !is_json_arg(a);
    match args[i].as_str() {
        flag if flag.contains('=') => 1,
        "--full" | "--hidden" | "--force" | "--encoded" | "--json" => 1,
        "--text" | "--rel" | "--unrel" if args.get(i + 2).is_some_and(is_value) => {
            // `--rel R=K` holds the target already.
            match args[i] != "--text" && args[i + 1].contains('=') {
                true => 2,
                false => 3,
            }
        }
        // `show` ignores a flag that it does not have, and shows the word that follows.
        flag if verb == "show" && flag != "--section" => 1,
        _ => 2,
    }
}

/// The arguments that stand where `verb` reads an entry, with their index: every name of
/// `supersede`, the `--entry` of `timeline`, and for another verb the first word that belongs to no
/// flag. A reason, a text or a title is none of them, so it neither chooses the collection nor is
/// changed by [`aimed`].
fn entry_slots<'a>(verb: &str, args: &'a [String]) -> Vec<(usize, &'a str)> {
    match verb {
        "timeline" => return entry_values(args),
        // It takes no entry, and ignores a word.
        "decisions" => return Vec::new(),
        _ => {}
    }
    let mut slots = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i].starts_with("--") {
            i += flag_width(verb, args, i);
            continue;
        }
        if is_word(&args[i]) {
            slots.push((i, args[i].as_str()));
            if verb != "supersede" {
                break;
            }
        }
        i += 1;
    }
    slots
}

/// `word` split before its last `/`, when what stands in front reads as an address.
fn split_address(word: &str) -> Option<(Vec<Key>, &str)> {
    let (head, entry) = word.rsplit_once('/')?;
    let scope: Vec<Key> = head
        .split('/')
        .map(Key::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    (!entry.trim().is_empty()).then_some((scope, entry))
}

/// The entry in `word` when the address in front of it names the collection `a`: its last keys, its
/// whole address, or the box or group it lies in.
fn entry_under<'w>(a: &Address, word: &'w str) -> Option<&'w str> {
    let (scope, entry) = split_address(word)?;
    (a.ends_with(&scope) || a.is_within(&scope)).then_some(entry)
}

/// Whether `word` is the key of an entry file of the collection `a`.
fn is_entry_file(root: &Path, a: &Address, word: &str) -> bool {
    names::plain_name(word).is_ok() && root.join(a.dir()).join(format!("{word}.md")).is_file()
}

/// Whether `word` names an entry of the collection `a` as `show` reads it: a key, or a fragment of a
/// key or a title. An entry file that cannot be read counts by its key.
fn holds(root: &Path, a: &Address, word: &str) -> bool {
    is_entry_file(root, a, word)
        || load_collection_lenient(root, &a.to_string())
            .is_ok_and(|loaded| read::matching_pool(&read::rows(&loaded), word).is_some())
}

/// The collections that `typed`, the address in front of an entry, names: one, or those of a box or a
/// group. None when it names nothing.
fn named_by(root: &Path, typed: &str) -> Vec<Address> {
    match names::aim(root, typed) {
        names::Aim::Collection(target) => resolve(root, &target).into_iter().collect(),
        names::Aim::Box { collections, .. } => collections,
    }
}

/// The collections that hold `word` as it stands when its `/` is in the title of an entry and not
/// behind an address. None when a collection that the address names holds the entry.
pub(super) fn titled(root: &Path, word: &str) -> Vec<Address> {
    let Some((typed, entry)) = word.rsplit_once('/') else {
        return Vec::new();
    };
    if named_by(root, typed).iter().any(|a| holds(root, a, entry)) {
        return Vec::new();
    }
    let mut all = collection_addresses(root);
    all.retain(|a| holds(root, a, word));
    all
}

/// The collection of `collections` that holds the entry `args` names for `verb`. An entry key is
/// unique in the repository, so an entry of the call ([`entry_slots`]) that is the key of an entry file
/// of one collection decides. Otherwise the first of them is read as `show` reads it (a key, or a fragment of
/// a key or a title: [`read::resolve`]), and the one collection where it fits one entry decides.
/// An address in front of the word limits it to the collections that the address names.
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
    let slots = entry_slots(verb, args);
    let by_key: Vec<&Address> = collections
        .iter()
        .filter(|a| {
            slots
                .iter()
                .any(|(_, w)| is_entry_file(root, a, entry_under(a, w).unwrap_or(w)))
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
    let Some((_, wanted)) = slots.first() else {
        return Err(name_one(
            &format!("`{verb}` names an entry, and box `{key}` holds several collections"),
            &all,
            verb,
        ));
    };
    // Per collection, as `show` reads the word: no fit, one entry, or a tie of several. A tie in
    // any collection refuses, whatever the others hold: a write never guesses its entry.
    let fits_in = |among: &[&'a Address], addressed: bool| -> Result<Vec<&'a Address>, String> {
        let mut fits: Vec<&'a Address> = Vec::new();
        for a in among {
            let Ok(loaded) = load_collection_lenient(root, &a.to_string()) else {
                continue;
            };
            let rows = read::rows(&loaded);
            let word = match addressed {
                true => entry_under(a, wanted).unwrap_or(wanted),
                false => wanted,
            };
            match read::matching_pool(&rows, word) {
                None => {}
                Some(pool) if pool.len() == 1 => fits.push(a),
                Some(_) => {
                    let why = read::resolve(&rows, word, &a.to_string())
                        .err()
                        .unwrap_or_default();
                    return Err(format!(
                        "in {a}: {why}; name the entry by its key: codescout box {a} {verb} <key>"
                    ));
                }
            }
        }
        Ok(fits)
    };
    // The address in front of the word is read first; a title can hold a `/`, so a word that fits no
    // entry that way is then read as it stands.
    let named: Vec<&Address> = collections
        .iter()
        .filter(|a| entry_under(a, wanted).is_some())
        .collect();
    let mut fits = fits_in(&named, true)?;
    if fits.is_empty() {
        fits = fits_in(&all, false)?;
    }
    if fits.is_empty() && named.is_empty() {
        if let Some(why) = elsewhere(root, key, collections, verb, wanted) {
            return Err(why);
        }
    }
    match fits.as_slice() {
        [one] => Ok((one, format!("{wanted:?} is an entry of {one}"))),
        [] => Err(name_one(
            &format!("no collection of box `{key}` holds an entry {wanted:?}"),
            if named.is_empty() { &all } else { &named },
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

/// The end of a refusal that names the collection of the entry: the command to run there.
fn its_own(home: &Address, verb: &str, entry: &str) -> String {
    let entry = super::promote::quoted(entry);
    let flag = match verb {
        "timeline" => "--entry ",
        _ => "",
    };
    format!("name its own: codescout box {home} {verb} {flag}{entry}")
}

/// The refusal of `word`, which no entry of the box `key` fits, when the address in front of it names
/// a collection of the repository that is none of `collections`: with the command for that
/// collection. `None` for `supersede`, which may replace a decision of another box.
fn elsewhere(
    root: &Path,
    key: &str,
    collections: &[Address],
    verb: &str,
    word: &str,
) -> Option<String> {
    if verb == "supersede" {
        return None;
    }
    split_address(word)?;
    let (typed, entry) = word.rsplit_once('/')?;
    let home = resolve(root, typed).ok()?;
    (!collections.contains(&home)).then(|| {
        let own = its_own(&home, verb, entry);
        format!("`{typed}` is not a collection of box `{key}`; {own}")
    })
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

/// A verb at one collection, ready to run.
#[derive(Debug)]
pub(super) struct Aimed {
    /// The target that names the collection.
    pub(super) target: String,
    /// The arguments of the verb, with no address in front of an entry.
    pub(super) args: Vec<String>,
    /// The one line that says how the call was read, when it was not run as typed.
    pub(super) note: Option<String>,
}

/// `verb` with `args` at the collection that `aim` names or that [`route`] finds in the box, and the
/// arguments as that collection's verb reads them. The error is the refusal to choose.
pub(super) fn aimed(
    root: &Path,
    aim: names::Aim,
    verb: &str,
    args: &[String],
    json: bool,
) -> Result<Aimed, Outcome> {
    let ran_in = |address: Address, why: String| {
        let target = address.to_string();
        let note = format!("ran in {target}: {why}");
        (target, Some(address), Some(note))
    };
    let (target, address, routed) = match aim {
        names::Aim::Collection(target) => {
            let address = resolve(root, &target).ok();
            let other = address
                .as_ref()
                .and_then(|a| of_another_collection(root, a, verb, args));
            match other {
                None => (target, address, None),
                Some(Ok((home, why))) => ran_in(home, why),
                Some(Err(why)) => return Err(not_done(json, &why)),
            }
        }
        names::Aim::Box { key, collections } => {
            match route(root, &key, &collections, verb, args, json) {
                Routed::To(address, why) => ran_in(address, why),
                Routed::Done(out) => return Err(out),
            }
        }
    };
    let (args, read) = match address {
        Some(a) if ENTRY_VERBS.contains(&verb) => without_address(root, &a, verb, args),
        _ => (args.to_vec(), None),
    };
    Ok(Aimed {
        target,
        args,
        note: routed.or(read),
    })
}

/// Where an entry verb on the key of the one collection `a` goes when its entry is written with an
/// address and `a` holds no such entry: `<box>/<entry>` and `<collection>/<entry>` are looked up as on
/// the key that the address names ([`entry_home`]). `show` goes to the sibling of `a` that holds the
/// entry. Any other verb, and an entry of another box, is the refusal with the command to run.
/// `None` leaves the call at `a`: a title can hold a `/`, so a word that fits an entry of `a` as it
/// stands is no such address, and `supersede` may replace a decision of any collection.
fn of_another_collection(
    root: &Path,
    a: &Address,
    verb: &str,
    args: &[String],
) -> Option<Result<(Address, String), String>> {
    if !ENTRY_VERBS.contains(&verb) || verb == "supersede" {
        return None;
    }
    // `timeline` reads its last `--entry`; any other verb here has one entry.
    let slots = entry_slots(verb, args);
    let (_, word) = slots.last()?;
    let (typed, entry) = word.rsplit_once('/')?;
    // Whether the address names `a` too, as that of its box does.
    let names_a = entry_under(a, word).is_some();
    if (names_a && holds(root, a, entry)) || holds(root, a, word) {
        return None;
    }
    // The verb says why `a` cannot be loaded.
    load_collection_lenient(root, &a.to_string()).ok()?;
    let scope = named_by(root, typed);
    if scope.is_empty() {
        return None;
    }
    let refused = |home: &Address| {
        let own = its_own(home, verb, entry);
        match names_a {
            true => format!("`{word}` is an entry of {home}, not of `{a}`; {own}"),
            false => format!("`{typed}` is not `{a}`; {own}"),
        }
    };
    let call = match verb {
        "timeline" => format!("--entry={word}"),
        _ => word.to_string(),
    };
    Some(match entry_home(root, typed, &scope, verb, &[call]) {
        Ok((home, why)) if verb == "show" && home.box_key == a.box_key => Ok((home.clone(), why)),
        Ok((home, _)) => Err(refused(home)),
        // The address holds no such entry, and a title elsewhere has the words: `a` says that it has
        // none, or it is the root ledger of a `show` without a box key, which then finds the title.
        Err(_) if !titled(root, word).is_empty() => return None,
        Err(why) => match scope.as_slice() {
            [_] if names_a => return None,
            [home] => Err(refused(home)),
            _ => Err(why),
        },
    })
}

/// The entry in `word`, which `supersede` names, when the address in front of it names a collection
/// of any box that has the entry file.
fn superseded_elsewhere<'w>(root: &Path, word: &'w str) -> Option<&'w str> {
    split_address(word)?;
    let (typed, entry) = word.rsplit_once('/')?;
    let home = resolve(root, typed).ok()?;
    is_entry_file(root, &home, entry).then_some(entry)
}

/// `args` with the address removed in front of each entry that `verb` names ([`entry_slots`]) in the
/// collection `a`, and the note that says so; `args` as they are and no note when none has one.
fn without_address(
    root: &Path,
    a: &Address,
    verb: &str,
    args: &[String],
) -> (Vec<String>, Option<String>) {
    let mut bare = args.to_vec();
    let mut said: Vec<String> = Vec::new();
    for (i, word) in entry_slots(verb, args) {
        let found = entry_under(a, word).or_else(|| match verb {
            "supersede" => superseded_elsewhere(root, word),
            _ => None,
        });
        if let Some(entry) = found {
            // The word ends its argument: `--entry=<word>` keeps its flag.
            let flag = args[i].strip_suffix(word).unwrap_or_default();
            bare[i] = format!("{flag}{entry}");
            said.push(format!("read `{word}` as the entry `{entry}`"));
        }
    }
    let note = (!said.is_empty()).then(|| said.join("; "));
    (bare, note)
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

    // mutation: let an address name a collection of another box, or hide which command is right.
    #[test]
    fn an_address_of_another_collection_is_refused_with_its_own_command() {
        let d = checkout();
        let cols = [a("q", "one"), a("q", "two")];
        let other = d.path().join("docs/boxes/r/three");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("readme.md"), LEDGER).unwrap();
        for (entry, wants) in [
            (
                "three/2026-11-21-beta",
                &["`three` is not a collection of box `q`; name its own: codescout box r/three show 2026-11-21-beta\n"][..],
            ),
            // The entry is in `two`, and the address says `one`: only `one` is named.
            (
                "one/2026-11-21-beta",
                &["holds an entry \"one/2026-11-21-beta\"; name the collection: codescout box q/one list\n"][..],
            ),
            // No collection has this name: both are named.
            (
                "nope/2026-11-21-beta",
                &["codescout box q/one list", "codescout box q/two list"][..],
            ),
        ] {
            let Routed::Done(out) = route(d.path(), "q", &cols, "show", &strings(&[entry]), false)
            else {
                panic!("{entry} must not be routed");
            };
            assert_eq!(out.code, 2, "{out:?}");
            for want in wants {
                assert!(out.stdout.contains(want), "{out:?}");
            }
        }
    }

    // mutation: read the address alone, so a title that holds a `/` is lost, or read the text first.
    #[test]
    fn a_slash_in_a_title_is_no_address_unless_an_entry_fits_what_follows() {
        let d = checkout();
        let titled = |name: &str, title: &str| {
            std::fs::write(
                d.path().join(format!("docs/boxes/q/one/{name}.md")),
                format!("---\nentry_kind: f\ntitle: {title}\nstatus: open\nstatus_since: 2026-11-22\ncreated: 2026-11-22\n---\n"),
            )
            .unwrap();
        };
        titled("2026-11-22-split", "The two/halves of a call");
        titled("2026-11-23-rival", "The two/beta of a call");
        let aim = || names::Aim::Box {
            key: "q".to_string(),
            collections: vec![a("q", "one"), a("q", "two")],
        };
        for (typed, target, entry) in [
            ("two/halves", "q/one", "two/halves"),
            ("two/beta", "q/two", "beta"),
        ] {
            let got = aimed(d.path(), aim(), "show", &strings(&[typed]), false).unwrap();
            assert_eq!((got.target.as_str(), got.args), (target, strings(&[entry])));
        }
        // On the key of the collection its own title is read first.
        for typed in ["two/halves", "two/beta"] {
            let one = names::Aim::Collection("q/one".to_string());
            let got = aimed(d.path(), one, "show", &strings(&[typed]), false).unwrap();
            assert_eq!((got.args, got.note), (strings(&[typed]), None));
        }
    }

    // mutation: refuse the address on the key of a box only.
    #[test]
    fn an_address_of_another_collection_is_refused_on_the_key_of_one_collection_too() {
        let d = checkout();
        let one = |verb: &str, args: &[&str]| {
            let aim = names::Aim::Collection("q/one".to_string());
            aimed(d.path(), aim, verb, &strings(args), false)
        };
        for typed in ["two/2026-11-21-beta", "q/two/2026-11-21-beta"] {
            let out = one("close", &[typed, "done"]).unwrap_err();
            let own = "is not `q/one`; name its own: codescout box q/two close 2026-11-21-beta\n";
            assert!(out.stdout.contains(own), "{out:?}");
        }
        let out = one("timeline", &["--entry", "two/2026-11-21-beta"]).unwrap_err();
        let own = "codescout box q/two timeline --entry 2026-11-21-beta\n";
        assert!(out.stdout.contains(own), "{out:?}");
        // `decisions` takes no entry, so it ignores the word as before.
        let got = one("decisions", &["two/2026-11-21-beta"]).unwrap();
        assert_eq!(got.args, strings(&["two/2026-11-21-beta"]));
    }

    // mutation: read `<box>/<entry>` as an entry of the collection of the key only, let a write
    // change the entry of the sibling, or answer from another box.
    // docs/boxes/runtime/residuals/2026-12-30-two-box-show-address-forms-are-refused-when-the-entry-sits.md
    #[test]
    fn show_on_one_collection_answers_an_address_of_its_box_from_the_sibling_that_holds_it() {
        let d = checkout();
        let third = d.path().join("docs/boxes/r/three");
        std::fs::create_dir_all(&third).unwrap();
        std::fs::write(third.join("readme.md"), LEDGER).unwrap();
        std::fs::copy(
            d.path().join("docs/boxes/q/two/2026-11-21-beta.md"),
            third.join("2026-11-25-far.md"),
        )
        .unwrap();
        let one = |verb: &str, args: &[&str]| {
            let aim = names::Aim::Collection("q/one".to_string());
            aimed(d.path(), aim, verb, &strings(args), false)
        };
        for typed in ["q/2026-11-21-beta", "q/beta", "two/beta", "q/two/beta"] {
            let got = one("show", &[typed, "--full"]).unwrap();
            let entry = typed.rsplit('/').next().unwrap();
            assert_eq!(
                (got.target.as_str(), got.args),
                ("q/two", strings(&[entry, "--full"]))
            );
            let note = got.note.unwrap();
            assert!(note.starts_with("ran in q/two: "), "{typed}: {note}");
        }
        // An entry of the collection stays there, also when a sibling has one that fits.
        for entry in ["2026-11-20-alpha", "thing"] {
            let got = one("show", &[&format!("q/{entry}")]).unwrap();
            assert_eq!(
                (got.target.as_str(), got.args),
                ("q/one", strings(&[entry]))
            );
        }
        // `timeline` reads the last one, whatever the others name.
        let both = |last: &str| {
            one(
                "timeline",
                &["--entry", "q/2026-11-21-beta", "--entry", last],
            )
        };
        assert_eq!(both("alpha").unwrap().target, "q/one");
        let out = both("q/nope").unwrap_err();
        assert!(out.stdout.contains("holds an entry \"q/nope\""), "{out:?}");
        // A write, or another verb than `show`, names the command.
        for (verb, args, command) in [
            (
                "close",
                &["q/2026-11-21-beta", "done"][..],
                "close 2026-11-21-beta",
            ),
            (
                "timeline",
                &["--entry", "q/2026-11-21-beta"],
                "timeline --entry 2026-11-21-beta",
            ),
        ] {
            let out = one(verb, args).unwrap_err();
            let own = format!("name its own: codescout box q/two {command}\n");
            assert!(
                out.code == 2 && out.stdout.contains(&own),
                "{verb}: {out:?}"
            );
        }
        // Another box is named and not read, as on the key of the box.
        let out = one("show", &["r/three/2026-11-25-far"]).unwrap_err();
        let own = "is not `q/one`; name its own: codescout box r/three show 2026-11-25-far\n";
        assert!(out.stdout.contains(own), "{out:?}");
        // No collection of the box holds it: each one that was searched is named.
        let out = one("show", &["q/nope"]).unwrap_err();
        for list in ["codescout box q/one list", "codescout box q/two list"] {
            assert!(out.stdout.contains(list), "{out:?}");
        }
        // `one` is also the name of a collection of the default box, which `one` alone names. The
        // collection of the key says that it has no such entry.
        let other = d.path().join("docs/boxes/runtime/one");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("readme.md"), LEDGER).unwrap();
        assert_eq!(one("show", &["one/nope"]).unwrap().target, "q/one");
        // A collection of the key that cannot be loaded says so; no sibling answers for it.
        std::fs::write(
            d.path().join("docs/boxes/q/one/readme.md"),
            "---\nx: [\n---\n",
        )
        .unwrap();
        assert_eq!(one("show", &["q/beta"]).unwrap().target, "q/one");
    }

    // mutation: take the first sibling that fits when several do.
    #[test]
    fn show_of_an_address_that_two_siblings_fit_names_both() {
        let d = checkout();
        let third = d.path().join("docs/boxes/q/three");
        std::fs::create_dir_all(&third).unwrap();
        std::fs::write(third.join("readme.md"), LEDGER).unwrap();
        std::fs::copy(
            d.path().join("docs/boxes/q/two/2026-11-21-beta.md"),
            third.join("2026-11-25-beta-too.md"),
        )
        .unwrap();
        let aim = names::Aim::Collection("q/one".to_string());
        let out = aimed(d.path(), aim, "show", &strings(&["q/beta"]), false).unwrap_err();
        for show in ["codescout box q/two show", "codescout box q/three show"] {
            assert!(out.stdout.contains(show), "{out:?}");
        }
    }

    // mutation: let the title of `one` win over the entry that the address names, or never read it.
    #[test]
    fn a_word_is_a_title_only_when_its_address_holds_no_such_entry() {
        let d = checkout();
        std::fs::write(
            d.path().join("docs/boxes/q/one/2026-11-22-split.md"),
            "---\nentry_kind: f\ntitle: The two/halves of the two/beta call\nstatus: open\nstatus_since: 2026-11-22\ncreated: 2026-11-22\n---\n",
        )
        .unwrap();
        for (typed, title) in [
            ("two/halves", true),
            // The address holds this one, and so does the title.
            ("two/beta", false),
            // Neither: the refusal of the address stays.
            ("two/nope", false),
        ] {
            let found = titled(d.path(), typed);
            assert_eq!(found == [a("q", "one")], title, "{typed}");
            assert!(title || found.is_empty(), "{typed}: {found:?}");
        }
        // An entry file that cannot be read is an entry of the address.
        std::fs::write(d.path().join("docs/boxes/q/two/halves.md"), "no entry\n").unwrap();
        assert!(titled(d.path(), "two/halves").is_empty());
    }

    // mutation: give a flag another width than the parser of its verb gives it.
    #[test]
    fn the_entry_slot_is_the_entry_that_the_parser_of_the_verb_reads() {
        for (verb, args) in [
            ("edit", &["--rel", "depends_on", "k", "ENTRY"][..]),
            ("edit", &["--unrel", "depends_on", "k", "ENTRY"]),
            ("edit", &["--rel", "depends_on=k", "ENTRY"]),
            ("edit", &["--rel=depends_on=k", "ENTRY"]),
            ("edit", &["--depends-on", "k", "ENTRY"]),
            ("edit", &["--old", "a", "--new", "b", "ENTRY"]),
            ("edit", &["--tag", "t", "--force", "ENTRY"]),
            ("edit", &["--status", "open", "--title", "T", "ENTRY"]),
            ("edit", &["--distinct-from", "k", "ENTRY"]),
            ("edit", &["--text", "body", "-", "ENTRY"]),
            ("edit", &["{\"title\":\"T\"}", "ENTRY"]),
            ("now", &["--text", "body", "-", "ENTRY"]),
            ("close", &["--text", "reason", "-", "ENTRY", "done"]),
            ("close", &["ENTRY", "done", "word"]),
            ("reaffirm", &["--anchor", "src/a.rs", "ENTRY"]),
            ("reaffirm", &["--text", "reason", "-", "ENTRY"]),
            (
                "supersede",
                &["--title", "T", "--text", "body", "-", "ENTRY"],
            ),
        ] {
            let args = strings(args);
            let parsed = super::super::write::entry_word(verb, &args);
            assert_eq!(parsed.as_deref(), Some("ENTRY"), "control: {verb} {args:?}");
            let slots = entry_slots(verb, &args);
            assert_eq!(slots[0].1, "ENTRY", "{verb} {args:?}");
        }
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
