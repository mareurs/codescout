//! Plain names, targets and verb discovery for `codescout box`.
//!
//! A verb name is a plain name, and a target is a plain name or an address `<box>/<collection>`:
//! each is checked before a path is built from it. A verb is a file
//! `docs/boxes/<box>/<collection>/scripts/<verb>.py` (the root box and its ledger `runtime`:
//! `docs/boxes/scripts/<verb>.py`; a whole box: `docs/boxes/<box>/scripts/<verb>.py`), and its state
//! is in `.codescout/box/state/<box>/<collection>/` (a whole box: `.codescout/box/state/<box>/.box/`).
//! Its name is the file stem and its description is the
//! first line of its module docstring, read as text: the binary never starts Python to list verbs.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::core;
use super::new::ROOT_LEDGER;
use crate::librarian::identity::key::Key;
use crate::librarian::lifecycle::address::Address;
use crate::librarian::lifecycle::box_folder::{box_keys, collection_addresses, has_readme};
use crate::librarian::lifecycle::collection::readme_schema;
use crate::librarian::lifecycle::layout::{BOXES_DIR, SCRIPTS_FOLDER};
use crate::librarian::lifecycle::schema::StatusClass;

/// The folder the box system keeps in a repository beside the box folders, repo-relative:
/// templates and the state of the verbs. `STATE_DIR`, `TEMPLATES_DIR` and `BATCH_DIR` are this
/// folder plus a name (a `const` cannot join `&str` constants, so each spells its literal; a unit
/// test pins that each is so derived).
pub const BOX_DIR: &str = ".codescout/box";
/// Where the root verbs live, repo-relative: the `scripts/` folder of `docs/boxes/`. The verbs of a
/// collection live in the `scripts/` folder of the collection ([`scripts_rel`]).
pub const SCRIPTS_DIR: &str = "docs/boxes/scripts";
/// Where every verb lived before it moved into the box folders, repo-relative.
pub const OLD_SCRIPTS_DIR: &str = ".codescout/box/scripts";
/// The names of the folders a tool writes and writes again when they are gone: Python's bytecode
/// and the caches of pytest, mypy and ruff. Which of them is a cache says [`is_tool_cache`].
pub const TOOL_CACHES: [&str; 4] = ["__pycache__", ".pytest_cache", ".mypy_cache", ".ruff_cache"];

/// Whether the folder `rel` (`/`-separated, at any depth) is a regenerable tool cache: its name is
/// one of [`TOOL_CACHES`] and git tracks no file below it (`tracked_below(rel)` says whether it
/// does; it is asked only for a folder of such a name). A cache holds no file worth keeping: the
/// old verb place does not count it, `migrate` does not move it and removes it with the old tree.
pub fn is_tool_cache(rel: &str, tracked_below: impl FnOnce(&str) -> bool) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    TOOL_CACHES.contains(&name) && !tracked_below(rel)
}
/// Where a box keeps its state, repo-relative.
pub const STATE_DIR: &str = ".codescout/box/state";

/// One verb of a box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verb {
    /// The file stem.
    pub name: String,
    /// The first line of the module docstring; empty when the file has none.
    pub description: String,
    /// The script file.
    pub path: PathBuf,
}

/// `s` when it is a plain name: not empty, no `/`, no `\`, no `..`, no leading `.`. The error is
/// the reason, ready for a `NOT SHOWN` or `NOT DONE` line.
pub fn plain_name(s: &str) -> Result<&str, String> {
    let bad = if s.is_empty() {
        "it is empty"
    } else if s.contains('/') || s.contains('\\') {
        "it holds a path separator"
    } else if s.contains("..") {
        "it holds `..`"
    } else if s.starts_with('.') {
        "it starts with `.`"
    } else if s.contains(':') {
        "it holds `:`"
    } else if s.contains('\0') {
        "it holds a NUL byte"
    } else {
        return Ok(s);
    };
    Err(format!(
        "{s:?} is not a plain name ({bad}); give a box key or verb name such as `frictions` or `file`"
    ))
}

/// `s` when it is a target that came from the command line: a plain name ([`plain_name`]), or an
/// address `<box>/<path>`, two or more plain names with a `/` between each. The error is the
/// reason, ready for a `NOT SHOWN` or `NOT DONE` line.
pub fn target_name(s: &str) -> Result<&str, String> {
    if s.split('/').all(|part| plain_name(part).is_ok()) {
        Ok(s)
    } else {
        Err(format!(
            "{s:?} is neither a plain name nor an address of plain names joined by `/`; give a \
             name such as `bugs` or an address such as `quality/bugs`"
        ))
    }
}

/// The folder that holds the verbs of the collection `address`, repo-relative:
/// `docs/boxes/<box>/<collection>/scripts`; `None` is the root box ([`SCRIPTS_DIR`]). The root
/// ledger's verbs are the root verbs ([`is_root_ledger`]), so it names the root folder too.
pub(super) fn scripts_rel(address: Option<&Address>) -> String {
    match address {
        Some(a) if !is_root_ledger(a) => format!("{}/{SCRIPTS_FOLDER}", a.dir()),
        _ => SCRIPTS_DIR.to_string(),
    }
}

/// [`scripts_rel`] under `root`.
pub(super) fn scripts_dir(root: &Path, address: Option<&Address>) -> PathBuf {
    root.join(scripts_rel(address))
}

/// Whether `address` is the root ledger [`ROOT_LEDGER`]. Its verbs are the root scripts.
pub(super) fn is_root_ledger(address: &Address) -> bool {
    *address == root_ledger_address()
}

/// The address of the root ledger: the root view lists its verbs whether the ledger exists or not.
pub(super) fn root_ledger_address() -> Address {
    match crate::librarian::lifecycle::address::parse_target(ROOT_LEDGER) {
        Ok(crate::librarian::lifecycle::address::Target::Address(address)) => address,
        _ => unreachable!("ROOT_LEDGER is an address of two plain names"),
    }
}

/// The folder the collection `address` keeps its state in, absolute:
/// `<root>/.codescout/box/state/<box>/<collection>`.
pub(super) fn state_dir(root: &Path, address: &Address) -> PathBuf {
    root.join(STATE_DIR)
        .join(address.box_key.as_str())
        .join(address.collection.to_string())
}

/// Every `.py` file of the collection `address` (`None`: the root box), sorted by name, the files
/// that never run included (`list.py`): [`shadowed`] reports those, [`verbs`] and [`script`] leave
/// them out. Only regular `*.py` files directly in the folder count, and a file whose stem is not a
/// plain name is left out.
fn scripts(root: &Path, address: Option<&Address>) -> Vec<Verb> {
    scripts_in(&scripts_dir(root, address))
}

/// Every `.py` file directly in the folder `dir`, sorted by name: the rule of [`scripts`] for any
/// `scripts/` folder (the root's, a box's or a collection's).
fn scripts_in(dir: &Path) -> Vec<Verb> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<Verb> = read
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            if path.extension().and_then(|x| x.to_str()) != Some("py") {
                return None;
            }
            if !std::fs::metadata(&path).is_ok_and(|m| m.is_file()) {
                return None;
            }
            let name = path.file_stem()?.to_str()?.to_string();
            plain_name(&name).ok()?;
            let description = std::fs::read(&path)
                .map(|b| docstring_line(&String::from_utf8_lossy(&b)))
                .unwrap_or_default();
            Some(Verb {
                name,
                description,
                path,
            })
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// The natural verbs of the types the readme of `address` names, each with the status it sets and
/// the class of that status. Empty for a readme that names no type, or that cannot be read.
pub fn natural_verbs(root: &Path, address: &Address) -> BTreeMap<String, (String, StatusClass)> {
    let Some(schema) = readme_schema(root, address) else {
        return BTreeMap::new();
    };
    schema
        .verbs
        .iter()
        .filter_map(|(verb, status)| {
            let class = *schema.statuses.get(status)?;
            Some((verb.clone(), (status.clone(), class)))
        })
        .collect()
}

/// The natural verbs that keep a script of `address` from running. None for the root box and its
/// ledger: their scripts are the root scripts, which `codescout box <name>` runs with no collection.
fn shadowing_verbs(root: &Path, address: Option<&Address>) -> BTreeSet<String> {
    match address {
        Some(a) if !is_root_ledger(a) => natural_verbs(root, a).into_keys().collect(),
        _ => BTreeSet::new(),
    }
}

/// The own verbs of the collection `address` (`None`: the root box), sorted by name: its scripts
/// without the ones named like a core verb, which the binary answers, or like a natural verb of its
/// types ([`shadowing_verbs`]), and, for the root ledger, without the ones a box has as its name
/// ([`a_box_has_the_name`]).
pub fn verbs(root: &Path, address: Option<&Address>) -> Vec<Verb> {
    let typed = shadowing_verbs(root, address);
    scripts(root, address)
        .into_iter()
        .filter(|v| {
            !core::is_core(&v.name)
                && !typed.contains(&v.name)
                && !a_box_has_the_name(root, address, &v.name)
        })
        .collect()
}

/// The words no box or collection may be named: the reserved keys of `codescout box`, the core
/// verbs and the root verbs (`docs/boxes/scripts/<verb>.py`). The one construction
/// of that set: `box migrate` and `codescout trackers` read it here.
pub fn reserved_words(root: &Path) -> BTreeSet<String> {
    super::new::RESERVED_KEYS
        .iter()
        .map(|s| s.to_string())
        .chain(core::CORE.iter().map(|v| v.name.to_string()))
        .chain(verbs(root, None).into_iter().map(|v| v.name))
        .collect()
}

/// Whether the script `name` of `address` never runs because a box has `name` ([`names_a_box`]):
/// true only for the root ledger, whose scripts are the root scripts. `codescout box <name>` opens
/// that box, so `codescout box runtime <name>` does not run the script either.
fn a_box_has_the_name(root: &Path, address: Option<&Address>, name: &str) -> bool {
    address.is_some_and(is_root_ledger) && names_a_box(root, name)
}

/// Whether the plain name `name` is a box key or the name of a collection of any box: then
/// `codescout box <name>` opens a box (or names the collections that share the name) and never
/// runs the root script `<name>.py`. A folder counts when it holds a readme.
pub fn names_a_box(root: &Path, name: &str) -> bool {
    box_keys(root).iter().any(|k| k.as_str() == name)
        || collection_addresses(root)
            .iter()
            .any(|a| a.box_key.as_str() == name || a.collection.leaf().as_str() == name)
}

/// The scripts of the collection `address` that never run because a core verb or a natural verb of
/// its types has their name, as repo-relative paths, sorted. `check.py` is not one of them: it runs
/// after the core findings.
pub fn shadowed(root: &Path, address: &Address) -> Vec<String> {
    let typed = shadowing_verbs(root, Some(address));
    scripts(root, Some(address))
        .into_iter()
        .filter(|v| core::never_runs_a_script(&v.name) || typed.contains(&v.name))
        .map(|v| format!("{}/{}.py", scripts_rel(Some(address)), v.name))
        .collect()
}

/// The script `name` of the collection `address` (`None`: the root box) that can run: `None` for a
/// name that never runs a script ([`core::never_runs_a_script`]: every core verb but `check`:
/// `add`, `close`, `decisions`, `edit`, `find`, `help`, `list`, `now`, `reaffirm`, `show`,
/// `supersede`, `timeline`), even when the file exists. `check` finds `check.py` through it,
/// because `check.py` runs after the core `check`. `None` too for a natural verb of the types of
/// `address` ([`shadowing_verbs`]). [`shadowed`] reads the files that never run. A root script that
/// a box has as its name is no script of the root ledger ([`a_box_has_the_name`]).
pub fn script(root: &Path, address: Option<&Address>, name: &str) -> Option<Verb> {
    if core::never_runs_a_script(name)
        || a_box_has_the_name(root, address, name)
        || shadowing_verbs(root, address).contains(name)
    {
        return None;
    }
    scripts(root, address).into_iter().find(|v| v.name == name)
}

/// Whether the plain name `target` is a box key: `docs/boxes/<target>/` holds a box readme or a
/// collection (the rule of [`aim`]). The key, or `None` for an address, a name no box has, or a
/// name that is no key.
pub(super) fn as_box_key(root: &Path, target: &str) -> Option<Key> {
    plain_name(target).ok()?;
    let key = Key::parse(target).ok()?;
    let is_box = box_keys(root).contains(&key)
        || collection_addresses(root).iter().any(|a| a.box_key == key);
    is_box.then_some(key)
}

/// The folder that holds the verbs of the whole box `box_key`: `<root>/docs/boxes/<box>/scripts`.
pub fn box_scripts_dir(root: &Path, box_key: &Key) -> PathBuf {
    root.join(BOXES_DIR)
        .join(box_key.as_str())
        .join(SCRIPTS_FOLDER)
}

/// The natural verbs that keep a script of the whole box `box_key` from running: those of the types
/// of its one collection, which the box key stands for. None for a box of several collections, whose
/// key takes no natural verb.
fn box_shadowing_verbs(root: &Path, box_key: &Key) -> BTreeSet<String> {
    let mut of_box = collection_addresses(root)
        .into_iter()
        .filter(|a| a.box_key == *box_key);
    match (of_box.next(), of_box.next()) {
        (Some(only), None) => natural_verbs(root, &only).into_keys().collect(),
        _ => BTreeSet::new(),
    }
}

/// The verbs of the whole box `box_key`, sorted by name: its scripts without the ones named like a
/// core verb or like a natural verb the box key takes ([`box_shadowing_verbs`]). `check` is a core
/// verb, so a box has no `check.py` verb: only a collection runs one.
pub fn box_verbs(root: &Path, box_key: &Key) -> Vec<Verb> {
    let typed = box_shadowing_verbs(root, box_key);
    scripts_in(&box_scripts_dir(root, box_key))
        .into_iter()
        .filter(|v| !core::is_core(&v.name) && !typed.contains(&v.name))
        .collect()
}

/// The verb `name` of the whole box `box_key`, or `None`: no such script, or a name that never runs
/// one ([`box_shadowed`]; a core name, `check` included, or a natural verb of the box key).
pub fn box_script(root: &Path, box_key: &Key, name: &str) -> Option<Verb> {
    box_verbs(root, box_key)
        .into_iter()
        .find(|v| v.name == name)
}

/// The scripts of the whole box `box_key` that never run because a core verb (its `check.py`
/// included) or a natural verb of the box key ([`box_shadowing_verbs`]) has their name, as
/// repo-relative paths, sorted.
pub fn box_shadowed(root: &Path, box_key: &Key) -> Vec<String> {
    let typed = box_shadowing_verbs(root, box_key);
    scripts_in(&box_scripts_dir(root, box_key))
        .into_iter()
        .filter(|v| core::is_core(&v.name) || typed.contains(&v.name))
        .map(|v| format!("{BOXES_DIR}/{box_key}/{SCRIPTS_FOLDER}/{}.py", v.name))
        .collect()
}

/// The folder the whole box `box_key` keeps the state of its verbs in, absolute:
/// `<root>/.codescout/box/state/<box>/.box`. The leading `.` keeps it apart from every collection's
/// folder, whose name is a plain name.
pub fn box_state_dir(root: &Path, box_key: &Key) -> PathBuf {
    root.join(STATE_DIR).join(box_key.as_str()).join(".box")
}

/// The names of the folders directly under `<root>/<base>` (repo-relative `base`), sorted. Only
/// plain names and real directories (a linked folder is followed by `metadata`, as a path would).
/// The callers pass `.codescout/box/state`, `docs/boxes` and the folders of its boxes. A name that
/// is no plain name (`.box`, `.hidden`) is left out. A `__pycache__` folder (the bytecode cache Python writes beside an imported
/// module) is no box and is left out.
pub fn folders(root: &Path, base: &str) -> Vec<String> {
    let Ok(read) = std::fs::read_dir(root.join(base)) else {
        return Vec::new();
    };
    let mut out: Vec<String> = read
        .flatten()
        .filter(|e| std::fs::metadata(e.path()).is_ok_and(|m| m.is_dir()))
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter(|n| n != "__pycache__" && plain_name(n).is_ok())
        .collect();
    out.sort();
    out
}

/// The box keys and the addresses of `root`: each folder `docs/boxes/<box>` and each folder
/// `docs/boxes/<box>/<collection>` as `<box>/<collection>`, sorted. A folder with no readme is among
/// them: loading it says it is no collection.
pub fn live_keys(root: &Path) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    for box_key in folders(root, BOXES_DIR) {
        for name in folders(root, &format!("{BOXES_DIR}/{box_key}")) {
            keys.insert(format!("{box_key}/{name}"));
        }
        keys.insert(box_key);
    }
    keys
}

/// What a command-line target names, once a box key has had its turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Aim {
    /// One collection, and the target that loads it. A box of one collection is aimed at that
    /// collection: by the name as typed when it already names that collection, else by its address.
    Collection(String),
    /// A box of no collection or of several, with the addresses of its collections, sorted.
    Box {
        key: String,
        collections: Vec<Address>,
    },
}

/// Read `target` as a box key or a group first: a box key wins over a bare collection name of
/// another box. A plain name is a box key when `docs/boxes/<name>/` holds a box readme or a
/// collection. An address `<box>/<path>` that holds no readme is a group when collections lie
/// below it; a group of one collection is aimed at that collection, as a box of one is. Any other
/// target (a collection's address, a name no box has) is left to [`resolve`] as typed.
///
/// [`resolve`]: crate::librarian::lifecycle::collection::resolve
pub(super) fn aim(root: &Path, target: &str) -> Aim {
    if target_name(target).is_err() {
        return Aim::Collection(target.to_string());
    }
    let Ok(scope) = target
        .split('/')
        .map(Key::parse)
        .collect::<Result<Vec<Key>, _>>()
    else {
        return Aim::Collection(target.to_string());
    };
    let is_group = scope.len() > 1;
    if is_group && has_readme(&root.join(BOXES_DIR).join(target)) {
        return Aim::Collection(target.to_string());
    }
    let collections: Vec<Address> = collection_addresses(root)
        .into_iter()
        .filter(|a| a.is_within(&scope))
        .collect();
    if collections.is_empty() && (is_group || !box_keys(root).contains(&scope[0])) {
        return Aim::Collection(target.to_string());
    }
    match collections.as_slice() {
        [one] => {
            let as_typed = crate::librarian::lifecycle::collection::resolve(root, target).ok();
            if as_typed.as_ref() == Some(one) {
                Aim::Collection(target.to_string())
            } else {
                Aim::Collection(one.to_string())
            }
        }
        _ => Aim::Box {
            key: target.to_string(),
            collections,
        },
    }
}

/// Every collection of `root` with the shortest target that names it: its last key when no other
/// collection ends with that key and no box key shadows it, else its address. Sorted by address.
pub fn collection_targets(root: &Path) -> Vec<(String, Address)> {
    let all = collection_addresses(root);
    let boxes = box_keys(root);
    all.iter()
        .map(|a| {
            let leaf = a.collection.leaf();
            let shared = all.iter().filter(|b| b.collection.leaf() == leaf).count() > 1;
            let same_box_count = all.iter().filter(|b| &b.box_key == leaf).count();
            let shadowed_by_box = (boxes.contains(leaf) || same_box_count > 0)
                && (&a.box_key != leaf || same_box_count != 1);
            let target = if shared || shadowed_by_box {
                a.to_string()
            } else {
                leaf.to_string()
            };
            (target, a.clone())
        })
        .collect()
}

/// The first line of the module docstring of `text`: the first non-empty line after an opening
/// `"""` or `'''` that is the first statement of the file (comment lines and blank lines come
/// before it, as Python reads them), trimmed, with the closing quotes removed. A one-quote
/// docstring (`"text"` or `'text'`) that closes on its own line gives
/// its text. Empty when the file has no docstring first. This reads text and starts no Python.
pub fn docstring_line(text: &str) -> String {
    let mut lines = text.lines();
    let Some(first) = first_statement(&mut lines) else {
        return String::new();
    };
    // An optional string prefix that keeps a docstring a docstring.
    let body = first.trim_start_matches(['r', 'R', 'u', 'U']);
    let quote = if body.starts_with("\"\"\"") {
        "\"\"\""
    } else if body.starts_with("'''") {
        "'''"
    } else {
        return one_quote_docstring(first);
    };
    let mut rest = &body[3..];
    loop {
        if let Some(end) = rest.find(quote) {
            return rest[..end].trim().to_string();
        }
        let t = rest.trim();
        if !t.is_empty() {
            return t.to_string();
        }
        match lines.next() {
            Some(line) => rest = line,
            None => return String::new(),
        }
    }
}

/// The first statement line of a Python file, trimmed: Python reads a comment (a shebang, an
/// encoding declaration, a copyright header) and a blank line as no statement. `lines` stays
/// positioned after it. `None` when the file has no statement line.
fn first_statement<'a>(lines: &mut std::str::Lines<'a>) -> Option<&'a str> {
    lines.find_map(|line| {
        let t = line.trim().trim_start_matches('\u{feff}');
        (!t.is_empty() && !t.starts_with('#')).then_some(t)
    })
}

/// The whole module docstring of `text`, dedented as `inspect.cleandoc` does (the first line
/// trimmed, the common indent of the other lines removed, blank lines at both ends dropped), with
/// the same notion of "first statement" as [`docstring_line`]. Empty when the file has no
/// docstring first, and when a triple-quoted one never closes: the rest of the file is then code,
/// not a description. This reads text and starts no Python; escape sequences stay as written.
pub fn docstring(text: &str) -> String {
    let mut lines = text.lines();
    let Some(first) = first_statement(&mut lines) else {
        return String::new();
    };
    let body = first.trim_start_matches(['r', 'R', 'u', 'U']);
    let quote = if body.starts_with("\"\"\"") {
        "\"\"\""
    } else if body.starts_with("'''") {
        "'''"
    } else {
        return one_quote_docstring(first);
    };
    // Raw lines of the docstring: the rest of the opening line, then whole lines up to the one
    // that holds the closing quotes (its text before them is the last line).
    let mut raw: Vec<&str> = Vec::new();
    let mut current = &body[3..];
    loop {
        if let Some(end) = current.find(quote) {
            raw.push(&current[..end]);
            break;
        }
        raw.push(current);
        match lines.next() {
            Some(line) => current = line,
            None => return String::new(),
        }
    }
    dedent(&raw)
}

/// `raw` as one text: the first line trimmed, the common indent of the others removed, trailing
/// whitespace of every line cut, blank lines at both ends dropped.
fn dedent(raw: &[&str]) -> String {
    let indent = |l: &str| l.chars().take_while(|c| c.is_whitespace()).count();
    let common = raw
        .iter()
        .skip(1)
        .filter(|l| !l.trim().is_empty())
        .map(|l| indent(l))
        .min()
        .unwrap_or(0);
    let mut out: Vec<String> = raw
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let kept = if i == 0 {
                l.trim_start().to_string()
            } else {
                l.chars().skip(common.min(indent(l))).collect()
            };
            kept.trim_end().to_string()
        })
        .collect();
    while out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    let start = out.iter().position(|l| !l.is_empty()).unwrap_or(out.len());
    out[start..].join("\n")
}

/// The text of `first` when it is one complete `"..."` or `'...'` literal (nothing but a comment
/// after it), trimmed; empty otherwise. A prefixed literal gives no line.
fn one_quote_docstring(first: &str) -> String {
    let Some(quote) = first.chars().next().filter(|c| matches!(c, '"' | '\'')) else {
        return String::new();
    };
    let mut escaped = false;
    for (i, c) in first.char_indices().skip(1) {
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == quote {
            let after = first[i + 1..].trim();
            return if after.is_empty() || after.starts_with('#') {
                first[1..i].trim().to_string()
            } else {
                String::new()
            };
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every folder the box system keeps in a repository sits under `BOX_DIR`.
    #[test]
    fn the_box_folders_derive_from_one_constant() {
        use super::super::batch::BATCH_DIR;
        use super::super::templates::TEMPLATES_DIR;
        assert_eq!(BOX_DIR, ".codescout/box");
        assert_eq!(OLD_SCRIPTS_DIR, format!("{BOX_DIR}/scripts"));
        assert_eq!(STATE_DIR, format!("{BOX_DIR}/state"));
        assert_eq!(TEMPLATES_DIR, format!("{BOX_DIR}/templates"));
        assert_eq!(BATCH_DIR, format!("{STATE_DIR}/batched"));
        // The root verbs sit in the `scripts/` folder of the box folders.
        assert_eq!(SCRIPTS_DIR, format!("{BOXES_DIR}/{SCRIPTS_FOLDER}"));
        // The relayout planner of the library keeps its own copy of the two verb folders of the
        // old layout.
        let roots = crate::librarian::lifecycle::relayout::VERB_ROOTS;
        assert_eq!(roots[0], OLD_SCRIPTS_DIR);
        assert_eq!(roots[1], STATE_DIR);
    }

    // A tool cache is a folder of one of the four names, at any depth, with no tracked file below it.
    // mutation: drop a name, match a name that is not a folder's last part, or ignore a tracked file.
    #[test]
    fn a_tool_cache_is_a_folder_of_a_cache_name_with_no_tracked_file_below() {
        for name in TOOL_CACHES {
            assert!(is_tool_cache(name, |_| false), "{name}");
            assert!(is_tool_cache(&format!("a/b/{name}"), |_| false), "{name}");
            assert!(!is_tool_cache(&format!("a/{name}"), |_| true), "{name}");
        }
        assert!(!is_tool_cache("a/.pytest_cache/v", |_| false));
        assert!(!is_tool_cache("a/pytest_cache", |_| false));
        assert!(!is_tool_cache("a/bugs", |_| false));
        let mut asked = Vec::new();
        is_tool_cache("x/.mypy_cache", |d| {
            asked.push(d.to_string());
            false
        });
        assert_eq!(asked, ["x/.mypy_cache"]);
    }

    #[test]
    fn plain_name_refuses_paths() {
        for bad in ["", "..", "a/b", "a\\b", ".x", "/abs", "a:b", "C:x"] {
            assert!(plain_name(bad).is_err(), "{bad:?} must be refused");
        }
        for good in ["albert-feedback", "file"] {
            assert_eq!(plain_name(good), Ok(good));
        }
    }

    // mutation: let `target_name` split on every `/`, or take a part that `plain_name` refuses.
    #[test]
    fn target_name_takes_plain_names_joined_by_slashes() {
        for good in ["quality/bugs", "bugs", "a-b/c-d"] {
            assert_eq!(target_name(good), Ok(good));
        }
        for bad in [
            "../x", "a/", "/a", "/", "a/..", "a/.x", "a\\b/c", "a/b:c", "", "..",
        ] {
            let why = target_name(bad).expect_err(bad);
            assert!(why.starts_with(&format!("{bad:?}")), "{bad:?}: {why}");
        }
    }

    /// The address `s` (`<box>/<collection>`).
    fn addr(s: &str) -> Address {
        match crate::librarian::lifecycle::address::parse_target(s).unwrap() {
            crate::librarian::lifecycle::address::Target::Address(a) => a,
            other => panic!("{s:?} is no address: {other:?}"),
        }
    }

    #[test]
    fn a_collection_verb_lives_in_the_scripts_folder_of_its_collection() {
        assert_eq!(
            scripts_rel(Some(&addr("quality/bugs"))),
            "docs/boxes/quality/bugs/scripts"
        );
        assert_eq!(scripts_rel(None), "docs/boxes/scripts");
        assert_eq!(
            scripts_rel(Some(&root_ledger_address())),
            "docs/boxes/scripts"
        );
    }

    // mutation: drop the root ledger from `scripts_rel`, or keep the one-level folder of a box key.
    #[test]
    fn the_scripts_of_the_root_ledger_are_the_root_scripts() {
        let root = Path::new("/r");
        assert_eq!(
            scripts_dir(root, Some(&addr("runtime/runtime"))),
            root.join(SCRIPTS_DIR)
        );
        assert_eq!(
            scripts_dir(root, Some(&root_ledger_address())),
            root.join(SCRIPTS_DIR)
        );
        assert_eq!(scripts_dir(root, None), root.join(SCRIPTS_DIR));
        assert_eq!(
            scripts_dir(root, Some(&addr("quality/frictions"))),
            root.join("docs/boxes/quality/frictions/scripts")
        );
        // A collection of the box `runtime` that is not the root ledger has its own folder.
        assert_eq!(
            scripts_dir(root, Some(&addr("runtime/residuals"))),
            root.join("docs/boxes/runtime/residuals/scripts")
        );
        assert_eq!(
            state_dir(root, &addr("quality/frictions")),
            root.join(STATE_DIR).join("quality").join("frictions")
        );
        let dir = tempfile::tempdir().unwrap();
        let scripts = dir.path().join(SCRIPTS_DIR);
        std::fs::create_dir_all(&scripts).unwrap();
        std::fs::write(scripts.join("list.py"), "print(1)\n").unwrap();
        assert_eq!(
            shadowed(dir.path(), &root_ledger_address()),
            [format!("{SCRIPTS_DIR}/list.py")]
        );
    }

    // mutation: test only the collection names in `names_a_box`, so a root script named like a box
    // key runs as a verb of the root ledger.
    #[test]
    fn the_root_ledger_has_no_script_named_like_a_live_box() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let scripts = root.join(SCRIPTS_DIR);
        std::fs::create_dir_all(&scripts).unwrap();
        for name in ["frictions", "quality", "solo", "hello"] {
            std::fs::write(scripts.join(format!("{name}.py")), "print(1)\n").unwrap();
        }
        let ledger = root.join("docs/boxes/quality/frictions");
        std::fs::create_dir_all(&ledger).unwrap();
        std::fs::write(ledger.join("readme.md"), "---\ntitle: F\n---\n").unwrap();
        // A box with a readme and no collection yet still has its name.
        let solo = root.join("docs/boxes/solo");
        std::fs::create_dir_all(&solo).unwrap();
        std::fs::write(solo.join("readme.md"), "---\nkind: box\ntitle: S\n---\n").unwrap();
        let names = |list: Vec<Verb>| list.into_iter().map(|v| v.name).collect::<Vec<_>>();
        let runtime = root_ledger_address();
        assert_eq!(names(verbs(root, Some(&runtime))), ["hello"]);
        for name in ["frictions", "quality", "solo"] {
            assert!(script(root, Some(&runtime), name).is_none(), "{name}");
        }
        assert!(script(root, Some(&runtime), "hello").is_some());
        // The root box itself lists every root script, as before.
        assert_eq!(
            names(verbs(root, None)),
            ["frictions", "hello", "quality", "solo"]
        );
    }

    // mutation: `shadowing_verbs` does not exempt the root ledger, so a root script named like a
    // verb of its type stops running.
    #[test]
    fn a_typed_root_ledger_shadows_no_root_script() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for (rel, text) in [
            (
                "docs/boxes/runtime/runtime/readme.md",
                "---\ntitle: R\nlifetime: ledger\ntype: bug\n---\n",
            ),
            ("docs/boxes/scripts/fix.py", "print(1)\n"),
        ] {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let runtime = root_ledger_address();
        assert!(
            natural_verbs(root, &runtime).contains_key("fix"),
            "the fixture's root ledger is typed"
        );
        let own: Vec<String> = verbs(root, Some(&runtime))
            .into_iter()
            .map(|v| v.name)
            .collect();
        assert_eq!(own, ["fix"]);
        assert!(script(root, Some(&runtime), "fix").is_some());
        assert_eq!(shadowed(root, &runtime), Vec::<String>::new());
    }

    // mutation: return the box keys alone, the addresses alone, or the bare collection names.
    #[test]
    fn live_keys_are_the_box_keys_and_the_addresses() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for rel in [
            "docs/boxes/quality/bugs",
            "docs/boxes/quality/frictions",
            "docs/boxes/runtime/runtime",
        ] {
            std::fs::create_dir_all(root.join(rel)).unwrap();
        }
        let keys: Vec<String> = live_keys(root).into_iter().collect();
        assert_eq!(
            keys,
            [
                "quality",
                "quality/bugs",
                "quality/frictions",
                "runtime",
                "runtime/runtime"
            ]
        );
    }

    // mutation: name every collection by its bare name, or every one by its address.
    #[test]
    fn a_collection_target_is_its_bare_name_unless_two_boxes_hold_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for rel in [
            "docs/boxes/quality/bugs",
            "docs/boxes/quality/inbox",
            "docs/boxes/runtime/inbox",
        ] {
            std::fs::create_dir_all(root.join(rel)).unwrap();
            std::fs::write(root.join(rel).join("readme.md"), "---\ntitle: X\n---\n").unwrap();
        }
        let targets: Vec<String> = collection_targets(root)
            .into_iter()
            .map(|(t, a)| format!("{t}={a}"))
            .collect();
        assert_eq!(
            targets,
            [
                "bugs=quality/bugs",
                "quality/inbox=quality/inbox",
                "runtime/inbox=runtime/inbox"
            ]
        );
    }

    #[test]
    fn a_collection_target_uses_full_address_when_another_box_holds_its_leaf_name() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for rel in ["docs/boxes/team/bugs", "docs/boxes/bugs/inbox"] {
            std::fs::create_dir_all(root.join(rel)).unwrap();
            std::fs::write(root.join(rel).join("readme.md"), "---\ntitle: X\n---\n").unwrap();
        }
        let targets: Vec<String> = collection_targets(root)
            .into_iter()
            .map(|(t, a)| format!("{t}={a}"))
            .collect();
        assert_eq!(targets, ["inbox=bugs/inbox", "team/bugs=team/bugs"]);
        assert_eq!(aim(root, "team/bugs"), Aim::Collection("team/bugs".into()));
        assert_eq!(aim(root, "bugs"), Aim::Collection("bugs/inbox".into()));
    }

    #[test]
    fn the_docstring_line_is_the_first_nonempty_line() {
        assert_eq!(
            docstring_line("\"\"\"File one finding.\n\nMore.\"\"\"\nimport os\n"),
            "File one finding."
        );
        assert_eq!(
            docstring_line(
                "#!/usr/bin/env python3\n# -*- coding: utf-8 -*-\n\n'''\n  Opens it.\n'''\n"
            ),
            "Opens it."
        );
        assert_eq!(docstring_line("\"\"\"One line.\"\"\"\n"), "One line.");
        assert_eq!(docstring_line("r\"\"\"Raw.\n\"\"\"\n"), "Raw.");
    }
    #[test]
    fn docstring_line_reads_a_one_quote_docstring() {
        assert_eq!(docstring_line("\"One line.\"\n"), "One line.");
        assert_eq!(docstring_line("'One line.'\n"), "One line.");
        assert_eq!(docstring_line("\"  Padded.  \"\nimport os\n"), "Padded.");
        // A prefixed or f-string, and a literal that does not close on its line, give no line.
        assert_eq!(docstring_line("f\"x\"\n"), "");
        assert_eq!(docstring_line("\"open\n"), "");
        assert_eq!(docstring_line("r\"x\"\n"), "");
        assert_eq!(docstring_line("u\"x\"\n"), "");
        assert_eq!(docstring_line("R'x'\n"), "");
    }

    #[test]
    fn no_first_statement_docstring_means_an_empty_description() {
        assert_eq!(docstring_line(""), "");
        assert_eq!(docstring_line("import os\n\"\"\"late\"\"\"\n"), "");
        assert_eq!(docstring_line("# comment\n\"\"\"late\"\"\"\n"), "late");
        assert_eq!(
            docstring_line("# Copyright\n\n# License\n'''Doc.\n'''\n"),
            "Doc."
        );
        assert_eq!(docstring_line("\"\"\"\n\"\"\"\n"), "");
        assert_eq!(docstring_line("x = '''a'''\n"), "");
    }

    #[test]
    fn the_whole_docstring_is_read_and_dedented() {
        assert_eq!(
            docstring("\"\"\"File one finding.\n\nMore text.\n  Indented.\n\"\"\"\nimport os\n"),
            "File one finding.\n\nMore text.\n  Indented."
        );
        // The shebang, the blank line and the opening-line indent do not matter; the common
        // indent of the rest is removed, as `inspect.cleandoc` does.
        assert_eq!(
            docstring(
                "#!/usr/bin/env python3\n\n'''\n    Opens it.\n      Deeper.\n    Done.\n    '''\n"
            ),
            "Opens it.\n  Deeper.\nDone."
        );
        assert_eq!(docstring("\"\"\"One line.\"\"\"\n"), "One line.");
        assert_eq!(docstring("\"One line.\"\n"), "One line.");
        assert_eq!(docstring("r\"\"\"Raw.\n\"\"\"\n"), "Raw.");
    }

    #[test]
    fn no_first_statement_docstring_means_an_empty_whole_docstring() {
        assert_eq!(docstring(""), "");
        assert_eq!(docstring("import os\n\"\"\"late\"\"\"\n"), "");
        assert_eq!(docstring("\"\"\"\n\"\"\"\n"), "");
        // Unterminated: the rest of the file is code, not a description.
        assert_eq!(docstring("\"\"\"Opens\nimport os\n"), "");
    }

    #[test]
    fn verbs_are_py_files_sorted_by_stem() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("docs/boxes/b/l/scripts");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("b.py"), "\"\"\"B.\"\"\"\n").unwrap();
        std::fs::write(dir.join("a.py"), "").unwrap();
        std::fs::write(dir.join("notes.txt"), "x").unwrap();
        std::fs::create_dir(dir.join("sub.py")).unwrap();
        let v = verbs(d.path(), Some(&addr("b/l")));
        let names: Vec<_> = v.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, ["a", "b"]);
        assert_eq!(v[1].description, "B.");
        // A `scripts/` folder of the box is no verb folder of its collections.
        let box_scripts = d.path().join("docs/boxes/b/scripts");
        std::fs::create_dir_all(&box_scripts).unwrap();
        std::fs::write(box_scripts.join("x.py"), "").unwrap();
        assert!(verbs(d.path(), Some(&addr("b/m"))).is_empty());
        assert!(verbs(d.path(), None).is_empty());
    }

    #[test]
    fn verbs_leave_out_core_names_and_shadowed_names_the_scripts_that_never_run() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("docs/boxes/b/l/scripts");
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["check", "list", "note", "show"] {
            std::fs::write(dir.join(format!("{name}.py")), "").unwrap();
        }
        let l = addr("b/l");
        let names: Vec<String> = verbs(d.path(), Some(&l))
            .into_iter()
            .map(|v| v.name)
            .collect();
        assert_eq!(names, ["note"]);
        // `check.py` runs after the core `check`, so it is not shadowed.
        assert_eq!(
            shadowed(d.path(), &l),
            [
                "docs/boxes/b/l/scripts/list.py",
                "docs/boxes/b/l/scripts/show.py"
            ]
        );
        assert_eq!(
            script(d.path(), Some(&l), "check").map(|v| v.name),
            Some("check".to_string())
        );
    }

    // mutation: let a box run its `check.py` or a script with a core name, or look a box verb up in
    // the scripts of a collection.
    #[test]
    fn a_box_verb_lives_in_the_scripts_folder_of_its_box_and_no_core_name_is_one() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("docs/boxes/b/scripts");
        std::fs::create_dir_all(dir.join("tests")).unwrap();
        for name in ["check", "list", "score"] {
            std::fs::write(dir.join(format!("{name}.py")), "\"\"\"Doc.\"\"\"\n").unwrap();
        }
        std::fs::write(dir.join("tests/test_score.py"), "").unwrap();
        let collection = d.path().join("docs/boxes/b/l/scripts");
        std::fs::create_dir_all(&collection).unwrap();
        std::fs::write(collection.join("note.py"), "").unwrap();
        let b = crate::librarian::lifecycle::testkit::k("b");
        assert_eq!(box_scripts_dir(d.path(), &b), dir);
        let names: Vec<String> = box_verbs(d.path(), &b)
            .into_iter()
            .map(|v| v.name)
            .collect();
        assert_eq!(names, ["score"]);
        assert_eq!(
            box_script(d.path(), &b, "score").map(|v| v.description),
            Some("Doc.".to_string())
        );
        assert!(box_script(d.path(), &b, "check").is_none());
        assert!(box_script(d.path(), &b, "note").is_none());
        assert_eq!(
            box_shadowed(d.path(), &b),
            [
                "docs/boxes/b/scripts/check.py",
                "docs/boxes/b/scripts/list.py"
            ]
        );
        assert_eq!(
            box_state_dir(d.path(), &b),
            d.path().join(".codescout/box/state/b/.box")
        );
    }

    #[test]
    fn script_returns_none_for_a_name_that_never_runs_a_script() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("docs/boxes/b/l/scripts");
        std::fs::create_dir_all(&dir).unwrap();
        for name in [
            "add", "check", "close", "edit", "end", "find", "help", "list", "now", "promote",
            "show", "note",
        ] {
            std::fs::write(dir.join(format!("{name}.py")), "").unwrap();
        }
        let l = addr("b/l");
        for name in [
            "add", "close", "edit", "end", "find", "help", "list", "now", "promote", "show",
        ] {
            assert!(
                script(d.path(), Some(&l), name).is_none(),
                "{name}.py never runs, so `script` must not return it"
            );
        }
        // `check.py` runs after the core `check`, and an own verb is found as before.
        assert!(script(d.path(), Some(&l), "check").is_some());
        assert!(script(d.path(), Some(&l), "note").is_some());
        // `shadowed` still sees every file that never runs.
        assert_eq!(shadowed(d.path(), &l).len(), 10);
    }

    // mutation: box scripts are shadowed by core names only, or by the types of any collection.
    #[test]
    fn a_box_script_is_shadowed_by_the_verbs_of_the_one_typed_collection_of_its_box() {
        let d = tempfile::tempdir().unwrap();
        let put = |rel: &str, text: &str| {
            let path = d.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        let typed = "---\ntitle: T\nlifetime: ledger\ntype: bug\n---\n";
        let legacy = "---\ntitle: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\n";
        for name in ["fix", "note"] {
            put(&format!("docs/boxes/one/scripts/{name}.py"), "");
            put(&format!("docs/boxes/old/scripts/{name}.py"), "");
            put(&format!("docs/boxes/two/scripts/{name}.py"), "");
        }
        put("docs/boxes/one/bugs/readme.md", typed);
        put("docs/boxes/old/ledger/readme.md", legacy);
        put("docs/boxes/two/bugs/readme.md", typed);
        put("docs/boxes/two/other/readme.md", legacy);
        let seen = |key: &str| {
            let key = Key::parse(key).unwrap();
            let run: Vec<String> = box_verbs(d.path(), &key)
                .into_iter()
                .map(|v| v.name)
                .collect();
            let can_run = box_script(d.path(), &key, "fix").is_some();
            (run, can_run, box_shadowed(d.path(), &key))
        };
        let shadows = vec!["docs/boxes/one/scripts/fix.py".to_string()];
        assert_eq!(seen("one"), (vec!["note".to_string()], false, shadows));
        let both = vec!["fix".to_string(), "note".to_string()];
        for key in ["old", "two"] {
            assert_eq!(seen(key), (both.clone(), true, Vec::new()), "{key}");
        }
    }

    /// A temp checkout holding the readmes `rels` (repo-relative), each a ledger with one kind.
    fn with_collections(rels: &[&str]) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        for rel in rels {
            let path = d.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, crate::librarian::lifecycle::testkit::LEDGER).unwrap();
        }
        d
    }

    fn box_of(key: &str, collections: &[&str]) -> Aim {
        Aim::Box {
            key: key.to_string(),
            collections: collections.iter().map(|c| addr(c)).collect(),
        }
    }

    // mutation: read a target as `<box>/<collection>` of two segments only, or skip the suffix.
    #[test]
    fn a_target_may_hold_any_number_of_plain_names() {
        for good in ["harness/evals/cm", "a/b/c/d"] {
            assert_eq!(target_name(good), Ok(good));
        }
        for bad in [
            "a//b", "a/b/", "/a/b", "a/b/..", "a/b/.x", "a/b\\c/d", "a/b/c:d",
        ] {
            let why = target_name(bad).expect_err(bad);
            assert!(why.starts_with(&format!("{bad:?}")), "{bad:?}: {why}");
        }
    }

    // mutation: aim a group that has several collections at the first of them.
    #[test]
    fn a_group_is_aimed_as_a_box() {
        let d = with_collections(&[
            "docs/boxes/harness/evals/cm/readme.md",
            "docs/boxes/harness/evals/cl/readme.md",
            "docs/boxes/other/cm2/readme.md",
        ]);
        assert_eq!(
            aim(d.path(), "harness/evals"),
            box_of("harness/evals", &["harness/evals/cl", "harness/evals/cm"])
        );
        // The box itself holds every collection below it, nested ones included.
        assert_eq!(
            aim(d.path(), "harness"),
            box_of("harness", &["harness/evals/cl", "harness/evals/cm"])
        );
        // A collection is aimed as typed.
        assert_eq!(
            aim(d.path(), "harness/evals/cm"),
            Aim::Collection("harness/evals/cm".to_string())
        );
    }

    // mutation: keep the group as a box when it holds one collection.
    #[test]
    fn a_group_of_one_collection_aims_at_it() {
        let d = with_collections(&["docs/boxes/harness/evals/cm/readme.md"]);
        assert_eq!(
            aim(d.path(), "harness/evals"),
            Aim::Collection("harness/evals/cm".to_string())
        );
    }

    // mutation: let a nested leaf decide before the box key.
    #[test]
    fn a_box_key_wins_over_a_nested_leaf() {
        let d = with_collections(&[
            "docs/boxes/harness/evals/cm/readme.md",
            "docs/boxes/cm/x/readme.md",
            "docs/boxes/cm/y/readme.md",
        ]);
        assert_eq!(aim(d.path(), "cm"), box_of("cm", &["cm/x", "cm/y"]));
    }

    // mutation: filter on the box key alone, or let the scope include the collection itself.
    #[test]
    fn add_on_a_group_routes_by_kind() {
        let kind = |k: &str| {
            format!(
                "---\ntitle: T\nlifetime: ledger\nentry_kinds: [{k}]\nstatuses: {{open: open, done: terminal}}\ninitial_status: open\n---\n"
            )
        };
        let d = tempfile::tempdir().unwrap();
        for (rel, k) in [
            ("docs/boxes/harness/evals/cm/readme.md", "case"),
            ("docs/boxes/harness/evals/cl/readme.md", "run"),
            ("docs/boxes/harness/other/readme.md", "case"),
        ] {
            let path = d.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, kind(k)).unwrap();
        }
        let scope = [Key::parse("harness").unwrap(), Key::parse("evals").unwrap()];
        let route = super::super::write::route_add;
        assert_eq!(
            route(d.path(), &scope, Some("run")).unwrap(),
            addr("harness/evals/cl")
        );
        // `case` is declared by `cm` and by `harness/other`; only `cm` is in the group.
        assert_eq!(
            route(d.path(), &scope, Some("case")).unwrap(),
            addr("harness/evals/cm")
        );
        let refused = route(d.path(), &scope, None).unwrap_err();
        assert!(
            refused
                .reason
                .contains("`harness/evals` holds 2 collections"),
            "{}",
            refused.reason
        );
        let hint = refused.hint.unwrap();
        assert!(
            hint.contains("codescout box harness/evals/cl add")
                && hint.contains("codescout box harness/evals/cm add")
                && !hint.contains("harness/other"),
            "{hint}"
        );
    }

    // mutation: the shortest target of a nested collection is `<last two segments>`, which a
    // box of that name would take.
    #[test]
    fn a_nested_collection_is_targeted_by_its_leaf_or_its_full_address() {
        let d = with_collections(&[
            "docs/boxes/harness/evals/cm/readme.md",
            "docs/boxes/harness/other/cm/readme.md",
            "docs/boxes/harness/evals/cl/readme.md",
        ]);
        let targets: Vec<String> = collection_targets(d.path())
            .into_iter()
            .map(|(t, _)| t)
            .collect();
        assert_eq!(targets, ["cl", "harness/evals/cm", "harness/other/cm"]);
    }
}
