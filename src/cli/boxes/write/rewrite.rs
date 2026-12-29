//! The verbs that change an entry that exists: `codescout box <key> now`, `edit` and `close`, and
//! [`lands_elsewhere`], the check that the box functions can reach the entry a write names (they
//! are given its key). The module doc of the parent has the grammar and the output.

use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use anyhow::Result;
use serde_json::{json, Map, Value};

use super::super::batch;
use super::super::contract::{gate, hashed_names, planned_files, StatusWrite};
use super::super::door::LibrarianDoor;
use super::super::files::{
    attach_step, check_destinations, check_hidden, check_sources, gitignore_dirty,
    hidden_in_worktree, prepare_hidden, prepare_hidden_after_write, root_relative_notes,
    with_gitignore_note, AttachStep, HiddenError,
};
use super::super::guard::BranchGuard;
use super::super::read::{resolve, rows, Row};
use super::super::record::{
    changed_files, record_or_commit, say_not_recorded, Landing, Lock, Recorder, Step, Writes,
};
use super::{
    attach_arg, changed, context_of, ignored_note, input_of, is_attach, is_json_arg,
    move_under_fields, no_value_note, pending_answer_with, project_flag, refusal_of, refused,
    size_fields, take_last, text_arg_for, unknown_box, Flag, Refusal, Source,
};
use crate::cli::hot_view::Outcome;
use crate::cli::text_fields::TextArg;
use crate::librarian::lifecycle::collection::{
    load_collection_lenient, readme_schema, refuse_old_layout, resolve as address_of,
};
use crate::librarian::lifecycle::schema::{CollectionSchema, CommitMode};
use crate::memory::intent::boxes::{
    box_close_with, box_edit_all_with_distinct, box_now, box_rewrite_with_distinct,
    box_set_with_tags_relations_distinct_and_force, linked_worktree, BodyChange, DocDoor,
};

/// The verbs that change an entry that exists. Each place that depends on the verb matches it
/// exhaustively, so a new verb cannot take the grammar of another by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RewriteVerb {
    Now,
    Edit,
    Close,
}

impl RewriteVerb {
    pub(super) fn name(self) -> &'static str {
        match self {
            RewriteVerb::Now => "now",
            RewriteVerb::Edit => "edit",
            RewriteVerb::Close => "close",
        }
    }

    /// Whether the verb has the flags `--old` and `--new`.
    fn takes_old_and_new(self) -> bool {
        match self {
            RewriteVerb::Edit => true,
            RewriteVerb::Now | RewriteVerb::Close => false,
        }
    }

    /// Whether the status follows the entry as an argument.
    fn takes_status(self) -> bool {
        match self {
            RewriteVerb::Close => true,
            RewriteVerb::Now | RewriteVerb::Edit => false,
        }
    }

    /// Whether the verb has the flags `--attach` and `--hidden`.
    fn takes_attach(self) -> bool {
        match self {
            RewriteVerb::Edit => true,
            RewriteVerb::Now | RewriteVerb::Close => false,
        }
    }
}

/// What `now`, `edit` and `close` do to an entry.
#[derive(Debug, Clone, PartialEq, Eq)]
// One value per command line, so the size of `Set` next to the others costs nothing.
#[allow(clippy::large_enum_variant)]
pub(super) enum Change {
    Now {
        text: String,
    },
    /// Replace, in the body and in this order, the one occurrence of each `old` with its `new`: one
    /// pair for `--old T --new T` or the JSON `{"old", "new"}`, more for a repeated pair. All apply
    /// or none is written.
    Edit {
        edits: Vec<(String, String)>,
    },
    /// Replace the entry's whole body with `body` (`--text body SOURCE` or JSON `{"body": ...}`),
    /// keeping its frontmatter and key.
    ReplaceBody {
        body: String,
    },
    /// Set the `title`, the declared `fields`, the `status` (a status that is not terminal),
    /// tags (`--tag` / `--untag`), and structural `## Relations` edges (`--rel` / `--unrel`) of
    /// the entry in one atomic update; a `null` field is deleted. A `body` change goes in the same
    /// update; it does not come with `--rel` or `--unrel`.
    Set {
        title: Option<String>,
        fields: Map<String, Value>,
        status: Option<String>,
        /// Tags to add (`--tag`) and to remove (`--untag`); the entry keeps its other tags.
        tag_add: Vec<String>,
        tag_remove: Vec<String>,
        /// Structural relations to add (`(raw_rel, raw_target)`).
        rel_add: Vec<(String, String)>,
        /// Structural relations to remove (`(raw_rel, raw_target)`).
        rel_remove: Vec<(String, String)>,
        /// Live entries declared orthogonal (`--distinct-from` / JSON `"distinct_from"`).
        distinct_from: Vec<String>,
        body: Option<BodyChange>,
    },
    /// Move the entry to the terminal status `status`, with the `reason` when one is given.
    Close {
        status: String,
        reason: Option<String>,
    },
}

impl Change {
    /// The verb that makes the change.
    fn verb(&self) -> RewriteVerb {
        match self {
            Change::Now { .. } => RewriteVerb::Now,
            Change::Edit { .. } | Change::ReplaceBody { .. } | Change::Set { .. } => {
                RewriteVerb::Edit
            }
            Change::Close { .. } => RewriteVerb::Close,
        }
    }
}

/// The arguments of `now`, `edit` and `close`, before any input is read.
#[derive(Debug, Default, PartialEq, Eq)]
struct RewriteArgs {
    entry: Option<String>,
    /// The status that follows the entry (`close`).
    status: Option<String>,
    /// `--title` (`edit`), as `add` takes it: the same as `{"title": …}`.
    title: Option<String>,
    old: Option<String>,
    new: Option<String>,
    /// The `--old` and the `--new` after the first of each, in the order given: the pairs that follow
    /// the first one.
    extra_old: Vec<String>,
    extra_new: Vec<String>,
    texts: Vec<TextArg>,
    encoded: bool,
    /// The argument that starts with `{`.
    json: Option<String>,
    /// A lone `-` (`edit`): read the JSON object on stdin, beside what the flags give.
    json_from_stdin: bool,
    /// The words after the entry (`now`: the text) or after the status (`close`: the reason).
    words: Option<String>,
    /// Each `--attach <file>` (`edit`), in the order given.
    attach: Vec<String>,
    /// `--hidden` (`edit`, with `--attach`): the files go to `.hidden/<entry-key>/`.
    hidden: bool,
    /// Each `--tag <T>` and `--untag <T>` (`edit`), in the order given.
    tag: Vec<String>,
    untag: Vec<String>,
    /// Structural relations to add/remove (`edit`).
    rel_add: Vec<(String, String)>,
    rel_remove: Vec<(String, String)>,
    /// Live entries declared orthogonal (`--distinct-from` on `edit`).
    distinct_from: Vec<String>,
    /// `--force` (`edit` / `take`): reclaim an active peer `taken` claim.
    force: bool,
}

/// Read the arguments of `verb`: the entry, the status after it (`close`), `--old`, `--new` and
/// `--status` (`edit`), `--text`, `--encoded` and one JSON object. A repeated `--old` and `--new` are
/// further pairs of the body edit, and a different number of the two is refused; any other flag given
/// twice keeps its last value, a
/// flag without its value and a flag the verb does not have are ignored, and so are the words that
/// no use is found for; each says so in `notes`. The words after the entry of `now` are its text,
/// and the words after the status of `close` are its reason. `--text` is read by [`text_arg_for`]:
/// `now` (the body) and `close` (the reason) read a lone `-` or text as their one text field, and
/// `edit`, which has none, refuses a `--text` without its field and source. `--project` (moved
/// before the key when it names a directory) is refused.
fn rewrite_flags(
    verb: RewriteVerb,
    args: &[String],
    notes: &mut Vec<String>,
) -> Result<RewriteArgs, String> {
    let name = verb.name();
    let mut a = RewriteArgs::default();
    let mut rest: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--old" | "--new" | "--status" | "--title" if verb.takes_old_and_new() => {
                let slot = match arg {
                    "--old" => &mut a.old,
                    "--new" => &mut a.new,
                    "--title" => &mut a.title,
                    _ => &mut a.status,
                };
                match args.get(i + 1) {
                    // A second `--old` or `--new` starts a further pair, as `edits[]` of `edit_file`.
                    Some(value) if slot.is_some() && arg == "--old" => {
                        a.extra_old.push(value.clone())
                    }
                    Some(value) if slot.is_some() && arg == "--new" => {
                        a.extra_new.push(value.clone())
                    }
                    Some(value) => take_last(slot, arg, value, notes),
                    None => notes.push(no_value_note(arg)),
                }
                i += 2;
            }
            "--tag" | "--untag" if verb.takes_old_and_new() => {
                match args.get(i + 1).map(|v| v.trim()).filter(|v| !v.is_empty()) {
                    Some(value) if arg == "--tag" => a.tag.push(value.to_string()),
                    Some(value) => a.untag.push(value.to_string()),
                    None => notes.push(no_value_note(arg)),
                }
                i += 2;
            }
            _ if verb.takes_old_and_new()
                && (arg.starts_with("--tag=") || arg.starts_with("--untag=")) =>
            {
                let (name, value) = arg.split_once('=').unwrap_or((arg, ""));
                match value.trim() {
                    "" => notes.push(no_value_note(name)),
                    value if name == "--tag" => a.tag.push(value.to_string()),
                    value => a.untag.push(value.to_string()),
                }
                i += 1;
            }
            "--text" => {
                let single = match verb {
                    RewriteVerb::Now => Some("body"),
                    RewriteVerb::Close => Some("reason"),
                    RewriteVerb::Edit => None,
                };
                let (text, used) = text_arg_for(args, i, single, notes)?;
                a.texts.push(text);
                i += used;
            }
            _ if is_attach(arg) => {
                let (path, used) = attach_arg(args, i, notes);
                match path {
                    Some(path) if verb.takes_attach() => a.attach.push(path),
                    Some(_) => notes.push(not_for_verb("--attach", name)),
                    None => {}
                }
                i += used;
            }
            "--hidden" => {
                if verb.takes_attach() {
                    a.hidden = true;
                } else {
                    notes.push(not_for_verb(arg, name));
                }
                i += 1;
            }
            "--force" => {
                if verb == RewriteVerb::Edit {
                    a.force = true;
                } else {
                    notes.push(not_for_verb(arg, name));
                }
                i += 1;
            }
            "--encoded" => {
                a.encoded = true;
                i += 1;
            }
            "--project" => return Err(project_flag(name)),
            "-" if verb == RewriteVerb::Edit => {
                if a.json_from_stdin {
                    return Err(super::DUPLICATE_JSON.into());
                }
                a.json_from_stdin = true;
                notes.push("read `-` as the JSON object on stdin".to_string());
                i += 1;
            }
            flag if flag.starts_with("--") => {
                if verb == RewriteVerb::Edit {
                    if let Some((bare_key, used)) =
                        crate::librarian::kg::hydrate::parse_distinct_from_cli_arg(args, i)?
                    {
                        if !a.distinct_from.contains(&bare_key) {
                            a.distinct_from.push(bare_key);
                        }
                        i += used;
                        continue;
                    }
                    if let Some((is_remove, raw_rel, raw_target, used)) =
                        crate::librarian::kg::hydrate::parse_rel_cli_arg(args, i, true)?
                    {
                        if is_remove {
                            a.rel_remove.push((raw_rel, raw_target));
                        } else {
                            a.rel_add.push((raw_rel, raw_target));
                        }
                        i += used;
                        continue;
                    }
                }
                return Err(format!(
                    "`{flag}` is not a flag of `{name}`; a flag that follows is not guessed at, because its value would be read as text"
                ));
            }
            _ => {
                rest.push(arg);
                i += 1;
            }
        }
    }
    if a.extra_old.len() != a.extra_new.len() {
        let count =
            |first: &Option<String>, more: &[String]| usize::from(first.is_some()) + more.len();
        return Err(format!(
            "`--old` was given {} times and `--new` {}; they come in pairs, `--old T --new T` each, \
             and a pair that is not whole would be guessed at",
            count(&a.old, &a.extra_old),
            count(&a.new, &a.extra_new)
        ));
    }
    if let Some(at) = rest.iter().position(|r| is_json_arg(r)) {
        if a.json_from_stdin {
            return Err(super::DUPLICATE_JSON.into());
        }
        a.json = Some(rest.remove(at).to_string());
    }
    if !rest.is_empty() {
        a.entry = Some(rest.remove(0).to_string());
    }
    if verb.takes_status() && !rest.is_empty() {
        a.status = Some(rest.remove(0).to_string());
    }
    if !rest.is_empty() {
        // `-` is stdin in the whole box CLI: alone, the text of `now` and the reason of `close`
        // come from there; after words it would give that text twice.
        let mut words_or_stdin = |field: &str, what: &str, place: &str, form: &str| {
            if rest == ["-"] {
                a.texts.push(TextArg {
                    field: field.to_string(),
                    source: "-".to_string(),
                    inline: false,
                });
                notes.push(format!("read `-` as the {what} on stdin"));
            } else if rest.last() == Some(&"-") {
                return Err(super::words_and_dash(form, what));
            } else {
                a.words = Some(rest.join(" "));
                notes.push(format!("read the words after the {place} as the {what}"));
            }
            Ok(())
        };
        match verb {
            RewriteVerb::Now => words_or_stdin("body", "text", "entry", "now <entry>")?,
            RewriteVerb::Close => {
                words_or_stdin("reason", "reason", "status", "close <entry> <status>")?
            }
            RewriteVerb::Edit => notes.push(ignored_note(
                &rest,
                "`edit` changes the body with --old and --new or --text body SOURCE, or the \
                 frontmatter with a JSON object {\"title\": …, \"fields\": {…}, \"status\": …} \
                 (or --status S)",
            )),
        }
    }
    if a.hidden && a.attach.is_empty() {
        notes.push("`--hidden` applies to `--attach`, and no `--attach` was given; ignored".into());
        a.hidden = false;
    }
    Ok(a)
}

/// The entry that a run of `verb` names in `args`, as [`rewrite_flags`] reads them: the first word
/// that is no flag, no flag value and no JSON object. `None` when the arguments are refused or name
/// no entry. The words that no use is found for are not reported here.
pub(super) fn entry_word(verb: RewriteVerb, args: &[String]) -> Option<String> {
    rewrite_flags(verb, args, &mut Vec::new()).ok()?.entry
}

/// The whole tag list after `--tag` and `--untag`: the tags the entry has, without those to remove,
/// then those to add that it lacks. `None` when neither flag was given, so the tags stay as they are.
fn tags_after(current: &[String], add: &[String], remove: &[String]) -> Option<Vec<String>> {
    if add.is_empty() && remove.is_empty() {
        return None;
    }
    let mut tags: Vec<String> = current
        .iter()
        .filter(|t| !remove.contains(t))
        .cloned()
        .collect();
    for tag in add {
        if !tags.contains(tag) {
            tags.push(tag.clone());
        }
    }
    Some(tags)
}

/// The note for a flag that only `edit` has, given to another verb: it is ignored.
fn not_for_verb(flag: &str, verb: &str) -> String {
    format!("`{flag}` is a flag of `edit`, not of `{verb}`; ignored")
}

/// The refusal of a relation edit next to a body change: both write the body.
const RELATIONS_AND_BODY: &str = "`--rel` and `--unrel` (`relations`, `unrelations`) change \
     `## Relations` and cannot be combined with `body` or `old`/`new`; give one or the other";

/// The keys of an `edit` object.
const EDIT_KEYS: [&str; 10] = [
    "old",
    "new",
    "body",
    "title",
    "fields",
    "status",
    "relations",
    "unrelations",
    "distinct_from",
    "force",
];

/// The schema of the collection `key` names, read from its readme alone ([`readme_schema`]): no
/// entry file is opened, so each call reads one file where the core then loads the collection.
/// `None` where the core's load would refuse before reading an entry: the old layout, a key that
/// names no one collection, no readme, or a readme that gives no schema.
fn schema_of(root: &Path, key: &str) -> Option<CollectionSchema> {
    refuse_old_layout(root).ok()?;
    readme_schema(root, &address_of(root, key).ok()?)
}

/// The names of the fields the box `key` declares: empty when its schema cannot be read, so a
/// readme that cannot be read changes no call that needs none of them.
fn declared_names(root: &Path, key: &str) -> BTreeSet<String> {
    schema_of(root, key)
        .map(|schema| schema.fields.keys().cloned().collect())
        .unwrap_or_default()
}

/// The status the box `key` declares that `word` is an alias of (`status_aliases`), or `None`: a
/// declared status is never swapped, and a readme that cannot be read, a key that names no one
/// collection, or a word that is neither a status nor an alias leaves the word to the core, whose
/// refusal (the statuses, or the schema error of a bad alias map) stays as it was.
fn aliased_status(root: &Path, key: &str, word: &str) -> Option<String> {
    match schema_of(root, key)?.status_named(word) {
        Some((target, true)) => Some(target.to_string()),
        _ => None,
    }
}

/// The change that `obj` holds for `verb`, or the refusal of what breaks its contract. The
/// JSON readings of `close` (a `body` is the reason) and of `edit` (a declared field, `revisit_by`
/// or `revisit_when` at the top level is moved under `fields`, [`move_under_fields`]) come first; each
/// puts one line on `notes`. A key they do not read is refused.
fn change_of(
    verb: RewriteVerb,
    obj: &Map<String, Value>,
    declared: &BTreeSet<String>,
    notes: &mut Vec<String>,
) -> Result<Change, Refusal> {
    let (allowed, keys): (&[&str], &str) = match verb {
        RewriteVerb::Now => (&["text", "body"], "text (or body)"),
        RewriteVerb::Edit => (
            &EDIT_KEYS,
            "old, new, or body (the body), or title, fields, status (the frontmatter)",
        ),
        RewriteVerb::Close => (&["status", "text", "reason"], "status, text (or reason)"),
    };
    let mut read = obj.clone();
    match verb {
        RewriteVerb::Edit => move_under_fields(&mut read, allowed, declared, notes)?,
        RewriteVerb::Close => {
            let given = |name: &str| read.get(name).is_some_and(|v| !v.is_null());
            if given("body") && !given("text") && !given("reason") {
                if let Some(body) = read.remove("body") {
                    read.insert("reason".to_string(), body);
                    notes.push(
                        "read `body` as `reason`: `close` takes its text as `reason`".to_string(),
                    );
                }
            }
        }
        RewriteVerb::Now => {}
    }
    let obj = &read;
    if let Some(other) = obj.keys().find(|k| !allowed.contains(&k.as_str())) {
        let hint = match verb {
            RewriteVerb::Close => {
                ". To supply a reason, use `--text reason -` and put the reason on stdin"
            }
            _ => "",
        };
        return Err(Refusal::new(format!(
            "`{other}` is not a key of `{}`; the keys are: {keys}{hint}",
            verb.name()
        )));
    }
    let text = |name: &str| -> Result<Option<String>, Refusal> {
        match obj.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) => Ok(Some(s.clone())),
            Some(_) => Err(Refusal::new(format!("`{name}` must be a string"))),
        }
    };
    match verb {
        RewriteVerb::Now => {
            let text = match (text("text")?, text("body")?) {
                (Some(_), Some(_)) => {
                    return Err(Refusal::new(
                        "`text` and `body` both give the text; give the text once",
                    ))
                }
                (a, b) => a.or(b),
            };
            match text {
                Some(t) if !t.trim().is_empty() => Ok(Change::Now { text: t }),
                _ => Err(Refusal::new(
                    "`text` is missing or empty; it must be a non-empty string",
                )),
            }
        }
        RewriteVerb::Edit => {
            let fields = match obj.get("fields") {
                None | Some(Value::Null) => Map::new(),
                Some(Value::Object(m)) => m.clone(),
                Some(_) => {
                    return Err(Refusal::new(
                        "`fields` must be a JSON object such as {\"confidence\": \"med\"}",
                    ))
                }
            };
            let title = match text("title")? {
                Some(t) if t.trim().is_empty() => {
                    return Err(Refusal::new(
                        "`title` is empty; it must be a non-empty string",
                    ))
                }
                t => t.map(|t| t.trim().to_string()),
            };
            let status =
                match text("status")? {
                    Some(s) if s.trim().is_empty() => return Err(Refusal::new(
                        "`status` is empty; it must be a status of the box that is not terminal",
                    )),
                    s => s.map(|s| s.trim().to_string()),
                };
            let rel_add = match obj.get("relations") {
                None | Some(Value::Null) => Vec::new(),
                Some(v) => crate::librarian::kg::hydrate::parse_json_relation_map(v, "relations")
                    .map_err(Refusal::new)?,
            };
            let rel_remove = match obj.get("unrelations") {
                None | Some(Value::Null) => Vec::new(),
                Some(v) => crate::librarian::kg::hydrate::parse_json_relation_map(v, "unrelations")
                    .map_err(Refusal::new)?,
            };
            let distinct_from = match obj.get("distinct_from") {
                None | Some(Value::Null) => Vec::new(),
                Some(Value::Array(items)) => items
                    .iter()
                    .map(|v| {
                        v.as_str().map(|s| {
                            let t = s.trim();
                            t.strip_prefix("[[")
                                .and_then(|r| r.strip_suffix("]]"))
                                .unwrap_or(t)
                                .trim()
                                .to_string()
                        })
                    })
                    .collect::<Option<Vec<String>>>()
                    .ok_or_else(|| {
                        Refusal::new("`distinct_from` must be an array of entry keys")
                    })?,
                Some(_) => {
                    return Err(Refusal::new(
                        "`distinct_from` must be an array of entry keys, such as [\"2026-11-01-the-other\"]",
                    ))
                }
            };
            let sets = title.is_some()
                || !fields.is_empty()
                || status.is_some()
                || !rel_add.is_empty()
                || !rel_remove.is_empty();
            let has_old_new = obj.contains_key("old") || obj.contains_key("new");
            let has_body = obj.contains_key("body");
            if has_body && has_old_new {
                return Err(Refusal::new(
                    "`body` replaces the whole body and cannot be combined with `old` or `new`; \
                     give one or the other",
                ));
            }
            let body = if has_body {
                let replacement = match text("body")? {
                    Some(b) if !b.trim().is_empty() => b,
                    _ => {
                        return Err(Refusal::new(
                            "`body` is missing or empty; it must be a non-empty string",
                        ))
                    }
                };
                Some(BodyChange::Whole(replacement))
            } else if has_old_new {
                let old = match text("old")? {
                    Some(o) if !o.is_empty() => o,
                    _ => return Err(Refusal::new(
                        "`old` is missing or empty; it must be the text to replace, a non-empty string",
                    )),
                };
                let new = text("new")?.ok_or_else(|| {
                    Refusal::new(
                        "`new` is missing; give the replacement (an empty string deletes `old`)",
                    )
                })?;
                Some(BodyChange::Pairs(vec![(old, new)]))
            } else {
                None
            };
            if sets || (!distinct_from.is_empty() && body.is_none()) {
                if body.is_some() && !(rel_add.is_empty() && rel_remove.is_empty()) {
                    return Err(Refusal::new(RELATIONS_AND_BODY));
                }
                return Ok(Change::Set {
                    title,
                    fields,
                    status,
                    tag_add: Vec::new(),
                    tag_remove: Vec::new(),
                    rel_add,
                    rel_remove,
                    distinct_from,
                    body,
                });
            }
            match body {
                Some(BodyChange::Whole(body)) => Ok(Change::ReplaceBody { body }),
                Some(BodyChange::Pairs(edits)) => Ok(Change::Edit { edits }),
                None => Err(Refusal::new(
                    if obj.contains_key("fields") || obj.contains_key("title") {
                        "nothing to change: `title` and `fields` are empty or null"
                    } else {
                        "no change was given: give `old` and `new` or `body` (the body), or \
                         `title`, `fields` and `status` (the frontmatter)"
                    },
                )),
            }
        }
        RewriteVerb::Close => {
            let status = match text("status")? {
                Some(s) if !s.trim().is_empty() => s,
                _ => {
                    return Err(Refusal::new(
                        "`status` is missing or empty; it must be a terminal status of the box",
                    ))
                }
            };
            let reason = match (text("text")?, text("reason")?) {
                (Some(_), Some(_)) => {
                    return Err(Refusal::new(
                        "`text` and `reason` both give the reason; give the reason once",
                    ))
                }
                (a, b) => a.or(b),
            };
            if reason.as_ref().is_some_and(|r| r.trim().is_empty()) {
                return Err(Refusal::new(
                    "the reason is empty; give the text of the reason, or leave it out",
                ));
            }
            Ok(Change::Close { status, reason })
        }
    }
}

/// What `now`, `edit` or `close` is asked to do to an entry: the files of `--attach` come with `edit`.
#[derive(Debug)]
pub(super) struct Rewrite {
    /// The entry as the command line names it: a key, a fragment of a key or a title.
    pub(super) entry: String,
    /// The change to the entry; `None` for an `edit` that attaches files and changes nothing else.
    pub(super) change: Option<Change>,
    /// Live entries declared orthogonal (`--distinct-from` / JSON `"distinct_from"`).
    pub(super) distinct_from: Vec<String>,
    /// The files of `--attach`, checked ([`check_sources`]).
    pub(super) attach: Vec<PathBuf>,
    /// `--hidden`: they go to `.hidden/<entry-key>/`.
    pub(super) hidden: bool,
    /// `--force` / `{"force": true}` (`edit` / `take`): reclaim an active peer `taken` claim.
    pub(super) force: bool,
}

/// The entry argument, the change of `verb` and the files of `--attach` that `args` and `stdin` give,
/// or the refusal of the input. The entry is named before any input is read. An `edit` with
/// `--attach` and no other change is valid, and its stdin is not read without `-`. The files are
/// checked against the checkout `root` ([`check_sources`]), and `--attach --hidden` is refused in a
/// linked worktree of `key`'s repository ([`hidden_in_worktree`]); nothing is written here.
pub(super) fn rewrite_args(
    root: &Path,
    key: &str,
    verb: RewriteVerb,
    args: &[String],
    stdin: &mut dyn Read,
    notes: &mut Vec<String>,
) -> Result<Rewrite, Refusal> {
    let name = verb.name();
    let a = rewrite_flags(verb, args, notes)?;
    let Some(entry) = a.entry.clone() else {
        return Err(Refusal::new(format!(
            "`{name}` needs an entry: codescout box <key> {name} <entry> …; <entry> is a key, a \
             fragment of a key or a title"
        )));
    };
    let (flags, none_given) = match verb {
        RewriteVerb::Edit => (
            vec![
                Flag::new("--old", "old", None, &a.old),
                Flag::new("--new", "new", None, &a.new),
                Flag::new("--status", "status", None, &a.status),
                Flag::new("--title", "title", None, &a.title),
            ],
            "no change was given: pass --old T --new T, --text body SOURCE, or one JSON object \
             {\"old\": …, \"new\": …} or {\"body\": …} (the body) or {\"title\": …, \"fields\": \
             {…}, \"status\": …} (the frontmatter; --status S sets the status) as an argument or \
             on stdin, or --attach F",
        ),
        RewriteVerb::Now => (
            vec![Flag::new(
                "the words after the entry",
                "text",
                Some("body"),
                &a.words,
            )],
            "no text was given: pass --text body - (or a file), or one JSON object {\"text\": …} \
             as an argument or on stdin",
        ),
        RewriteVerb::Close => (
            vec![
                Flag::new("status", "status", None, &a.status),
                Flag::new(
                    "the words after the status",
                    "text",
                    Some("reason"),
                    &a.words,
                ),
            ],
            "no status was given: pass it after the entry (codescout box <key> close <entry> \
             <status>), or one JSON object {\"status\": …, \"text\": …} as an argument or on stdin",
        ),
    };
    let no_core_input =
        a.json.is_none() && a.texts.is_empty() && flags.iter().all(|f| f.value.is_none());
    let tag_edit = !a.tag.is_empty() || !a.untag.is_empty();
    let rel_edit = !a.rel_add.is_empty() || !a.rel_remove.is_empty();
    let distinct_edit = !a.distinct_from.is_empty();
    let extra_set = tag_edit || rel_edit;
    let nothing_to_change = no_core_input && a.attach.is_empty() && !extra_set && !distinct_edit;
    let none_given = if a.json_from_stdin {
        "`-` reads the JSON object on stdin, and stdin is empty; send one, or drop `-`"
    } else {
        none_given
    };
    let src = Source {
        json: a.json.as_deref(),
        flags,
        texts: &a.texts,
        encoded: a.encoded,
        json_on_stdin: a.json_from_stdin || nothing_to_change,
        none_given,
    };
    let mut all_distinct = a.distinct_from.clone();
    let mut force = a.force;
    let change = if no_core_input && !nothing_to_change && !a.json_from_stdin {
        // `--tag` / `--untag` / `--rel` / `--unrel` / `--distinct-from` / `--attach` alone are the
        // whole change: stdin is not read.
        None
    } else {
        match input_of(&src, stdin) {
            Ok(obj) => {
                if a.json_from_stdin
                    && no_core_input
                    && obj.iter().all(|(k, v)| k == "force" || v.is_null())
                {
                    return Err(Refusal::new(
                        "the JSON object on stdin holds no change; send one, or drop `-`",
                    ));
                }
                match obj.get("force") {
                    None | Some(Value::Null) => {}
                    Some(Value::Bool(b)) => force |= *b,
                    Some(_) => return Err(Refusal::new("`force` must be a boolean")),
                }
                for df in obj
                    .get("distinct_from")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                {
                    let clean = df
                        .trim()
                        .strip_prefix("[[")
                        .and_then(|r| r.strip_suffix("]]"))
                        .unwrap_or(df.trim())
                        .trim()
                        .to_string();
                    if !clean.is_empty() && !all_distinct.contains(&clean) {
                        all_distinct.push(clean);
                    }
                }
                // The readme is read only for a key `edit` may have to move under `fields`.
                let declared = match verb {
                    RewriteVerb::Edit if obj.keys().any(|k| !EDIT_KEYS.contains(&k.as_str())) => {
                        declared_names(root, key)
                    }
                    _ => BTreeSet::new(),
                };
                Some(change_of(verb, &obj, &declared, notes)?)
            }
            Err(r) => return Err(r),
        }
    };
    let set_of = |body: Option<BodyChange>| Change::Set {
        title: None,
        fields: Map::new(),
        status: None,
        tag_add: a.tag.clone(),
        tag_remove: a.untag.clone(),
        rel_add: a.rel_add.clone(),
        rel_remove: a.rel_remove.clone(),
        distinct_from: all_distinct.clone(),
        body,
    };
    let change = match (change, extra_set, !all_distinct.is_empty()) {
        (None, true, _) | (None, false, true) => Some(set_of(None)),
        (
            Some(Change::Set {
                title,
                fields,
                status,
                mut rel_add,
                mut rel_remove,
                mut distinct_from,
                body,
                ..
            }),
            _,
            _,
        ) => {
            if body.is_some() && rel_edit {
                return Err(Refusal::new(RELATIONS_AND_BODY));
            }
            rel_add.extend(a.rel_add.clone());
            rel_remove.extend(a.rel_remove.clone());
            for df in &all_distinct {
                if !distinct_from.contains(df) {
                    distinct_from.push(df.clone());
                }
            }
            Some(Change::Set {
                title,
                fields,
                status,
                tag_add: a.tag.clone(),
                tag_remove: a.untag.clone(),
                rel_add,
                rel_remove,
                distinct_from,
                body,
            })
        }
        (Some(Change::Edit { .. } | Change::ReplaceBody { .. }), true, _) if rel_edit => {
            return Err(Refusal::new(RELATIONS_AND_BODY))
        }
        (Some(Change::Edit { edits }), true, _) => Some(set_of(Some(BodyChange::Pairs(edits)))),
        (Some(Change::ReplaceBody { body }), true, _) => {
            Some(set_of(Some(BodyChange::Whole(body))))
        }
        (change, _, _) => change,
    };
    // The pairs after the first one (`--old T --new T` repeated) follow it, in the order given.
    let mut change = change;
    if !a.extra_old.is_empty() {
        if let Some(
            Change::Edit { edits }
            | Change::Set {
                body: Some(BodyChange::Pairs(edits)),
                ..
            },
        ) = &mut change
        {
            edits.extend(a.extra_old.iter().cloned().zip(a.extra_new.iter().cloned()));
            notes.push(format!(
                "applied {} --old/--new pairs in order; none is written unless every one applies",
                edits.len()
            ));
        }
    }
    // The one point where a status word reaches the core, whichever way it was given (after the
    // entry, `--status`, the `status` of a JSON object): an alias the readme declares is swapped
    // for its target, and the core judges the target.
    if let Some(
        Change::Close { status, .. }
        | Change::Set {
            status: Some(status),
            ..
        },
    ) = &mut change
    {
        if let Some(target) = aliased_status(root, key, status) {
            notes.push(format!(
                "read the status `{status}` as `{target}` (an alias box `{key}` declares)"
            ));
            *status = target;
        }
    }
    let mut attach = Vec::new();
    if !a.attach.is_empty() {
        attach = check_sources(root, &a.attach)?;
        notes.extend(root_relative_notes(root, &a.attach));
        if a.hidden {
            if let Some(wt) = linked_worktree(root) {
                return Err(hidden_in_worktree(key, name, &wt));
            }
        }
    }
    Ok(Rewrite {
        entry,
        change,
        distinct_from: all_distinct,
        attach,
        hidden: a.hidden,
        force,
    })
}

/// The refusal for the entry `row` when a write cannot reach it: an archived entry is not the box
/// functions' to find. A live or closed entry is reached by its key, which names it even when
/// another entry has its title.
pub(in super::super) fn lands_elsewhere(row: &Row<'_>) -> Option<Refusal> {
    let key = row.node.key.as_str();
    row.node.archived.then(|| {
        Refusal::new(format!(
            "the entry {key} is archived; a write changes the entries that are not in archive/"
        ))
    })
}

/// `now`, `edit` or `close` (`rw.change`) on the entry of the box `key` that `rw.entry` names, through
/// `door`. The entry is named as `show` names it ([`resolve`]: a key, a fragment of a key or a
/// title), and the box function ([`box_now`], [`box_edit_all`], [`box_set`], [`box_close_with`]) is given its key.
/// `close` of an entry that is closed already is refused by [`box_close_with`], naming its status.
/// A box that cannot be read whole is left to the box function, which refuses it in its own words.
/// Nothing is committed: the answer is the key of the entry and the one `git add … && git commit …`
/// line to run ([`commit_line`]). A move into a status the `files:` contract of the readme binds is
/// refused first when the entry breaks it ([`gate`]). `--hidden` is checked read-only before the
/// change ([`check_hidden`]), and `.gitignore` is only modified ([`prepare_hidden`]) after the
/// entry checks pass, right before the files of `rw.attach` are copied into the folder of the box
/// (an archived entry is refused above, so the entry is a live one); with no change no door function
/// runs and the entry file is not touched. The line names the committed files beside the entry, or
/// alone when the box is batched or nothing else changed.
pub(super) async fn rewrite(
    door: &dyn DocDoor,
    key: &str,
    rw: &Rewrite,
    json: bool,
    rec: &Recorder,
    notes: &mut dyn Write,
) -> Outcome {
    let root = door.root();
    let guard = BranchGuard::new(root);
    guard.before_write();
    let entry = rw.entry.as_str();
    let change = rw.change.as_ref();
    let (subject, located, plan, held, current_tags) = match load_collection_lenient(root, key) {
        Ok(loaded) if loaded.unread.is_empty() => {
            let all = rows(&loaded);
            let row = match resolve(&all, entry, key) {
                Ok(row) => row,
                Err(why) => return refused(json, &Refusal::new(why)),
            };
            if let Some(r) = lands_elsewhere(row) {
                return refused(json, &r);
            }
            // A batched box records the write, so the blob the file holds now is read before the
            // door changes it.
            let plan = loaded
                .tree
                .collections
                .iter()
                .find(|c| c.dir == loaded.dir)
                .map(|node| {
                    let pre = (node.schema.commit == CommitMode::Batched)
                        .then(|| batch::blob_of(root, &row.node.rel_path));
                    (loaded.dir.clone(), node.schema.clone(), pre)
                });
            // The box functions are given the key: it names this entry even when another entry
            // has its title.
            (
                row.node.key.to_string(),
                Some((row.node.key.to_string(), row.node.rel_path.clone())),
                plan,
                Some((
                    row.node.meta.entry_kind.clone(),
                    row.node.meta.status.clone(),
                )),
                row.node.meta.tags.clone(),
            )
        }
        _ => (entry.to_string(), None, None, None, Vec::new()),
    };
    // The file contract of the readme: a move into a status it binds is made only on an entry that
    // keeps it, the files of `--attach` counted. A write that keeps the status is `check`'s to judge.
    // Asked before `.gitignore` changes, so a refusal writes nothing.
    let planned = planned_files(&rw.attach, rw.hidden);
    let moved_to = match change {
        Some(Change::Set {
            status: Some(s), ..
        }) => Some(("edit", s.as_str())),
        Some(Change::Close { status, .. }) => Some(("close", status.as_str())),
        _ => None,
    };
    if let (Some((verb, status)), Some((dir, schema, _)), Some((entry_key, _)), Some((kind, was))) =
        (moved_to, &plan, &located, &held)
    {
        if status != was {
            let write = StatusWrite {
                box_key: key,
                verb,
                dir,
                entry: entry_key,
                entry_key: Some(entry_key),
                kind,
                status,
                attach_via: None,
            };
            if let Err(r) = gate(root, schema, &write, &planned) {
                return refused(json, &r);
            }
        }
    }
    // The hidden files of the contract of the entry's kind: the only ones whose hash a hidden attach
    // commits.
    let hashed: Vec<String> = match (&plan, &held) {
        (Some((_, schema, _)), Some((kind, _))) => hashed_names(schema, kind).to_vec(),
        _ => Vec::new(),
    };
    // A name that holds other bytes, or an ignored destination/hash file, depends on the folder and
    // the sources alone: checked read-only before the entry or `.gitignore` changes, so a refusal
    // writes nothing.
    if let (false, Some((dir, _, _)), Some((entry_key, _))) =
        (rw.attach.is_empty(), &plan, &located)
    {
        if let Err(r) = check_destinations(root, dir, entry_key, &rw.attach, rw.hidden, &hashed) {
            return refused(json, &r);
        }
    }
    // `--hidden` needs git to ignore the box's `.hidden/`: check read-only before the entry
    // changes, and only write `.gitignore` (`prepare_hidden`) after all entry checks pass.
    if let (true, Some((dir, _, _))) = (rw.hidden, &plan) {
        if let Err(r) = check_hidden(root, dir) {
            return refused(json, &r);
        }
    }
    // The size of the entry against the cap of its box, which `now` and `edit` name in their answer.
    let mut size = Value::Null;
    // `now` replaces the whole section: when that removed more than it wrote, the answer says so.
    let mut now_notes: Vec<String> = Vec::new();
    let (entry_key, rel) = match change {
        Some(change) => {
            let done = match change {
                Change::Now { text } => box_now(door, key, &subject, text).await,
                Change::Edit { edits } => {
                    box_edit_all_with_distinct(door, key, &subject, edits, &rw.distinct_from).await
                }
                Change::ReplaceBody { ref body } => {
                    let next = body.clone();
                    box_rewrite_with_distinct(
                        door,
                        key,
                        &subject,
                        &rw.distinct_from,
                        move |_| Ok(next),
                    )
                    .await
                }
                Change::Set {
                    title,
                    fields,
                    status,
                    tag_add,
                    tag_remove,
                    rel_add,
                    rel_remove,
                    distinct_from,
                    body,
                } => {
                    let mut prepared_rels = None;
                    // With a body change the box function asks these checks, of the body it makes.
                    if let (
                        None,
                        Some((_, schema, _)),
                        Some((entry_key, entry_rel)),
                        Some((kind, cur_status)),
                    ) = (body, &plan, &located, &held)
                    {
                        if !rel_add.is_empty()
                            || !rel_remove.is_empty()
                            || status.is_some()
                            || !fields.is_empty()
                            || !schema.relations.is_empty()
                        {
                            let box_addr = address_of(root, key)
                                .map(|a| a.to_string())
                                .unwrap_or_else(|_| key.to_owned());
                            let next_status = status.as_deref().unwrap_or(cur_status.as_str());
                            let overlay_ctx_opt = door.overlay_context();
                            match crate::librarian::kg::hydrate::validate_and_prepare_relations_on_edit(
                                root,
                                &box_addr,
                                schema,
                                entry_key,
                                entry_rel,
                                kind,
                                cur_status,
                                next_status,
                                Some(fields),
                                rel_add,
                                rel_remove,
                                overlay_ctx_opt.as_ref(),
                                None,
                            ) {
                                Ok(prep) => prepared_rels = Some(prep),
                                Err(witness) => {
                                    let (w_reason, w_hint) = witness.to_reason_and_hint();
                                    return refused(
                                        json,
                                        &Refusal {
                                            reason: w_reason,
                                            hint: Some(w_hint),
                                        },
                                    );
                                }
                            }
                        }
                    }
                    let tags = tags_after(&current_tags, tag_add, tag_remove);
                    box_set_with_tags_relations_distinct_and_force(
                        door,
                        key,
                        &subject,
                        title.as_deref(),
                        fields,
                        status.as_deref(),
                        tags.as_deref(),
                        prepared_rels.as_ref(),
                        distinct_from,
                        &planned,
                        rw.force,
                        body.as_ref(),
                    )
                    .await
                }
                Change::Close { status, reason } => {
                    box_close_with(
                        door,
                        key,
                        &subject,
                        status,
                        reason.as_deref(),
                        &planned,
                    )
                    .await
                }
            };
            let answer = match done {
                Ok(answer) => answer,
                Err(e) => return refused(json, &refusal_of(e)),
            };
            if matches!(
                change,
                Change::Now { .. }
                    | Change::Edit { .. }
                    | Change::ReplaceBody { .. }
                    | Change::Set { body: Some(_), .. }
            ) {
                size = size_fields(&answer);
            }
            if let (Change::Now { text }, Some(old)) = (&change, answer.get("replaced_now")) {
                let path = located.as_ref().map_or_else(
                    || located_by(root, &answer).1,
                    |(_, rel)| rel.clone(),
                );
                let counted = |n: usize, noun: &str| format!("{n} {noun}{}", if n == 1 { "" } else { "s" });
                let paragraphs = old["paragraphs"].as_u64().unwrap_or(0) as usize;
                let old_bytes = old["bytes"].as_u64().unwrap_or(0) as usize;
                now_notes.push(format!(
                    "replaced a Now section of {} ({}) with {}; `now` \
                     replaces the whole section, and `git diff -- {path}` shows what it removed",
                    counted(paragraphs, "paragraph"),
                    counted(old_bytes, "byte"),
                    counted(text.trim().len(), "byte")
                ));
            }
            // A set that moved the status says so after the key, as `provenance` does; a `ref`
            // value it read as a bare key is named on a line of its own.
            if let Change::Set { .. } = &change {
                let mut said = match size.take() {
                    Value::Object(sized) => sized,
                    _ => Map::new(),
                };
                if let Some(s) = answer["status"].as_str() {
                    said.insert("status".to_string(), json!(s));
                }
                if !answer["understood"].is_null() {
                    said.insert("understood".to_string(), answer["understood"].clone());
                }
                if !said.is_empty() {
                    size = Value::Object(said);
                }
            }
            if matches!(
                change,
                Change::Edit { .. } | Change::ReplaceBody { .. } | Change::Set { .. }
            ) {
                for key_name in ["possible_conflicts", "peer_activity", "candidate_links"] {
                    if !answer[key_name].is_null() {
                        match &mut size {
                            Value::Object(map) => {
                                map.insert(key_name.to_string(), answer[key_name].clone());
                            }
                            _ => {
                                size = json!({ key_name: answer[key_name].clone() });
                            }
                        }
                    }
                }
            }
            // The key and the path are the resolved entry's. The box functions refuse a box that
            // cannot be read whole, so an answer without a resolved entry is not expected; its path
            // is the fallback.
            located.unwrap_or_else(|| located_by(root, &answer))
        }
        // An attach alone calls no door function: the entry must be found here.
        None => match located {
            Some(found) => found,
            None => {
                return refused(
                    json,
                    &Refusal::new(format!(
                        "the box {key} cannot be read whole, so the entry {entry} is not found and no file is attached"
                    )),
                )
            }
        },
    };
    // All entry checks passed (and the entry change succeeded, if any): now settle `.hidden/` in
    // `.gitignore` before copying hidden attachments.
    let mut gitignore_added = false;
    let mut hidden_failed: Option<HiddenError> = None;
    if let (true, Some((dir, _, _))) = (rw.hidden, &plan) {
        let prepared = if change.is_some() {
            prepare_hidden_after_write(root, dir)
        } else {
            prepare_hidden(root, dir)
        };
        match prepared {
            Ok(added) => {
                gitignore_added = added;
                if gitignore_added {
                    rec.note_written(".gitignore");
                }
            }
            Err(err) => {
                if err.gitignore_changed {
                    rec.note_written(".gitignore");
                }
                if change.is_none() {
                    let refusal = with_gitignore_note(
                        err.refusal,
                        key,
                        err.gitignore_changed,
                        gitignore_dirty(root, err.gitignore_changed),
                        &guard,
                    );
                    return refused(json, &refusal);
                }
                hidden_failed = Some(err);
            }
        }
    }
    // The files of `--attach` go beside the entry. A batched box's flush records entries only, so
    // there (and when nothing else changed) the committed files get their own git line; elsewhere
    // they join the line of the change.
    let batched = plan
        .as_ref()
        .is_some_and(|(_, schema, _)| schema.commit == CommitMode::Batched);
    let attach = (!rw.attach.is_empty()).then(|| {
        if let Some(err) = hidden_failed {
            return AttachStep::failed_hidden(root, err);
        }
        let dir = plan.as_ref().map_or_else(
            || rel.rsplit_once('/').map_or("", |(d, _)| d).to_string(),
            |(dir, _, _)| dir.clone(),
        );
        attach_step(
            root,
            &dir,
            &entry_key,
            &rw.attach,
            rw.hidden,
            &hashed,
            gitignore_added,
        )
    });
    if let Some(step) = &attach {
        step.tell(&guard);
    }
    let Some(change) = change else {
        if let Some(step) = &attach {
            for p in step.committed() {
                rec.note_written(&p);
            }
        }
        if attach
            .as_ref()
            .is_some_and(|step| step.wrote || !step.committed().is_empty())
        {
            guard.say(notes);
        }
        let out = unchanged_answer(json, key, &entry_key, &rel);
        return match &attach {
            Some(step) => with_files(out, json, step, key, &entry_key, &rel, false, true, &guard),
            None => out,
        };
    };
    rec.note_written(&rel);
    if let Some(step) = &attach {
        for p in step.committed() {
            rec.note_written(&p);
        }
    }
    let verb = change.verb().name();
    guard.again(&rel, rec.redo(key, verb, entry, &entry_key));
    let step = match plan {
        Some((dir, schema, pre)) => {
            let landing = Landing {
                root,
                dir: &dir,
                schema: &schema,
                key,
                verb,
                rec,
                lock: Lock::Held,
                guard: &guard,
            };
            match pre {
                None => record_or_commit(&landing, Writes::Changed(&[])),
                Some(Ok(pre)) => {
                    let files = changed_files(&rel, pre);
                    record_or_commit(&landing, Writes::Changed(&files))
                }
                Some(Err(e)) => Step::NotRecorded(format!("{e:#}")),
            }
        }
        None => Step::Line,
    };
    let committed = match (&attach, batched) {
        (Some(step), false) => step.committed(),
        _ => Vec::new(),
    };
    let mut rels = vec![rel.as_str()];
    rels.extend(committed.iter().map(String::as_str));
    let out = match step {
        Step::Pending => pending_answer_with(json, key, &entry_key, &rel, &size),
        Step::NotRecorded(why) => {
            // The answer names the files, with the line or the refusal.
            let by_hand = match guard.refuses() {
                true => &[][..],
                false => std::slice::from_ref(&rel),
            };
            say_not_recorded(notes, &guard, key, verb, &why, by_hand);
            changed(json, key, verb, &entry_key, &rels, size, &guard)
        }
        // `Commit` is for new files: a changed entry is never committed here.
        Step::Line | Step::Commit(_) => changed(json, key, verb, &entry_key, &rels, size, &guard),
    };
    guard.say(notes);
    let out = match &attach {
        Some(step) => with_files(
            out, json, step, key, &entry_key, &rel, true, batched, &guard,
        ),
        None => out,
    };
    super::super::read::with_notes(out, &now_notes, json)
}

/// The answer of an `edit` that changed no entry file: the key of the entry, as [`changed`] puts it
/// first. The files of the call follow ([`with_files`]).
fn unchanged_answer(json: bool, key: &str, entry_key: &str, rel: &str) -> Outcome {
    let stdout = if json {
        format!(
            "{}\n",
            json!({"schema_version": super::super::READ_SCHEMA_VERSION, "done": true, "box": key, "key": entry_key, "path": rel})
        )
    } else {
        format!("{entry_key}\n")
    };
    Outcome { code: 0, stdout }
}

/// `out`, the answer about the entry, with the answer about the files of `step` ([`AttachStep::answer`]):
/// under `--json` its keys join the object, in text its lines follow the key of the entry and its
/// size line. A copy that was refused leaves the answer a refusal: exit 2 when nothing else was
/// done, exit 1 when something was written (the entry is `changed`, at `rel`, and the answer names
/// it; or files were
/// copied before the failed one). `line_for_files` is for a git line of the files alone.
#[allow(clippy::too_many_arguments)]
fn with_files(
    out: Outcome,
    json: bool,
    step: &AttachStep,
    key: &str,
    entry_key: &str,
    rel: &str,
    entry_changed: bool,
    line_for_files: bool,
    guard: &BranchGuard<'_>,
) -> Outcome {
    let failed = step.failed.as_ref();
    if let (Some(r), false) = (failed, entry_changed || step.wrote) {
        return refused(
            json,
            &with_gitignore_note(r.clone(), key, step.gitignore, step.gitignore_dirty, guard),
        );
    }
    let failed = failed.map(|r| match entry_changed {
        true => Refusal {
            reason: format!(
                "the entry {entry_key} is changed ({rel}) without its files: {}",
                r.reason
            ),
            hint: r.hint.clone(),
        },
        false => r.clone(),
    });
    let (lines, fields) = step.answer(key, entry_key, line_for_files, guard);
    let mut code = out.code;
    let stdout = if json {
        let mut done: Value = serde_json::from_str(out.stdout.trim_end()).unwrap_or(Value::Null);
        if let Value::Object(map) = &mut done {
            map.extend(fields);
            if let Some(r) = &failed {
                map.insert("done".into(), json!(false));
                map.insert("not_done".into(), json!(r.reason));
                if let Some(hint) = &r.hint {
                    map.insert("hint".into(), json!(hint));
                }
            }
        }
        format!("{done}\n")
    } else {
        let mut text = failed
            .as_ref()
            .map(|r| refused(false, r).stdout)
            .unwrap_or_default();
        let (first, rest) = out.stdout.split_once('\n').unwrap_or((&out.stdout, ""));
        text.push_str(first);
        text.push('\n');
        // The size line of the entry follows its key, before the lines of the files, as in `add`.
        let (size, rest) = match rest.split_once('\n') {
            Some((line, tail)) if line.starts_with("bytes: ") => (Some(line), tail),
            _ => (None, rest),
        };
        if let Some(size) = size {
            text.push_str(size);
            text.push('\n');
        }
        for line in &lines {
            text.push_str(line);
            text.push('\n');
        }
        text.push_str(rest);
        text
    };
    if failed.is_some() {
        code = 1;
    }
    Outcome { code, stdout }
}

/// The key and the repo-relative path of the entry that a box function's `answer` names.
fn located_by(root: &Path, answer: &Value) -> (String, String) {
    let abs = answer["entry"]["path"].as_str().unwrap_or_default();
    let rel = Path::new(abs)
        .strip_prefix(root)
        .map(crate::util::fs::to_forward_slash)
        .unwrap_or_else(|_| abs.to_string());
    let name = rel.rsplit('/').next().unwrap_or(&rel);
    let key = name.strip_suffix(".md").unwrap_or(name).to_string();
    (key, rel)
}

/// `close` through `door` with `args` (the arguments after the verb) and `stdin`, as [`close`] runs it
/// after the context is open, for a session with no id: the box tests of `promote` run the command
/// line that a refusal prints through it.
#[cfg(test)]
pub(in super::super) async fn close_through(
    door: &dyn DocDoor,
    key: &str,
    args: &[String],
    stdin: &str,
    json: bool,
) -> Outcome {
    let mut notes = Vec::new();
    let mut parse_notes = Vec::new();
    match rewrite_args(
        door.root(),
        key,
        RewriteVerb::Close,
        args,
        &mut stdin.as_bytes(),
        &mut parse_notes,
    ) {
        Ok(rw) => {
            let out = rewrite(door, key, &rw, json, &Recorder::none(), &mut notes).await;
            super::super::read::with_notes(out, &parse_notes, json)
        }
        Err(r) => refused(json, &r),
    }
}

/// `codescout box <key> <verb> <args>` for `now`, `edit` and `close` in the checkout `root`:
/// read the input, open the context, take the project write lock once for every door call and
/// change the entry ([`rewrite`]).
pub(super) async fn rewrite_run(
    root: &Path,
    key: &str,
    verb: RewriteVerb,
    args: &[String],
    json: bool,
    stdin: &mut dyn Read,
    rec: &Recorder,
) -> Result<Outcome> {
    let name = verb.name();
    if let Some(r) = unknown_box(root, key) {
        return Ok(refused(json, &r));
    }
    let mut parse_notes = Vec::new();
    let rw = match rewrite_args(root, key, verb, args, stdin, &mut parse_notes) {
        Ok(parsed) => parsed,
        Err(r) => return Ok(refused(json, &r)),
    };
    let ctx = context_of(root).await?;
    let _lock = crate::cli::write_lock::take(&ctx, &format!("box {key} {name}")).await?;
    let door = LibrarianDoor::new(&ctx)?.with_recorder(rec);
    let out = rewrite(&door, key, &rw, json, rec, &mut std::io::stderr()).await;
    Ok(super::super::read::with_notes(out, &parse_notes, json))
}

/// `codescout box <key> now <entry> …`: replace the `## Now` section of the entry, or add it. The
/// last parameter is the one of [`add`](super::add), which a failed commit step fills; `now` commits nothing.
pub async fn now(
    root: &Path,
    key: &str,
    args: &[String],
    json: bool,
    stdin: &mut dyn Read,
    _reason: &mut String,
    rec: &Recorder,
) -> Result<Outcome> {
    rewrite_run(root, key, RewriteVerb::Now, args, json, stdin, rec).await
}

/// `codescout box <key> edit <entry> …`: replace the one occurrence of `old` in the entry, or set its
/// title and its declared fields ([`box_set`]).
pub async fn edit(
    root: &Path,
    key: &str,
    args: &[String],
    json: bool,
    stdin: &mut dyn Read,
    _reason: &mut String,
    rec: &Recorder,
) -> Result<Outcome> {
    rewrite_run(root, key, RewriteVerb::Edit, args, json, stdin, rec).await
}

/// `codescout box <key> close <entry> <status> [--text reason SRC]`: move the entry to a terminal
/// status of the box and write the reason as its `## Closed` section, when one is given. An entry
/// that is closed already, and a status the readme does not declare terminal, are refused.
pub async fn close(
    root: &Path,
    key: &str,
    args: &[String],
    json: bool,
    stdin: &mut dyn Read,
    _reason: &mut String,
    rec: &Recorder,
) -> Result<Outcome> {
    rewrite_run(root, key, RewriteVerb::Close, args, json, stdin, rec).await
}

#[cfg(test)]
mod tests {
    use super::super::super::record::PENDING;
    use super::super::super::tests::Repo;
    use super::super::tests::{
        batched_box_with_cache, blob, box_k, capped_box_k, committed, contract_box_k, entry_with,
        file_text, files_of_box_k, git, head_blob_of, k_file, no_global_excludes, outside_file,
        rec, records, rewrite_as, rewrite_through, scan_contract, strings, FakeDoor,
        BATCHED_README, CACHE, GOAL_AND_NOW,
    };
    use super::*;
    use crate::cli::boxes::guard::tests::no_guard;
    use crate::librarian::lifecycle::file_contract::PlannedFile;
    use crate::memory::intent::boxes::{box_close, box_set};
    use serde_json::json;

    // mutation: `now` or `close` of a batched box prints the commit line or records no pre-image.
    #[tokio::test]
    async fn now_and_close_of_a_batched_entry_record_pre_and_post() {
        let r = batched_box_with_cache(GOAL_AND_NOW);
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let before = head_blob_of(&r, CACHE);
        let door = FakeDoor::new(&r);
        let (out, notes) = rewrite_as(
            &door,
            &rec("s1"),
            "now",
            &["cache", "--text", "body", "-"],
            "fresh state\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        assert_eq!(
            out.stdout,
            format!("2026-11-05-cache-policy\n{PENDING}\n"),
            "the pending line replaces the commit line"
        );
        let after_now = blob(&r, CACHE);
        let (out, notes) = rewrite_as(
            &door,
            &rec("s1"),
            "close",
            &["cache", "done", "--text", "reason", "-"],
            "shipped\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        assert_eq!(out.stdout, format!("2026-11-05-cache-policy\n{PENDING}\n"));
        let recs = records(&door);
        assert_eq!(recs.len(), 2, "{recs:?}");
        assert_eq!(
            (recs[0].verb.as_str(), recs[0].path.as_str()),
            ("now", CACHE)
        );
        assert_eq!(recs[0].pre, before);
        assert_eq!(recs[0].post, after_now);
        assert_ne!(recs[0].pre, recs[0].post);
        assert_eq!(recs[1].verb, "close");
        assert_eq!(recs[1].pre, recs[0].post, "the chain links");
        assert_eq!(recs[1].post, blob(&r, CACHE));
        assert_eq!(git(r.path(), &["rev-parse", "HEAD"]), head, "no commit");
        assert_eq!(git(r.path(), &["diff", "--cached", "--name-only"]), "");
        // `--json`: `"commit": null` and `"pending": true`.
        let (out, _) = rewrite_as(
            &door,
            &rec("s1"),
            "edit",
            &["cache", "--old", "shipped", "--new", "shipped in 1.2"],
            "",
            true,
        )
        .await;
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(
            v,
            json!({
                "schema_version": 2, "done": true, "box": "k", "key": "2026-11-05-cache-policy", "path": CACHE,
                "commit": null, "pending": true,
            })
        );
        assert_eq!(records(&door).len(), 3);
    }

    // mutation: in a batched box, record the attached file in the chain, or print no line for it.
    #[tokio::test]
    async fn edit_with_a_change_and_attach_in_a_batched_box_prints_the_git_line_for_the_file() {
        let r = batched_box_with_cache(GOAL_AND_NOW);
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let (_d, src) = outside_file("a.pdf", "A");
        let door = FakeDoor::new(&r);
        let (out, notes) = rewrite_as(
            &door,
            &rec("s1"),
            "edit",
            &[
                "cache", "--old", "keep me", "--new", "kept", "--attach", &src,
            ],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        let file = k_file("files", CACHE_KEY, "a.pdf");
        assert_eq!(file_text(&r, &file), "A");
        let recs = records(&door);
        assert_eq!(
            recs.iter().map(|r| r.path.as_str()).collect::<Vec<_>>(),
            [CACHE],
            "the record names the entry alone"
        );
        assert_eq!(
            out.stdout,
            format!(
                "{CACHE_KEY}\nattached: {file} (committed)\n\
             git add -- {file} && git commit -m 'docs(trackers): k: attach {CACHE_KEY}' -- {file}\n\
             {PENDING}\n"
            )
        );
        assert_eq!(git(r.path(), &["rev-parse", "HEAD"]), head, "no commit");
    }

    /// The box `k` with the live entry `2026-11-05-cache-policy` (`body`), all of it committed.
    fn box_with_cache(body: &str) -> Repo {
        let r = box_k(&["finding"], false);
        entry_with(
            &r,
            "2026-11-05-cache-policy",
            "Cache policy",
            "open",
            false,
            body,
        );
        committed(&r);
        r
    }

    /// The body of the entry file `rel` of `r`, as the cap measures it: what follows the frontmatter.
    fn body_len_of(r: &Repo, rel: &str) -> usize {
        let text = file_text(r, rel);
        FakeDoor::split(&text).1.trim().len()
    }

    /// The cap counts the text of the body, the number `add` checks and prints, not the line break
    /// the stored body ends with: an entry of cap minus one bytes grows by one byte to the cap.
    #[tokio::test]
    async fn an_entry_one_byte_under_the_cap_grows_by_one_byte_to_the_cap() {
        let r = capped_box_k(200);
        let body = format!("Q{}", "x".repeat(198));
        assert_eq!(body.len(), 199);
        entry_with(
            &r,
            "2026-11-05-cache-policy",
            "Cache policy",
            "open",
            false,
            &body,
        );
        committed(&r);
        let door = FakeDoor::new(&r);
        let out = rewrite_through(
            &door,
            "edit",
            &["cache", "--old", "Q", "--new", "RR"],
            "",
            true,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(v["bytes"], json!(200), "{v}");
        let out = rewrite_through(
            &door,
            "edit",
            &["cache", "--old", "RR", "--new", "SSS"],
            "",
            true,
        )
        .await;
        assert_ne!(out.code, 0, "the cap is 200: {out:?}");
    }

    /// `now` and `edit` in a box with a cap name the size the entry has after the write, on the line
    /// after the key and before the commit line; `--json` carries `bytes` and `entry_cap`.
    // mutation: `rewrite` drops `bytes` and `entry_cap` from the answer of `now` or `edit`.
    #[tokio::test]
    async fn now_and_edit_in_a_box_with_a_cap_name_the_size_after_the_write() {
        let r = capped_box_k(200);
        entry_with(
            &r,
            "2026-11-05-cache-policy",
            "Cache policy",
            "open",
            false,
            GOAL_AND_NOW,
        );
        committed(&r);
        let door = FakeDoor::new(&r);
        let out = rewrite_through(
            &door,
            "now",
            &["cache", "--text", "body", "-"],
            "fresh state\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        let used = body_len_of(&r, CACHE);
        assert_eq!(
            out.stdout,
            format!(
                "2026-11-05-cache-policy\nbytes: {used} of 200\ngit add -- {CACHE} && git commit -m 'docs(trackers): k: now 2026-11-05-cache-policy' -- {CACHE}\n"
            )
        );

        let out = rewrite_through(
            &door,
            "edit",
            &["cache", "--old", "keep me", "--new", "kept"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        let used = body_len_of(&r, CACHE);
        assert_eq!(
            out.stdout,
            format!(
                "2026-11-05-cache-policy\nbytes: {used} of 200\ngit add -- {CACHE} && git commit -m 'docs(trackers): k: edit 2026-11-05-cache-policy' -- {CACHE}\n"
            )
        );

        let out = rewrite_through(
            &door,
            "edit",
            &["cache", "--old", "kept", "--new", "kept again"],
            "",
            true,
        )
        .await;
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(v["bytes"], json!(body_len_of(&r, CACHE)), "{v}");
        assert_eq!(v["entry_cap"], json!(200), "{v}");
    }

    /// With `--attach` too, the size line still follows the key, before the `attached:` lines, as it
    /// does in `add`.
    // mutation: `with_files` puts the files before the size line of the entry.
    #[tokio::test]
    async fn edit_with_a_change_and_attach_in_a_capped_box_names_the_size_before_the_files() {
        let r = capped_box_k(200);
        entry_with(
            &r,
            "2026-11-05-cache-policy",
            "Cache policy",
            "open",
            false,
            GOAL_AND_NOW,
        );
        committed(&r);
        let (_d, src) = outside_file("a.pdf", "A");
        let door = FakeDoor::new(&r);
        let out = rewrite_through(
            &door,
            "edit",
            &[
                "cache", "--old", "keep me", "--new", "kept", "--attach", &src,
            ],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        let used = body_len_of(&r, CACHE);
        let lines: Vec<&str> = out.stdout.lines().collect();
        assert_eq!(lines[0], "2026-11-05-cache-policy", "{out:?}");
        assert_eq!(lines[1], format!("bytes: {used} of 200"), "{out:?}");
        assert!(lines[2].starts_with("attached: "), "{out:?}");
    }

    /// In a box without a cap `now` and `edit` print no size: the text is the key and the commit line,
    /// and `--json` has neither field.
    // mutation: `rewrite` copies `bytes` into the answer of a box that has no cap.
    #[tokio::test]
    async fn now_and_edit_in_a_box_without_a_cap_name_no_size() {
        let r = box_with_cache(GOAL_AND_NOW);
        let door = FakeDoor::new(&r);
        let out = rewrite_through(&door, "now", &["cache", "{\"text\": \"x\"}"], "", true).await;
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert!(
            v.get("bytes").is_none() && v.get("entry_cap").is_none(),
            "{v}"
        );
        let out = rewrite_through(
            &door,
            "edit",
            &["cache", "--old", "keep me", "--new", "kept"],
            "",
            false,
        )
        .await;
        assert!(!out.stdout.contains("bytes"), "{out:?}");
    }

    /// A batched box with a cap: the size line comes after the key and before the pending line.
    // mutation: the size is left out of the answer that replaces the commit line with the pending line.
    #[tokio::test]
    async fn now_in_a_batched_box_with_a_cap_names_the_size_before_the_pending_line() {
        let r = box_k(&["finding"], false);
        r.write(
            "docs/boxes/k/k/readme.md",
            &BATCHED_README.replace("commit: batched\n", "commit: batched\nentry_cap: 200\n"),
        );
        entry_with(
            &r,
            "2026-11-05-cache-policy",
            "Cache policy",
            "open",
            false,
            GOAL_AND_NOW,
        );
        committed(&r);
        let door = FakeDoor::new(&r);
        let (out, notes) = rewrite_as(
            &door,
            &rec("s1"),
            "now",
            &["cache", "--text", "body", "-"],
            "fresh state\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        let used = body_len_of(&r, CACHE);
        assert_eq!(
            out.stdout,
            format!("2026-11-05-cache-policy\nbytes: {used} of 200\n{PENDING}\n")
        );
        let (out, _) = rewrite_as(
            &door,
            &rec("s1"),
            "now",
            &["cache", "--text", "body", "-"],
            "newer state\n",
            true,
        )
        .await;
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(v["entry_cap"], json!(200), "{v}");
        assert_eq!(v["bytes"], json!(body_len_of(&r, CACHE)), "{v}");
    }

    /// A batched box with a cap whose record fails: the write stands, the size line follows the key and
    /// the commit line follows the size, and stderr says the write is not recorded.
    // mutation: the arm of `Step::NotRecorded` in `rewrite` drops the size of the entry.
    #[tokio::test]
    async fn a_capped_now_whose_record_fails_names_the_size_before_the_commit_line() {
        let r = box_k(&["finding"], false);
        r.write(
            "docs/boxes/k/k/readme.md",
            &BATCHED_README.replace("commit: batched\n", "commit: batched\nentry_cap: 200\n"),
        );
        entry_with(
            &r,
            "2026-11-05-cache-policy",
            "Cache policy",
            "open",
            false,
            GOAL_AND_NOW,
        );
        committed(&r);
        // A file where the record folder's parent should be: the record cannot be written.
        r.write(".codescout/box/state", "not a folder\n");
        let door = FakeDoor::new(&r);
        let (out, notes) = rewrite_as(
            &door,
            &rec("s1"),
            "now",
            &["cache", "--text", "body", "-"],
            "fresh state\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        let used = body_len_of(&r, CACHE);
        assert_eq!(
            out.stdout,
            format!(
                "2026-11-05-cache-policy\nbytes: {used} of 200\ngit add -- {CACHE} && git commit -m 'docs(trackers): k: now 2026-11-05-cache-policy' -- {CACHE}\n"
            )
        );
        assert!(notes.starts_with("not recorded: "), "{notes}");
    }

    #[tokio::test]
    async fn now_replaces_the_now_section_and_prints_the_commit_line() {
        let r = box_with_cache(GOAL_AND_NOW);
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let door = FakeDoor::new(&r);
        // The entry is named by a fragment of its key; the text comes raw from stdin.
        let out = rewrite_through(
            &door,
            "now",
            &["cache", "--text", "body", "-"],
            "fresh state\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout,
            format!(
                "2026-11-05-cache-policy\ngit add -- {CACHE} && git commit -m 'docs(trackers): k: now 2026-11-05-cache-policy' -- {CACHE}\n"
            )
        );
        let text = file_text(&r, CACHE);
        assert!(text.contains("## Now\n\nfresh state"), "{text}");
        assert!(!text.contains("old state"), "{text}");
        assert!(text.contains("## Goal\n\nkeep me\n"), "{text}");
        // It does not commit and stages nothing: HEAD stays, the index is clean, the file is modified.
        assert_eq!(git(r.path(), &["rev-parse", "HEAD"]), head);
        assert_eq!(git(r.path(), &["diff", "--cached", "--name-only"]), "");
        assert_eq!(
            git(r.path(), &["status", "--porcelain"]),
            format!("M {CACHE}")
        );
        // `--json` carries the same line.
        let out = rewrite_through(
            &door,
            "now",
            &["cache", "{\"text\": \"again, longer\"}"],
            "",
            true,
        )
        .await;
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(
            v,
            json!({
                "schema_version": 2, "done": true, "box": "k", "key": "2026-11-05-cache-policy", "path": CACHE,
                "commit": format!("git add -- {CACHE} && git commit -m 'docs(trackers): k: now 2026-11-05-cache-policy' -- {CACHE}"),
            })
        );
    }

    #[tokio::test]
    async fn now_adds_the_section_to_an_entry_that_has_none() {
        let r = box_with_cache("## Goal\n\nkeep me\n");
        let door = FakeDoor::new(&r);
        let out = rewrite_through(
            &door,
            "now",
            &["cache", "{\"text\": \"fresh state\"}"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        let text = file_text(&r, CACHE);
        assert!(
            text.contains("## Goal\n\nkeep me\n"),
            "the other section stays: {text}"
        );
        assert!(text.contains("## Now\n\nfresh state"), "{text}");
        assert_eq!(text.matches("## Now").count(), 1, "{text}");
    }

    #[tokio::test]
    async fn edit_replaces_one_occurrence() {
        let r = box_with_cache(GOAL_AND_NOW);
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let door = FakeDoor::new(&r);
        let out = rewrite_through(
            &door,
            "edit",
            &["Cache policy", "--old", "keep me", "--new", "kept"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout,
            format!(
                "2026-11-05-cache-policy\ngit add -- {CACHE} && git commit -m 'docs(trackers): k: edit 2026-11-05-cache-policy' -- {CACHE}\n"
            )
        );
        assert_eq!(
            file_text(&r, CACHE),
            GOAL_AND_NOW_FILE.replace("keep me", "kept")
        );
        assert_eq!(git(r.path(), &["rev-parse", "HEAD"]), head, "no commit");
        assert_eq!(git(r.path(), &["diff", "--cached", "--name-only"]), "");
        // The JSON form and the raw `--text` form give the same fields; an empty `new` deletes.
        let out = rewrite_through(
            &door,
            "edit",
            &["cache", "{\"old\": \"old state\", \"new\": \"\"}"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(!file_text(&r, CACHE).contains("old state"));
        let out = rewrite_through(
            &door,
            "edit",
            &["cache", "--text", "old", "-", "--new", "x"],
            "kept",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(file_text(&r, CACHE).contains("## Goal\n\nx\n"));
    }

    /// The whole file of [`box_with_cache`] when its body is [`GOAL_AND_NOW`].
    const GOAL_AND_NOW_FILE: &str = "---\nentry_kind: finding\ntitle: \"Cache policy\"\nstatus: open\nstatus_since: 2026-11-01\ncreated: 2026-11-01\n---\n## Goal\n\nkeep me\n\n## Now\n\nold state\n";

    #[tokio::test]
    async fn edit_with_old_found_zero_times_refuses_and_says_so() {
        let r = box_with_cache(GOAL_AND_NOW);
        let door = FakeDoor::new(&r);
        let out = rewrite_through(
            &door,
            "edit",
            &["cache", "--old", "absent text", "--new", "x"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
        assert!(out.stdout.contains("was not found in the entry"), "{out:?}");
        assert_eq!(
            file_text(&r, CACHE),
            GOAL_AND_NOW_FILE,
            "nothing was written"
        );
    }

    #[tokio::test]
    async fn edit_with_old_found_twice_refuses_and_says_how_many() {
        let r = box_with_cache("## Goal\n\nsame\n\n## Now\n\nsame\n");
        let before = file_text(&r, CACHE);
        let door = FakeDoor::new(&r);
        let out = rewrite_through(
            &door,
            "edit",
            &["cache", "--old", "same", "--new", "x"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
        assert!(out.stdout.contains("was found 2 times"), "{out:?}");
        assert_eq!(file_text(&r, CACHE), before, "nothing was written");
    }

    #[tokio::test]
    async fn now_and_edit_name_the_candidates_when_the_entry_fits_two_live_entries() {
        let r = box_k(&["finding"], false);
        entry_with(
            &r,
            "2026-11-05-cache-a",
            "Cache a",
            "open",
            false,
            GOAL_AND_NOW,
        );
        entry_with(
            &r,
            "2026-11-04-cache-b",
            "Cache b",
            "open",
            false,
            GOAL_AND_NOW,
        );
        let door = FakeDoor::new(&r);
        let files = |r: &Repo| {
            (
                file_text(r, "docs/boxes/k/k/2026-11-05-cache-a.md"),
                file_text(r, "docs/boxes/k/k/2026-11-04-cache-b.md"),
            )
        };
        let before = files(&r);
        for (verb, args) in [
            ("now", vec!["cache", "{\"text\": \"x\"}"]),
            ("edit", vec!["cache", "--old", "keep me", "--new", "x"]),
        ] {
            let out = rewrite_through(&door, verb, &args, "", false).await;
            assert_eq!(out.code, 2, "{verb}: {out:?}");
            assert!(out.stdout.starts_with("NOT DONE — "), "{verb}: {out:?}");
            assert!(
                out.stdout.contains("fits 2 entries equally well"),
                "{out:?}"
            );
            assert!(
                out.stdout.contains("2026-11-05-cache-a  Cache a"),
                "{out:?}"
            );
            assert!(
                out.stdout.contains("2026-11-04-cache-b  Cache b"),
                "{out:?}"
            );
            assert_eq!(files(&r), before, "{verb}: nothing was written");
        }
        assert_eq!(door.calls(), Vec::<Value>::new(), "the door was not asked");
    }

    #[tokio::test]
    async fn a_write_to_an_archived_entry_is_refused_and_a_closed_entry_is_written() {
        // The box functions are given the key; an archived entry is not theirs to find.
        let r = box_k(&["finding"], false);
        entry_with(&r, "2026-09-01-gone", "Gone", "open", true, GOAL_AND_NOW);
        let door = FakeDoor::new(&r);
        let out = rewrite_through(
            &door,
            "now",
            &["2026-09-01-gone", "{\"text\": \"x\"}"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
        assert!(out.stdout.contains("is archived"), "{out:?}");
        assert_eq!(door.calls(), Vec::<Value>::new(), "nothing was written");
        entry_with(
            &r,
            "2026-10-02-closed",
            "Closed one",
            "done",
            false,
            GOAL_AND_NOW,
        );
        let out = rewrite_through(
            &door,
            "now",
            &["2026-10-02-closed", "{\"text\": \"x\"}"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
    }

    #[tokio::test]
    async fn edit_takes_its_json_from_a_file_named_with_an_at_sign() {
        let r = box_with_cache(GOAL_AND_NOW);
        let door = FakeDoor::new(&r);
        let dir = tempfile::TempDir::new().unwrap();
        let file = dir.path().join("change.json");
        std::fs::write(
            &file,
            r#"{"title": "Cache policy v2", "fields": {"revisit_by": "2026-12-14"}}"#,
        )
        .unwrap();
        let arg = format!("@{}", file.display());

        let (out, notes) = rewrite_as(
            &door,
            &rec("s1"),
            "edit",
            &["cache", arg.as_str()],
            "",
            false,
        )
        .await;

        assert_eq!(out.code, 0, "{out:?} {notes}");
        let updates: Vec<Value> = door
            .calls()
            .into_iter()
            .filter(|c| c["action"] == "update")
            .collect();
        assert_eq!(updates.len(), 1, "one write: {updates:?}");
        assert_eq!(
            updates[0]["patch"],
            json!({"title": "Cache policy v2", "extra": {"revisit_by": "2026-12-14"}}),
            "the file gave the same change as the text would"
        );
    }

    // mutation: a successful `edit --status S` prints only the key, as an edit without a status does.
    #[tokio::test]
    async fn edit_with_a_status_prints_the_key_and_the_status_it_moved_to() {
        let r = box_with_cache(GOAL_AND_NOW);
        let door = FakeDoor::new(&r);
        let out =
            rewrite_through(&door, "edit", &["cache", "--status", "blocked"], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        let first = out.stdout.lines().next().unwrap();
        assert_eq!(
            first,
            format!("{CACHE_KEY}; status blocked"),
            "{}",
            out.stdout
        );
        let out = rewrite_through(&door, "edit", &["cache", "--status", "blocked"], "", true).await;
        assert_eq!(out.code, 0, "{out:?}");
        let v: Value = serde_json::from_str(out.stdout.lines().next().unwrap()).unwrap();
        assert_eq!(v["key"], CACHE_KEY, "{v}");
        assert_eq!(v["status"], "blocked", "{v}");
        // An edit without a status keeps its first line: the key alone.
        let out = rewrite_through(
            &door,
            "edit",
            &["cache", "{\"title\": \"Cache policy v2\"}"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout.lines().next().unwrap(),
            CACHE_KEY,
            "{}",
            out.stdout
        );
    }

    // mutation: `edit` with `title` or `fields` writes the body, or sends the fields outside `extra`.
    #[tokio::test]
    async fn edit_sets_the_title_and_the_fields_in_one_update_and_keeps_the_body() {
        let r = box_with_cache(GOAL_AND_NOW);
        let before = std::fs::read_to_string(r.path().join(CACHE)).unwrap();
        let door = FakeDoor::new(&r);

        let (out, notes) = rewrite_as(
            &door,
            &rec("s1"),
            "edit",
            &[
                "cache",
                "{\"title\": \"Cache policy v2\", \"fields\": {\"revisit_by\": \"2026-12-14\", \"confidence\": null}}",
            ],
            "",
            false,
        )
        .await;

        assert_eq!(out.code, 0, "{out:?} {notes}");
        let updates: Vec<Value> = door
            .calls()
            .into_iter()
            .filter(|c| c["action"] == "update")
            .collect();
        assert_eq!(updates.len(), 1, "one write: {updates:?}");
        assert_eq!(
            updates[0]["patch"],
            json!({
                "title": "Cache policy v2",
                "extra": {"revisit_by": "2026-12-14", "confidence": null},
            }),
            "the title and the fields, and no body"
        );
        // The fake door does not apply a title or `extra`, so this only shows that the call did not
        // rewrite the body; the real door's write is tested in `box_set_*` of `boxes.rs`.
        assert_eq!(
            std::fs::read_to_string(r.path().join(CACHE)).unwrap(),
            before,
            "the call sent no body"
        );
    }

    #[tokio::test]
    async fn edit_takes_body_with_frontmatter_and_refuses_a_bad_fields_title_or_status_value() {
        let r = box_with_cache(GOAL_AND_NOW);
        let door = FakeDoor::new(&r);
        let cases: &[(&[&str], &str)] = &[
            (
                &["cache", "{\"fields\": [1]}"],
                "`fields` must be a JSON object",
            ),
            (&["cache", "{\"fields\": {}}"], "nothing to change"),
            (&["cache", "{\"title\": null}"], "nothing to change"),
            (
                &["cache", "{}"],
                "no change was given: give `old` and `new`",
            ),
            (&["cache", "{\"title\": \"  \"}"], "`title` is empty"),
            (&["cache", "{\"status\": \"  \"}"], "`status` is empty"),
            (&["cache", "{\"status\": 3}"], "`status` must be a string"),
        ];
        for (args, words) in cases {
            let (out, _) = rewrite_as(&door, &rec("s1"), "edit", args, "", false).await;
            assert_eq!(out.code, 2, "{args:?}: {out:?}");
            assert!(
                out.stdout.starts_with("NOT DONE — ") && out.stdout.contains(words),
                "{words}: {out:?}"
            );
        }
        assert!(
            door.calls().iter().all(|c| c["action"] != "update"),
            "a refusal of the grammar writes nothing: {:?}",
            door.calls()
        );
        for args in [
            &[
                "cache",
                "{\"old\": \"keep me\", \"new\": \"kept\", \"fields\": {\"x\": 1}}",
            ][..],
            &[
                "cache",
                "{\"title\": \"t\", \"old\": \"keep me\", \"new\": \"kept\"}",
            ][..],
            &[
                "cache",
                "{\"status\": \"blocked\", \"old\": \"keep me\", \"new\": \"kept\"}",
            ][..],
            &[
                "cache", "--status", "blocked", "--old", "keep me", "--new", "kept",
            ][..],
        ] {
            let r = box_with_cache(GOAL_AND_NOW);
            let door = FakeDoor::new(&r);
            let (out, _) = rewrite_as(&door, &rec("s1"), "edit", args, "", false).await;
            assert_eq!(out.code, 0, "{args:?}: {out:?}");
        }
    }

    // `distinct_from` next to a body stays a body change. mutation: it makes a set of it, and the call
    // leaves the body-only path.
    #[test]
    fn edit_of_a_body_with_distinct_from_alone_stays_a_body_change() {
        let r = box_with_cache(GOAL_AND_NOW);
        let parse = |json: &str| {
            let args = vec!["cache".to_string(), json.to_string()];
            rewrite_args(
                r.path(),
                "k",
                RewriteVerb::Edit,
                &args,
                &mut "".as_bytes(),
                &mut Vec::new(),
            )
            .unwrap_or_else(|e| panic!("{e:?}"))
            .change
        };
        assert!(matches!(
            parse(r#"{"old": "a", "new": "b", "distinct_from": ["x"]}"#),
            Some(Change::Edit { .. })
        ));
        assert!(matches!(
            parse(r#"{"body": "a", "distinct_from": ["x"]}"#),
            Some(Change::ReplaceBody { .. })
        ));
    }

    // mutation: `status` is read as a key of the old/new grammar, or dropped from the set.
    #[test]
    fn edit_parses_status_as_a_set() {
        let r = box_with_cache(GOAL_AND_NOW);
        let args = vec!["cache".to_string(), "{\"status\": \"zombie\"}".to_string()];
        let rw = rewrite_args(
            r.path(),
            "k",
            RewriteVerb::Edit,
            &args,
            &mut "".as_bytes(),
            &mut Vec::new(),
        )
        .unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(
            rw.change,
            Some(Change::Set {
                title: None,
                fields: Map::new(),
                status: Some("zombie".to_string()),
                tag_add: Vec::new(),
                tag_remove: Vec::new(),
                rel_add: Vec::new(),
                rel_remove: Vec::new(),
                distinct_from: Vec::new(),
                body: None,
            })
        );
        // The flag form `--status S` reads as the same change.
        let args = vec![
            "cache".to_string(),
            "--status".to_string(),
            "zombie".to_string(),
        ];
        let rw = rewrite_args(
            r.path(),
            "k",
            RewriteVerb::Edit,
            &args,
            &mut "".as_bytes(),
            &mut Vec::new(),
        )
        .unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(
            rw.change,
            Some(Change::Set {
                title: None,
                fields: Map::new(),
                status: Some("zombie".to_string()),
                tag_add: Vec::new(),
                tag_remove: Vec::new(),
                rel_add: Vec::new(),
                rel_remove: Vec::new(),
                distinct_from: Vec::new(),
                body: None,
            })
        );
    }

    #[tokio::test]
    async fn now_and_edit_read_their_input_by_the_grammar_of_add() {
        let r = box_with_cache(GOAL_AND_NOW);
        let door = FakeDoor::new(&r);
        let refused_with = |out: &Outcome, words: &str| {
            assert_eq!(out.code, 2, "{out:?}");
            assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
            assert!(out.stdout.contains(words), "{words}: {out:?}");
        };
        let cases: &[(&str, &[&str], &str, &str)] = &[
            // An unknown key is refused and the keys are named.
            (
                "now",
                &["cache", "{\"text\": \"x\", \"bogus\": 1}"],
                "",
                "`bogus` is not a key",
            ),
            (
                "edit",
                &["cache", "{\"old\": \"a\", \"new\": \"b\", \"text\": \"c\"}"],
                "",
                "`text` is not a key",
            ),
            // No entry, no text, no old.
            ("now", &[], "", "needs an entry"),
            ("now", &["cache"], "", "no text was given"),
            (
                "now",
                &["cache", "{\"text\": \"  \"}"],
                "",
                "`text` is missing or empty",
            ),
            (
                "edit",
                &["cache", "--new", "x"],
                "",
                "`old` is missing or empty",
            ),
            (
                "edit",
                &["cache", "--old", "keep me"],
                "",
                "`new` is missing",
            ),
            // The flags of another verb are refused, as a flag is not guessed at.
            (
                "now",
                &["cache", "--old", "a"],
                "",
                "`--old` is not a flag of `now`",
            ),
            // `--project` is a flag of `box`.
            (
                "now",
                &["cache", "--project", "/x"],
                "",
                "give it before the box key",
            ),
            // The text from stdin and the text in the JSON are two sources of one field.
            (
                "now",
                &["cache", "{\"text\": \"x\"}", "--text", "body", "-"],
                "x",
                "give the text once",
            ),
            // A control character that an escape in the JSON decoded to.
            (
                "now",
                &["cache", "{\"text\": \"a\\u001bb\"}"],
                "",
                "decoded from an escape",
            ),
        ];
        for (verb, args, stdin, words) in cases {
            let out = rewrite_through(&door, verb, args, stdin, false).await;
            refused_with(&out, words);
        }
        assert_eq!(
            file_text(&r, CACHE),
            GOAL_AND_NOW_FILE,
            "nothing was written"
        );
        // `--encoded` takes the JSON a program made, control characters included.
        let out = rewrite_through(
            &door,
            "now",
            &["cache", "{\"text\": \"a\\u001bb\"}", "--encoded"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        // `body` is the field the raw text of `add` goes to, and is `text` for `now`.
        let out = rewrite_through(
            &door,
            "now",
            &["cache", "{\"text\": \"x\", \"body\": \"y\"}"],
            "",
            false,
        )
        .await;
        refused_with(&out, "give the text once");
    }

    /// The readme of the box `k` with two terminal statuses, `done` and `dropped`.
    fn two_terminals(r: &Repo) {
        r.write(
                "docs/boxes/k/k/readme.md",
                "---\ntitle: K\nlifetime: ledger\nentry_kinds: [finding]\nstatuses: {open: open, blocked: blocked, done: terminal, dropped: terminal}\ninitial_status: open\n---\nThe readme body.\n",
            );
    }

    #[tokio::test]
    async fn close_moves_an_entry_to_a_terminal_status_with_the_reason_and_prints_the_commit_line()
    {
        let r = box_with_cache(GOAL_AND_NOW);
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let door = FakeDoor::new(&r);
        // The entry is named by a fragment of its key; the reason comes raw from stdin.
        let out = rewrite_through(
            &door,
            "close",
            &["cache", "done", "--text", "reason", "-"],
            "shipped in 1.2\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
                out.stdout,
                format!(
                    "2026-11-05-cache-policy\ngit add -- {CACHE} && git commit -m 'docs(trackers): k: close 2026-11-05-cache-policy' -- {CACHE}\n"
                )
            );
        let text = file_text(&r, CACHE);
        assert!(text.contains("\nstatus: done\n"), "{text}");
        assert!(!text.contains("status: open"), "{text}");
        assert!(
            text.ends_with("## Now\n\nold state\n\n## Closed\n\nshipped in 1.2\n"),
            "the reason is a Closed section after the sections the entry had: {text}"
        );
        assert!(text.contains("## Goal\n\nkeep me\n"), "{text}");
        // It does not commit and stages nothing: HEAD stays, the index is clean, the file is modified.
        assert_eq!(git(r.path(), &["rev-parse", "HEAD"]), head);
        assert_eq!(git(r.path(), &["diff", "--cached", "--name-only"]), "");
        assert_eq!(
            git(r.path(), &["status", "--porcelain"]),
            format!("M {CACHE}")
        );
        // The JSON form gives the same fields, and `--json` carries the same line.
        entry_with(
            &r,
            "2026-11-06-retry-budget",
            "Retry budget",
            "open",
            false,
            GOAL_AND_NOW,
        );
        let retry = "docs/boxes/k/k/2026-11-06-retry-budget.md";
        let out = rewrite_through(
            &door,
            "close",
            &["retry", "{\"status\": \"done\", \"text\": \"not needed\"}"],
            "",
            true,
        )
        .await;
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(
            v,
            json!({
                "schema_version": 2, "done": true, "box": "k", "key": "2026-11-06-retry-budget", "path": retry,
                "commit": format!("git add -- {retry} && git commit -m 'docs(trackers): k: close 2026-11-06-retry-budget' -- {retry}"),
            })
        );
        let text = file_text(&r, retry);
        assert!(text.contains("\nstatus: done\n"), "{text}");
        assert!(text.ends_with("## Closed\n\nnot needed\n"), "{text}");
    }

    #[tokio::test]
    async fn close_without_a_reason_sets_the_status_and_writes_no_closed_section() {
        let r = box_with_cache(GOAL_AND_NOW);
        let door = FakeDoor::new(&r);
        let out = rewrite_through(&door, "close", &["cache", "done"], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            file_text(&r, CACHE),
            GOAL_AND_NOW_FILE.replace("status: open", "status: done"),
            "only the status changed"
        );
    }

    #[tokio::test]
    async fn close_refuses_a_status_the_box_does_not_declare_terminal_and_lists_the_terminal_ones()
    {
        let r = box_k(&["finding"], false);
        two_terminals(&r);
        entry_with(
            &r,
            "2026-11-05-cache-policy",
            "Cache policy",
            "open",
            false,
            GOAL_AND_NOW,
        );
        committed(&r);
        let door = FakeDoor::new(&r);
        let before = file_text(&r, CACHE);
        // A live status, a blocked one and a word the readme does not declare.
        for (status, says) in [
            ("open", "is a `open` status of box `k`, not a terminal one"),
            (
                "blocked",
                "is a `blocked` status of box `k`, not a terminal one",
            ),
            ("bogus", "is not a status that box `k` declares"),
        ] {
            let out = rewrite_through(&door, "close", &["cache", status], "", false).await;
            assert_eq!(out.code, 2, "{status}: {out:?}");
            assert!(out.stdout.starts_with("NOT DONE — "), "{status}: {out:?}");
            assert!(out.stdout.contains(says), "{status}: {out:?}");
            assert!(
                out.stdout.contains("close with a terminal status: ")
                    && out.stdout.contains("done")
                    && out.stdout.contains("dropped"),
                "the refusal lists the terminal statuses: {out:?}"
            );
            assert_eq!(
                file_text(&r, CACHE),
                before,
                "{status}: nothing was written"
            );
        }
    }

    #[tokio::test]
    async fn close_of_an_entry_already_terminal_refuses_and_names_its_status() {
        let r = box_k(&["finding"], false);
        two_terminals(&r);
        entry_with(
            &r,
            "2026-10-01-old-draft",
            "Old draft",
            "done",
            false,
            GOAL_AND_NOW,
        );
        committed(&r);
        let door = FakeDoor::new(&r);
        let file = "docs/boxes/k/k/2026-10-01-old-draft.md";
        let before = file_text(&r, file);
        // The same terminal status and another one: the entry is closed, so neither is written.
        for status in ["done", "dropped"] {
            let out = rewrite_through(&door, "close", &["old-draft", status], "", false).await;
            assert_eq!(out.code, 2, "{status}: {out:?}");
            assert!(out.stdout.starts_with("NOT DONE — "), "{status}: {out:?}");
            assert!(
                out.stdout.contains(
                    "the entry 2026-10-01-old-draft is closed already: its status is `done`"
                ),
                "{status}: {out:?}"
            );
            assert!(
                out.stdout
                    .contains("`edit` changes what a closed entry says")
                    && out
                        .stdout
                        .contains("codescout call doc '{\"action\":\"update\""),
                "the hint names what works instead: {out:?}"
            );
            assert_eq!(file_text(&r, file), before, "{status}: nothing was written");
        }
        // The refusal is the box function's, raised before the entry is read for a write: the door
        // is not asked at all, so it saw no `get` and no `update`.
        assert_eq!(door.calls(), Vec::<Value>::new(), "the door was not asked");
    }

    #[tokio::test]
    async fn close_reads_its_status_and_reason_by_the_grammar_of_add_and_not_the_flags_of_edit() {
        let r = box_with_cache(GOAL_AND_NOW);
        let door = FakeDoor::new(&r);
        let cases: &[(&[&str], &str, &str)] = &[
            (&[], "", "`close` needs an entry"),
            (&["cache"], "", "no status was given"),
            (&["cache", "  "], "", "`status` is missing or empty"),
            // The flags of `edit` are not the flags of `close`; a flag is not guessed at, because
            // the value after it would be read as the reason.
            (
                &["cache", "done", "--old", "a"],
                "",
                "`--old` is not a flag of `close`",
            ),
            (
                &["cache", "done", "--new", "a"],
                "",
                "`--new` is not a flag of `close`",
            ),
            (
                &["cache", "{\"old\": \"a\", \"new\": \"b\"}"],
                "",
                "`old` is not a key of `close`; the keys are: status, text (or reason)",
            ),
            (
                &["cache", "{\"status\": \"done\", \"bogus\": 1}"],
                "",
                "`bogus` is not a key of `close`",
            ),
            (
                &["cache", "{\"status\": 3}"],
                "",
                "`status` must be a string",
            ),
            (
                &["cache", "done", "--text", "probe finished", "-"],
                "",
                "use `--text reason -` and put the reason on stdin",
            ),
            // The status is given twice, and so is the reason.
            (
                &["cache", "done", "{\"status\": \"done\"}"],
                "",
                "`status` and the JSON input both give the status",
            ),
            (
                &[
                    "cache",
                    "{\"status\": \"done\", \"text\": \"a\", \"reason\": \"b\"}",
                ],
                "",
                "give the reason once",
            ),
            (
                &[
                    "cache",
                    "{\"status\": \"done\", \"text\": \"a\"}",
                    "--text",
                    "reason",
                    "-",
                ],
                "b",
                "both give the reason",
            ),
            // A reason that is given is not blank.
            (
                &["cache", "done", "--text", "reason", "-"],
                "  \n",
                "the reason is empty",
            ),
            // A control character that an escape in the JSON decoded to.
            (
                &["cache", "{\"status\": \"done\", \"text\": \"a\\u001bb\"}"],
                "",
                "decoded from an escape",
            ),
            (
                &["cache", "--project", "/x"],
                "",
                "give it before the box key",
            ),
        ];
        for (args, stdin, words) in cases {
            let out = rewrite_through(&door, "close", args, stdin, false).await;
            assert_eq!(out.code, 2, "{args:?}: {out:?}");
            assert!(out.stdout.starts_with("NOT DONE — "), "{args:?}: {out:?}");
            assert!(out.stdout.contains(words), "{args:?} {words}: {out:?}");
        }
        assert_eq!(
            file_text(&r, CACHE),
            GOAL_AND_NOW_FILE,
            "nothing was written"
        );
        assert_eq!(door.calls(), Vec::<Value>::new(), "the door was not asked");
    }

    /// `now` or `close` through `door` as [`now`] and [`close`] run it, with the notes of the parse
    /// added to the answer.
    async fn noted_through(
        door: &dyn DocDoor,
        verb: RewriteVerb,
        args: &[&str],
        stdin: &str,
        json: bool,
    ) -> Outcome {
        let mut parse_notes = Vec::new();
        match rewrite_args(
            door.root(),
            "k",
            verb,
            &strings(args),
            &mut stdin.as_bytes(),
            &mut parse_notes,
        ) {
            Ok(rw) => {
                let out = rewrite(door, "k", &rw, json, &Recorder::none(), &mut Vec::new()).await;
                super::super::super::read::with_notes(out, &parse_notes, json)
            }
            Err(r) => refused(json, &r),
        }
    }

    /// The lines of `out` that are notes.
    fn note_lines(out: &Outcome) -> Vec<&str> {
        out.stdout
            .lines()
            .filter(|l| l.starts_with("note: "))
            .collect()
    }

    #[tokio::test]
    async fn close_reads_a_lone_text_dash_as_the_reason() {
        let r = box_with_cache(GOAL_AND_NOW);
        let door = FakeDoor::new(&r);
        let out = noted_through(
            &door,
            RewriteVerb::Close,
            &["cache", "done", "--text", "-"],
            "why\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        let text = file_text(&r, CACHE);
        assert!(text.contains("\nstatus: done\n"), "{text}");
        assert!(text.ends_with("## Closed\n\nwhy\n"), "{text}");
        let notes = note_lines(&out);
        assert_eq!(notes.len(), 1, "{out:?}");
        assert!(notes[0].contains("--text reason -"), "{out:?}");
    }

    #[tokio::test]
    async fn close_reads_text_body_dash_as_the_reason() {
        let r = box_with_cache(GOAL_AND_NOW);
        let door = FakeDoor::new(&r);
        let out = noted_through(
            &door,
            RewriteVerb::Close,
            &["cache", "done", "--text", "body", "-"],
            "why\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            file_text(&r, CACHE).ends_with("## Closed\n\nwhy\n"),
            "the reason is the text"
        );
        let notes = note_lines(&out);
        assert_eq!(notes.len(), 1, "{out:?}");
        assert!(
            notes[0].contains("`--text body`") && notes[0].contains("`--text reason`"),
            "{out:?}"
        );
    }

    #[tokio::test]
    async fn close_takes_a_lone_literal_as_the_reason_and_says_so_in_json() {
        let r = box_with_cache(GOAL_AND_NOW);
        let door = FakeDoor::new(&r);
        let out = noted_through(
            &door,
            RewriteVerb::Close,
            &["cache", "done", "--text", "probe finished"],
            "",
            true,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(v["done"], true, "{v}");
        assert_eq!(
            v["notes"],
            json!(["read `--text <text>` as the reason; next time `--text reason -`"]),
            "{v}"
        );
        assert!(
            file_text(&r, CACHE).ends_with("## Closed\n\nprobe finished\n"),
            "the literal is the reason, as it was given"
        );
    }

    #[tokio::test]
    async fn close_refuses_a_lone_field_name_and_writes_nothing() {
        let r = box_with_cache(GOAL_AND_NOW);
        let door = FakeDoor::new(&r);
        for word in ["reason", "body", "text"] {
            let out = noted_through(
                &door,
                RewriteVerb::Close,
                &["cache", "done", "--text", word],
                "why\n",
                false,
            )
            .await;
            assert_eq!(out.code, 2, "{word}: {out:?}");
            assert!(out.stdout.contains("has no source"), "{word}: {out:?}");
        }
        assert_eq!(
            file_text(&r, CACHE),
            GOAL_AND_NOW_FILE,
            "nothing was written"
        );
    }

    #[tokio::test]
    async fn close_says_what_it_read_of_a_lone_dash_and_of_text_body_in_json() {
        for args in [
            &["cache", "done", "--text", "-"][..],
            &["cache", "done", "--text", "body", "-"][..],
        ] {
            let r = box_with_cache(GOAL_AND_NOW);
            let door = FakeDoor::new(&r);
            let out = noted_through(&door, RewriteVerb::Close, args, "why\n", true).await;
            assert_eq!(out.code, 0, "{args:?}: {out:?}");
            let v: Value = serde_json::from_str(&out.stdout).unwrap();
            assert_eq!(v["done"], true, "{args:?}: {v}");
            assert_eq!(
                v["notes"].as_array().map(Vec::len),
                Some(1),
                "{args:?}: {v}"
            );
            assert!(
                file_text(&r, CACHE).ends_with("## Closed\n\nwhy\n"),
                "{args:?}: the reason is the text"
            );
        }
    }

    #[tokio::test]
    async fn close_reads_a_json_body_as_the_reason() {
        let note = "read `body` as `reason`: `close` takes its text as `reason`";
        let json_in = r#"{"status": "done", "body": "why"}"#;
        // Text mode: the answer, the file and the one `note:` line.
        let r = box_with_cache(GOAL_AND_NOW);
        let door = FakeDoor::new(&r);
        let out = noted_through(&door, RewriteVerb::Close, &["cache", json_in], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        let text = file_text(&r, CACHE);
        assert!(text.contains("\nstatus: done\n"), "{text}");
        assert!(text.ends_with("## Closed\n\nwhy\n"), "{text}");
        assert_eq!(note_lines(&out), [format!("note: {note}")], "{out:?}");
        // `--json`: the same close, and the note as the one item of `notes`.
        let r = box_with_cache(GOAL_AND_NOW);
        let door = FakeDoor::new(&r);
        let out = noted_through(&door, RewriteVerb::Close, &["cache", json_in], "", true).await;
        assert_eq!(out.code, 0, "{out:?}");
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(v["done"], true, "{v}");
        assert_eq!(v["notes"], json!([note]), "{v}");
        assert!(
            file_text(&r, CACHE).ends_with("## Closed\n\nwhy\n"),
            "the body is the reason"
        );
    }

    #[tokio::test]
    async fn close_still_refuses_a_json_body_next_to_a_reason_and_writes_nothing() {
        // Two readings fit (`body` as the reason, or `reason` as it): refuse as before.
        for json_in in [
            r#"{"status": "done", "body": "a", "reason": "b"}"#,
            r#"{"status": "done", "body": "a", "text": "b"}"#,
        ] {
            for json in [false, true] {
                let r = box_with_cache(GOAL_AND_NOW);
                let door = FakeDoor::new(&r);
                let out =
                    noted_through(&door, RewriteVerb::Close, &["cache", json_in], "", json).await;
                assert_eq!(out.code, 2, "{json_in} {json}: {out:?}");
                assert!(
                    out.stdout.contains("`body` is not a key of `close`"),
                    "{json_in}: {out:?}"
                );
                assert!(!out.stdout.contains("note:"), "{json_in}: {out:?}");
                assert_eq!(file_text(&r, CACHE), GOAL_AND_NOW_FILE, "{json_in}");
                assert_eq!(door.calls(), Vec::<Value>::new(), "{json_in}: no door call");
            }
        }
    }

    /// The readme of the box `k` of the librarian-door tests below: it declares the field `confidence`
    /// and the statuses `open`, `blocked` (which takes a `revisit_by` or a `revisit_when`) and `done`.
    const FIELDS_README: &str = "---\nkind: collection\ntitle: k\nlifetime: ledger\nentry_kinds: [finding, decision]\nstatuses: {open: open, blocked: blocked, done: terminal}\nfields: {confidence: {type: scalar}}\ninitial_status: open\n---\nThe readme body.\n";

    /// A checkout of the box `k` ([`FIELDS_README`]) with the entry `lock-wait` (status `open`); a
    /// test opens a [`LibrarianDoor`] over its context, which writes through the real box functions.
    fn lock_wait_session() -> super::super::super::door::worktree_testkit::Session {
        use super::super::super::door::worktree_testkit::{
            session_with_readme, LOCK_WAIT, LOCK_WAIT_TEXT,
        };
        session_with_readme(FIELDS_README, &[(LOCK_WAIT, LOCK_WAIT_TEXT)])
    }

    /// The text of the entry `lock-wait` as the door's checkout holds it.
    fn lock_wait_text(door: &LibrarianDoor) -> String {
        use super::super::super::door::worktree_testkit::LOCK_WAIT;
        std::fs::read_to_string(door.root().join(LOCK_WAIT)).unwrap()
    }

    #[tokio::test]
    async fn edit_moves_a_declared_field_at_the_top_level_under_fields() {
        let note = "moved `confidence` under `fields`";
        let json_in = r#"{"confidence": "high"}"#;
        for json in [false, true] {
            let s = lock_wait_session();
            let door = LibrarianDoor::new(&s.ctx).unwrap();
            let out = noted_through(&door, RewriteVerb::Edit, &["lock", json_in], "", json).await;
            assert_eq!(out.code, 0, "{json}: {out:?}");
            let text = lock_wait_text(&door);
            assert!(text.contains("confidence: high"), "{json}: {text}");
            if json {
                let v: Value = serde_json::from_str(&out.stdout).unwrap();
                assert_eq!(v["done"], true, "{v}");
                assert_eq!(v["notes"], json!([note]), "{v}");
            } else {
                assert_eq!(note_lines(&out), [format!("note: {note}")], "{out:?}");
            }
        }
    }

    #[tokio::test]
    async fn edit_moves_a_top_level_revisit_by_under_fields() {
        let note = "moved `revisit_by` under `fields`";
        let json_in = r#"{"status": "blocked", "revisit_by": "2027-03-17"}"#;
        for json in [false, true] {
            let s = lock_wait_session();
            let door = LibrarianDoor::new(&s.ctx).unwrap();
            let out = noted_through(&door, RewriteVerb::Edit, &["lock", json_in], "", json).await;
            assert_eq!(out.code, 0, "{json}: {out:?}");
            let text = lock_wait_text(&door);
            assert!(text.contains("\nstatus: blocked\n"), "{json}: {text}");
            assert!(text.contains("revisit_by: 2027-03-17"), "{json}: {text}");
            if json {
                let v: Value = serde_json::from_str(&out.stdout).unwrap();
                assert_eq!(v["done"], true, "{v}");
                assert_eq!(v["notes"], json!([note]), "{v}");
            } else {
                assert_eq!(note_lines(&out), [format!("note: {note}")], "{out:?}");
            }
        }
    }

    #[tokio::test]
    async fn edit_moves_a_top_level_revisit_when_under_fields() {
        let note = "moved `revisit_when` under `fields`";
        let json_in = r#"{"status": "blocked", "revisit_when": "a second host exists"}"#;
        for json in [false, true] {
            let s = lock_wait_session();
            let door = LibrarianDoor::new(&s.ctx).unwrap();
            let out = noted_through(&door, RewriteVerb::Edit, &["lock", json_in], "", json).await;
            assert_eq!(out.code, 0, "{json}: {out:?}");
            let text = lock_wait_text(&door);
            assert!(text.contains("\nstatus: blocked\n"), "{json}: {text}");
            assert!(
                text.contains("revisit_when: a second host exists"),
                "{json}: {text}"
            );
            if json {
                let v: Value = serde_json::from_str(&out.stdout).unwrap();
                assert_eq!(v["done"], true, "{v}");
                assert_eq!(v["notes"], json!([note]), "{v}");
            } else {
                assert_eq!(note_lines(&out), [format!("note: {note}")], "{out:?}");
            }
        }
    }

    #[tokio::test]
    async fn edit_still_refuses_an_undeclared_top_level_key_and_writes_nothing() {
        use super::super::super::door::worktree_testkit::snapshot;
        // `bogus` is declared nowhere; next to a declared field nothing is moved either.
        for json_in in [
            r#"{"bogus": "x"}"#,
            r#"{"confidence": "high", "bogus": "x"}"#,
            r#"{"status": "blocked", "revisit_by": "2027-03-17", "bogus": "x"}"#,
        ] {
            for json in [false, true] {
                let s = lock_wait_session();
                let door = LibrarianDoor::new(&s.ctx).unwrap();
                let before = snapshot(door.root());
                let out =
                    noted_through(&door, RewriteVerb::Edit, &["lock", json_in], "", json).await;
                assert_eq!(out.code, 2, "{json_in} {json}: {out:?}");
                assert!(
                    out.stdout.contains("`bogus` is not a key of `edit`"),
                    "{json_in}: {out:?}"
                );
                assert!(!out.stdout.contains("note:"), "{json_in}: {out:?}");
                assert_eq!(snapshot(door.root()), before, "{json_in}: nothing written");
            }
        }
    }

    #[tokio::test]
    async fn edit_refuses_a_field_given_both_at_the_top_and_under_fields() {
        use super::super::super::door::worktree_testkit::snapshot;
        for json_in in [
            r#"{"confidence": "a", "fields": {"confidence": "b"}}"#,
            r#"{"status": "blocked", "revisit_by": "2027-03-17", "fields": {"revisit_by": "2027-04-01"}}"#,
        ] {
            for json in [false, true] {
                let s = lock_wait_session();
                let door = LibrarianDoor::new(&s.ctx).unwrap();
                let before = snapshot(door.root());
                let out =
                    noted_through(&door, RewriteVerb::Edit, &["lock", json_in], "", json).await;
                assert_eq!(out.code, 2, "{json_in} {json}: {out:?}");
                assert!(
                    out.stdout
                        .contains("both at the top level and under `fields`"),
                    "{json_in}: {out:?}"
                );
                assert_eq!(snapshot(door.root()), before, "{json_in}: nothing written");
            }
        }
    }

    #[tokio::test]
    async fn edit_of_a_box_whose_schema_cannot_be_loaded_reads_no_field_move() {
        // The box `none` has no readme: no declared key is known, so a top-level `confidence` is an
        // unknown key as it was before the readings.
        let s = lock_wait_session();
        let door = LibrarianDoor::new(&s.ctx).unwrap();
        let Err(err) = rewrite_args(
            door.root(),
            "none",
            RewriteVerb::Edit,
            &strings(&["lock", r#"{"confidence": "high"}"#]),
            &mut "".as_bytes(),
            &mut Vec::new(),
        ) else {
            panic!("the call is refused");
        };
        assert!(
            err.reason.contains("`confidence` is not a key of `edit`"),
            "{err:?}"
        );
    }

    #[tokio::test]
    async fn edit_text_body_replaces_whole_body_and_keeps_lone_text_refused() {
        let r = box_with_cache(GOAL_AND_NOW);
        let door = FakeDoor::new(&r);
        let entry_path = r.path().join("docs/boxes/k/k/2026-11-05-cache-policy.md");

        // Replace full body via --text body -.
        let out = noted_through(
            &door,
            RewriteVerb::Edit,
            &["cache", "--text", "body", "-"],
            "## Summary\n\nReplaced body.\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        let disk = std::fs::read_to_string(&entry_path).unwrap();
        assert!(
            disk.ends_with("---\n## Summary\n\nReplaced body.\n"),
            "{disk}"
        );
        assert!(disk.contains("title: "), "{disk}");

        // Reject mixing body with --old/--new.
        let before = disk.clone();
        let bad = ["cache", "--text", "body", "-", "--old", "a", "--new", "b"];
        let out = noted_through(&door, RewriteVerb::Edit, &bad, "next\n", false).await;
        assert_eq!(out.code, 2, "{bad:?}: {out:?}");
        assert_eq!(std::fs::read_to_string(&entry_path).unwrap(), before);

        // Reject empty body.
        let empty = noted_through(
            &door,
            RewriteVerb::Edit,
            &["cache", "--text", "body", "-"],
            "   \n",
            false,
        )
        .await;
        assert_eq!(empty.code, 2, "{empty:?}");
        assert_eq!(std::fs::read_to_string(&entry_path).unwrap(), before);

        // Lone --text - stays refused on edit (ADR 2026-11-23-a-box-verb-does-what-the-agent-meant).
        let lone = noted_through(
            &door,
            RewriteVerb::Edit,
            &["cache", "--text", "-"],
            "nope\n",
            false,
        )
        .await;
        assert_eq!(lone.code, 2, "{lone:?}");
        assert_eq!(std::fs::read_to_string(&entry_path).unwrap(), before);
    }

    #[tokio::test]
    async fn close_refuses_a_lone_text_that_two_readings_fit_and_writes_nothing() {
        let r = box_with_cache(GOAL_AND_NOW);
        let door = FakeDoor::new(&r);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("why.md");
        std::fs::write(&file, "x").unwrap();
        let path = file.to_str().unwrap();
        for lone in ["{\"text\":\"x\"}", "@in.json", path, "--encoded"] {
            for json in [false, true] {
                let args = ["cache", "done", "--text", lone];
                let out = noted_through(&door, RewriteVerb::Close, &args, "why\n", json).await;
                assert_eq!(out.code, 2, "{lone}: {out:?}");
                assert!(!out.stdout.contains("note:"), "{lone}: {out:?}");
            }
        }
        assert_eq!(
            file_text(&r, CACHE),
            GOAL_AND_NOW_FILE,
            "nothing was written"
        );
        assert_eq!(door.calls(), Vec::<Value>::new(), "the door was not asked");
    }

    #[tokio::test]
    async fn now_still_reads_a_lone_dash_as_its_text() {
        let r = box_with_cache(GOAL_AND_NOW);
        let door = FakeDoor::new(&r);
        let out = noted_through(
            &door,
            RewriteVerb::Now,
            &["cache", "--text", "-"],
            "fresh state\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        let text = file_text(&r, CACHE);
        assert!(text.contains("## Now\n\nfresh state\n"), "{text}");
        assert!(!text.contains("old state"), "{text}");
        let notes = note_lines(&out);
        assert_eq!(notes.len(), 1, "{out:?}");
        assert_eq!(
            notes[0], "note: read `--text -` as `--text body -`",
            "{out:?}"
        );
    }

    #[test]
    fn a_rewrite_written_another_way_is_read_as_meant_and_says_so() {
        let notes_of = |verb: RewriteVerb, a: &[&str]| {
            let strings: Vec<String> = a.iter().map(|s| s.to_string()).collect();
            let mut notes = Vec::new();
            let parsed = rewrite_flags(verb, &strings, &mut notes).unwrap();
            (parsed, notes)
        };
        // The words after the entry are the text of `now`, and after the status the reason of `close`.
        let (p, n) = notes_of(RewriteVerb::Now, &["cache", "some", "text"]);
        assert_eq!(p.words.as_deref(), Some("some text"));
        assert_eq!(n, ["read the words after the entry as the text"]);
        let (p, n) = notes_of(RewriteVerb::Close, &["cache", "done", "fixed", "in", "abc"]);
        assert_eq!(p.status.as_deref(), Some("done"));
        assert_eq!(p.words.as_deref(), Some("fixed in abc"));
        assert_eq!(n, ["read the words after the status as the reason"]);
        // `edit` has no place for loose words: they are ignored, and the note names its flags.
        let (_, n) = notes_of(
            RewriteVerb::Edit,
            &["cache", "stray", "--old", "a", "--new", "b"],
        );
        assert_eq!(n.len(), 1, "{n:?}");
        assert!(
            n[0].starts_with("ignored stray: `edit` changes the body"),
            "{n:?}"
        );
        // A flag given twice keeps the last, and one with no value is ignored. (`--old` and `--new`
        // are the exception: a repeat of either is a further pair of the body edit.)
        let (p, n) = notes_of(
            RewriteVerb::Edit,
            &["cache", "--status", "a", "--status", "b", "--new"],
        );
        assert_eq!(p.status.as_deref(), Some("b"));
        assert_eq!(p.new, None);
        assert_eq!(
            n,
            [
                "`--status` was given twice; used the last, b, and not a",
                "`--new` had no value; ignored"
            ]
        );
        // A repeated pair is kept whole and in order: no note, no loss.
        let (p, n) = notes_of(
            RewriteVerb::Edit,
            &[
                "cache", "--old", "a", "--new", "b", "--old", "c", "--new", "d",
            ],
        );
        assert_eq!((p.old.as_deref(), p.new.as_deref()), (Some("a"), Some("b")));
        assert_eq!(
            (p.extra_old, p.extra_new),
            (vec!["c".to_string()], vec!["d".to_string()])
        );
        assert!(n.is_empty(), "{n:?}");
    }

    // mutation: a lone `-` after the status is the reason `-`, a trailing `-` is written as text, or
    // a `-` elsewhere is taken for stdin.
    #[test]
    fn box_stdin_dash_after_now_and_close_is_stdin_or_refused() {
        let flags = |verb: RewriteVerb, a: &[&str]| {
            let mut notes = Vec::new();
            rewrite_flags(verb, &strings(a), &mut notes).map(|p| (p, notes))
        };
        let from_stdin = |field: &str| {
            vec![TextArg {
                field: field.to_string(),
                source: "-".to_string(),
                inline: false,
            }]
        };
        let (p, n) = flags(RewriteVerb::Close, &["cache", "done", "-"]).unwrap();
        assert_eq!((p.words, p.texts), (None, from_stdin("reason")));
        assert_eq!(n, ["read `-` as the reason on stdin"]);
        let (p, n) = flags(RewriteVerb::Now, &["cache", "-"]).unwrap();
        assert_eq!((p.words, p.texts), (None, from_stdin("body")));
        assert_eq!(n, ["read `-` as the text on stdin"]);

        for (verb, args, forms) in [
            (
                RewriteVerb::Now,
                &["cache", "some", "words", "-"][..],
                ["`now <entry> <words>`", "`now <entry> -`"],
            ),
            (
                RewriteVerb::Close,
                &["cache", "done", "some", "words", "-"],
                [
                    "`close <entry> <status> <words>`",
                    "`close <entry> <status> -`",
                ],
            ),
            (
                RewriteVerb::Close,
                &["cache", "done", "-", "-"],
                [
                    "`close <entry> <status> <words>`",
                    "`close <entry> <status> -`",
                ],
            ),
        ] {
            let refused = flags(verb, args).unwrap_err();
            for form in forms {
                assert!(refused.contains(form), "{args:?}: {refused}");
            }
        }

        for (verb, args, words) in [
            (
                RewriteVerb::Now,
                &["cache", "fix", "a", "-", "b"][..],
                "fix a - b",
            ),
            (RewriteVerb::Now, &["cache", "ends in a -"], "ends in a -"),
            (RewriteVerb::Now, &["cache", "-", "first"], "- first"),
            (RewriteVerb::Close, &["cache", "done", "-", "c"], "- c"),
        ] {
            let (p, _) = flags(verb, args).unwrap();
            assert_eq!(p.words.as_deref(), Some(words), "{args:?}");
            assert!(p.texts.is_empty(), "{args:?}");
        }
    }

    /// The loose words of `now` and `close` reach the entry as its text and its reason.
    #[tokio::test]
    async fn loose_words_are_the_text_of_now_and_the_reason_of_close() {
        let r = box_with_cache(GOAL_AND_NOW);
        let door = FakeDoor::new(&r);
        let out = rewrite_through(
            &door,
            "now",
            &["cache", "tried", "the", "second", "plan"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            file_text(&r, CACHE).contains("tried the second plan"),
            "{}",
            file_text(&r, CACHE)
        );
        let out = rewrite_through(
            &door,
            "close",
            &["cache", "done", "fixed", "in", "abc"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            file_text(&r, CACHE).contains("fixed in abc"),
            "{}",
            file_text(&r, CACHE)
        );
    }

    #[tokio::test]
    async fn close_of_a_fragment_that_fits_two_entries_or_of_an_archived_entry_writes_nothing() {
        let r = box_k(&["finding"], false);
        for (name, title) in [
            ("2026-11-05-cache-a", "Cache policy"),
            ("2026-11-04-cache-b", "Cache policy"),
        ] {
            entry_with(&r, name, title, "open", false, GOAL_AND_NOW);
        }
        entry_with(&r, "2026-09-01-gone", "Gone", "open", true, GOAL_AND_NOW);
        let door = FakeDoor::new(&r);
        let files = |r: &Repo| {
            (
                file_text(r, "docs/boxes/k/k/2026-11-05-cache-a.md"),
                file_text(r, "docs/boxes/k/k/2026-11-04-cache-b.md"),
            )
        };
        let before = files(&r);
        // A fragment that fits two entries lists them and writes nothing.
        let out = rewrite_through(&door, "close", &["cache", "done"], "", false).await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.contains("fits 2 entries equally well"),
            "{out:?}"
        );
        // An archived entry cannot be closed.
        let out = rewrite_through(&door, "close", &["2026-09-01-gone", "done"], "", false).await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.contains("the entry 2026-09-01-gone is archived"),
            "{out:?}"
        );
        assert_eq!(files(&r), before, "nothing was written");
        assert_eq!(door.calls(), Vec::<Value>::new(), "the door was not asked");
        // A live entry whose title a closed one holds too is the one that is closed, and the
        // closed one stays as it was.
        entry_with(
            &r,
            "2026-10-01-old-draft",
            "Retry budget",
            "done",
            false,
            GOAL_AND_NOW,
        );
        entry_with(
            &r,
            "2026-11-02-retry",
            "Retry budget",
            "open",
            false,
            GOAL_AND_NOW,
        );
        let closed = "docs/boxes/k/k/2026-10-01-old-draft.md";
        let closed_before = file_text(&r, closed);
        let out = rewrite_through(&door, "close", &["2026-11-02-retry", "done"], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(file_text(&r, "docs/boxes/k/k/2026-11-02-retry.md").contains("\nstatus: done\n"));
        assert_eq!(file_text(&r, closed), closed_before);
    }

    // mutation: pass the title to the box functions again, or let the title search win over the key.
    #[tokio::test]
    async fn a_write_by_key_reaches_each_of_two_live_entries_of_one_title() {
        let r = box_k(&["finding"], false);
        for name in ["2026-11-05-cache-a", "2026-11-04-cache-b"] {
            entry_with(&r, name, "Cache policy", "open", false, GOAL_AND_NOW);
        }
        let door = FakeDoor::new(&r);
        let (a, b) = (
            "docs/boxes/k/k/2026-11-05-cache-a.md",
            "docs/boxes/k/k/2026-11-04-cache-b.md",
        );
        let b_before = file_text(&r, b);
        let out = rewrite_through(
            &door,
            "now",
            &["2026-11-05-cache-a", "{\"text\": \"Reached by key.\"}"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            file_text(&r, a).contains("Reached by key."),
            "{}",
            file_text(&r, a)
        );
        assert_eq!(file_text(&r, b), b_before, "the other entry is untouched");
        let r2 = box_k(&["finding"], false);
        for name in ["2026-11-05-cache-a", "2026-11-04-cache-b"] {
            entry_with(&r2, name, "Cache policy", "open", false, GOAL_AND_NOW);
        }
        let door = FakeDoor::new(&r2);
        let a_before = file_text(&r2, a);
        let out = rewrite_through(&door, "close", &["2026-11-04-cache-b", "done"], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(file_text(&r2, b).contains("\nstatus: done\n"));
        assert_eq!(file_text(&r2, a), a_before, "the other entry is untouched");
    }

    // mutation: refuse a write to an entry whose title another entry has, or reach a closed entry
    // of a tie through the live one.
    #[tokio::test]
    async fn a_write_by_key_reaches_an_entry_of_a_tie_live_or_closed() {
        let r = box_k(&["finding"], false);
        let names = [
            ("2026-10-01-old-draft", "Retry budget", "done"),
            ("2026-11-02-retry", "Retry budget", "open"),
            ("2026-10-02-old-one", "Old title", "done"),
            ("2026-10-03-old-two", "Old title", "done"),
        ];
        for (name, title, status) in names {
            entry_with(&r, name, title, status, false, GOAL_AND_NOW);
        }
        let door = FakeDoor::new(&r);
        for key in ["2026-10-01-old-draft", "2026-10-03-old-two"] {
            let others: Vec<(String, String)> = names
                .iter()
                .filter(|(k, _, _)| *k != key)
                .map(|(k, _, _)| {
                    let rel = format!("docs/boxes/k/k/{k}.md");
                    let text = file_text(&r, &rel);
                    (rel, text)
                })
                .collect();
            let out =
                rewrite_through(&door, "now", &[key, "{\"text\": \"Moved on.\"}"], "", false).await;
            assert_eq!(out.code, 0, "{key}: {out:?}");
            assert!(
                file_text(&r, &format!("docs/boxes/k/k/{key}.md")).contains("Moved on."),
                "{key}"
            );
            for (rel, text) in others {
                assert_eq!(file_text(&r, &rel), text, "{key}: {rel} is untouched");
            }
        }
    }

    // mutation: let `lands_elsewhere` pass an archived entry, or let the box functions' search
    // prefer a title over the key it is given.
    #[test]
    fn the_box_functions_reach_every_entry_by_its_key_and_lands_elsewhere_refuses_only_archived() {
        use crate::memory::intent::boxes::title_lands_on;
        let r = box_k(&["finding"], false);
        for (name, title, status, archived) in [
            ("2026-11-05-cache-a", "Cache policy", "open", false),
            ("2026-11-04-cache-b", "Cache policy", "open", false),
            ("2026-10-01-old-draft", "Retry budget", "done", false),
            ("2026-11-02-retry", "Retry budget", "open", false),
            ("2026-10-02-old-one", "Old title", "done", false),
            ("2026-10-03-old-two", "Old title", "done", false),
            // A key that is the title of another entry: the key wins.
            ("2026-11-06-solo", "2026-11-05-cache-a", "open", false),
            ("2026-09-01-cache-old", "Cache policy", "open", true),
        ] {
            entry_with(&r, name, title, status, archived, GOAL_AND_NOW);
        }
        let loaded = load_collection_lenient(r.path(), "k").unwrap();
        let all = rows(&loaded);
        let table: Vec<(String, String, bool)> = all
            .iter()
            .filter(|x| !x.node.archived)
            .map(|x| (x.node.rel_path.clone(), x.node.meta.title.clone(), x.live))
            .collect();
        let table: Vec<(&str, &str, bool)> = table
            .iter()
            .map(|(path, title, live)| (path.as_str(), title.as_str(), *live))
            .collect();
        for row in &all {
            let key = row.node.key.as_str();
            assert_eq!(lands_elsewhere(row).is_some(), row.node.archived, "{key}");
            if !row.node.archived {
                assert_eq!(
                    title_lands_on(&table, key).ok().as_deref(),
                    Some(row.node.rel_path.as_str()),
                    "{key}: the box functions reach another entry by its key"
                );
            }
        }
    }

    // mutation: give a tie of closed entries the live remedy again, or call a missing title "no live entry".
    #[test]
    fn the_search_of_the_box_functions_words_a_tie_and_a_miss_for_what_it_searched() {
        use crate::memory::intent::boxes::title_lands_on;
        let words = |entries: &[(&str, &str, bool)], subject: &str| {
            let refusal = refusal_of(title_lands_on(entries, subject).unwrap_err());
            format!("{} | {}", refusal.reason, refusal.hint.unwrap_or_default())
        };
        // A tie of live entries is closed down to one, or retitled.
        let said = words(&[("a.md", "T", true), ("b.md", "T", true)], "T");
        assert!(said.contains("2 live entries titled"), "{said}");
        assert!(
            said.contains("retitle or close all but one of them"),
            "{said}"
        );
        // A tie of closed entries cannot be closed again, so only a retitle works.
        let said = words(&[("a.md", "T", false), ("b.md", "T", false)], "T");
        assert!(said.contains("2 terminal entries titled"), "{said}");
        assert!(said.contains("retitle all but one of them"), "{said}");
        assert!(!said.contains("close"), "{said}");
        // No match: closed entries were searched too, so it is no entry, not no live entry.
        let said = words(&[("a.md", "Other", true)], "T");
        assert!(said.contains("has no entry titled `T`"), "{said}");
        assert!(!said.contains("no live entry titled"), "{said}");
    }

    // ---- edit --attach adds files to an entry that exists --------------------------------------

    const CACHE_KEY: &str = "2026-11-05-cache-policy";

    // mutation: edit refuses `--attach` as an unknown flag, or rewrites the entry on an attach alone.
    #[tokio::test]
    async fn edit_with_only_attach_copies_the_file_and_prints_a_line_naming_it() {
        let r = box_with_cache(GOAL_AND_NOW);
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let (_d, src) = outside_file("a.pdf", "%PDF-1.7");
        let door = FakeDoor::new(&r);
        let out = rewrite_through(&door, "edit", &["cache", "--attach", &src], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        let file = k_file("files", CACHE_KEY, "a.pdf");
        assert_eq!(file_text(&r, &file), "%PDF-1.7");
        assert_eq!(
            out.stdout,
            format!(
                "{CACHE_KEY}\nattached: {file} (committed)\n\
                 git add -- {file} && git commit -m 'docs(trackers): k: attach {CACHE_KEY}' -- {file}\n"
            )
        );
        assert_eq!(
            file_text(&r, CACHE),
            GOAL_AND_NOW_FILE,
            "the entry is byte-identical"
        );
        assert!(door.calls().is_empty(), "no door call: {:?}", door.calls());
        assert_eq!(git(r.path(), &["rev-parse", "HEAD"]), head, "no commit");
        assert_eq!(git(r.path(), &["diff", "--cached", "--name-only"]), "");
        // The same file again while git does not track it is not `unchanged`, and its line comes back.
        let out = rewrite_through(&door, "edit", &["cache", "--attach", &src], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.contains("git add -- "), "{out:?}");
        assert!(!out.stdout.contains("(unchanged)"), "{out:?}");
        // Tracked, it is unchanged: said so, and no line to commit. Staged only is not committed.
        git(r.path(), &["add", "--", &file]);
        let out = rewrite_through(&door, "edit", &["cache", "--attach", &src], "", false).await;
        assert!(!out.stdout.contains("(unchanged)"), "staged only: {out:?}");
        git(r.path(), &["commit", "-q", "-m", "attach"]);
        let out = rewrite_through(&door, "edit", &["cache", "--attach", &src], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout,
            format!("{CACHE_KEY}\nattached: {file} (committed) (unchanged)\n")
        );
        // `--json` carries the files and the line.
        let (_d2, other) = outside_file("b.pdf", "B");
        let out = rewrite_through(&door, "edit", &["cache", "--attach", &other], "", true).await;
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        let b = k_file("files", CACHE_KEY, "b.pdf");
        assert_eq!(v["done"], json!(true), "{v}");
        assert_eq!(v["key"], json!(CACHE_KEY), "{v}");
        assert_eq!(
            v["attached"],
            json!([{"path": b, "state": "committed", "unchanged": false}])
        );
        assert!(v["files_commit"].as_str().unwrap().contains(&b), "{v}");
    }

    // mutation: the committed files are left out of the path list of `changed`.
    #[tokio::test]
    async fn edit_with_a_change_and_attach_does_both() {
        let r = box_with_cache(GOAL_AND_NOW);
        let (_d, src) = outside_file("a.pdf", "%PDF-1.7");
        let door = FakeDoor::new(&r);
        let out = rewrite_through(
            &door,
            "edit",
            &[
                "cache", "--old", "keep me", "--new", "kept", "--attach", &src,
            ],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        let file = k_file("files", CACHE_KEY, "a.pdf");
        assert_eq!(
            out.stdout,
            format!(
                "{CACHE_KEY}\nattached: {file} (committed)\n\
                 git add -- {CACHE} {file} && git commit -m 'docs(trackers): k: edit {CACHE_KEY}' -- {CACHE} {file}\n"
            )
        );
        assert_eq!(
            file_text(&r, CACHE),
            GOAL_AND_NOW_FILE.replace("keep me", "kept")
        );
        assert_eq!(file_text(&r, &file), "%PDF-1.7");
        // A refused change copies no file: `old` is not in the entry.
        let (_d2, other) = outside_file("b.pdf", "B");
        let out = rewrite_through(
            &door,
            "edit",
            &[
                "cache",
                "--old",
                "absent text",
                "--new",
                "x",
                "--attach",
                &other,
            ],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(!r.path().join(k_file("files", CACHE_KEY, "b.pdf")).exists());
    }

    // mutation: the hidden file is named in the line, or `.gitignore` is not made to ignore it.
    #[tokio::test]
    async fn edit_with_attach_hidden_names_no_file_in_the_line() {
        let r = box_with_cache(GOAL_AND_NOW);
        scan_contract(&r, false);
        committed(&r);
        no_global_excludes(&r);
        let (_d, src) = outside_file("scan.pdf", "secret");
        let door = FakeDoor::new(&r);
        let out = rewrite_through(
            &door,
            "edit",
            &["cache", "--attach", &src, "--hidden"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        let file = k_file(".hidden", CACHE_KEY, "scan.pdf");
        let hash = k_file("files", CACHE_KEY, "hidden.sha256");
        assert_eq!(file_text(&r, &file), "secret");
        assert_eq!(
            out.stdout,
            format!(
                "{CACHE_KEY}\nattached: {file} (hidden)\n\
                 attached: {hash} (committed)\n\
                 git add -- {hash} && git commit -m 'docs(trackers): k: attach {CACHE_KEY}' -- {hash}\n\
                 added the line .hidden/ to .gitignore: the local files of a box are never committed\n\
                 git add -- .gitignore && git commit -m 'docs(trackers): k: ignore .hidden/' -- .gitignore\n"
            )
        );
        assert_eq!(file_text(&r, ".gitignore"), ".hidden/\n");
        let status = git(r.path(), &["status", "--porcelain", "-uall"]);
        assert_eq!(
            status,
            format!("?? .gitignore\n?? {hash}"),
            "git does not see the hidden file, and the entry is unchanged"
        );
        // With a change, the line names the entry and the hash file the first attach wrote (untracked).
        let out = rewrite_through(
            &door,
            "edit",
            &[
                "cache", "--old", "keep me", "--new", "kept", "--attach", &src, "--hidden",
            ],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout,
            format!(
                "{CACHE_KEY}\nattached: {file} (hidden) (unchanged)\n\
                 attached: {hash} (committed)\n\
                 git add -- {CACHE} {hash} && git commit -m 'docs(trackers): k: edit {CACHE_KEY}' -- {CACHE} {hash}\n"
            )
        );
    }

    // mutation: the worktree test is dropped from `edit`, or runs after the copy.
    #[tokio::test]
    async fn edit_with_attach_hidden_in_a_linked_worktree_is_refused_naming_the_main_checkout() {
        use super::super::super::door::worktree_testkit::{session, snapshot};
        let s = session(None, &[]);
        let (_d, src) = outside_file("scan.pdf", "secret");
        let before = snapshot(&s.wt);
        let mut reason = String::new();
        let out = edit(
            &s.wt,
            "k",
            &strings(&["cache", "--attach", &src, "--hidden"]),
            false,
            &mut "".as_bytes(),
            &mut reason,
            &Recorder::none(),
        )
        .await
        .unwrap();
        assert_eq!(out.code, 2, "{out:?}");
        let main = crate::util::fs::to_forward_slash(&s.main);
        assert!(out.stdout.starts_with("NOT DONE — "), "{}", out.stdout);
        assert!(
            out.stdout.contains(&format!(
                "codescout box --project {main} k edit … --attach F --hidden"
            )),
            "the remedy names the verb and the main checkout: {}",
            out.stdout
        );
        assert_eq!(snapshot(&s.wt), before, "nothing is written");
    }

    // mutation: `now` or `close` reads `--attach`, or refuses it as an unknown flag.
    #[tokio::test]
    async fn now_and_close_ignore_attach_with_a_note() {
        let r = box_with_cache(GOAL_AND_NOW);
        let before = files_of_box_k(&r);
        let (_d, src) = outside_file("a.pdf", "A");
        for verb in [RewriteVerb::Now, RewriteVerb::Close] {
            let mut notes = Vec::new();
            let a = rewrite_flags(
                verb,
                &strings(&["cache", "--attach", &src, "--hidden"]),
                &mut notes,
            )
            .unwrap();
            assert!(a.attach.is_empty() && !a.hidden, "{a:?}");
            assert_eq!(
                notes.len(),
                2,
                "a note for each of the two flags: {notes:?}"
            );
            assert!(
                notes[0].contains("--attach") && notes[0].contains("edit"),
                "{notes:?}"
            );
            assert!(notes[1].contains("--hidden"), "{notes:?}");
        }
        let door = FakeDoor::new(&r);
        let out = rewrite_through(
            &door,
            "now",
            &["cache", "--attach", &src, "--text", "body", "-"],
            "fresh\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(file_text(&r, CACHE).contains("## Now\n\nfresh"));
        assert_eq!(files_of_box_k(&r), before, "no files folder");
    }

    // mutation: the entry is looked up after the sources are copied.
    #[tokio::test]
    async fn edit_attach_to_an_entry_that_does_not_exist_is_refused_and_copies_nothing() {
        let r = box_with_cache(GOAL_AND_NOW);
        let before = files_of_box_k(&r);
        let (_d, src) = outside_file("a.pdf", "A");
        let door = FakeDoor::new(&r);
        let out = rewrite_through(
            &door,
            "edit",
            &["no-such-entry", "--attach", &src],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{}", out.stdout);
        assert!(out.stdout.contains("no-such-entry"), "{}", out.stdout);
        assert_eq!(files_of_box_k(&r), before);
        assert_eq!(file_text(&r, CACHE), GOAL_AND_NOW_FILE);
    }

    // mutation: the sources are checked after the door changed the entry.
    #[tokio::test]
    async fn edit_with_a_missing_attach_source_and_a_change_changes_nothing() {
        let r = box_with_cache(GOAL_AND_NOW);
        let before = files_of_box_k(&r);
        let d = tempfile::tempdir().unwrap();
        let missing = d.path().join("nope.pdf").to_string_lossy().into_owned();
        let door = FakeDoor::new(&r);
        let out = rewrite_through(
            &door,
            "edit",
            &[
                "cache", "--old", "keep me", "--new", "kept", "--attach", &missing,
            ],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{}", out.stdout);
        assert!(out.stdout.contains(&missing), "{}", out.stdout);
        assert_eq!(file_text(&r, CACHE), GOAL_AND_NOW_FILE, "entry bytes");
        assert!(door.calls().is_empty(), "no door call: {:?}", door.calls());
        assert_eq!(files_of_box_k(&r), before, "no copy");
    }

    // mutation: the entry is changed before git is asked about `.hidden/`.
    #[tokio::test]
    async fn edit_attach_hidden_that_git_would_still_see_is_refused_and_writes_nothing() {
        let r = box_with_cache(GOAL_AND_NOW);
        no_global_excludes(&r);
        std::fs::write(r.path().join("docs/.gitignore"), "!.hidden/\n").unwrap();
        let before = files_of_box_k(&r);
        let (_d, src) = outside_file("scan.pdf", "secret");
        let door = FakeDoor::new(&r);
        let out = rewrite_through(
            &door,
            "edit",
            &[
                "cache", "--old", "keep me", "--new", "kept", "--attach", &src, "--hidden",
            ],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{}", out.stdout);
        assert!(out.stdout.contains("docs/.gitignore"), "{}", out.stdout);
        assert_eq!(file_text(&r, CACHE), GOAL_AND_NOW_FILE, "entry bytes");
        assert!(door.calls().is_empty(), "no door call: {:?}", door.calls());
        assert_eq!(files_of_box_k(&r), before, "no copy, no .hidden folder");
        assert!(
            !r.path().join(".gitignore").exists(),
            "root .gitignore untouched"
        );
    }

    // mutation: the destination is checked after the door changed the entry.
    #[tokio::test]
    async fn edit_whose_attach_name_holds_other_bytes_is_refused_with_the_entry_unchanged() {
        let r = box_with_cache(GOAL_AND_NOW);
        let (_d, src) = outside_file("a.pdf", "first");
        let door = FakeDoor::new(&r);
        let out = rewrite_through(&door, "edit", &["cache", "--attach", &src], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        std::fs::write(&src, "second").unwrap();
        let file = k_file("files", CACHE_KEY, "a.pdf");
        // Alone, and with a change: exit 2, the entry bytes stay, the file stays.
        for args in [
            &["cache", "--attach", src.as_str()][..],
            &[
                "cache",
                "--old",
                "keep me",
                "--new",
                "kept",
                "--attach",
                src.as_str(),
            ][..],
        ] {
            let calls = door.calls().len();
            let out = rewrite_through(&door, "edit", args, "", false).await;
            assert_eq!(out.code, 2, "{out:?}");
            assert!(out.stdout.starts_with("NOT DONE — "), "{}", out.stdout);
            assert!(out.stdout.contains("holds other bytes"), "{}", out.stdout);
            assert_eq!(file_text(&r, CACHE), GOAL_AND_NOW_FILE, "entry bytes");
            assert_eq!(door.calls().len(), calls, "no door call");
            assert_eq!(file_text(&r, &file), "first");
        }
    }

    // ---- the file contract gates a status write ----------------------------------------------

    /// The key of the entry "Case one" of the contract box.
    const CASE: &str = "2026-11-10-case-one";
    /// Its file.
    const CASE_FILE: &str = "docs/boxes/k/k/2026-11-10-case-one.md";

    /// The text of the entry [`CASE`], a finding in `status`.
    fn case_text(status: &str) -> String {
        format!(
            "---\nentry_kind: finding\ntitle: Case one\nstatus: {status}\nstatus_since: 2026-11-01\ncreated: 2026-11-01\n---\nBody.\n"
        )
    }

    /// The `hidden.sha256` of [`CASE`] with a line for each `(name, bytes)`.
    fn hash_lines(files: &[(&str, &str)]) -> String {
        let lines = files
            .iter()
            .map(|(n, b)| {
                (
                    n.to_string(),
                    crate::librarian::lifecycle::hashes::sha256_hex(b.as_bytes()),
                )
            })
            .collect();
        crate::librarian::lifecycle::hashes::render(&lines)
    }

    /// The entry [`CASE`] in `status` in the contract box `r`: it holds the hidden files `held`
    /// (`(name, bytes)`) and the hash lines of `held` and of `elsewhere`, files that are not on
    /// this clone.
    fn case_with(r: &Repo, status: &str, held: &[(&str, &str)], elsewhere: &[(&str, &str)]) {
        r.write(CASE_FILE, &case_text(status));
        for (name, bytes) in held {
            r.write(&k_file(".hidden", CASE, name), bytes);
        }
        let all: Vec<(&str, &str)> = held.iter().chain(elsewhere).copied().collect();
        if !all.is_empty() {
            r.write(&k_file("files", CASE, "hidden.sha256"), &hash_lines(&all));
        }
    }

    // mutation: give the gate of `rewrite` no planned files, or not the held ones.
    #[tokio::test]
    async fn edit_status_labelled_counts_the_files_the_entry_holds_plus_the_attach() {
        let r = contract_box_k();
        case_with(&r, "open", &[("expected.json", "{}")], &[]);
        r.write(".gitignore", ".hidden/\n");
        committed(&r);
        let door = FakeDoor::new(&r);
        // The entry holds expected.json: without input.html the status does not move.
        let out = rewrite_through(&door, "edit", &[CASE, "--status", "labelled"], "", false).await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains("input.html"), "{}", out.stdout);
        assert!(!out.stdout.contains("expected.json"), "{}", out.stdout);
        assert_eq!(file_text(&r, CASE_FILE), case_text("open"));
        assert!(door.calls().is_empty(), "no door call: {:?}", door.calls());
        let (_d, src) = outside_file("input.html", "<p>x</p>");
        let out = rewrite_through(
            &door,
            "edit",
            &[CASE, "--status", "labelled", "--attach", &src, "--hidden"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(file_text(&r, CASE_FILE).contains("status: labelled\n"));
        assert_eq!(
            file_text(&r, &k_file("files", CASE, "hidden.sha256")),
            hash_lines(&[("expected.json", "{}"), ("input.html", "<p>x</p>")])
        );
    }

    // mutation: leave `close` ungated, or gate a terminal status the contract does not list.
    #[tokio::test]
    async fn close_to_a_listed_terminal_status_is_gated() {
        let r = contract_box_k();
        case_with(&r, "open", &[], &[]);
        let door = FakeDoor::new(&r);
        let out = rewrite_through(&door, "close", &[CASE, "done"], "", false).await;
        assert_eq!(out.code, 2, "{out:?}");
        let first = out.stdout.lines().next().unwrap();
        assert!(
            first.contains(CASE) && first.contains("done"),
            "the reason names the entry and the status: {}",
            out.stdout
        );
        assert!(out.stdout.contains("input.html"), "{}", out.stdout);
        assert_eq!(file_text(&r, CASE_FILE), case_text("open"));
        assert!(door.calls().is_empty(), "no door call: {:?}", door.calls());
        // `gone` is terminal too, and the contract does not list it.
        let out = rewrite_through(&door, "close", &[CASE, "gone"], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
    }

    const NOT_ON_THIS_CLONE: &str =
        "is not on this clone: a status that claims the input is complete is set where the input is";

    // mutation: let an absent hidden file pass the gate, as `check` lets it pass.
    #[tokio::test]
    async fn a_clone_without_the_hidden_file_is_refused_with_the_not_on_this_clone_line() {
        let r = contract_box_k();
        case_with(
            &r,
            "open",
            &[],
            &[("input.html", "<p>x</p>"), ("expected.json", "{}")],
        );
        let door = FakeDoor::new(&r);
        let out = rewrite_through(&door, "edit", &[CASE, "--status", "labelled"], "", false).await;
        assert_eq!(out.code, 2, "{out:?}");
        for name in ["input.html", "expected.json"] {
            assert!(
                out.stdout
                    .lines()
                    .any(|l| l == format!("{name} {NOT_ON_THIS_CLONE}")),
                "{}",
                out.stdout
            );
        }
        assert_eq!(file_text(&r, CASE_FILE), case_text("open"));
        assert!(door.calls().is_empty(), "no door call: {:?}", door.calls());
    }

    // mutation: the gate takes a committed copy of a hidden file for a file that is not attached,
    // or names `<key>` in place of the box in the remedy.
    #[tokio::test]
    async fn a_committed_copy_of_a_hidden_file_refuses_the_status_with_its_own_line() {
        let r = contract_box_k();
        case_with(&r, "open", &[], &[]);
        r.write(&k_file("files", CASE, "expected.json"), "{}");
        let door = FakeDoor::new(&r);
        let out = rewrite_through(&door, "edit", &[CASE, "--status", "labelled"], "", false).await;
        assert_eq!(out.code, 2, "{out:?}");
        let copy = k_file("files", CASE, "expected.json");
        assert!(
            out.stdout.lines().any(|l| l
                == format!(
                    "{copy}: committed although the contract hides it; attach it with --hidden, then `git rm` it"
                )),
            "{}",
            out.stdout
        );
        assert!(
            !out.stdout.contains("expected.json: required"),
            "no false not-attached line: {}",
            out.stdout
        );
        assert!(
            out.stdout.lines().any(|l| l
                == format!(
                    "input.html: required by the readme and not attached; attach it with `codescout box k edit {CASE} --attach input.html --hidden`"
                )),
            "the remedy names the box and the entry: {}",
            out.stdout
        );
        assert_eq!(file_text(&r, CASE_FILE), case_text("open"));
    }

    // mutation: a gated refusal in a linked worktree does not name the main checkout.
    #[tokio::test]
    async fn a_gated_write_in_a_linked_worktree_names_the_main_checkout() {
        use super::super::super::door::worktree_testkit::{session_with_readme, snapshot};
        let readme = super::super::tests::contract_readme(super::super::tests::LABELLED_AND_DONE);
        let hash = hash_lines(&[("input.html", "<p>x</p>"), ("expected.json", "{}")]);
        let hash_rel = k_file("files", CASE, "hidden.sha256");
        // Case two: its hidden files were never attached, so it has no hash file.
        let two_file = CASE_FILE.replace("case-one", "case-two");
        let two_text = case_text("open").replace("Case one", "Case two");
        let s = session_with_readme(
            &readme,
            &[
                (CASE_FILE, &case_text("open")),
                (&hash_rel, &hash),
                (&two_file, &two_text),
            ],
        );
        let before = snapshot(&s.wt);
        let mut reason = String::new();
        let out = edit(
            &s.wt,
            "k",
            &strings(&[CASE, "--status", "labelled"]),
            false,
            &mut "".as_bytes(),
            &mut reason,
            &Recorder::none(),
        )
        .await
        .unwrap();
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout
                .contains(&format!("input.html {NOT_ON_THIS_CLONE}")),
            "{}",
            out.stdout
        );
        let main = crate::util::fs::to_forward_slash(&s.main);
        assert!(
            out.stdout
                .contains(&format!("codescout box --project {main} k edit")),
            "the remedy names the main checkout: {}",
            out.stdout
        );
        // Never attached: `--attach --hidden` is refused in a worktree, so the main checkout is named too.
        let out = edit(
            &s.wt,
            "k",
            &strings(&["2026-11-10-case-two", "--status", "labelled"]),
            false,
            &mut "".as_bytes(),
            &mut reason,
            &Recorder::none(),
        )
        .await
        .unwrap();
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout
                .contains("input.html: required by the readme and not attached"),
            "{}",
            out.stdout
        );
        assert!(
            out.stdout
                .contains(&format!("codescout box --project {main} k edit")),
            "the remedy names the main checkout: {}",
            out.stdout
        );
        assert_eq!(snapshot(&s.wt), before, "nothing is written");
    }

    // mutation: run the gate of `rewrite` after `prepare_hidden`, or after the change.
    #[tokio::test]
    async fn a_refused_write_leaves_the_entry_the_hash_file_and_gitignore_as_they_were() {
        let r = contract_box_k();
        // input.html changed after its hash was written: the entry breaks the contract.
        case_with(&r, "open", &[("input.html", "<p>x</p>")], &[]);
        r.write(&k_file(".hidden", CASE, "input.html"), "<p>changed</p>");
        committed(&r);
        let hash_rel = k_file("files", CASE, "hidden.sha256");
        let hash = file_text(&r, &hash_rel);
        let (_d, src) = outside_file("expected.json", "{}");
        let door = FakeDoor::new(&r);
        let out = rewrite_through(
            &door,
            "edit",
            &[CASE, "--status", "labelled", "--attach", &src, "--hidden"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.contains("input.html")
                && out.stdout.contains("changed after it was attached"),
            "{}",
            out.stdout
        );
        assert_eq!(file_text(&r, CASE_FILE), case_text("open"), "the entry");
        assert_eq!(file_text(&r, &hash_rel), hash, "the hash file");
        assert!(!r.path().join(".gitignore").exists(), "no .gitignore line");
        assert!(!r
            .path()
            .join(k_file(".hidden", CASE, "expected.json"))
            .exists());
        assert!(door.calls().is_empty(), "no door call: {:?}", door.calls());
    }

    // mutation: run `check_destinations` after the status change.
    #[tokio::test]
    async fn a_copy_that_would_fail_after_a_gated_write_is_stopped_before_the_status_moves() {
        let r = contract_box_k();
        case_with(
            &r,
            "open",
            &[("input.html", "<p>old</p>"), ("expected.json", "{}")],
            &[],
        );
        r.write(".gitignore", ".hidden/\n");
        committed(&r);
        // The gate counts the new bytes in place of the held ones; the copy would refuse them.
        let (_d, src) = outside_file("input.html", "<p>new</p>");
        let door = FakeDoor::new(&r);
        let out = rewrite_through(
            &door,
            "edit",
            &[CASE, "--status", "labelled", "--attach", &src, "--hidden"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains("holds other bytes"), "{}", out.stdout);
        assert_eq!(file_text(&r, CASE_FILE), case_text("open"));
        assert!(door.calls().is_empty(), "no door call: {:?}", door.calls());
    }

    // mutation: gate a write that keeps the status, or an archived entry.
    #[tokio::test]
    async fn a_write_that_keeps_the_status_of_a_labelled_entry_is_not_gated() {
        let r = contract_box_k();
        // Labelled before the readme gained its contract: `check` reports it, a write passes.
        case_with(&r, "labelled", &[], &[]);
        let door = FakeDoor::new(&r);
        let out = rewrite_through(&door, "edit", &[CASE, "--status", "labelled"], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        let out = rewrite_through(
            &door,
            "edit",
            &[CASE, "--old", "Body.", "--new", "Other."],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(file_text(&r, CASE_FILE).contains("status: labelled\n"));
    }

    /// The refusal of a box function: its message and its hint, as one text to look into.
    fn refusal_text(r: Result<Value>) -> String {
        let e = r.expect_err("the write is refused");
        let re = e
            .downcast_ref::<crate::error::RecoverableError>()
            .unwrap_or_else(|| panic!("a refusal, not a failure: {e:#}"));
        format!("{}\n{}", re.message, re.hint().unwrap_or_default())
    }

    /// A door that holds only a root: a write that reaches it is a failure, so a refusal at the seam
    /// is a refusal before any door call.
    struct RootOnlyDoor(std::path::PathBuf);
    #[async_trait::async_trait]
    impl crate::memory::intent::boxes::DocDoor for RootOnlyDoor {
        async fn call(&self, input: Value) -> Result<Value> {
            panic!("the door was called: {input}")
        }
        fn root(&self) -> &std::path::Path {
            &self.0
        }
    }

    // The MCP route (`memory(box=...)`) and `promote` call `box_set` and `box_close_with` with no
    // attach: they are gated at the seam, as the CLI is. mutation: remove the gate from `box_set`.
    #[tokio::test]
    async fn the_mcp_route_is_gated_like_the_cli() {
        let r = contract_box_k();
        case_with(&r, "open", &[], &[]);
        let door = FakeDoor::new(&r);
        let set = box_set(
            &door,
            "k",
            "Case one",
            None,
            &Map::new(),
            Some("labelled"),
            &[],
        )
        .await;
        let text = refusal_text(set);
        assert!(
            text.contains("input.html"),
            "the refusal names the missing file: {text}"
        );
        assert!(file_text(&r, CASE_FILE).contains("status: open\n"));
        assert!(door.calls().is_empty(), "no door call: {:?}", door.calls());
    }

    // mutation: remove the gate from `box_set`, or make it refuse after the write.
    #[tokio::test]
    async fn box_set_into_a_bound_status_without_the_file_is_refused_and_writes_nothing() {
        let r = contract_box_k();
        case_with(&r, "open", &[("expected.json", "{}")], &[]);
        let door = FakeDoor::new(&r);
        let before = file_text(&r, CASE_FILE);
        let text = refusal_text(
            box_set(
                &door,
                "k",
                "Case one",
                None,
                &Map::new(),
                Some("labelled"),
                &[],
            )
            .await,
        )
        .to_string();
        assert!(text.contains("input.html"), "{text}");
        assert!(
            text.contains(&format!("edit {CASE} --attach input.html")),
            "the remedy names the entry: {text}"
        );
        assert!(!text.contains("expected.json"), "{text}");
        assert_eq!(
            file_text(&r, CASE_FILE),
            before,
            "the entry bytes are as before"
        );
        assert!(door.calls().is_empty(), "no door call: {:?}", door.calls());
    }

    // The gate must not refuse a legal move because MCP has no `--attach`.
    // mutation: refuse every bound move on the MCP route.
    #[tokio::test]
    async fn box_set_into_a_bound_status_with_the_files_held_passes() {
        let r = contract_box_k();
        case_with(
            &r,
            "open",
            &[("input.html", "<p>x</p>"), ("expected.json", "{}")],
            &[],
        );
        let door = FakeDoor::new(&r);
        let set = box_set(
            &door,
            "k",
            "Case one",
            None,
            &Map::new(),
            Some("labelled"),
            &[],
        )
        .await;
        assert!(set.is_ok(), "{set:?}");
        assert!(file_text(&r, CASE_FILE).contains("status: labelled\n"));
    }

    // mutation: remove the gate from `box_close_with`.
    #[tokio::test]
    async fn box_close_into_a_bound_terminal_status_without_the_file_is_refused() {
        let r = contract_box_k();
        case_with(&r, "open", &[], &[]);
        let door = FakeDoor::new(&r);
        let before = file_text(&r, CASE_FILE);
        let text = refusal_text(box_close(&door, "k", "Case one", "done", "why").await);
        assert!(
            text.contains("input.html") && text.contains("done"),
            "{text}"
        );
        assert_eq!(file_text(&r, CASE_FILE), before);
        assert!(door.calls().is_empty(), "no door call: {:?}", door.calls());
        // The same close with no reason is gated the same way.
        let text = refusal_text(box_close_with(&door, "k", "Case one", "done", None, &[]).await);
        assert!(text.contains("input.html"), "{text}");
        assert_eq!(file_text(&r, CASE_FILE), before);
    }

    // mutation: gate a terminal status the contract does not list.
    #[tokio::test]
    async fn a_close_into_a_status_the_contract_does_not_bind_passes_at_the_seam() {
        let r = contract_box_k();
        case_with(&r, "open", &[], &[]);
        let door = FakeDoor::new(&r);
        let closed = box_close(&door, "k", "Case one", "gone", "not ours").await;
        assert!(closed.is_ok(), "{closed:?}");
        assert!(file_text(&r, CASE_FILE).contains("status: gone\n"));
    }

    // A write that keeps the status is `check`'s to judge; the folder is not read. The entry is
    // `labelled` with no file: the gate, if asked, would refuse.
    // mutation: ask the gate for a title change, or for a status the entry already has.
    #[tokio::test]
    async fn box_set_that_keeps_the_status_or_changes_the_title_does_not_read_the_entry_folder() {
        let r = contract_box_k();
        case_with(&r, "labelled", &[], &[]);
        let folder = r.path().join(k_file("files", CASE, ""));
        let hidden = r.path().join(k_file(".hidden", CASE, ""));
        assert!(
            !folder.exists() && !hidden.exists(),
            "the entry folder is missing"
        );
        let door = FakeDoor::new(&r);
        let set = box_set(
            &door,
            "k",
            "Case one",
            None,
            &Map::new(),
            Some("labelled"),
            &[],
        )
        .await;
        assert!(set.is_ok(), "a same-status write passes: {set:?}");
        let set = box_set(
            &door,
            "k",
            "Case one",
            Some("Case uno"),
            &Map::new(),
            None,
            &[],
        )
        .await;
        assert!(set.is_ok(), "a title-only write passes: {set:?}");
        assert!(!folder.exists() && !hidden.exists(), "no folder was made");
    }

    // The hash file lists the hidden files; this clone holds none of them.
    // mutation: let an absent hidden file pass the gate at the seam.
    #[tokio::test]
    async fn a_hash_line_whose_hidden_file_is_not_on_this_clone_refuses_with_the_clone_line() {
        let r = contract_box_k();
        case_with(
            &r,
            "open",
            &[],
            &[("input.html", "<p>x</p>"), ("expected.json", "{}")],
        );
        let door = FakeDoor::new(&r);
        let text = refusal_text(
            box_set(
                &door,
                "k",
                "Case one",
                None,
                &Map::new(),
                Some("labelled"),
                &[],
            )
            .await,
        );
        for name in ["input.html", "expected.json"] {
            assert!(
                text.lines()
                    .any(|l| l == format!("{name} {NOT_ON_THIS_CLONE}")),
                "{text}"
            );
        }
        assert_eq!(file_text(&r, CASE_FILE), case_text("open"));
    }

    // mutation: the seam names the checkout it runs in, not the main checkout.
    #[tokio::test]
    async fn box_set_in_a_linked_worktree_names_the_main_checkout() {
        use super::super::super::door::worktree_testkit::{session_with_readme, snapshot};
        let readme = super::super::tests::contract_readme(super::super::tests::LABELLED_AND_DONE);
        let hash = hash_lines(&[("input.html", "<p>x</p>"), ("expected.json", "{}")]);
        let hash_rel = k_file("files", CASE, "hidden.sha256");
        let s = session_with_readme(
            &readme,
            &[(CASE_FILE, &case_text("open")), (&hash_rel, &hash)],
        );
        let before = snapshot(&s.wt);
        let door = RootOnlyDoor(std::fs::canonicalize(&s.wt).unwrap());
        let text = refusal_text(
            box_set(
                &door,
                "k",
                "Case one",
                None,
                &Map::new(),
                Some("labelled"),
                &[],
            )
            .await,
        );
        assert!(
            text.contains(&format!("input.html {NOT_ON_THIS_CLONE}")),
            "{text}"
        );
        let main = crate::util::fs::to_forward_slash(&s.main);
        assert!(
            text.contains(&format!("codescout box --project {main} k edit")),
            "the remedy names the main checkout: {text}"
        );
        assert_eq!(snapshot(&s.wt), before, "nothing is written");
    }

    // The seam receives the `planned` list of the CLI, so the file that `--attach` supplies counts.
    // mutation: pass no planned files from `rewrite` to the seam (or ignore them there).
    #[tokio::test]
    async fn edit_status_with_the_attach_that_supplies_the_file_passes_at_the_seam() {
        let r = contract_box_k();
        case_with(&r, "open", &[("expected.json", "{}")], &[]);
        let door = FakeDoor::new(&r);
        let supplied = || {
            vec![PlannedFile {
                name: "input.html".to_string(),
                hidden: true,
                bytes: b"<p>x</p>".to_vec(),
            }]
        };
        let none = box_set(
            &door,
            "k",
            "Case one",
            None,
            &Map::new(),
            Some("labelled"),
            &[],
        )
        .await;
        assert!(none.is_err(), "without the attach it is refused: {none:?}");
        let set = box_set(
            &door,
            "k",
            "Case one",
            None,
            &Map::new(),
            Some("labelled"),
            &supplied(),
        )
        .await;
        assert!(set.is_ok(), "{set:?}");
        let closed = box_close_with(&door, "k", "Case one", "done", None, &supplied()).await;
        assert!(closed.is_ok(), "{closed:?}");
        // End to end: the CLI route, whose early gate and seam get the same list.
        let r = contract_box_k();
        case_with(&r, "open", &[("expected.json", "{}")], &[]);
        r.write(".gitignore", ".hidden/\n");
        committed(&r);
        let (_d, src) = outside_file("input.html", "<p>x</p>");
        let door = FakeDoor::new(&r);
        let out = rewrite_through(
            &door,
            "edit",
            &[CASE, "--status", "labelled", "--attach", &src, "--hidden"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(file_text(&r, CASE_FILE).contains("status: labelled\n"));
    }

    // mutation: skip the ignore check of the hash file of a hidden attach in edit.
    #[tokio::test]
    async fn edit_attach_hidden_whose_hash_file_git_ignores_is_refused_and_copies_nothing() {
        let r = box_with_cache(GOAL_AND_NOW);
        scan_contract(&r, false);
        committed(&r);
        no_global_excludes(&r);
        std::fs::write(r.path().join(".gitignore"), "*.sha256\n").unwrap();
        let before = files_of_box_k(&r);
        let (_d, src) = outside_file("scan.pdf", "secret");
        let door = FakeDoor::new(&r);
        let out = rewrite_through(
            &door,
            "edit",
            &["cache", "--attach", &src, "--hidden"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{}", out.stdout);
        assert!(
            out.stdout.contains("hidden.sha256") && out.stdout.contains(".gitignore:1:*.sha256"),
            "{}",
            out.stdout
        );
        assert_eq!(files_of_box_k(&r), before, "no copy");
        // Refused before `.gitignore` changes: `.hidden/` is not added.
        assert_eq!(file_text(&r, ".gitignore"), "*.sha256\n");
        assert!(
            !out.stdout.contains("added the line .hidden/"),
            "{}",
            out.stdout
        );
        assert!(door.calls().is_empty(), "no door call: {:?}", door.calls());
    }

    // mutation: skip the ignore check of the committed destination in edit.
    #[tokio::test]
    async fn edit_with_an_attach_that_git_ignores_is_refused_and_writes_nothing() {
        let r = box_with_cache(GOAL_AND_NOW);
        no_global_excludes(&r);
        std::fs::write(r.path().join(".gitignore"), "*.log\n").unwrap();
        let before = files_of_box_k(&r);
        let (_d, src) = outside_file("run.log", "log");
        let door = FakeDoor::new(&r);
        for args in [
            &["cache", "--attach", src.as_str()][..],
            &[
                "cache",
                "--old",
                "keep me",
                "--new",
                "kept",
                "--attach",
                src.as_str(),
            ][..],
        ] {
            let out = rewrite_through(&door, "edit", args, "", false).await;
            assert_eq!(out.code, 2, "{out:?}");
            assert!(out.stdout.starts_with("NOT DONE — "), "{}", out.stdout);
            assert!(
                out.stdout.contains(".gitignore:1:*.log") && out.stdout.contains("--hidden"),
                "{}",
                out.stdout
            );
            assert_eq!(file_text(&r, CACHE), GOAL_AND_NOW_FILE, "entry bytes");
            assert!(door.calls().is_empty(), "no door call: {:?}", door.calls());
            assert_eq!(files_of_box_k(&r), before, "no copy");
        }
        // Kept local, the same file is attached.
        let out = rewrite_through(
            &door,
            "edit",
            &["cache", "--attach", &src, "--hidden"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(r
            .path()
            .join(k_file(".hidden", CACHE_KEY, "run.log"))
            .is_file());
    }

    // mutation: count a `!` row of `git check-ignore -v` as an ignoring rule.
    #[tokio::test]
    async fn edit_attaches_a_file_a_negated_rule_unignores_and_refuses_the_ignored_one() {
        let r = box_with_cache(GOAL_AND_NOW);
        no_global_excludes(&r);
        std::fs::write(r.path().join(".gitignore"), "*.log\n!keep.log\n").unwrap();
        let door = FakeDoor::new(&r);
        let (_d, keep) = outside_file("keep.log", "log");
        let out = rewrite_through(&door, "edit", &["cache", "--attach", &keep], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(r
            .path()
            .join(k_file("files", CACHE_KEY, "keep.log"))
            .is_file());
        let (_e, other) = outside_file("other.log", "log");
        let out = rewrite_through(&door, "edit", &["cache", "--attach", &other], "", false).await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.contains("other.log") && out.stdout.contains(".gitignore:1:*.log"),
            "{}",
            out.stdout
        );
    }

    // mutation: a copy that fails after the change says nothing, or exits 0.
    #[cfg(unix)]
    #[tokio::test]
    async fn edit_whose_copy_fails_on_io_after_the_change_says_the_entry_is_changed_and_exits_1() {
        use std::os::unix::fs::PermissionsExt;
        // Root ignores file modes, so the write would succeed.
        if unsafe { libc::geteuid() } == 0 {
            return;
        }
        let r = box_with_cache(GOAL_AND_NOW);
        let files = r.path().join("docs/boxes/k/k/files");
        std::fs::create_dir_all(&files).unwrap();
        std::fs::set_permissions(&files, std::fs::Permissions::from_mode(0o555)).unwrap();
        let can_write = std::fs::create_dir(files.join("probe")).is_ok();
        let (_d, src) = outside_file("a.pdf", "A");
        let door = FakeDoor::new(&r);
        let out = rewrite_through(
            &door,
            "edit",
            &[
                "cache", "--old", "keep me", "--new", "kept", "--attach", &src,
            ],
            "",
            false,
        )
        .await;
        std::fs::set_permissions(&files, std::fs::Permissions::from_mode(0o755)).unwrap();
        if can_write {
            return; // a user that ignores permissions (root): no I/O failure to make
        }
        assert_eq!(out.code, 1, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{}", out.stdout);
        assert!(
            out.stdout
                .contains(&format!("the entry {CACHE_KEY} is changed")),
            "{}",
            out.stdout
        );
        assert!(file_text(&r, CACHE).contains("kept"));
    }

    // mutation: `--attach` followed by a flag takes the flag as its path.
    #[tokio::test]
    async fn an_attach_whose_value_is_the_next_flag_has_no_value_and_the_flag_is_read() {
        let mut notes = Vec::new();
        let a = rewrite_flags(
            RewriteVerb::Now,
            &strings(&["cache", "--attach", "--text", "body", "-"]),
            &mut notes,
        )
        .unwrap();
        assert_eq!(a.texts.len(), 1, "the --text is read: {a:?}");
        assert_eq!(notes, vec![no_value_note("--attach")]);
        let mut notes = Vec::new();
        let a = rewrite_flags(
            RewriteVerb::Edit,
            &strings(&["cache", "--attach", "--old", "a", "--new", "b"]),
            &mut notes,
        )
        .unwrap();
        assert!(a.attach.is_empty());
        assert_eq!(
            (a.old.as_deref(), a.new.as_deref()),
            (Some("a"), Some("b")),
            "{a:?}"
        );
        assert_eq!(notes, vec![no_value_note("--attach")]);
    }

    // mutation: `edit --attach=F` is refused as a flag `edit` does not have.
    #[tokio::test]
    async fn edit_attach_written_with_an_equals_sign_is_the_path() {
        let mut notes = Vec::new();
        let a = rewrite_flags(
            RewriteVerb::Edit,
            &strings(&["cache", "--attach=a.pdf", "--hidden"]),
            &mut notes,
        )
        .unwrap();
        assert_eq!(a.attach, ["a.pdf"], "{notes:?}");
        assert!(a.hidden);
        assert!(notes.is_empty(), "{notes:?}");
    }

    // mutation: an edit whose copy failed after another was copied exits 2, "nothing written".
    #[test]
    fn an_attach_alone_that_fails_after_a_copy_exits_1_and_one_that_copied_nothing_exits_2() {
        let out = || Outcome {
            code: 0,
            stdout: format!("{CACHE_KEY}\n"),
        };
        let step = |wrote: bool| AttachStep {
            attached: Vec::new(),
            gitignore: false,
            gitignore_dirty: false,
            failed: Some(Refusal::new(
                "cannot copy b.pdf: denied (copied before it: a.pdf)",
            )),
            wrote,
        };
        let after = with_files(
            out(),
            false,
            &step(true),
            "k",
            CACHE_KEY,
            CACHE,
            false,
            true,
            &no_guard(),
        );
        assert_eq!(after.code, 1, "{after:?}");
        assert!(
            after.stdout.contains("copied before it: a.pdf"),
            "{after:?}"
        );
        let before = with_files(
            out(),
            false,
            &step(false),
            "k",
            CACHE_KEY,
            CACHE,
            false,
            true,
            &no_guard(),
        );
        assert_eq!(before.code, 2, "{before:?}");
    }

    // mutation: `--attach` alone reads stdin without `-`, or `--attach ... -` ignores JSON on stdin.
    #[tokio::test]
    async fn edit_with_attach_reads_the_json_on_stdin_only_with_a_dash() {
        let r = box_with_cache(GOAL_AND_NOW);
        let (_d, src) = outside_file("a.pdf", "A");
        let door = FakeDoor::new(&r);
        // With `-`: reads the JSON change on stdin and attaches the file atomically.
        let out = rewrite_through(
            &door,
            "edit",
            &["cache", "--attach", &src, "-"],
            "{\"old\": \"keep me\", \"new\": \"via stdin\"}\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(file_text(&r, CACHE).contains("via stdin"));
        assert!(r.path().join(k_file("files", CACHE_KEY, "a.pdf")).is_file());
        // With `-` and non-JSON on stdin: refused.
        let out = rewrite_through(
            &door,
            "edit",
            &["cache", "--attach", &src, "-"],
            "not json",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");

        // Without `-`: stdin is left unread (even if JSON or non-JSON waits there), and the entry
        // stays byte-identical while the file is attached.
        for stdin in [
            "{\"old\": \"keep me\", \"new\": \"via stdin\"}\n",
            "not json\n",
            "  \n",
        ] {
            let r = box_with_cache(GOAL_AND_NOW);
            let door = FakeDoor::new(&r);
            let out =
                rewrite_through(&door, "edit", &["cache", "--attach", &src], stdin, false).await;
            assert_eq!(out.code, 0, "{stdin:?}: {out:?}");
            assert_eq!(file_text(&r, CACHE), GOAL_AND_NOW_FILE, "{stdin:?}");
            assert!(r.path().join(k_file("files", CACHE_KEY, "a.pdf")).is_file());
        }
    }

    // A lone `-` after the entry is stdin, as in the whole box CLI: when nothing else gives the
    // change, the JSON object is read from there, and the note says so instead of "ignored -".
    // docs/boxes/quality/frictions/2026-12-18-box-edit-with-an-old-new-json-object-on-stdin-applies-the.md
    #[tokio::test]
    async fn edit_with_a_lone_dash_reads_the_json_on_stdin_and_says_so() {
        let r = box_with_cache(GOAL_AND_NOW);
        let door = FakeDoor::new(&r);
        let out = rewrite_through(
            &door,
            "edit",
            &["cache", "-"],
            "{\"old\": \"keep me\", \"new\": \"via stdin\"}\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(file_text(&r, CACHE).contains("via stdin"));
        let notes_of = |args: &[&str]| {
            let mut notes = Vec::new();
            rewrite_flags(RewriteVerb::Edit, &strings(args), &mut notes).unwrap();
            notes
        };
        assert_eq!(
            notes_of(&["cache", "-"]),
            ["read `-` as the JSON object on stdin"]
        );
        // A JSON argument is the input already: a `-` beside it is a second one.
        let refused = rewrite_flags(
            RewriteVerb::Edit,
            &strings(&["cache", "{\"title\": \"T\"}", "-"]),
            &mut Vec::new(),
        )
        .unwrap_err();
        assert!(refused.starts_with("duplicate JSON input"), "{refused}");
    }

    /// The title, the status, the tags (`+` added, `-` removed) and the body change of `change`.
    fn parts(change: &Change) -> (Option<&str>, Option<&str>, Vec<String>, Option<BodyChange>) {
        match change {
            Change::Set {
                title,
                status,
                tag_add,
                tag_remove,
                body,
                ..
            } => (
                title.as_deref(),
                status.as_deref(),
                tag_add
                    .iter()
                    .map(|t| format!("+{t}"))
                    .chain(tag_remove.iter().map(|t| format!("-{t}")))
                    .collect(),
                body.clone(),
            ),
            Change::Edit { edits } => (
                None,
                None,
                Vec::new(),
                Some(BodyChange::Pairs(edits.clone())),
            ),
            Change::ReplaceBody { body } => (
                None,
                None,
                Vec::new(),
                Some(BodyChange::Whole(body.clone())),
            ),
            other => panic!("{other:?}"),
        }
    }

    // mutation: a `-` next to a flag is ignored, or the JSON on stdin replaces the flags.
    #[test]
    fn edit_with_a_lone_dash_merges_the_json_on_stdin_with_each_flag() {
        let r = box_with_cache(GOAL_AND_NOW);
        let (_d, src) = outside_file("a.pdf", "A");
        let parse = |args: &[&str], stdin: &str| {
            rewrite_args(
                r.path(),
                "k",
                RewriteVerb::Edit,
                &strings(args),
                &mut stdin.as_bytes(),
                &mut Vec::new(),
            )
            .unwrap_or_else(|e| panic!("{args:?} {stdin}: {e:?}"))
        };
        let pairs = || Some(BodyChange::Pairs(vec![("a".to_string(), "b".to_string())]));
        let whole = || Some(BodyChange::Whole("w".to_string()));
        let tags = |t: &[&str]| strings(t);
        const PAIR: &str = r#"{"old": "a", "new": "b"}"#;
        const BODY: &str = r#"{"body": "w"}"#;

        let rw = parse(&["cache", "-", "--title", "T"], BODY);
        assert_eq!(
            parts(&rw.change.unwrap()),
            (Some("T"), None, tags(&[]), whole())
        );
        let rw = parse(&["cache", "--status", "zombie", "-"], PAIR);
        assert_eq!(
            parts(&rw.change.unwrap()),
            (None, Some("zombie"), tags(&[]), pairs())
        );
        let rw = parse(
            &["cache", "--old", "a", "--new", "b", "-"],
            r#"{"title": "T"}"#,
        );
        assert_eq!(
            parts(&rw.change.unwrap()),
            (Some("T"), None, tags(&[]), pairs())
        );
        let rw = parse(&["cache", "--tag", "x", "-"], r#"{"title": "T"}"#);
        assert_eq!(
            parts(&rw.change.unwrap()),
            (Some("T"), None, tags(&["+x"]), None)
        );
        let rw = parse(&["cache", "--untag", "x", "-"], BODY);
        assert_eq!(
            parts(&rw.change.unwrap()),
            (None, None, tags(&["-x"]), whole())
        );
        let rw = parse(&["cache", "--distinct-from", "o", "-"], PAIR);
        assert_eq!(rw.distinct_from, ["o"]);
        assert_eq!(parts(&rw.change.unwrap()), (None, None, tags(&[]), pairs()));
        let rw = parse(&["cache", "--force", "-"], r#"{"status": "zombie"}"#);
        assert!(rw.force);
        assert_eq!(
            parts(&rw.change.unwrap()),
            (None, Some("zombie"), tags(&[]), None)
        );
        let rw = parse(&["cache", "--attach", &src, "-"], PAIR);
        assert_eq!(rw.attach.len(), 1);
        assert_eq!(parts(&rw.change.unwrap()), (None, None, tags(&[]), pairs()));
    }

    // mutation: a `-` next to a flag lets a key be given twice, takes an empty stdin for the flags
    // alone, or drops a refusal of the change it merges.
    #[test]
    fn edit_with_a_lone_dash_refuses_what_it_cannot_merge() {
        let r = box_with_cache(GOAL_AND_NOW);
        let (_d, src) = outside_file("a.pdf", "A");
        for (args, stdin, words) in [
            (
                &["cache", "--title", "T", "-"][..],
                r#"{"title": "U"}"#,
                "both give the title",
            ),
            (
                &["cache", "--status", "open", "-"],
                r#"{"status": "open"}"#,
                "give it once",
            ),
            (
                &["cache", "--old", "a", "--new", "b", "-"],
                r#"{"old": "c", "new": "d"}"#,
                "give it once",
            ),
            (&["cache", "-"], "", "stdin is empty"),
            (&["cache", "--title", "T", "-"], "", "stdin is empty"),
            (&["cache", "--tag", "x", "-"], "  \n", "stdin is empty"),
            (&["cache", "--attach", &src, "-"], "", "stdin is empty"),
            (&["cache", "--attach", &src, "-"], "not json", "not JSON"),
            (&["cache", "--attach", &src, "-"], "{}", "holds no change"),
            (
                &["cache", "--attach", &src, "-"],
                r#"{"force": true}"#,
                "holds no change",
            ),
            (&["cache", "--title", "T", "-"], "not json", "not JSON"),
            (&["cache", "--tag", "x", "-"], "{}", "holds no change"),
            (
                &["cache", "--tag", "x", "-"],
                r#"{"force": true}"#,
                "holds no change",
            ),
            (
                &["cache", "--text", "body", "-", "-"],
                "x",
                "both read stdin",
            ),
            (
                &["cache", "--rel", "relates_to=o", "-"],
                r#"{"body": "w"}"#,
                "cannot be combined with `body`",
            ),
            (
                &["cache", "--tag", "x", "-"],
                r#"{"tags": ["a"]}"#,
                "`tags` is not a key",
            ),
            (
                &["cache", "{\"title\": \"T\"}", "-"],
                "{}",
                "duplicate JSON input",
            ),
            (&["cache", "-", "-"], "{}", "duplicate JSON input"),
        ] {
            let err = rewrite_args(
                r.path(),
                "k",
                RewriteVerb::Edit,
                &strings(args),
                &mut stdin.as_bytes(),
                &mut Vec::new(),
            )
            .err()
            .unwrap_or_else(|| panic!("{args:?} {stdin:?}: not refused"));
            assert!(err.reason.contains(words), "{args:?} {stdin:?}: {err:?}");
        }
    }

    // `now` replaces the whole section. A shorter text than the one it replaces may delete recorded
    // history, so the answer says what it removed and where to see it.
    // docs/boxes/quality/frictions/2026-12-18-box-now-replaces-a-now-section-of-several-paragraphs-with-no.md
    #[tokio::test]
    async fn now_that_replaces_a_longer_section_says_what_it_removed() {
        const HISTORY: &str = "## Goal\n\nkeep me\n\n## Now\n\nreplayed on day one, commit abc\n\nreplayed on day two, commit def\n";
        let r = box_with_cache(HISTORY);
        let door = FakeDoor::new(&r);
        let out = rewrite_through(&door, "now", &["cache", "short"], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout.contains(&format!(
                "note: replaced a Now section of 2 paragraphs (64 bytes) with 5 bytes; `now` replaces the whole section, and `git diff -- {CACHE}` shows what it removed"
            )),
            "{out:?}"
        );
        // Under `--json` the note is a field of the object.
        let r = box_with_cache(HISTORY);
        let door = FakeDoor::new(&r);
        let out = rewrite_through(&door, "now", &["cache", "short"], "", true).await;
        let v: Value = serde_json::from_str(out.stdout.trim()).unwrap();
        assert!(
            v["notes"][0]
                .as_str()
                .unwrap()
                .starts_with("replaced a Now section of 2 paragraphs"),
            "{v}"
        );
        // The nouns agree with the numbers: one paragraph, one byte.
        let r = box_with_cache(GOAL_AND_NOW);
        let door = FakeDoor::new(&r);
        let out = rewrite_through(&door, "now", &["cache", "x"], "", false).await;
        assert!(
            out.stdout
                .contains("note: replaced a Now section of 1 paragraph (9 bytes) with 1 byte; "),
            "{out:?}"
        );
        // A text as long as the old one or longer, and a section that did not exist: no note.
        for (body, text) in [
            (
                HISTORY,
                "a new state that is longer than the two paragraphs of history it replaces",
            ),
            ("## Goal\n\nkeep me\n", "short"),
        ] {
            let r = box_with_cache(body);
            let door = FakeDoor::new(&r);
            let out = rewrite_through(&door, "now", &["cache", text], "", false).await;
            assert_eq!(out.code, 0, "{out:?}");
            assert!(!out.stdout.contains("note: replaced"), "{text}: {out:?}");
        }
    }

    // `--text FIELD SOURCE` reads SOURCE as a file. A text given there inline is a path that does
    // not exist: the refusal names the flag that takes the text inline.
    // docs/boxes/quality/frictions/2026-12-18-box-edit-a-body-fix-needs-text-old-and-text-new-each-a-file.md
    #[tokio::test]
    async fn a_text_given_inline_to_text_is_refused_naming_the_inline_flag() {
        let r = box_with_cache(GOAL_AND_NOW);
        let door = FakeDoor::new(&r);
        let out = rewrite_through(
            &door,
            "edit",
            &[
                "cache", "--text", "old", "keep me", "--text", "new", "via text",
            ],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout
                .contains("cannot read the `--text` source `keep me`"),
            "{out:?}"
        );
        assert!(
            out.stdout
                .contains("to give the old inline, pass `--old <text>`"),
            "{out:?}"
        );
        assert_eq!(file_text(&r, CACHE), GOAL_AND_NOW_FILE);
        // `close`: the reason is given inline as the words after the status.
        let out = rewrite_through(
            &door,
            "close",
            &["cache", "done", "--text", "reason", "no longer needed"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout
                .contains("to give the reason inline, write it as the words after the status"),
            "{out:?}"
        );
        assert_eq!(file_text(&r, CACHE), GOAL_AND_NOW_FILE);
    }

    // mutation: `prepare_hidden` runs before entry validation, so a refused edit dirties `.gitignore`.
    #[tokio::test]
    async fn a_refused_edit_with_attach_hidden_leaves_gitignore_and_hidden_folder_untouched() {
        let r = box_with_cache(GOAL_AND_NOW);
        no_global_excludes(&r);
        let before = files_of_box_k(&r);
        let (_d, src) = outside_file("s.pdf", "S");
        let door = FakeDoor::new(&r);

        // 1. Body `--old` miss alongside `--title` and `--attach F --hidden`.
        let out = rewrite_through(
            &door,
            "edit",
            &[
                "cache", "--title", "T2", "--old", "NOTTHERE", "--new", "X", "--attach", &src,
                "--hidden",
            ],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            !r.path().join(".gitignore").exists(),
            "no .gitignore created"
        );
        assert!(!out.stdout.contains(".gitignore"), "{}", out.stdout);
        assert_eq!(file_text(&r, CACHE), GOAL_AND_NOW_FILE);
        assert_eq!(files_of_box_k(&r), before);

        // 2. Undeclared field, `--old` miss, and bad status via the real LibrarianDoor on a main
        //    checkout alongside `--attach F --hidden`, with an existing `.gitignore` that does not
        //    ignore `.hidden/`: `.gitignore` stays byte-identical and no `.hidden/` folder appears.
        let readme = working_readme("");
        let lock = finding("Lock wait", "open", "main body\n");
        let (_tmp, root) = crate::librarian::derived::testkit::opted_in(&[
            ("docs/boxes/k/k/readme.md", readme.as_str()),
            ("docs/boxes/k/k/2026-11-05-lock-wait.md", lock.as_str()),
        ]);
        let cfg = std::process::Command::new("git")
            .args([
                "-C",
                root.to_str().unwrap(),
                "config",
                "core.excludesFile",
                "/dev/null",
            ])
            .status()
            .unwrap();
        assert!(cfg.success());
        let ignore_before = std::fs::read_to_string(root.join(".gitignore"))
            .unwrap_or_default()
            .lines()
            .filter(|l| l.trim() != ".hidden/")
            .map(|l| format!("{l}\n"))
            .collect::<String>();
        std::fs::write(root.join(".gitignore"), &ignore_before).unwrap();
        let project = crate::librarian::current_project::resolve(
            &root,
            &crate::librarian::workspace::WorkspaceConfig::default(),
        )
        .unwrap();
        let ctx = crate::librarian::tools::TestToolContextBuilder::new()
            .with_root(crate::librarian::workspace::Root {
                name: "r".into(),
                path: root.clone(),
            })
            .with_current_project(std::sync::Arc::new(project))
            .build();
        let door = LibrarianDoor::new(&ctx).unwrap();
        for (args, words) in [
            (
                &[
                    "lock",
                    r#"{"fields": {"undeclared_xyz": "v"}}"#,
                    "--attach",
                    &src,
                    "--hidden",
                ][..],
                "undeclared_xyz",
            ),
            (
                &[
                    "lock", "--title", "T2", "--old", "ABSENT", "--new", "x", "--attach", &src,
                    "--hidden",
                ],
                "`old_string` was not found",
            ),
            (
                &["lock", "--status", "nope", "--attach", &src, "--hidden"],
                "`nope` is not a status",
            ),
        ] {
            assert_edit_refused_unchanged(&door, args, "", words).await;
            assert_eq!(
                std::fs::read_to_string(root.join(".gitignore")).unwrap(),
                ignore_before
            );
            assert!(!root.join("docs/boxes/k/k/.hidden").exists());
        }
    }

    // mutation: heuristic override check misses `!*` or falsely blocks `!.hidden-example/` / `!.hidden/keep`.
    #[tokio::test]
    async fn edit_attach_hidden_handles_wildcard_override_and_harmless_negations() {
        let (_d, src) = outside_file("scan.pdf", "secret");

        // 1. `docs/.gitignore` with `!*`: refused BEFORE entry write (both with change and attach-only),
        //    leaving entry, root `.gitignore`, and `.hidden/` untouched.
        for args in [
            &[
                "cache", "--old", "keep me", "--new", "kept", "--attach", &src, "--hidden",
            ][..],
            &["cache", "--attach", &src, "--hidden"],
        ] {
            let r = box_with_cache(GOAL_AND_NOW);
            no_global_excludes(&r);
            std::fs::write(r.path().join("docs/.gitignore"), "!*\n").unwrap();
            let before = files_of_box_k(&r);
            let door = FakeDoor::new(&r);
            let out = rewrite_through(&door, "edit", args, "", false).await;
            assert_eq!(out.code, 2, "{args:?}: {out:?}");
            assert!(out.stdout.contains("docs/.gitignore"), "{args:?}: {out:?}");
            assert_eq!(file_text(&r, CACHE), GOAL_AND_NOW_FILE, "{args:?}");
            assert!(door.calls().is_empty(), "{args:?}: {:?}", door.calls());
            assert_eq!(files_of_box_k(&r), before, "{args:?}");
            assert!(!r.path().join(".gitignore").exists(), "{args:?}");
        }

        // 2. Harmless negations `!.hidden-example/` and `!.hidden/keep`: allowed and succeed cleanly.
        for pattern in ["!.hidden-example/\n", "!.hidden/keep\n"] {
            let r = box_with_cache(GOAL_AND_NOW);
            no_global_excludes(&r);
            std::fs::write(r.path().join("docs/.gitignore"), pattern).unwrap();
            let door = FakeDoor::new(&r);
            let out = rewrite_through(
                &door,
                "edit",
                &[
                    "cache", "--old", "keep me", "--new", "kept", "--attach", &src, "--hidden",
                ],
                "",
                false,
            )
            .await;
            assert_eq!(out.code, 0, "{pattern:?}: {out:?}");
            assert!(file_text(&r, CACHE).contains("kept"), "{pattern:?}");
            assert_eq!(file_text(&r, ".gitignore"), ".hidden/\n", "{pattern:?}");
            assert!(
                r.path()
                    .join(k_file(".hidden", CACHE_KEY, "scan.pdf"))
                    .is_file(),
                "{pattern:?}"
            );
        }
    }

    // mutation: post-write `prepare_hidden` failure says `nothing is filed` or drops `.gitignore` tracking.
    #[tokio::test]
    async fn edit_attach_hidden_post_write_prepare_hidden_failure_tracks_gitignore_and_words_cleanly(
    ) {
        /// Runs the inner `FakeDoor` write, then introduces `docs/.gitignore = !.hidden/` so the
        /// post-write `prepare_hidden_after_write` fails after appending `.hidden/` to `.gitignore`.
        struct SabotageAfterWriteDoor {
            inner: FakeDoor,
        }
        #[async_trait::async_trait]
        impl DocDoor for SabotageAfterWriteDoor {
            fn root(&self) -> &Path {
                self.inner.root()
            }
            async fn call(&self, input: Value) -> Result<Value> {
                let res = self.inner.call(input).await?;
                std::fs::write(self.inner.root().join("docs/.gitignore"), "!.hidden/\n")?;
                Ok(res)
            }
        }

        let (_d, src) = outside_file("scan.pdf", "secret");
        for json in [false, true] {
            let r = box_with_cache(GOAL_AND_NOW);
            no_global_excludes(&r);
            let door = SabotageAfterWriteDoor {
                inner: FakeDoor::new(&r),
            };
            let rec = Recorder::none();
            let mut notes = Vec::new();
            let rw = rewrite_args(
                r.path(),
                "k",
                RewriteVerb::Edit,
                &strings(&[
                    "cache", "--old", "keep me", "--new", "kept", "--attach", &src, "--hidden",
                ]),
                &mut std::io::empty(),
                &mut Vec::new(),
            )
            .unwrap();
            let out = rewrite(&door, "k", &rw, json, &rec, &mut notes).await;
            assert_eq!(out.code, 1, "json={json}: {out:?}");
            assert!(file_text(&r, CACHE).contains("kept"), "entry was changed");
            assert_eq!(file_text(&r, ".gitignore"), ".hidden/\n");
            assert!(
                rec.written_paths().contains(&".gitignore".to_string()),
                "written_paths must record .gitignore: {:?}",
                rec.written_paths()
            );
            assert!(
                !out.stdout.contains("nothing is filed"),
                "must not contradict the entry write: {}",
                out.stdout
            );
            assert!(
                out.stdout.contains("no hidden file is copied"),
                "{}",
                out.stdout
            );
            if json {
                let v: Value = serde_json::from_str(out.stdout.trim()).unwrap();
                assert_eq!(v["done"], false, "{v}");
                assert!(
                    v["not_done"]
                        .as_str()
                        .unwrap()
                        .contains("is changed (docs/boxes/k/k/"),
                    "{v}"
                );
                assert_eq!(v["gitignore"]["path"], ".gitignore", "{v}");
                assert!(
                    v["gitignore"]["commit"]
                        .as_str()
                        .unwrap()
                        .contains("git add -- .gitignore"),
                    "{v}"
                );
            } else {
                assert!(
                    out.stdout.contains(
                        "is changed (docs/boxes/k/k/2026-11-05-cache-policy.md) without its files:"
                    ),
                    "{}",
                    out.stdout
                );
                assert!(
                    out.stdout.contains("added the line .hidden/ to .gitignore"),
                    "{}",
                    out.stdout
                );
                assert!(
                    out.stdout.contains(
                        "git add -- .gitignore && git commit -m 'docs(trackers): k: ignore .hidden/' -- .gitignore"
                    ),
                    "{}",
                    out.stdout
                );
            }
        }
    }

    #[test]
    fn tags_after_removes_then_adds_without_repeats_and_is_none_without_a_flag() {
        let s = |v: &[&str]| v.iter().map(|t| t.to_string()).collect::<Vec<_>>();
        assert_eq!(tags_after(&s(&["a", "b"]), &[], &[]), None);
        assert_eq!(
            tags_after(&s(&["a", "b"]), &s(&["b", "c"]), &s(&["a"])),
            Some(s(&["b", "c"]))
        );
        assert_eq!(
            tags_after(&[], &s(&["x", "x"]), &s(&["zz"])),
            Some(s(&["x"]))
        );
    }

    // `edit --tag T --untag U` changes the tags in the one update that `edit` makes, reads no stdin,
    // and takes a body change in the same update. mutation: the flags are read and dropped.
    #[tokio::test]
    async fn edit_tag_and_untag_send_the_whole_tag_list_in_one_update() {
        let r = box_with_cache(GOAL_AND_NOW);
        let door = FakeDoor::new(&r);
        let out = rewrite_through(
            &door,
            "edit",
            &[
                "cache",
                "--tag",
                "retrieval",
                "--tag=ignored",
                "--untag",
                "none",
            ],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        let updates: Vec<Value> = door
            .calls()
            .into_iter()
            .filter(|c| c["action"] == "update")
            .collect();
        assert_eq!(updates.len(), 1, "{updates:?}");
        assert_eq!(
            updates[0]["patch"]["tags"],
            json!(["retrieval", "ignored"]),
            "{updates:?}"
        );
        let out = rewrite_through(
            &door,
            "edit",
            &["cache", "--old", "keep me", "--new", "kept", "--tag", "t"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        let updates: Vec<Value> = door
            .calls()
            .into_iter()
            .filter(|c| c["action"] == "update")
            .collect();
        assert_eq!(updates.len(), 2, "one for each call: {updates:?}");
        assert!(
            updates[1]["patch"]["body"].is_string() && updates[1]["patch"]["tags"].is_array(),
            "one update holds both: {updates:?}"
        );
    }

    /// The readme of the box `k` with a status alias map: `working` is open, `fixed` and `shipped`
    /// are terminal; `done` and `finished` are aliases of terminal statuses, `going` of an open one.
    const ALIAS_README: &str = "---\nkind: collection\ntitle: k\nlifetime: ledger\nentry_kinds: [finding, decision]\nstatuses: {open: open, working: open, fixed: terminal, shipped: terminal}\nstatus_aliases: {done: fixed, going: working, finished: shipped}\ninitial_status: open\n---\nThe readme body.\n";

    /// A checkout of the box `k` over `readme` with the entry `lock-wait` (status `open`).
    fn lock_wait_with(readme: &str) -> super::super::super::door::worktree_testkit::Session {
        use super::super::super::door::worktree_testkit::{
            session_with_readme, LOCK_WAIT, LOCK_WAIT_TEXT,
        };
        session_with_readme(readme, &[(LOCK_WAIT, LOCK_WAIT_TEXT)])
    }

    fn alias_note(alias: &str, target: &str) -> String {
        format!("read the status `{alias}` as `{target}` (an alias box `k` declares)")
    }

    /// `verb` with `args` in both modes over a fresh [`ALIAS_README`] checkout: each leg is exit 0,
    /// `done`, the one note, and the entry holding `status`.
    async fn assert_alias_read(verb: RewriteVerb, args: &[&str], alias: &str, target: &str) {
        let note = alias_note(alias, target);
        for json in [false, true] {
            let s = lock_wait_with(ALIAS_README);
            let door = LibrarianDoor::new(&s.ctx).unwrap();
            let out = noted_through(&door, verb, args, "", json).await;
            assert_eq!(out.code, 0, "{args:?} {json}: {out:?}");
            let text = lock_wait_text(&door);
            assert!(
                text.contains(&format!("\nstatus: {target}\n")),
                "{args:?} {json}: {text}"
            );
            if json {
                let v: Value = serde_json::from_str(&out.stdout).unwrap();
                assert_eq!(v["done"], true, "{args:?}: {v}");
                assert_eq!(v["notes"], json!([note]), "{args:?}: {v}");
            } else {
                assert_eq!(
                    note_lines(&out),
                    [format!("note: {note}")],
                    "{args:?}: {out:?}"
                );
            }
        }
    }

    #[tokio::test]
    async fn close_reads_a_declared_alias_as_its_status() {
        assert_alias_read(RewriteVerb::Close, &["lock", "done"], "done", "fixed").await;
    }

    #[tokio::test]
    async fn edit_status_reads_a_declared_alias() {
        assert_alias_read(
            RewriteVerb::Edit,
            &["lock", "--status", "going"],
            "going",
            "working",
        )
        .await;
    }

    #[tokio::test]
    async fn close_and_edit_read_an_alias_given_as_the_json_status() {
        assert_alias_read(
            RewriteVerb::Close,
            &["lock", r#"{"status": "done"}"#],
            "done",
            "fixed",
        )
        .await;
        assert_alias_read(
            RewriteVerb::Edit,
            &["lock", r#"{"status": "going"}"#],
            "going",
            "working",
        )
        .await;
    }

    #[tokio::test]
    async fn close_with_no_alias_map_still_refuses_and_lists_the_statuses() {
        use super::super::super::door::worktree_testkit::snapshot;
        // `finished` is no status of the box and, with no alias map, no alias either; with a map
        // it is still no status and no alias for `bogus`.
        for (readme, word, listed) in [
            (
                FIELDS_README,
                "finished",
                "close with a terminal status: done",
            ),
            (
                ALIAS_README,
                "bogus",
                "close with a terminal status: fixed, shipped",
            ),
        ] {
            for json in [false, true] {
                let s = lock_wait_with(readme);
                let door = LibrarianDoor::new(&s.ctx).unwrap();
                let before = snapshot(door.root());
                let out = noted_through(&door, RewriteVerb::Close, &["lock", word], "", json).await;
                assert_eq!(out.code, 2, "{word} {json}: {out:?}");
                assert!(
                    out.stdout
                        .contains(&format!("`{word}` is not a status that box `k` declares"))
                        && out.stdout.contains(listed),
                    "{word} {json}: the refusal lists the statuses: {out:?}"
                );
                assert!(!out.stdout.contains("note:"), "{word} {json}: {out:?}");
                assert!(
                    !out.stdout.contains("an alias box"),
                    "{word} {json}: {out:?}"
                );
                assert_eq!(
                    snapshot(door.root()),
                    before,
                    "{word} {json}: nothing written"
                );
            }
        }
    }

    #[tokio::test]
    async fn a_declared_status_is_not_swapped_and_prints_no_note() {
        for (verb, args, target) in [
            (RewriteVerb::Close, &["lock", "fixed"][..], "fixed"),
            (
                RewriteVerb::Edit,
                &["lock", "--status", "working"][..],
                "working",
            ),
            (
                RewriteVerb::Close,
                &["lock", r#"{"status": "shipped"}"#][..],
                "shipped",
            ),
        ] {
            for json in [false, true] {
                let s = lock_wait_with(ALIAS_README);
                let door = LibrarianDoor::new(&s.ctx).unwrap();
                let out = noted_through(&door, verb, args, "", json).await;
                assert_eq!(out.code, 0, "{args:?} {json}: {out:?}");
                assert!(!out.stdout.contains("note:"), "{args:?} {json}: {out:?}");
                if json {
                    let v: Value = serde_json::from_str(&out.stdout).unwrap();
                    assert_eq!(v["done"], true, "{args:?}: {v}");
                    assert!(
                        v.get("notes").is_none_or(|n| n == &json!([])),
                        "{args:?}: {v}"
                    );
                }
                let text = lock_wait_text(&door);
                assert!(
                    text.contains(&format!("\nstatus: {target}\n")),
                    "{args:?} {json}: {text}"
                );
            }
        }
    }

    #[tokio::test]
    async fn an_alias_of_the_wrong_class_is_refused_by_the_core_and_nothing_is_written() {
        use super::super::super::door::worktree_testkit::snapshot;
        // `done` names the terminal `fixed`: `edit --status` takes no terminal status. `going`
        // names the open `working`: `close` takes only a terminal one.
        for (verb, args, refusal) in [
            (
                RewriteVerb::Edit,
                &["lock", "--status", "done"][..],
                "fixed is terminal; use close",
            ),
            (
                RewriteVerb::Edit,
                &["lock", r#"{"status": "done"}"#][..],
                "fixed is terminal; use close",
            ),
            (
                RewriteVerb::Close,
                &["lock", "going"][..],
                "`working` is a `open` status of box `k`, not a terminal one",
            ),
            (
                RewriteVerb::Close,
                &["lock", r#"{"status": "going"}"#][..],
                "`working` is a `open` status of box `k`, not a terminal one",
            ),
        ] {
            for json in [false, true] {
                let s = lock_wait_with(ALIAS_README);
                let door = LibrarianDoor::new(&s.ctx).unwrap();
                let before = snapshot(door.root());
                let out = noted_through(&door, verb, args, "", json).await;
                assert_eq!(out.code, 2, "{args:?} {json}: {out:?}");
                assert!(out.stdout.contains(refusal), "{args:?} {json}: {out:?}");
                assert_eq!(
                    snapshot(door.root()),
                    before,
                    "{args:?} {json}: nothing written"
                );
            }
        }
    }

    #[tokio::test]
    async fn a_readme_with_a_bad_alias_map_still_refuses_writes_with_the_schema_error() {
        use super::super::super::door::worktree_testkit::snapshot;
        let bad = ALIAS_README.replace("done: fixed", "done: nowhere");
        for (verb, args) in [
            (RewriteVerb::Close, &["lock", "done"][..]),
            (RewriteVerb::Close, &["lock", "fixed"][..]),
            (RewriteVerb::Edit, &["lock", "--status", "going"][..]),
        ] {
            for json in [false, true] {
                let s = lock_wait_with(&bad);
                let door = LibrarianDoor::new(&s.ctx).unwrap();
                let before = snapshot(door.root());
                let out = noted_through(&door, verb, args, "", json).await;
                assert_eq!(out.code, 2, "{args:?} {json}: {out:?}");
                assert!(
                    out.stdout.contains("status_aliases"),
                    "{args:?} {json}: {out:?}"
                );
                assert!(
                    !out.stdout.contains("an alias box"),
                    "{args:?} {json}: {out:?}"
                );
                assert_eq!(
                    snapshot(door.root()),
                    before,
                    "{args:?} {json}: nothing written"
                );
            }
        }
    }

    // The alias is read from the readme alone: an entry file beside the entry that cannot be read,
    // or that holds no frontmatter, does not keep `close` from reading the alias. What the core
    // does with that file is its own: a malformed one is closed past, an unreadable one refuses
    // the write, and then nothing is written. The full lenient load read the alias past both files
    // too: this pins the behaviour; the readme-only read changes the cost (one file, not every
    // entry file).
    // mutation: the alias is read from a load that refuses either file.
    #[tokio::test]
    async fn close_reads_an_alias_beside_an_entry_file_that_cannot_be_read_or_parsed() {
        use super::super::super::door::worktree_testkit::snapshot;
        const BROKEN: &str = "docs/boxes/k/k/2026-11-02-broken.md";
        let note = alias_note("done", "fixed");
        for json in [false, true] {
            let s = session_with(&[(BROKEN, "no frontmatter here\n")]);
            let door = LibrarianDoor::new(&s.ctx).unwrap();
            let out = noted_through(&door, RewriteVerb::Close, &["lock", "done"], "", json).await;
            assert_eq!(out.code, 0, "malformed {json}: {out:?}");
            assert!(
                lock_wait_text(&door).contains("\nstatus: fixed\n"),
                "malformed {json}"
            );
            if json {
                let v: Value = serde_json::from_str(&out.stdout).unwrap();
                assert_eq!(v["done"], true, "{v}");
                assert_eq!(v["notes"], json!([note]), "{v}");
            } else {
                assert_eq!(note_lines(&out), [format!("note: {note}")], "{out:?}");
            }
        }
        #[cfg(unix)]
        for json in [false, true] {
            use std::os::unix::fs::PermissionsExt;
            let s = session_with(&[(BROKEN, LOCK_WAIT_SIBLING)]);
            let door = LibrarianDoor::new(&s.ctx).unwrap();
            let broken = door.root().join(BROKEN);
            let before = snapshot(door.root());
            std::fs::set_permissions(&broken, std::fs::Permissions::from_mode(0o000)).unwrap();
            if std::fs::read_to_string(&broken).is_ok() {
                // Root reads any file: nothing to test here.
                return;
            }
            let out = noted_through(&door, RewriteVerb::Close, &["lock", "done"], "", json).await;
            // The snapshot reads every file: it is taken with the file readable again.
            std::fs::set_permissions(&broken, std::fs::Permissions::from_mode(0o644)).unwrap();
            assert_eq!(out.code, 2, "unreadable {json}: {out:?}");
            let refusal = format!("{BROKEN}: Permission denied (os error 13)");
            if json {
                let v: Value = serde_json::from_str(&out.stdout).unwrap();
                assert_eq!(
                    v,
                    json!({"done": false, "not_done": refusal,
                           "hint": "fix the file or folder so that it can be read, a regular file inside the repository",
                           "notes": [note]})
                );
            } else {
                assert_eq!(
                    out.stdout,
                    format!(
                        "NOT DONE — {refusal}\nfix the file or folder so that it can be read, a \
                         regular file inside the repository\nnote: {note}\n"
                    ),
                    "unreadable: the core's refusal, with the note of the alias it read"
                );
            }
            assert_eq!(
                snapshot(door.root()),
                before,
                "unreadable {json}: nothing written"
            );
        }
    }

    /// An entry the box `k` could hold beside "Lock wait".
    const LOCK_WAIT_SIBLING: &str = "---\nentry_kind: finding\ntitle: Other\nstatus: open\nstatus_since: 2026-11-01\ncreated: 2026-11-01\n---\nother body\n";

    /// A checkout of [`ALIAS_README`] with the entry `lock-wait` and `files`.
    fn session_with(
        files: &[(&str, &str)],
    ) -> super::super::super::door::worktree_testkit::Session {
        use super::super::super::door::worktree_testkit::{
            session_with_readme, LOCK_WAIT, LOCK_WAIT_TEXT,
        };
        let mut all = vec![(LOCK_WAIT, LOCK_WAIT_TEXT)];
        all.extend_from_slice(files);
        session_with_readme(ALIAS_README, &all)
    }

    #[tokio::test]
    async fn edit_combines_status_and_structural_relations_in_one_atomic_write_and_refuses_cycles()
    {
        let s = session_with(&[("docs/boxes/k/k/2026-11-01-other.md", LOCK_WAIT_SIBLING)]);
        let door = LibrarianDoor::new(&s.ctx).unwrap();

        // 1. One atomic write through `LibrarianDoor`: `--status working --blocked-by 2026-11-01-other`
        //    updates frontmatter status AND splices `**Depends on:** [[2026-11-01-other]]`!
        let out = noted_through(
            &door,
            RewriteVerb::Edit,
            &[
                "lock-wait",
                "--status",
                "working",
                "--blocked-by",
                "2026-11-01-other",
            ],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout
                .contains("understood: blocked_by: read as depends_on (**Depends on:**)"),
            "{}",
            out.stdout
        );

        let on_disk =
            std::fs::read_to_string(door.root().join("docs/boxes/k/k/2026-11-01-lock-wait.md"))
                .unwrap();
        assert!(on_disk.contains("status: working\n"), "{on_disk}");
        assert!(
            on_disk.contains("## Relations\n\n**Depends on:** [[2026-11-01-other]]\n"),
            "{on_disk}"
        );

        // Also confirm via `FakeDoor` that frontmatter + relation edits issue exactly ONE `update` call.
        let r_fake = box_with_cache(GOAL_AND_NOW);
        std::fs::write(
            r_fake.path().join("docs/boxes/k/k/2026-11-01-other.md"),
            LOCK_WAIT_SIBLING,
        )
        .unwrap();
        let fake_door = FakeDoor::new(&r_fake);
        let fake_out = noted_through(
            &fake_door,
            RewriteVerb::Edit,
            &["cache", "--tag", "kg", "--depends-on", "2026-11-01-other"],
            "",
            false,
        )
        .await;
        assert_eq!(fake_out.code, 0, "{fake_out:?}");
        let updates: Vec<_> = fake_door
            .calls()
            .into_iter()
            .filter(|c| c["action"] == "update")
            .collect();
        assert_eq!(
            updates.len(),
            1,
            "must perform a single atomic update: {updates:?}"
        );

        // 2. Guard: adding the reverse `depends_on` on `other` -> `lock-wait` creates a cycle and is
        //    refused (`exit 2`) with `[dag.relation_cycle]` without writing!
        let cycle = noted_through(
            &door,
            RewriteVerb::Edit,
            &["2026-11-01-other", "--depends-on", "2026-11-01-lock-wait"],
            "",
            false,
        )
        .await;
        assert_eq!(cycle.code, 2, "{cycle:?}");
        assert!(
            cycle.stdout.contains("[dag.relation_cycle]")
                && cycle.stdout.contains("remedy: codescout box"),
            "{}",
            cycle.stdout
        );
        let other_disk =
            std::fs::read_to_string(door.root().join("docs/boxes/k/k/2026-11-01-other.md"))
                .unwrap();
        assert!(!other_disk.contains("Depends on"), "{other_disk}");

        // 3. `--unrel depends_on=2026-11-01-other` removes the relation and cleans up the emptied
        //    `## Relations` heading; a second `--unrel` is an idempotent no-op!
        let unlinked = noted_through(
            &door,
            RewriteVerb::Edit,
            &["lock-wait", "--unrel", "depends_on=2026-11-01-other"],
            "",
            false,
        )
        .await;
        assert_eq!(unlinked.code, 0, "{unlinked:?}");
        let cleaned =
            std::fs::read_to_string(door.root().join("docs/boxes/k/k/2026-11-01-lock-wait.md"))
                .unwrap();
        assert!(!cleaned.contains("## Relations"), "{cleaned}");
        assert!(!cleaned.contains("Depends on"), "{cleaned}");

        // 4. Guard: raw `--old`/`--new` mixed with `--depends-on` is still refused (`exit 2`).
        let mixed = noted_through(
            &door,
            RewriteVerb::Edit,
            &[
                "lock-wait",
                "--old",
                "body",
                "--new",
                "changed",
                "--depends-on",
                "2026-11-01-other",
            ],
            "",
            false,
        )
        .await;
        assert_eq!(mixed.code, 2, "{mixed:?}");

        // 5. Raw `--old`/`--new` and `--text body -` run closed-world KG validation too!
        let raw_bad_target = noted_through(
            &door,
            RewriteVerb::Edit,
            &[
                "lock-wait",
                "--old",
                "main body",
                "--new",
                "main body\n\n## Relations\n\n**Depends on:** [[ghost-nonexistent]]",
            ],
            "",
            false,
        )
        .await;
        assert_eq!(raw_bad_target.code, 2, "{raw_bad_target:?}");
        assert!(
            raw_bad_target
                .stdout
                .contains("[graph.broken_relation_target]"),
            "{}",
            raw_bad_target.stdout
        );

        let body_bad_conflict = noted_through(
            &door,
            RewriteVerb::Edit,
            &["lock-wait", "--text", "body", "-"],
            "replaced\n\n**Conflicts with:** [[2026-11-01-other]]\n",
            false,
        )
        .await;
        assert_eq!(body_bad_conflict.code, 2, "{body_bad_conflict:?}");
        assert!(
            body_bad_conflict
                .stdout
                .contains("[conflict.active_conflict]"),
            "{}",
            body_bad_conflict.stdout
        );
    }

    // ---- `edit` with a frontmatter change and a body change in one call ----

    /// One way to give a change on the command line: the flags, the keys of the JSON object and
    /// stdin, with the keys of the update's patch it stands for.
    struct Form {
        name: &'static str,
        flags: &'static [&'static str],
        json: Value,
        stdin: &'static str,
        patch: Value,
    }

    fn form(name: &'static str, flags: &'static [&'static str], json: Value, patch: Value) -> Form {
        Form {
            name,
            flags,
            json,
            stdin: "",
            patch,
        }
    }

    // mutation: a frontmatter kind next to a body form is refused or dropped, the two are written
    // by two updates, or a further `--old`/`--new` pair is lost when the change holds both.
    #[tokio::test]
    async fn edit_takes_each_frontmatter_kind_with_each_body_form_in_one_update() {
        let replaced = "## Goal\n\nkept\n\n## Now\n\nold state\n";
        let twice = "## Goal\n\nkept\n\n## Now\n\nnew state\n";
        let whole = "## Goal\n\nall new\n";
        let frontmatter = [
            form(
                "--title",
                &["--title", "New title"],
                json!({}),
                json!({"title": "New title"}),
            ),
            form(
                "JSON title",
                &[],
                json!({"title": "New title"}),
                json!({"title": "New title"}),
            ),
            form(
                "JSON fields",
                &[],
                json!({"fields": {"confidence": "high"}}),
                json!({"extra": {"confidence": "high"}}),
            ),
            form(
                "--status",
                &["--status", "blocked"],
                json!({}),
                json!({"status": "blocked"}),
            ),
            form(
                "JSON status",
                &[],
                json!({"status": "blocked"}),
                json!({"status": "blocked"}),
            ),
            form(
                "--tag",
                &["--tag", "slow"],
                json!({}),
                json!({"tags": ["slow"]}),
            ),
            form(
                "--untag",
                &["--untag", "slow"],
                json!({}),
                json!({"tags": []}),
            ),
            form(
                "every kind",
                &["--title", "New title", "--status", "blocked", "--tag=slow"],
                json!({"fields": {"confidence": "high"}}),
                json!({"title": "New title", "status": "blocked", "tags": ["slow"],
                       "extra": {"confidence": "high"}}),
            ),
        ];
        let mut body = vec![
            form(
                "--old --new",
                &["--old", "keep me", "--new", "kept"],
                json!({}),
                json!({"body": replaced}),
            ),
            form(
                "two pairs",
                &[
                    "--old",
                    "keep me",
                    "--new",
                    "kept",
                    "--old",
                    "old state",
                    "--new",
                    "new state",
                ],
                json!({}),
                json!({"body": twice}),
            ),
            form(
                "JSON old new",
                &[],
                json!({"old": "keep me", "new": "kept"}),
                json!({"body": replaced}),
            ),
            form(
                "JSON body",
                &[],
                json!({"body": whole}),
                json!({"body": whole}),
            ),
        ];
        body.push(Form {
            stdin: "## Goal\n\nall new\n",
            ..form(
                "--text body -",
                &["--text", "body", "-"],
                json!({}),
                json!({"body": whole}),
            )
        });
        for front in &frontmatter {
            for change in &body {
                let what = format!("{} with {}", front.name, change.name);
                let r = box_with_cache(GOAL_AND_NOW);
                let door = FakeDoor::new(&r);
                let mut object = front.json.as_object().unwrap().clone();
                object.extend(change.json.as_object().unwrap().clone());
                let object = Value::Object(object).to_string();
                let mut args = vec!["cache"];
                args.extend_from_slice(front.flags);
                args.extend_from_slice(change.flags);
                if object != "{}" {
                    args.push(&object);
                }
                let out = rewrite_through(&door, "edit", &args, change.stdin, false).await;
                assert_eq!(out.code, 0, "{what}: {out:?}");
                let updates: Vec<Value> = door
                    .calls()
                    .into_iter()
                    .filter(|c| c["action"] == "update")
                    .collect();
                assert_eq!(updates.len(), 1, "{what}: {updates:?}");
                let mut expected = front.patch.as_object().unwrap().clone();
                expected.extend(change.patch.as_object().unwrap().clone());
                assert_eq!(updates[0]["patch"], Value::Object(expected), "{what}");
            }
        }
    }

    /// The entry `other` of the box `k` of the door tests below.
    const OTHER: &str = "docs/boxes/k/k/2026-11-01-other.md";
    const OTHER_KEY: &str = "2026-11-01-other";

    /// A finding `title` of `status` with `body`, as the door tests below write their entries.
    fn finding(title: &str, status: &str, body: &str) -> String {
        format!(
            "---\nentry_kind: finding\ntitle: {title}\nstatus: {status}\n\
             status_since: 2026-11-01\ncreated: 2026-11-01\n---\n{body}"
        )
    }

    /// The readme of the box `k` with the statuses `open`, `working` and `done` (terminal), and
    /// `more` as further readme keys.
    fn working_readme(more: &str) -> String {
        format!(
            "---\nkind: collection\ntitle: k\nlifetime: ledger\nentry_kinds: [finding, decision]\n\
             statuses: {{open: open, working: open, done: terminal}}\ninitial_status: open\n\
             {more}---\nThe readme body.\n"
        )
    }

    /// A checkout of the box `k` over `readme` with `lock-wait`, the finding `other` and `files`.
    fn two_entries(
        readme: &str,
        files: &[(&str, &str)],
    ) -> super::super::super::door::worktree_testkit::Session {
        use super::super::super::door::worktree_testkit::{
            session_with_readme, LOCK_WAIT, LOCK_WAIT_TEXT,
        };
        let other = finding("Other entry", "open", "other body\n");
        let mut all = vec![(LOCK_WAIT, LOCK_WAIT_TEXT), (OTHER, other.as_str())];
        all.extend_from_slice(files);
        session_with_readme(readme, &all)
    }

    /// `edit` with `args` and `stdin` is refused with `words`, and the checkout holds the bytes it
    /// held.
    async fn assert_edit_refused_unchanged(
        door: &LibrarianDoor<'_>,
        args: &[&str],
        stdin: &str,
        words: &str,
    ) {
        use super::super::super::door::worktree_testkit::snapshot;
        let before = snapshot(door.root());
        let out = noted_through(door, RewriteVerb::Edit, args, stdin, false).await;
        assert_eq!(out.code, 2, "{args:?}: {out:?}");
        assert!(
            out.stdout.starts_with("NOT DONE — ") && out.stdout.contains(words),
            "{args:?} must say {words:?}: {out:?}"
        );
        assert_eq!(snapshot(door.root()), before, "{args:?}: nothing written");
    }

    // mutation: the real write drops the title, a field, the status, a tag or the body of a call
    // that gives them together, or the answer drops the status or the size.
    #[tokio::test]
    async fn edit_writes_title_fields_status_tags_and_body_together_and_answers_for_both() {
        let readme = working_readme("fields: {confidence: {type: scalar}}\nentry_cap: 500\n");
        for json in [false, true] {
            let s = two_entries(&readme, &[]);
            let door = LibrarianDoor::new(&s.ctx).unwrap();
            let out = noted_through(
                &door,
                RewriteVerb::Edit,
                &[
                    "lock",
                    "--title",
                    "Lock wait, v2",
                    "--status",
                    "working",
                    "--tag",
                    "slow",
                    r#"{"fields": {"confidence": "high"}, "old": "main", "new": "new"}"#,
                ],
                "",
                json,
            )
            .await;
            assert_eq!(out.code, 0, "{json}: {out:?}");
            let text = lock_wait_text(&door);
            for held in [
                "title: Lock wait, v2\n",
                "status: working\n",
                "confidence: high",
                "slow",
                "new body\n",
            ] {
                assert!(text.contains(held), "{json}: {held:?}: {text}");
            }
            if json {
                let v: Value = serde_json::from_str(&out.stdout).unwrap();
                assert_eq!(v["done"], true, "{v}");
                assert_eq!(v["status"], "working", "{v}");
                assert_eq!(v["entry_cap"], 500, "{v}");
                assert_eq!(v["bytes"], "new body".len(), "{v}");
            } else {
                assert!(
                    out.stdout
                        .starts_with("2026-11-01-lock-wait; status working\nbytes: 8 of 500\n"),
                    "{out:?}"
                );
            }
        }
    }

    // mutation: a combined call writes one half before the check of the other half refuses, or a
    // check of either half is not asked: terminal, undeclared, reopen, `old` once, all pairs,
    // duplicate title, cap (also with a status), a field the box does not declare.
    #[tokio::test]
    async fn edit_with_one_bad_half_writes_neither() {
        let closed = finding("Closed one", "done", "main body\n");
        let readme = working_readme("entry_cap: 60\n");
        let s = two_entries(
            &readme,
            &[("docs/boxes/k/k/2026-11-01-closed.md", closed.as_str())],
        );
        let door = LibrarianDoor::new(&s.ctx).unwrap();
        let long = "x".repeat(80);
        let cases: &[(&[&str], &str, &str)] = &[
            (
                &["lock", "--status", "done", "--old", "main", "--new", "new"],
                "",
                "done is terminal; use close",
            ),
            (
                &["lock", "--status", "nope", "--old", "main", "--new", "new"],
                "",
                "`nope` is not a status",
            ),
            (
                &[
                    "closed", "--status", "open", "--old", "main", "--new", "new",
                ],
                "",
                "does not reopen it",
            ),
            (
                &["lock", "--title", "T", "--old", "absent", "--new", "new"],
                "",
                "`old_string` was not found",
            ),
            (
                &[
                    "lock", "--title", "T", "--old", "main", "--new", "new", "--old", "absent",
                    "--new", "y",
                ],
                "",
                "pair 2 of 2",
            ),
            (
                &[
                    "lock",
                    "--title",
                    "Other entry",
                    "--old",
                    "main",
                    "--new",
                    "new",
                ],
                "",
                "already has the title",
            ),
            (
                &["lock", "--title", "T", "--old", "main", "--new", &long],
                "",
                "caps an entry at 60 B",
            ),
            (
                &["lock", "--status", "working", "--text", "body", "-"],
                &long,
                "caps an entry at 60 B",
            ),
            (
                &[
                    "lock",
                    r#"{"fields": {"nope": 1}, "old": "main", "new": "new"}"#,
                ],
                "",
                "nope",
            ),
        ];
        for (args, stdin, words) in cases {
            assert_edit_refused_unchanged(&door, args, stdin, words).await;
        }
    }

    // mutation: the file contract of a status is not asked when the call also changes the body.
    #[tokio::test]
    async fn edit_with_a_body_still_asks_the_file_contract_of_the_status() {
        let readme = working_readme(
            "files:\n  finding:\n    statuses: [working]\n    required: [log.txt]\n",
        );
        let s = two_entries(&readme, &[]);
        let door = LibrarianDoor::new(&s.ctx).unwrap();
        assert_edit_refused_unchanged(
            &door,
            &[
                "lock", "--status", "working", "--old", "main", "--new", "new",
            ],
            "",
            "log.txt",
        )
        .await;
    }

    // mutation: a `--rel` or `--unrel` next to a body change is applied or dropped, not refused.
    #[tokio::test]
    async fn edit_still_refuses_a_relation_change_next_to_a_body_change() {
        let s = two_entries(&working_readme(""), &[]);
        let door = LibrarianDoor::new(&s.ctx).unwrap();
        let words = "cannot be combined with `body` or `old`/`new`";
        let cases: &[&[&str]] = &[
            &[
                "lock",
                "--old",
                "main",
                "--new",
                "new",
                "--depends-on",
                OTHER_KEY,
            ],
            &["lock", "--text", "body", "-", "--depends-on", OTHER_KEY],
            &[
                "lock",
                "--old",
                "main",
                "--new",
                "new",
                "--tag",
                "t",
                "--depends-on",
                OTHER_KEY,
            ],
            &[
                "lock",
                "--title",
                "T",
                "--old",
                "main",
                "--new",
                "new",
                "--unrel",
                "depends_on=2026-11-01-other",
            ],
            &[
                "lock",
                r#"{"body": "b", "relations": {"depends_on": "2026-11-01-other"}}"#,
            ],
            &[
                "lock",
                r#"{"old": "main", "new": "n", "title": "T", "unrelations": {"depends_on": "2026-11-01-other"}}"#,
            ],
        ];
        for args in cases {
            assert_edit_refused_unchanged(&door, args, "stdin body\n", words).await;
        }
    }

    const PROVIDES: &str = "## Relations\n\n**Provides:** [[2026-11-01-other]]\n";

    // mutation: the relation checks judge the body on disk, so a relation that the new status
    // requires is not seen in the new body, or one the new body removes still counts.
    #[tokio::test]
    async fn edit_judges_the_relations_a_new_status_requires_in_the_new_body() {
        let readme =
            working_readme("relations:\n  provides:\n    min: 1\n    when_status: [working]\n");
        let linked = finding("Linked", "open", &format!("main body\n\n{PROVIDES}"));
        let linked_at = "docs/boxes/k/k/2026-11-01-linked.md";
        let with = format!("main body\n\n{PROVIDES}");

        // The relation only the new body holds counts.
        for (args, stdin) in [
            (
                vec![
                    "lock",
                    "--status",
                    "working",
                    "--old",
                    "main body",
                    "--new",
                    &with,
                ],
                "",
            ),
            (
                vec!["lock", "--status", "working", "--text", "body", "-"],
                with.as_str(),
            ),
        ] {
            let s = two_entries(&readme, &[]);
            let door = LibrarianDoor::new(&s.ctx).unwrap();
            let out = noted_through(&door, RewriteVerb::Edit, &args, stdin, false).await;
            assert_eq!(out.code, 0, "{args:?}: {out:?}");
            let text = lock_wait_text(&door);
            assert!(
                text.contains("status: working\n") && text.contains("**Provides:**"),
                "{args:?}: {text}"
            );
        }

        // The relation the new body removes does not count, and neither does one that no body has.
        let s = two_entries(&readme, &[(linked_at, linked.as_str())]);
        let door = LibrarianDoor::new(&s.ctx).unwrap();
        for (args, stdin) in [
            (
                &["linked", "--status", "working", "--text", "body", "-"][..],
                "no relation\n",
            ),
            (
                &[
                    "lock",
                    "--status",
                    "working",
                    "--old",
                    "main body",
                    "--new",
                    "new body",
                ][..],
                "",
            ),
        ] {
            assert_edit_refused_unchanged(&door, args, stdin, "[shape.min_count]").await;
        }
    }

    // mutation: the check of a body rewrite is not asked when the call also changes the
    // frontmatter: in a box with no shapes and with no status or field in the call, it is the only
    // one that reads the new body's relations.
    #[tokio::test]
    async fn edit_with_a_title_still_checks_the_relations_of_the_new_body() {
        let s = two_entries(&working_readme(""), &[]);
        let door = LibrarianDoor::new(&s.ctx).unwrap();
        assert_edit_refused_unchanged(
            &door,
            &[
                "lock",
                "--title",
                "T",
                "--old",
                "main body",
                "--new",
                "main body\n\n## Relations\n\n**Depends on:** [[ghost]]\n",
            ],
            "",
            "[graph.broken_relation_target]",
        )
        .await;
    }

    // mutation: the check of a body rewrite reads the fields on disk, so a `ref` field given in the
    // same call does not count for the shape the new status binds.
    #[tokio::test]
    async fn edit_counts_a_ref_field_given_with_the_status_and_a_body_that_adds_a_relation() {
        let readme = working_readme(
            "fields: {proof: {type: ref, to: k}}\nrelations:\n  proof:\n    min: 1\n    when_status: [working]\n",
        );
        let s = two_entries(&readme, &[]);
        let door = LibrarianDoor::new(&s.ctx).unwrap();
        let change = json!({
            "status": "working",
            "fields": {"proof": OTHER_KEY},
            "old": "main body",
            "new": "main body\n\n## Relations\n\n**Relates to:** [[2026-11-01-other]]",
        })
        .to_string();
        let out = noted_through(&door, RewriteVerb::Edit, &["lock", &change], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        let text = lock_wait_text(&door);
        assert!(
            text.contains("status: working\n") && text.contains("**Relates to:**"),
            "{text}"
        );
    }

    // mutation: the duplicate-anchor check reads the body on disk, `--distinct-from` is dropped
    // from a call that holds both halves, or the overlay gets the old title or status.
    #[tokio::test]
    async fn edit_of_both_halves_of_a_decision_checks_its_anchors_on_the_new_body() {
        use super::super::super::door::worktree_testkit::{
            decision, session_with_readme, snapshot,
        };
        use crate::librarian::kg::overlay::{
            active_sibling_decisions_readonly, OverlayContext, OverlayLiveness,
        };
        let (a, b) = (decision("First"), decision("Second"));
        let files = [
            ("docs/boxes/k/k/2026-11-01-a.md", a.as_str()),
            ("docs/boxes/k/k/2026-11-01-b.md", b.as_str()),
        ];
        let readme = working_readme("");
        let related = "We chose it.\n\n## Relations\n\n**Relates to:** [[2026-11-01-b]]\n";
        let rec = rec("s1");

        let s = session_with_readme(&readme, &files);
        let door = LibrarianDoor::new(&s.ctx).unwrap().with_recorder(&rec);
        assert_edit_refused_unchanged(
            &door,
            &[
                "2026-11-01-a",
                "--title",
                "T",
                "--old",
                "chose",
                "--new",
                "took",
            ],
            "",
            "2026-11-01-b",
        )
        .await;

        for args in [
            &[
                "2026-11-01-a",
                "--title",
                "Renamed",
                "--status",
                "working",
                "--text",
                "body",
                "-",
            ][..],
            &[
                "2026-11-01-a",
                "--title",
                "Renamed",
                "--status",
                "working",
                "--old",
                "chose",
                "--new",
                "took",
                "--distinct-from",
                "2026-11-01-b",
            ][..],
        ] {
            let s = session_with_readme(&readme, &files);
            let door = LibrarianDoor::new(&s.ctx).unwrap().with_recorder(&rec);
            let before = snapshot(door.root());
            let out = noted_through(&door, RewriteVerb::Edit, args, related, false).await;
            assert_eq!(out.code, 0, "{args:?}: {out:?}");
            assert_ne!(snapshot(door.root()), before, "{args:?}");
            let text = std::fs::read_to_string(door.root().join("docs/boxes/k/k/2026-11-01-a.md"))
                .unwrap();
            assert!(
                text.contains("title: Renamed\n")
                    && text.contains("status: working\n")
                    && text.contains("**Relates to:** [[2026-11-01-b]]"),
                "{args:?}: {text}"
            );
            let peer = OverlayContext::new(
                None,
                Some("other".to_string()),
                std::sync::Arc::new(|_: &str| OverlayLiveness::Live),
                chrono::Utc::now().timestamp(),
            );
            let rows = active_sibling_decisions_readonly(&s.main, &peer);
            let row = rows
                .iter()
                .find(|d| d.entry_key == "2026-11-01-a")
                .unwrap_or_else(|| panic!("{args:?}: no overlay row: {rows:?}"));
            assert_eq!(
                (row.title.as_str(), row.status.as_str()),
                ("Renamed", "working"),
                "{args:?}: {row:?}"
            );
            assert_eq!(row.distinct_from, ["2026-11-01-b"], "{args:?}: {row:?}");
        }
    }

    // mutation: the `Relates to` of `--distinct-from` is written past the cap, so that a call that
    // fits as a body edit alone is refused once it also holds a title.
    #[tokio::test]
    async fn edit_of_both_halves_leaves_out_a_distinct_edge_that_passes_the_cap() {
        let s = two_entries(&working_readme("entry_cap: 30\n"), &[]);
        let door = LibrarianDoor::new(&s.ctx).unwrap();
        let out = noted_through(
            &door,
            RewriteVerb::Edit,
            &[
                "lock",
                "--title",
                "T",
                "--old",
                "main",
                "--new",
                "new",
                "--distinct-from",
                OTHER_KEY,
            ],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        let text = lock_wait_text(&door);
        assert!(
            text.contains("title: T\n")
                && text.contains("new body")
                && !text.contains("Relates to"),
            "{text}"
        );
    }

    /// A door of the caller session `me`, where every session is live: a claim of another session
    /// holds.
    struct AsMe<'a>(LibrarianDoor<'a>);

    #[async_trait::async_trait]
    impl DocDoor for AsMe<'_> {
        async fn call(&self, input: Value) -> Result<Value> {
            self.0.call(input).await
        }
        fn root(&self) -> &std::path::Path {
            self.0.root()
        }
        fn overlay_context(&self) -> Option<crate::librarian::kg::overlay::OverlayContext> {
            Some(caller("me"))
        }
    }

    fn caller(session: &str) -> crate::librarian::kg::overlay::OverlayContext {
        use crate::librarian::kg::overlay::{OverlayContext, OverlayLiveness};
        OverlayContext::new(
            None,
            Some(session.to_string()),
            std::sync::Arc::new(|_: &str| OverlayLiveness::Live),
            chrono::Utc::now().timestamp(),
        )
    }

    /// The session and the title of the claim on `lock-wait`, if one is held.
    fn lock_wait_claim(door: &AsMe) -> Option<(String, String)> {
        crate::librarian::kg::overlay::find_active_claim_readonly(
            door.root(),
            "2026-11-01-lock-wait",
            &caller("me"),
        )
        .map(|c| (c.session_id, c.title))
    }

    /// The readme of the box `k` with the status `taken`.
    fn taken_readme() -> String {
        working_readme("").replace("working: open", "working: open, taken: open")
    }

    const TAKE: [&str; 9] = [
        "lock", "--status", "taken", "--title", "Held", "--old", "main", "--new", "new",
    ];

    // mutation: a call that holds both halves does not ask who holds the claim.
    #[tokio::test]
    async fn edit_of_both_halves_does_not_take_an_entry_that_a_peer_holds() {
        use super::super::super::door::worktree_testkit::snapshot;
        let s = two_entries(&taken_readme(), &[]);
        let door = AsMe(LibrarianDoor::new(&s.ctx).unwrap());
        crate::librarian::kg::overlay::upsert_claim(
            door.root(),
            "2026-11-01-lock-wait",
            "k/k",
            "Lock wait",
            &caller("peer"),
        )
        .unwrap();
        let held = Some(("peer".to_string(), "Lock wait".to_string()));
        assert_eq!(lock_wait_claim(&door), held);
        let before = snapshot(door.root());

        let out = noted_through(&door, RewriteVerb::Edit, &TAKE, "", false).await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.contains("is already taken by live session"),
            "{out:?}"
        );
        assert_eq!(snapshot(door.root()), before, "nothing written");
        assert_eq!(lock_wait_claim(&door), held);
    }

    // mutation: a call that holds both halves writes no claim for a take, or keeps the claim of a
    // release.
    #[tokio::test]
    async fn edit_of_both_halves_writes_and_removes_the_claim() {
        let s = two_entries(&taken_readme(), &[]);
        let door = AsMe(LibrarianDoor::new(&s.ctx).unwrap());

        let out = noted_through(&door, RewriteVerb::Edit, &TAKE, "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            lock_wait_claim(&door),
            Some(("me".to_string(), "Held".to_string()))
        );

        let release = ["held", "--status", "open", "--old", "new", "--new", "freed"];
        let out = noted_through(&door, RewriteVerb::Edit, &release, "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(lock_wait_claim(&door), None);
    }

    // mutation: the body of a call that holds both halves is taken from a read that was cut, and the
    // lines past the cut are lost.
    #[tokio::test]
    async fn edit_of_both_halves_of_a_long_entry_is_refused_and_loses_no_line() {
        use super::super::super::door::worktree_testkit::LOCK_WAIT_TEXT;
        let s = two_entries(&working_readme(""), &[]);
        let door = LibrarianDoor::new(&s.ctx).unwrap();
        let lines: String = (1..=600).map(|n| format!("line {n}\n")).collect();
        let at = door
            .root()
            .join(super::super::super::door::worktree_testkit::LOCK_WAIT);
        std::fs::write(&at, LOCK_WAIT_TEXT.replace("main body\n", &lines)).unwrap();

        assert_edit_refused_unchanged(
            &door,
            &[
                "lock",
                "--title",
                "T",
                "--old",
                "line 3\n",
                "--new",
                "line three\n",
            ],
            "",
            "is longer than `doc` returns in one read",
        )
        .await;
    }

    // mutation: a git-ignored entry takes only one half of a call that holds both, or writes one
    // half before the other is refused.
    #[tokio::test]
    async fn edit_of_both_halves_of_a_git_ignored_entry_is_one_write() {
        let s = two_entries(&working_readme(""), &[]);
        let door = LibrarianDoor::new(&s.ctx).unwrap();
        let rel = "docs/boxes/k/k/2026-11-02-local.md";
        let ignore = door.root().join(".gitignore");
        let held = std::fs::read_to_string(&ignore).unwrap_or_default();
        std::fs::write(&ignore, format!("{held}{rel}\n")).unwrap();
        std::fs::write(
            door.root().join(rel),
            finding("Local", "open", "main body\n"),
        )
        .unwrap();

        let out = noted_through(
            &door,
            RewriteVerb::Edit,
            &[
                "2026-11-02-local",
                "--title",
                "Local, v2",
                "--status",
                "working",
                "--tag",
                "t",
                "--old",
                "main",
                "--new",
                "new",
            ],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        let text = std::fs::read_to_string(door.root().join(rel)).unwrap();
        for held in [
            "title: Local, v2\n",
            "status: working\n",
            "- t\n",
            "new body\n",
        ] {
            assert!(text.contains(held), "{held:?}: {text}");
        }
        for args in [
            &[
                "2026-11-02-local",
                "--title",
                "Z",
                "--old",
                "absent",
                "--new",
                "x",
            ][..],
            &[
                "2026-11-02-local",
                "--status",
                "done",
                "--old",
                "new",
                "--new",
                "x",
            ][..],
        ] {
            assert_edit_refused_unchanged(&door, args, "", "NOT DONE").await;
        }
    }
}
