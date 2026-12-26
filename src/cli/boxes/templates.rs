//! Box templates: the folder format and where templates come from.
//!
//! A template is a folder: `readme.md`, optional verbs `<verb>.py`, the test of each verb
//! `tests/test_<verb>.py`, and a `version` in the frontmatter of the readme. The bundle mirrors the
//! scripts folder of the box it makes, with `readme.md` added. The frontmatter of the readme holds
//! the header keys `lifetime`, `singleton`, `summary`, `box`, `collection` and `version`, then the schema keys of a
//! collection readme; its body is the readme body, which may hold `{title}`. A template may name a
//! `type` in place of its type keys. The binary ships `adr`, `constitution`, `issues`, `laws`,
//! `memory`, `residuals`, `rulings`, `runtime`, `scratch` and `worklog`; a repository adds its own as
//! `.codescout/box/templates/<name>/readme.md`, and a repository folder replaces a built-in one of the
//! same name. The name of a template is the folder name and is a key.
//!
//! A template is checked when it is read: [`parse`] renders the readme as a collection readme and
//! reads the schema back, so a template that parses is one `box new` can write; [`read_bundle`]
//! adds the verbs and their tests.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;

use crate::librarian::identity::key::Key;
use crate::librarian::lifecycle::address::CollectionPath;
use crate::librarian::lifecycle::collection::collection_readme;
use crate::librarian::lifecycle::schema::{
    Lifetime, SchemaError, KEY_LIFETIME, KEY_TEMPLATE, KEY_TEMPLATE_VERSION, KEY_TYPE, KEY_TYPES,
    SCHEMA_KEYS,
};
use crate::librarian::read_door::{ReadDoor, ReadError};
use crate::markdown::frontmatter::{self, Frontmatter};

/// Where a repository keeps its templates, relative to the repository root.
pub const TEMPLATES_DIR: &str = ".codescout/box/templates";

/// The file of a bundle that holds the readme.
const README: &str = "readme.md";

/// The longest `summary`, in characters.
// cap-class: NOT_A_CAP — bounds the length of an INPUT field of a template file; a longer summary makes the template broken, refused by name, and nothing is shortened
const SUMMARY_MAX: usize = 100;

/// Where a template came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Builtin,
    Repo,
    /// A folder given to `box new` by path.
    Path,
}

/// A file of a bundle below its `scripts/` folder: a verb, the test of a verb, or a file the verbs read.
#[derive(Clone, Debug, PartialEq)]
pub struct BundleFile {
    /// Relative to the bundle: `scripts/<verb>.py`, `scripts/tests/test_<verb>.py` or another file
    /// under `scripts/`.
    pub rel: String,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Template {
    pub name: String,
    pub lifetime: Lifetime,
    pub singleton: bool,
    pub summary: String,
    /// The box a `box new` without a box makes the collection in (readme key `box`).
    pub default_box: Option<String>,
    /// The collection name `box new` takes without one (readme key `collection`); only with `default_box`.
    pub default_collection: Option<String>,
    /// The version of the bundle, a positive integer; `1` when the readme holds none.
    pub version: u32,
    /// Whether `version` is the default, because the readme holds none.
    pub version_defaulted: bool,
    /// The schema keys, as `doc(create)` takes them.
    pub extra: BTreeMap<String, Value>,
    /// The readme body; may hold `{title}`.
    pub body: String,
    pub origin: Origin,
    /// The verbs and tests of the bundle, sorted by `rel`; empty for a template read by [`parse`].
    pub files: Vec<BundleFile>,
    /// The files [`read_bundle`] did not take, relative to the bundle and sorted; `__pycache__`
    /// and dotfiles are not named.
    pub left_out: Vec<String>,
}

/// What [`load`] found: the templates that parse, and the entries that do not.
pub struct Loaded {
    pub templates: Vec<Template>,
    /// `(entry, reason)` of each repository entry that is no template: a folder as `<name>/`, a
    /// stray file as `<name>.md`.
    pub broken: Vec<(String, String)>,
}

/// Read one template readme from `text`; `name` is the folder name. The error joins the
/// header diagnostics on one line. The template has no verbs: [`read_bundle`] adds them.
pub fn parse(name: &str, text: &str, origin: Origin) -> Result<Template, String> {
    Key::parse(name).map_err(|e| format!("the template name {name:?} is not a key: {e}"))?;
    let (fm, body) =
        frontmatter::parse(text).map_err(|e| format!("the header does not parse: {e}"))?;
    let mut fm = fm.ok_or("a template starts with a frontmatter block; this file has none")?;
    let typed_keys = refuse_typed_keys(&fm);
    let mut extra = std::mem::take(&mut fm.extra);
    let lifetime = take_lifetime(&extra);
    let summary = take_summary(&mut extra);
    let singleton = take_singleton(&mut extra);
    let default_target = take_default_target(&mut extra);
    let version = take_version(&mut extra);
    let mut problems: Vec<String> = [
        typed_keys.as_ref().err(),
        lifetime.as_ref().err(),
        summary.as_ref().err(),
        singleton.as_ref().err(),
        default_target.as_ref().err(),
        version.as_ref().err(),
    ]
    .into_iter()
    .flatten()
    .cloned()
    .collect();

    if extra.remove(KEY_TEMPLATE).is_some() {
        problems.push(
            "`template` is not allowed in a template; `box new` sets it on the box it makes, so delete the line"
                .into(),
        );
    }
    if extra.remove(KEY_TEMPLATE_VERSION).is_some() {
        problems.push(
            "`template_version` is not allowed in a template; write `version` instead, and `box new` sets `template_version` from it"
                .into(),
        );
    }
    let mut unknown = Vec::new();
    extra.retain(|key, _| {
        if SCHEMA_KEYS.contains(&key.as_str()) {
            true
        } else {
            unknown.push(format!("{key:?}"));
            false
        }
    });
    if !unknown.is_empty() {
        let schema: Vec<&str> = SCHEMA_KEYS
            .iter()
            .copied()
            .filter(|k| ![KEY_LIFETIME, KEY_TEMPLATE, KEY_TEMPLATE_VERSION].contains(k))
            .collect();
        let kind = if unknown.len() == 1 { "key" } else { "keys" };
        problems.push(format!(
            "unknown {kind} {}; a template takes lifetime, singleton, summary, box, collection, version and {}",
            unknown.join(", "),
            schema.join(", ")
        ));
    }
    let body = body.trim_start_matches(['\r', '\n']).to_string();
    if let Err(errors) = collection_readme("x", &extra, &body) {
        problems.extend(
            errors
                .into_iter()
                .filter(|error| {
                    lifetime.is_ok()
                        || !matches!(
                            error,
                            SchemaError::MissingKey(KEY_LIFETIME)
                                | SchemaError::Malformed {
                                    key: KEY_LIFETIME,
                                    ..
                                }
                        )
                })
                .map(|error| error.to_string()),
        );
    }
    if !problems.is_empty() {
        return Err(problems.join(" | "));
    }

    let (default_box, default_collection) = default_target?;
    let (version, version_defaulted) = version?;
    Ok(Template {
        name: name.to_string(),
        lifetime: lifetime?,
        singleton: singleton?,
        summary: summary?,
        default_box,
        default_collection,
        version,
        version_defaulted,
        extra,
        body,
        origin,
        files: Vec::new(),
        left_out: Vec::new(),
    })
}

/// The keys the document store types: a template may set none of them. `title` is the caller's;
/// the others belong to a document, not to a readme schema.
fn refuse_typed_keys(fm: &Frontmatter) -> Result<(), String> {
    let set = [
        ("id", fm.id.is_some()),
        ("kind", fm.kind.is_some()),
        ("status", fm.status.is_some()),
        ("title", fm.title.is_some()),
        ("owners", !fm.owners.is_empty()),
        ("tags", !fm.tags.is_empty()),
        ("topic", fm.topic.is_some()),
        ("time_scope", fm.time_scope.is_some()),
    ];
    let keys: Vec<String> = set
        .into_iter()
        .filter(|(_, is_set)| *is_set)
        .map(|(key, _)| format!("`{key}`"))
        .collect();
    if keys.is_empty() {
        return Ok(());
    }

    let verb = if keys.len() == 1 { "is" } else { "are" };
    Err(format!(
        "{} {verb} not allowed in a template: the caller gives the title, and `box new` writes `kind` and the rest",
        keys.join(", ")
    ))
}

/// The template's `lifetime`. The key stays in `extra`: it is a schema key, and the readme of a
/// box made from the template spells it.
fn take_lifetime(extra: &BTreeMap<String, Value>) -> Result<Lifetime, String> {
    let v = extra
        .get(KEY_LIFETIME)
        .ok_or("`lifetime` is required: stream, ledger or scratch")?;
    v.as_str()
        .and_then(Lifetime::from_name)
        .ok_or_else(|| format!("`lifetime` {v} must be stream, ledger or scratch"))
}

fn take_summary(extra: &mut BTreeMap<String, Value>) -> Result<String, String> {
    let v = extra
        .remove("summary")
        .ok_or("`summary` is required: one line saying what the template is for")?;
    let s = v.as_str().map(str::trim).unwrap_or_default();
    if s.is_empty() || s.contains(['\n', '\r']) || s.chars().count() > SUMMARY_MAX {
        return Err(format!(
            "`summary` must be one non-empty line of at most {SUMMARY_MAX} characters"
        ));
    }
    Ok(s.to_string())
}

fn take_singleton(extra: &mut BTreeMap<String, Value>) -> Result<bool, String> {
    match extra.remove("singleton") {
        None => Ok(false),
        Some(Value::Bool(b)) => Ok(b),
        Some(other) => Err(format!("`singleton` {other} must be true or false")),
    }
}

/// The default `(box, collection)` the template names: `box` is a key and `collection` is a
/// collection path (one key, or `/`-separated keys for a grouped collection). A collection needs a
/// box. Both leave `extra`, so a collection made from the template does not spell them.
fn take_default_target(
    extra: &mut BTreeMap<String, Value>,
) -> Result<(Option<String>, Option<String>), String> {
    let take_box = |value: Option<Value>| -> Result<Option<String>, String> {
        let Some(v) = value else {
            return Ok(None);
        };
        let not_a_key = || {
            format!(
                "`box` {v} must be a key: lowercase letters and digits, one '-' between runs; edit the value"
            )
        };
        let s = v.as_str().ok_or_else(not_a_key)?;
        Key::parse(s).map_err(|_| not_a_key())?;
        Ok(Some(s.to_string()))
    };
    let take_collection = |value: Option<Value>| -> Result<Option<String>, String> {
        let Some(v) = value else {
            return Ok(None);
        };
        let not_a_key = || {
            format!(
                "`collection` {v} must be a key or '/'-separated keys: lowercase letters and digits, one '-' between runs; edit the value"
            )
        };
        let s = v.as_str().ok_or_else(not_a_key)?;
        let segments: Vec<Key> = s
            .split('/')
            .map(Key::parse)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| not_a_key())?;
        CollectionPath::new(segments).ok_or_else(not_a_key)?;
        Ok(Some(s.to_string()))
    };
    let box_key = take_box(extra.remove("box"));
    let collection = take_collection(extra.remove("collection"));
    match (box_key, collection) {
        (Ok(None), Ok(Some(_))) => Err("`collection` needs `box`: name the box too".into()),
        (Err(box_error), Err(collection_error)) => Err(format!("{box_error} | {collection_error}")),
        (box_key, collection) => Ok((box_key?, collection?)),
    }
}

/// The version of the template and whether it is the default: a readme without `version` is
/// version 1.
fn take_version(extra: &mut BTreeMap<String, Value>) -> Result<(u32, bool), String> {
    match extra.remove("version") {
        None => Ok((1, true)),
        Some(v) => v
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| *n >= 1)
            .map(|n| (n, false))
            .ok_or_else(|| {
                format!(
                    "`version` {v} must be a positive whole number; write it as 1 or a larger whole number, or delete it"
                )
            }),
    }
}

/// The entry types `t` names (`type` or `types`); empty for a template that declares its keys.
pub fn types(t: &Template) -> Vec<&str> {
    let one = t.extra.get(KEY_TYPE).into_iter();
    let several = t.extra.get(KEY_TYPES).and_then(Value::as_array);
    one.chain(several.into_iter().flatten())
        .filter_map(Value::as_str)
        .collect()
}

/// A built-in template, from its embedded readme.
fn builtin_template(name: &str, readme: &str) -> Template {
    parse(name, readme, Origin::Builtin)
        .unwrap_or_else(|e| panic!("the built-in {name} template parses: {e}"))
}

/// The templates the binary ships, in name order (the order [`load`] lists them in). Each is a
/// folder of the source tree, `templates/<name>/readme.md`, and has no verbs.
pub fn builtin() -> Vec<Template> {
    // Alphabetical: `load` sorts by name, and tests compare its list with this one.
    vec![
        builtin_template("adr", include_str!("templates/adr/readme.md")),
        builtin_template(
            "constitution",
            include_str!("templates/constitution/readme.md"),
        ),
        builtin_template("issues", include_str!("templates/issues/readme.md")),
        builtin_template("laws", include_str!("templates/laws/readme.md")),
        builtin_template("memory", include_str!("templates/memory/readme.md")),
        builtin_template("residuals", include_str!("templates/residuals/readme.md")),
        builtin_template("rulings", include_str!("templates/rulings/readme.md")),
        builtin_template("runtime", include_str!("templates/runtime/readme.md")),
        builtin_template("scratch", include_str!("templates/scratch/readme.md")),
        builtin_template("worklog", include_str!("templates/worklog/readme.md")),
    ]
}

/// The built-in templates and the template folders directly in `<root>/.codescout/box/templates`,
/// sorted by name. A repository folder replaces a built-in one of the same name. An entry that is
/// no template (a folder [`read_bundle`] refuses, a stray `<name>.md` file) goes to `broken` and
/// stops nothing, and it claims its name: a built-in template of that name is not offered beside
/// it. A stray file beside a good folder of its name does not claim it: the folder stays the
/// template and the file is listed as broken. A folder without `readme.md` (or with `README.md`)
/// is listed as broken and claims its name; a folder whose name starts with `.` is never listed.
/// A folder that does not exist leaves the built-in set.
pub fn load(root: &Path) -> Loaded {
    let dir = root.join(TEMPLATES_DIR);
    let mut by_name: BTreeMap<String, Template> =
        builtin().into_iter().map(|t| (t.name.clone(), t)).collect();
    let mut broken = Vec::new();
    // Repository configuration under `.codescout/` stays inside the repository: a template folder
    // that is a link leaving it is never read into a committed readme.
    let repository = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let mut stray = Vec::new();
    for entry in repo_entries(&dir) {
        match entry {
            Entry::Folder { name } => {
                match read_repo_folder(&dir.join(&name), &name, &repository) {
                    Ok(t) => {
                        by_name.insert(t.name.clone(), t);
                    }
                    Err(reason) => {
                        // A broken entry claims its name: a built-in of that name is not offered
                        // beside it, so the list and the make agree.
                        by_name.remove(&name);
                        broken.push((format!("{name}/"), reason));
                    }
                }
            }
            Entry::Readmeless { name, reason } => {
                // Claims its name like a folder whose readme does not parse.
                by_name.remove(&name);
                broken.push((format!("{name}/"), reason));
            }
            Entry::Stray { file, stem } => stray.push((file, stem)),
            Entry::Unnamed { entry, reason } => broken.push((entry, reason)),
        }
    }
    // A stray file is judged after the folders are read, whatever the order of the names: beside a
    // good folder of its name the folder stays the template; otherwise the file claims the name.
    for (file, stem) in stray {
        let folder_is_good = by_name.get(&stem).is_some_and(|t| t.origin == Origin::Repo);
        if !folder_is_good {
            by_name.remove(&stem);
        }
        let reason = match Key::parse(&stem) {
            Ok(_) if folder_is_good => format!(
                "a template is a folder; delete this file, {stem}/ is the template"
            ),
            Ok(_) => format!(
                "a template is a folder; run mkdir -p {TEMPLATES_DIR}/{stem} && git mv {TEMPLATES_DIR}/{stem}.md {TEMPLATES_DIR}/{stem}/readme.md"
            ),
            Err(e) => format!(
                "the template name {stem:?} is not a key: {e}; a template is a folder named by a key, with readme.md in it"
            ),
        };
        broken.push((file, reason));
    }
    broken.sort();
    Loaded {
        templates: by_name.into_values().collect(),
        broken,
    }
}

/// The bundle at `folder`, which must stay inside `repository` (both canonical, or the folder is
/// refused): a folder, or the readme or a verb in it, that is a link leaving the repository is
/// never read.
fn read_repo_folder(folder: &Path, name: &str, repository: &Path) -> Result<Template, String> {
    match std::fs::canonicalize(folder) {
        Ok(real) if real.starts_with(repository) => read_bundle(folder, name, Origin::Repo),
        Ok(_) => Err(
            "cannot read it: the folder is a link that leaves the repository; replace the link with the folder itself"
                .into(),
        ),
        Err(e) => Err(format!("cannot read it: {e}")),
    }
}

/// Read the bundle in `dir`: `readme.md` and the folder `scripts/`: `scripts/<verb>.py` is a verb,
/// `scripts/tests/test_<verb>.py` the test of a verb, and any other file under `scripts/` is taken
/// as it is (the files the verbs read). `name` is the template name. Every file is read through
/// a door whose one root is the canonical folder of the bundle, so a link that leaves the bundle
/// is refused and a link inside it is read. A file outside `scripts/` is named in `left_out`
/// (a `<verb>.py` at the top with the reason `verbs live in scripts/`), and `__pycache__` and
/// dotfiles are skipped. The error is the reason, in one line: a verb with a core name (but
/// `check`), a verb without its test, a test without its verb.
pub fn read_bundle(dir: &Path, name: &str, origin: Origin) -> Result<Template, String> {
    let canonical = std::fs::canonicalize(dir).map_err(|e| format!("cannot read it: {e}"))?;
    if std::fs::symlink_metadata(canonical.join(README)).is_err() {
        return Err(format!(
            "the folder holds no {README}; a template is a folder with {README} in it"
        ));
    }
    let door = ReadDoor::new(vec![canonical.clone()]);
    let readme = read_template(&door, &canonical.join(README), &canonical)?;
    let mut template = parse(name, &readme, origin)?;
    let listing = list_bundle(&canonical)?;
    check_verbs_and_tests(&listing.verbs, &listing.tests)?;
    for rel in listing
        .verbs
        .iter()
        .chain(&listing.tests)
        .chain(&listing.others)
    {
        let path = canonical.join(rel);
        let bytes = door
            .bytes(&path)
            .map_err(|e| format!("cannot read it: {}", read_reason(e, &path, &canonical)))?;
        template.files.push(BundleFile {
            rel: rel.clone(),
            bytes,
        });
    }
    template.files.sort_by(|a, b| a.rel.cmp(&b.rel));
    template.left_out = listing.left_out;
    Ok(template)
}

/// The folder of a bundle that holds its code.
const SCRIPTS: &str = "scripts";

/// The verb stems of the bundle, sorted: the `scripts/<verb>.py` files of `t`.
pub fn verbs(t: &Template) -> Vec<&str> {
    let mut stems: Vec<&str> = t.files.iter().filter_map(|f| verb_stem(&f.rel)).collect();
    stems.sort_unstable();
    stems
}

/// The stem of `rel` when it is `scripts/<verb>.py`.
fn verb_stem(rel: &str) -> Option<&str> {
    let name = rel.strip_prefix("scripts/")?;
    if name.contains('/') {
        return None;
    }
    name.strip_suffix(".py")
}

/// The path of the test of the verb `stem`: a hyphen of the verb becomes `_`.
fn test_rel(stem: &str) -> String {
    format!("scripts/tests/test_{}.py", stem.replace('-', "_"))
}

/// What [`list_bundle`] found, each list sorted and relative to the bundle.
#[derive(Default)]
struct Listing {
    /// `scripts/<verb>.py`.
    verbs: Vec<String>,
    /// `scripts/tests/test_<verb>.py`.
    tests: Vec<String>,
    /// Every other file under `scripts/`.
    others: Vec<String>,
    /// Every file outside `scripts/`, but the readme.
    left_out: Vec<String>,
}

/// The verbs, the tests, the other files under `scripts/` and the files outside it of the bundle
/// at `dir`, each sorted and relative to `dir`. `__pycache__` and dotfiles are skipped; a name that
/// is not valid UTF-8 is named by its lossy spelling among the left out and never read.
fn list_bundle(dir: &Path) -> Result<Listing, String> {
    fn walk(dir: &Path, prefix: &str, out: &mut Vec<(String, bool)>) -> Result<(), String> {
        let entries = std::fs::read_dir(dir).map_err(|e| format!("cannot read it: {e}"))?;
        for entry in entries.flatten() {
            let lossy = entry.file_name().to_string_lossy().into_owned();
            if lossy.starts_with('.') || lossy == "__pycache__" {
                continue;
            }
            let rel = format!("{prefix}{lossy}");
            let utf8 = entry.file_name().into_string().is_ok();
            // `file_type` does not follow a link: a link is a file here, and the door judges it.
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                walk(&entry.path(), &format!("{rel}/"), out)?;
            } else {
                out.push((rel, utf8));
            }
        }
        Ok(())
    }
    let mut found = Vec::new();
    walk(dir, "", &mut found)?;
    found.sort();
    let mut listing = Listing::default();
    for (rel, utf8) in found {
        if rel == README {
            continue;
        }
        let under = rel.strip_prefix("scripts/");
        let is_test = under
            .and_then(|f| f.strip_prefix("tests/"))
            .is_some_and(|f| !f.contains('/') && f.starts_with("test_") && f.ends_with(".py"));
        if !utf8 {
            listing.left_out.push(rel);
        } else if verb_stem(&rel).is_some() {
            listing.verbs.push(rel);
        } else if is_test {
            listing.tests.push(rel);
        } else if under.is_some() {
            listing.others.push(rel);
        } else if !rel.contains('/') && rel.ends_with(".py") {
            listing
                .left_out
                .push(format!("{rel} (verbs live in {SCRIPTS}/)"));
        } else {
            listing.left_out.push(rel);
        }
    }
    Ok(listing)
}

/// Every verb has its test, every test has its verb, and no verb has a core name (`check` is the
/// one core name a script may have: it runs after the core `check`).
fn check_verbs_and_tests(verbs: &[String], tests: &[String]) -> Result<(), String> {
    let stems: Vec<&str> = verbs.iter().filter_map(|v| verb_stem(v)).collect();
    if let Some(stem) = stems.iter().find(|s| super::core::never_runs_a_script(s)) {
        return Err(format!(
            "the verb `{stem}` has a core name and would never run; rename {SCRIPTS}/{stem}.py"
        ));
    }
    if let Some(stem) = stems.iter().find(|s| !tests.contains(&test_rel(s))) {
        return Err(format!(
            "the verb `{stem}` has no test; add {}",
            test_rel(stem)
        ));
    }
    if let Some(test) = tests
        .iter()
        .find(|t| !stems.iter().any(|s| test_rel(s) == **t))
    {
        let wanted = test
            .strip_prefix("scripts/tests/test_")
            .and_then(|t| t.strip_suffix(".py"))
            .unwrap_or_default();
        return Err(format!(
            "`{test}` has no verb; add {SCRIPTS}/{wanted}.py, or delete the test"
        ));
    }
    Ok(())
}

/// The text of the file `path` through `door`. The reason of a refusal names the file relative to
/// `root`, never the content.
fn read_template(door: &ReadDoor, path: &Path, root: &Path) -> Result<String, String> {
    door.text(path)
        .map_err(|e| format!("cannot read it: {}", read_reason(e, path, root)))
}

/// Why a read through the door failed, on one line, with `root` left out of every path.
fn read_reason(error: ReadError, path: &Path, root: &Path) -> String {
    // The text names the file relative to `root`, on one line. The door's words speak of the
    // repository; the folder of a bundle is what it judges here.
    let relative = |text: &str| {
        text.replace(&format!("{}/", root.display()), "")
            .replace("the repository root", "the template folder")
            .replace('\n', " ")
    };
    match error {
        ReadError::Io(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
                "it is a symbolic link whose target does not exist".into()
            } else {
                relative(&e.to_string())
            }
        }
        // The door's refusal carries a hint written for an agent that reads files with the
        // librarian ("read the target with your file tools"); a template's reason is for the
        // person who fixes the file, so it shows the door's message alone, without the hint.
        ReadError::Refused(e) => {
            let message =
                match e.downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>() {
                    Some(recoverable) => recoverable.message.clone(),
                    None => format!("{e:#}"),
                };
            relative(&message)
        }
        e => relative(&e.to_string()),
    }
}

/// An entry of the template folder that `load` reads.
enum Entry {
    /// A folder with a name that can be a template name and a `readme.md` in it.
    Folder { name: String },
    /// A folder with no `readme.md` (or with `README.md`): no template, with the reason. It claims
    /// its name, as a folder whose readme does not parse does.
    Readmeless { name: String, reason: String },
    /// A `*.md` file directly in the folder: a template of the old single-file form.
    Stray { file: String, stem: String },
    /// An entry that cannot be a template, with the reason (a name that is not UTF-8).
    Unnamed { entry: String, reason: String },
}

/// Each folder (a folder, or a link to one, whose name does not start with `.`) and each `*.md`
/// file directly in `dir`, sorted by name; empty when `dir` is absent. A folder with `readme.md` is
/// a `Folder`; one without it is `Readmeless`. A name that is not valid UTF-8 is an `Unnamed`
/// entry named by its lossy spelling.
fn repo_entries(dir: &Path) -> Vec<Entry> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<(String, Entry)> = Vec::new();
    for e in entries.flatten() {
        let path = e.path();
        // A link counts as what it points at (its target is judged when the bundle is read); a
        // link whose target is gone is a file.
        let is_dir = std::fs::metadata(&path).is_ok_and(|m| m.is_dir());
        let is_file = e.file_type().is_ok_and(|t| t.is_symlink() || t.is_file()) && !is_dir;
        match e.file_name().into_string() {
            // A dot folder (`.git`, `.cache`) is no template and is never listed.
            Ok(name) if is_dir && name.starts_with('.') => {}
            Ok(name) if is_dir => {
                let has = |readme: &str| std::fs::symlink_metadata(path.join(readme)).is_ok();
                let entry = if has(README) {
                    Entry::Folder { name: name.clone() }
                } else if has("README.md") {
                    let reason = format!(
                        "{TEMPLATES_DIR}/{name}/ holds README.md, and the readme of a template is named {README}; rename it"
                    );
                    Entry::Readmeless {
                        name: name.clone(),
                        reason,
                    }
                } else {
                    let reason = format!(
                        "{TEMPLATES_DIR}/{name}/ has no {README}; add {TEMPLATES_DIR}/{name}/{README}, or move the folder out of {TEMPLATES_DIR}"
                    );
                    Entry::Readmeless {
                        name: name.clone(),
                        reason,
                    }
                };
                found.push((format!("{name}/"), entry));
            }
            Ok(file) if is_file => {
                if let Some(stem) = file.strip_suffix(".md").map(str::to_string) {
                    found.push((file.clone(), Entry::Stray { file, stem }));
                }
            }
            Ok(_) => {}
            Err(raw) => {
                let lossy = raw.to_string_lossy().into_owned();
                if is_dir && !lossy.starts_with('.') {
                    let entry = format!("{lossy}/");
                    let reason =
                        "the folder name is not valid UTF-8, and a template name is a key".into();
                    found.push((entry.clone(), Entry::Unnamed { entry, reason }));
                } else if is_file && lossy.ends_with(".md") {
                    let reason =
                        "the file name is not valid UTF-8, and a template name is a key".into();
                    found.push((
                        lossy.clone(),
                        Entry::Unnamed {
                            entry: lossy,
                            reason,
                        },
                    ));
                }
            }
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found.into_iter().map(|(_, entry)| entry).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::lifecycle::schema::{parse_schema, CollectionSchema, FieldType};
    use crate::librarian::lifecycle::types::TYPE_KEYS;

    #[test]
    fn the_builtin_worklog_parses_with_its_schema() {
        let w = &builtin_named("worklog");
        assert_eq!(
            (w.lifetime, w.singleton, w.origin),
            (Lifetime::Stream, false, Origin::Builtin)
        );
        assert!(w.extra.contains_key("statuses") && w.extra.contains_key("exit_when"));
        assert_eq!(w.extra["lifetime"], "stream");
        assert!(!w.extra.contains_key("summary"));
        assert!(!w.extra.contains_key("version"));
        assert!(w.body.starts_with("# {title}"));
    }

    /// A built-in template by name: `load` sorts by name, so `builtin()` is alphabetical and an
    /// index would name a different template each time one is added.
    fn builtin_named(name: &str) -> Template {
        builtin()
            .into_iter()
            .find(|t| t.name == name)
            .unwrap_or_else(|| panic!("no built-in template named {name}"))
    }

    /// The schema a box made from the built-in `name` has: its keys, with those of its type.
    fn schema_of(name: &str) -> CollectionSchema {
        parse_schema(&Frontmatter {
            title: Some("T".into()),
            extra: builtin_named(name).extra,
            ..Default::default()
        })
        .unwrap_or_else(|e| panic!("{name}: {e:?}"))
    }

    /// The `sprint` template of this repository is read by `load` as a stream with its verb and the
    /// test of the verb. A typo in its header would otherwise show up only as a `broken` line in a
    /// listing that exits 0.
    #[test]
    fn the_sprint_template_of_this_repository_loads_with_its_verb() {
        let loaded = load(Path::new(env!("CARGO_MANIFEST_DIR")));
        assert!(
            loaded.broken.iter().all(|(entry, _)| entry != "sprint"),
            "{:?}",
            loaded.broken
        );
        let t = loaded
            .templates
            .iter()
            .find(|t| t.name == "sprint")
            .expect("the repository has a sprint template");
        assert_eq!(
            (t.lifetime, t.singleton, t.origin),
            (Lifetime::Stream, false, Origin::Repo)
        );
        assert_eq!(
            t.extra["entry_kinds"],
            serde_json::json!(["note", "decision", "invariant", "lesson", "residual", "bug"])
        );
        let rels: Vec<&str> = t.files.iter().map(|f| f.rel.as_str()).collect();
        assert_eq!(rels, ["scripts/sweep.py", "scripts/tests/test_sweep.py"]);
        assert!(t.left_out.is_empty(), "{:?}", t.left_out);
    }

    #[test]
    fn the_issues_template_is_a_ledger_of_bugs_with_the_fields_of_the_spec() {
        let t = builtin_named("issues");
        assert_eq!(
            (t.lifetime, t.singleton, t.origin),
            (Lifetime::Ledger, false, Origin::Builtin)
        );
        assert_eq!(t.extra["type"], "bug");
        assert!(!t.extra.contains_key("exit_when"));
        assert_eq!(t.extra["lifetime"], "ledger");
        assert!(!t.extra.contains_key("summary"));
        assert!(t.body.starts_with("# {title}"));
        let schema = schema_of("issues");
        let keys: Vec<&str> = schema.fields.keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            [
                "claimed_by",
                "last_observed",
                "no_fix_commit",
                "related",
                "severity",
                "unverified"
            ]
        );
        assert_eq!(
            schema.fields["severity"],
            FieldType::Enum(vec!["high".into(), "med".into(), "low".into()])
        );
    }

    #[test]
    fn the_issues_template_requires_severity_and_says_how_to_give_it() {
        let t = builtin_named("issues");
        let fm = Frontmatter {
            title: Some("Bugs".into()),
            extra: t.extra.clone(),
            ..Default::default()
        };
        let schema = crate::librarian::lifecycle::schema::parse_schema(&fm)
            .expect("the issues schema parses");
        assert_eq!(
            schema.required_fields.iter().collect::<Vec<_>>(),
            ["severity"]
        );
        assert!(t.body.contains("--severity med"), "{}", t.body);
    }

    #[test]
    fn the_issues_template_ranks_by_severity_and_sinks_zombie() {
        use crate::librarian::lifecycle::schema::StatusClass;

        let t = builtin_named("issues");
        let fm = Frontmatter {
            title: Some("Bugs".into()),
            extra: t.extra.clone(),
            ..Default::default()
        };
        let schema = crate::librarian::lifecycle::schema::parse_schema(&fm)
            .expect("the issues schema parses");
        let names: Vec<&str> = schema
            .ranking
            .rank
            .iter()
            .map(|t| t.name.as_str())
            .collect();
        assert_eq!(names, ["severity"]);
        assert_eq!(schema.ranking.sink, ["zombie"]);
        assert_eq!(schema.ranking.hints["landed"], "verify");
        assert_eq!(schema.ranking.hints["zombie"], "reproduce first");
        assert_eq!(schema.statuses["landed"], StatusClass::Open);
    }

    #[test]
    fn the_issues_statuses_are_five_open_and_four_terminal() {
        use crate::librarian::lifecycle::schema::StatusClass::{Open, Terminal};

        let schema = schema_of("issues");
        let statuses: Vec<_> = schema
            .statuses
            .iter()
            .map(|(name, class)| (name.as_str(), *class))
            .collect();
        assert_eq!(
            statuses,
            [
                ("fixed", Terminal),
                ("investigating", Open),
                ("landed", Open),
                ("mitigated", Terminal),
                ("open", Open),
                ("superseded", Terminal),
                ("taken", Open),
                ("wontfix", Terminal),
                ("zombie", Open),
            ]
        );
    }

    // mutation: change, add or drop a field of the bug type, un-require severity, require another, or name another type.
    #[test]
    fn the_issues_preset_is_the_bug_type_with_a_ranking_of_names_the_type_declares() {
        let preset = schema_of("issues");
        assert_eq!(preset.types, ["bug"]);
        assert_eq!(preset.initial_status, "open");
        let severity = FieldType::Enum(vec!["high".into(), "med".into(), "low".into()]);
        assert_eq!(
            preset.fields,
            BTreeMap::from([
                ("claimed_by".to_string(), FieldType::Scalar),
                ("last_observed".to_string(), FieldType::Scalar),
                ("no_fix_commit".to_string(), FieldType::Scalar),
                ("related".to_string(), FieldType::List),
                ("severity".to_string(), severity),
                ("unverified".to_string(), FieldType::Scalar),
            ])
        );
        assert_eq!(
            preset.required_fields.iter().collect::<Vec<_>>(),
            ["severity"]
        );
        assert!(!preset.ranking.rank.is_empty() && !preset.ranking.sink.is_empty());
        for term in &preset.ranking.rank {
            assert!(preset.fields.contains_key(&term.name), "{}", term.name);
        }
        for status in &preset.ranking.sink {
            assert!(preset.statuses.contains_key(status), "{status}");
        }
    }

    #[test]
    fn the_built_in_presets_are_listed_in_name_order() {
        let names: Vec<_> = builtin().into_iter().map(|t| t.name).collect();
        assert_eq!(
            names,
            [
                "adr",
                "constitution",
                "issues",
                "laws",
                "memory",
                "residuals",
                "rulings",
                "runtime",
                "scratch",
                "worklog"
            ]
        );
    }

    /// The natural verbs of the type `type_name` that `body` writes as a command: a code span that
    /// starts with the verb and goes on (`fix <entry>`), or one after `codescout box <key>`. A span
    /// that is the one word names a status.
    fn verbs_taught(body: &str, type_name: &str) -> Vec<String> {
        let verbs = &crate::librarian::lifecycle::types::core_type(type_name)
            .unwrap()
            .verbs;
        body.split('`')
            .skip(1)
            .step_by(2)
            .filter_map(|span| {
                let command = span.strip_prefix("codescout box <key> ");
                let mut words = command.unwrap_or(span).split_whitespace();
                let verb = words.next()?;
                let called = command.is_some() || words.next().is_some();
                (called && verbs.contains_key(verb)).then(|| verb.to_string())
            })
            .collect()
    }

    // Every box that names `issues` inherits the built-in one, with or without the bug type, so its
    // text may teach no verb that only the type gives.
    #[test]
    fn the_built_in_issues_body_teaches_no_natural_verb_of_the_bug_type() {
        let body = builtin_named("issues").body;
        assert_eq!(verbs_taught(&body, "bug"), Vec::<String>::new(), "{body}");
        // The reader of the spans finds the verbs of a body that does teach them.
        let adr = builtin_named("adr").body;
        assert_eq!(verbs_taught(&adr, "decision"), ["accept", "adopt", "drop"]);
    }

    #[test]
    fn every_preset_that_names_a_type_holds_no_type_key() {
        let mut typed = Vec::new();
        for t in builtin().iter().filter(|t| t.extra.contains_key("type")) {
            assert!(
                t.extra.keys().all(|k| !TYPE_KEYS.contains(&k.as_str())),
                "{}",
                t.name
            );
            typed.push((t.name.clone(), t.extra["type"].clone()));
        }
        assert_eq!(
            typed,
            [
                ("adr".to_string(), serde_json::json!("decision")),
                ("issues".to_string(), serde_json::json!("bug")),
                ("laws".to_string(), serde_json::json!("law")),
                ("memory".to_string(), serde_json::json!("memory")),
                ("residuals".to_string(), serde_json::json!("task")),
            ]
        );
    }

    #[test]
    fn the_adr_laws_and_residuals_presets_are_committed_ledgers_with_a_short_body() {
        use crate::librarian::lifecycle::schema::KeyStyle;

        for (name, key_style) in [
            ("adr", KeyStyle::Dated),
            ("laws", KeyStyle::Name),
            ("memory", KeyStyle::Name),
            ("residuals", KeyStyle::Dated),
        ] {
            let t = builtin_named(name);
            assert_eq!(
                (t.lifetime, t.singleton),
                (Lifetime::Ledger, false),
                "{name}"
            );
            assert_eq!(t.extra["commit"], "new-entries", "{name}");
            assert_eq!(t.extra["hot_cap"], 12, "{name}");
            assert_eq!(schema_of(name).key_style, key_style, "{name}");
            assert!(t.body.starts_with("# {title}"), "{name}");
            for heading in ["\n## What goes in\n", "\n## How an entry lives\n"] {
                assert!(t.body.contains(heading), "{name}: {heading:?}");
            }
            assert!(t.body.len() < 2000, "{name}: {} bytes", t.body.len());
        }
    }

    #[test]
    fn the_issues_entry_template_is_read_by_the_lifecycle_reader_and_has_no_class_fit() {
        let t = builtin_named("issues");
        let skeleton = crate::librarian::lifecycle::write::entry_template(&t.body)
            .expect("the readme has an entry template");
        assert!(skeleton.starts_with("**Summary:**"), "{skeleton}");
        for label in [
            "**Symptom:**",
            "**Reproduction:**",
            "**Root cause:**",
            "**Evidence:**",
            "**Fix:**",
            "**Tests added:**",
            "**Resume:**",
        ] {
            assert!(skeleton.contains(label), "{label} missing from {skeleton}");
        }
        assert!(!skeleton.contains("Class fit"), "{skeleton}");
        assert!(!t.body.contains("Class fit") && !t.body.contains("cluster/"));
    }

    #[test]
    fn the_issues_readme_body_is_at_most_2000_bytes() {
        let t = builtin_named("issues");
        assert!(t.body.len() <= 2000, "{} bytes", t.body.len());
    }

    #[test]
    fn the_runtime_template_is_built_in_and_parses() {
        use crate::librarian::lifecycle::schema::{FieldType, KeyStyle, StatusClass};

        let r = builtin_named("runtime");
        assert!(r.singleton);
        assert_eq!(r.lifetime, Lifetime::Ledger);
        assert_eq!(r.origin, Origin::Builtin);

        let fm = Frontmatter {
            title: Some("Runtime".into()),
            extra: r.extra.clone(),
            ..Default::default()
        };
        let schema = crate::librarian::lifecycle::schema::parse_schema(&fm)
            .expect("the runtime schema parses");
        // The whole schema of spec D4.
        assert_eq!(
            schema.entry_kinds,
            [
                "note",
                "question",
                "idea",
                "lesson",
                "residual",
                "script",
                "decision",
                "measurement"
            ]
        );
        assert_eq!(
            schema.fields,
            [
                ("topics".to_string(), FieldType::List),
                ("source".to_string(), FieldType::Scalar),
                ("not_a_box".to_string(), FieldType::Scalar),
            ]
            .into_iter()
            .collect()
        );
        assert_eq!(
            schema.statuses,
            [
                ("open".to_string(), StatusClass::Open),
                ("blocked".to_string(), StatusClass::Blocked),
                ("done".to_string(), StatusClass::Terminal),
                ("promoted".to_string(), StatusClass::Terminal),
                ("dropped".to_string(), StatusClass::Terminal),
                ("superseded".to_string(), StatusClass::Terminal),
            ]
            .into_iter()
            .collect()
        );
        assert_eq!(schema.initial_status, "open");
        assert_eq!(schema.key_style, KeyStyle::Dated);
        assert_eq!(schema.hot_cap, Some(12));
        assert_eq!(schema.stale_after_days, Some(30));
        assert_eq!(
            schema.commit,
            crate::librarian::lifecycle::schema::CommitMode::NewEntries
        );
        assert_eq!(schema.exit_when, None);
        assert_eq!(schema.candidate_min, Some(5));
    }
    #[test]
    fn the_runtime_entry_template_is_read_by_the_lifecycle_reader() {
        let r = builtin_named("runtime");
        let t = crate::librarian::lifecycle::write::entry_template(&r.body).unwrap();
        assert!(
            t.starts_with("**What:**")
                && t.contains("**Why it matters:**")
                && t.contains("**Next step:**"),
            "{t}"
        );
    }

    /// The runtime readme names only verbs that exist: a lesson that held up ends through
    /// `close <entry> promoted`.
    #[test]
    fn the_runtime_readme_names_only_verbs_that_exist() {
        let r = builtin_named("runtime");
        assert!(
            !r.body
                .split(|c: char| !c.is_alphanumeric() && c != '-')
                .any(|word| word == "promote"),
            "{}",
            r.body
        );
        assert!(r.body.contains("codescout box close <entry>"), "{}", r.body);
    }

    #[test]
    fn the_worklog_statuses_are_one_open_and_three_terminal() {
        let w = &builtin_named("worklog");
        assert_eq!(
            w.extra["statuses"],
            serde_json::json!({"open": "open", "done": "terminal", "promoted": "terminal", "dropped": "terminal"})
        );
    }

    #[test]
    fn the_worklog_entry_template_is_read_by_the_lifecycle_reader() {
        let w = &builtin_named("worklog");
        let t = crate::librarian::lifecycle::write::entry_template(&w.body).unwrap();
        assert!(
            t.starts_with("**What happened:**") && t.contains("**Worth keeping:**"),
            "{t}"
        );
    }

    #[test]
    fn a_template_lifetime_reaches_the_readme() {
        let w = builtin_named("worklog");
        assert_eq!(w.lifetime, Lifetime::Stream);
        let readme = collection_readme("x", &w.extra, &w.body).unwrap();
        assert!(readme.contains("lifetime: stream\n"), "{readme}");

        let forever = "---\nlifetime: forever\nsummary: s\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: dated\n---\n\n# {title}\n";
        let err = parse("notes", forever, Origin::Repo).unwrap_err();
        assert!(err.contains("stream, ledger or scratch"), "{err}");
    }

    #[test]
    fn take_lifetime_accepts_scratch() {
        let scratch = "---\nlifetime: scratch\nsummary: s\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: dated\n---\n\n# {title}\n";
        let t = parse("notes", scratch, Origin::Repo).unwrap();
        assert_eq!(t.lifetime, Lifetime::Scratch);
    }

    const NOTES_HEADER: &str = "lifetime: ledger\nsummary: s\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: dated\n";

    fn notes_with(extra: &str) -> String {
        format!("---\n{NOTES_HEADER}{extra}---\n\n# {{title}}\n")
    }

    #[test]
    fn a_template_may_name_a_default_box_and_collection() {
        let t = parse(
            "notes",
            &notes_with("box: knowledge\ncollection: adr\n"),
            Origin::Repo,
        )
        .unwrap();
        assert_eq!(t.default_box.as_deref(), Some("knowledge"));
        assert_eq!(t.default_collection.as_deref(), Some("adr"));
        assert!(
            !t.extra.contains_key("box") && !t.extra.contains_key("collection"),
            "{:?}",
            t.extra
        );
        let box_only = parse("notes", &notes_with("box: knowledge\n"), Origin::Repo).unwrap();
        assert_eq!(
            (box_only.default_box.as_deref(), box_only.default_collection),
            (Some("knowledge"), None)
        );
        let none = parse("notes", &notes_with(""), Origin::Repo).unwrap();
        assert_eq!((none.default_box, none.default_collection), (None, None));
        // A collection made from the template does not spell the keys.
        let readme = collection_readme("x", &t.extra, &t.body).unwrap();
        assert!(
            !readme.contains("box:") && !readme.contains("collection:"),
            "{readme}"
        );
    }

    #[test]
    fn a_default_collection_without_a_default_box_is_refused() {
        let err = parse("notes", &notes_with("collection: adr\n"), Origin::Repo).unwrap_err();
        assert!(
            err.contains("`collection` needs `box`: name the box too"),
            "{err}"
        );
    }

    #[test]
    fn a_default_box_that_is_not_a_key_is_refused() {
        let err = parse("notes", &notes_with("box: Bad_Name\n"), Origin::Repo).unwrap_err();
        assert_eq!(
            err,
            "`box` \"Bad_Name\" must be a key: lowercase letters and digits, one '-' between runs; edit the value"
        );
        for (extra, key) in [
            ("box: a/b\n", "box"),
            ("box: \"\"\n", "box"),
            ("box: 3\n", "box"),
            ("box: knowledge\ncollection: Bad_Name\n", "collection"),
            ("box: knowledge\ncollection: 7\n", "collection"),
        ] {
            let err = parse("notes", &notes_with(extra), Origin::Repo).unwrap_err();
            assert!(
                err.starts_with(&format!("`{key}` ")) && err.contains("must be a key"),
                "{extra:?}: {err}"
            );
            assert!(!err.contains("rename the file"), "{extra:?}: {err}");
        }
    }

    #[test]
    fn the_built_in_templates_name_their_default_targets() {
        for (name, want) in [
            ("adr", Some(("knowledge", Some("adr")))),
            ("issues", Some(("quality", Some("bugs")))),
            ("laws", Some(("knowledge", Some("laws")))),
            ("memory", Some(("memories", None))),
            ("residuals", Some(("runtime", Some("residuals")))),
            ("rulings", Some(("knowledge", Some("mining/rulings")))),
            ("worklog", Some(("knowledge-log", None))),
            ("constitution", None),
            ("runtime", None),
            ("scratch", None),
        ] {
            let t = builtin_named(name);
            let got = t
                .default_box
                .as_deref()
                .map(|b| (b, t.default_collection.as_deref()));
            assert_eq!(got, want, "{name}");
        }
    }

    #[test]
    fn the_built_in_rulings_template_targets_knowledge_mining_rulings_with_neutral_schema() {
        use crate::librarian::lifecycle::schema::KeyStyle;

        let t = builtin_named("rulings");
        assert_eq!(t.default_box.as_deref(), Some("knowledge"));
        assert_eq!(t.default_collection.as_deref(), Some("mining/rulings"));
        assert_eq!((t.lifetime, t.singleton), (Lifetime::Ledger, false));
        assert_eq!(t.extra["commit"], "new-entries");
        let schema = schema_of("rulings");
        assert_eq!(schema.entry_kinds, vec!["decision".to_string()]);
        assert_eq!(schema.initial_status, "adopted");
        assert_eq!(schema.key_style, KeyStyle::Dated);
        assert!(schema.statuses.contains_key("adopted"));
        assert!(schema.statuses.contains_key("superseded"));
        assert!(schema.statuses.contains_key("dropped"));
        assert!(t.body.starts_with("# {title}"));
    }

    #[test]
    fn parse_refuses_each_broken_header_with_its_reason() {
        let ok = "---\nlifetime: ledger\nsummary: s\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: dated\n---\n\n# {title}\n";
        assert!(parse("notes", ok, Origin::Repo).is_ok());
        for (text, needle) in [
            (ok.replace("lifetime: ledger\n", ""), "lifetime"),
            (
                ok.replace("lifetime: ledger", "lifetime: forever"),
                "stream, ledger or scratch",
            ),
            (ok.replace("summary: s\n", ""), "summary"),
            (ok.replace("summary: s", "title: T\nsummary: s"), "title"),
            (
                ok.replace("summary: s", "template: x\nsummary: s"),
                "template",
            ),
            (
                ok.replace("summary: s", "colour: red\nsummary: s"),
                "colour",
            ),
            (
                ok.replace("initial_status: open", "initial_status: nope"),
                "initial_status",
            ),
            ("no frontmatter here\n".to_string(), "frontmatter"),
        ] {
            let err = parse("notes", &text, Origin::Repo).unwrap_err();
            assert!(err.contains(needle), "{needle:?} not in {err:?}");
        }
        assert!(parse("Bad Name", ok, Origin::Repo)
            .unwrap_err()
            .contains("name"));
    }

    #[test]
    fn parse_refuses_every_typed_frontmatter_field_by_name() {
        let ok = "---\nlifetime: ledger\nsummary: s\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: dated\n---\n\n# {title}\n";
        assert!(parse("notes", ok, Origin::Repo).is_ok());
        for (key, value) in [
            ("id", "x"),
            ("kind", "x"),
            ("status", "x"),
            ("title", "x"),
            ("owners", "[a]"),
            ("tags", "[t]"),
            ("topic", "x"),
            ("time_scope", "x"),
        ] {
            let text = ok.replace("summary: s", &format!("{key}: {value}\nsummary: s"));
            let err = parse("notes", &text, Origin::Repo).unwrap_err();
            assert!(
                err.contains(&format!("`{key}`")),
                "{key:?} not named in {err:?}"
            );
        }
    }

    #[test]
    fn parse_refuses_template_version_in_a_template() {
        let text = "---\nlifetime: ledger\nsummary: s\ntemplate_version: 1\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: dated\n---\n\n# {title}\n";
        let err = parse("notes", text, Origin::Repo).unwrap_err();
        assert!(err.contains("template_version"), "{err:?}");
        let (_, remedy) = err.split_once("; ").expect("a semicolon before the remedy");
        assert!(remedy.contains("`version`"), "the remedy is named: {err:?}");
    }

    #[test]
    fn a_stream_template_without_exit_when_is_refused() {
        let text = "---\nlifetime: stream\nsummary: s\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: dated\n---\n";
        assert!(parse("s", text, Origin::Repo)
            .unwrap_err()
            .contains("exit_when"));
    }

    #[test]
    fn a_template_reports_metadata_and_collection_errors_together() {
        let summary = "x".repeat(SUMMARY_MAX + 1);
        let text = format!(
            "---\nlifetime: stream\nsummary: {summary}\nversion: 0\nentry_kinds: [note]\n\
         statuses: {{open: open, done: terminal}}\ninitial_status: open\nkey_style: dated\n---\n"
        );

        let error = parse("broken", &text, Origin::Path).unwrap_err();
        for field in ["`summary`", "`version`", "`exit_when`"] {
            assert!(error.contains(field), "missing {field}: {error}");
        }
    }

    #[test]
    fn template_field_errors_are_reported_without_reclassifying_them() {
        let text = "---\nlifetime: forever\nsummary: notes\nbox: Bad\ncollection: Also-Bad\n\
                entry_kinds: [note]\nstatuses: {open: open, done: terminal}\n\
                initial_status: missing\n---\n";

        let error = parse("broken", text, Origin::Path).unwrap_err();
        for field in ["`lifetime`", "`box`", "`collection`", "`initial_status`"] {
            assert!(error.contains(field), "missing {field}: {error}");
        }
        assert_eq!(error.matches("`lifetime`").count(), 1, "{error}");
        assert!(!error.contains("unknown key"), "{error}");
    }

    #[test]
    fn a_template_without_version_is_version_1_and_says_so() {
        let ok = "---\nlifetime: ledger\nsummary: s\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: dated\n---\n\n# {title}\n";
        let t = parse("notes", ok, Origin::Repo).unwrap();
        assert_eq!((t.version, t.version_defaulted), (1, true));
        assert!(!t.extra.contains_key("version"), "{:?}", t.extra);
        let three = ok.replace("summary: s", "summary: s\nversion: 3");
        let t = parse("notes", &three, Origin::Repo).unwrap();
        assert_eq!((t.version, t.version_defaulted), (3, false));
        assert!(!t.extra.contains_key("version"), "{:?}", t.extra);
        for bad in ["0", "x", "\"2\"", "1.5", "-1", "true", "4294967296"] {
            let text = ok.replace("summary: s", &format!("summary: s\nversion: {bad}"));
            let err = parse("notes", &text, Origin::Repo).unwrap_err();
            assert!(err.contains("`version`"), "{bad}: {err:?}");
            let (_, remedy) = err.split_once("; ").expect("a semicolon before the remedy");
            assert!(remedy.contains("whole number"), "{bad}: {err:?}");
        }
    }

    #[test]
    fn the_refusal_of_template_names_its_remedy_after_a_semicolon() {
        let text = "---\nlifetime: ledger\nsummary: s\ntemplate: x\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: dated\n---\n\n# {title}\n";
        let err = parse("notes", text, Origin::Repo).unwrap_err();
        let (what, remedy) = err.split_once("; ").expect("a semicolon before the remedy");
        assert!(what.contains("`template` is not allowed"), "{err:?}");
        assert!(remedy.contains("delete"), "{err:?}");
    }

    #[test]
    fn the_unknown_key_message_lists_what_a_template_takes() {
        let text = "---\nlifetime: ledger\nsummary: s\ncolour: red\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: dated\n---\n\n# {title}\n";
        let err = parse("notes", text, Origin::Repo).unwrap_err();
        assert!(
            err.contains(
                "a template takes lifetime, singleton, summary, box, collection, version and "
            ),
            "{err:?}"
        );
        let listed = err.split_once(" and ").unwrap().1;
        assert!(listed.contains("entry_kinds"), "{err:?}");
        for refused in ["template", "template_version"] {
            assert!(
                !listed.split(", ").any(|k| k == refused),
                "{refused} is refused in a template, and not listed: {err:?}"
            );
        }
    }

    const LEDGER: &str = "---\nlifetime: ledger\nsummary: repo notes\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: dated\n---\n\n# {title}\n";

    fn folder() -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let t = dir.path().join(TEMPLATES_DIR);
        std::fs::create_dir_all(&t).unwrap();
        (dir, t)
    }

    /// The template folder `<name>/` in `t`, holding `readme`; its path.
    fn plant(t: &Path, name: &str, readme: &str) -> std::path::PathBuf {
        let d = t.join(name);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("readme.md"), readme).unwrap();
        d
    }

    /// A file `rel` of the bundle `dir`, with its folders.
    fn put(dir: &Path, rel: &str, content: &str) {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, content).unwrap();
    }

    fn rels(t: &Template) -> Vec<&str> {
        t.files.iter().map(|f| f.rel.as_str()).collect()
    }

    #[test]
    fn the_scratch_template_is_a_singleton_session_box_with_seven_kinds() {
        let s = builtin_named("scratch");
        assert_eq!(
            (s.lifetime, s.singleton, s.origin),
            (Lifetime::Scratch, true, Origin::Builtin)
        );
        assert_eq!(
            s.extra["entry_kinds"],
            serde_json::json!([
                "note", "todo", "question", "ruling", "plan", "friction", "residual"
            ])
        );
        assert_eq!(
            s.extra["statuses"],
            serde_json::json!({
                "open": "open", "done": "terminal", "dropped": "terminal", "promoted": "terminal"
            })
        );
        assert_eq!(s.extra["initial_status"], "open");
        assert_eq!(s.extra["key_style"], "dated");
        for key in ["exit_when", "commit", "hot_cap"] {
            assert!(!s.extra.contains_key(key), "{key}");
        }
        assert!(s.body.starts_with("# Scratch: session {title}"));
        assert!(
            s.body.contains(
                "- `plan`: the steps of this session; close `done` or `dropped`; a plan left open is not shown to later sessions.\n"
            ),
            "{}",
            s.body
        );
        assert!(
            s.body.contains(
                "- `ruling`: a decision; close it `done` if it ends with this session; otherwise `promote`, or the next root view after the session ends, files it in the root ledger `runtime/runtime` as an open decision.\n"
            ),
            "{}",
            s.body
        );
        assert!(
            s.body.contains(
                "(a box with only closed entries stays unlisted until then and is removed with nothing added to `expired.log`); a box with only open `plan` entries goes the same way, with no line; an empty box goes 1 hour after its newest change. A Codex session never counts as running, so its box expires this way while the thread runs too."
            ),
            "{}",
            s.body
        );
    }

    #[test]
    fn box_new_lists_scratch_with_its_lifetime_and_refuses_to_make_it() {
        let dir = tempfile::tempdir().unwrap();
        let text = crate::cli::boxes::new::list(dir.path(), false).stdout;
        let line = text
            .lines()
            .find(|l| l.trim_start().starts_with("scratch"))
            .unwrap_or_else(|| panic!("no scratch line in {text:?}"));
        assert_eq!(line.split_whitespace().nth(1), Some("scratch"), "{line:?}");
        let args = crate::cli::boxes::new::NewArgs {
            key: None,
            title: "T".into(),
            owner: None,
            exit_when: None,
        };
        let err = crate::cli::boxes::new::door_input(&builtin_named("scratch"), &args).unwrap_err();
        assert!(err.contains("codescout box scratch add"), "{err}");
    }

    #[test]
    fn the_issues_preset_is_at_version_4_and_every_other_built_in_at_version_1() {
        for t in &builtin() {
            let want = if t.name == "issues" { 4 } else { 1 };
            assert_eq!(t.version, want, "{}", t.name);
            assert!(!t.version_defaulted, "{} states its version", t.name);
            assert!(t.files.is_empty() && t.left_out.is_empty(), "{}", t.name);
        }
    }

    #[test]
    fn load_merges_the_repository_templates_and_keeps_going_past_a_broken_one() {
        let (dir, t) = folder();
        let ledger = "---\nlifetime: ledger\nsingleton: true\nsummary: repo notes\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: dated\n---\n\n# {title}\n";
        plant(&t, "notes", ledger);
        plant(
            &t,
            "worklog",
            &ledger.replace("repo notes", "the repo's worklog"),
        );
        plant(&t, "broken", "---\nsummary: no lifetime\n---\n");
        std::fs::write(t.join("readme.txt"), "not a template").unwrap();
        // A folder without `readme.md` is listed as broken, with its remedy.
        std::fs::create_dir_all(t.join("assets")).unwrap();
        let loaded = load(dir.path());
        assert_eq!(
            loaded
                .templates
                .iter()
                .map(|t| t.name.as_str())
                .collect::<Vec<_>>(),
            [
                "adr",
                "constitution",
                "issues",
                "laws",
                "memory",
                "notes",
                "residuals",
                "rulings",
                "runtime",
                "scratch",
                "worklog"
            ]
        );
        let w = loaded
            .templates
            .iter()
            .find(|t| t.name == "worklog")
            .unwrap();
        assert_eq!(
            (w.origin, w.summary.as_str()),
            (Origin::Repo, "the repo's worklog")
        );
        assert_eq!(loaded.broken.len(), 2);
        assert_eq!(loaded.broken[0].0, "assets/");
        assert_eq!(
            loaded.broken[0].1,
            ".codescout/box/templates/assets/ has no readme.md; add .codescout/box/templates/assets/readme.md, or move the folder out of .codescout/box/templates"
        );
        assert_eq!(loaded.broken[1].0, "broken/");
        assert!(loaded.broken[1].1.contains("lifetime"));
    }

    /// A folder with no `readme.md` is no template: it is listed as broken with the remedy, and it
    /// claims its name as any broken folder does.
    #[test]
    fn a_template_folder_without_a_readme_is_broken_and_claims_its_name() {
        let (dir, t) = folder();
        put(&t.join("notes"), "x.py", "print('x')\n");
        let loaded = load(dir.path());
        assert_eq!(
            loaded.broken,
            [(
                "notes/".to_string(),
                ".codescout/box/templates/notes/ has no readme.md; add .codescout/box/templates/notes/readme.md, or move the folder out of .codescout/box/templates".to_string()
            )]
        );
        assert!(
            loaded.templates.iter().all(|t| t.name != "notes"),
            "{:?}",
            loaded.templates.iter().map(|t| &t.name).collect::<Vec<_>>()
        );
    }

    /// The built-in of the same name is not offered beside it: the list and the make agree.
    #[test]
    fn a_template_folder_without_a_readme_removes_the_builtin_of_its_name() {
        let (dir, t) = folder();
        put(&t.join("worklog"), "add-one.py", "print('one')\n");
        let loaded = load(dir.path());
        assert!(
            loaded.templates.iter().all(|t| t.name != "worklog"),
            "{:?}",
            loaded.templates.iter().map(|t| &t.name).collect::<Vec<_>>()
        );
        assert_eq!(loaded.broken.len(), 1, "{:?}", loaded.broken);
        assert_eq!(loaded.broken[0].0, "worklog/");
    }

    /// The readme of a template is `readme.md`; `README.md` is broken with the rename remedy.
    #[test]
    fn a_template_folder_with_readme_in_capitals_is_broken_with_the_rename_remedy() {
        let (dir, t) = folder();
        // A case-insensitive filesystem reads `README.md` as `readme.md`: nothing to test there.
        std::fs::write(t.join("A"), "").unwrap();
        if std::fs::symlink_metadata(t.join("a")).is_ok() {
            return;
        }
        std::fs::remove_file(t.join("A")).unwrap();
        put(&t.join("notes"), "README.md", LEDGER);
        let loaded = load(dir.path());
        assert_eq!(
            loaded.broken,
            [(
                "notes/".to_string(),
                ".codescout/box/templates/notes/ holds README.md, and the readme of a template is named readme.md; rename it"
                    .to_string()
            )]
        );
        assert!(loaded.templates.iter().all(|t| t.name != "notes"));
    }

    /// A folder whose name starts with `.` is not a template, with a readme or without one.
    #[test]
    fn a_dot_folder_of_the_templates_folder_is_never_listed() {
        let (dir, t) = folder();
        plant(&t, ".hidden", LEDGER);
        put(&t.join(".cache"), "x.py", "print('x')\n");
        let loaded = load(dir.path());
        assert!(loaded.broken.is_empty(), "{:?}", loaded.broken);
        assert_eq!(loaded.templates, builtin());
    }

    #[test]
    fn load_reads_a_repository_bundle_with_its_verbs_and_tests() {
        let (dir, t) = folder();
        let notes = plant(&t, "notes", LEDGER);
        put(&notes, "scripts/add-one.py", "print('one')\n");
        put(
            &notes,
            "scripts/tests/test_add_one.py",
            "def test_it(): pass\n",
        );
        let loaded = load(dir.path());
        assert!(loaded.broken.is_empty(), "{:?}", loaded.broken);
        let n = loaded.templates.iter().find(|t| t.name == "notes").unwrap();
        assert_eq!(n.origin, Origin::Repo);
        assert_eq!(
            rels(n),
            ["scripts/add-one.py", "scripts/tests/test_add_one.py"]
        );
        assert_eq!(n.files[0].bytes, b"print('one')\n");
        assert_eq!(verbs(n), ["add-one"]);
        assert!(n.left_out.is_empty(), "{:?}", n.left_out);
    }

    /// The old single-file form: the reason names the remedy after a semicolon.
    #[test]
    fn a_template_file_in_the_folder_is_broken_with_the_move_remedy() {
        let (dir, t) = folder();
        std::fs::write(t.join("notes.md"), LEDGER).unwrap();
        let loaded = load(dir.path());
        assert_eq!(
            loaded.broken,
            [(
                "notes.md".to_string(),
                "a template is a folder; run mkdir -p .codescout/box/templates/notes && git mv .codescout/box/templates/notes.md .codescout/box/templates/notes/readme.md".to_string()
            )]
        );
        assert_eq!(loaded.templates, builtin());
    }

    /// The remedy is a command that works: run in a repository where the file is tracked, it makes
    /// the folder the template.
    #[test]
    fn the_remedy_of_a_template_file_runs_and_makes_the_folder_a_template() {
        let (dir, t) = folder();
        std::fs::write(t.join("notes.md"), LEDGER).unwrap();
        let git = |args: &[&str]| {
            let out = std::process::Command::new("git")
                .args(args)
                .current_dir(dir.path())
                .output()
                .unwrap();
            assert!(out.status.success(), "{args:?}: {out:?}");
        };
        git(&["init", "-q"]);
        git(&["add", "."]);
        let loaded = load(dir.path());
        let reason = &loaded.broken[0].1;
        let command = reason.strip_prefix("a template is a folder; run ").unwrap();
        let out = std::process::Command::new("sh")
            .args(["-c", command])
            .current_dir(dir.path())
            .output()
            .unwrap();
        assert!(out.status.success(), "{command}: {out:?}");
        let loaded = load(dir.path());
        assert!(loaded.broken.is_empty(), "{:?}", loaded.broken);
        assert!(loaded.templates.iter().any(|t| t.name == "notes"));
    }

    /// A stray file beside a good folder of its name does not disable the folder, and its remedy
    /// never points at the readme of the folder.
    #[test]
    fn a_stray_file_beside_a_good_folder_leaves_the_folder_the_template() {
        let (dir, t) = folder();
        plant(&t, "notes", LEDGER);
        std::fs::write(t.join("notes.md"), "stray").unwrap();
        let loaded = load(dir.path());
        let n = loaded.templates.iter().find(|t| t.name == "notes").unwrap();
        assert_eq!(n.origin, Origin::Repo);
        assert_eq!(
            loaded.broken,
            [(
                "notes.md".to_string(),
                "a template is a folder; delete this file, notes/ is the template".to_string()
            )]
        );
    }

    /// A broken folder claims its name: the built-in of that name is not offered beside it.
    #[test]
    fn a_broken_repository_folder_removes_the_builtin_of_its_name() {
        let (dir, t) = folder();
        plant(&t, "worklog", "---\nsummary: no lifetime\n---\n");
        plant(&t, "notes", LEDGER);
        let loaded = load(dir.path());
        assert_eq!(
            loaded
                .templates
                .iter()
                .map(|t| t.name.as_str())
                .collect::<Vec<_>>(),
            [
                "adr",
                "constitution",
                "issues",
                "laws",
                "memory",
                "notes",
                "residuals",
                "rulings",
                "runtime",
                "scratch"
            ]
        );
        assert_eq!(loaded.broken.len(), 1);
        assert_eq!(loaded.broken[0].0, "worklog/");
        assert!(
            loaded.broken[0].1.contains("lifetime"),
            "{:?}",
            loaded.broken
        );
    }

    /// A stray file claims its name too, as a broken folder does: the list and the make agree.
    #[test]
    fn a_stray_repository_file_removes_the_builtin_of_its_name() {
        let (dir, t) = folder();
        std::fs::write(t.join("worklog.md"), LEDGER).unwrap();
        let loaded = load(dir.path());
        assert_eq!(
            loaded
                .templates
                .iter()
                .map(|t| t.name.as_str())
                .collect::<Vec<_>>(),
            [
                "adr",
                "constitution",
                "issues",
                "laws",
                "memory",
                "residuals",
                "rulings",
                "runtime",
                "scratch"
            ]
        );
        assert_eq!(loaded.broken.len(), 1, "{:?}", loaded.broken);
        assert_eq!(loaded.broken[0].0, "worklog.md");
        assert!(
            loaded.broken[0].1.contains("; run mkdir -p ")
                && loaded.broken[0].1.contains(" && git mv "),
            "{:?}",
            loaded.broken
        );
        // Beside a good folder of its name the folder stays the template (the built-in of that
        // name is replaced by it), and the file is broken with the delete remedy.
        plant(&t, "worklog", LEDGER);
        let loaded = load(dir.path());
        let w = loaded
            .templates
            .iter()
            .find(|t| t.name == "worklog")
            .unwrap();
        assert_eq!(w.origin, Origin::Repo);
        assert_eq!(loaded.broken.len(), 1, "{:?}", loaded.broken);
        assert!(
            loaded.broken[0].1.contains("; delete this file"),
            "{:?}",
            loaded.broken
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_readme_that_is_a_link_out_of_the_repository_is_broken_and_its_content_is_never_read() {
        let (dir, t) = folder();
        let outside = tempfile::tempdir().unwrap();
        let secret = outside.path().join("secret.md");
        std::fs::write(&secret, LEDGER.replace("# {title}", "# OUTSIDE-SECRET")).unwrap();
        let linked = t.join("linked");
        std::fs::create_dir_all(&linked).unwrap();
        std::os::unix::fs::symlink(&secret, linked.join("readme.md")).unwrap();
        let loaded = load(dir.path());
        assert_eq!(loaded.templates, builtin());
        assert_eq!(loaded.broken.len(), 1, "{:?}", loaded.broken);
        assert_eq!(loaded.broken[0].0, "linked/");
        assert!(
            loaded.broken[0].1.starts_with("cannot read it: "),
            "{:?}",
            loaded.broken
        );
        assert!(
            !loaded.broken[0].1.contains("OUTSIDE-SECRET"),
            "{:?}",
            loaded.broken
        );
    }

    /// A template folder that is a link: read when it stays in the repository, broken when it
    /// leaves it.
    #[cfg(unix)]
    #[test]
    fn a_template_folder_that_is_a_link_is_read_inside_the_repository_and_broken_outside_it() {
        let (dir, t) = folder();
        let outside = tempfile::tempdir().unwrap();
        plant(
            outside.path(),
            "away",
            &LEDGER.replace("# {title}", "# OUTSIDE-SECRET"),
        );
        std::os::unix::fs::symlink(outside.path().join("away"), t.join("away")).unwrap();
        let kept = dir.path().join("shared/kept");
        std::fs::create_dir_all(&kept).unwrap();
        std::fs::write(kept.join("readme.md"), LEDGER).unwrap();
        std::os::unix::fs::symlink(&kept, t.join("kept")).unwrap();
        let loaded = load(dir.path());
        assert!(
            loaded.templates.iter().any(|t| t.name == "kept"),
            "{:?}",
            loaded.broken
        );
        assert!(loaded.templates.iter().all(|t| t.name != "away"));
        assert_eq!(loaded.broken.len(), 1, "{:?}", loaded.broken);
        assert_eq!(loaded.broken[0].0, "away/");
        assert!(
            loaded.broken[0]
                .1
                .starts_with("cannot read it: the folder is a link that leaves the repository"),
            "{:?}",
            loaded.broken
        );
        assert!(!loaded.broken[0].1.contains("OUTSIDE-SECRET"));
    }

    #[cfg(unix)]
    #[test]
    fn a_dangling_link_and_a_name_that_is_not_utf8_are_broken() {
        use std::os::unix::ffi::OsStrExt;
        let (dir, t) = folder();
        let dangling = t.join("dangling");
        std::fs::create_dir_all(&dangling).unwrap();
        std::os::unix::fs::symlink(dir.path().join("nowhere.md"), dangling.join("readme.md"))
            .unwrap();
        plant(&t, "ok", LEDGER);
        let bad = t.join(std::ffi::OsStr::from_bytes(b"bad\xff"));
        std::fs::create_dir_all(&bad).unwrap();
        std::fs::write(bad.join("readme.md"), LEDGER).unwrap();
        std::fs::write(t.join(std::ffi::OsStr::from_bytes(b"bad\xff.md")), LEDGER).unwrap();
        let loaded = load(dir.path());
        assert_eq!(
            loaded
                .templates
                .iter()
                .filter(|t| t.origin == Origin::Repo)
                .count(),
            1,
            "only `ok` loads"
        );
        let by_file: std::collections::BTreeMap<&str, &str> = loaded
            .broken
            .iter()
            .map(|(f, r)| (f.as_str(), r.as_str()))
            .collect();
        assert_eq!(loaded.broken.len(), 3, "{:?}", loaded.broken);
        assert!(
            by_file["dangling/"].contains("symbolic link whose target does not exist"),
            "{by_file:?}"
        );
        for (file, reason) in &loaded.broken {
            if file.starts_with("bad") {
                assert!(reason.contains("not valid UTF-8"), "{file}: {reason}");
            }
        }
        assert_eq!(
            loaded
                .broken
                .iter()
                .filter(|(f, _)| f.starts_with("bad"))
                .count(),
            2
        );
    }

    #[test]
    fn a_summary_that_is_not_one_short_line_makes_the_folder_broken_with_its_reason() {
        let (dir, t) = folder();
        let long = "x".repeat(SUMMARY_MAX + 1);
        let exact = "y".repeat(SUMMARY_MAX);
        for (name, summary) in [
            ("multi", "\"two\\nlines\"".to_string()),
            ("long", long),
            ("empty", "\"\"".to_string()),
            ("exact", exact),
        ] {
            plant(
                &t,
                name,
                &LEDGER.replace("summary: repo notes", &format!("summary: {summary}")),
            );
        }
        let loaded = load(dir.path());
        let broken: Vec<&str> = loaded.broken.iter().map(|(f, _)| f.as_str()).collect();
        assert_eq!(broken, ["empty/", "long/", "multi/"], "{:?}", loaded.broken);
        for (file, reason) in &loaded.broken {
            assert!(
                reason.contains("`summary` must be one non-empty line"),
                "{file}: {reason}"
            );
        }
        // The longest allowed summary is a template.
        assert!(loaded.templates.iter().any(|t| t.name == "exact"));
    }

    #[test]
    fn load_without_a_templates_folder_is_the_builtin_set() {
        let dir = tempfile::tempdir().unwrap();
        let loaded = load(dir.path());
        assert_eq!(loaded.templates, builtin());
        assert!(loaded.broken.is_empty());
    }

    /// The reason of a refused link is the door's message alone: the door's hint is written for an
    /// agent ("the librarian reads ... your file tools") and is not a reason for a template file.
    #[cfg(unix)]
    #[test]
    fn the_reason_of_a_refused_link_is_one_line_without_the_agent_hint() {
        let (dir, t) = folder();
        let outside = tempfile::tempdir().unwrap();
        let secret = outside.path().join("secret.md");
        std::fs::write(&secret, LEDGER).unwrap();
        let linked = t.join("linked");
        std::fs::create_dir_all(&linked).unwrap();
        std::os::unix::fs::symlink(&secret, linked.join("readme.md")).unwrap();
        let loaded = load(dir.path());
        assert_eq!(loaded.broken.len(), 1, "{:?}", loaded.broken);
        let reason = &loaded.broken[0].1;
        assert_eq!(
            reason,
            "cannot read it: refusing to read `readme.md`: it resolves outside the template folder"
        );
        for needle in [
            "librarian",
            "file tools",
            "hint",
            "Nothing was read",
            &dir.path().display().to_string(),
            &outside.path().display().to_string(),
        ] {
            assert!(!reason.contains(needle), "{needle:?} in {reason}");
        }
        assert!(!reason.contains('\n'), "{reason}");
    }

    /// A file that is gone and is not a link (what a race leaves) is named relative to the root,
    /// as the doc of `read_template` says.
    #[test]
    fn a_file_that_is_gone_is_named_relative_to_the_root() {
        let (_dir, t) = folder();
        let door = ReadDoor::new(vec![t.clone()]);
        let reason = read_template(&door, &t.join("gone.md"), &t).unwrap_err();
        assert!(reason.starts_with("cannot read it: gone.md: "), "{reason}");
        assert!(!reason.contains(&t.display().to_string()), "{reason}");
    }

    /// `\r` ends a line too: a summary with one is not one line.
    #[test]
    fn a_summary_with_a_carriage_return_is_refused() {
        let (dir, t) = folder();
        plant(
            &t,
            "cr",
            &LEDGER.replace("summary: repo notes", "summary: \"two\\rlines\""),
        );
        let loaded = load(dir.path());
        assert_eq!(loaded.broken.len(), 1, "{:?}", loaded.broken);
        assert!(
            loaded.broken[0]
                .1
                .contains("`summary` must be one non-empty line"),
            "{:?}",
            loaded.broken
        );
        assert!(loaded.templates.iter().all(|t| t.name != "cr"));
    }

    /// A verb of a repository template that links to a file of the repository outside the bundle
    /// (`src/x.py`) is refused: the door of `load` is rooted at the bundle, not at the repository.
    #[cfg(unix)]
    #[test]
    fn a_verb_linked_to_a_file_of_the_repository_outside_its_bundle_is_broken() {
        let (dir, t) = folder();
        let notes = plant(&t, "notes", LEDGER);
        put(&notes, "scripts/tests/test_x.py", "def test_x(): pass\n");
        put(dir.path(), "src/x.py", "REPO-SECRET = 1\n");
        std::os::unix::fs::symlink("../../../../../src/x.py", notes.join("scripts/x.py")).unwrap();
        assert_eq!(
            std::fs::read_to_string(notes.join("scripts/x.py")).unwrap(),
            "REPO-SECRET = 1\n",
            "the link reaches the file of the repository"
        );
        let loaded = load(dir.path());
        assert_eq!(loaded.templates, builtin());
        assert_eq!(
            loaded.broken,
            [(
                "notes/".to_string(),
                "cannot read it: refusing to read `scripts/x.py`: it resolves outside the template folder"
                    .to_string()
            )]
        );
        assert!(!format!("{:?}", loaded.broken).contains("REPO-SECRET"));
    }

    /// A bundle with one verb `x` and its test, in a fresh folder.
    fn bundle_with_verb(verb: &str) -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let b = plant(dir.path(), "notes", LEDGER);
        put(&b, &format!("scripts/{verb}.py"), "x = 1\n");
        put(
            &b,
            &format!("scripts/tests/test_{verb}.py"),
            "def test_x(): pass\n",
        );
        (dir, b)
    }

    #[test]
    fn read_bundle_refuses_a_verb_without_its_test() {
        let dir = tempfile::tempdir().unwrap();
        let b = plant(dir.path(), "notes", LEDGER);
        put(&b, "scripts/x.py", "x = 1\n");
        let err = read_bundle(&b, "notes", Origin::Repo).unwrap_err();
        assert!(err.contains("scripts/tests/test_x.py"), "{err}");
        assert!(
            err.contains("; add "),
            "the remedy follows a semicolon: {err}"
        );
        // A hyphen of the verb is `_` in the name of its test.
        put(&b, "scripts/tests/test_x.py", "");
        assert!(read_bundle(&b, "notes", Origin::Repo).is_ok());
        put(&b, "scripts/add-one.py", "");
        let err = read_bundle(&b, "notes", Origin::Repo).unwrap_err();
        assert!(err.contains("scripts/tests/test_add_one.py"), "{err}");
    }

    #[test]
    fn read_bundle_refuses_a_test_without_its_verb() {
        let dir = tempfile::tempdir().unwrap();
        let b = plant(dir.path(), "notes", LEDGER);
        put(&b, "scripts/tests/test_y.py", "");
        let err = read_bundle(&b, "notes", Origin::Repo).unwrap_err();
        assert!(
            err.contains("scripts/tests/test_y.py") && err.contains("; add scripts/y.py"),
            "{err}"
        );
        assert!(err.contains("; "), "the remedy follows a semicolon: {err}");
    }

    #[test]
    fn read_bundle_refuses_a_verb_with_a_core_name_and_keeps_check() {
        let (_dir, b) = bundle_with_verb("find");
        let err = read_bundle(&b, "notes", Origin::Repo).unwrap_err();
        assert!(
            err.contains("scripts/find.py") && err.contains("core name"),
            "{err}"
        );
        assert!(err.contains("; rename "), "{err}");
        let (_dir, b) = bundle_with_verb("check");
        let t = read_bundle(&b, "notes", Origin::Repo).unwrap();
        assert_eq!(
            rels(&t),
            ["scripts/check.py", "scripts/tests/test_check.py"]
        );
        assert_eq!(verbs(&t), ["check"]);
    }

    #[test]
    fn read_bundle_skips_pycache_and_dotfiles() {
        let (_dir, b) = bundle_with_verb("x");
        put(&b, "__pycache__/x.pyc", "");
        put(&b, "scripts/tests/__pycache__/test_x.pyc", "");
        put(&b, ".hidden.py", "");
        put(&b, ".git/config", "");
        let t = read_bundle(&b, "notes", Origin::Repo).unwrap();
        assert_eq!(rels(&t), ["scripts/tests/test_x.py", "scripts/x.py"]);
        assert!(t.left_out.is_empty(), "{:?}", t.left_out);
    }

    #[test]
    fn read_bundle_takes_verbs_and_tests_from_scripts() {
        let (_dir, b) = bundle_with_verb("x");
        put(&b, "scripts/add-one.py", "");
        put(&b, "scripts/tests/test_add_one.py", "");
        put(&b, "scripts/data/rows.json", "{}\n");
        put(&b, "scripts/tests/helper.py", "");
        put(&b, "scripts/tests/sub/test_deep.py", "");
        put(&b, "scripts/tests/Test_x.py", "");
        let t = read_bundle(&b, "notes", Origin::Repo).unwrap();
        assert_eq!(
            rels(&t),
            [
                "scripts/add-one.py",
                "scripts/data/rows.json",
                "scripts/tests/Test_x.py",
                "scripts/tests/helper.py",
                "scripts/tests/sub/test_deep.py",
                "scripts/tests/test_add_one.py",
                "scripts/tests/test_x.py",
                "scripts/x.py",
            ],
            "every file under scripts/ is taken as it is"
        );
        assert_eq!(verbs(&t), ["add-one", "x"]);
        assert!(t.left_out.is_empty(), "{:?}", t.left_out);
    }

    #[test]
    fn a_bundle_scripts_index_is_copied_by_box_new_like_any_file_of_scripts() {
        let (_dir, b) = bundle_with_verb("x");
        put(
            &b,
            "scripts/index.md",
            "- `run.sh`: runs. Run: `sh run.sh`.\n",
        );
        put(&b, "scripts/run.sh", "echo hi\n");
        let t = read_bundle(&b, "notes", Origin::Repo).unwrap();
        let r = rels(&t);
        assert!(r.contains(&"scripts/index.md"), "{r:?}");
        assert!(r.contains(&"scripts/run.sh"), "{r:?}");
        assert_eq!(verbs(&t), ["x"], "the index and the .sh are no verbs");
    }

    #[test]
    fn a_verb_at_the_top_of_a_bundle_is_left_out_with_the_reason() {
        let (_dir, b) = bundle_with_verb("x");
        put(&b, "old.py", "");
        put(&b, "tests/test_old.py", "");
        put(&b, "notes.txt", "");
        put(&b, "data/rows.json", "");
        let t = read_bundle(&b, "notes", Origin::Repo).unwrap();
        assert_eq!(rels(&t), ["scripts/tests/test_x.py", "scripts/x.py"]);
        assert_eq!(verbs(&t), ["x"]);
        assert_eq!(
            t.left_out,
            [
                "data/rows.json",
                "notes.txt",
                "old.py (verbs live in scripts/)",
                "tests/test_old.py"
            ]
        );
    }

    #[test]
    fn read_bundle_wants_a_readme_and_a_folder() {
        let dir = tempfile::tempdir().unwrap();
        let err = read_bundle(&dir.path().join("gone"), "gone", Origin::Repo).unwrap_err();
        assert!(err.starts_with("cannot read it: "), "{err}");
        std::fs::create_dir_all(dir.path().join("bare")).unwrap();
        let err = read_bundle(&dir.path().join("bare"), "bare", Origin::Repo).unwrap_err();
        assert!(err.contains("readme.md") && err.contains("; "), "{err}");
    }

    /// The door of a bundle is rooted at the bundle: a link inside it is read, a link that leaves
    /// it is refused with a reason that names neither the target nor the bundle's location.
    #[cfg(unix)]
    #[test]
    fn read_bundle_reads_a_link_inside_the_bundle_and_refuses_one_that_leaves_it() {
        let (dir, b) = bundle_with_verb("x");
        put(&b, "scripts/lib/impl.txt", "inside = 1\n");
        std::fs::remove_file(b.join("scripts/x.py")).unwrap();
        std::os::unix::fs::symlink(b.join("scripts/lib/impl.txt"), b.join("scripts/x.py")).unwrap();
        let t = read_bundle(&b, "notes", Origin::Repo).unwrap();
        let x = t.files.iter().find(|f| f.rel == "scripts/x.py").unwrap();
        assert_eq!(x.bytes, b"inside = 1\n");
        assert_eq!(
            rels(&t),
            [
                "scripts/lib/impl.txt",
                "scripts/tests/test_x.py",
                "scripts/x.py"
            ]
        );
        assert!(t.left_out.is_empty(), "{:?}", t.left_out);

        // A target beside the bundle, in the folder that holds it, is outside the bundle: a door
        // rooted at the parent of the bundle would admit it, the door of the bundle does not.
        let sibling = dir.path().join("elsewhere/secret.py");
        std::fs::create_dir_all(sibling.parent().unwrap()).unwrap();
        std::fs::write(&sibling, "SIBLING-SECRET = 1\n").unwrap();
        std::fs::remove_file(b.join("scripts/x.py")).unwrap();
        std::os::unix::fs::symlink(&sibling, b.join("scripts/x.py")).unwrap();
        let err = read_bundle(&b, "notes", Origin::Repo).unwrap_err();
        assert!(
            err.starts_with("cannot read it: refusing to read `scripts/x.py`"),
            "{err}"
        );
        assert!(!err.contains("SIBLING-SECRET"), "{err}");

        let outside = tempfile::tempdir().unwrap();
        let secret = outside.path().join("secret.py");
        std::fs::write(&secret, "OUTSIDE-SECRET = 1\n").unwrap();
        std::fs::remove_file(b.join("scripts/x.py")).unwrap();
        std::os::unix::fs::symlink(&secret, b.join("scripts/x.py")).unwrap();
        let err = read_bundle(&b, "notes", Origin::Repo).unwrap_err();
        assert!(
            err.starts_with("cannot read it: refusing to read `scripts/x.py`"),
            "{err}"
        );
        for needle in [
            "OUTSIDE-SECRET",
            &outside.path().display().to_string(),
            &dir.path().display().to_string(),
        ] {
            assert!(!err.contains(needle), "{needle:?} in {err}");
        }
        assert!(!err.contains('\n'), "{err}");
        // A `tests` link to a folder outside is a file, not a folder: its tests are not taken.
        std::fs::remove_file(b.join("scripts/x.py")).unwrap();
        std::fs::write(b.join("scripts/x.py"), "x = 1\n").unwrap();
        std::fs::write(outside.path().join("test_x.py"), "OUTSIDE-SECRET = 2\n").unwrap();
        std::fs::remove_dir_all(b.join("scripts/tests")).unwrap();
        std::os::unix::fs::symlink(outside.path(), b.join("scripts/tests")).unwrap();
        let err = read_bundle(&b, "notes", Origin::Repo).unwrap_err();
        assert!(err.contains("scripts/tests/test_x.py"), "{err}");
        assert!(!err.contains("OUTSIDE-SECRET"), "{err}");
    }
}
