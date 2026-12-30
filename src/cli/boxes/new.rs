//! `codescout box new`: make a collection from a template, and its box when it is missing, or list
//! the templates.
//!
//! Without arguments it lists the templates ([`list`]): the built-in ones and the folders of
//! `.codescout/box/templates/`, and each entry that is not a template with the reason.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::guard::BranchGuard;
use super::root::is_reserved_key;
use super::templates::{self, Loaded, Origin, Template, TEMPLATES_DIR};
use super::{names, not_done, wants_json, BoxArgs};
use crate::cli::hot_view::Outcome;
use crate::librarian::identity::key::Key;
use crate::librarian::identity::key_space::KEY_SPACE_FILE_REL;
use crate::librarian::lifecycle::address::{parse_target, Address, CollectionPath, Target};
use crate::librarian::lifecycle::box_folder::{collection_addresses, has_readme};
use crate::librarian::lifecycle::collection::DEFAULT_BOX;
use crate::librarian::lifecycle::layout::BOXES_DIR;
use crate::librarian::lifecycle::schema::{
    Lifetime, KEY_LIFETIME, KEY_TEMPLATE, KEY_TEMPLATE_VERSION,
};
use crate::librarian::lifecycle::write::split_sections;

/// Words that are not box keys at the key position: `codescout box at`, `codescout box flush`,
/// `codescout box help`,
/// `codescout box migrate`, `codescout box new`, `codescout box decisions`, `codescout box
/// timeline`, `codescout box changes`, `codescout box scratch`, `codescout box target`,
/// `codescout box relayout` and `codescout box merge-entry` are the binary's own commands,
/// and `scripts` is the folder of the code of a box: a box folder holds its collections and its
/// `scripts/` folder, so a box or a collection of that name would be read as code, not a place
/// for documents. The tests of the root verbs live in `docs/boxes/scripts/tests`, below that
/// folder, so `tests` is a free key. `batched` is the state folder of the batched records (`.codescout/box/state/batched`, beside the
/// state folders of the boxes). A box cannot be made under one of them. It lives here, beside the
/// one function that refuses them ([`door_input`]), so `core.rs` (which prints [`NEW_USAGE`]) and
/// this file do not import each other.
pub const RESERVED_KEYS: &[&str] = &[
    "at",
    "batched",
    "changes",
    "decisions",
    "flush",
    "graph",
    "help",
    "merge-entry",
    "migrate",
    "mv",
    "new",
    "relayout",
    "scratch",
    "scripts",
    "target",
    "timeline",
];

/// The address of the root box's own ledger, `<box>/<collection>`. It lives here, beside
/// [`RESERVED_KEYS`], so that `names` and `root` both read it without reading each other; `root`
/// re-exports it.
pub const ROOT_LEDGER: &str = "runtime/runtime";

/// The name the root ledger goes by in a view and in the command that makes it: its collection
/// name, which is also the name of its box and of its built-in template.
pub const ROOT_LEDGER_NAME: &str = "runtime";

/// What a typed collection is, said by [`NEW_USAGE`] and by `codescout box help` at the root. A
/// test holds the templates, types and verbs it names to the built-in files.
macro_rules! typed_help {
    () => {
        concat!(
            "Typed collections: codescout box new issues|adr|laws|memory|residuals <box>/<collection> (built-in; types bug, decision, law, memory, task). Their readme says type: <name> (or types: [..]) in place of type keys.\n",
            "Their verbs, codescout box <key> <verb> <entry>: bug take fix mitigate wontfix; task take block done drop; decision accept adopt drop; law enforce drop; memory confirm drop.\n",
        )
    };
}
pub(super) use typed_help;

/// The usage of `codescout box new`, the answer of every spelling of its help.
pub const NEW_USAGE: &str = concat!(
    "codescout box new                                                    the templates\n",
    "codescout box new <template> [<name>] --title \"<title>\"              make a collection from a template: <name> is the collection in the template's default box (no <name> makes the template's default address); with no default box, <name> is box and collection both\n",
    "codescout box new <template> <box>/<collection> --title \"<title>\"    the same at an explicit address, and its box when it is missing; <collection> may be <group>/…/<name>, and a group folder holds no readme\n",
    "  [--owner \"<who>\"]        the owner line of the readme\n",
    "  [--exit-when \"<text>\"]   a stream's end condition, in place of the template's\n",
    "  [--json]                 one JSON object\n",
    "A --project <dir> goes before the template name: codescout box new --project <dir> <template> ...\n",
    "A template is a name or the path of a template folder: built in, or a folder .codescout/box/templates/<name>/ of the repository, or any folder given by path (readme.md, scripts/<verb>.py, scripts/tests/test_<verb>.py); a name no template has is read as the folder ./<name> when it holds readme.md. box new copies the scripts/ folder of the template into docs/boxes/<box>/<collection>/scripts/.\n",
    "A role of .codescout/box/roles.toml ([roles] recon = \"codescout/recon\") stands for its address, as the target of new and as a box key; a live box of that key wins.\n",
    "A -h or --help after new asks for this help, also when it stands where a value would.\n",
    "A singleton template of a repository needs .codescout/box/templates under exclude in .codescout/key-space.toml.\n",
    typed_help!(),
);

/// The command that makes a scratch box, which `box new` refuses: said in the text list and the JSON.
const SCRATCH_MADE_BY: &str = "codescout box scratch add --title <title>";

/// The templates, as text or as one JSON object. Always shown (exit 0): a file that is not a
/// template is named with its reason (`broken:` in text, `"broken"` in JSON) and stops nothing.
pub fn list(root: &Path, json: bool) -> Outcome {
    let loaded = templates::load(root);
    let stdout = if json {
        let list: Vec<_> = loaded
            .templates
            .iter()
            .map(|t| {
                let mut object = serde_json::json!({
                    "name": t.name,
                    "lifetime": t.lifetime.name(),
                    "singleton": t.singleton,
                    "summary": t.summary,
                    "origin": origin_name(t.origin),
                });
                // `box new` refuses a scratch template; the field says what makes the box.
                if t.lifetime == Lifetime::Scratch {
                    object["made_by"] = serde_json::json!(SCRATCH_MADE_BY);
                }
                if let Some(address) = default_address(t) {
                    object["default"] = serde_json::json!(address);
                }
                object
            })
            .collect();
        let broken: Vec<_> = loaded
            .broken
            .iter()
            .map(|(entry, reason)| serde_json::json!({"entry": entry, "reason": reason}))
            .collect();
        format!(
            "{}\n",
            serde_json::json!({"schema_version": super::READ_SCHEMA_VERSION, "shown": true, "templates": list, "broken": broken})
        )
    } else {
        // The lifetime column also says where a template comes from and whether it is a singleton.
        let cells: Vec<String> = loaded
            .templates
            .iter()
            .map(|t| {
                let mut cell = t.lifetime.name().to_string();
                if t.origin == Origin::Repo {
                    cell.push_str(" (repo)");
                }
                if t.lifetime == Lifetime::Scratch {
                    // `box new` refuses a scratch template; a line below the table says what makes the box.
                    cell.push_str(" one per session");
                } else if t.singleton {
                    cell.push_str(" one per repository");
                }
                cell
            })
            .collect();
        let name_w = loaded
            .templates
            .iter()
            .map(|t| t.name.len())
            .max()
            .unwrap_or(0);
        let cell_w = cells.iter().map(String::len).max().unwrap_or(0);
        let mut out = String::from(
            "templates   (codescout box new <template> <box>/<collection> --title \"<title>\")\n",
        );
        for (t, cell) in loaded.templates.iter().zip(&cells) {
            out.push_str(&format!(
                "  {:<name_w$}   {cell:<cell_w$}   {}",
                t.name, t.summary
            ));
            if let Some(address) = default_address(t) {
                out.push_str(&format!(" -> {address}"));
            }
            out.push('\n');
        }
        if loaded
            .templates
            .iter()
            .any(|t| t.lifetime == Lifetime::Scratch)
        {
            out.push_str(&format!("scratch: made by {SCRATCH_MADE_BY}\n"));
        }
        out.push_str("rules for a box and its verbs: .codescout/harness.md\n");
        for (entry, reason) in &loaded.broken {
            out.push_str(&format!(
                "broken: {}: {}\n",
                visible(entry),
                visible(reason)
            ));
        }
        out
    };
    Outcome { code: 0, stdout }
}

/// The address a list shows for `t`: `<box>/<collection>`, or `<box>/<name>` with the literal
/// placeholder `<name>` when the template names a box only (the caller gives the name); `None`
/// when it names no box.
fn default_address(t: &Template) -> Option<String> {
    let box_key = t.default_box.as_deref()?;
    let collection = t.default_collection.as_deref().unwrap_or("<name>");
    Some(format!("{box_key}/{collection}"))
}

fn origin_name(origin: Origin) -> &'static str {
    match origin {
        Origin::Builtin => "builtin",
        Origin::Repo => "repo",
        Origin::Path => "path",
    }
}

/// `text` for the one-line text form: each control character (a line break, an ESC) is written as
/// its Rust escape (`\n`, `\r`, `\u{1b}`), so a file name cannot split the line or reach the
/// terminal as a command. The JSON form needs none of this: serde escapes it already.
fn visible(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control() {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    out
}

/// Whether `arg` is the `--project` flag, in its two spellings (`--project` and `--project=<dir>`).
fn is_project_flag(arg: &str) -> bool {
    arg == "--project" || arg.starts_with("--project=")
}

/// Whether the template's arguments hold a `--project`: a word at a flag position. The word after
/// `--title`, `--owner` or `--exit-when` is that flag's value, as in [`parse_args`], and is not
/// looked at (a title may be any text).
fn has_project_flag(args: &[String]) -> bool {
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        if is_project_flag(arg) {
            return true;
        }
        if matches!(arg.as_str(), "--title" | "--owner" | "--exit-when") {
            it.next();
        }
    }
    false
}

/// The flags line that ends the refusals of [`parse_args`].
const PARSE_FLAGS: &str = "the flags are --title (required), --owner, --exit-when and --json";

/// The refusal of a `--project` that stands among the template's arguments: where it goes.
fn project_placement_refusal(flags: &str) -> String {
    format!(
        "--project is not a flag of the template's arguments; give it before the template name: codescout box new --project <dir> <template> <key> --title \"<title>\"; {flags}"
    )
}

/// `root` as one word of a shell command, for the `git -C <root>` of the commit lines. A path of
/// plain characters keeps its form (or the single-quoted form of `shell_quote`). A line break,
/// which `shell_quote` refuses, stays inside single quotes as itself: every POSIX shell (`dash`
/// too, which has no `$'\n'`) reads the bytes back, and the word is the same bytes as the path.
pub(super) fn quoted_root(root: &Path) -> String {
    let shown = root.to_string_lossy();
    crate::util::text::shell_quote(&shown)
        .unwrap_or_else(|| format!("'{}'", shown.replace('\'', r"'\''")))
}

/// Whether `cwd` is the git root `root`. The commit lines of a make carry `git -C <root>` when it is
/// not: the paths are relative to the git root, and git reads a pathspec from the directory it runs in.
pub(super) fn is_at_root(root: &Path, cwd: &Path) -> bool {
    std::fs::canonicalize(cwd).is_ok_and(|c| c == *root)
}

/// The two commands that commit `paths` (relative to `root`) with `message`: the add, then the commit.
/// The make and the skeleton step print them.
pub(super) fn commit_commands(
    root: &Path,
    from_root: bool,
    paths: &[&str],
    message: &str,
) -> (String, String) {
    let paths = paths
        .iter()
        .map(|p| quoted_root(Path::new(p)))
        .collect::<Vec<_>>()
        .join(" ");
    let git = if from_root {
        "git".to_string()
    } else {
        format!("git -C {}", quoted_root(root))
    };
    (
        format!("{git} add {paths}"),
        format!("{git} commit -m \"{message}\" -- {paths}"),
    )
}

/// What `codescout box new <template> …` takes after the template name.
#[derive(Debug, PartialEq)]
pub struct NewArgs {
    pub key: Option<String>,
    pub title: String,
    pub owner: Option<String>,
    pub exit_when: Option<String>,
}

/// The arguments after the template name, and the notes for what was read differently from how it
/// was written. The first argument that is not a flag is the key. `--title`, `--owner` and
/// `--exit-when` take a value; `--json` is the call's own and is dropped here. A flag given twice
/// keeps its last value, a flag with no value is ignored, and a box with a key and no `--title` is
/// titled by its key; each says so in `notes`. An unknown flag (its value would be read as the
/// key), a second positional argument and a box with neither title nor key are each an `Err` that
/// names the flags.
pub fn parse_args(args: &[String]) -> Result<(NewArgs, Vec<String>), String> {
    const FLAGS: &str = PARSE_FLAGS;
    let mut notes = Vec::new();
    let mut key: Option<String> = None;
    let mut title: Option<String> = None;
    let mut owner: Option<String> = None;
    let mut exit_when: Option<String> = None;
    let mut it = args.iter().peekable();
    while let Some(arg) = it.next() {
        let slot = match arg.as_str() {
            "--json" => continue,
            "--title" => &mut title,
            "--owner" => &mut owner,
            "--exit-when" => &mut exit_when,
            flag if is_project_flag(flag) => return Err(project_placement_refusal(FLAGS)),
            flag if flag.starts_with('-') && flag.len() > 1 => {
                return Err(format!("unknown flag {flag}; {FLAGS}"));
            }
            positional => {
                if let Some(first) = &key {
                    return Err(format!(
                        "a second key {positional:?} after {first:?}; a box has one key, and {FLAGS}"
                    ));
                }
                key = Some(positional.to_string());
                continue;
            }
        };
        let value =
            it.next_if(|v| !matches!(v.as_str(), "--title" | "--owner" | "--exit-when" | "--json"));
        match value {
            Some(value) => {
                if let Some(first) = slot.replace(value.clone()) {
                    notes.push(format!(
                        "{arg} was given twice; used the last, {}, and not {}",
                        super::read::clipped(value),
                        super::read::clipped(&first)
                    ));
                }
            }
            None => notes.push(format!("{arg} had no value; ignored")),
        }
    }
    let title = match (title, &key) {
        (Some(title), _) => title,
        (None, Some(key)) => {
            notes.push(format!("no --title was given; the key {key} is the title"));
            key.clone()
        }
        (None, None) => return Err(format!("--title is required; {FLAGS}")),
    };
    Ok((
        NewArgs {
            key,
            title,
            owner,
            exit_when,
        },
        notes,
    ))
}

/// What a new box writes of the readme body of a template that opens by name: the intro and the
/// `## Entry template` section, which `add` reads from the box's own file. The other sections stay
/// in the template, and the box inherits them when it opens ([`super::readme::compose`]).
fn own_body(template_body: &str) -> String {
    let sections = split_sections(template_body);
    let mut parts = vec![sections.intro];
    parts.extend(
        sections
            .sections
            .into_iter()
            .filter(|s| s.heading.trim().eq_ignore_ascii_case("Entry template"))
            .map(|s| s.text),
    );
    format!("{}\n", parts.join("\n\n"))
}

/// The note of a template whose text names a collection other than `address`: the new box keeps the
/// template's intro and inherits its other sections when it opens ([`super::readme::compose`]), so
/// its view would send a writer to that collection. `None` when the text names no other one.
fn foreign_address_note(template_body: &str, address: &Address) -> Option<String> {
    let own = address.to_string();
    let sections = split_sections(template_body);
    let parts = std::iter::once(("the intro".to_string(), sections.intro.as_str())).chain(
        sections
            .sections
            .iter()
            .map(|s| (format!("## {}", s.heading), s.text.as_str())),
    );
    let mut named: Vec<String> = Vec::new();
    let mut places: Vec<String> = Vec::new();
    for (place, text) in parts {
        let found: Vec<String> = addresses_in(text)
            .into_iter()
            .filter(|a| *a != own)
            .collect();
        if found.is_empty() {
            continue;
        }
        places.push(place);
        for a in found {
            if !named.contains(&a) {
                named.push(a);
            }
        }
    }
    let (last, rest) = places.split_last()?;
    let places = if rest.is_empty() {
        last.clone()
    } else {
        format!("{} and {last}", rest.join(", "))
    };
    let named = named
        .iter()
        .map(|a| format!("`codescout box {a}`"))
        .collect::<Vec<_>>()
        .join(", ");
    Some(format!(
        "the template names {named} in {places}, not {own}; the box shows that text when it \
         opens: write {places} in its readme for {own}"
    ))
}

/// The collection addresses that `codescout box [--project P] <box>/<collection>` names in `text`, in
/// order, each once. A placeholder (`<box>/<collection>`) and a verb (`check`) are not addresses.
fn addresses_in(text: &str) -> Vec<String> {
    const CALL: &str = "codescout box ";
    let mut found: Vec<String> = Vec::new();
    for (i, _) in text.match_indices(CALL) {
        let mut words = text[i + CALL.len()..].split_whitespace();
        let mut word = words.next();
        if word == Some("--project") {
            words.next();
            word = words.next();
        }
        let Some(word) = word else { continue };
        let word = word.trim_end_matches(['`', '"', '\'', ',', '.', ';', ':', ')']);
        let is_address = word.contains('/')
            && word.split('/').all(|part| {
                !part.is_empty()
                    && part.chars().all(|c| {
                        c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_'
                    })
            });
        if is_address && !found.iter().any(|f| f == word) {
            found.push(word.to_string());
        }
    }
    found
}

/// The target `box new` reads from the key given for `t`: an address, or a bare name, which is the
/// collection in the template's default box, or both box and collection when the template names
/// none. The note says what a default of the template added, when one did.
fn resolve_target(t: &Template, key: Option<&str>) -> Result<(String, Option<String>), String> {
    let name = &t.name;
    if t.singleton {
        return match key {
            None => Ok((name.clone(), None)),
            Some(k) if k == name || k == format!("{name}/{name}") => Ok((name.clone(), None)),
            Some(k) => Err(format!(
                "the template {name} makes one box, with the key {name}; {k:?} is not it (give no key)"
            )),
        };
    }
    // An address always wins; a template with no default box reads a bare name as both box and
    // collection, and needs a key.
    let Some(box_key) = t.default_box.as_deref() else {
        return match key {
            Some(k) => Ok((k.to_string(), None)),
            None => Err(format!(
                "the template {name} needs a key: codescout box new {name} <box>/<collection> --title \"<title>\""
            )),
        };
    };
    let filed = |collection: &str| {
        let target = format!("{box_key}/{collection}");
        let note = format!("the template {name} files in {box_key}: made {target}");
        (target, Some(note))
    };
    match (key, t.default_collection.as_deref()) {
        (Some(k), _) if k.contains('/') => Ok((k.to_string(), None)),
        (Some(k), _) => {
            // A name that is no key is refused as typed, not as the address it would have become.
            address_of(k)?;
            Ok(filed(k))
        }
        (None, Some(collection)) => Ok(filed(collection)),
        (None, None) => Err(format!(
            "the template {name} needs a key, the name of its collection in {box_key}; run codescout box new {name} <name> --title \"<title>\""
        )),
    }
}

/// The argument object of `doc(action="create", kind="collection")` for this template and these
/// arguments, with the address of the new collection: `<box>/<collection>`, or a bare name, which
/// is the collection in the template's default box, or both when the template names none.
pub fn door_input(t: &Template, a: &NewArgs) -> Result<(Address, Value), String> {
    if t.lifetime == Lifetime::Scratch {
        return Err("a scratch box is made by its first codescout box scratch add; run codescout box scratch add --title <title>".into());
    }
    let (given, _) = resolve_target(t, a.key.as_deref())?;
    let address = address_of(&given)?;
    // One rule for every name: `box check` reports a box, group or collection named by a
    // reserved word as unreachable, so `box new` makes none.
    let box_name = ("box", address.box_key.as_str());
    let path_names = address
        .collection
        .segments()
        .iter()
        .map(|k| ("collection", k.as_str()));
    for (what, name) in std::iter::once(box_name).chain(path_names) {
        if let Some(refusal) = reserved_name_refusal(what, name) {
            return Err(refusal);
        }
    }
    if a.exit_when.is_some() && t.lifetime == Lifetime::Ledger {
        return Err("a ledger has no end condition: --exit-when belongs to a stream; drop --exit-when, or give a stream template".into());
    }
    let mut extra = t.extra.clone();
    extra.insert(KEY_LIFETIME.to_string(), json!(t.lifetime.name()));
    extra.insert(KEY_TEMPLATE.to_string(), json!(t.name));
    extra.insert(KEY_TEMPLATE_VERSION.to_string(), json!(t.version));
    if let Some(owner) = &a.owner {
        extra.insert("owner".to_string(), json!(owner));
    }
    if let Some(exit_when) = &a.exit_when {
        extra.insert("exit_when".to_string(), json!(exit_when));
    }
    let rel_path = format!("{}/readme.md", address.dir());
    // `str::replace` reads the template body once: a `{title}` inside the title stays as typed.
    // The title is trimmed once, so `title:` and the heading of the body read the same.
    let title = a.title.trim();
    let body = match t.origin {
        templates::Origin::Builtin | templates::Origin::Repo => own_body(&t.body),
        // A template given by path is not found by name when the box opens: the box keeps a copy.
        templates::Origin::Path => t.body.clone(),
    }
    .replace("{title}", title);
    let input = json!({
        "action": "create",
        "kind": "collection",
        "rel_path": rel_path,
        "title": title,
        "extra": extra,
        "body": body,
    });
    Ok((address, input))
}

/// The address `given` names: `<box>/<collection>`, or a bare name that is the box and the
/// collection both.
fn address_of(given: &str) -> Result<Address, String> {
    match parse_target(given) {
        Ok(Target::Address(address)) => Ok(address),
        Ok(Target::Bare(name)) => Ok(Address {
            box_key: name.clone(),
            collection: CollectionPath::single(name),
        }),
        Err(_) => Err(format!(
            "{given:?} is not a key or an address <box>/<collection>; give lowercase letters, digits and single hyphens, as in notes or work/notes"
        )),
    }
}

/// The refusal of a box or collection name (`what`) that is a reserved word or a core verb name
/// ([`is_reserved_key`]); `None` for any other name.
fn reserved_name_refusal(what: &str, name: &str) -> Option<String> {
    if RESERVED_KEYS.contains(&name) {
        return Some(format!(
            "the {what} name {name:?} is reserved ({}); give another name",
            RESERVED_KEYS.join(", ")
        ));
    }
    is_reserved_key(name).then(|| {
        format!(
            "the {what} name {name:?} is reserved (a core verb name: {}); give another name",
            super::core::CORE
                .iter()
                .map(|v| v.name)
                .collect::<Vec<_>>()
                .join(", ")
        )
    })
}

/// How the answer names the collection `address`: its bare name for a box of the same name, else
/// its address. Either opens it with `codescout box <target>`.
fn target_of(address: &Address) -> String {
    if names_one_name(address) {
        address.collection.to_string()
    } else {
        address.to_string()
    }
}

/// Whether the box and the collection are one name: the collection is one key, the box's own.
fn names_one_name(address: &Address) -> bool {
    address.collection.segments() == std::slice::from_ref(&address.box_key)
}

/// The path of the readme of the box `box_key`.
fn box_readme_rel(box_key: &str) -> String {
    format!("{BOXES_DIR}/{box_key}/readme.md")
}

/// The title a box made by `box new` takes: its key with the first letter upper-cased.
fn box_title(box_key: &str) -> String {
    let mut chars = box_key.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// The argument object of `doc(action="create", kind="box")` for the box readme of `box_key`, and
/// its path and title.
fn box_door_input(box_key: &str) -> (String, String, Value) {
    let rel_path = box_readme_rel(box_key);
    let title = box_title(box_key);
    let mut input = json!({
        "action": "create",
        "kind": "box",
        "rel_path": rel_path,
        "title": title,
        "body": format!("# {title}\n"),
    });
    // A default box carries its filing rule as the summary of its readme: the root view reads it
    // from the frontmatter.
    if let Some(rule) = super::layout::filing_rule(box_key) {
        input["extra"] = json!({ "summary": rule });
    }
    (rel_path, title, input)
}

/// Make the box `args` names, through the `doc` door.
pub async fn create(args: &BoxArgs, cwd: &Path) -> Outcome {
    let json = wants_json(args);
    match make(args, cwd, json).await {
        Ok(done) => done,
        Err(refusal) if !refusal.wrote.is_empty() => {
            failed_after_writing(json, &on_one_line(&refusal.reason), &refusal.wrote)
        }
        Err(refusal) => {
            let reason = on_one_line(&refusal.reason);
            let mut out = not_done(json, &reason);
            // The door counts a template file as a document with a key, unless the repository
            // lists the folder in its key-space file: say so, one line under the refusal.
            if refusal.key_space_hint {
                out.stdout = if json {
                    let v = json!({"done": false, "not_done": reason, "hint": KEY_SPACE_HINT});
                    format!("{v}\n")
                } else {
                    format!("{}{KEY_SPACE_HINT}\n", out.stdout)
                };
            }
            out
        }
    }
}

/// The answer of a make that failed after it wrote `wrote` (exit 1, as the core card says): the
/// reason, then the files, with the one remedy.
fn failed_after_writing(json: bool, reason: &str, wrote: &[String]) -> Outcome {
    let stdout = if json {
        format!(
            "{}\n",
            json!({"done": false, "failed": reason, "wrote": wrote})
        )
    } else {
        format!(
            "failed: {reason}\nwrote: {} (remove it, or run the make again)\n",
            named(wrote)
        )
    };
    Outcome { code: 1, stdout }
}

/// The refusal of a make: its reason, whether the key-space hint goes under it, and the files the
/// make wrote before it failed (empty for a refusal, which writes nothing: exit 2; else exit 1).
/// Only the refusal of the door can carry the hint; the other reasons name a template file as a
/// remedy.
pub(super) struct Refusal {
    pub(super) reason: String,
    pub(super) key_space_hint: bool,
    pub(super) wrote: Vec<String>,
}

impl From<String> for Refusal {
    fn from(reason: String) -> Self {
        Refusal {
            reason,
            key_space_hint: false,
            wrote: Vec::new(),
        }
    }
}

impl From<&str> for Refusal {
    fn from(reason: &str) -> Self {
        Refusal::from(reason.to_string())
    }
}

/// The remedy of a key that a template file already holds. The key gate reads the key-space file
/// from the index and `HEAD`, so the file goes into the same commit as the box.
pub(super) const KEY_SPACE_HINT: &str = "list .codescout/box/templates under exclude in .codescout/key-space.toml: a template file is not a document, and commit that file together with the new box";

/// Whether `reason` names a file of the repository's template folder: a word of it that STARTS
/// with `.codescout/box/templates/` (a word ends at a space, a quote, a comma or a bracket), so
/// `foo/.codescout/box/templates/x.md` is another file.
fn names_a_template_file(reason: &str) -> bool {
    let prefix = format!("{TEMPLATES_DIR}/");
    reason
        .split(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ',' | ';' | '(' | ')'))
        .any(|word| word.starts_with(&prefix))
}

/// Whether the key-space file is untracked or differs from `HEAD` (`git status --porcelain` names
/// it). A git that fails, or a file that is not there, is clean: the make never fails on it.
fn key_space_uncommitted(root: &Path) -> bool {
    let mut git = std::process::Command::new("git");
    // `--no-optional-locks`: the checkout's index is shared with peer sessions, and a status that
    // refreshes it would take its lock (as `open.rs::git_command` does).
    git.arg("--no-optional-locks").arg("-C").arg(root).args([
        "status",
        "--porcelain",
        "--",
        KEY_SPACE_FILE_REL,
    ]);
    for var in crate::util::git_env::GIT_REDIRECTING_ENV {
        git.env_remove(var);
    }
    git.output()
        .ok()
        .filter(|out| out.status.success())
        .is_some_and(|out| !out.stdout.iter().all(u8::is_ascii_whitespace))
}

/// `text` with each line break turned into a space: a refusal is one line.
pub(super) fn on_one_line(text: &str) -> String {
    text.split(['\n', '\r'])
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether `arg` is the path of a template folder and not the name of a template: it holds a `/`
/// or starts with `.`. A name is a key, and a key has neither.
fn is_path(arg: &str) -> bool {
    arg.contains('/') || arg.starts_with('.')
}

/// `reason` with `remedy` after a semicolon, unless the reason names its own remedy already.
fn with_remedy(reason: &str, remedy: &str) -> String {
    if reason.contains("; ") {
        reason.to_string()
    } else {
        format!("{reason}; {remedy}")
    }
}

/// The template of the make: a bundle given by path, or a template given by name, and the note
/// when the name was read as the folder `./<name>`. A bare name that no template has (no
/// template and no broken entry of that name) is read as `./<name>` when that folder of the
/// working directory holds `readme.md`; it then goes through [`by_path`] as `box new ./<name>`
/// does. A template of that name always wins, and a broken entry of that name always refuses.
fn resolve(given: &str, cwd: &Path, root: &Path) -> Result<(Template, Option<String>), String> {
    let loaded = templates::load(root);
    if is_path(given) {
        return by_path(given, cwd, root, &loaded).map(|t| (t, None));
    }
    match by_name(given, &loaded)? {
        Some(found) => Ok((found, None)),
        None if !given.is_empty() && cwd.join(given).join("readme.md").is_file() => {
            by_path(&format!("./{given}"), cwd, root, &loaded).map(|t| {
                (
                    t,
                    Some(format!("read ./{} as the template folder", visible(given))),
                )
            })
        }
        None => {
            let names: Vec<&str> = loaded.templates.iter().map(|t| t.name.as_str()).collect();
            let old = super::root::old_place_pointer(root, TEMPLATES_DIR);
            Err(format!(
                "no template named {given:?}; the templates are: {}{old}",
                names.join(", ")
            ))
        }
    }
}

/// The template `name` of the built-in set or of the templates folder of the repository: `Ok(None)`
/// when no template and no broken entry has that name, and `Err` when a broken entry has it.
fn by_name(name: &str, loaded: &Loaded) -> Result<Option<Template>, String> {
    // A good folder is the template, whatever else of its name is broken (a stray `<name>.md`).
    if let Some(found) = loaded.templates.iter().find(|t| t.name == name) {
        return Ok(Some(found.clone()));
    }
    // A broken folder is `<name>/`, a stray file `<name>.md`: either one claims the name.
    if let Some((entry, reason)) = loaded
        .broken
        .iter()
        .find(|(f, _)| f == &format!("{name}/") || f == &format!("{name}.md"))
    {
        let reason = with_remedy(
            reason,
            "fix or delete it in the templates folder of the repository",
        );
        return Err(format!("the template {name} is broken ({entry}): {reason}"));
    }
    Ok(None)
}

/// The bundle in the folder `given`, read from the folder of the call and taken by its canonical
/// path: `./recon/`, a link to the folder and the plain path are one bundle, named by its folder.
fn by_path(given: &str, cwd: &Path, root: &Path, loaded: &Loaded) -> Result<Template, String> {
    let real = std::fs::canonicalize(cwd.join(given)).map_err(|e| {
        format!("cannot read the template folder {given}: {e}; give the path of a folder with readme.md in it")
    })?;
    if !real.is_dir() {
        return Err(format!(
            "{given} is not a folder; give the path of a folder with readme.md in it"
        ));
    }
    let name = real.file_name().and_then(|n| n.to_str()).ok_or_else(|| {
        format!("the folder {given} has no name that is a key; rename the bundle folder")
    })?;
    if let Err(e) = Key::parse(name) {
        return Err(format!(
            "the bundle folder name {name:?} is not a key ({e}); rename the bundle folder"
        ));
    }
    refuse_a_clash(name, &real, root, loaded)?;
    templates::read_bundle(&real, name, Origin::Path).map_err(|reason| {
        format!(
            "the bundle {given} is broken: {}",
            with_remedy(&reason, "fix it in its folder")
        )
    })
}

/// Refuse a bundle whose name is also the name of a template, so that a box made from it cannot be
/// told from a box made from the other one. A built-in name always clashes; the folder of a
/// repository template does not clash with itself (`box new .codescout/box/templates/adr k` is
/// `box new adr k`).
fn refuse_a_clash(name: &str, real: &Path, root: &Path, loaded: &Loaded) -> Result<(), String> {
    let is_repo_folder = std::fs::canonicalize(root.join(TEMPLATES_DIR).join(name))
        .is_ok_and(|folder| folder == real);
    let builtin = loaded
        .templates
        .iter()
        .any(|t| t.name == name && t.origin == Origin::Builtin);
    let repo = loaded
        .templates
        .iter()
        .any(|t| t.name == name && t.origin == Origin::Repo)
        || loaded
            .broken
            .iter()
            .any(|(e, _)| e == &format!("{name}/") || e == &format!("{name}.md"));
    let home = if builtin {
        "built in".to_string()
    } else if repo && !is_repo_folder {
        format!("in {TEMPLATES_DIR}")
    } else {
        return Ok(());
    };
    Err(format!(
        "a template named {name} is already {home}; rename the bundle folder"
    ))
}

/// What a copy wrote: the files, and the folders it had to make (shallowest first).
#[derive(Debug, Default)]
struct Copied {
    files: Vec<PathBuf>,
    dirs: Vec<PathBuf>,
}

impl Copied {
    /// Remove the files, then the folders this copy made, deepest first and only when empty: a
    /// folder that held a file before the copy, or holds one now, stays (that is no failure). The
    /// paths that could not be removed, for any other reason, are returned: they stay on disk.
    fn undo(self) -> Vec<PathBuf> {
        let mut left = Vec::new();
        for file in &self.files {
            if let Err(e) = std::fs::remove_file(file) {
                if e.kind() != std::io::ErrorKind::NotFound {
                    left.push(file.clone());
                }
            }
        }
        for dir in self.dirs.iter().rev() {
            if let Err(e) = std::fs::remove_dir(dir) {
                if !matches!(
                    e.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::DirectoryNotEmpty
                ) {
                    left.push(dir.clone());
                }
            }
        }
        left
    }
}

/// `reason`, and when the undo left `left` on disk, the clause that says which paths to remove.
fn with_leftovers(reason: String, root: &Path, left: &[PathBuf]) -> String {
    if left.is_empty() {
        return reason;
    }
    let paths: Vec<String> = left.iter().map(|p| rel_of(root, p)).collect();
    format!("{reason}; also remove {} by hand", named(&paths))
}

/// At most [`LEFT_OUT_SHOWN`] of `items` on one line, then `and <n> more`.
fn named(items: &[String]) -> String {
    let mut text = items
        .iter()
        .take(LEFT_OUT_SHOWN)
        .map(|f| visible(f))
        .collect::<Vec<_>>()
        .join(", ");
    if let Some(more) = items.len().checked_sub(LEFT_OUT_SHOWN).filter(|n| *n > 0) {
        text.push_str(&format!(" and {more} more"));
    }
    text
}

/// `path` relative to `root`, as text.
fn rel_of(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned()
}

/// The folder the verbs of the collection `address` are copied to,
/// `docs/boxes/<box>/<collection>/scripts` (the root ledger's verbs are the root scripts).
fn bundle_dir(root: &Path, address: &Address) -> PathBuf {
    names::scripts_dir(root, Some(address))
}

/// Where the bundle file `rel` (`scripts/<rest>`) is copied: `<rest>` below [`bundle_dir`], so the
/// root ledger's files go to `docs/boxes/scripts/` and every other collection's to its own
/// `scripts/` folder.
fn destination(root: &Path, address: &Address, rel: &str) -> PathBuf {
    bundle_dir(root, address).join(rel.strip_prefix("scripts/").unwrap_or(rel))
}

/// Refuse, before anything is written: a link among the folders the copy goes through, `docs`
/// down to the folder of the tests, whatever it points at (outside the repository the copy would
/// write there, inside it into the scripts of another collection); and a file that exists where a
/// copy would write one (for the root ledger, a root verb of the same name). A template with no
/// files writes none.
fn check_destinations(root: &Path, address: &Address, t: &Template) -> Result<(), String> {
    if t.files.is_empty() {
        return Ok(());
    }
    for file in &t.files {
        let dest = destination(root, address, &file.rel);
        let below = dest.strip_prefix(root).unwrap_or(&dest);
        let mut at = root.to_path_buf();
        for part in below.parent().into_iter().flat_map(Path::components) {
            at.push(part);
            if at
                .symlink_metadata()
                .is_ok_and(|m| m.file_type().is_symlink())
            {
                return Err(format!(
                    "{} is a link, and the copy would write through it; replace the link with the folder itself",
                    rel_of(root, &at)
                ));
            }
        }
    }
    match t
        .files
        .iter()
        .map(|f| destination(root, address, &f.rel))
        .find(|dest| dest.symlink_metadata().is_ok())
    {
        Some(dest) => Err(format!(
            "{} already exists; give another name",
            rel_of(root, &dest)
        )),
        None => Ok(()),
    }
}

/// The refusal of an address whose readme key another collection holds, or `None`. The key is
/// the box and the path joined by `-`, so `harness/evals-cm` and `harness/evals/cm` share one.
/// `except` is a collection that does not count as a holder: the source of a move.
pub(super) fn readme_key_refusal(
    root: &Path,
    address: &Address,
    except: Option<&Address>,
) -> Option<String> {
    let key = address.readme_key();
    collection_addresses(root)
        .into_iter()
        .find(|other| Some(other) != except && other != address && other.readme_key() == key)
        .map(|holder| {
            format!("{address} has the readme key {key}, which {holder} already holds; choose another name")
        })
}

/// Refuse a make of a collection whose folder holds anything. The door is looser: it ignores a
/// `scripts/` folder in a collection folder it writes the readme into; `box new` refuses any
/// non-empty folder, `scripts/` included. Checked for every template, before the
/// box readme and the copies are written: a repeat of a make would otherwise write them, be refused
/// by the door, and its remedy would lead an agent to move the verbs of the collection that is
/// there.
fn check_box_is_free(root: &Path, address: &Address) -> Result<(), String> {
    let dir = address.dir();
    let path = root.join(&dir);
    let taken = match path.symlink_metadata() {
        Err(_) => false,
        Ok(m) if m.is_dir() => std::fs::read_dir(&path).map_or(true, |mut e| e.next().is_some()),
        Ok(_) => true,
    };
    if taken {
        return Err(format!(
            "the collection {address} exists ({dir} holds files); give another name"
        ));
    }
    Ok(())
}

/// Refuse a new box or collection name that is the name of a root verb
/// (`docs/boxes/scripts/<name>.py`): `codescout box <name>` would open the box and never run
/// the verb again. A name a box or a collection has already hides the verb, and is left as it is.
fn check_root_verbs(root: &Path, address: &Address) -> Result<(), String> {
    for (what, name) in [
        ("box", address.box_key.as_str()),
        ("collection", address.collection.leaf().as_str()),
    ] {
        if names::names_a_box(root, name) {
            continue;
        }
        if let Some(verb) = names::script(root, None, name) {
            return Err(format!(
                "the {what} name {name:?} is the root verb {}; give another name",
                rel_of(root, &verb.path)
            ));
        }
    }
    Ok(())
}

/// The note when other boxes hold a collection named as the new one: a bare name then names more
/// than one collection. It says where the bare name goes: to the holder in [`DEFAULT_BOX`] when
/// there is one, else nowhere (the address is needed). `None` when no other box holds it.
fn second_holder_note(root: &Path, address: &Address) -> Option<String> {
    let others: Vec<Address> = collection_addresses(root)
        .into_iter()
        .filter(|a| a.collection == address.collection && a.box_key != address.box_key)
        .collect();
    if others.is_empty() {
        return None;
    }
    let default = others
        .iter()
        .chain(std::iter::once(address))
        .find(|a| a.box_key.as_str() == DEFAULT_BOX);
    let what_to_do = match default {
        Some(d) => format!("the bare name goes to {d}"),
        None => format!("where a bare name is read, write the address {address}"),
    };
    Some(format!(
        "{} {} the collection name {} too; {what_to_do}",
        others
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(", "),
        if others.len() == 1 { "holds" } else { "hold" },
        address.collection
    ))
}

/// Make `dir` and the folders above it that are missing, noting each one made in `made`.
fn make_dirs(dir: &Path, made: &mut Vec<PathBuf>) -> std::io::Result<()> {
    let mut missing = Vec::new();
    let mut at = dir;
    while at.symlink_metadata().is_err() {
        missing.push(at.to_path_buf());
        match at.parent() {
            Some(parent) => at = parent,
            None => break,
        }
    }
    for folder in missing.into_iter().rev() {
        std::fs::create_dir(&folder)?;
        made.push(folder);
    }
    Ok(())
}

/// Copy the files of `t` (`scripts/...`) into [`bundle_dir`] of the collection `address`, as new
/// files. A copy that fails removes what it wrote, and returns the reason (with the paths the undo
/// could not remove, when there are any).
fn copy_bundle(root: &Path, address: &Address, t: &Template) -> Result<Copied, String> {
    let mut copied = Copied::default();
    if t.files.is_empty() {
        return Ok(copied);
    }
    for file in &t.files {
        let dest = destination(root, address, &file.rel);
        let wrote = dest
            .parent()
            .map_or(Ok(()), |dir| make_dirs(dir, &mut copied.dirs))
            .and_then(|()| {
                let mut out = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&dest)?;
                copied.files.push(dest.clone());
                out.write_all(&file.bytes)
            });
        if let Err(e) = wrote {
            let left = copied.undo();
            let reason = format!(
                "cannot copy {} to {}: {e}; fix that path and run it again",
                file.rel,
                rel_of(root, &dest)
            );
            return Err(with_leftovers(reason, root, &left));
        }
    }
    Ok(copied)
}

/// The most files a bundle leaves out that the answer names.
const LEFT_OUT_SHOWN: usize = 5;

/// The note about the files of the bundle outside `scripts/`, at most
/// [`LEFT_OUT_SHOWN`] of them named; `None` when there are none.
fn left_out_note(left_out: &[String]) -> Option<String> {
    if left_out.is_empty() {
        return None;
    }
    Some(format!("not copied, outside scripts/: {}", named(left_out)))
}

/// The `doc` door call of the make: write the readme of the box. The make holds the write lock.
async fn through_the_door(
    ctx: &crate::librarian::tools::ToolContext,
    input: &Value,
) -> Result<(), String> {
    let answer = crate::cli::call::call_doc_under_lock(ctx, input.clone()).await;
    if answer.code != 0 {
        let error = serde_json::from_str::<Value>(&answer.stdout)
            .ok()
            .and_then(|v| v.get("error").and_then(Value::as_str).map(str::to_string))
            .unwrap_or(answer.stdout);
        return Err(error);
    }
    Ok(())
}

/// Take the project write lock for a make in `root`. What refuses every write is refused first, so
/// that a repository that never adopted codescout gets no lock file: writes that are off, and a
/// checkout that has not opted in and cannot be given the line ([`super::files::can_opt_in`]).
async fn lock_the_make(
    ctx: &crate::librarian::tools::ToolContext,
    root: &Path,
) -> Result<crate::agent::WriteGuard, String> {
    let said = |e: anyhow::Error| match e
        .downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>()
    {
        Some(refusal) => refusal.message.clone(),
        None => match e.downcast_ref::<crate::error::RecoverableError>() {
            Some(refusal) => refusal.message.clone(),
            None => format!("{e:#}"),
        },
    };
    crate::cli::call::refuse_when_writes_are_off(ctx, "doc").map_err(said)?;
    if !super::files::can_opt_in(root) {
        crate::librarian::tools::derived_checkout_for_write(ctx).map_err(said)?;
    }
    crate::cli::write_lock::take(ctx, "box new")
        .await
        .map_err(said)
}

/// What a make leaves behind, for the answer: the collection made, the box readme when the make
/// wrote one, the files copied, and what the commit of it holds besides.
pub(super) struct Made {
    pub(super) root: PathBuf,
    pub(super) rel_path: String,
    /// The collection made, as `box new` was given it: an address, or the bare name of a box and
    /// collection that share it.
    pub(super) target: String,
    pub(super) address: Address,
    /// The box readme the make wrote (the box had none), and its title.
    pub(super) made_box: Option<(String, String)>,
    pub(super) name: String,
    pub(super) written: Vec<String>,
    pub(super) verbs: Vec<String>,
    pub(super) notes: Vec<String>,
    /// The note of the lines added to `.gitignore` ([`super::files::gitignore_lines`]), apart
    /// from `notes` so that a step that forwards only it does not read note texts.
    pub(super) gitignore_note: Option<String>,
    pub(super) also_commit: Vec<String>,
}

impl Made {
    /// Tell `guard` the files of the make.
    pub(super) fn tell(&self, guard: &BranchGuard<'_>) {
        guard.wrote(self.made_box.as_ref().map(|(rel, _)| rel).as_slice());
        guard.wrote(&[&self.rel_path]);
        guard.wrote(&self.written);
        for rel in &self.also_commit {
            guard.carries(rel);
        }
    }
}

/// The make itself. `Err` is the reason of a refusal, before or after the door. The order keeps a
/// make from leaving half a collection: everything is read and checked first (the door's own checks
/// of the collection too), the verbs and tests are copied next, and the readmes go through the
/// door last (the box readme first, when the box has none), so a refusal of the door is undone by
/// removing the copies. What fails after the box readme was written names it (exit 1).
pub(super) async fn make_box(args: &BoxArgs, cwd: &Path) -> Result<Made, Refusal> {
    // Before the project and the template are looked up: a `--project` among the template's
    // arguments is refused with where it goes, wherever the make would have failed first.
    if has_project_flag(&args.args) {
        return Err(project_placement_refusal(PARSE_FLAGS).into());
    }
    let root = super::project_root(args, cwd).map_err(|e| format!("{e:#}"))?;
    let given = args.verb.as_deref().ok_or("`new` needs a template name")?;
    let (template, read_note) = resolve(given, cwd, &root)?;
    let name = template.name.as_str();
    let (new_args, parse_notes) = parse_args(&args.args)?;
    let mut notes: Vec<String> = read_note.into_iter().chain(parse_notes).collect();
    let (address, input) = door_input(&template, &new_args)?;
    // The check that `codescout call doc` makes of its input: a title with an ESC would reach the
    // terminal of every reader of the box. Only of what the caller typed: the text of a template is a
    // file, where a tab or a CRLF is no slip.
    let typed = json!({
        "title": new_args.title,
        "owner": new_args.owner,
        "exit_when": new_args.exit_when,
    });
    if let Some(hit) = crate::cli::text_fields::find_control_escape(&typed) {
        return Err(crate::cli::text_fields::guard_refusal("doc", &hit).0.into());
    }
    // `door_input` has read the same key, and cannot return a note: the one of a default is here.
    notes.extend(resolve_target(&template, new_args.key.as_deref())?.1);
    let target = target_of(&address);
    let rel_path = input["rel_path"].as_str().unwrap_or_default().to_string();
    check_root_verbs(&root, &address)?;
    check_box_is_free(&root, &address)?;
    if let Some(refusal) = readme_key_refusal(&root, &address, None) {
        return Err(refusal.into());
    }
    check_destinations(&root, &address, &template)?;
    // Every check of the collection that writes nothing (its arguments, its folder, its schema,
    // the key of its readme), before the box readme is written: a refusal leaves nothing written.
    if let Err(e) = crate::librarian::tools::create_lifecycle::check_collection(&root, &input) {
        let reason = format!("{e:#}");
        return Err(Refusal {
            key_space_hint: names_a_template_file(&reason),
            reason,
            wrote: Vec::new(),
        });
    }
    // From here to the end, the make is one step for every other writer of the checkout: a second
    // make waits, and then finds what this one wrote.
    let ctx = super::write::context_of(&root)
        .await
        .map_err(|e| format!("{e:#}"))?;
    let _lock = lock_the_make(&ctx, &root).await?;
    check_box_is_free(&root, &address)?;
    let box_key = address.box_key.as_str();
    let new_box =
        (!has_readme(&root.join(BOXES_DIR).join(box_key))).then(|| box_door_input(box_key));
    notes.extend(second_holder_note(&root, &address));
    let copied = copy_bundle(&root, &address, &template)?;
    // The first box of a repository opts it in to the derived index, which the door asks for. A
    // refusal that leaves nothing written takes the line out again.
    let opt_in = super::files::add_opt_in(&root);
    if let Some((_, _, box_input)) = &new_box {
        if let Err(reason) = through_the_door(&ctx, box_input).await {
            let left = copied.undo();
            if let Some(line) = opt_in {
                line.undo();
            }
            let reason = with_leftovers(reason, &root, &left);
            return Err(Refusal {
                key_space_hint: names_a_template_file(&reason),
                reason,
                wrote: Vec::new(),
            });
        }
    }
    if let Err(reason) = through_the_door(&ctx, &input).await {
        // Only what the checks above cannot see fails here (a file system error, or a change made
        // outside codescout). The box readme, when this make wrote it, is named: exit 1.
        let left = copied.undo();
        // The door speaks of its one file; this make has written the box readme before it.
        let reason = match reason.strip_suffix("; nothing was written") {
            Some(said) if new_box.is_some() => said.to_string(),
            _ => reason,
        };
        let mut reason = with_leftovers(reason, &root, &left);
        match opt_in {
            // The box readme stays, and a write to it needs the line.
            Some(_) if new_box.is_some() => {
                reason = format!("{reason}; {}", super::files::OptIn::NOTE)
            }
            Some(line) => line.undo(),
            None => {}
        }
        return Err(Refusal {
            key_space_hint: names_a_template_file(&reason),
            reason,
            wrote: new_box.map(|(box_rel, _, _)| box_rel).into_iter().collect(),
        });
    }
    let written: Vec<String> = copied.files.iter().map(|f| rel_of(&root, f)).collect();
    let verbs: Vec<String> = templates::verbs(&template)
        .into_iter()
        .map(String::from)
        .collect();
    if template.version_defaulted {
        notes.push(format!(
            "the template {name} has no version; taken as {}",
            template.version
        ));
    }
    notes.extend(left_out_note(&template.left_out));
    notes.extend(foreign_address_note(&template.body, &address));
    // The key gate reads the key-space file from the index, so a change of it that is not
    // committed yet goes into the commit of the box.
    let mut also_commit: Vec<String> = if key_space_uncommitted(&root) {
        vec![KEY_SPACE_FILE_REL.to_string()]
    } else {
        Vec::new()
    };
    // The local files of a collection (`.hidden/`) are never committed: the repository ignores the
    // folder from the first collection on. A failure is a note; the collection is made.
    let collection_dir = Path::new(&rel_path)
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (appended, gitignore_note) =
        super::files::gitignore_lines(&root, &collection_dir, opt_in.is_some());
    if appended {
        also_commit.push(".gitignore".to_string());
    }
    notes.extend(super::files::untracked_write_locks_note(&root));
    Ok(Made {
        root,
        rel_path,
        target,
        address,
        made_box: new_box.map(|(box_rel, title, _)| (box_rel, title)),
        name: name.to_string(),
        written,
        verbs,
        notes,
        gitignore_note,
        also_commit,
    })
}

/// The answer of a make, as text or as JSON.
fn render_made(made: &Made, cwd: &Path, json: bool, guard: &BranchGuard<'_>) -> Outcome {
    let Made {
        root,
        rel_path,
        target,
        address,
        made_box,
        name,
        written,
        verbs,
        notes,
        gitignore_note,
        also_commit,
    } = made;
    // The paths are relative to the git root, and git reads a pathspec from the directory it runs
    // in: from any other directory (a subfolder, or `--project` at another repository) the lines
    // carry `git -C <root>`.
    let from_root = is_at_root(root, cwd);
    made.tell(guard);
    let refusal = guard.refusal();
    let scripts = bundle_dir(root, address);
    let stdout = if json {
        let mut v = json!({"schema_version": super::READ_SCHEMA_VERSION, "done": true, "address": address.to_string(), "rel_path": rel_path, "template": name});
        if let Some((box_rel, title)) = made_box {
            v["made_box"] = json!({"rel_path": box_rel, "title": title});
        }
        if !verbs.is_empty() {
            v["verbs"] = json!(verbs);
            v["files"] = json!(written);
        }
        if !also_commit.is_empty() {
            v["also_commit"] = json!(also_commit);
        }
        if !from_root {
            v["root"] = json!(root.to_string_lossy());
        }
        if let Some(why) = &refusal {
            v["commit_not_printed"] = json!(why);
        }
        format!("{v}\n")
    } else {
        // A path with a control character (a unix file name may hold one) is never printed raw:
        // the commit line names the folder of the copy instead.
        let commit_files: Vec<String> = if written.iter().any(|p| p.chars().any(char::is_control)) {
            vec![rel_of(root, &scripts)]
        } else {
            written.clone()
        };
        let paths: Vec<&str> = made_box
            .iter()
            .map(|(box_rel, _)| box_rel.as_str())
            .chain(std::iter::once(rel_path.as_str()))
            .chain(commit_files.iter().map(String::as_str))
            .chain(also_commit.iter().map(String::as_str))
            .collect();
        let what = if names_one_name(address) {
            "box"
        } else {
            "collection"
        };
        let (add, commit) = commit_commands(
            root,
            from_root,
            &paths,
            &format!("docs(trackers): the {what} {target}, made from the template {name}"),
        );
        let box_line = match made_box {
            Some((box_rel, title)) => format!(
                "made the box {} (title {title:?}); change its title in {box_rel}\n",
                address.box_key
            ),
            None => String::new(),
        };
        let copy_line = if verbs.is_empty() {
            String::new()
        } else {
            format!(
                "copied:     {} {} and their tests to {}/\n",
                if verbs.len() == 1 { "verb" } else { "verbs" },
                verbs
                    .iter()
                    .map(|v| visible(v))
                    .collect::<Vec<_>>()
                    .join(", "),
                rel_of(root, &scripts)
            )
        };
        // The note of the `.gitignore` line may warn that the commit line takes other changes of
        // the file; the warning says to read the diff first, so it stands before that line.
        let hidden_line = gitignore_note
            .as_ref()
            .map(|n| format!("note: {n}\n"))
            .unwrap_or_default();
        format!(
            concat!(
                "created {rel} from template {name}\n",
                "{box_line}",
                "{copy}",
                "open it:    codescout box {target}\n",
                "{hidden}",
                "{commit_it}",
            ),
            rel = rel_path,
            box_line = box_line,
            copy = copy_line,
            hidden = hidden_line,
            name = name,
            target = target,
            commit_it = match &refusal {
                Some(why) => format!("no commit line: {why}\n"),
                None => format!("commit it:  {add}\n            {commit}\n"),
            },
        )
    };
    // In text the note of the `.gitignore` line stands above the commit line; in JSON it comes last
    // among the notes, where it stood.
    let all: Vec<String> = if json {
        notes.iter().chain(gitignore_note).cloned().collect()
    } else {
        notes.clone()
    };
    super::read::with_notes(Outcome { code: 0, stdout }, &all, json)
}

/// The make and its answer.
async fn make(args: &BoxArgs, cwd: &Path, json: bool) -> Result<Outcome, Refusal> {
    let root = super::project_root(args, cwd).map_err(|e| format!("{e:#}"))?;
    let guard = BranchGuard::new(&root);
    guard.before_write();
    let made = make_box(args, cwd).await?;
    let out = render_made(&made, cwd, json, &guard);
    guard.say(&mut std::io::stderr());
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;

    fn a(args: &[&str]) -> Vec<String> {
        args.iter().map(|s| s.to_string()).collect()
    }
    fn worklog() -> Template {
        templates::builtin()
            .into_iter()
            .find(|t| t.name == "worklog")
            .expect("the built-in worklog template")
    }
    fn args_of(key: Option<&str>, title: &str) -> NewArgs {
        NewArgs {
            key: key.map(str::to_string),
            title: title.into(),
            owner: None,
            exit_when: None,
        }
    }

    #[test]
    fn parse_args_takes_a_key_and_the_flags_and_refuses_the_rest() {
        assert_eq!(
            parse_args(&a(&["my-stream", "--title", "My stream", "--owner", "me"]))
                .unwrap()
                .0,
            NewArgs {
                key: Some("my-stream".into()),
                title: "My stream".into(),
                owner: Some("me".into()),
                exit_when: None
            }
        );
        assert_eq!(parse_args(&a(&["--title", "T"])).unwrap().0.key, None);
        assert_eq!(
            parse_args(&a(&["k", "--title", "T", "--json"]))
                .unwrap()
                .0
                .key
                .as_deref(),
            Some("k")
        );
        assert_eq!(
            parse_args(&a(&["--exit-when", "never", "--title", "T", "k"]))
                .unwrap()
                .0
                .exit_when
                .as_deref(),
            Some("never")
        );
        // An unknown flag (its value would be read as the key), a second key, and a box with
        // neither a title nor a key have no reading.
        for bad in [
            &["--owner", "me"][..],
            &["k", "--title", "T", "--colour", "red"][..],
            &["k", "second", "--title", "T"][..],
        ] {
            let err = parse_args(&a(bad)).unwrap_err();
            assert!(err.contains("--title"), "{bad:?}: {err}");
        }
    }

    #[test]
    fn a_make_written_another_way_is_read_as_meant_and_says_so() {
        // No title: the key is the title.
        let (p, n) = parse_args(&a(&["my-stream"])).unwrap();
        assert_eq!(p.title, "my-stream");
        assert_eq!(n, ["no --title was given; the key my-stream is the title"]);
        // A title given twice keeps the last; a flag with no value is ignored, and the next flag is
        // read as itself.
        let (p, n) = parse_args(&a(&["k", "--title", "A", "--title", "B", "--owner"])).unwrap();
        assert_eq!((p.title.as_str(), p.owner), ("B", None));
        assert_eq!(
            n,
            [
                "--title was given twice; used the last, B, and not A",
                "--owner had no value; ignored"
            ]
        );
        let (p, n) = parse_args(&a(&["k", "--title", "--owner", "me"])).unwrap();
        assert_eq!((p.title.as_str(), p.owner.as_deref()), ("k", Some("me")));
        assert_eq!(
            n,
            [
                "--title had no value; ignored",
                "no --title was given; the key k is the title"
            ]
        );
    }

    #[test]
    fn door_input_builds_the_create_call_of_a_stream() {
        let args = NewArgs {
            key: Some("my-stream/my-stream".into()),
            title: "My stream".into(),
            owner: Some("me".into()),
            exit_when: None,
        };
        let (key, v) = door_input(&worklog(), &args).unwrap();
        assert_eq!(key.to_string(), "my-stream/my-stream");
        assert_eq!(v["action"], "create");
        assert_eq!(v["kind"], "collection");
        assert_eq!(v["rel_path"], "docs/boxes/my-stream/my-stream/readme.md");
        assert_eq!(v["title"], "My stream");
        assert_eq!(v["extra"]["template"], "worklog");
        assert_eq!(v["extra"]["owner"], "me");
        assert_eq!(v["extra"]["exit_when"], "every entry is terminal");
        assert_eq!(v["extra"]["lifetime"], "stream");
        assert!(v["extra"].get("summary").is_none());
        assert!(v["body"].as_str().unwrap().starts_with("# My stream\n"));
    }
    #[test]
    fn door_input_of_issues_makes_the_bugs_box_path() {
        let issues = templates::builtin()
            .into_iter()
            .find(|t| t.name == "issues")
            .expect("the built-in issues template");
        let (key, v) = door_input(&issues, &args_of(Some("bugs/bugs"), "Bugs")).unwrap();
        assert_eq!(key.to_string(), "bugs/bugs");
        assert_eq!(v["kind"], "collection");
        assert_eq!(v["rel_path"], "docs/boxes/bugs/bugs/readme.md");
        assert_eq!(v["extra"]["lifetime"], "ledger");
        assert_eq!(v["extra"]["template"], "issues");
        assert!(v["extra"].get("exit_when").is_none());
        assert!(v["body"].as_str().unwrap().starts_with("# Bugs\n"));
    }

    /// The readme a `box new` of `issues` writes names the type and spells none of its keys.
    #[test]
    fn box_new_issues_writes_a_readme_that_names_the_bug_type() {
        let (_, v) = door_input(&issues(), &args_of(Some("bugs"), "Bugs")).unwrap();
        let extra: std::collections::BTreeMap<String, Value> =
            serde_json::from_value(v["extra"].clone()).unwrap();
        let readme = crate::librarian::lifecycle::collection::collection_readme(
            "Bugs",
            &extra,
            v["body"].as_str().unwrap(),
        )
        .unwrap();
        assert!(readme.contains("\ntype: bug\n"), "{readme}");
        for key in crate::librarian::lifecycle::types::TYPE_KEYS {
            assert!(!readme.contains(&format!("\n{key}:")), "{key}: {readme}");
        }
    }

    #[test]
    fn exit_when_of_the_call_replaces_the_one_of_the_template() {
        let args = NewArgs {
            exit_when: Some("the quarter ends".into()),
            ..args_of(Some("k"), "T")
        };
        let (_, v) = door_input(&worklog(), &args).unwrap();
        assert_eq!(v["extra"]["exit_when"], "the quarter ends");
    }

    #[test]
    fn the_title_is_put_in_once_and_never_expanded_again() {
        let title = "A {title} of \"quotes\" and $HOME";
        let (_, v) = door_input(&worklog(), &args_of(Some("k"), title)).unwrap();
        assert!(v["body"]
            .as_str()
            .unwrap()
            .starts_with(&format!("# {title}\n")));
        assert_eq!(v["title"], title);
    }

    #[test]
    fn the_title_is_trimmed_once_for_the_header_and_the_body() {
        let (_, v) = door_input(&worklog(), &args_of(Some("k"), "  T \t")).unwrap();
        assert_eq!(v["title"], "T");
        assert!(v["body"].as_str().unwrap().starts_with("# T\n"));
    }

    #[test]
    fn the_hint_names_only_a_holder_that_starts_with_the_template_folder() {
        let door = |holders: &str| {
            format!(
                "the new collection docs/boxes/notes/notes/readme.md has the key \"notes\", \
                 which {holders} already has (keys are repository-wide); give the collection another folder name, or move or remove the holder named above when it is an old document"
            )
        };
        assert!(names_a_template_file(&door(
            ".codescout/box/templates/notes/readme.md"
        )));
        assert!(names_a_template_file(&door(
            "docs/notes.md, .codescout/box/templates/notes/readme.md"
        )));
        assert!(names_a_template_file(&door(
            "\".codescout/box/templates/notes/readme.md\""
        )));
        assert!(!names_a_template_file(&door(
            "foo/.codescout/box/templates/notes/readme.md"
        )));
        assert!(!names_a_template_file(&door("docs/notes.md")));
        assert!(!names_a_template_file(
            "the key is in the .codescout/box/templates folder"
        ));
    }

    /// Every refusal of `door_input` and `parse_args` is one line with a `; <what to do>` part.
    #[test]
    fn each_refusal_has_a_remedy_after_a_semicolon() {
        let mut ledger = worklog();
        ledger.lifetime = Lifetime::Ledger;
        let mut single = worklog();
        single.singleton = true;
        let mut scratch = worklog();
        scratch.lifetime = Lifetime::Scratch;
        for (what, err) in [
            ("scratch", door_input(&scratch, &args_of(Some("k"), "T"))),
            (
                "exit-when",
                door_input(
                    &ledger,
                    &NewArgs {
                        exit_when: Some("x".into()),
                        ..args_of(Some("k"), "T")
                    },
                ),
            ),
            (
                "reserved",
                door_input(&worklog(), &args_of(Some("new"), "T")),
            ),
            (
                "singleton",
                door_input(&single, &args_of(Some("other"), "T")),
            ),
        ] {
            let err = err.unwrap_err();
            assert!(err.contains("; ") && !err.contains('\n'), "{what}: {err}");
        }
        for bad in [&["--owner", "me"][..], &["k", "--colour", "x"]] {
            let err = parse_args(&a(bad)).unwrap_err();
            assert!(err.contains("; ") && !err.contains('\n'), "{bad:?}: {err}");
        }
    }

    #[test]
    fn project_in_the_arguments_of_the_template_says_where_it_goes() {
        let err = parse_args(&a(&["x", "--title", "T", "--project", "d"])).unwrap_err();
        assert!(
            err.contains("--project") && err.contains("before the template name"),
            "{err}"
        );
        assert!(NEW_USAGE.contains("--project <dir> goes before the template name"));
    }

    /// The usage and the remedy spell the template folder as a literal. This test ties each
    /// literal to [`TEMPLATES_DIR`], so a change of the folder fails here and not in an agent's turn.
    // mutation: change a character of the literal `.codescout/box/templates` in `NEW_USAGE`.
    #[test]
    fn the_texts_that_name_the_template_folder_name_templates_dir() {
        assert!(
            NEW_USAGE.contains(&format!(
                "a folder {TEMPLATES_DIR}/<name>/ of the repository"
            )),
            "NEW_USAGE does not name {TEMPLATES_DIR}/<name>/"
        );
        assert!(
            NEW_USAGE.contains(&format!("needs {TEMPLATES_DIR} under exclude")),
            "NEW_USAGE does not name {TEMPLATES_DIR} in its singleton line"
        );
        assert!(
            KEY_SPACE_HINT.contains(&format!("list {TEMPLATES_DIR} under exclude")),
            "KEY_SPACE_HINT does not name {TEMPLATES_DIR}"
        );
    }

    #[test]
    fn project_with_an_equals_sign_in_the_arguments_says_where_it_goes_too() {
        for bad in [
            &["x", "--title", "T", "--project=d"][..],
            &["--project=d", "x", "--title", "T"][..],
        ] {
            let err = parse_args(&a(bad)).unwrap_err();
            assert!(
                err.contains("--project is not a flag") && err.contains("before the template name"),
                "{bad:?}: {err}"
            );
        }
        // The text of the make is the text of `parse_args`: one function builds both.
        assert_eq!(
            parse_args(&a(&["x", "--title", "T", "--project", "d"])).unwrap_err(),
            project_placement_refusal(PARSE_FLAGS)
        );
        assert_eq!(
            parse_args(&a(&["x", "--title", "T", "--project=d"])).unwrap_err(),
            project_placement_refusal(PARSE_FLAGS)
        );
    }

    #[test]
    fn a_project_flag_is_found_at_a_flag_position_and_not_in_a_value() {
        assert!(has_project_flag(&a(&[
            "k",
            "--title",
            "T",
            "--project",
            "d"
        ])));
        assert!(has_project_flag(&a(&["k", "--title", "T", "--project=d"])));
        assert!(has_project_flag(&a(&["--project", "d", "k"])));
        // A title, an owner and an end condition may be any text.
        assert!(!has_project_flag(&a(&["k", "--title", "--project"])));
        assert!(!has_project_flag(&a(&[
            "k",
            "--owner",
            "--project=x",
            "--title",
            "T"
        ])));
        assert!(!has_project_flag(&a(&[
            "k",
            "--title",
            "my --project notes"
        ])));
        assert!(!has_project_flag(&a(&["k", "--title", "T", "--projects"])));
    }

    /// The root of the printed `git -C`, read back by a shell: one word, the same bytes.
    #[cfg(unix)]
    #[test]
    fn the_quoted_root_is_read_back_by_a_shell_as_the_same_bytes() {
        use std::os::unix::ffi::OsStrExt;
        let roots = [
            "/tmp/plain/repo",
            "/tmp/with space/repo",
            "/tmp/it's/repo",
            "/tmp/line\nbreak/repo",
            "/tmp/carriage\rreturn/repo",
            "/tmp/ends-with-newline\n",
            "/tmp/a\n'b'\r\"c\"$HOME`x`\\d",
            "/tmp/esc\u{1b}[0m/repo",
        ];
        for root in roots {
            let quoted = quoted_root(Path::new(root));
            // `$#` is the number of words, `$1` the first: one word, equal to the root.
            let script = format!("set -- {quoted}; printf '%s' \"$#:$1\"");
            let mut ran = 0;
            for shell in ["sh", "dash"] {
                let Ok(out) = std::process::Command::new(shell)
                    .arg("-c")
                    .arg(&script)
                    .output()
                else {
                    continue;
                };
                ran += 1;
                assert!(out.status.success(), "{shell}: {quoted}");
                let mut want = b"1:".to_vec();
                want.extend_from_slice(Path::new(root).as_os_str().as_bytes());
                assert_eq!(
                    out.stdout, want,
                    "{shell}: {root:?} quoted as {quoted} is not read back as the same bytes"
                );
            }
            assert!(ran > 0, "no POSIX shell ran");
        }
        // A path without control characters keeps today's text.
        assert_eq!(quoted_root(Path::new("/tmp/plain/repo")), "/tmp/plain/repo");
        assert_eq!(
            quoted_root(Path::new("/tmp/with space/repo")),
            "'/tmp/with space/repo'"
        );
    }

    /// The text list shows a folder name with its control characters written out: one line each.
    /// The JSON list keeps the raw name, and serde escapes it.
    #[cfg(unix)]
    #[test]
    fn a_file_name_with_control_characters_is_shown_on_one_line_in_the_list() {
        let dir = tempfile::tempdir().unwrap();
        let t = dir.path().join(TEMPLATES_DIR);
        std::fs::create_dir_all(&t).unwrap();
        let file = "bad\nname\u{1b}[31m";
        std::fs::create_dir_all(t.join(file)).unwrap();
        std::fs::write(t.join(file).join("readme.md"), "no frontmatter\n").unwrap();
        let text = list(dir.path(), false).stdout;
        let broken: Vec<&str> = text.lines().filter(|l| l.starts_with("broken")).collect();
        assert_eq!(broken.len(), 1, "{text:?}");
        assert!(
            broken[0].starts_with("broken: bad\\nname\\u{1b}[31m/: "),
            "{text:?}"
        );
        assert!(!text.contains('\u{1b}'), "{text:?}");
        // One line per built-in template, and four fixed lines: the header, the `scratch:` line, the
        // line that points to the harness index, and the one `broken:` line.
        assert_eq!(
            text.lines().count(),
            templates::builtin().len() + 4,
            "{text:?}"
        );
        let json: Value = serde_json::from_str(&list(dir.path(), true).stdout).unwrap();
        assert_eq!(json["broken"][0]["entry"], format!("{file}/"));
    }

    /// A template that names a default box shows it as `-> <box>/<collection>` (`<box>/<name>`
    /// when it names no collection); one that names none shows nothing.
    #[test]
    fn the_template_list_shows_the_default_address() {
        let dir = tempfile::tempdir().unwrap();
        let text = list(dir.path(), false).stdout;
        let line = |name: &str| {
            text.lines()
                .find(|l| l.trim_start().starts_with(name))
                .unwrap_or_else(|| panic!("no line for {name}: {text}"))
                .to_string()
        };
        assert!(line("adr").ends_with(" -> knowledge/adr"), "{text}");
        assert!(line("issues").ends_with(" -> quality/bugs"), "{text}");
        assert!(
            line("worklog").ends_with(" -> knowledge-log/<name>"),
            "{text}"
        );
        assert!(!line("scratch").contains("->"), "{text}");
        assert!(!line("constitution").contains("->"), "{text}");
        let json: Value = serde_json::from_str(&list(dir.path(), true).stdout).unwrap();
        let of = |name: &str| {
            json["templates"]
                .as_array()
                .unwrap()
                .iter()
                .find(|t| t["name"] == name)
                .unwrap_or_else(|| panic!("no template {name}"))
                .clone()
        };
        assert_eq!(of("adr")["default"], "knowledge/adr");
        assert_eq!(of("worklog")["default"], "knowledge-log/<name>");
        assert!(of("scratch").get("default").is_none());
        assert!(of("runtime").get("default").is_none());
    }

    #[test]
    fn door_input_refuses_what_only_new_can_know() {
        let stream = worklog();
        let no_key = args_of(None, "T");
        assert!(door_input(&stream, &no_key).unwrap_err().contains("key"));
        // The list is sorted, and every word the dispatcher answers itself is in it.
        assert_eq!(
            RESERVED_KEYS,
            [
                "at",
                "batched",
                "changes",
                "decisions",
                "flush",
                "graph",
                "help",
                "merge-entry",
                "migrate",
                "mv",
                "new",
                "relayout",
                "scratch",
                "scripts",
                "target",
                "timeline"
            ]
        );
        for &reserved in RESERVED_KEYS {
            let err = door_input(&stream, &args_of(Some(reserved), "T")).unwrap_err();
            assert!(err.contains(reserved), "{reserved}: {err}");
        }
        let mut ledger = worklog();
        ledger.name = "notes".into();
        ledger.lifetime = Lifetime::Ledger;
        ledger.singleton = true;
        ledger.extra.remove("exit_when");
        assert_eq!(
            door_input(&ledger, &no_key).unwrap().0.to_string(),
            "notes/notes"
        );
        assert_eq!(
            door_input(&ledger, &args_of(Some("notes"), "T"))
                .unwrap()
                .0
                .to_string(),
            "notes/notes"
        );
        // The address of the one collection is the same make.
        assert_eq!(
            door_input(&ledger, &args_of(Some("notes/notes"), "T"))
                .unwrap()
                .0
                .to_string(),
            "notes/notes"
        );
        for other in ["other", "work/notes", "notes/other"] {
            let err = door_input(&ledger, &args_of(Some(other), "T")).unwrap_err();
            assert!(err.contains("makes one box"), "{other}: {err}");
        }
        let other = args_of(Some("other"), "T");
        assert!(door_input(&ledger, &other).unwrap_err().contains("notes"));
        let with_exit = NewArgs {
            exit_when: Some("x".into()),
            ..args_of(None, "T")
        };
        assert!(door_input(&ledger, &with_exit)
            .unwrap_err()
            .contains("ledger"));
        let mut scratch = worklog();
        scratch.lifetime = Lifetime::Scratch;
        let err = door_input(&scratch, &args_of(Some("a/b"), "T")).unwrap_err();
        assert!(err.contains("codescout box scratch add"), "{err}");
    }

    #[test]
    fn box_new_refuses_a_scratch_template() {
        let mut scratch = worklog();
        scratch.lifetime = Lifetime::Scratch;
        scratch.singleton = true;
        for key in [Some("foo/bar"), Some("new"), None] {
            let err = door_input(&scratch, &args_of(key, "T")).unwrap_err();
            assert!(err.contains("codescout box scratch add"), "{key:?}: {err}");
            assert!(!err.contains("makes one box"), "{key:?}: {err}");
        }
    }

    fn with_files(rels: &[&str]) -> Template {
        let mut t = worklog();
        t.files = rels
            .iter()
            .map(|rel| templates::BundleFile {
                rel: rel.to_string(),
                bytes: format!("bytes of {rel}\n").into_bytes(),
            })
            .collect();
        t
    }

    #[test]
    fn door_input_writes_the_template_version() {
        let (_, v) = door_input(&worklog(), &args_of(Some("k"), "T")).unwrap();
        assert_eq!(v["extra"]["template_version"], 1);
        let mut t = worklog();
        t.version = 3;
        let (_, v) = door_input(&t, &args_of(Some("k"), "T")).unwrap();
        assert_eq!(v["extra"]["template_version"], 3);
        assert!(v["extra"].get("version").is_none());
    }

    fn issues() -> Template {
        templates::builtin()
            .into_iter()
            .find(|t| t.name == "issues")
            .expect("the built-in issues template")
    }

    #[test]
    fn door_input_of_issues_writes_the_intro_and_the_entry_template_only() {
        let (_, v) = door_input(&issues(), &args_of(Some("bugs"), "Bugs")).unwrap();
        let body = v["body"].as_str().unwrap();
        assert!(body.starts_with("# Bugs\n"), "{body}");
        assert!(body.contains("## Entry template"), "{body}");
        for inherited in ["## Statuses", "## How an entry ends", "## How to add"] {
            assert!(
                !body.contains(inherited),
                "{inherited} is inherited: {body}"
            );
        }
        // The box reads as the whole template once it opens.
        let opened = super::super::readme::compose(body, &issues().body);
        assert!(opened.contains("## Statuses"), "{opened}");
    }

    #[test]
    fn door_input_of_a_path_template_writes_the_full_body() {
        let mut t = issues();
        t.origin = templates::Origin::Path;
        let (_, v) = door_input(&t, &args_of(Some("bugs"), "Bugs")).unwrap();
        let body = v["body"].as_str().unwrap();
        assert!(
            body.contains("## Statuses"),
            "a name cannot find it later: {body}"
        );
    }

    #[test]
    fn own_body_matches_the_entry_template_heading_as_compose_does() {
        let body = own_body("# T\n\n## Rules\nr\n\n## entry template \nSkeleton.\n");
        assert!(body.contains("Skeleton."), "{body}");
        assert!(!body.contains("## Rules"), "{body}");
    }

    // A template grown from one collection names that collection in its text. The new box inherits
    // the sections when it opens, so its view would send a writer to the source: `box new` says so.
    // docs/boxes/quality/frictions/2026-12-18-box-new-from-a-template-a-grown-box-inherits-every-template.md
    #[test]
    fn a_template_that_names_another_collection_is_named_in_a_note() {
        let to = address_of("ops/lessons").unwrap();
        let body = "# Lessons\n\nThe one inbox, `codescout box harness/lessons`.\n\n## How\n\nRun `codescout box --project . harness/lessons add --kind lesson`.\n\n## Statuses\n\n`open`, `done`.\n\n## Entry template\n\n**Rule:** <x>\n";
        assert_eq!(
            foreign_address_note(body, &to).as_deref(),
            Some(
                "the template names `codescout box harness/lessons` in the intro and ## How, not \
                 ops/lessons; the box shows that text when it opens: write the intro and ## How in \
                 its readme for ops/lessons"
            )
        );
        // The new collection's own address, a placeholder and a verb name no other collection.
        for own in [
            "Run `codescout box ops/lessons add`.",
            "Run `codescout box <box>/<collection> add`.",
            "Run `codescout box check`.",
        ] {
            let body = format!("# L\n\n## How\n\n{own}\n");
            assert_eq!(foreign_address_note(&body, &to), None, "{own}");
        }
    }

    #[test]
    fn door_input_of_a_repository_template_writes_the_intro_and_the_entry_template_only() {
        let mut t = issues();
        t.origin = templates::Origin::Repo;
        let (_, v) = door_input(&t, &args_of(Some("bugs"), "Bugs")).unwrap();
        let body = v["body"].as_str().unwrap();
        assert!(!body.contains("## Statuses"), "{body}");
        assert!(body.contains("## Entry template"), "{body}");
    }

    #[test]
    fn is_path_tells_a_path_from_a_name() {
        assert!(!is_path("recon"));
        assert!(!is_path("worklog"));
        for path in [
            "./recon",
            "../x/recon",
            "/abs/recon",
            "t/recon/",
            ".hidden",
            ".",
        ] {
            assert!(is_path(path), "{path}");
        }
    }

    #[test]
    fn a_remedy_is_added_only_when_the_reason_has_none() {
        assert_eq!(with_remedy("no lifetime", "fix it"), "no lifetime; fix it");
        assert_eq!(
            with_remedy("a folder; move it to x/readme.md", "fix it"),
            "a folder; move it to x/readme.md"
        );
    }

    #[test]
    fn the_files_a_bundle_leaves_out_are_named_five_at_a_time() {
        assert_eq!(left_out_note(&[]), None);
        let names: Vec<String> = (1..=5).map(|n| format!("f{n}")).collect();
        assert_eq!(
            left_out_note(&names[..2]).unwrap(),
            "not copied, outside scripts/: f1, f2"
        );
        assert_eq!(
            left_out_note(&names).unwrap(),
            "not copied, outside scripts/: f1, f2, f3, f4, f5"
        );
        let mut more = names.clone();
        more.push("f6\nx".into());
        more.push("f7".into());
        assert_eq!(
            left_out_note(&more).unwrap(),
            "not copied, outside scripts/: f1, f2, f3, f4, f5 and 2 more"
        );
        more.truncate(6);
        assert!(left_out_note(&more).unwrap().ends_with("and 1 more"));
    }

    #[test]
    fn copy_bundle_writes_the_files_and_undo_removes_them_and_the_folders_it_made() {
        let dir = tempfile::tempdir().unwrap();
        let t = with_files(&["scripts/note.py", "scripts/tests/test_note.py"]);
        let copied = copy_bundle(dir.path(), &recon(), &t).unwrap();
        let scripts = dir.path().join("docs/boxes/recon/recon/scripts");
        assert_eq!(
            std::fs::read(scripts.join("note.py")).unwrap(),
            b"bytes of scripts/note.py\n"
        );
        assert_eq!(
            std::fs::read(scripts.join("tests/test_note.py")).unwrap(),
            b"bytes of scripts/tests/test_note.py\n"
        );
        assert_eq!(copied.files.len(), 2);
        copied.undo();
        assert!(
            !dir.path().join("docs").exists(),
            "every folder it made is gone"
        );
        assert!(dir.path().exists());
    }

    #[test]
    fn undo_leaves_the_folders_and_the_files_that_were_there_before() {
        let dir = tempfile::tempdir().unwrap();
        let scripts = dir.path().join("docs/boxes/recon/recon/scripts");
        std::fs::create_dir_all(&scripts).unwrap();
        std::fs::write(scripts.join("keep.py"), "keep").unwrap();
        let t = with_files(&["scripts/note.py", "scripts/tests/test_note.py"]);
        let copied = copy_bundle(dir.path(), &recon(), &t).unwrap();
        assert_eq!(copied.dirs, [scripts.join("tests")]);
        copied.undo();
        assert_eq!(std::fs::read(scripts.join("keep.py")).unwrap(), b"keep");
        assert!(!scripts.join("note.py").exists() && !scripts.join("tests").exists());
        // A folder the make made that another file entered since is not removed.
        let t = with_files(&["scripts/tests/test_x.py"]);
        let copied = copy_bundle(dir.path(), &recon(), &t).unwrap();
        std::fs::write(scripts.join("tests/other.py"), "other").unwrap();
        copied.undo();
        assert!(scripts.join("tests/other.py").is_file());
        assert!(!scripts.join("tests/test_x.py").exists());
    }

    #[test]
    fn a_copy_that_fails_removes_what_it_copied() {
        let dir = tempfile::tempdir().unwrap();
        let scripts = dir.path().join("docs/boxes/recon/recon/scripts");
        std::fs::create_dir_all(&scripts).unwrap();
        // A file stands where the folder `tests` must go: the second file cannot be written.
        std::fs::write(scripts.join("tests"), "a file").unwrap();
        let t = with_files(&["scripts/note.py", "scripts/tests/test_note.py"]);
        let err = copy_bundle(dir.path(), &recon(), &t).unwrap_err();
        assert!(err.contains("; ") && !err.contains('\n'), "{err}");
        assert!(
            !scripts.join("note.py").exists(),
            "the first copy is undone"
        );
        assert_eq!(std::fs::read(scripts.join("tests")).unwrap(), b"a file");
    }

    #[test]
    fn a_copy_never_overwrites_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let scripts = dir.path().join("docs/boxes/recon/recon/scripts");
        std::fs::create_dir_all(&scripts).unwrap();
        std::fs::write(scripts.join("note.py"), "mine").unwrap();
        let err = copy_bundle(dir.path(), &recon(), &with_files(&["scripts/note.py"])).unwrap_err();
        assert!(err.contains("note.py"), "{err}");
        assert_eq!(std::fs::read(scripts.join("note.py")).unwrap(), b"mine");
    }

    #[test]
    fn the_destinations_are_checked_before_anything_is_written() {
        let dir = tempfile::tempdir().unwrap();
        let t = with_files(&["scripts/note.py", "scripts/tests/test_note.py"]);
        assert!(check_destinations(dir.path(), &recon(), &t).is_ok());
        let scripts = dir.path().join("docs/boxes/recon/recon/scripts");
        std::fs::create_dir_all(scripts.join("tests")).unwrap();
        std::fs::write(scripts.join("tests/test_note.py"), "mine").unwrap();
        let err = check_destinations(dir.path(), &recon(), &t).unwrap_err();
        assert!(
            err.contains("docs/boxes/recon/recon/scripts/tests/test_note.py") && err.contains("; "),
            "{err}"
        );
    }

    #[test]
    fn the_root_ledger_copies_to_the_root_scripts_and_a_root_verb_of_its_name_is_a_clash() {
        let dir = tempfile::tempdir().unwrap();
        let ledger = at(ROOT_LEDGER);
        let t = with_files(&["scripts/note.py", "scripts/tests/test_note.py"]);
        assert_eq!(
            destination(dir.path(), &ledger, "scripts/tests/test_note.py"),
            dir.path().join("docs/boxes/scripts/tests/test_note.py")
        );
        let copied = copy_bundle(dir.path(), &ledger, &t).unwrap();
        assert!(dir.path().join("docs/boxes/scripts/note.py").is_file());
        copied.undo();
        std::fs::create_dir_all(dir.path().join("docs/boxes/scripts")).unwrap();
        std::fs::write(dir.path().join("docs/boxes/scripts/note.py"), "mine").unwrap();
        let err = check_destinations(dir.path(), &ledger, &t).unwrap_err();
        assert!(
            err.contains("docs/boxes/scripts/note.py") && err.contains("already exists; "),
            "{err}"
        );
    }

    #[test]
    fn the_origin_of_a_bundle_given_by_path_has_a_name() {
        assert_eq!(origin_name(Origin::Path), "path");
    }

    #[test]
    fn undo_returns_the_paths_it_could_not_remove_and_not_the_ones_already_gone() {
        let dir = tempfile::tempdir().unwrap();
        let gone = dir.path().join("gone.py");
        let kept_dir = dir.path().join("kept");
        std::fs::create_dir_all(kept_dir.join("inner")).unwrap();
        // A folder where a file was copied (`remove_file` fails on it), and a file where a folder
        // was made (`remove_dir` fails on it): neither can be removed, whatever the user.
        let not_a_file = dir.path().join("really-a-folder");
        std::fs::create_dir_all(&not_a_file).unwrap();
        let not_a_dir = dir.path().join("really-a-file");
        std::fs::write(&not_a_dir, "x").unwrap();
        let copied = Copied {
            files: vec![gone, not_a_file.clone()],
            // A folder that another file entered is no failure; a folder already gone is none.
            dirs: vec![
                kept_dir.clone(),
                not_a_dir.clone(),
                dir.path().join("no-folder"),
            ],
        };
        let mut left = copied.undo();
        left.sort();
        let mut want = vec![not_a_file, not_a_dir];
        want.sort();
        assert_eq!(left, want);
        assert!(kept_dir.join("inner").is_dir());
    }

    #[test]
    fn a_refusal_names_the_paths_the_undo_left_in_one_clause() {
        let root = Path::new("/r");
        let reason = "the door said no; fix it".to_string();
        assert_eq!(
            with_leftovers(reason.clone(), root, &[]),
            "the door said no; fix it"
        );
        let left: Vec<PathBuf> = (1..=7)
            .map(|n| root.join(format!(".codescout/f{n}")))
            .collect();
        assert_eq!(
            with_leftovers(reason.clone(), root, &left[..2]),
            "the door said no; fix it; also remove .codescout/f1, .codescout/f2 by hand"
        );
        let text = with_leftovers(reason, root, &left);
        assert!(
            text.ends_with(".codescout/f5 and 2 more by hand") && !text.contains("f6"),
            "{text}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_link_among_the_folders_of_the_copy_is_refused_wherever_it_points() {
        use std::os::unix::fs::symlink;
        let t = with_files(&["scripts/note.py", "scripts/tests/test_note.py"]);
        // Each level, and a link to another folder of the repository as well as to one outside.
        for (level, link_rel) in [
            ("docs", "docs"),
            ("boxes", "docs/boxes"),
            ("box", "docs/boxes/recon"),
            ("collection", "docs/boxes/recon/recon"),
            ("scripts", "docs/boxes/recon/recon/scripts"),
            ("tests", "docs/boxes/recon/recon/scripts/tests"),
        ] {
            for outside in [true, false] {
                let repo = tempfile::tempdir().unwrap();
                let away = tempfile::tempdir().unwrap();
                let target = if outside {
                    away.path().to_path_buf()
                } else {
                    repo.path().join("elsewhere")
                };
                std::fs::create_dir_all(&target).unwrap();
                let link = repo.path().join(link_rel);
                std::fs::create_dir_all(link.parent().unwrap()).unwrap();
                symlink(&target, &link).unwrap();
                let err = check_destinations(repo.path(), &recon(), &t).unwrap_err();
                assert!(
                    err.contains(&format!("{link_rel} is a link"))
                        && err.contains("; replace the link with the folder itself")
                        && !err.contains('\n'),
                    "{level} outside={outside}: {err}"
                );
                assert_eq!(std::fs::read_dir(&target).unwrap().count(), 0, "{level}");
            }
        }
        // A real folder at each level is no link.
        let repo = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(repo.path().join("docs/boxes/recon/recon/scripts/tests")).unwrap();
        assert!(check_destinations(repo.path(), &recon(), &t).is_ok());
    }

    #[test]
    fn a_collection_folder_that_holds_anything_is_refused_and_an_empty_or_absent_one_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let address = at("work/recon");
        assert!(check_box_is_free(dir.path(), &address).is_ok());
        let folder = dir.path().join("docs/boxes/work/recon");
        std::fs::create_dir_all(&folder).unwrap();
        assert!(check_box_is_free(dir.path(), &address).is_ok());
        // Another collection of the box is no reason.
        std::fs::create_dir_all(dir.path().join("docs/boxes/work/other")).unwrap();
        std::fs::write(dir.path().join("docs/boxes/work/other/readme.md"), "x").unwrap();
        assert!(check_box_is_free(dir.path(), &address).is_ok());
        std::fs::write(folder.join("readme.md"), "x").unwrap();
        let err = check_box_is_free(dir.path(), &address).unwrap_err();
        assert_eq!(
            err,
            "the collection work/recon exists (docs/boxes/work/recon holds files); give another name"
        );
    }

    fn at(address: &str) -> Address {
        address_of(address).unwrap()
    }

    fn recon() -> Address {
        at("recon")
    }

    // mutation: read an address as a bare name, or a bare name as a box without a collection.
    #[test]
    fn door_input_of_an_address_makes_that_collection() {
        let (address, v) = door_input(&worklog(), &args_of(Some("work/notes"), "Notes")).unwrap();
        assert_eq!(address.to_string(), "work/notes");
        assert_eq!(v["rel_path"], "docs/boxes/work/notes/readme.md");
        assert_eq!(v["extra"]["lifetime"], "stream");
        assert_eq!(target_of(&address), "work/notes");
        assert_eq!(target_of(&recon()), "recon");
        // A reserved word is refused as a box name and as a collection name: `box check` reports
        // either as unreachable.
        let err = door_input(&worklog(), &args_of(Some("new/notes"), "T")).unwrap_err();
        assert!(err.starts_with("the box name \"new\" is reserved"), "{err}");
        let err = door_input(&worklog(), &args_of(Some("work/new"), "T")).unwrap_err();
        assert!(
            err.starts_with("the collection name \"new\" is reserved"),
            "{err}"
        );
        let err = door_input(&worklog(), &args_of(Some("work/add"), "T")).unwrap_err();
        assert!(
            err.starts_with("the collection name \"add\" is reserved (a core verb name:"),
            "{err}"
        );
        // A target that is neither a name nor an address is refused before a path is built from it.
        for bad in ["../out", "a/b/", "Bad_Key", "a/", "/a", "a//b"] {
            let err = door_input(&worklog(), &args_of(Some(bad), "T")).unwrap_err();
            assert!(
                err.starts_with(&format!(
                    "{bad:?} is not a key or an address <box>/<collection>; "
                )),
                "{bad}: {err}"
            );
        }
    }

    #[test]
    fn a_new_box_is_titled_by_its_key_and_written_through_the_door() {
        assert_eq!(box_title("work"), "Work");
        assert_eq!(box_title("my-stream"), "My-stream");
        assert_eq!(box_title("9lives"), "9lives");
        let (rel, title, v) = box_door_input("work");
        assert_eq!(rel, "docs/boxes/work/readme.md");
        assert_eq!(title, "Work");
        assert_eq!(
            v,
            json!({"action": "create", "kind": "box", "rel_path": rel, "title": "Work", "body": "# Work\n"})
        );
    }

    /// `box new <template> <box>/<collection>` on an opted-in checkout; returns the checkout.
    async fn make_in_a_fresh_checkout(
        template: &str,
        address: &str,
    ) -> (tempfile::TempDir, PathBuf) {
        let (tmp, root) = crate::librarian::derived::testkit::opted_in(&[]);
        let args = BoxArgs {
            project: Some(root.clone()),
            json: false,
            help: false,
            root_form: false,
            key: Some("new".to_string()),
            verb: Some(template.to_string()),
            args: vec![address.to_string(), "--title".to_string(), "T".to_string()],
        };
        if let Err(refusal) = make_box(&args, &root).await {
            panic!("the make was refused: {}", refusal.reason);
        }
        (tmp, root)
    }

    #[tokio::test]
    async fn a_new_box_named_knowledge_gets_its_rule_as_the_summary() {
        let (_tmp, root) = make_in_a_fresh_checkout("adr", "knowledge/adr").await;
        let readme = std::fs::read_to_string(root.join("docs/boxes/knowledge/readme.md")).unwrap();
        let parsed = crate::librarian::lifecycle::box_folder::parse_box_readme(
            crate::librarian::lifecycle::testkit::k("knowledge"),
            &readme,
        )
        .unwrap();
        assert_eq!(
            parsed.summary.as_deref(),
            Some("Read to learn what is true or what was decided.")
        );
        // The body is the heading only: the rule lives in the frontmatter.
        assert!(readme.ends_with("---\n\n# Knowledge\n"), "{readme:?}");
    }

    #[tokio::test]
    async fn a_new_box_named_notes_gets_no_summary() {
        let (_tmp, root) = make_in_a_fresh_checkout("adr", "notes/log").await;
        let readme = std::fs::read_to_string(root.join("docs/boxes/notes/readme.md")).unwrap();
        let parsed = crate::librarian::lifecycle::box_folder::parse_box_readme(
            crate::librarian::lifecycle::testkit::k("notes"),
            &readme,
        )
        .unwrap();
        assert_eq!(parsed.summary, None);
        assert!(readme.ends_with("---\n\n# Notes\n"), "{readme:?}");
    }

    #[test]
    fn the_door_input_of_a_box_with_a_rule_carries_it_as_extra_summary() {
        let (_, _, v) = box_door_input("quality");
        assert_eq!(
            v["extra"]["summary"],
            "A defect or a gap that someone found: something is wrong or missing."
        );
        assert_eq!(v["body"], "# Quality\n");
        let (_, _, v) = box_door_input("work");
        assert!(v.get("extra").is_none(), "{v}");
    }

    /// What fails after the box readme was written is exit 1 and names the file, with one remedy.
    #[test]
    fn a_make_that_fails_after_writing_is_exit_1_and_names_what_it_wrote() {
        let wrote = ["docs/boxes/work/readme.md".to_string()];
        let out = failed_after_writing(false, "the door said no; fix it", &wrote);
        assert_eq!(out.code, 1);
        assert_eq!(
            out.stdout,
            "failed: the door said no; fix it\nwrote: docs/boxes/work/readme.md (remove it, or run the make again)\n"
        );
        let out = failed_after_writing(true, "no", &wrote);
        assert_eq!(out.code, 1);
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(
            v,
            json!({"done": false, "failed": "no", "wrote": ["docs/boxes/work/readme.md"]})
        );
    }

    /// A `box new` of a repository whose `.gitignore` cannot take the opt-in line (a link, which git
    /// does not read) must exit 2 and leave nothing written: no line in the target of the link, no
    /// `.codescout/write.lock` and no `.codescout/write.lock.holder`.
    #[cfg(unix)]
    #[tokio::test]
    async fn box_new_refused_without_opt_in_leaves_no_write_lock() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        crate::librarian::derived::testkit::committed_checkout(root, &[("rules", "target/\n")]);
        std::os::unix::fs::symlink("rules", root.join(".gitignore")).unwrap();
        let out = create(&new_args("worklog", root, &["probe/notes"]), root).await;
        assert_eq!(out.code, 2, "expected refusal exit 2: {}", out.stdout);
        assert!(
            out.stdout.contains("has not opted in"),
            "expected opt-in refusal: {}",
            out.stdout
        );
        assert!(
            !root.join(".codescout").exists(),
            "refused box new must not create .codescout/ or write.lock"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("rules")).unwrap(),
            "target/\n"
        );
    }

    /// The first box of a repository where no server ever ran: the make adds the opt-in line and names
    /// it in the commit, and git lists no lock file, through `.git/info/exclude` and not `.gitignore`.
    // mutation: drop `ignore_local_files` from `write_lock::take_at`, or `add_opt_in` from `make_box`.
    #[tokio::test]
    async fn the_first_box_new_opts_in_and_leaves_no_lock_file_untracked() {
        use crate::librarian::derived::testkit::{committed_checkout, git};
        use crate::memory::LOCK_IGNORES;

        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        committed_checkout(root, &[("README.md", "# Probe\n")]);
        let out = create(&new_args("adr", root, &["knowledge/adr"]), root).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        let gitignore = std::fs::read_to_string(root.join(".gitignore")).unwrap();
        assert_eq!(gitignore, "/.codescout/derived.db*\n.hidden/\n");
        assert!(
            out.stdout.contains(super::super::files::OptIn::NOTE)
                && !out.stdout.contains("warning:")
                && !out.stdout.contains("lock files as untracked"),
            "{}",
            out.stdout
        );
        let add = out.stdout.lines().find(|l| l.starts_with("commit it:"));
        assert!(add.is_some_and(|l| l.contains(".gitignore")), "{add:?}");
        for lock in LOCK_IGNORES {
            assert!(root.join(lock).exists(), "{lock}");
        }
        assert_eq!(
            git(root, &["status", "--porcelain", "-uall"]).trim(),
            "?? .gitignore\n?? docs/boxes/knowledge/adr/readme.md\n?? docs/boxes/knowledge/readme.md"
        );
    }

    /// Where `info/exclude` cannot be written (here a link, which codescout never follows), the make
    /// still succeeds, and the answer names the lock files that git lists.
    #[cfg(unix)]
    #[tokio::test]
    async fn box_new_names_untracked_locks_when_the_exclude_file_cannot_be_written() {
        use crate::librarian::derived::testkit::opted_in;

        let (_dir, root) = opted_in(&[]);
        let excludes = root.join(".git/info/exclude");
        std::fs::create_dir_all(excludes.parent().unwrap()).unwrap();
        let _ = std::fs::remove_file(&excludes);
        std::os::unix::fs::symlink(root.join("elsewhere"), &excludes).unwrap();
        let out = create(&new_args("adr", &root, &["knowledge/adr"]), &root).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        let note =
            "note: Git lists local CodeScout lock files as untracked: .codescout/checkout.lock";
        assert!(out.stdout.contains(note), "{}", out.stdout);
        assert!(!root.join("elsewhere").exists());
    }

    fn built_in(name: &str) -> Template {
        templates::builtin()
            .into_iter()
            .find(|t| t.name == name)
            .unwrap_or_else(|| panic!("the built-in {name} template"))
    }

    fn target(t: &Template, key: Option<&str>) -> Result<(String, Option<String>), String> {
        resolve_target(t, key)
    }

    #[test]
    fn a_bare_name_goes_to_the_default_box_of_the_template() {
        let (given, note) = target(&built_in("adr"), Some("foo")).unwrap();
        assert_eq!(given, "knowledge/foo");
        assert_eq!(
            note.as_deref(),
            Some("the template adr files in knowledge: made knowledge/foo")
        );
        let (_, v) = door_input(&built_in("adr"), &args_of(Some("foo"), "T")).unwrap();
        assert_eq!(v["rel_path"], "docs/boxes/knowledge/foo/readme.md");
    }

    #[test]
    fn no_key_makes_the_default_address() {
        let (given, note) = target(&built_in("issues"), None).unwrap();
        assert_eq!(given, "quality/bugs");
        assert_eq!(
            note.as_deref(),
            Some("the template issues files in quality: made quality/bugs")
        );
        let (given, note) = target(&built_in("adr"), None).unwrap();
        assert_eq!(given, "knowledge/adr");
        assert_eq!(
            note.as_deref(),
            Some("the template adr files in knowledge: made knowledge/adr")
        );
        let (address, _) = door_input(&built_in("laws"), &args_of(None, "Laws")).unwrap();
        assert_eq!(address.to_string(), "knowledge/laws");
    }

    #[test]
    fn an_explicit_address_always_wins() {
        let (given, note) = target(&built_in("adr"), Some("notes/log")).unwrap();
        assert_eq!((given.as_str(), note), ("notes/log", None));
        let (given, note) = target(&built_in("worklog"), Some("work/notes")).unwrap();
        assert_eq!((given.as_str(), note), ("work/notes", None));
    }

    #[test]
    fn worklog_without_a_name_is_refused_with_the_command() {
        let err = target(&built_in("worklog"), None).unwrap_err();
        assert!(
            err.contains("codescout box new worklog <name> --title \"<title>\""),
            "{err}"
        );
        assert!(err.contains("; ") && !err.contains('\n'), "{err}");
        assert_eq!(
            err,
            door_input(&built_in("worklog"), &args_of(None, "T")).unwrap_err()
        );
    }

    #[test]
    fn worklog_with_a_name_goes_to_knowledge_log() {
        let (given, note) = target(&built_in("worklog"), Some("notes")).unwrap();
        assert_eq!(given, "knowledge-log/notes");
        assert_eq!(
            note.as_deref(),
            Some("the template worklog files in knowledge-log: made knowledge-log/notes")
        );
    }

    #[test]
    fn a_template_without_a_default_keeps_the_old_grammar() {
        let mut t = built_in("adr");
        t.default_box = None;
        t.default_collection = None;
        let (given, note) = target(&t, Some("foo")).unwrap();
        assert_eq!((given.as_str(), note), ("foo", None));
        let (address, _) = door_input(&t, &args_of(Some("foo"), "T")).unwrap();
        assert_eq!(address.to_string(), "foo/foo");
        let err = target(&t, None).unwrap_err();
        assert!(
            err.contains("needs a key: codescout box new adr <box>/<collection>"),
            "{err}"
        );
    }

    #[test]
    fn a_singleton_keeps_its_one_key() {
        let mut t = built_in("adr");
        t.singleton = true;
        assert_eq!(target(&t, None).unwrap(), ("adr".to_string(), None));
        assert!(target(&t, Some("foo"))
            .unwrap_err()
            .contains("makes one box"));
    }

    fn new_args(template: &str, root: &Path, args: &[&str]) -> BoxArgs {
        BoxArgs {
            project: Some(root.to_path_buf()),
            json: false,
            help: false,
            root_form: false,
            key: Some("new".to_string()),
            verb: Some(template.to_string()),
            args: args.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[tokio::test]
    async fn make_box_says_where_a_default_filed_the_collection() {
        let (_tmp, root) = crate::librarian::derived::testkit::opted_in(&[]);
        let made = make_box(&new_args("adr", &root, &["--title", "Decisions"]), &root)
            .await
            .unwrap_or_else(|r| panic!("refused: {}", r.reason));
        assert_eq!(made.target, "knowledge/adr");
        assert!(
            made.notes
                .contains(&"the template adr files in knowledge: made knowledge/adr".to_string()),
            "{:?}",
            made.notes
        );
        assert!(root.join("docs/boxes/knowledge/adr/readme.md").is_file());
        let made = make_box(
            &new_args("adr", &root, &["notes/log", "--title", "L"]),
            &root,
        )
        .await
        .unwrap_or_else(|r| panic!("refused: {}", r.reason));
        assert!(
            !made.notes.iter().any(|n| n.contains("files in")),
            "{:?}",
            made.notes
        );
    }

    #[tokio::test]
    async fn new_makes_a_nested_collection() {
        let (_tmp, root) = crate::librarian::derived::testkit::opted_in(&[]);
        let made = make_box(
            &new_args("adr", &root, &["harness/evals/cm", "--title", "T"]),
            &root,
        )
        .await
        .unwrap_or_else(|r| panic!("refused: {}", r.reason));
        assert_eq!(made.target, "harness/evals/cm");
        assert!(root.join("docs/boxes/harness/evals/cm/readme.md").is_file());
        assert!(
            !root.join("docs/boxes/harness/evals/readme.md").exists(),
            "a group holds no readme"
        );
        assert!(root.join("docs/boxes/harness/readme.md").is_file());
    }

    #[tokio::test]
    async fn new_refuses_a_readme_key_another_collection_holds() {
        let (_tmp, root) = crate::librarian::derived::testkit::opted_in(&[]);
        make_box(
            &new_args("adr", &root, &["harness/evals-cm", "--title", "T"]),
            &root,
        )
        .await
        .unwrap_or_else(|r| panic!("refused: {}", r.reason));
        let Err(refusal) = make_box(
            &new_args("adr", &root, &["harness/evals/cm", "--title", "T"]),
            &root,
        )
        .await
        else {
            panic!("harness/evals/cm was made beside harness/evals-cm");
        };
        assert!(
            refusal
                .reason
                .contains("harness/evals/cm has the readme key harness-evals-cm")
                && refusal.reason.contains("harness/evals-cm already holds"),
            "{}",
            refusal.reason
        );
        assert!(refusal.wrote.is_empty(), "{:?}", refusal.wrote);
        assert!(!root.join("docs/boxes/harness/evals").exists());
    }

    #[tokio::test]
    async fn new_refuses_a_collection_inside_a_collection() {
        let (_tmp, root) = crate::librarian::derived::testkit::opted_in(&[]);
        make_box(
            &new_args("adr", &root, &["harness/evals", "--title", "T"]),
            &root,
        )
        .await
        .unwrap_or_else(|r| panic!("refused: {}", r.reason));
        let Err(refusal) = make_box(
            &new_args("adr", &root, &["harness/evals/cm", "--title", "T"]),
            &root,
        )
        .await
        else {
            panic!("a collection was made inside a collection");
        };
        assert!(
            refusal.reason.contains("harness/evals") && refusal.reason.contains("never both"),
            "{}",
            refusal.reason
        );
        assert!(refusal.wrote.is_empty(), "{:?}", refusal.wrote);
        assert!(!root.join("docs/boxes/harness/evals/cm").exists());
    }

    #[tokio::test]
    async fn a_second_issues_box_is_refused_and_writes_nothing() {
        let (_tmp, root) = crate::librarian::derived::testkit::opted_in(&[]);
        make_box(&new_args("issues", &root, &["--title", "Bugs"]), &root)
            .await
            .unwrap_or_else(|r| panic!("refused: {}", r.reason));
        let readme = root.join("docs/boxes/quality/bugs/readme.md");
        let before = std::fs::read_to_string(&readme).unwrap();
        let snapshot = |root: &Path| -> Vec<String> {
            let mut all = Vec::new();
            let mut stack = vec![root.join("docs")];
            while let Some(dir) = stack.pop() {
                for entry in std::fs::read_dir(&dir).unwrap().flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        stack.push(path);
                    } else {
                        all.push(path.to_string_lossy().into_owned());
                    }
                }
            }
            all.sort();
            all
        };
        let files_before = snapshot(&root);
        let Err(refusal) = make_box(&new_args("issues", &root, &["--title", "Bugs"]), &root).await
        else {
            panic!("a second box new issues was made");
        };
        assert!(
            refusal.reason.contains("quality/bugs exists"),
            "{}",
            refusal.reason
        );
        assert!(refusal.wrote.is_empty(), "{:?}", refusal.wrote);
        assert_eq!(snapshot(&root), files_before);
        assert_eq!(std::fs::read_to_string(&readme).unwrap(), before);
    }
}
