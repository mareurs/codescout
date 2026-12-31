//! The core verbs that write: `codescout box <key> add`, `now`, `edit`, `close`, `supersede` and
//! `reaffirm`. The last two are the decision verbs: [`box_supersede_tracked`] and [`box_reaffirm_tracked`] run
//! every check before the first write, commit nothing, and print one commit line that names every
//! file written ([`commit_line`]); `add` also takes `--anchor TARGET` for a decision. In a box that
//! says `commit: batched` they record each file instead ([`land_decision`]); a file of a box that is
//! not batched stays on the commit line.
//!
//! A write goes through the `doc` door ([`DocDoor`]) and runs the box function that the memory route
//! runs too ([`file_entry`], [`box_now`], [`box_edit`], [`box_set`], [`box_close_with`]), so both
//! routes write one
//! way (`close` of an entry that is closed already is refused by [`box_close_with`], on both
//! routes). The dispatcher runs a write in the async path of `run`
//! (`src/cli/boxes/mod.rs`); each verb
//! takes the project write lock once for every door call of the verb. A root inside a linked git
//! worktree ([`linked_worktree`]) writes in the worktree's own files, and a batched box records in
//! the worktree's own state folder; the `doc` write underneath refuses a checkout that has not
//! opted in to the derived index.
//!
//! `now <entry>`, `edit <entry>` and `close <entry> <status>` change an entry that exists. The entry
//! is named as `show` names it ([`resolve`]: a key, a fragment of a key or of the title; a tie is
//! refused and listed), and the box function is given its key, which names it even when another
//! entry has its title; an archived entry, which no box function reaches, is refused first
//! ([`lands_elsewhere`]). `now` takes `--text body -` (raw) or `{"text": …}`; `edit` takes
//! `--old T --new T`, `--text body SOURCE`, `{"old": …, "new": …}`, or `{"body": …}` for the body,
//! and `{"title": …, "fields": {…}, "status": …}` (or `--status S`) for the frontmatter, the two in
//! one write when both are given (a `null` field is deleted; `status` is one that is not terminal,
//! `close` takes a terminal one; the box's readme decides which fields and values are accepted);
//! `close` takes the status after the entry and
//! `--text reason -` or `{"status": …, "text": …}`, the reason being optional and an entry that is
//! closed already being refused. All take `--text FIELD SOURCE` and `--encoded` as `add` does. None
//! commits: the answer is the key and the one `git add -- <path> && git commit -m … -- <path>` line
//! to run ([`commit_line`]). In a box that says `commit: batched`, `add`, `now`, `edit` and `close` of
//! a session record the write instead ([`record_or_commit`]) and the answer is the key and
//! [`PENDING`]; `codescout box flush` commits it.
//!
//! Input: `--title T`, `--kind K`, `--status S`, for `add` `--<field> V` of a declared field,
//! `--text <field> <source>` (repeatable, `-` is stdin), `--encoded`, or one JSON object as the first argument or on stdin, with the keys
//! `entry_kind` (or `kind`), `title`, `body`, `status` and `fields` (`doc(create)`'s `extra`). The
//! JSON comes from stdin only when neither a JSON argument nor `--title` is given. The JSON is
//! refused when one of its strings holds a control character an escape decoded to, unless
//! `--encoded`; a `--text` source is raw and not checked ([`crate::cli::text_fields`]).
//!
//! Output: the key of the new entry on one line (`--json`: `{"done", "box", "key", "path"}`). When
//! the readme says `commit: new-entries`, the entry is committed by the step the script verbs use
//! ([`commit_new_entries`]), and what that step did goes to stderr. A refusal is `NOT DONE —
//! <reason>` (and its hint on the lines after it), exit 2, and nothing is written.
//!
//! `add --attach <file>` (repeatable) copies the file beside the new entry, into
//! `files/<entry-key>/`, committed with the entry (a batched box prints its git line, because the
//! flush records entries only), or with `--hidden` into `.hidden/<entry-key>/`, never committed
//! ([`super::files`]). The sources are checked before the entry is filed.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::path::Path;

use anyhow::Result;
use serde_json::{json, Map, Value};

use super::batch::{self, Blob};
use super::commit::refusal as new_file_refusal;
use super::door::LibrarianDoor;
use super::guard::{BranchGuard, Redo};
use super::read::{resolve, rows};
use super::record::{
    record_or_commit, say_not_recorded, Landing, Lock, Recorder, Step, Writes, PENDING,
};
use super::run_verb::{commit_reason, conclude, files_in, VerbRun};
use crate::cli::hot_view::{one_line, Outcome};
use crate::cli::text_fields::{
    apply_text, check_stdin_use, find_control_escape, guard_refusal, parse_error_hint, read_source,
    read_text, TextArg,
};
use crate::error::RecoverableError;
use crate::librarian::identity::key::Key;
use crate::librarian::lifecycle::address::Address;
use crate::librarian::lifecycle::box_folder::collection_addresses;
use crate::librarian::lifecycle::collection::{load_collection, load_collection_lenient};
use crate::librarian::lifecycle::schema::{CollectionSchema, CommitMode, FieldType};
use crate::librarian::lifecycle::timeline::load::superseded_by_line;
use crate::memory::intent::boxes::{
    file_entry_in, linked_worktree, AddContext, DocDoor, LiveDuplicate, NearDuplicate, NearVerb,
    NewBoxEntry,
};
use crate::memory::intent::decisions::{
    box_reaffirm_tracked, box_supersede_tracked, file_decision, supersede_reach, Written,
    SUPERSEDED,
};

mod rewrite;
#[cfg(test)]
pub(super) use rewrite::close_through;
pub(super) use rewrite::lands_elsewhere;
pub use rewrite::{close, edit, now};

/// A refusal of a write: the reason (one line) and what to do, which may span lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Refusal {
    pub(super) reason: String,
    pub(super) hint: Option<String>,
}

impl Refusal {
    pub(super) fn new(reason: impl Into<String>) -> Refusal {
        Refusal {
            reason: reason.into(),
            hint: None,
        }
    }
}

impl From<String> for Refusal {
    fn from(reason: String) -> Refusal {
        Refusal::new(reason)
    }
}

/// `NOT DONE — <reason>`, then the hint on the lines after it; under `--json` one object with
/// `"done": false`, `"not_done"` and `"hint"`. Exit 2. The reason is put on one line, so the first
/// line of stdout holds all of it, as the usage row reads it.
pub(super) fn refused(json: bool, r: &Refusal) -> Outcome {
    refused_with(json, r, None)
}

/// What a decision verb wrote before it failed, as a refusal carries it under `--json` ([`Landed::fields`]).
/// `written` lists every repo-relative path the call wrote, `recorded` those a batch record took (a
/// flush commits them), and `commit` is the answer of [`commit_line`] for the rest: `None` when no file
/// is left, `Some(Err(why))` when the files are left and no one-line command can carry them.
struct Landed {
    written: Vec<String>,
    recorded: Vec<String>,
    commit: Option<Result<String, String>>,
}

impl Landed {
    /// The fields the JSON object of the refusal gains: `written` and `recorded` (arrays), then, when a
    /// file is left, `commit` (the line, or `null`) and, with no line, `commit_not_printed` (why), as
    /// the success answer names them.
    fn fields(&self) -> Vec<(&'static str, Value)> {
        let mut fields = vec![
            ("written", json!(self.written)),
            ("recorded", json!(self.recorded)),
        ];
        match &self.commit {
            Some(Ok(line)) => fields.push(("commit", json!(line))),
            Some(Err(why)) => {
                fields.push(("commit", Value::Null));
                fields.push(("commit_not_printed", json!(why)));
            }
            None => {}
        }
        fields
    }
}

/// [`refused`], with the files the failed call wrote when `landed` is given: the JSON object then
/// gains the fields of [`Landed::fields`]. `commit` and `commit_not_printed` appear only when a file
/// is left for a commit line. Exit 2 when nothing was written, exit 1 when `landed` is given.
fn refused_with(json: bool, r: &Refusal, landed: Option<&Landed>) -> Outcome {
    let reason = r
        .reason
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let stdout = if json {
        let mut v = json!({"done": false, "not_done": reason});
        if let Some(hint) = &r.hint {
            v["hint"] = json!(hint);
        }
        if let Some(landed) = landed {
            for (name, value) in landed.fields() {
                v[name] = value;
            }
        }
        format!("{v}\n")
    } else {
        match &r.hint {
            Some(hint) => format!("NOT DONE — {reason}\n{hint}\n"),
            None => format!("NOT DONE — {reason}\n"),
        }
    };
    // Exit 2 says nothing was written. A call that failed after it wrote files exits 1, as a failed
    // commit step does, and names the files in the text.
    let code = if landed.is_some() { 1 } else { 2 };
    Outcome { code, stdout }
}

/// `out` with `--project <dir>` in each `codescout box …` command that its notes or its refusal name,
/// when the call was given that `project`: without it the command works in the repository of the
/// caller's directory. The directory stays as it was typed, for the same caller. The rest of an answer
/// is left alone, because a title there may quote a command.
pub(super) fn with_project(mut out: Outcome, project: Option<&Path>, json: bool) -> Outcome {
    let Some(dir) = project else { return out };
    let dir = super::promote::quoted(&dir.to_string_lossy());
    let named = |text: &str| text_with_project(text, &dir);
    if json {
        if let Ok(Value::Object(mut object)) = serde_json::from_str(out.stdout.trim()) {
            for (name, value) in object.iter_mut() {
                let texts = match (name.as_str(), value) {
                    ("not_done" | "not_shown" | "hint", text) => std::slice::from_mut(text),
                    ("notes", Value::Array(notes)) => notes.as_mut_slice(),
                    _ => continue,
                };
                for text in texts {
                    if let Some(changed) = text.as_str().map(named) {
                        *text = json!(changed);
                    }
                }
            }
            out.stdout = format!("{}\n", Value::Object(object));
        }
        return out;
    }
    if out.stdout.starts_with("NOT DONE") || out.stdout.starts_with("NOT SHOWN") {
        out.stdout = named(&out.stdout);
        return out;
    }
    out.stdout = out
        .stdout
        .split_inclusive('\n')
        .map(|line| match line.starts_with("note: ") {
            true => named(line),
            false => line.to_string(),
        })
        .collect();
    out
}

/// Each line of `text` as [`line_with_project`] gives it.
pub(super) fn text_with_project(text: &str, dir: &str) -> String {
    text.split_inclusive('\n')
        .map(|line| line_with_project(line, dir))
        .collect()
}

/// `line` with `--project <dir>` (`dir` is quoted) after each `codescout box` that names no project. The
/// remedy of a spent branch stays as it is: its `cd <checkout> && …` and `# …` lines are for the
/// checkout of the target branch.
fn line_with_project(line: &str, dir: &str) -> String {
    const COMMAND: &str = "codescout box";
    if line.starts_with("cd ") || line.starts_with('#') {
        return line.to_string();
    }
    let mut parts = line.split(COMMAND);
    let mut named = parts.next().unwrap_or_default().to_string();
    for rest in parts {
        named.push_str(COMMAND);
        if rest.starts_with([' ', '`']) && !rest.starts_with(" --project") {
            named.push_str(&format!(" --project {dir}"));
        }
        named.push_str(rest);
    }
    named
}

/// The arguments of `add`, before any input is read.
#[derive(Debug, Default, PartialEq, Eq)]
struct AddArgs {
    title: Option<String>,
    kind: Option<String>,
    status: Option<String>,
    texts: Vec<TextArg>,
    /// Each `--anchor TARGET`, in the order given.
    anchors: Vec<String>,
    /// Each `--attach <file>`, in the order given.
    attach: Vec<String>,
    /// Each `--tag T` given on the command line, in the order given.
    tags: Vec<String>,
    /// `--hidden`: the attached files go to `.hidden/<entry-key>/`, never committed.
    hidden: bool,
    encoded: bool,
    /// A bare `-` was passed (e.g. `--encoded -`): read the JSON object from stdin even when
    /// `--title` is also given.
    json_from_stdin: bool,
    /// The first argument that is not a flag, when it starts with `{`.
    json: Option<String>,
    /// Each `--<field> V` of a declared field, as the value the entry gets.
    fields: Map<String, Value>,
    /// Structural relations from `--rel` and ergonomic relation shorthands (`(raw_rel, raw_target)`).
    relations: Vec<(String, String)>,
    /// Each `--distinct-from <key>` given on the command line.
    distinct_from: Vec<String>,
}
impl AddArgs {
    /// The input `add` reads: JSON comes from stdin when a bare `-` was given, or when no JSON
    /// argument is given and either `--title` is absent or `--encoded` is set without a `--text`
    /// reading stdin.
    fn source(&self) -> Source<'_> {
        let text_uses_stdin = self.texts.iter().any(|t| !t.inline && t.source == "-");
        Source {
            json: self.json.as_deref(),
            flags: vec![
                Flag::new("--title", "title", None, &self.title),
                Flag::new("--kind", "kind", Some("entry_kind"), &self.kind),
                Flag::new("--status", "status", None, &self.status),
            ],
            texts: &self.texts,
            encoded: self.encoded,
            json_on_stdin: self.json_from_stdin
                || (self.json.is_none()
                    && (self.title.is_none() || (self.encoded && !text_uses_stdin))),
            none_given: "no entry was given: pass --title T (with --kind K and --text body -), or \
                         one JSON object as the first argument or on stdin",
        }
    }
}

/// A flag that gives one field of the input object: the flag, the key it sets, a second spelling
/// of the key that the JSON may use, and the value the flag was given.
struct Flag<'a> {
    flag: &'static str,
    key: &'static str,
    alias: Option<&'static str>,
    value: &'a Option<String>,
}

impl<'a> Flag<'a> {
    fn new(
        flag: &'static str,
        key: &'static str,
        alias: Option<&'static str>,
        value: &'a Option<String>,
    ) -> Flag<'a> {
        Flag {
            flag,
            key,
            alias,
            value,
        }
    }
}

/// What a write verb reads its input object from: the JSON argument, the flags that give a field,
/// the `--text` sources and `--encoded`. `json_on_stdin` says the JSON is to be read from stdin,
/// and `none_given` is the refusal when stdin then holds nothing.
struct Source<'a> {
    json: Option<&'a str>,
    flags: Vec<Flag<'a>>,
    texts: &'a [TextArg],
    encoded: bool,
    json_on_stdin: bool,
    none_given: &'static str,
}

/// The names a `--text` field takes for the text of a verb: the one text of `add`, `now` and
/// `promote` is `body`, that of `close` and `reaffirm` is `reason`.
pub(super) const TEXT_FIELD_NAMES: [&str; 3] = ["body", "reason", "text"];

/// The refusal of words followed by a lone `-`, which both give the `what` of a verb. `form` is
/// the call up to its text.
pub(super) fn words_and_dash(form: &str, what: &str) -> String {
    format!(
        "the words and the `-` both give the {what}; give it once: `{form} <words>`, or \
         `{form} -` with the {what} on stdin"
    )
}

/// The `--text` at `args[i]`, read by one grammar for every verb, and how many arguments it took.
/// `single` is the one text field of the verb, when it has one. The forms, in this order, with
/// `next` = `args[i + 2]` and "a source" = present, no flag and no JSON argument:
///
/// 1. no `args[i + 1]`: refused.
/// 2. `next` is a source: `--text FIELD SOURCE`; a field of [`TEXT_FIELD_NAMES`] other than
///    `single` is read as `single`, with a note. Three arguments.
/// 3. no `single`: refused, as before.
/// 4. `--text -`: stdin, as the one field.
/// 5. a lone field name, a lone JSON object or `@path`, and 6. a lone path that exists: refused,
///    for two readings fit.
/// 7. otherwise the text itself, as the one field, with a note that names the form to use (and not
///    the text, so the note is shorter than the refusal it replaces).
pub(super) fn text_arg_for(
    args: &[String],
    i: usize,
    single: Option<&'static str>,
    notes: &mut Vec<String>,
) -> Result<(TextArg, usize), String> {
    text_arg_keeping(args, i, single, &|_| false, notes)
}

/// [`text_arg_for`], where a field that `kept` holds is read as given in form 2, never as `single`:
/// the collection declares a field of that name, which the text goes to.
fn text_arg_keeping(
    args: &[String],
    i: usize,
    single: Option<&'static str>,
    kept: &dyn Fn(&str) -> bool,
    notes: &mut Vec<String>,
) -> Result<(TextArg, usize), String> {
    let needs =
        || "`--text` needs a field and a source: --text FIELD SOURCE (`-` is stdin)".to_string();
    let Some(v) = args.get(i + 1) else {
        return Err(needs());
    };
    let is_source = |a: &String| !a.starts_with("--") && !is_json_arg(a);
    if let Some(source) = args.get(i + 2).filter(|a| is_source(a)) {
        let mut field = v.clone();
        if let Some(s) = single {
            if field != s && TEXT_FIELD_NAMES.contains(&field.as_str()) && !kept(&field) {
                notes.push(format!(
                    "read `--text {field}` as `--text {s}`: `{s}` is the one text of this verb"
                ));
                field = s.to_string();
            }
        }
        return Ok((
            TextArg {
                field,
                source: source.clone(),
                inline: false,
            },
            3,
        ));
    }
    let Some(s) = single else {
        return Err(needs());
    };
    if v == "-" {
        notes.push(format!("read `--text -` as `--text {s} -`"));
        return Ok((
            TextArg {
                field: s.to_string(),
                source: "-".to_string(),
                inline: false,
            },
            2,
        ));
    }
    if v.starts_with("--") {
        // A flag is not the text: `--text --encoded` has lost its text.
        return Err(needs());
    }
    if TEXT_FIELD_NAMES.contains(&v.as_str()) {
        return Err(format!(
            "`--text {v}` has no source; give `--text {s} -` and the text on stdin"
        ));
    }
    if is_json_arg(v) {
        return Err(format!(
            "a lone `--text` that starts with `{{` or `@` is the JSON input, not text; give \
             `--text {s} -` with the text on stdin, and the JSON as its own argument"
        ));
    }
    if std::path::Path::new(v).exists() {
        return Err(format!(
            "`--text {v}` could be a file or the text itself; give `--text {s} {v}` to read the \
             file, or `--text {s} -` with the text on stdin"
        ));
    }
    notes.push(format!(
        "read `--text <text>` as the {s}; next time `--text {s} -`"
    ));
    Ok((
        TextArg {
            field: s.to_string(),
            source: v.clone(),
            inline: true,
        },
        2,
    ))
}

/// Whether `arg` is an `--anchor` flag: `--anchor TARGET` or the one-argument form `--anchor=TARGET`.
pub(super) fn is_anchor(arg: &str) -> bool {
    arg == "--anchor" || arg.starts_with("--anchor=")
}

/// The target of the `--anchor` at `args[i]` ([`is_anchor`]) and the number of arguments it takes, or
/// why it is refused.
pub(super) fn anchor_arg(args: &[String], i: usize) -> Result<(String, usize), String> {
    let (target, used) = match args[i].strip_prefix("--anchor=") {
        Some(target) => (Some(target), 1),
        None => (args.get(i + 1).map(String::as_str), 2),
    };
    match target {
        Some(target) if !target.starts_with("--") && !target.trim().is_empty() => {
            Ok((target.to_string(), used))
        }
        _ => Err("`--anchor` needs a target: --anchor path, --anchor path#symbol, --anchor doc.md#heading or --anchor doc.md#@segment".to_string()),
    }
}

/// The refusal of `--project` after the box key: it is a flag of `box`, before the key.
pub(super) fn project_flag(verb: &str) -> String {
    format!(
        "--project is not a flag of `{verb}`; give it before the box key: \
         codescout box --project <dir> <key> {verb}"
    )
}

/// Whether `arg` is the JSON slot of a write verb: the JSON itself (it starts with `{`) or the
/// path of a file that holds it (it starts with `@`, as `codescout call` takes it). An entry named
/// by a fragment that starts with `@` cannot be given as a bare argument.
pub(super) fn is_json_arg(arg: &str) -> bool {
    let t = arg.trim_start();
    t.starts_with('{') || t.starts_with('@')
}

/// Store `value` as the value of `flag` in `slot`. A flag given twice keeps its last value, and
/// `notes` says which one was used: the write is not refused for it (adr 4df52ae14).
pub(super) fn take_last(
    slot: &mut Option<String>,
    flag: &str,
    value: &str,
    notes: &mut Vec<String>,
) {
    if let Some(first) = slot.replace(value.to_string()) {
        notes.push(format!(
            "`{flag}` was given twice; used the last, {}, and not {}",
            super::read::clipped(value),
            super::read::clipped(&first)
        ));
    }
}

/// The note for a flag that is the last argument and so has no value: it is ignored, and what the
/// write then lacks is what its own refusal names.
pub(super) fn no_value_note(flag: &str) -> String {
    format!("`{flag}` had no value; ignored")
}

/// Whether `arg` is an `--attach` flag: `--attach F` or the one-argument form `--attach=F`.
pub(super) fn is_attach(arg: &str) -> bool {
    arg == "--attach" || arg.starts_with("--attach=")
}

/// The value of the `--attach` at `args[i]` ([`is_attach`]) and the number of arguments it takes.
/// `--attach=F` holds its value. For `--attach F`, a value that starts with `--` is the next flag,
/// not a path: it is left to be read as a flag. An `--attach` with no value is ignored, with the note
/// of [`no_value_note`]. `add` and `edit` read `--attach` through it.
pub(super) fn attach_arg(
    args: &[String],
    i: usize,
    notes: &mut Vec<String>,
) -> (Option<String>, usize) {
    if let Some(path) = args[i].strip_prefix("--attach=") {
        if path.is_empty() {
            notes.push(no_value_note("--attach"));
            return (None, 1);
        }
        return (Some(path.to_string()), 1);
    }
    match args.get(i + 1) {
        Some(path) if !path.starts_with("--") => (Some(path.clone()), 2),
        _ => {
            notes.push(no_value_note("--attach"));
            (None, 1)
        }
    }
}

/// The note for arguments a verb has no use for: they are ignored, and `how` says where what they
/// may have meant goes.
pub(super) fn ignored_note(words: &[&str], how: &str) -> String {
    format!("ignored {}: {how}", super::read::clipped(&words.join(" ")))
}

/// `arg` as the flag of a declared field: the declared spelling of the name (read without case), its
/// type, and the value of the `--name=value` form.
fn field_flag<'a, 'd>(
    arg: &'a str,
    declared: &'d BTreeMap<String, FieldType>,
) -> Option<(&'d str, &'d FieldType, Option<&'a str>)> {
    let flag = arg.strip_prefix("--")?;
    let (name, value) = match flag.split_once('=') {
        Some((name, value)) => (name, Some(value)),
        None => (flag, None),
    };
    let (declared, ty) = declared
        .iter()
        .find(|(d, _)| d.eq_ignore_ascii_case(name))?;
    Some((declared, ty, value))
}

/// Put the word of one field flag into `fields`: a list field takes one element per flag, a number
/// field takes a number, any other keeps the last word and says so.
fn take_field(
    fields: &mut Map<String, Value>,
    name: &str,
    ty: &FieldType,
    word: &str,
    notes: &mut Vec<String>,
) {
    if matches!(ty, FieldType::List | FieldType::Ref { many: true, .. }) {
        let list = fields
            .entry(name)
            .or_insert_with(|| Value::Array(Vec::new()));
        if let Value::Array(items) = list {
            items.push(json!(word));
        }
        return;
    }
    // A word that is no number stays a string, so the writer refuses it and names the type.
    let value = match ty {
        FieldType::Number => serde_json::from_str::<serde_json::Number>(word)
            .map_or_else(|_| json!(word), Value::Number),
        _ => json!(word),
    };
    if let Some(first) = fields.insert(name.to_string(), value) {
        let first = first
            .as_str()
            .map_or_else(|| first.to_string(), str::to_string);
        notes.push(format!(
            "`--{name}` was given twice; used the last, {}, and not {}",
            super::read::clipped(word),
            super::read::clipped(&first)
        ));
    }
}

/// Add the field flags to the `fields` of the input. A field that both give is refused, as a title
/// is. A `fields` that is no object is left for [`entry_of`] to refuse.
fn merge_field_flags(
    obj: &mut Map<String, Value>,
    flags: Map<String, Value>,
) -> Result<(), Refusal> {
    if flags.is_empty() {
        return Ok(());
    }
    let slot = obj.entry("fields").or_insert(Value::Null);
    if slot.is_null() {
        *slot = Value::Object(Map::new());
    }
    let Value::Object(given) = slot else {
        return Ok(());
    };
    for (name, value) in flags {
        if given.contains_key(&name) {
            return Err(Refusal::new(format!(
                "`--{name}` and the JSON input both give the {name}; give it once"
            )));
        }
        given.insert(name, value);
    }
    Ok(())
}

/// The fields the target of an `add` declares: those of the collection, or of every collection of a
/// box that has several, since the kind that picks one is not read yet. A collection that cannot be
/// loaded declares none here.
pub(super) fn declared_fields(
    root: &Path,
    aimed: &super::names::Aim,
) -> BTreeMap<String, FieldType> {
    let targets = match aimed {
        super::names::Aim::Collection(target) => vec![target.clone()],
        super::names::Aim::Box { collections, .. } => {
            collections.iter().map(ToString::to_string).collect()
        }
    };
    targets
        .iter()
        .filter_map(|target| load_collection_lenient(root, target).ok())
        .flat_map(|loaded| loaded.schema().fields.clone())
        .collect()
}

/// Parse one declared field flag and its value, accepting `--field <name>=<value>` and
/// `--field=<name>=<value>` as an unadvertised repair when `<name>` is declared and the collection
/// does not declare a field literally named `field`. Returns
/// `(declared_name, type, value, args_consumed, via_field_flag)`.
pub(super) fn parse_field_flag<'a, 'd>(
    flag: &'a str,
    next: Option<&'a str>,
    declared: &'d BTreeMap<String, FieldType>,
) -> Option<(&'d str, &'d FieldType, Option<&'a str>, usize, bool)> {
    if let Some((name, ty, joined)) = field_flag(flag, declared) {
        let (word, used) = match (joined, next) {
            (Some(word), _) => (Some(word), 1),
            (None, Some(word)) if !word.starts_with("--") => (Some(word), 2),
            _ => (None, 1),
        };
        return Some((name, ty, word.filter(|w| !w.trim().is_empty()), used, false));
    }
    let (pair, used) = if flag == "--field" {
        (next.filter(|w| !w.starts_with("--"))?, 2)
    } else {
        (flag.strip_prefix("--field=")?, 1)
    };
    let (raw_name, raw_val) = pair.split_once('=')?;
    let (name, ty) = declared
        .iter()
        .find(|(d, _)| d.eq_ignore_ascii_case(raw_name))?;
    Some((
        name,
        ty,
        (!raw_val.trim().is_empty()).then_some(raw_val),
        used,
        true,
    ))
}

/// The teaching note emitted when `--field <name>=<value>` is accepted for a declared field.
pub(super) fn field_repair_note(name: &str, value: &str) -> String {
    let clipped = super::read::clipped(value);
    format!("read `--field {name}={clipped}` as `--{name} {clipped}`")
}

/// Consume one declared field flag and its value, using the same rules for add and promote.
pub(super) fn consume_field_flag(
    fields: &mut Map<String, Value>,
    flag: &str,
    next: Option<&str>,
    declared: &BTreeMap<String, FieldType>,
    notes: &mut Vec<String>,
) -> Option<usize> {
    let (name, ty, word, used, via_field_flag) = parse_field_flag(flag, next, declared)?;
    match word {
        Some(word) => {
            take_field(fields, name, ty, word, notes);
            if via_field_flag {
                notes.push(field_repair_note(name, word));
            }
        }
        None => notes.push(no_value_note(&format!("--{name}"))),
    }
    Some(used)
}

/// `arg` as a revisit flag of `add`: `--revisit_by` or `--revisit_when` (`-` for `_` and the `=`
/// form too), as the key it sets and its value when it is the `=` form. Both are reserved names, so
/// no collection declares them as fields and [`field_flag`] never reads them.
pub(super) fn revisit_flag(arg: &str) -> Option<(&'static str, Option<&str>)> {
    let flag = arg.strip_prefix("--")?;
    let (name, value) = match flag.split_once('=') {
        Some((name, value)) => (name, Some(value)),
        None => (flag, None),
    };
    let name = name.replace('-', "_").to_ascii_lowercase();
    ["revisit_by", "revisit_when"]
        .into_iter()
        .find(|key| *key == name)
        .map(|key| (key, value))
}

/// Read the arguments of `add`. `--<field> V` or `--<field>=V` sets a field of `declared`;
/// `--revisit_by D` and `--revisit_when E` set those keys of the entry, which no collection
/// declares. A flag
/// given twice keeps its last value (a list field keeps each), a flag without its value
/// and any other argument are ignored; each says so in `notes`. `--text` is read by
/// [`text_arg_for`], with the body as the one text field: a lone `-` or text is the body. A field
/// of `declared` named after it keeps its name. `--project` (a flag of `box`, which goes before the
/// key and is moved there when it names a directory) and an `--anchor` without its target are
/// refused.
fn add_args(
    args: &[String],
    declared: &BTreeMap<String, FieldType>,
    notes: &mut Vec<String>,
) -> Result<AddArgs, String> {
    let mut a = AddArgs::default();
    let mut rest: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--title" | "--kind" | "--status" => {
                let slot = match arg {
                    "--title" => &mut a.title,
                    "--kind" => &mut a.kind,
                    _ => &mut a.status,
                };
                match args.get(i + 1) {
                    Some(value) => take_last(slot, arg, value, notes),
                    None => notes.push(no_value_note(arg)),
                }
                i += 2;
            }
            "--text" => {
                let declared_name = |name: &str| declared.contains_key(name);
                let (text, used) = text_arg_keeping(args, i, Some("body"), &declared_name, notes)?;
                a.texts.push(text);
                i += used;
            }
            _ if is_anchor(arg) => {
                let (target, used) = anchor_arg(args, i)?;
                a.anchors.push(target);
                i += used;
            }
            _ if is_attach(arg) => {
                let (path, used) = attach_arg(args, i, notes);
                a.attach.extend(path);
                i += used;
            }
            "--tag" => {
                match args.get(i + 1).map(|v| v.trim()).filter(|v| !v.is_empty()) {
                    Some(value) => a.tags.push(value.to_string()),
                    None => notes.push(no_value_note("--tag")),
                }
                i += 2;
            }
            _ if arg.starts_with("--tag=") => {
                let value = arg.split_once('=').map_or("", |(_, v)| v.trim());
                if value.is_empty() {
                    notes.push(no_value_note("--tag"));
                } else {
                    a.tags.push(value.to_string());
                }
                i += 1;
            }
            "-" => {
                if a.json_from_stdin || a.json.is_some() {
                    return Err(DUPLICATE_JSON.into());
                }
                a.json_from_stdin = true;
                i += 1;
            }
            "--hidden" => {
                a.hidden = true;
                i += 1;
            }
            "--encoded" => {
                a.encoded = true;
                i += 1;
            }
            "--project" => return Err(project_flag("add")),
            _ if revisit_flag(arg).is_some() => {
                let (key, inline) = revisit_flag(arg).expect("matched by the guard");
                let (word, used) = match (inline, args.get(i + 1)) {
                    (Some(word), _) => (Some(word), 1),
                    (None, Some(next)) if !next.starts_with("--") => (Some(next.as_str()), 2),
                    _ => (None, 1),
                };
                match word.filter(|w| !w.trim().is_empty()) {
                    Some(word) => {
                        let ty = if key == "revisit_by" {
                            FieldType::Date
                        } else {
                            FieldType::Scalar
                        };
                        take_field(&mut a.fields, key, &ty, word, notes);
                        notes.push(format!(
                            "read `--{key} {}` as `fields.{key}`",
                            super::read::clipped(word)
                        ));
                    }
                    None => notes.push(no_value_note(&format!("--{key}"))),
                }
                i += used;
            }
            _ => {
                if let Some(used) = consume_field_flag(
                    &mut a.fields,
                    arg,
                    args.get(i + 1).map(String::as_str),
                    declared,
                    notes,
                ) {
                    i += used;
                } else if arg == "--field" || arg.starts_with("--field=") {
                    if declared.is_empty() {
                        return Err(
                            "`--field` cannot set a field: this collection declares no fields"
                                .into(),
                        );
                    }
                    let names: Vec<String> = declared.keys().map(|n| format!("--{n}")).collect();
                    return Err(format!(
                        "`--field` requires a declared field as `--<field> <value>` (declared: {})",
                        names.join(", ")
                    ));
                } else if let Some((bare_key, used)) =
                    crate::librarian::kg::hydrate::parse_distinct_from_cli_arg(args, i)?
                {
                    if !a.distinct_from.contains(&bare_key) {
                        a.distinct_from.push(bare_key);
                    }
                    i += used;
                } else if let Some((_, raw_rel, raw_target, used)) =
                    crate::librarian::kg::hydrate::parse_rel_cli_arg(args, i, false)?
                {
                    a.relations.push((raw_rel, raw_target));
                    i += used;
                } else {
                    rest.push(arg);
                    i += 1;
                }
            }
        }
    }
    if rest.first().is_some_and(|r| is_json_arg(r)) {
        if a.json_from_stdin {
            return Err(DUPLICATE_JSON.into());
        }
        a.json = Some(rest.remove(0).to_string());
    }
    if !rest.is_empty() {
        let mut flags = String::from("the title, kind, status and --tag are flags");
        if !declared.is_empty() {
            let names: Vec<String> = declared.keys().map(|n| format!("--{n}")).collect();
            flags = format!("{flags}, as are the fields {}", names.join(", "));
        }
        notes.push(ignored_note(
            &rest,
            &format!("{flags}, and the body goes in the JSON or in `--text body -`"),
        ));
    }
    if a.hidden && a.attach.is_empty() {
        notes.push("`--hidden` applies to `--attach`, and no `--attach` was given; ignored".into());
        a.hidden = false;
    }
    Ok(a)
}

/// The refusal of a second JSON input of `add` or `edit`.
const DUPLICATE_JSON: &str = "duplicate JSON input: give one JSON object, `@file`, or `-` on stdin";

/// One JSON object from `raw`, which came from `origin` (`"stdin"` or the first argument).
fn parse_object(raw: &str, origin: &str) -> Result<Map<String, Value>, Refusal> {
    let value: Value = serde_json::from_str(raw).map_err(|e| Refusal {
        reason: if origin == "stdin" {
            format!("the input on stdin is not JSON ({e}); send one JSON object")
        } else if let Some(path) = origin.strip_prefix('@') {
            format!("the file `{path}` is not JSON ({e}); give one JSON object")
        } else {
            format!(
                "the first argument starts with `{{` but is not JSON ({e}); give one JSON \
                 object, or send the JSON on stdin"
            )
        },
        hint: parse_error_hint("doc", raw, &e),
    })?;
    match value {
        Value::Object(map) => Ok(map),
        _ => Err(Refusal::new("the input must be one JSON object")),
    }
}

/// The input object of a write verb: the JSON (from the first argument, or from stdin when
/// `json_on_stdin`), checked for control characters decoded from escapes unless `--encoded`, then
/// the flags, then each `--text` source.
fn input_of(src: &Source<'_>, stdin: &mut dyn Read) -> Result<Map<String, Value>, Refusal> {
    check_stdin_use(src.json_on_stdin, src.texts)?;
    let mut obj = match src.json {
        Some(raw) => match raw.trim_start().strip_prefix('@') {
            // A path: the file holds the JSON, as `codescout call` reads `@file`.
            Some(path) => {
                let text = std::fs::read_to_string(path).map_err(|e| {
                    Refusal::new(format!(
                        "cannot read the file `{path}` ({e}); give the path of a JSON file after `@`"
                    ))
                })?;
                parse_object(&text, raw.trim_start())?
            }
            None => parse_object(raw, "argument")?,
        },
        None if src.json_on_stdin => {
            let raw = read_source("-", stdin)?;
            if raw.trim().is_empty() {
                return Err(Refusal::new(src.none_given));
            }
            parse_object(&raw, "stdin")?
        }
        None => Map::new(),
    };
    if !src.encoded {
        if let Some(hit) = find_control_escape(&Value::Object(obj.clone())) {
            let (reason, hint) = guard_refusal("doc", &hit);
            return Err(Refusal {
                reason,
                hint: Some(hint),
            });
        }
    }
    for flag in &src.flags {
        let Some(value) = flag.value else { continue };
        let key = flag.key;
        let taken = obj.contains_key(key) || flag.alias.is_some_and(|a| obj.contains_key(a));
        if taken {
            return Err(Refusal::new(format!(
                "`{}` and the JSON input both give the {key}; give it once",
                flag.flag
            )));
        }
        obj.insert(key.to_string(), json!(value));
    }
    let mut value = Value::Object(obj);
    for text in src.texts {
        let body = read_text(text, stdin).map_err(|reason| Refusal {
            hint: inline_hint(src, &text.field, &text.source),
            reason,
        })?;
        apply_text(&mut value, &text.field, body, &text.source)?;
    }
    match value {
        Value::Object(obj) => Ok(obj),
        _ => unreachable!("the input stays an object"),
    }
}

/// The hint of a `--text FIELD SOURCE` whose file cannot be read, when the verb takes FIELD inline:
/// a text given there inline is read as a path, so the hint names the flag that takes it as written.
/// `None` for stdin (`-`) and for a field no flag of the verb gives.
fn inline_hint(src: &Source<'_>, field: &str, source: &str) -> Option<String> {
    if source == "-" {
        return None;
    }
    let field = field.strip_prefix('/').unwrap_or(field);
    let flag = src
        .flags
        .iter()
        .find(|f| f.key == field || f.alias == Some(field))?;
    let how = if flag.flag.starts_with("--") {
        format!("pass `{} <text>`", flag.flag)
    } else {
        format!("write it as {}", flag.flag)
    };
    Some(format!(
        "`--text {field} SOURCE` reads SOURCE as a file, or stdin for `-`; to give the {field} \
         inline, {how}"
    ))
}

/// The keys an entry object of `add` may hold.
const ENTRY_KEYS: &str =
    "entry_kind (or kind), title, body, status, fields, tags, distinct_from, relations";

/// The entry `add` files, as its input gave it.
#[derive(Debug, Clone, PartialEq)]
struct AddEntry {
    kind: Option<String>,
    title: String,
    body: String,
    status: Option<String>,
    fields: Option<Value>,
    tags: Vec<String>,
    /// Structural relations `(raw_rel, raw_target)` from JSON `relations` and `--rel` / shorthands.
    relations: Vec<(String, String)>,
    /// The `--anchor` targets; only an entry of a kind the box anchors takes them.
    anchors: Vec<String>,
    /// The keys of live entries this one is declared different from (`distinct_from` of the JSON).
    distinct_from: Vec<String>,
    /// The files of `--attach`, checked ([`super::files::check_sources`]).
    attach: Vec<std::path::PathBuf>,
    /// `--hidden`: they go to `.hidden/<entry-key>/`.
    hidden: bool,
}

/// The keys an entry object of `add` may hold, as [`ENTRY_KEYS`] lists them.
const ENTRY_KEY_NAMES: [&str; 9] = [
    "entry_kind",
    "kind",
    "title",
    "body",
    "status",
    "fields",
    "tags",
    "distinct_from",
    "relations",
];

/// A declared field, or `revisit_by` or `revisit_when`, given at the top level of the object of
/// `add` or `edit` (`own` are the keys the verb has itself): moved under `fields`, where the verb
/// reads it, with one `notes` line for each. A key that is also under `fields` is refused: the
/// reading never overwrites. A key that is neither is left in `obj` for the caller to refuse.
pub(super) fn move_under_fields(
    obj: &mut Map<String, Value>,
    own: &[&str],
    declared: &BTreeSet<String>,
    notes: &mut Vec<String>,
) -> Result<(), Refusal> {
    let moving: Vec<String> = obj
        .keys()
        .filter(|k| {
            !own.contains(&k.as_str())
                && (declared.contains(*k) || matches!(k.as_str(), "revisit_by" | "revisit_when"))
        })
        .cloned()
        .collect();
    let Some(first) = moving.first() else {
        return Ok(());
    };
    let mut fields = match obj.remove("fields") {
        None | Some(Value::Null) => Map::new(),
        Some(Value::Object(m)) => m,
        Some(_) => {
            return Err(Refusal::new(format!(
                "`fields` must be a JSON object to take `{first}`"
            )))
        }
    };
    if let Some(twice) = moving.iter().find(|k| fields.contains_key(*k)) {
        return Err(Refusal::new(format!(
            "`{twice}` is given both at the top level and under `fields`; give it once"
        )));
    }
    for key in moving {
        if let Some(value) = obj.remove(&key) {
            notes.push(format!("moved `{key}` under `fields`"));
            fields.insert(key, value);
        }
    }
    obj.insert("fields".to_string(), Value::Object(fields));
    Ok(())
}

/// The entry of `obj`, or the refusal of what breaks the contract of `add`: a key that is not one of
/// the entry's keys, and a field that is missing, empty or not a string. A declared field or a revisit
/// key at the top level is read as under `fields` first ([`move_under_fields`]).
fn entry_of(
    obj: &Map<String, Value>,
    declared: &BTreeSet<String>,
    notes: &mut Vec<String>,
) -> Result<AddEntry, Refusal> {
    let mut read = obj.clone();
    move_under_fields(&mut read, &ENTRY_KEY_NAMES, declared, notes)?;
    let obj = &read;
    if let Some(other) = obj.keys().find(|k| !ENTRY_KEY_NAMES.contains(&k.as_str())) {
        return Err(Refusal::new(format!(
            "`{other}` is not a key of an entry; the keys are: {ENTRY_KEYS}"
        )));
    }
    let text = |name: &str| -> Result<Option<String>, Refusal> {
        match obj.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) if !s.trim().is_empty() => Ok(Some(s.clone())),
            Some(_) => Err(Refusal::new(format!(
                "`{name}` is missing or empty; it must be a non-empty string"
            ))),
        }
    };
    let kind = match (text("entry_kind")?, text("kind")?) {
        (Some(a), Some(b)) if a != b => {
            return Err(Refusal::new(format!(
                "`entry_kind` ({a}) and `kind` ({b}) name two kinds; give one"
            )))
        }
        (a, b) => a.or(b),
    };
    let title = text("title")?.ok_or_else(|| {
        Refusal::new("`title` is missing or empty; it must be a non-empty string")
    })?;
    // A missing body is the entry template's skeleton: the lifecycle writer fills a blank body.
    let body = text("body")?.unwrap_or_default();
    let status = match obj.get("status") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(_) => return Err(Refusal::new("`status` must be a string when given")),
    };
    let fields = match obj.get("fields") {
        None | Some(Value::Null) => None,
        Some(v @ Value::Object(_)) => Some(v.clone()),
        Some(_) => {
            return Err(Refusal::new(
                "`fields` must be a JSON object such as {\"direction\": \"box\"}",
            ))
        }
    };
    let tags = match obj.get("tags") {
        None | Some(Value::Null) => Vec::new(),
        Some(value) => serde_json::from_value(value.clone()).map_err(|_| {
            Refusal::new("`tags` must be an array of strings, such as [\"system\"]")
        })?,
    };
    let distinct_from = match obj.get("distinct_from") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(items)) => items
            .iter()
            .map(|v| v.as_str().map(str::to_string))
            .collect::<Option<Vec<String>>>()
            .ok_or_else(|| Refusal::new("`distinct_from` must be an array of entry keys"))?,
        Some(_) => return Err(Refusal::new(
            "`distinct_from` must be an array of entry keys, such as [\"2026-11-01-the-other\"]",
        )),
    };
    let relations = match obj.get("relations") {
        None | Some(Value::Null) => Vec::new(),
        Some(v) => crate::librarian::kg::hydrate::parse_json_relation_map(v, "relations")
            .map_err(Refusal::new)?,
    };
    Ok(AddEntry {
        kind,
        title: title.trim().to_string(),
        body,
        status,
        fields,
        tags,
        relations,
        anchors: Vec::new(),
        distinct_from,
        attach: Vec::new(),
        hidden: false,
    })
}

/// The entry `args` and `stdin` describe, with the files of `--attach` checked against the
/// checkout `root` ([`super::files::check_sources`]), or the refusal of the input.
fn parse(
    root: &Path,
    args: &[String],
    declared: &BTreeMap<String, FieldType>,
    stdin: &mut dyn Read,
    notes: &mut Vec<String>,
) -> Result<AddEntry, Refusal> {
    let a = add_args(args, declared, notes)?;
    let mut input = input_of(&a.source(), stdin)?;
    merge_field_flags(&mut input, a.fields.clone())?;
    let names: BTreeSet<String> = declared.keys().cloned().collect();
    let mut entry = entry_of(&input, &names, notes)?;
    for tag in a.tags {
        if !entry.tags.contains(&tag) {
            entry.tags.push(tag);
        }
    }
    entry.relations.extend(a.relations);
    for df in a.distinct_from {
        if !entry.distinct_from.contains(&df) {
            entry.distinct_from.push(df);
        }
    }
    entry.anchors = a.anchors;
    if !a.attach.is_empty() {
        entry.attach = super::files::check_sources(root, &a.attach)?;
        entry.hidden = a.hidden;
        notes.extend(super::files::root_relative_notes(root, &a.attach));
    }
    Ok(entry)
}

/// Why an `add` of `args` and `stdin` would be refused by a root ledger with the schema `schema`, asked
/// before the ledger exists ([`super::skeleton::before_first_add`]): the input is read as [`add`] reads
/// it, and the entry is rendered as the lifecycle writer renders it, with no file written. It is never
/// stricter than the add. What needs the files of the repository or of the box (a `--rel` target, a key
/// that is taken, a file contract or an entry template of the readme) is left to the add.
pub(super) fn first_add_refusal(
    root: &Path,
    args: &[String],
    schema: &CollectionSchema,
    stdin: &mut dyn Read,
) -> Option<Refusal> {
    use crate::librarian::lifecycle::write::{new_entry_with_stem, NewEntry};
    let mut entry = match parse(root, args, &schema.fields, stdin, &mut Vec::new()) {
        Ok(entry) => entry,
        Err(refused) => return Some(refused),
    };
    // The add teaches the ledger the kind `memory` and completes the entry, so both are done here too.
    let mut schema = schema.clone();
    if entry.kind.as_deref() == Some("memory") {
        schema = memory_setup(&schema, None).map_or(schema, |m| m.next);
        defer_memory(&schema, &mut entry);
    }
    let schema = &schema;
    let kinds = schema.entry_kinds.join(", ");
    let Some(kind) = entry.kind.as_deref().or_else(|| schema.default_kind()) else {
        return Some(Refusal::new(format!(
            "no entry kind was given; name one with `--kind`; the root ledger takes: {kinds}"
        )));
    };
    if !schema.entry_kinds.iter().any(|k| k == kind) {
        return Some(Refusal::new(format!(
            "`{kind}` is no entry kind of the root ledger; it takes: {kinds}"
        )));
    }
    let mut fields = match entry.fields.take() {
        Some(Value::Object(m)) => m,
        _ => Map::new(),
    };
    // As the add does it: a proposal with no date and no event waits for its ruling.
    if entry.status.as_deref() == Some("proposed")
        && schema.statuses.get("proposed")
            == Some(&crate::librarian::lifecycle::schema::StatusClass::Deferred)
        && !(fields.contains_key("revisit_by") || fields.contains_key("revisit_when"))
    {
        fields.insert("revisit_when".to_string(), json!("ruling on proposal"));
    }
    // The door's own check of the call: the shape of a date and of the keys of the entry itself, which
    // the door takes out of `fields` before it renders.
    let call = json!({
        "action": "create", "collection": super::new::ROOT_LEDGER, "kind": kind, "title": entry.title,
        "extra": fields,
    });
    if let Err(e) = crate::librarian::tools::artifact::preflight(&call) {
        return Some(refusal_of(e));
    }
    let mut own = |name: &str| {
        fields
            .remove(name)
            .and_then(|v| v.as_str().map(str::to_string))
    };
    let (valid, revisit_when, stem) = (own("valid"), own("revisit_when"), own("fixed_stem"));
    let revisit_by = own("revisit_by").and_then(|d| d.parse().ok());
    let input = NewEntry {
        entry_kind: kind,
        title: &entry.title,
        status: entry.status.as_deref(),
        tags: entry.tags,
        valid: valid.as_deref(),
        revisit_by,
        revisit_when: revisit_when.as_deref(),
        fields: fields.into_iter().collect(),
        body: Some(&entry.body),
    };
    let today = chrono::Utc::now().date_naive();
    let dir = &format!("docs/boxes/{}", super::new::ROOT_LEDGER);
    if let Err(problems) = new_entry_with_stem(schema, dir, None, &input, today, "-", stem) {
        let problems: Vec<String> = problems.iter().map(ToString::to_string).collect();
        return Some(Refusal::new(format!(
            "the entry cannot be created: {}",
            problems.join("; ")
        )));
    }
    if !entry.hidden {
        let any = super::files::ANY_KEY;
        if let Err(r) = super::files::refuse_ignored_attach(root, dir, any, &entry.attach) {
            return Some(r);
        }
    }
    if entry.anchors.is_empty() {
        return None;
    }
    let anchored = schema.anchored();
    if !anchored.contains(&kind) {
        return Some(Refusal::new(format!(
            "`--anchor` is only for a kind the root ledger anchors ({}), and this entry is of kind `{kind}`",
            anchored.join(", ")
        )));
    }
    crate::librarian::lifecycle::anchor::prepare_with_notes(root, &entry.anchors)
        .err()
        .map(|e| Refusal::new(e.to_string()))
}

/// The refusal of a write on a box that cannot be found: a key that is no key, a key no folder holds
/// a readme for, or one that two folders hold. It is the first refusal of every write verb, before
/// the input is read, so the caller learns what is wrong with the box first and not that the body of
/// an entry for a box that is not there is missing. A box that exists but cannot be read whole is
/// left to the box functions, which refuse it in their own words.
pub(super) fn unknown_box(root: &Path, key: &str) -> Option<Refusal> {
    use crate::librarian::lifecycle::collection::CollectionLoadError as E;
    match load_collection_lenient(root, key) {
        Err(e @ (E::BadKey(_) | E::NotFound(_) | E::Ambiguous { .. })) => Some(Refusal {
            reason: e.to_string(),
            hint: Some("`codescout box` lists the boxes".to_string()),
        }),
        _ => None,
    }
}

/// The context of `cli::open_ctx` for the project at `root`.
pub(super) async fn context_of(root: &Path) -> Result<crate::librarian::tools::ToolContext> {
    let opts = crate::cli::CommonOpts {
        project: Some(root.to_path_buf()),
        json: false,
        no_color: true,
    };
    crate::cli::open_ctx(&opts).await
}

/// The size of an entry against the cap of its box, from the answer of a box function (or the extra
/// fields built from it): `(bytes, entry_cap)`, only when the box has a cap. A box without one has no
/// size to name, so its answer prints and carries nothing more than before.
fn size_of(answer: &Value) -> Option<(u64, u64)> {
    Some((answer["bytes"].as_u64()?, answer["entry_cap"].as_u64()?))
}

/// The line `bytes: <used> of <cap>` for the size of `answer`, with its line break, or nothing for a box
/// without a cap.
fn size_line(answer: &Value) -> String {
    size_of(answer)
        .map(|(used, cap)| format!("bytes: {used} of {cap}\n"))
        .unwrap_or_default()
}

/// One `understood: <line>` line for each value of `answer["understood"]` (a `ref` value the write
/// read as a bare key), or nothing when it has none. Under `--json` the array itself is the answer's.
fn understood_lines(answer: &Value) -> String {
    answer["understood"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|line| format!("understood: {line}\n"))
        .collect()
}

/// Optional write-time shortlist lines (`possible_conflicts: ...`, `peer_activity: ...`, and
/// `candidate_links: ...`), emitted only when non-empty.
fn shortlist_lines(answer: &Value) -> String {
    let mut out = String::new();
    for (field, label) in [
        ("possible_conflicts", "possible_conflicts"),
        ("candidate_links", "candidate_links"),
    ] {
        if let Some(items) = answer[field].as_array().filter(|a| !a.is_empty()) {
            let formatted: Vec<String> = items
                .iter()
                .map(|c| {
                    format!(
                        "[[{}/{}]] ({:?}, {})",
                        c["collection"].as_str().unwrap_or_default(),
                        c["key"].as_str().unwrap_or_default(),
                        c["title"].as_str().unwrap_or_default(),
                        c["why"].as_str().unwrap_or_default()
                    )
                })
                .collect();
            out.push_str(&format!("{label}: {}\n", formatted.join(", ")));
        }
    }
    if let Some(items) = answer["peer_activity"].as_array().filter(|a| !a.is_empty()) {
        let formatted: Vec<String> = items
            .iter()
            .filter_map(|v| {
                serde_json::from_value::<crate::librarian::kg::overlay::PeerActivityItem>(v.clone())
                    .ok()
                    .map(|p| p.render_compact())
            })
            .collect();
        if !formatted.is_empty() {
            out.push_str(&format!("peer_activity: {}\n", formatted.join(", ")));
        }
    }
    out
}

/// The JSON fields `bytes` and `entry_cap` of `answer`, or `Null` for a box without a cap: the `extra`
/// of [`changed`] and [`pending_answer_with`].
fn size_fields(answer: &Value) -> Value {
    match size_of(answer) {
        Some((used, cap)) => json!({"bytes": used, "entry_cap": cap}),
        None => Value::Null,
    }
}

/// The answer of a `now`, `edit` or `close` that wrote and recorded: the key of the entry and the
/// pending line (`--json`: `"commit": null` and `"pending": true`), with the keys of `extra` (an object)
/// added to the `--json` answer. A size in `extra` ([`size_fields`]) is printed on the line after the
/// key.
fn pending_answer_with(
    json: bool,
    key: &str,
    entry_key: &str,
    rel: &str,
    extra: &Value,
) -> Outcome {
    let stdout = if json {
        let mut v = json!({"schema_version": super::READ_SCHEMA_VERSION, "done": true, "box": key, "key": entry_key, "path": rel, "commit": null, "pending": true});
        if let (Value::Object(map), Value::Object(more)) = (&mut v, extra) {
            map.extend(more.clone());
        }
        format!("{v}\n")
    } else {
        format!(
            "{entry_key}\n{}{}{}{PENDING}\n",
            size_line(extra),
            understood_lines(extra),
            shortlist_lines(extra)
        )
    };
    Outcome { code: 0, stdout }
}

/// `codescout box <key> add <args>` in the checkout `root`, through the librarian door: read the
/// input, open the context of `cli::open_ctx`, take the project write lock once for every door
/// call, and file the entry ([`file`]). What the commit step did goes to
/// stderr; `reason` gets the words of a failed commit step for the usage row (a refusal's reason is
/// on the first line of the answer).
pub async fn add(
    root: &Path,
    key: &str,
    args: &[String],
    json: bool,
    stdin: &mut dyn Read,
    reason: &mut String,
    rec: &Recorder,
) -> Result<Outcome> {
    // A box of several collections files by the kind, so the input is read before the box is
    // known; any other target is checked first, so a wrong key is said before the input is read.
    let aimed = super::names::aim(root, key);
    if let super::names::Aim::Collection(target) = &aimed {
        if let Some(r) = unknown_box(root, target) {
            return Ok(refused(json, &r));
        }
    }
    let mut parse_notes = Vec::new();
    let declared = declared_fields(root, &aimed);
    let entry = match parse(root, args, &declared, stdin, &mut parse_notes) {
        Ok(entry) => entry,
        Err(r) => return Ok(refused(json, &r)),
    };
    let target = match aimed {
        super::names::Aim::Collection(target) => target,
        super::names::Aim::Box { key: b, .. } => {
            let scope = b
                .split('/')
                .map(Key::parse)
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            match route_add(root, &scope, entry.kind.as_deref()) {
                Ok(address) => {
                    parse_notes.push(match &entry.kind {
                        Some(kind) => format!(
                            "filed in {address}, the collection of box {b} that declares the kind {kind}"
                        ),
                        None => format!("filed in {address}, the one collection of box {b}"),
                    });
                    address.to_string()
                }
                Err(r) => return Ok(refused(json, &r)),
            }
        }
    };
    let key = target.as_str();
    if entry.hidden {
        if let Some(wt) = linked_worktree(root) {
            return Ok(refused(
                json,
                &super::files::hidden_in_worktree(key, "add", &wt),
            ));
        }
    }
    let ctx = context_of(root).await?;
    let _lock = crate::cli::write_lock::take(&ctx, &format!("box {key} add")).await?;
    let door = LibrarianDoor::new(&ctx)?.with_recorder(rec);
    let out = file(
        &door,
        key,
        &entry,
        json,
        &mut std::io::stderr(),
        reason,
        rec,
    )
    .await;
    // A root-ledger entry with no topic is filed, and the note says what `check` will say about it.
    if filed_without_topic(key, entry.fields.as_ref(), out.code) {
        parse_notes.push(super::root::no_topic_note(
            &super::root::root_topics_in_use(root),
        ));
    }
    // A box with no template refused the call, so a filed entry without a body holds the template.
    if out.code == 0 && entry.body.trim().is_empty() {
        parse_notes.push(unfilled_template_note(key));
    }
    if out.code == 0 && entry.kind.is_none() {
        parse_notes.extend(default_kind_note(root, key));
    }
    Ok(super::read::with_notes(out, &parse_notes, json))
}

/// The note for an `add` with no body in the collection `key`: the entry holds the placeholders of the
/// readme's `## Entry template`, and while its status is open `codescout box <key> check` reports it
/// until it is filled.
fn unfilled_template_note(key: &str) -> String {
    format!(
        "no body was given; filed with the unfilled `## Entry template`; {}",
        super::check::fill_hint(key, "<entry>")
    )
}

/// The note for an `add` that named no kind in the collection `key` and was filed as the kind of the
/// readme's `default_kind`: it names the kind and the key, and says how to name another. A collection
/// without the key has none: it asked for the kind, or has only one.
fn default_kind_note(root: &Path, key: &str) -> Option<String> {
    let loaded = load_collection(root, key).ok()?;
    let schema = &loaded
        .tree
        .collections
        .iter()
        .find(|c| c.dir == loaded.dir)?
        .schema;
    let kind = schema.default_kind.as_deref()?;
    Some(format!(
        "no kind was given; filed as `{kind}`, the `default_kind` of box `{key}`; `--kind` names another"
    ))
}

/// Whether an `add` with `code` filed an entry with the `fields` given in the root ledger `key`, and
/// none of them is a topic: the case `codescout box check` reports later and the note names now.
fn filed_without_topic(key: &str, fields: Option<&Value>, code: i32) -> bool {
    code == 0 && key == super::new::ROOT_LEDGER && super::topics::topics_named(fields).is_none()
}

/// Days a memory without `--status` waits in its deferred status before its `revisit_by` falls due.
const MEMORY_REVISIT_DAYS: i64 = 90;

/// What `add --kind memory` changed in the readme of a box that did not declare the kind.
struct ReadmeSetup {
    /// The readme, repo-relative.
    rel: String,
    /// One line per change, as the answer says them.
    changes: Vec<String>,
    /// The readme `extra` that puts the changed keys back.
    undo: Value,
}

/// The readme `extra` that lets the box take `memory` ([`StatusClass::word`] names the classes), the one
/// line of the answer for each change, and the schema as the readme will then read. `None` when the
/// box declares the kind, and for a readme that names its types: it declares no type key itself.
/// `anchored_kinds` keeps every kind that held anchors: an empty list means
/// `decision` only.
fn memory_setup(
    schema: &CollectionSchema,
    statuses_in_order: Option<Map<String, Value>>,
) -> Option<MemorySetup> {
    use crate::librarian::lifecycle::schema::StatusClass;
    if !schema.types.is_empty() {
        return None;
    }
    let mut next = schema.clone();
    let mut extra = Map::new();
    let mut undo = Map::new();
    let mut changes = Vec::new();
    if !schema.entry_kinds.iter().any(|k| k == "memory") {
        undo.insert("entry_kinds".into(), json!(schema.entry_kinds));
        next.entry_kinds.push("memory".to_string());
        extra.insert("entry_kinds".into(), json!(next.entry_kinds));
        changes.push("added `memory` to entry_kinds".to_string());
        if next.anchored_kinds.is_empty() && next.entry_kinds.iter().any(|k| k == "decision") {
            next.anchored_kinds.push("decision".to_string());
        }
        if !next.anchored_kinds.iter().any(|k| k == "memory") {
            // An absent or empty list is restored by deleting the key (`null`).
            undo.insert(
                "anchored_kinds".into(),
                if schema.anchored_kinds.is_empty() {
                    Value::Null
                } else {
                    json!(schema.anchored_kinds)
                },
            );
            next.anchored_kinds.push("memory".to_string());
            extra.insert("anchored_kinds".into(), json!(next.anchored_kinds));
            changes.push("added `memory` to anchored_kinds".to_string());
        }
        if !next.statuses.values().any(|c| *c == StatusClass::Deferred) {
            // The door replaces a nested value whole: the map is sent in the order the readme has it.
            let old = statuses_in_order.unwrap_or_else(|| {
                next.statuses
                    .iter()
                    .map(|(name, class)| (name.clone(), json!(class.word())))
                    .collect()
            });
            undo.insert("statuses".into(), Value::Object(old.clone()));
            let mut all = old;
            all.insert("kept".to_string(), json!("deferred"));
            next.statuses
                .insert("kept".to_string(), StatusClass::Deferred);
            extra.insert("statuses".into(), Value::Object(all));
            changes.push("added the status `kept: deferred`".to_string());
        }
    }
    // A box that lists its own memory kinds shows a memory only when `memory` is one of them.
    if !next.memory_kinds.is_empty() && !next.memory_kinds.iter().any(|k| k == "memory") {
        undo.insert("memory_kinds".into(), json!(schema.memory_kinds));
        next.memory_kinds.push("memory".to_string());
        extra.insert("memory_kinds".into(), json!(next.memory_kinds));
        changes.push("added `memory` to memory_kinds".to_string());
    }
    (!changes.is_empty()).then(|| MemorySetup {
        extra: Value::Object(extra),
        undo: Value::Object(undo),
        changes,
        next,
    })
}

/// What [`memory_setup`] decided: the readme `extra` to write, the `extra` that puts the readme back,
/// the answer line of each change and the schema as the readme will then read.
struct MemorySetup {
    extra: Value,
    undo: Value,
    changes: Vec<String>,
    next: CollectionSchema,
}

/// The `statuses` of the readme at `root`/`dir` in the order the file has them.
fn statuses_in_file_order(root: &Path, dir: &str) -> Option<Map<String, Value>> {
    let text = std::fs::read_to_string(root.join(dir).join("readme.md")).ok()?;
    let (fm, _) = crate::markdown::frontmatter::parse(&text).ok()?;
    match fm?.extra.get("statuses")? {
        Value::Object(map) => Some(map.clone()),
        _ => None,
    }
}

/// `doc(update)` of the readme of the collection folder `dir` (repo-relative), by its readme key
/// `[[<box>-<collection>]]`: each key of `extra` replaces its frontmatter value, a `null` deletes it.
async fn update_readme(door: &dyn DocDoor, dir: &str, extra: &Value) -> Result<Value> {
    let Some(Ok(placed)) = crate::librarian::lifecycle::layout::place(&format!("{dir}/readme.md"))
    else {
        anyhow::bail!("{dir} is no collection folder below docs/boxes/<box>/<collection>");
    };
    door.call(json!({
        "action": "update",
        "id": format!("[[{}]]", placed.address.readme_key()),
        "patch": {"extra": extra},
    }))
    .await
}

/// Make the box take `memory` when `entry` is one and the readme lacks the kind (written through
/// `door`, never committed by `add`), and start a memory given no `--status` in the first deferred
/// status of the readme with `revisit_by` [`MEMORY_REVISIT_DAYS`] days out. Returns the readme change.
async fn set_up_memory(
    door: &dyn DocDoor,
    dir: &str,
    schema: &mut CollectionSchema,
    entry: &mut AddEntry,
) -> Result<Option<ReadmeSetup>, Refusal> {
    let mut setup = None;
    if let Some(m) = memory_setup(schema, statuses_in_file_order(door.root(), dir)) {
        update_readme(door, dir, &m.extra)
            .await
            .map_err(refusal_of)?;
        *schema = m.next;
        setup = Some(ReadmeSetup {
            rel: format!("{dir}/readme.md"),
            changes: m.changes,
            undo: m.undo,
        });
    }
    defer_memory(schema, entry);
    Ok(setup)
}

/// The first status and the `revisit_by` of a memory given no `--status` ([`set_up_memory`]).
fn defer_memory(schema: &CollectionSchema, entry: &mut AddEntry) {
    if entry.status.is_some() {
        return;
    }
    let deferred = schema
        .statuses
        .iter()
        .find(|(_, c)| **c == crate::librarian::lifecycle::schema::StatusClass::Deferred)
        .map(|(name, _)| name.clone());
    if let Some(name) = deferred {
        let due = chrono::Local::now().date_naive() + chrono::Duration::days(MEMORY_REVISIT_DAYS);
        let mut fields = match entry.fields.take() {
            Some(Value::Object(m)) => m,
            _ => Map::new(),
        };
        fields
            .entry("revisit_by")
            .or_insert_with(|| json!(due.to_string()));
        entry.fields = Some(Value::Object(fields));
        entry.status = Some(name);
    }
}

/// Convert a path from a document write reply into a checkout-relative path.
/// Windows replies can serialize a canonical verbatim path with forward slashes.
fn created_repo_path(root: &Path, reported: &str) -> String {
    #[cfg(windows)]
    let native = reported.replace('/', "\\");
    #[cfg(windows)]
    let path = Path::new(&native);
    #[cfg(not(windows))]
    let path = Path::new(reported);

    let path = crate::util::fs::strip_verbatim(path);
    let root = crate::util::fs::strip_verbatim(root);
    path.strip_prefix(&root)
        .map(crate::util::fs::to_forward_slash)
        .unwrap_or_else(|_| reported.to_string())
}

/// The collection inside `scope` (a box key, or a box key and the keys of a group below it) that
/// `add` files an entry of `kind` in: the one collection that declares `kind`; with no kind, the
/// scope's only collection. Any other case is a refusal that names `codescout box <address> add`
/// for each collection it could be. A collection that cannot be loaded declares no kind here.
pub(super) fn route_add(
    root: &Path,
    scope: &[Key],
    kind: Option<&str>,
) -> Result<Address, Refusal> {
    let scope_name = scope.iter().map(Key::as_str).collect::<Vec<_>>().join("/");
    let collections: Vec<Address> = collection_addresses(root)
        .into_iter()
        .filter(|a| a.is_within(scope))
        .collect();
    let commands = |list: &[&Address]| -> String {
        list.iter()
            .map(|a| format!("codescout box {a} add"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let all: Vec<&Address> = collections.iter().collect();
    let Some(kind) = kind else {
        return match all.as_slice() {
            [one] => Ok((*one).clone()),
            [] => Err(Refusal::new(format!(
                "box `{scope_name}` holds no collection, so there is nowhere to file the entry"
            ))),
            many => Err(Refusal {
                reason: format!(
                    "box `{scope_name}` holds {} collections and the entry names no kind",
                    many.len()
                ),
                hint: Some(format!(
                    "give --kind K, or name the collection: {}",
                    commands(many)
                )),
            }),
        };
    };
    let declares: Vec<&Address> = collections
        .iter()
        .filter(|a| {
            load_collection_lenient(root, &a.to_string())
                .is_ok_and(|loaded| loaded.schema().entry_kinds.iter().any(|k| k == kind))
        })
        .collect();
    match declares.as_slice() {
        [one] => Ok((*one).clone()),
        [] => Err(Refusal {
            reason: format!("no collection of box `{scope_name}` declares the kind `{kind}`"),
            hint: Some(format!(
                "`codescout box {scope_name} help` lists the kinds of each; or name the collection: {}",
                commands(&all)
            )),
        }),
        many => Err(Refusal {
            reason: format!(
                "{} collections of box `{scope_name}` declare the kind `{kind}`",
                many.len()
            ),
            hint: Some(format!("name the collection: {}", commands(many))),
        }),
    }
}

/// File `entry` in the box `key` through `door` ([`file_entry`]), then commit it when the readme
/// says `commit: new-entries`, saying what the commit step did on `notes`. The exit code is 0, or 1
/// when a commit was attempted and failed (`reason` gets its words), or 2 for a refusal.
async fn file(
    door: &dyn DocDoor,
    key: &str,
    entry: &AddEntry,
    json: bool,
    notes: &mut dyn Write,
    reason: &mut String,
    rec: &Recorder,
) -> Outcome {
    let root = door.root();
    let guard = BranchGuard::new(root);
    guard.before_write();
    // Read before the entry is filed, as a script verb's run does: the files of the box folder
    // before (a created file must be new) and its commit rule. A box that cannot be loaded is
    // `file_entry`'s refusal to word.
    let mut entry_template: Option<String> = None;
    let mut resolved_address: Option<String> = None;
    let plan = match load_collection(root, key) {
        Ok(loaded) => {
            // No body asks for the readme's entry template; a box without one has nothing to give.
            if entry.body.trim().is_empty() && loaded.template.is_none() {
                return refused(
                    json,
                    &Refusal::new(format!(
                        "`body` is missing, and box `{key}` has no `## Entry template` to stand in for it; give the body with `--text body -`"
                    )),
                );
            }
            entry_template = loaded.template.clone();
            resolved_address = Some(loaded.address.to_string());
            let schema = loaded
                .tree
                .collections
                .iter()
                .find(|c| c.dir == loaded.dir)
                .map(|node| node.schema.clone());
            match (schema, files_in(root, &loaded.dir)) {
                (Some(schema), Ok(before)) => Some((loaded.dir.clone(), schema, before)),
                (_, Err(e)) => return refused(json, &Refusal::new(one_line(&e))),
                (None, Ok(_)) => None,
            }
        }
        Err(_) => None,
    };
    // The kind the entry is filed as: the one it names, or the box's default kind. The door refuses
    // an add that names none in a box without a default.
    let kind: Option<String> = plan.as_ref().and_then(|(_, schema, _)| {
        entry
            .kind
            .as_deref()
            .or_else(|| schema.default_kind())
            .map(str::to_string)
    });
    // The hidden files of the contract of that kind: the only ones whose hash a hidden attach commits.
    let hashed: Vec<String> = match (&plan, kind.as_deref()) {
        (Some((_, schema, _)), Some(kind)) => super::contract::hashed_names(schema, kind).to_vec(),
        _ => Vec::new(),
    };
    // A hidden attach commits the hash file, so git must not ignore it: asked before `.gitignore` changes.
    if let (true, true, Some((dir, _, _))) = (
        entry.hidden,
        super::files::hashes_any(&entry.attach, &hashed),
        &plan,
    ) {
        if let Err(r) = super::files::refuse_ignored_hash(root, dir, super::files::ANY_KEY) {
            return refused(json, &r);
        }
    }
    // The file contract of the readme: a status it binds is set only on an entry that keeps it,
    // the files of `--attach` counted. Asked before `.gitignore` changes, so a refusal writes nothing.
    // The seam in `file_entry_in` asks again and gets the same list.
    let planned = super::contract::planned_files(&entry.attach, entry.hidden);
    if let (Some((dir, schema, _)), Some(kind)) = (&plan, kind.as_deref()) {
        let title = format!("{:?}", entry.title);
        let write = super::contract::StatusWrite {
            box_key: key,
            verb: "add",
            dir,
            entry: &title,
            entry_key: None,
            kind,
            status: entry
                .status
                .as_deref()
                .unwrap_or_else(|| schema.initial_for(kind)),
            attach_via: None,
        };
        if let Err(r) = super::contract::gate(root, schema, &write, &planned) {
            return refused(json, &r);
        }
    }
    // `--hidden` needs git to ignore the box's `.hidden/`: check read-only before filing, and only
    // write `.gitignore` (`prepare_hidden`) after all entry checks and filing pass.
    if let (true, Some((dir, _, _))) = (entry.hidden, &plan) {
        if let Err(r) = super::files::check_hidden(root, dir) {
            return refused(json, &r);
        }
    }
    // A committed file that git ignores would be forced into the commit: refused before filing.
    if let (false, Some((dir, _, _))) = (entry.hidden, &plan) {
        let any = super::files::ANY_KEY;
        if let Err(r) = super::files::refuse_ignored_attach(root, dir, any, &entry.attach) {
            return refused(json, &r);
        }
    }
    // A memory takes its kind and its first status from the readme: a box without the kind is
    // set up here, and the answer names the change.
    let mut entry = entry.clone();
    let mut plan = plan;
    let mut readme_setup = None;
    if entry.kind.as_deref() == Some("memory") {
        if let Some((dir, schema, _)) = plan.as_mut() {
            match set_up_memory(door, dir, schema, &mut entry).await {
                Ok(setup) => readme_setup = setup,
                Err(r) => return refused(json, &r),
            }
        }
    }
    if let Some((_, schema, _)) = &plan {
        if entry.status.as_deref() == Some("proposed")
            && schema.statuses.get("proposed")
                == Some(&crate::librarian::lifecycle::schema::StatusClass::Deferred)
        {
            let has_revisit = entry
                .fields
                .as_ref()
                .and_then(Value::as_object)
                .is_some_and(|m| m.contains_key("revisit_by") || m.contains_key("revisit_when"));
            if !has_revisit {
                let mut fields = match entry.fields.take() {
                    Some(Value::Object(m)) => m,
                    _ => Map::new(),
                };
                fields.insert("revisit_when".to_string(), json!("ruling on proposal"));
                entry.fields = Some(Value::Object(fields));
            }
        }
    }
    let mut rel_understood: Vec<String> = Vec::new();
    if let (Some((_, schema, _)), Some(kind)) = (&plan, kind.as_deref()) {
        if !entry.relations.is_empty() || !schema.relations.is_empty() {
            if !entry.relations.is_empty() && entry.body.trim().is_empty() {
                entry.body = entry_template.unwrap_or_default();
            }
            let effective_status = entry
                .status
                .as_deref()
                .map(|raw| schema.status_named(raw).map_or(raw, |(target, _)| target))
                .unwrap_or_else(|| schema.initial_for(kind));
            let box_addr = resolved_address.as_deref().unwrap_or(key);
            let overlay_ctx_opt = door.overlay_context();
            match crate::librarian::kg::hydrate::validate_and_apply_relations_on_add(
                root,
                box_addr,
                schema,
                &entry.title,
                kind,
                effective_status,
                &entry.body,
                &entry.relations,
                overlay_ctx_opt.as_ref(),
            ) {
                Ok((spliced_body, notes)) => {
                    entry.body = spliced_body;
                    rel_understood = notes;
                }
                Err(witness) => {
                    let (w_reason, w_hint) = witness.to_reason_and_hint();
                    let refusal = Refusal {
                        reason: w_reason,
                        hint: Some(w_hint),
                    };
                    if let Some(setup) = &readme_setup {
                        let dir = setup.rel.strip_suffix("/readme.md").unwrap_or(&setup.rel);
                        if let Err(why) = update_readme(door, dir, &setup.undo).await {
                            rec.note_written(&setup.rel);
                            let mut out = refused(
                                json,
                                &Refusal {
                                    reason: format!(
                                        "{}; the readme {} keeps its changes ({}) because putting it back failed: {}",
                                        refusal.reason,
                                        setup.rel,
                                        setup.changes.join("; "),
                                        one_line(&why)
                                    ),
                                    hint: refusal.hint,
                                },
                            );
                            out.code = 1;
                            return out;
                        }
                    }
                    return refused(json, &refusal);
                }
            }
        }
    }
    let entry = &entry;
    let new = NewBoxEntry {
        kind: entry.kind.as_deref(),
        title: &entry.title,
        body: &entry.body,
        status: entry.status.as_deref(),
        fields: entry.fields.as_ref(),
        tags: &entry.tags,
    };
    let filed = if entry.anchors.is_empty() {
        let ctx = AddContext {
            anchors: &[],
            distinct_from: &entry.distinct_from,
            planned: &planned,
            ..AddContext::default()
        };
        file_entry_in(door, key, &new, &ctx).await
    } else {
        file_decision(
            door,
            key,
            &new,
            &entry.anchors,
            &entry.distinct_from,
            &planned,
        )
        .await
    };
    let mut created = match filed {
        Ok(created) => created,
        Err(e) => {
            let mut refusal = refusal_of(e);
            if refusal.hint.is_none() {
                if let (Some((_, schema, _)), Some(kind)) = (&plan, kind.as_deref()) {
                    let fields_map: BTreeMap<String, Value> = entry
                        .fields
                        .as_ref()
                        .and_then(Value::as_object)
                        .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
                        .unwrap_or_default();
                    let missing = crate::librarian::lifecycle::entry::missing_required_entry_fields(
                        schema,
                        kind,
                        &fields_map,
                    );
                    if let Some(hint) = required_field_flag_hint(&missing) {
                        refusal.hint = Some(hint);
                    }
                }
            }
            // A refusal writes nothing: the readme goes back to what it was before the set-up.
            if let Some(setup) = &readme_setup {
                let dir = setup.rel.strip_suffix("/readme.md").unwrap_or(&setup.rel);
                if let Err(why) = update_readme(door, dir, &setup.undo).await {
                    rec.note_written(&setup.rel);
                    let mut out = refused(
                        json,
                        &Refusal {
                            reason: format!(
                                "{}; the readme {} keeps its changes ({}) because putting it back failed: {}",
                                refusal.reason,
                                setup.rel,
                                setup.changes.join("; "),
                                one_line(&why)
                            ),
                            hint: refusal.hint,
                        },
                    );
                    out.code = 1;
                    return out;
                }
            }
            return refused(json, &refusal);
        }
    };
    if !rel_understood.is_empty() {
        let mut combined: Vec<String> = created["understood"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        for note in rel_understood {
            if !combined.contains(&note) {
                combined.push(note);
            }
        }
        created["understood"] = json!(combined);
    }
    // A `doc(create)` answer may name the file by `abs_path`; the derived path of an opted-in
    // checkout names it by its git-root-relative `rel_path` only (E4c-2): `created_path` reads
    // either.
    let abs = crate::memory::intent::boxes::created_path(root, &created);
    let rel = created_repo_path(root, &abs);
    let entry_key = created["key"].as_str().map_or_else(
        || {
            let name = rel.rsplit('/').next().unwrap_or(&rel);
            name.strip_suffix(".md").unwrap_or(name).to_string()
        },
        str::to_string,
    );
    // A split `add` filed child entries beside the index entry: this run created them too, so the
    // commit takes them and the answer names them.
    let children: Vec<(String, String)> = created["children"]
        .as_array()
        .map(|all| {
            all.iter()
                .map(|c| {
                    (
                        c["key"].as_str().unwrap_or_default().to_string(),
                        created_repo_path(root, c["path"].as_str().unwrap_or_default()),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    // All entry checks and filing passed: now settle `.hidden/` in `.gitignore` before copying
    // hidden attachments.
    let mut gitignore_added = false;
    let mut hidden_failed: Option<super::files::HiddenError> = None;
    if let (true, Some((dir, _, _))) = (entry.hidden, &plan) {
        match super::files::prepare_hidden_after_write(root, dir) {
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
                hidden_failed = Some(err);
            }
        }
    }
    // The files of `--attach` go beside the filed entry. A batched box's flush records entries
    // only, so there the committed files get their own git line; elsewhere they join the entry.
    let batched = plan
        .as_ref()
        .is_some_and(|(_, schema, _)| schema.commit == CommitMode::Batched);
    let attach = (!entry.attach.is_empty()).then(|| {
        if let Some(err) = hidden_failed {
            return super::files::AttachStep::failed_hidden(root, err);
        }
        let dir = plan.as_ref().map_or_else(
            || rel.rsplit_once('/').map_or("", |(d, _)| d).to_string(),
            |(dir, _, _)| dir.clone(),
        );
        super::files::attach_step(
            root,
            &dir,
            &entry_key,
            &entry.attach,
            entry.hidden,
            &hashed,
            gitignore_added,
        )
    });
    let mut created_rels = vec![rel.clone()];
    created_rels.extend(children.iter().map(|(_, rel)| rel.clone()));
    if let (Some(a), false) = (&attach, batched) {
        created_rels.extend(a.committed());
    }
    rec.note_written(&rel);
    for (_, child_rel) in &children {
        rec.note_written(child_rel);
    }
    if let Some(a) = &attach {
        for p in a.committed() {
            rec.note_written(&p);
        }
    }
    if let Some(setup) = &readme_setup {
        rec.note_written(&setup.rel);
    }
    guard.wrote(&created_rels);
    if let Some(a) = &attach {
        a.tell(&guard);
    }
    if let Some(setup) = &readme_setup {
        guard.carries(&setup.rel);
    }
    let mut pending = false;
    let mut code = match plan {
        Some((dir, schema, before)) => {
            let run = VerbRun {
                code: 0,
                created: created_rels.clone(),
                before,
                stdout_tail: String::new(),
                stderr_tail: String::new(),
            };
            let landing = Landing {
                root,
                dir: &dir,
                schema: &schema,
                key,
                verb: "add",
                rec,
                lock: Lock::Held,
                guard: &guard,
            };
            match record_or_commit(&landing, Writes::Created(&run)) {
                Step::Commit(result) => {
                    *reason = commit_reason(&result);
                    conclude(result, &run, notes)
                }
                Step::Pending => {
                    pending = true;
                    0
                }
                // The entry is filed: a record that failed is said, never a `NOT DONE`.
                Step::NotRecorded(why) => {
                    say_not_recorded(notes, &guard, key, "add", &why, &created_rels);
                    0
                }
                Step::Line => 0,
            }
        }
        None => 0,
    };
    guard.say(notes);
    let mut done = json!({"schema_version": super::READ_SCHEMA_VERSION, "done": true, "box": key, "key": entry_key, "path": rel});
    if pending {
        done["pending"] = json!(true);
    }
    if let (Some((used, cap)), Value::Object(map)) = (size_of(&created), &mut done) {
        map.insert("bytes".into(), json!(used));
        map.insert("entry_cap".into(), json!(cap));
    }
    if let Some(split) = created["split"].as_str() {
        done["split"] = json!(split);
        done["children"] = json!(children
            .iter()
            .map(|(k, p)| json!({"key": k, "path": p}))
            .collect::<Vec<_>>());
    }
    if !created["related"].is_null() {
        done["related"] = created["related"].clone();
    }
    if !created["understood"].is_null() {
        done["understood"] = created["understood"].clone();
    }
    if !created["possible_conflicts"].is_null() {
        done["possible_conflicts"] = created["possible_conflicts"].clone();
    }
    if !created["peer_activity"].is_null() {
        done["peer_activity"] = created["peer_activity"].clone();
    }
    if !created["candidate_links"].is_null() {
        done["candidate_links"] = created["candidate_links"].clone();
    }
    let attach_lines = attach.as_ref().map(|a| {
        let (lines, fields) = a.answer(key, &entry_key, batched, &guard);
        if let Value::Object(done) = &mut done {
            done.extend(fields);
        }
        lines
    });
    // The entry is filed and the copy was refused: exit 1, naming the entry.
    let attach_failed = attach
        .as_ref()
        .and_then(|a| a.failed.as_ref())
        .map(|r| Refusal {
            reason: format!(
                "the entry {entry_key} is filed ({rel}) without its files: {}",
                r.reason
            ),
            hint: r.hint.clone(),
        });
    if let Some(r) = &attach_failed {
        code = 1;
        done["done"] = json!(false);
        done["not_done"] = json!(r.reason);
        if let Some(hint) = &r.hint {
            done["hint"] = json!(hint);
        }
    }
    let readme_line = readme_setup
        .as_ref()
        .map(|s| guard.commit_line(key, "readme", "memory", &[s.rel.as_str()]));
    if let (Some(s), Some(line)) = (&readme_setup, &readme_line) {
        done["readme"] = json!({
            "path": s.rel,
            "changes": s.changes,
            "commit": line.as_ref().ok(),
        });
    }
    let stdout = if json {
        format!("{done}\n")
    } else {
        let mut text = match &attach_failed {
            Some(r) => refused(false, r).stdout,
            None => String::new(),
        };
        text.push_str(&format!("{entry_key}\n{}", size_line(&created)));
        for line in attach_lines.iter().flatten() {
            text.push_str(&format!("{line}\n"));
        }
        if let (Some(s), Some(line)) = (&readme_setup, &readme_line) {
            for change in &s.changes {
                text.push_str(&format!("readme {}: {change}\n", s.rel));
            }
            match line {
                Ok(line) => text.push_str(&format!("{line}\n")),
                // The refusal of the entry names the readme too.
                Err(_) if guard.refuses() => {}
                Err(why) => text.push_str(&format!("{why}\n")),
            }
        }
        if let Some(split) = created["split"].as_str() {
            let keys: Vec<&str> = children.iter().map(|(k, _)| k.as_str()).collect();
            text.push_str(&format!("split: {split}: {}\n", keys.join(", ")));
        }
        if let Some(related) = created["related"].as_array() {
            let named: Vec<String> = related
                .iter()
                .map(|r| {
                    format!(
                        "{} [{}]",
                        r["key"].as_str().unwrap_or_default(),
                        r["why"].as_str().unwrap_or_default()
                    )
                })
                .collect();
            text.push_str(&format!(
                "related: {}; read them before you leave this entry as a second one\n",
                named.join(", ")
            ));
        }
        text.push_str(&understood_lines(&created));
        text.push_str(&shortlist_lines(&created));
        if pending {
            text.push_str(&format!("{PENDING}\n"));
        }
        text
    };
    Outcome { code, stdout }
}

/// A hint naming the exact `--<field> <value>` flag for each missing required field, or `None`
/// when none are missing. Shared by `add` and `promote` so callers learn the canonical
/// `--<field> <value>` form.
pub(super) fn required_field_flag_hint(
    missing: &[crate::librarian::lifecycle::entry::EntryProblem],
) -> Option<String> {
    use crate::librarian::lifecycle::entry::EntryProblem;
    use crate::librarian::lifecycle::schema::FieldType;

    let flags: Vec<String> = missing
        .iter()
        .filter_map(|p| match p {
            EntryProblem::FieldRequired { field, expected } => {
                let flag = match expected {
                    FieldType::Enum(values) => match values.first() {
                        Some(first) => format!("`--{field} <value>` (e.g. `--{field} {first}`)"),
                        None => format!("`--{field} <value>`"),
                    },
                    _ => format!("`--{field} <value>`"),
                };
                Some(flag)
            }
            _ => None,
        })
        .collect();
    (!flags.is_empty()).then(|| {
        format!(
            "pass {} on the command line (or under `fields` in JSON)",
            flags.join(", ")
        )
    })
}

/// A refusal of [`file_entry`] as the command line words it: a live duplicate with the remedy to
/// update that entry instead, a refusal of `doc` with its message and hint, any other failure on one
/// line.
pub(super) fn refusal_of(e: anyhow::Error) -> Refusal {
    if let Some(dup) = e.downcast_ref::<LiveDuplicate>() {
        return Refusal::new(format!(
            "{dup}; do not file it again, update that entry instead"
        ));
    }
    if let Some(near) = e.downcast_ref::<NearDuplicate>() {
        let bk = near.box_key.as_str();
        let keys: Vec<String> = near
            .matches
            .iter()
            .map(|m| format!("\"{}\"", m.key))
            .collect();
        let flags: Vec<String> = near
            .matches
            .iter()
            .map(|m| format!("--distinct-from {}", m.key))
            .collect();
        let first_match = near.matches.first();
        let first = first_match.map(|m| m.key.as_str()).unwrap_or("<old>");
        let first_is_decision = first_match.and_then(|m| m.kind.as_deref()) == Some("decision");
        let flag_str = flags.join(" ");
        let json_str = keys.join(", ");
        let hint = match near.verb {
            NearVerb::Add => {
                let mut options: Vec<String> = Vec::new();
                if near.can_supersede_in_box {
                    options.push(format!(
                        "supersede it with `codescout box {bk} supersede {first} --title <title> --text body -`"
                    ));
                } else if first_is_decision {
                    if let Some(coll) = first_match.and_then(|m| m.collection.as_deref()) {
                        options.push(format!(
                            "supersede it in `{coll}` with `codescout box {coll} supersede {first} --title <title> --text body -`"
                        ));
                    }
                }
                if near.has_proposed {
                    options.push(format!(
                        "file as a proposal with `codescout box {bk} add --status proposed --conflicts-with {first} ...`"
                    ));
                }
                options.push(format!(
                    "declare it orthogonal with `{flag_str}` (or {{\"distinct_from\": [{json_str}]}} in its JSON)"
                ));
                options.join(", ")
            }
            NearVerb::Edit => {
                let subj = near.subject.as_deref().unwrap_or("<entry>");
                if near.has_proposed {
                    format!(
                        "declare it orthogonal with `codescout box {bk} edit {subj} {flag_str}` (or {{\"distinct_from\": [{json_str}]}} in JSON), or move to a proposal with `codescout box {bk} edit {subj} --status proposed --conflicts-with {first}`"
                    )
                } else {
                    format!(
                        "declare it orthogonal with `codescout box {bk} edit {subj} {flag_str}` (or {{\"distinct_from\": [{json_str}]}} in JSON)"
                    )
                }
            }
            NearVerb::Close => {
                let subj = near.subject.as_deref().unwrap_or("<entry>");
                let st = near.target_status.as_deref().unwrap_or("adopted");
                format!(
                    "declare it orthogonal first with `codescout box {bk} edit {subj} {flag_str}`, then close it with `codescout box {bk} close {subj} {st}`"
                )
            }
            NearVerb::Reaffirm => {
                let subj = near.subject.as_deref().unwrap_or("<entry>");
                format!(
                    "declare it orthogonal with `codescout box {bk} reaffirm {subj} {flag_str}`"
                )
            }
            NearVerb::Supersede => {
                let olds = near.subject.as_deref().unwrap_or("<old>");
                format!(
                    "declare it orthogonal with `codescout box {bk} supersede {olds} {flag_str} --title <title> --text body -` (or {{\"distinct_from\": [{json_str}]}} in JSON)"
                )
            }
        };
        return Refusal {
            reason: near.to_string(),
            hint: Some(hint),
        };
    }
    if let Some(r) = e.downcast_ref::<RecoverableError>() {
        return Refusal {
            reason: r.message.clone(),
            hint: r.guidance.as_ref().map(|g| g.text().to_string()),
        };
    }
    Refusal::new(one_line(&e))
}

/// The answer of a `now`, `edit` or `close` that wrote: the key of the entry, the size of the entry
/// against the cap of its box when the extra fields carry one ([`size_fields`]) and the line to commit it
/// ([`BranchGuard::commit_line`]). The write is done, so a path or key that no one-line command can
/// carry is said, not printed broken, and so is the refusal of a spent branch.
fn changed(
    json: bool,
    key: &str,
    verb: &str,
    entry_key: &str,
    rels: &[&str],
    extra: Value,
    guard: &BranchGuard<'_>,
) -> Outcome {
    let commit = guard.commit_line(key, verb, entry_key, rels);
    let path = rels.first().copied().unwrap_or_default();
    let with_extra = |mut v: Value| {
        if let (Value::Object(map), Value::Object(more)) = (&mut v, &extra) {
            map.extend(more.clone());
        }
        v
    };
    // A `status` in `extra` (an `edit` that moved the entry) follows the key: `<key>; status <s>`.
    let first = match extra["status"].as_str() {
        Some(s) => format!("{entry_key}; status {s}"),
        None => entry_key.to_string(),
    };
    let stdout = match (json, &commit) {
        (true, Ok(line)) => format!(
            "{}\n",
            with_extra(
                json!({"schema_version": super::READ_SCHEMA_VERSION, "done": true, "box": key, "key": entry_key, "path": path, "commit": line})
            )
        ),
        (true, Err(why)) => format!(
            "{}\n",
            with_extra(
                json!({"schema_version": super::READ_SCHEMA_VERSION, "done": true, "box": key, "key": entry_key, "path": path, "commit": null, "commit_not_printed": why})
            )
        ),
        (false, Ok(line)) => format!(
            "{first}\n{}{}{}{line}\n",
            size_line(&extra),
            understood_lines(&extra),
            shortlist_lines(&extra)
        ),
        (false, Err(why)) => format!(
            "{first}\n{}{}{}no commit line: {why}\n",
            size_line(&extra),
            understood_lines(&extra),
            shortlist_lines(&extra)
        ),
    };
    Outcome { code: 0, stdout }
}

/// The arguments of `supersede` and `reaffirm`, before any input is read.
#[derive(Debug, Default, PartialEq, Eq)]
struct DecisionArgs {
    /// `supersede`: the keys of the decisions it replaces. `reaffirm`: the one entry.
    names: Vec<String>,
    title: Option<String>,
    anchors: Vec<String>,
    distinct_from: Vec<String>,
    texts: Vec<TextArg>,
    encoded: bool,
    /// `supersede` only: the argument that starts with `{`.
    json: Option<String>,
}

/// The refusal of a flag that the core write verb `verb` does not have, with what does the job:
/// the flags of the verb, or for a reason given as `--note` where the reason goes.
fn unknown_flag(flag: &str, verb: &str) -> String {
    let takes = match (verb, flag.split('=').next().unwrap_or(flag)) {
        ("reaffirm" | "close", "--note" | "--reason" | "--message") => {
            "give the reason as `--text reason -` (on stdin)"
        }
        ("reaffirm", _) => "`reaffirm` takes <entry>, --anchor, --text reason -",
        ("supersede", _) => {
            "`supersede` takes <old>…, --title, --text body -, --anchor, or one JSON object"
        }
        ("close", _) => "`close` takes <entry> <status>, then the reason or `--text reason -`",
        ("now", _) => "`now` takes <entry>, then the text or `--text body -`",
        _ => "`edit` takes --old, --new, --status, --title, --tag, --untag, --text body -, or one JSON object",
    };
    format!("`{flag}` is not a flag of `{verb}`; {takes}")
}

/// `why`, a refusal of a parser of this module; when it is that of [`unknown_flag`] and the flag
/// names a field that the collection `key` declares (or `field` itself, or a topic or tag in a
/// collection with no such field), with the call that sets it instead of the flags of the verb.
fn with_field_remedy(root: &Path, key: &str, why: String) -> String {
    let Some((flag, rest)) = why
        .strip_prefix('`')
        .and_then(|r| r.split_once("` is not a flag of `"))
    else {
        return why;
    };
    let Some((verb, _)) = rest.split_once('`') else {
        return why;
    };
    let Ok(loaded) = load_collection_lenient(root, key) else {
        return why;
    };
    let name = flag.trim_start_matches('-');
    let name = name.split('=').next().unwrap_or(name).replace('-', "_");
    let declared = loaded
        .schema()
        .fields
        .iter()
        .find(|(f, _)| f.replace('-', "_") == name);
    let set = |field: &str, value: &str| {
        let json = format!("'{{\"fields\":{{\"{field}\":{value}}}}}'");
        match verb {
            "edit" => format!("set the field with {json}"),
            "supersede" => format!("put the field in the JSON object: {json}"),
            _ => format!("set the field with `edit <entry> {json}`"),
        }
    };
    const TEXT: &str = "\"…\"";
    let remedy = match declared {
        // The value has the shape of the declared type, so the printed call is not refused.
        Some((field, kind)) => match kind {
            FieldType::Scalar => set(field, TEXT),
            FieldType::List | FieldType::Ref { many: true, .. } => set(field, "[\"…\"]"),
            FieldType::Ref { .. } => set(field, "\"<key>\""),
            FieldType::Number => set(field, "<number>"),
            FieldType::Date => set(field, "\"YYYY-MM-DD\""),
            FieldType::Enum(values) => {
                let first = values.first().map_or("…", String::as_str);
                format!("{} ({kind})", set(field, &format!("\"{first}\"")))
            }
        },
        None if matches!(name.as_str(), "field" | "fields") => set("<name>", TEXT),
        None if name == "revisit_when" => set(&name, TEXT),
        None if name == "revisit_by" => set(&name, "\"YYYY-MM-DD\""),
        // `reaffirm` takes only an entry of an anchored kind: a box with none has no such call.
        None if verb == "edit"
            && name == "anchor"
            && loaded
                .schema()
                .entry_kinds
                .iter()
                .any(|kind| loaded.schema().holds_anchors(kind)) =>
        {
            "add an anchor with `reaffirm <entry> --anchor <target>`".to_string()
        }
        None if matches!(name.as_str(), "topic" | "topics" | "tag" | "tags") => {
            "tag an entry with `edit <entry> --tag <t>`".to_string()
        }
        None => return why,
    };
    format!("`{flag}` is not a flag of `{verb}`; {remedy}")
}

/// Read the arguments of `supersede` (`supersede` is true) or `reaffirm`: the names, `--anchor`
/// (repeatable), `--text`, `--encoded`, and for `supersede` also `--title` and one JSON object. A
/// flag given twice keeps its last value, a flag without its value, a flag the verb does not have
/// and, for `reaffirm`, a second name are ignored; each says so in `notes`. `--text` is read by
/// [`text_arg_for`]: `reaffirm` reads a lone `-` or text as its reason, and `supersede`, which has no
/// one text field, refuses a `--text` without its field and source. `--project` (moved before the
/// key when it names a directory), an `--anchor` without its target and a call with no name are
/// refused.
fn decision_args(
    supersede: bool,
    args: &[String],
    notes: &mut Vec<String>,
) -> Result<DecisionArgs, String> {
    let name = if supersede { "supersede" } else { "reaffirm" };
    let mut a = DecisionArgs::default();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--title" if supersede => {
                match args.get(i + 1) {
                    Some(value) => {
                        let mut slot = a.title.take();
                        take_last(&mut slot, arg, value, notes);
                        a.title = slot;
                    }
                    None => notes.push(no_value_note(arg)),
                }
                i += 2;
            }
            "--text" => {
                let single = if supersede { None } else { Some("reason") };
                let (text, used) = text_arg_for(args, i, single, notes)?;
                a.texts.push(text);
                i += used;
            }
            _ if is_anchor(arg) => {
                let (target, used) = anchor_arg(args, i)?;
                a.anchors.push(target);
                i += used;
            }
            "--encoded" => {
                a.encoded = true;
                i += 1;
            }
            "--project" => return Err(project_flag(name)),
            flag if flag == "--distinct-from" || flag.starts_with("--distinct-from=") => {
                if let Some((bare_key, used)) =
                    crate::librarian::kg::hydrate::parse_distinct_from_cli_arg(args, i)?
                {
                    if !a.distinct_from.contains(&bare_key) {
                        a.distinct_from.push(bare_key);
                    }
                    i += used;
                } else {
                    i += 1;
                }
            }
            flag if flag.starts_with("--") => {
                return Err(unknown_flag(flag, name));
            }
            _ if supersede && is_json_arg(arg) && a.json.is_none() => {
                a.json = Some(arg.to_string());
                i += 1;
            }
            _ => {
                a.names.push(arg.to_string());
                i += 1;
            }
        }
    }
    if a.names.is_empty() {
        return Err(if supersede {
            "`supersede` needs the key of the entry it replaces: codescout box <key> supersede \
             <old>... --title T --text body -"
                .to_string()
        } else {
            "`reaffirm` needs an entry: codescout box <key> reaffirm <entry> …; <entry> is a key, a \
             fragment of a key or a title"
                .to_string()
        });
    }
    if !supersede && a.names.len() > 1 {
        let extra: Vec<&str> = a.names[1..].iter().map(String::as_str).collect();
        notes.push(ignored_note(
            &extra,
            "`reaffirm` takes one entry; ask for each of the others in its own call",
        ));
        a.names.truncate(1);
    }
    Ok(a)
}

/// The entry that a run of the core write verb `verb` names in `args`, read with the verb's own
/// parser, so a flag or a JSON object before the entry does not change the answer: for `supersede`
/// the first `<old>`. `None` for another verb, for refused arguments, and for no name.
pub(super) fn entry_word(verb: &str, args: &[String]) -> Option<String> {
    use rewrite::RewriteVerb;
    match verb {
        "now" => rewrite::entry_word(RewriteVerb::Now, args),
        "edit" => rewrite::entry_word(RewriteVerb::Edit, args),
        "close" => rewrite::entry_word(RewriteVerb::Close, args),
        "reaffirm" | "supersede" => decision_args(verb == "supersede", args, &mut Vec::new())
            .ok()?
            .names
            .into_iter()
            .next(),
        _ => None,
    }
}

/// The decision `supersede` files, as its input gave it.
#[derive(Debug, Clone, PartialEq)]
struct Successor {
    title: String,
    body: String,
    fields: Option<Value>,
    distinct_from: Vec<String>,
}

/// The successor of `obj`: a `title`, an optional `body` (the `**Supersedes:**` lines stand above
/// it, so a supersession may have none), optional `fields`, and optional `distinct_from`.
fn successor_of(obj: &Map<String, Value>) -> Result<Successor, Refusal> {
    if let Some(other) = obj
        .keys()
        .find(|k| !matches!(k.as_str(), "title" | "body" | "fields" | "distinct_from"))
    {
        return Err(Refusal::new(format!(
            "`{other}` is not a key of a supersession; the keys are: title, body, fields, distinct_from \
             (the kind is that of the entry it replaces, and `--anchor` gives the anchors)"
        )));
    }
    let title = match obj.get("title") {
        Some(Value::String(s)) if !s.trim().is_empty() => s.trim().to_string(),
        _ => {
            return Err(Refusal::new(
                "`title` is missing or empty; give the new entry a title: --title T",
            ))
        }
    };
    let body = match obj.get("body") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(_) => return Err(Refusal::new("`body` must be a string")),
    };
    let fields = match obj.get("fields") {
        None | Some(Value::Null) => None,
        Some(v @ Value::Object(_)) => Some(v.clone()),
        Some(_) => return Err(Refusal::new("`fields` must be a JSON object")),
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
            .ok_or_else(|| Refusal::new("`distinct_from` must be an array of entry keys"))?,
        Some(_) => return Err(Refusal::new(
            "`distinct_from` must be an array of entry keys, such as [\"2026-11-01-the-other\"]",
        )),
    };
    Ok(Successor {
        title,
        body,
        fields,
        distinct_from,
    })
}

/// The reason of `reaffirm`: the one key `--text reason -` gives, when it gives one.
fn reason_of_args(a: &DecisionArgs, stdin: &mut dyn Read) -> Result<Option<String>, Refusal> {
    let src = Source {
        json: None,
        flags: Vec::new(),
        texts: &a.texts,
        encoded: a.encoded,
        json_on_stdin: false,
        none_given: "",
    };
    let obj = input_of(&src, stdin)?;
    if let Some(other) = obj.keys().find(|k| k.as_str() != "reason") {
        return Err(Refusal::new(format!(
            "`{other}` is not a field of `reaffirm`; the one field is reason: --text reason -"
        )));
    }
    match obj.get("reason") {
        None => Ok(None),
        Some(Value::String(s)) if !s.trim().is_empty() => Ok(Some(s.clone())),
        Some(_) => Err(Refusal::new(
            "the reason is empty; give the text of the reason, or leave --text out",
        )),
    }
}

/// `codescout box <key> supersede <old>... [--title T] [--text body -] [--anchor TARGET]... [JSON]`
/// in the checkout `root`: read the input, open the context, take the project write lock
/// once for every door call and run [`supersede_through`]. The last parameter
/// is the one of [`add`], which a failed commit step fills; `supersede` commits nothing.
pub async fn supersede(
    root: &Path,
    key: &str,
    args: &[String],
    json: bool,
    stdin: &mut dyn Read,
    _reason: &mut String,
    rec: &Recorder,
) -> Result<Outcome> {
    if let Some(r) = unknown_box(root, key) {
        return Ok(refused(json, &r));
    }
    let mut parse_notes = Vec::new();
    let parsed = decision_args(true, args, &mut parse_notes)
        .map_err(|why| Refusal::from(with_field_remedy(root, key, why)))
        .and_then(|a| {
            let src = Source {
                json: a.json.as_deref(),
                flags: vec![Flag::new("--title", "title", None, &a.title)],
                texts: &a.texts,
                encoded: a.encoded,
                json_on_stdin: a.json.is_none() && a.title.is_none(),
                none_given:
                    "no decision was given: pass --title T (with --text body -), or one JSON \
                         object as an argument or on stdin",
            };
            let mut successor = successor_of(&input_of(&src, stdin)?)?;
            for df in a.distinct_from {
                if !successor.distinct_from.contains(&df) {
                    successor.distinct_from.push(df);
                }
            }
            Ok((a.names, a.anchors, successor))
        });
    let (names, anchors, successor) = match parsed {
        Ok(parsed) => parsed,
        Err(r) => return Ok(refused(json, &r)),
    };
    let ctx = context_of(root).await?;
    let _lock = crate::cli::write_lock::take(&ctx, &format!("box {key} supersede")).await?;
    let door = LibrarianDoor::new(&ctx)?.with_recorder(rec);
    let out = supersede_through(
        &door,
        key,
        &names,
        &anchors,
        &successor,
        json,
        rec,
        &mut std::io::stderr(),
    )
    .await;
    Ok(super::read::with_notes(out, &parse_notes, json))
}

/// What a decision verb reads before it writes: for each box it will write into that says
/// `commit: batched`, the box folder and schema; and the blob each file it may change holds now.
#[derive(Default)]
struct Reach {
    /// Batched boxes by key: their folder and schema.
    plans: BTreeMap<String, (String, CollectionSchema)>,
    /// The blob of each file that exists, in any box, by repo-relative path, or why it could not be read.
    pre: BTreeMap<String, Result<Blob, String>>,
}

impl Reach {
    /// The reach of a verb that writes into the box `key` and changes each of `files` (a box key and
    /// a repo-relative path).
    fn of(root: &Path, key: &str, files: &[(String, String)]) -> Reach {
        let mut reach = Reach::default();
        let boxes: BTreeSet<&str> = std::iter::once(key)
            .chain(files.iter().map(|(b, _)| b.as_str()))
            .collect();
        for b in boxes {
            let batched = load_collection_lenient(root, b).ok().and_then(|loaded| {
                let node = loaded
                    .tree
                    .collections
                    .iter()
                    .find(|c| c.dir == loaded.dir)?;
                (node.schema.commit == CommitMode::Batched)
                    .then(|| (loaded.dir.clone(), node.schema.clone()))
            });
            if let Some(plan) = batched {
                reach.plans.insert(b.to_string(), plan);
            }
        }
        for (b, rel) in files {
            // A batched box keeps the pre-image in the object store, for the record; any other only
            // compares it with what the file holds after a failed call.
            let read = if reach.plans.contains_key(b) {
                batch::blob_of
            } else {
                batch::blob_read
            };
            reach
                .pre
                .insert(rel.clone(), read(root, rel).map_err(|e| format!("{e:#}")));
        }
        reach
    }
}

/// Record what a decision verb wrote, in each batched box it wrote into ([`record_or_commit`]): the
/// new file `new` (a box key and a path; it did not exist) and each of `touched.changed` (a box key
/// and a path; [`Reach::pre`] holds the blob it held before). Answers the paths that no record took,
/// in the order of `new` and `touched.changed`: a box that is not batched, a session with no id, a
/// veto, a file that cannot be recorded (said on `notes`). The commit line names those, and when
/// there are none the write is pending. Each of `touched.unreadable` is said on `notes` (it could not
/// be read to tell whether it changed) and is neither recorded nor answered, so it is on no commit
/// line. The caller prints the notes of `guard` after its answer is made.
#[allow(clippy::too_many_arguments)]
fn land_decision(
    guard: &BranchGuard<'_>,
    root: &Path,
    verb: &str,
    rec: &Recorder,
    notes: &mut dyn Write,
    reach: &Reach,
    new: &[(&str, &str)],
    touched: &Touched,
) -> Vec<String> {
    let mut left: Vec<String> = Vec::new();
    // A file that could not be compared may not have been written: it is said, and on no commit line.
    for (_, rel) in &touched.unreadable {
        let _ = writeln!(notes, "could not read {rel} to tell whether it changed");
    }
    // The files to record in each batched box, in the order they were written.
    let mut groups: Vec<(String, Vec<(String, Blob)>)> = Vec::new();
    let mut take = |b: &str, rel: &str, pre: Blob| match groups.iter_mut().find(|g| g.0 == b) {
        Some(g) => g.1.push((rel.to_string(), pre)),
        None => groups.push((b.to_string(), vec![(rel.to_string(), pre)])),
    };
    for (_, rel) in new {
        rec.note_written(rel);
    }
    for (_, rel) in &touched.changed {
        rec.note_written(rel);
    }
    for &(b, rel) in new {
        match reach.plans.get(b) {
            Some((dir, _)) => match new_file_refusal(root, dir, rel, &BTreeSet::new()) {
                None => take(b, rel, Blob::Absent),
                Some(why) => {
                    say_not_recorded(notes, guard, b, verb, &why, &[]);
                    left.push(rel.to_string());
                }
            },
            None => left.push(rel.to_string()),
        }
    }
    for (b, rel) in &touched.changed {
        let (b, rel) = (b.as_str(), rel.as_str());
        match (reach.plans.contains_key(b), reach.pre.get(rel)) {
            (true, Some(Ok(pre))) => take(b, rel, pre.clone()),
            (true, Some(Err(why))) => {
                say_not_recorded(notes, guard, b, verb, why, &[]);
                left.push(rel.to_string());
            }
            // A batched box whose file was not read before the write: the commit line names it
            // (nothing is lost), and the note says why it is there and not recorded.
            (true, None) => {
                let why = format!("{rel} was not read before the write");
                say_not_recorded(notes, guard, b, verb, &why, &[]);
                left.push(rel.to_string());
            }
            // A box that does not say `commit: batched` records nothing: the commit line is the way.
            (false, _) => left.push(rel.to_string()),
        }
    }
    for (b, items) in groups {
        let Some((dir, schema)) = reach.plans.get(&b) else {
            continue;
        };
        let landing = Landing {
            root,
            dir,
            schema,
            key: &b,
            verb,
            rec,
            lock: Lock::Held,
            guard,
        };
        let rels: Vec<String> = items.iter().map(|(rel, _)| rel.clone()).collect();
        match record_or_commit(&landing, Writes::Changed(&items)) {
            Step::Pending => {}
            Step::NotRecorded(why) => {
                // The reason names the files it covers: the stdout commit line also holds files
                // of boxes that are not batched, so it cannot say which ones this failure hit.
                let why = format!("{why} ({})", rels.join(", "));
                say_not_recorded(notes, guard, &b, verb, &why, &[]);
                left.extend(rels);
            }
            Step::Line | Step::Commit(_) => left.extend(rels),
        }
    }
    left
}

/// The entry key a file stands for: its file stem.
fn stem_of(rel: &str) -> String {
    Path::new(rel)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The refusal `r` of a decision verb that failed after it wrote files. `written` holds every file the
/// call wrote and `left` those that no record took (see [`land_decision`]): the hint names the
/// recorded ones, for `codescout box flush`, and ends with the line that commits the rest, so a file
/// the refusal left unsaid is not lost. Under `--json` the same facts are fields of the object
/// ([`Landed`]). Without any written file, it is [`refused`].
#[allow(clippy::too_many_arguments)]
fn refused_after_writes(
    json: bool,
    key: &str,
    verb: &str,
    entry_key: &str,
    written: &[&str],
    left: &[String],
    mut r: Refusal,
    guard: &BranchGuard<'_>,
) -> Outcome {
    let recorded: Vec<&str> = written
        .iter()
        .copied()
        .filter(|rel| !left.iter().any(|l| l == rel))
        .collect();
    let rels: Vec<&str> = left.iter().map(String::as_str).collect();
    let commit = (!rels.is_empty()).then(|| guard.commit_line(key, verb, entry_key, &rels));
    let mut lines: Vec<String> = Vec::new();
    if !recorded.is_empty() {
        lines.push(format!(
            "written and recorded for `codescout box flush`: {}",
            recorded.join(", ")
        ));
    }
    match &commit {
        Some(Ok(line)) => lines.push(format!("written and not committed: {line}")),
        Some(Err(why)) => lines.push(format!(
            "written and not committed: {}; no commit line: {why}",
            rels.join(", ")
        )),
        None => {}
    }
    if !lines.is_empty() {
        let tail = lines.join("\n");
        r.hint = Some(match r.hint.take() {
            Some(hint) => format!("{hint}\n{tail}"),
            None => tail,
        });
    }
    let landed = Landed {
        written: written.iter().map(|rel| rel.to_string()).collect(),
        recorded: recorded.iter().map(|rel| rel.to_string()).collect(),
        commit,
    };
    refused_with(json, &r, (!landed.written.is_empty()).then_some(&landed))
}

/// The files a decision verb may have changed, for a call that failed ([`changed_after_failure`]).
#[derive(Debug, Default, PartialEq)]
struct Touched {
    /// Written by the call: the ones `written` lists, and each candidate whose blob now differs from
    /// the one [`Reach::pre`] holds. A box key and a path.
    changed: Vec<(String, String)>,
    /// Candidates that cannot be compared: the pre-image or the blob now cannot be read (a readable
    /// pre-image with a blob that cannot be read now, such as a directory that replaced the file,
    /// counts too: what the file holds is not known, so it is not taken for this call's write). The
    /// call may or may not have written them, so they are said apart and are on no commit line.
    unreadable: Vec<(String, String)>,
}

/// The files a decision verb changed, for a call that failed: the ones `written` lists, then each of
/// `candidates` (a box key and a path, the files the verb may change) that is not listed yet and
/// whose blob now differs from the one [`Reach::pre`] holds. A door can write a file and fail
/// afterwards, so a file it wrote is not always listed. A differing blob is taken to be this call's write: the project write
/// lock keeps out other codescout writers only, so a process that edits the file during the call
/// could be mistaken for it, as on the success path. A candidate that cannot be compared (its
/// pre-image or its blob cannot be read) is `unreadable`, not changed: [`land_decision`] says that
/// it could not be read and leaves it off the commit line; one that does not exist, before and
/// after, is neither.
fn changed_after_failure(
    root: &Path,
    reach: &Reach,
    written: &Written,
    candidates: &[(String, String)],
) -> Touched {
    let mut touched = Touched {
        changed: written.changed.clone(),
        unreadable: Vec::new(),
    };
    for (b, rel) in candidates {
        if touched.changed.iter().any(|(_, r)| r == rel)
            || written.new.as_ref().is_some_and(|(_, r)| r == rel)
            || touched.unreadable.iter().any(|(_, r)| r == rel)
        {
            continue;
        }
        match (reach.pre.get(rel), batch::blob_read(root, rel)) {
            (Some(Ok(pre)), Ok(now)) => {
                if *pre != now {
                    touched.changed.push((b.clone(), rel.clone()));
                }
            }
            (Some(_), _) => touched.unreadable.push((b.clone(), rel.clone())),
            (None, _) => {}
        }
    }
    touched
}

/// `supersede` through `door` ([`box_supersede_tracked`]). A box that does not say `commit: batched` is not
/// committed: the answer is the key of the new decision and the one `git add … && git commit …`
/// line that commits every file written, the new decision first and then each decision it closed. A
/// batched box records each file ([`land_decision`]) and the answer is the key and [`PENDING`]; a
/// file in a box that is not batched, or that no record took, stays on the commit line. When both
/// happen in one call, the commit line covers the unbatched files and a trailing line names the
/// batched files recorded for `codescout box flush` (and `--json` includes them in `recorded`). A
/// call that fails after its first write lands the files it wrote in the same way, and its refusal
/// ends with the commit line for any file that no record took.
#[allow(clippy::too_many_arguments)]
async fn supersede_through(
    door: &dyn DocDoor,
    key: &str,
    olds: &[String],
    anchors: &[String],
    successor: &Successor,
    json: bool,
    rec: &Recorder,
    notes: &mut dyn Write,
) -> Outcome {
    let entry = NewBoxEntry {
        kind: None,
        title: &successor.title,
        body: &successor.body,
        status: None,
        fields: successor.fields.as_ref(),
        tags: &[],
    };
    let olds: Vec<&str> = olds.iter().map(String::as_str).collect();
    let root = door.root();
    // Read before the write; a refusal here is `box_supersede_tracked`'s own, in its words, and it follows.
    let reach_files = supersede_reach(door, key, &olds).await.unwrap_or_default();
    let reach = Reach::of(root, key, &reach_files);
    let guard = BranchGuard::new(root);
    guard.before_write();
    let mut written = Written::default();
    let result = box_supersede_tracked(
        door,
        key,
        &olds,
        &entry,
        anchors,
        &successor.distinct_from,
        &mut written,
    )
    .await;
    // What the call wrote lands whether it went through or failed: a failure after the first write
    // leaves files that the refusal alone does not cover.
    // The new entry first, then the children it was split into.
    let new: Vec<(&str, &str)> = written
        .new
        .iter()
        .chain(&written.children)
        .map(|(b, rel)| (b.as_str(), rel.as_str()))
        .collect();
    let touched = match &result {
        Ok(_) => Touched {
            changed: written.changed.clone(),
            unreadable: Vec::new(),
        },
        Err(_) => changed_after_failure(root, &reach, &written, &reach_files),
    };
    let closed_files: Vec<(&str, &str)> = touched
        .changed
        .iter()
        .map(|(b, rel)| (b.as_str(), rel.as_str()))
        .collect();
    let new_stem = new.first().map(|(_, rel)| stem_of(rel)).unwrap_or_default();
    // The new decision goes to the target as it is, so each old one is closed there by hand:
    // `supersede` again would file a second one.
    for (b, rel) in &closed_files {
        guard.again(
            rel,
            close_as(b, &stem_of(rel), SUPERSEDED, &superseded_by_line(&new_stem)),
        );
    }
    let left = land_decision(
        &guard,
        root,
        "supersede",
        rec,
        notes,
        &reach,
        &new,
        &touched,
    );
    let wrote = !new.is_empty() || !touched.changed.is_empty();
    let done = match result {
        Ok(done) => done,
        Err(e) => {
            let entry_key = new_stem;
            let all: Vec<&str> = new
                .iter()
                .copied()
                .chain(closed_files.iter().copied())
                .map(|(_, rel)| rel)
                .collect();
            let out = refused_after_writes(
                json,
                key,
                "supersede",
                &entry_key,
                &all,
                &left,
                refusal_of(e),
                &guard,
            );
            if wrote {
                guard.say(notes);
            }
            return out;
        }
    };
    let new_key = done["key"].as_str().unwrap_or_default();
    let new_rel = done["rel_path"].as_str().unwrap_or_default();
    let closed = done["closed"].as_array().cloned().unwrap_or_default();
    let mut extra = json!({"closed": closed, "anchors": done["anchors"]});
    if !done["understood"].is_null() {
        extra["understood"] = done["understood"].clone();
    }
    let said: Vec<&str> = done["notes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    if !said.is_empty() {
        extra["notes"] = json!(said);
    }
    let mut out = if left.is_empty() {
        pending_answer_with(json, key, new_key, new_rel, &extra)
    } else {
        let all: Vec<&str> = new
            .iter()
            .copied()
            .chain(closed_files.iter().copied())
            .map(|(_, rel)| rel)
            .collect();
        let recorded: Vec<&str> = all
            .into_iter()
            .filter(|rel| !left.iter().any(|l| l == rel))
            .collect();
        if !recorded.is_empty() {
            extra["recorded"] = json!(recorded);
        }
        let rels: Vec<&str> = left.iter().map(String::as_str).collect();
        let mut out = changed(json, key, "supersede", new_key, &rels, extra, &guard);
        if !json && !recorded.is_empty() {
            out.stdout.push_str(&format!(
                "recorded for `codescout box flush`: {}\n",
                recorded.join(", ")
            ));
        }
        out
    };
    if !json {
        for note in said {
            out.stdout.push_str(&format!("note: {note}\n"));
        }
    }
    if wrote {
        guard.say(notes);
    }
    out
}

/// The `close` that gives the entry `entry` of the box `key` the status `status` and the reason
/// `text`, for the remedy of the drift guard. Its input is one JSON word, so the line is whole.
pub(super) fn close_as(key: &str, entry: &str, status: &str, text: &str) -> Redo {
    let object = json!({"status": status, "text": text}).to_string();
    Redo::Line {
        key: key.to_string(),
        words: vec!["close".into(), entry.to_string(), object],
    }
}

/// `codescout box <key> reaffirm <entry> [--anchor TARGET]... [--text reason -]` in the checkout
/// `root`: read the input, open the context, take the project write lock once for every door call
/// and run [`reaffirm_through`].
pub async fn reaffirm(
    root: &Path,
    key: &str,
    args: &[String],
    json: bool,
    stdin: &mut dyn Read,
    _reason: &mut String,
    rec: &Recorder,
) -> Result<Outcome> {
    if let Some(r) = unknown_box(root, key) {
        return Ok(refused(json, &r));
    }
    let mut parse_notes = Vec::new();
    let parsed = decision_args(false, args, &mut parse_notes)
        .map_err(|why| Refusal::from(with_field_remedy(root, key, why)))
        .and_then(|a| {
            let reason = reason_of_args(&a, stdin)?;
            Ok((a.names[0].clone(), a.anchors, a.distinct_from, reason))
        });
    let (entry, anchors, distinct_from, reason) = match parsed {
        Ok(parsed) => parsed,
        Err(r) => return Ok(refused(json, &r)),
    };
    let ctx = context_of(root).await?;
    let _lock = crate::cli::write_lock::take(&ctx, &format!("box {key} reaffirm")).await?;
    let door = LibrarianDoor::new(&ctx)?.with_recorder(rec);
    let out = reaffirm_through_with_distinct(
        &door,
        key,
        &entry,
        &anchors,
        &distinct_from,
        reason.as_deref(),
        json,
        rec,
        &mut std::io::stderr(),
    )
    .await;
    Ok(super::read::with_notes(out, &parse_notes, json))
}

/// The key that `reaffirm` hands the box function for `entry`: the entry as `show` names it
/// ([`resolve`]), which must not be archived (a write skips an entry whose frontmatter has
/// `archived:`). A decision whose `anchors` list does not read is not an entry to `resolve`, so a
/// key (or one fragment of a key) of such a file names it too: that is how
/// `reaffirm <entry> --anchor <target>` repairs the list. A box that cannot be read whole is left
/// to the box function, which refuses it in its own words.
fn reaffirm_subject(root: &Path, key: &str, entry: &str) -> Result<String, Refusal> {
    let Ok(loaded) = load_collection_lenient(root, key) else {
        return Ok(entry.to_string());
    };
    if !loaded.unread.is_empty() {
        return Ok(entry.to_string());
    }
    let all = rows(&loaded);
    match resolve(&all, entry, key) {
        Ok(row) if row.node.archived => {
            let kind = row.node.meta.entry_kind.as_str();
            let replaced = loaded.schema().superseded_kinds().contains(&kind);
            Err(Refusal {
                reason: format!(
                    "the entry {} is archived (its frontmatter has `archived:`), and a write skips \
                     an archived entry",
                    row.node.key
                ),
                hint: Some(if replaced {
                    format!(
                        "an archived {kind} is replaced, not reaffirmed: codescout box {key} \
                         supersede {} --title <title> --text body -",
                        row.node.key
                    )
                } else {
                    format!(
                        "an archived {kind} is replaced, not reaffirmed: file it again with \
                         codescout box {key} add --kind {kind} --title <title> --text body -"
                    )
                }),
            })
        }
        Ok(row) => Ok(row.node.key.to_string()),
        Err(why) => {
            let wanted = entry.trim().to_lowercase();
            let stems: Vec<String> = super::read::unparsed_only(&loaded)
                .into_iter()
                .map(|p| {
                    let name = p.rsplit('/').next().unwrap_or(p);
                    name.strip_suffix(".md").unwrap_or(name).to_string()
                })
                .collect();
            let exact: Vec<&String> = stems.iter().filter(|s| **s == wanted).collect();
            let fits: Vec<&String> = stems.iter().filter(|s| s.contains(&wanted)).collect();
            match (exact.as_slice(), fits.as_slice()) {
                ([one], _) | ([], [one]) if !wanted.is_empty() => Ok((*one).clone()),
                _ => Err(Refusal::new(super::read::found_elsewhere(
                    root, key, entry, why,
                ))),
            }
        }
    }
}

/// The repo-relative path of the entry `subject` (as [`reaffirm_subject`] gives it) of the box `key`,
/// found in the order in which `locate_entry` finds the file that the write changes: the entry that
/// is not archived and whose file stem is `subject`, else the file of that stem whose `anchors` list
/// does not read, else the row
/// `show` would name by a fragment. A full stem that is also a fragment of another key (a corrupt
/// `2026-11-01-corrupt` beside `2026-11-01-corrupt-x`) must name its own file: the pre-image is read
/// for this path and the write goes to that file.
fn subject_rel(root: &Path, key: &str, subject: &str) -> Option<String> {
    let loaded = load_collection_lenient(root, key).ok()?;
    let all = rows(&loaded);
    let stem_of = |p: &str| {
        let name = p.rsplit('/').next().unwrap_or(p);
        name.strip_suffix(".md").unwrap_or(name).to_string()
    };
    // `locate_entry` searches the entries that are not archived, by the stem of the file.
    if let Some(row) = all
        .iter()
        .find(|row| !row.node.archived && stem_of(&row.node.rel_path) == subject)
    {
        return Some(row.node.rel_path.clone());
    }
    if let Some(p) = super::read::unparsed_only(&loaded)
        .into_iter()
        .find(|p| stem_of(p) == subject)
    {
        return Some(p.to_string());
    }
    resolve(&all, subject, key)
        .ok()
        .map(|row| row.node.rel_path.clone())
}

/// `reaffirm` through `door` ([`box_reaffirm_tracked`]). A box that does not say `commit: batched` is not
/// committed: the answer is the key of the entry and the one `git add … && git commit …` line to
/// run. A batched box records the file ([`land_decision`]) and the answer is the key and [`PENDING`].
/// A call that fails after its anchor write lands that file in the same way ([`refused_after_writes`]).
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
async fn reaffirm_through(
    door: &dyn DocDoor,
    key: &str,
    entry: &str,
    anchors: &[String],
    reason: Option<&str>,
    json: bool,
    rec: &Recorder,
    notes: &mut dyn Write,
) -> Outcome {
    reaffirm_through_with_distinct(door, key, entry, anchors, &[], reason, json, rec, notes).await
}

#[allow(clippy::too_many_arguments)]
async fn reaffirm_through_with_distinct(
    door: &dyn DocDoor,
    key: &str,
    entry: &str,
    anchors: &[String],
    distinct_from: &[String],
    reason: Option<&str>,
    json: bool,
    rec: &Recorder,
    notes: &mut dyn Write,
) -> Outcome {
    let subject = match reaffirm_subject(door.root(), key, entry) {
        Ok(subject) => subject,
        Err(r) => return refused(json, &r),
    };
    let root = door.root();
    let files: Vec<(String, String)> = subject_rel(root, key, &subject)
        .map(|rel| (key.to_string(), rel))
        .into_iter()
        .collect();
    let reach = Reach::of(root, key, &files);
    let guard = BranchGuard::new(root);
    guard.before_write();
    if let Some((_, rel)) = files.first() {
        guard.again(rel, rec.redo(key, "reaffirm", entry, &subject));
    }
    let mut written = Written::default();
    let result = box_reaffirm_tracked(
        door,
        key,
        &subject,
        Some(anchors),
        distinct_from,
        reason,
        &mut written,
    )
    .await;
    // The anchors may be written although the status was not: that file lands whether the call went
    // through or failed, with the pre-image read before the call, so the repeat chains onto it.
    let touched = match &result {
        Ok(_) => Touched {
            changed: written.changed.clone(),
            unreadable: Vec::new(),
        },
        Err(_) => changed_after_failure(root, &reach, &written, &files),
    };
    let changed_files: Vec<(&str, &str)> = touched
        .changed
        .iter()
        .map(|(b, rel)| (b.as_str(), rel.as_str()))
        .collect();
    let left = land_decision(&guard, root, "reaffirm", rec, notes, &reach, &[], &touched);
    let wrote = !touched.changed.is_empty();
    let done = match result {
        Ok(done) => done,
        Err(e) => {
            let entry_key = changed_files
                .first()
                .map(|(_, rel)| stem_of(rel))
                .unwrap_or_default();
            let all: Vec<&str> = changed_files.iter().map(|(_, rel)| *rel).collect();
            let out = refused_after_writes(
                json,
                key,
                "reaffirm",
                &entry_key,
                &all,
                &left,
                refusal_of(e),
                &guard,
            );
            if wrote {
                guard.say(notes);
            }
            return out;
        }
    };
    let entry_key = done["key"].as_str().unwrap_or_default();
    let rel = done["rel_path"].as_str().unwrap_or_default();
    let mut extra = json!({"anchors": done["anchors"]});
    for key_name in [
        "understood",
        "possible_conflicts",
        "peer_activity",
        "candidate_links",
    ] {
        if !done[key_name].is_null() {
            extra[key_name] = done[key_name].clone();
        }
    }
    let out = match left.is_empty() {
        true => pending_answer_with(json, key, entry_key, rel, &extra),
        false => changed(json, key, "reaffirm", entry_key, &[rel], extra, &guard),
    };
    if wrote {
        guard.say(notes);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::batch::{self, BatchRecord, Blob};
    use super::super::guard::tests::no_guard;
    use super::super::record::commit_line;
    use super::super::tests::Repo;
    use super::rewrite::{rewrite, rewrite_args, RewriteVerb};
    use super::*;
    use crate::librarian::lifecycle::anchor::Anchor;
    use std::path::PathBuf;
    use std::sync::Mutex;
    use std::time::Duration;

    /// A door that records each input and answers `create` by writing the entry file, as `doc`
    /// does, with the key `<n>-<title words>`, and `get` and `update` of an entry file by reading
    /// and rewriting its body. Every other action is refused.
    pub(super) struct FakeDoor {
        root: PathBuf,
        calls: Mutex<Vec<Value>>,
        /// The `(id, anchors rendered)` of each `set_anchors` call.
        anchors: Mutex<Vec<(String, Vec<String>)>>,
        /// The path (a suffix of the file's path) whose `update` is refused, if any.
        fail_update_of: Option<String>,
        /// Whether that refusal comes after the write, as a catalog failure of the real door does.
        fails_after_write: bool,
        /// How many readme updates (`[[key]]`) are made, and how many are allowed before the rest is
        /// refused (all, when `None`).
        readme_updates: Mutex<usize>,
        readme_budget: Option<usize>,
    }
    impl FakeDoor {
        pub(super) fn new(r: &Repo) -> FakeDoor {
            FakeDoor {
                root: std::fs::canonicalize(r.path()).unwrap(),
                calls: Mutex::new(Vec::new()),
                anchors: Mutex::new(Vec::new()),
                fail_update_of: None,
                fails_after_write: false,
                readme_updates: Mutex::new(0),
                readme_budget: None,
            }
        }
        /// A door that makes `n` readme updates and refuses the ones after them.
        pub(super) fn readme_budget(r: &Repo, n: usize) -> FakeDoor {
            FakeDoor {
                readme_budget: Some(n),
                ..FakeDoor::new(r)
            }
        }

        /// A door that refuses every `update` of the file `rel` (a path under the root) and does what
        /// [`FakeDoor::new`] does for the rest.
        pub(super) fn failing_update_of(r: &Repo, rel: &str) -> FakeDoor {
            FakeDoor {
                fail_update_of: Some(rel.to_string()),
                ..FakeDoor::new(r)
            }
        }
        /// A door that writes the `update` of the file `rel` (a path under the root) and then refuses
        /// it: a door writes the file first and can fail after. It does
        /// what [`FakeDoor::new`] does for the rest.
        pub(super) fn failing_after_update_of(r: &Repo, rel: &str) -> FakeDoor {
            FakeDoor {
                fails_after_write: true,
                ..FakeDoor::failing_update_of(r, rel)
            }
        }

        pub(super) fn anchors(&self) -> Vec<(String, Vec<String>)> {
            self.anchors.lock().unwrap().clone()
        }

        pub(super) fn calls(&self) -> Vec<Value> {
            self.calls.lock().unwrap().clone()
        }

        /// The file of the box `k`, `j` (its collections `j` and `c`) or `archive` whose key (its file
        /// stem) is `id`, as `doc` names an entry.
        pub(super) fn file_of(&self, id: &str) -> Option<PathBuf> {
            let mut dirs = vec![
                self.root.join("docs/boxes/k/k"),
                self.root.join("docs/boxes/j/j"),
                self.root.join("docs/boxes/j/c"),
                self.root.join("docs/boxes/archive/archive"),
            ];
            while let Some(dir) = dirs.pop() {
                let Ok(entries) = std::fs::read_dir(&dir) else {
                    continue;
                };
                for e in entries.flatten() {
                    let path = e.path();
                    if path.is_dir() {
                        dirs.push(path);
                    } else if path.file_stem().is_some_and(|stem| stem == id) {
                        return Some(path);
                    }
                }
            }
            None
        }

        /// The frontmatter (up to and with its closing fence) and the body of an entry file.
        pub(super) fn split(text: &str) -> (&str, &str) {
            let end = text[3..].find("\n---\n").expect("a frontmatter") + 3 + 5;
            text.split_at(end)
        }

        /// `doc(get, full)`: the body of the entry; a key the folder has no file for is refused as `doc`
        /// refuses a key no document has.
        fn get(&self, input: &Value) -> Result<Value> {
            let id = input["id"].as_str().unwrap();
            let Some(path) = self.file_of(id) else {
                return Err(RecoverableError::new(format!(
                    "`id`: no committed or working-tree document of this checkout has the key `{id}`"
                ))
                .into());
            };
            let text = std::fs::read_to_string(path).unwrap();
            Ok(json!({"id": id, "body": FakeDoor::split(&text).1}))
        }

        /// `doc(update)` of the readme whose key is `key` (`<box>-<collection>`) by `[[key]]`: each key
        /// of `extra` replaces its one-line frontmatter line (a flow value, as JSON is), the body is
        /// kept.
        fn update_readme(&self, key: &str, extra: &Value) -> Result<Value> {
            let path = std::fs::read_dir(self.root.join("docs/boxes"))
                .unwrap()
                .flatten()
                .flat_map(|b| std::fs::read_dir(b.path()).into_iter().flatten().flatten())
                .map(|c| c.path())
                .find(|c| {
                    let box_key = c.parent().and_then(|p| p.file_name()).unwrap();
                    let name = c.file_name().unwrap();
                    format!("{}-{}", box_key.to_str().unwrap(), name.to_str().unwrap()) == key
                })
                .map(|c| c.join("readme.md"))
                .unwrap_or_else(|| panic!("no collection has the readme key {key}"));
            let text = std::fs::read_to_string(&path).unwrap();
            let (head, body) = FakeDoor::split(&text);
            let head = head.strip_suffix("---\n").unwrap();
            let mut lines: Vec<String> = head.lines().map(str::to_string).collect();
            let done = {
                let mut n = self.readme_updates.lock().unwrap();
                *n += 1;
                *n
            };
            if self.readme_budget.is_some_and(|budget| done > budget) {
                return Err(RecoverableError::new("the readme is read-only today").into());
            }
            for (name, value) in extra.as_object().expect("an extra object") {
                let at = lines
                    .iter()
                    .position(|l| l.starts_with(&format!("{name}:")));
                match (at, value.is_null()) {
                    (Some(i), true) => {
                        lines.remove(i);
                    }
                    (Some(i), false) => lines[i] = format!("{name}: {value}"),
                    (None, true) => {}
                    (None, false) => lines.push(format!("{name}: {value}")),
                }
            }
            std::fs::write(&path, format!("{}\n---\n{body}", lines.join("\n"))).unwrap();
            Ok(json!({"id": key}))
        }

        /// `doc(update)` with a `body` patch, and a `status` patch when it has one: the file with its
        /// frontmatter kept, the status line changed.
        fn update(&self, input: &Value) -> Result<Value> {
            let id = input["id"].as_str().unwrap();
            if let Some(key) = id.strip_prefix("[[").and_then(|k| k.strip_suffix("]]")) {
                return self.update_readme(key, &input["patch"]["extra"]);
            }
            let path = self.file_of(id).expect("an update of a known entry");
            let refused = self
                .fail_update_of
                .as_deref()
                .is_some_and(|rel| path.ends_with(rel));
            if refused && !self.fails_after_write {
                return Err(RecoverableError::new("the catalog is read-only today").into());
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let mut head = FakeDoor::split(&text).0.to_string();
            if let Some(status) = input["patch"]["status"].as_str() {
                head = head
                    .split_inclusive('\n')
                    .map(|line| {
                        if line.starts_with("status: ") {
                            format!("status: {status}\n")
                        } else {
                            line.to_string()
                        }
                    })
                    .collect();
            }
            let body = match input["patch"]["body"].as_str() {
                Some(body) => body.to_string(),
                // A patch of the title or of `extra` leaves the body as it is.
                None => FakeDoor::split(&text).1.to_string(),
            };
            std::fs::write(&path, format!("{head}{body}")).unwrap();
            if refused {
                return Err(RecoverableError::new("the catalog is read-only today").into());
            }
            Ok(json!({"id": id}))
        }
    }

    #[async_trait::async_trait]
    impl DocDoor for FakeDoor {
        async fn call(&self, input: Value) -> Result<Value> {
            self.calls.lock().unwrap().push(input.clone());
            match input["action"].as_str() {
                Some("get") => return self.get(&input),
                Some("update") => return self.update(&input),
                Some("create") => {}
                _ => anyhow::bail!("the fake door answers create, get and update only"),
            }
            let n = self.calls.lock().unwrap().len();
            let slug = input["title"]
                .as_str()
                .unwrap()
                .to_lowercase()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join("-");
            let key = format!("2026-11-2{n}-{slug}");
            let collection = input["collection"].as_str().unwrap();
            let rel = format!("docs/boxes/{collection}/{collection}/{key}.md");
            let abs = self.root.join(&rel);
            std::fs::write(
                &abs,
                format!(
                    "---\nentry_kind: {}\ntitle: {}\nstatus: open\nstatus_since: 2026-11-22\ncreated: 2026-11-22\n---\n{}",
                    input["kind"].as_str().unwrap(),
                    serde_json::to_string(&input["title"]).unwrap(),
                    input["body"].as_str().unwrap()
                ),
            )
            .unwrap();
            Ok(json!({
                "abs_path": crate::util::fs::to_forward_slash(&abs),
                "key": key,
                "collection": collection,
            }))
        }

        fn root(&self) -> &Path {
            &self.root
        }

        /// Records the anchors it is given and answers as the command-line door does.
        async fn set_anchors(&self, id: &str, anchors: &[Anchor]) -> Result<Value> {
            self.anchors
                .lock()
                .unwrap()
                .push((id.to_string(), anchors.iter().map(Anchor::render).collect()));
            Ok(json!({"id": id, "rel_path": "x", "anchors": anchors.len()}))
        }
    }

    /// A door that keeps the trait's default `set_anchors`, which refuses: the memory route's.
    struct NoAnchors(FakeDoor);

    #[async_trait::async_trait]
    impl DocDoor for NoAnchors {
        async fn call(&self, input: Value) -> Result<Value> {
            self.0.call(input).await
        }

        fn root(&self) -> &Path {
            self.0.root()
        }
    }

    /// The box `k` with the entry kinds `kinds`, the statuses `open`, `blocked` and `done`
    /// (terminal), and `commit: new-entries` when `commit`.
    pub(super) fn box_k(kinds: &[&str], commit: bool) -> Repo {
        let r = Repo::new();
        r.write(
            "docs/boxes/k/k/readme.md",
            &format!(
                "---\ntitle: K\nlifetime: ledger\nentry_kinds: [{}]\nstatuses: {{open: open, blocked: blocked, done: terminal}}\ninitial_status: open\n{}---\nThe readme body.\n",
                kinds.join(", "),
                if commit { "commit: new-entries\n" } else { "" }
            ),
        );
        r
    }

    /// An entry of the box `k` of the kind `finding`.
    pub(super) fn entry(r: &Repo, name: &str, title: &str, status: &str, archived: bool) {
        let archived = if archived {
            "archived: 2026-11-02\n"
        } else {
            ""
        };
        r.write(
            &format!("docs/boxes/k/k/{name}.md"),
            &format!(
                "---\nentry_kind: finding\ntitle: {}\nstatus: {status}\nstatus_since: 2026-11-01\ncreated: 2026-11-01\n{archived}---\nBody.\n",
                serde_json::to_string(title).unwrap()
            ),
        );
    }

    pub(super) fn strings(args: &[&str]) -> Vec<String> {
        args.iter().map(|s| s.to_string()).collect()
    }

    /// `add` through `door` with `args` and `stdin`, as [`add`] runs it after the context is open;
    /// the commit step's words are returned beside the outcome.
    async fn add_through(
        door: &dyn DocDoor,
        args: &[&str],
        stdin: &str,
        json: bool,
    ) -> (Outcome, String) {
        add_as(door, &Recorder::none(), args, stdin, json).await
    }

    /// [`add_through`] for the session of `rec`.
    async fn add_as(
        door: &dyn DocDoor,
        rec: &Recorder,
        args: &[&str],
        stdin: &str,
        json: bool,
    ) -> (Outcome, String) {
        let mut notes = Vec::new();
        let mut reason = String::new();
        let out = match parse(
            door.root(),
            &strings(args),
            &BTreeMap::new(),
            &mut stdin.as_bytes(),
            &mut Vec::new(),
        ) {
            Ok(entry) => file(door, "k", &entry, json, &mut notes, &mut reason, rec).await,
            Err(r) => refused(json, &r),
        };
        (out, String::from_utf8(notes).unwrap())
    }

    #[tokio::test]
    async fn add_files_one_entry_and_prints_its_key() {
        let r = box_k(&["finding", "question"], false);
        let door = FakeDoor::new(&r);
        let (out, _) = add_through(
            &door,
            &[
                "--title",
                "Cache policy",
                "--kind",
                "finding",
                "--text",
                "body",
                "-",
            ],
            "b\n",
            false,
        )
        .await;
        assert_eq!(
            door.calls(),
            vec![
                json!({"action": "create", "collection": "k", "kind": "finding", "title": "Cache policy", "body": "b\n"})
            ]
        );
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(out.stdout, "2026-11-21-cache-policy\n");
        // `--json` is one object with the key and the repo-relative path.
        let (out, _) = add_through(
            &door,
            &[
                "--title", "Other", "--kind", "finding", "--text", "body", "-",
            ],
            "raw\ttab\r\n",
            true,
        )
        .await;
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(v["key"], "2026-11-22-other", "{v}");
        assert_eq!(v["path"], "docs/boxes/k/k/2026-11-22-other.md", "{v}");
        // A `--text` source is raw: its tab and CR reach the door as they are.
        assert_eq!(door.calls()[1]["body"], "raw\ttab\r\n");
    }

    /// Breaks when the note is filed for a refused add, another collection, or an entry that has a topic.
    #[test]
    fn only_a_filed_root_ledger_entry_with_no_topic_gets_the_topic_note() {
        let root = super::super::new::ROOT_LEDGER;
        assert!(filed_without_topic(root, None, 0));
        assert!(filed_without_topic(root, Some(&json!({"source": "x"})), 0));
        assert!(filed_without_topic(root, Some(&json!({"topics": []})), 0));
        assert!(filed_without_topic(
            root,
            Some(&json!({"topics": [" "]})),
            0
        ));
        assert!(!filed_without_topic(
            root,
            Some(&json!({"topics": ["gate"]})),
            0
        ));
        assert!(!filed_without_topic("frictions/frictions", None, 0));
        assert!(
            !filed_without_topic(root, None, 2),
            "a refused add filed nothing"
        );
    }

    /// `text_arg_for` over `args` read from the first argument, with the notes it made.
    fn text_for(
        args: &[&str],
        single: Option<&'static str>,
    ) -> (Result<(TextArg, usize), String>, Vec<String>) {
        let mut notes = Vec::new();
        let got = text_arg_for(&strings(args), 0, single, &mut notes);
        (got, notes)
    }

    #[test]
    fn text_arg_for_reads_a_lone_dash_as_the_one_field() {
        let (got, notes) = text_for(&["--text", "-"], Some("reason"));
        let (arg, used) = got.unwrap();
        assert_eq!(arg.field, "reason");
        assert_eq!(arg.source, "-");
        assert!(!arg.inline);
        assert_eq!(used, 2);
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].contains("--text reason -"), "{notes:?}");
        // A flag after it is no source: the dash is still alone.
        let (got, _) = text_for(&["--text", "-", "--encoded"], Some("reason"));
        assert_eq!(got.unwrap().1, 2);
    }

    #[test]
    fn text_arg_for_takes_a_lone_literal_as_the_one_field() {
        let (got, notes) = text_for(&["--text", "probe finished"], Some("reason"));
        let (arg, used) = got.unwrap();
        assert_eq!(arg.field, "reason");
        assert_eq!(arg.source, "probe finished");
        assert!(arg.inline);
        assert_eq!(used, 2);
        assert_eq!(
            notes,
            ["read `--text <text>` as the reason; next time `--text reason -`"],
            "{notes:?}"
        );
        // The note is shorter than the refusal it replaces: the one a verb with no text field
        // still gives the same call. mutation: the note echoes the text or grows past the refusal.
        let (refused, _) = text_for(&["--text", "probe finished"], None);
        let refusal = refused.unwrap_err();
        assert!(
            notes[0].chars().count() < refusal.chars().count(),
            "{notes:?} vs {refusal:?}"
        );
    }

    #[test]
    fn text_arg_for_does_not_read_a_json_object_as_a_source() {
        let (got, notes) = text_for(&["--text", "a body", "{\"fields\":{}}"], Some("body"));
        let (arg, used) = got.unwrap();
        assert_eq!(arg.source, "a body");
        assert!(arg.inline);
        assert_eq!(used, 2);
        assert_eq!(notes.len(), 1, "{notes:?}");
        // Nor a file given as `@path`.
        let (got, _) = text_for(&["--text", "a body", "@in.json"], Some("body"));
        assert_eq!(got.unwrap().1, 2);
    }

    #[test]
    fn text_arg_for_moves_another_text_field_to_the_one_field() {
        let (got, notes) = text_for(&["--text", "body", "-"], Some("reason"));
        let (arg, used) = got.unwrap();
        assert_eq!(arg.field, "reason");
        assert_eq!(arg.source, "-");
        assert!(!arg.inline);
        assert_eq!(used, 3);
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].contains("`--text body`"), "{notes:?}");
        assert!(notes[0].contains("`--text reason`"), "{notes:?}");
        // The field the verb has is read as given, and says nothing.
        let (got, notes) = text_for(&["--text", "reason", "-"], Some("reason"));
        assert_eq!(got.unwrap().0.field, "reason");
        assert!(notes.is_empty(), "{notes:?}");
        // A field that is no text name (a pointer) is the caller's own choice.
        let (got, notes) = text_for(&["--text", "/fields/x", "-"], Some("reason"));
        assert_eq!(got.unwrap().0.field, "/fields/x");
        assert!(notes.is_empty(), "{notes:?}");
    }

    #[test]
    fn text_arg_for_refuses_a_lone_field_name() {
        for name in TEXT_FIELD_NAMES {
            let (got, notes) = text_for(&["--text", name], Some("body"));
            let err = got.expect_err(name);
            assert!(err.contains("has no source"), "{name}: {err}");
            assert!(err.contains("`--text body -`"), "{name}: {err}");
            assert!(notes.is_empty(), "{notes:?}");
        }
    }

    #[test]
    fn text_arg_for_refuses_a_lone_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("note.md");
        std::fs::write(&file, "x").unwrap();
        let path = file.to_str().unwrap();
        let (got, notes) = text_for(&["--text", path], Some("body"));
        let err = got.expect_err("a path that exists");
        assert!(err.contains("could be a file or the text itself"), "{err}");
        assert!(err.contains(&format!("--text body {path}")), "{err}");
        assert!(notes.is_empty(), "{notes:?}");
    }

    #[test]
    fn text_arg_for_refuses_a_lone_json_object_and_a_lone_at_path() {
        for lone in ["{\"tags\":[\"x\"]}", " {\"a\":1}", "@in.json"] {
            let (got, notes) = text_for(&["--text", lone], Some("body"));
            let err = got.expect_err(lone);
            assert!(err.contains("JSON"), "{lone}: {err}");
            assert!(err.contains("`--text body -`"), "{lone}: {err}");
            assert!(notes.is_empty(), "{notes:?}");
        }
    }

    #[test]
    fn text_arg_for_without_a_single_field_keeps_todays_refusal() {
        let today = "`--text` needs a field and a source: --text FIELD SOURCE (`-` is stdin)";
        for args in [&["--text", "-"][..], &["--text", "a text"], &["--text"]] {
            let (got, notes) = text_for(args, None);
            assert_eq!(got.expect_err("no single field"), today, "{args:?}");
            assert!(notes.is_empty(), "{notes:?}");
        }
        // With a single field, no argument after `--text` is the same refusal.
        let (got, _) = text_for(&["--text"], Some("body"));
        assert_eq!(got.expect_err("nothing after"), today);
        // A flag is no text.
        let (got, _) = text_for(&["--text", "--encoded"], Some("body"));
        assert_eq!(got.expect_err("a flag"), today);
        // The two-argument form is read as before, with no single field.
        let (got, notes) = text_for(&["--text", "body", "-"], None);
        let (arg, used) = got.unwrap();
        assert_eq!(
            (arg.field.as_str(), arg.source.as_str(), used),
            ("body", "-", 3)
        );
        assert!(notes.is_empty(), "{notes:?}");
    }

    /// `add` as [`add`] runs it after the context is open, with the notes of the parse added to the
    /// answer.
    async fn add_noted(door: &dyn DocDoor, args: &[&str], stdin: &str, json: bool) -> Outcome {
        let mut parse_notes = Vec::new();
        match parse(
            door.root(),
            &strings(args),
            &BTreeMap::new(),
            &mut stdin.as_bytes(),
            &mut parse_notes,
        ) {
            Ok(entry) => {
                let out = file(
                    door,
                    "k",
                    &entry,
                    json,
                    &mut Vec::<u8>::new(),
                    &mut String::new(),
                    &Recorder::none(),
                )
                .await;
                super::super::read::with_notes(out, &parse_notes, json)
            }
            Err(r) => refused(json, &r),
        }
    }

    #[tokio::test]
    async fn add_takes_a_lone_literal_body_and_keeps_the_json_after_it() {
        let r = box_k(&["finding", "question"], false);
        let door = FakeDoor::new(&r);
        let args = [
            "--title",
            "Cache policy",
            "--kind",
            "finding",
            "--text",
            "a body",
            "{\"tags\":[\"x\"]}",
        ];
        let out = add_noted(&door, &args, "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        let call = &door.calls()[0];
        assert_eq!(call["body"], "a body", "{call}");
        assert_eq!(call["tags"], json!(["x"]), "the JSON is still read: {call}");
        let lines: Vec<&str> = out.stdout.lines().collect();
        assert_eq!(lines[0], "2026-11-21-cache-policy", "{out:?}");
        assert_eq!(lines.len(), 2, "one answer line and one note: {out:?}");
        assert_eq!(
            lines[1], "note: read `--text <text>` as the body; next time `--text body -`",
            "{out:?}"
        );
        assert!(
            !lines[1].contains("a body"),
            "the note does not echo the text: {out:?}"
        );
        // `--json`: the same note, as one item of `notes`, on an add that was done (a fresh title:
        // a live entry of the same title would refuse the add and still carry the note).
        let json_args = [
            "--title",
            "Other policy",
            "--kind",
            "finding",
            "--text",
            "a body",
            "{\"tags\":[\"x\"]}",
        ];
        let out = add_noted(&door, &json_args, "", true).await;
        assert_eq!(out.code, 0, "{out:?}");
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(v["done"], true, "{v}");
        assert!(
            v["key"]
                .as_str()
                .is_some_and(|k| k.ends_with("-other-policy")),
            "{v}"
        );
        assert_eq!(door.calls().len(), 2, "both adds reached the door");
        assert_eq!(
            v["notes"],
            json!(["read `--text <text>` as the body; next time `--text body -`"]),
            "{v}"
        );
    }

    #[tokio::test]
    async fn add_refuses_a_lone_text_that_two_readings_fit_and_files_nothing() {
        let r = box_k(&["finding", "question"], false);
        let door = FakeDoor::new(&r);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("note.md");
        std::fs::write(&file, "x").unwrap();
        let path = file.to_str().unwrap();
        // A JSON object and an `@path` are the JSON input, a path that exists may be read as a
        // file, and a flag is no text: each leaves two readings or none, so each is refused.
        for (lone, words) in [
            ("{\"tags\":[\"x\"]}", "JSON"),
            ("@in.json", "JSON"),
            (path, "could be a file or the text itself"),
            ("--encoded", "needs a field and a source"),
        ] {
            for json in [false, true] {
                let args = ["--title", "T", "--kind", "finding", "--text", lone];
                let out = add_noted(&door, &args, "", json).await;
                assert_eq!(out.code, 2, "{lone}: {out:?}");
                assert!(out.stdout.contains(words), "{lone}: {out:?}");
                assert!(!out.stdout.contains("note:"), "{lone}: {out:?}");
            }
        }
        assert_eq!(door.calls(), Vec::<Value>::new(), "nothing was filed");
        assert!(files_of_box_k(&r).iter().all(|f| f == "readme.md"));
    }

    #[tokio::test]
    async fn add_with_a_lone_text_dash_and_json_on_stdin_is_still_refused() {
        let r = box_k(&["finding", "question"], false);
        let door = FakeDoor::new(&r);
        // No title and no JSON argument: the JSON is read from stdin, and `--text -` is a second
        // reader of it.
        let out = add_noted(
            &door,
            &["--text", "-"],
            "{\"title\":\"T\",\"kind\":\"finding\"}",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains("both read stdin"), "{out:?}");
        assert_eq!(door.calls(), Vec::<Value>::new(), "nothing was filed");
    }

    #[tokio::test]
    async fn add_with_title_and_encoded_dash_reads_stdin_json_and_sets_tags() {
        let r = box_k(&["finding", "question"], false);
        let door = FakeDoor::new(&r);
        let out = add_noted(
            &door,
            &["--kind", "finding", "--title", "T", "--encoded", "-"],
            "{\"tags\":[\"area\"],\"body\":\"hello\"}",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        let calls = door.calls();
        assert_eq!(calls.len(), 1, "{calls:?}");
        let doc = &calls[0];
        assert_eq!(doc["tags"], json!(["area"]));
        assert_eq!(doc["body"], json!("hello"));
    }

    #[tokio::test]
    async fn add_with_title_and_encoded_dash_refuses_unknown_json_key() {
        let r = box_k(&["finding", "question"], false);
        let door = FakeDoor::new(&r);
        let out = add_noted(
            &door,
            &["--kind", "finding", "--title", "T", "--encoded", "-"],
            "{\"tags\":[\"area\"],\"text\":{\"body\":\"hello\"}}",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
        assert_eq!(door.calls(), Vec::<Value>::new(), "nothing was filed");
    }

    #[tokio::test]
    async fn add_accepts_repeatable_tag_flag_and_merges_with_json_tags() {
        let r = box_k(&["finding", "question"], false);
        let door = FakeDoor::new(&r);
        let out = add_noted(
            &door,
            &[
                "--title", "T", "--kind", "finding", "--tag", "eval", "--tag=a", "--tag", "eval",
                "--text", "body", "-",
            ],
            "body\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(door.calls()[0]["tags"], json!(["eval", "a"]));

        let door2 = FakeDoor::new(&r);
        let out2 = add_noted(
            &door2,
            &[
                "--tag",
                "cli",
                "{\"title\":\"T2\",\"kind\":\"finding\",\"body\":\"body\",\"tags\":[\"json\",\"cli\"]}",
            ],
            "",
            false,
        )
        .await;
        assert_eq!(out2.code, 0, "{out2:?}");
        assert_eq!(door2.calls()[0]["tags"], json!(["json", "cli"]));
    }

    #[tokio::test]
    async fn add_with_title_text_stdin_and_encoded_dash_refuses_stdin_conflict() {
        let r = box_k(&["finding", "question"], false);
        let door = FakeDoor::new(&r);
        let out = add_noted(
            &door,
            &[
                "--title",
                "T",
                "--kind",
                "finding",
                "--text",
                "body",
                "-",
                "--encoded",
                "-",
            ],
            "{\"tags\":[\"area\"]}",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains("both read stdin"), "{out:?}");
        assert_eq!(door.calls(), Vec::<Value>::new(), "nothing was filed");
    }

    #[tokio::test]
    async fn add_with_two_stdin_sources_is_still_refused() {
        let r = box_k(&["finding", "question"], false);
        let door = FakeDoor::new(&r);
        for text in [
            &["--text", "-", "--text", "body", "-"][..],
            &["--text", "body", "-", "--text", "reason", "-"],
        ] {
            let mut args = vec!["--title", "T", "--kind", "finding"];
            args.extend_from_slice(text);
            let out = add_noted(&door, &args, "b\n", false).await;
            assert_eq!(out.code, 2, "{args:?}: {out:?}");
            assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
            assert!(out.stdout.contains("both read stdin"), "{out:?}");
        }
        assert_eq!(door.calls(), Vec::<Value>::new(), "nothing was filed");
    }

    /// The box `k` of the kind `finding` whose readme sets `entry_cap: cap`.
    pub(super) fn capped_box_k(cap: u32) -> Repo {
        let r = box_k(&["finding"], false);
        r.write(
            "docs/boxes/k/k/readme.md",
            &format!(
                "---\ntitle: K\nlifetime: ledger\nentry_kinds: [finding]\nstatuses: {{open: open, blocked: blocked, done: terminal}}\ninitial_status: open\nentry_cap: {cap}\n---\nThe readme body.\n"
            ),
        );
        r
    }

    const ADD_100: [&str; 7] = [
        "--title", "Sized", "--kind", "finding", "--text", "body", "-",
    ];

    /// A box with an `entry_cap`: the text answer of `add` names the size of the entry against the cap on
    /// one line after the key, and `--json` carries `bytes` and `entry_cap`.
    // mutation: `file` drops `bytes` and `entry_cap` from the answer, or prints the line in a box without a cap.
    #[tokio::test]
    async fn add_in_a_box_with_a_cap_names_the_size_of_the_entry_against_the_cap() {
        let r = capped_box_k(200);
        let door = FakeDoor::new(&r);
        let body = "x".repeat(100);
        let (out, _) = add_through(&door, &ADD_100, &body, false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(out.stdout, "2026-11-21-sized\nbytes: 100 of 200\n");

        let (out, _) = add_through(
            &door,
            &[
                "--title", "Other", "--kind", "finding", "--text", "body", "-",
            ],
            &body,
            true,
        )
        .await;
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(v["bytes"], json!(100), "{v}");
        assert_eq!(v["entry_cap"], json!(200), "{v}");
    }

    /// A box without a cap prints what `add` printed before: the key alone, and no size fields in `--json`.
    // mutation: `file` copies `bytes` into the answer of a box that has no cap.
    #[tokio::test]
    async fn add_in_a_box_without_a_cap_prints_no_size() {
        let r = box_k(&["finding"], false);
        let door = FakeDoor::new(&r);
        let body = "x".repeat(100);
        let (out, _) = add_through(&door, &ADD_100, &body, false).await;
        assert_eq!(out.stdout, "2026-11-21-sized\n");
        let (out, _) = add_through(
            &door,
            &[
                "--title", "Other", "--kind", "finding", "--text", "body", "-",
            ],
            &body,
            true,
        )
        .await;
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(
            v,
            json!({"schema_version": 2, "done": true, "box": "k", "key": "2026-11-22-other", "path": "docs/boxes/k/k/2026-11-22-other.md"}),
            "{v}"
        );
    }

    /// A batched box with a cap: the size line of `add` follows the key, before the pending line.
    // mutation: `file` leaves the size out of a recorded add, or prints it after the pending line.
    #[tokio::test]
    async fn a_capped_add_in_a_batched_box_names_the_size_before_the_pending_line() {
        let r = box_k(&["finding"], false);
        r.write(
            "docs/boxes/k/k/readme.md",
            &BATCHED_README.replace("commit: batched\n", "commit: batched\nentry_cap: 200\n"),
        );
        committed(&r);
        let door = FakeDoor::new(&r);
        let (out, notes) = add_as(&door, &rec("s1"), &ADD_100, &"x".repeat(100), false).await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        assert_eq!(
            out.stdout,
            format!("2026-11-21-sized\nbytes: 100 of 200\n{PENDING}\n")
        );
    }

    /// With `--attach`, the size line of `add` follows the key, before the `attached:` lines.
    // mutation: `file` prints the `attached:` lines before the size line.
    #[tokio::test]
    async fn a_capped_add_with_attach_names_the_size_before_the_files() {
        let r = capped_box_k(200);
        committed(&r);
        let (_d, src) = outside_file("a.pdf", "A");
        let door = FakeDoor::new(&r);
        let mut args = ADD_100.to_vec();
        args.extend(["--attach", src.as_str()]);
        let (out, notes) = add_through(&door, &args, &"x".repeat(100), false).await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        let file = k_file("files", "2026-11-21-sized", "a.pdf");
        assert_eq!(
            out.stdout,
            format!("2026-11-21-sized\nbytes: 100 of 200\nattached: {file} (committed)\n")
        );
    }

    /// When no one-line command can carry the path, the answer still names the size, before the reason
    /// there is no commit line; `--json` carries it beside `"commit": null`.
    // mutation: `changed` drops the size in the arm without a commit line.
    #[test]
    fn a_change_with_no_commit_line_names_the_size_before_the_reason() {
        let rel = "docs/boxes/k/k/e[x].md";
        let why = commit_line("k", "now", "e-x", &[rel]).unwrap_err();
        let size = json!({"bytes": 10, "entry_cap": 200});

        let out = changed(false, "k", "now", "e-x", &[rel], size.clone(), &no_guard());
        assert_eq!(
            out.stdout,
            format!("e-x\nbytes: 10 of 200\nno commit line: {why}\n")
        );

        let out = changed(true, "k", "now", "e-x", &[rel], size, &no_guard());
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(
            (&v["bytes"], &v["entry_cap"], &v["commit"]),
            (&json!(10), &json!(200), &Value::Null),
            "{v}"
        );
        assert_eq!(v["commit_not_printed"], json!(why), "{v}");
    }

    /// The readme of a box says "add with a title and leave the body empty: the entry takes the
    /// skeleton". The real door files that call with the `## Entry template` section as the body.
    // mutation: `entry_of` refuses a missing `body` again.
    #[tokio::test]
    async fn an_add_with_a_title_and_no_body_files_the_entry_template() {
        use super::super::door::worktree_testkit::{readme, session_with_readme};
        let templated = readme("k", "finding, decision", None).replace(
            "The readme body.\n",
            "How to add.\n\n## Entry template\n\n**Summary:** say it here\n\n**Symptom:** what you saw\n",
        );
        let s = session_with_readme(&templated, &[]);
        let door = LibrarianDoor::new(&s.ctx).unwrap();
        let (out, notes) = add_through(
            &door,
            &["--title", "No body", "--kind", "finding"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        let key = out.stdout.lines().next().unwrap().to_string();
        let path = s.wt.join(format!("docs/boxes/k/k/{key}.md"));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("**Summary:** say it here"), "{text}");
        // A body that is given but blank is still refused: only a missing one means the template.
        let (out, _) = add_through(
            &door,
            &[
                "--title", "Blank", "--kind", "finding", "--text", "body", "-",
            ],
            "  \n",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");
    }

    /// A box with no `## Entry template`: an add with a title and no body must not file an empty
    /// entry silently.
    #[tokio::test]
    async fn an_add_with_no_body_in_a_box_without_a_template_is_refused_and_writes_nothing() {
        use super::super::door::worktree_testkit::{readme, session_with_readme};
        let s = session_with_readme(&readme("k", "finding, decision", None), &[]);
        let door = LibrarianDoor::new(&s.ctx).unwrap();
        let (out, notes) = add_through(
            &door,
            &["--title", "No body", "--kind", "finding"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?} {notes}");
        assert!(out.stdout.contains("body"), "{out:?}");
    }

    /// The real door, not the fake one: the cap counts the text of the body that `add` checks and
    /// prints, so an entry filed at cap minus one bytes grows by one byte to the cap. The stored body
    /// ends with a line break that `doc(get)` keeps, and `edit` must not count it.
    // mutation: `rewrite_entry` measures `new_body.len()` of the body `doc(get)` returns.
    #[tokio::test]
    async fn an_entry_filed_one_byte_under_the_cap_grows_by_one_byte_through_the_real_door() {
        use super::super::door::worktree_testkit::{readme, session_with_readme};
        let capped = readme("k", "finding, decision", None).replace(
            "initial_status: open\n",
            "initial_status: open\nentry_cap: 200\n",
        );
        let s = session_with_readme(&capped, &[]);
        let door = LibrarianDoor::new(&s.ctx).unwrap();
        let body = format!("Q{}", "x".repeat(198));
        let (out, notes) = add_through(
            &door,
            &[
                "--title", "Grows", "--kind", "finding", "--text", "body", "-",
            ],
            &body,
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        let key = out.stdout.lines().next().unwrap().to_string();
        assert!(out.stdout.contains("bytes: 199 of 200"), "{out:?}");
        let rec = Recorder::none();
        for (old, new, ok) in [("Q", "RR", true), ("RR", "SSS", false)] {
            let mut notes = Vec::new();
            let rw = rewrite_args(
                door.root(),
                "k",
                RewriteVerb::Edit,
                &strings(&[&key, "--old", old, "--new", new]),
                &mut "".as_bytes(),
                &mut Vec::new(),
            )
            .unwrap();
            let out = rewrite(&door, "k", &rw, false, &rec, &mut notes).await;
            assert_eq!(out.code == 0, ok, "{old} -> {new}: {out:?}");
            if ok {
                assert!(out.stdout.contains("bytes: 200 of 200"), "{out:?}");
            }
        }
    }

    /// A split `add` names the size of the INDEX entry, on the line after the key and before `split:`.
    // mutation: the line follows `split:`, or names the size of the whole body.
    #[tokio::test]
    async fn a_split_add_names_the_size_of_the_index_entry_before_the_split_line() {
        use super::super::door::worktree_testkit::{readme, session_with_readme};
        let capped = readme("k", "finding, decision", None).replace(
            "initial_status: open\n",
            "initial_status: open\nentry_cap: 200\n",
        );
        let s = session_with_readme(&capped, &[]);
        let door = LibrarianDoor::new(&s.ctx).unwrap();
        let part = "word ".repeat(22);
        let body = format!("Intro.\n\n## Part one\n\n{part}\n\n## Part two\n\n{part}\n");
        assert!(body.len() > 200, "precondition: the body is over the cap");
        let (out, notes) = add_through(&door, &ADD_100, &body, false).await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        let lines: Vec<&str> = out.stdout.lines().collect();
        let key = lines[0];
        let used: usize = lines[1]
            .strip_prefix("bytes: ")
            .and_then(|s| s.strip_suffix(" of 200"))
            .unwrap_or_else(|| panic!("the size line follows the key: {out:?}"))
            .parse()
            .unwrap();
        assert!(used <= 200 && used < body.len(), "{used} {out:?}");
        assert!(lines[2].starts_with("split: "), "{out:?}");
        // The size is that of the index entry's text, as the cap counts it and `edit` measures it:
        // the body on disk without the line breaks the door puts around it.
        let text = std::fs::read_to_string(s.wt.join(format!("docs/boxes/k/k/{key}.md"))).unwrap();
        let on_disk = FakeDoor::split(&text).1.trim().len();
        assert_eq!(used, on_disk, "{text}");
    }

    // mutation: look the box up after the input is read, as the verbs did.
    #[tokio::test]
    async fn a_write_on_an_unknown_box_names_the_box_before_it_reads_the_input() {
        let r = box_k(&["finding"], false);
        let rec = Recorder::none();
        let none = || -> &'static [u8] { b"" };
        let mut reason = String::new();
        // Each call also has a bad input: no body, no text, no `--old`, no status.
        let outs = [
            add(
                r.path(),
                "nosuch",
                &strings(&["--title", "x"]),
                false,
                &mut none(),
                &mut reason,
                &rec,
            )
            .await
            .unwrap(),
            now(
                r.path(),
                "nosuch",
                &strings(&["x"]),
                false,
                &mut none(),
                &mut reason,
                &rec,
            )
            .await
            .unwrap(),
            edit(
                r.path(),
                "nosuch",
                &strings(&["x"]),
                false,
                &mut none(),
                &mut reason,
                &rec,
            )
            .await
            .unwrap(),
            close(
                r.path(),
                "nosuch",
                &strings(&["x"]),
                false,
                &mut none(),
                &mut reason,
                &rec,
            )
            .await
            .unwrap(),
            supersede(
                r.path(),
                "nosuch",
                &strings(&["x"]),
                false,
                &mut none(),
                &mut reason,
                &rec,
            )
            .await
            .unwrap(),
            reaffirm(
                r.path(),
                "nosuch",
                &strings(&["x"]),
                false,
                &mut none(),
                &mut reason,
                &rec,
            )
            .await
            .unwrap(),
        ];
        for (verb, out) in ["add", "now", "edit", "close", "supersede", "reaffirm"]
            .iter()
            .zip(&outs)
        {
            assert_eq!(out.code, 2, "{verb}: {out:?}");
            assert!(
                out.stdout
                    .starts_with("NOT DONE — no collection \"nosuch\" has a readme"),
                "{verb}: the box is named first: {out:?}"
            );
        }
        // A box that exists keeps the input refusals: the check is about the box only.
        let out = add(
            r.path(),
            "k",
            &strings(&["--title", "x"]),
            false,
            &mut none(),
            &mut reason,
            &rec,
        )
        .await
        .unwrap();
        assert_eq!(out.code, 2, "{out:?}");
        assert!(!out.stdout.contains("no collection"), "{out:?}");
        // The key is checked as the readers check it: a key that is no key is named too.
        let out = add(
            r.path(),
            "No Such",
            &strings(&["--title", "x"]),
            false,
            &mut none(),
            &mut reason,
            &rec,
        )
        .await
        .unwrap();
        assert!(
            out.stdout.contains("\"No Such\" names no collection"),
            "{out:?}"
        );
    }

    #[tokio::test]
    async fn add_takes_its_json_from_a_file_named_with_an_at_sign() {
        let r = box_k(&["residual", "finding"], false);
        let payload =
            r#"{"entry_kind":"residual","title":"T","body":"b","fields":{"direction":"box"}}"#;
        let want = json!({
            "action": "create", "collection": "k", "kind": "residual", "title": "T", "body": "b",
            "extra": {"direction": "box"},
        });
        let dir = tempfile::TempDir::new().unwrap();
        let file = dir.path().join("entry.json");
        std::fs::write(&file, payload).unwrap();
        let arg = format!("@{}", file.display());

        // The file stands for the JSON argument: the door sees the same call as with the text.
        let door = FakeDoor::new(&r);
        let (out, _) = add_through(&door, &[arg.as_str()], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(door.calls(), vec![want]);

        // A file that is not there, and one that is not JSON, are refused and name the file;
        // nothing reaches the door.
        let missing = format!("@{}", dir.path().join("none.json").display());
        let bad = dir.path().join("bad.json");
        std::fs::write(&bad, "not json").unwrap();
        let bad_arg = format!("@{}", bad.display());
        for (arg, starts) in [
            (missing.as_str(), "cannot read the file"),
            (bad_arg.as_str(), "the file"),
        ] {
            let door = FakeDoor::new(&r);
            let (out, _) = add_through(&door, &[arg], "", false).await;
            assert_eq!(out.code, 2, "{arg}: {out:?}");
            assert!(
                out.stdout.starts_with(&format!("NOT DONE — {starts}")),
                "{arg}: {out:?}"
            );
            assert!(out.stdout.contains(&arg[1..]), "names the file: {out:?}");
            assert!(door.calls().is_empty(), "{arg}: {:?}", door.calls());
        }
    }

    #[tokio::test]
    async fn add_takes_the_json_that_the_residuals_add_script_takes() {
        let r = box_k(&["residual", "finding"], false);
        let payload = r#"{"entry_kind":"residual","title":"T","body":"b","status":"open","fields":{"direction":"box"}}"#;
        let want = json!({
            "action": "create", "collection": "k", "kind": "residual", "title": "T", "body": "b",
            "status": "open", "extra": {"direction": "box"},
        });
        // As the first argument.
        let door = FakeDoor::new(&r);
        let (out, _) = add_through(&door, &[payload], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(door.calls(), vec![want.clone()]);
        // On stdin, as `codescout box residuals add < entry.json` sends it.
        let r = box_k(&["residual", "finding"], false);
        let door = FakeDoor::new(&r);
        let (out, _) = add_through(&door, &[], payload, false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(door.calls(), vec![want]);
        // The head as the argument and the body raw from stdin, as `residuals add` documents it.
        let r = box_k(&["residual", "finding"], false);
        let door = FakeDoor::new(&r);
        let head = r#"{"entry_kind": "residual", "title": "T"}"#;
        let (out, _) =
            add_through(&door, &[head, "--text", "body", "-"], "C:\\temp\n", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(door.calls()[0]["body"], "C:\\temp\n");
        // The refusal texts of `residuals add` where they apply; nothing reaches the door.
        for (args, stdin, starts) in [
            (vec!["not json"], "", "no entry was given"),
            (vec![], "not json", "the input on stdin is not JSON"),
            (vec![], "[1]", "the input must be one JSON object"),
            (
                vec![r#"{"title": " ", "body": "b"}"#],
                "",
                "`title` is missing or empty",
            ),
            (
                vec![r#"{"title": "t", "body": 3}"#],
                "",
                "`body` is missing or empty",
            ),
            (
                vec![r#"{"title": "t", "body": "b", "fields": []}"#],
                "",
                "`fields` must be a JSON object",
            ),
            (
                vec![r#"{"title": "t", "body": "b", "status": 5}"#],
                "",
                "`status` must be a string when given",
            ),
        ] {
            let door = FakeDoor::new(&r);
            let (out, _) = add_through(&door, &args, stdin, false).await;
            assert_eq!(out.code, 2, "{args:?}: {out:?}");
            assert!(
                out.stdout.starts_with(&format!("NOT DONE — {starts}")),
                "{args:?}: {out:?}"
            );
            assert!(door.calls().is_empty(), "{args:?}: nothing is filed");
        }
    }

    #[tokio::test]
    async fn add_refuses_a_live_entry_with_the_same_normalised_title_and_names_it() {
        let r = box_k(&["finding"], false);
        entry(
            &r,
            "2026-11-01-cache-policy",
            "Cache policy!",
            "open",
            false,
        );
        let door = FakeDoor::new(&r);
        let (out, _) = add_through(
            &door,
            &["--title", "  cache   POLICY", "--text", "body", "-"],
            "b\n",
            false,
        )
        .await;
        assert!(door.calls().is_empty(), "no door call: {:?}", door.calls());
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout
                .starts_with("NOT DONE — a live entry already has this title: "),
            "{out:?}"
        );
        assert!(
            out.stdout
                .contains("/docs/boxes/k/k/2026-11-01-cache-policy.md (`Cache policy!`)"),
            "the refusal names the entry: {out:?}"
        );
    }

    #[tokio::test]
    async fn add_files_a_title_that_only_an_archived_or_terminal_entry_has() {
        let r = box_k(&["finding"], false);
        entry(&r, "2026-11-01-cache-policy", "Cache policy", "done", false);
        entry(&r, "2026-10-01-cache-policy", "Cache policy", "open", true);
        let door = FakeDoor::new(&r);
        let (out, _) = add_through(
            &door,
            &["--title", "Cache policy", "--text", "body", "-"],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            door.calls().len(),
            1,
            "the entry is filed: {:?}",
            door.calls()
        );
    }

    #[tokio::test]
    async fn add_without_a_kind_in_a_box_with_two_kinds_lists_them() {
        let r = box_k(&["finding", "question"], false);
        let door = FakeDoor::new(&r);
        let (out, _) = add_through(
            &door,
            &["--title", "T", "--text", "body", "-"],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.starts_with(
                "NOT DONE — no entry kind was given, and box `k` declares 2 entry kinds: finding, question\n"
            ),
            "{out:?}"
        );
        assert!(door.calls().is_empty());
    }

    #[tokio::test]
    async fn add_without_a_kind_in_a_box_with_one_kind_uses_it() {
        let r = box_k(&["finding"], false);
        let door = FakeDoor::new(&r);
        let (out, _) = add_through(
            &door,
            &["--title", "T", "--text", "body", "-"],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(door.calls()[0]["kind"], "finding");
    }

    #[tokio::test]
    async fn add_refuses_a_mis_escaped_json_object_and_a_non_utf8_text_source_and_writes_nothing() {
        let r = box_k(&["finding"], false);
        // A JSON object whose body holds `\t` from `C:\temp` written by hand, as the first argument
        // and on stdin: the guard of `text_fields` refuses it and names the `--text` form.
        let mis_escaped = r#"{"title": "t", "body": "see C:\temp\new"}"#;
        for (args, stdin) in [(vec![mis_escaped], ""), (vec![], mis_escaped)] {
            let door = FakeDoor::new(&r);
            let (out, _) = add_through(&door, &args, stdin, false).await;
            assert_eq!(out.code, 2, "{out:?}");
            assert!(
                out.stdout.starts_with("NOT DONE — `/body` holds a \\t"),
                "{out:?}"
            );
            assert!(out.stdout.contains("--text body -"), "{out:?}");
            assert!(door.calls().is_empty());
        }
        // `--encoded` says a program wrote it: the tab goes through.
        let door = FakeDoor::new(&r);
        let (out, _) = add_through(&door, &[mis_escaped, "--encoded"], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        // A `--text` source that is not UTF-8 is refused by the grammar, and nothing is written.
        let bad = r.path().join("bad.txt");
        std::fs::write(&bad, b"ok \xff\xfe").unwrap();
        let door = FakeDoor::new(&r);
        let (out, _) = add_through(
            &door,
            &["--title", "U", "--text", "body", bad.to_str().unwrap()],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains("is not valid UTF-8"), "{out:?}");
        assert!(door.calls().is_empty());
        assert!(!r.path().join("docs/boxes/k/k/2026-11-21-u.md").exists());
    }

    /// What a [`ScriptedDoor`] answers to `create` in place of the wrapped door.
    enum Create {
        /// The door refuses, with this error.
        Fail(fn() -> anyhow::Error),
        /// The door files the entry and answers without its `key`.
        Unkeyed,
        /// The door files the entry and answers as the derived path of an opted-in checkout does
        /// (E4c-2): `key` and the git-root-relative `rel_path`, with no `id` and no `abs_path`.
        Derived,
    }

    /// A [`FakeDoor`] whose `create` is scripted; every other action is the fake's.
    struct ScriptedDoor {
        inner: FakeDoor,
        create: Create,
    }

    #[async_trait::async_trait]
    impl DocDoor for ScriptedDoor {
        async fn call(&self, input: Value) -> Result<Value> {
            if input["action"] != "create" {
                return self.inner.call(input).await;
            }
            match &self.create {
                Create::Fail(error) => Err(error()),
                Create::Unkeyed => {
                    let mut answer = self.inner.call(input).await?;
                    answer.as_object_mut().unwrap().remove("key");
                    Ok(answer)
                }
                Create::Derived => {
                    let answer = self.inner.call(input).await?;
                    let abs = answer["abs_path"].as_str().unwrap();
                    let rel = Path::new(abs)
                        .strip_prefix(self.inner.root())
                        .map(crate::util::fs::to_forward_slash)
                        .unwrap();
                    Ok(json!({"key": answer["key"], "rel_path": rel}))
                }
            }
        }

        fn root(&self) -> &Path {
            self.inner.root()
        }

        async fn set_anchors(&self, id: &str, anchors: &[Anchor]) -> Result<Value> {
            self.inner.set_anchors(id, anchors).await
        }
    }

    #[tokio::test]
    async fn add_files_a_title_that_only_the_readme_of_the_box_has() {
        // The readme of the box is its schema, not an entry: its title blocks nothing.
        let r = box_k(&["finding"], false);
        let readme = std::fs::read_to_string(r.path().join("docs/boxes/k/k/readme.md")).unwrap();
        assert!(readme.contains("title: K\n"), "{readme}");
        let door = FakeDoor::new(&r);
        let (out, _) = add_through(
            &door,
            &["--title", "K", "--text", "body", "-"],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(out.stdout, "2026-11-21-k\n");
        assert_eq!(door.calls().len(), 1, "the entry is filed");
    }

    #[tokio::test]
    async fn add_words_a_refusal_of_the_door_as_not_done_and_files_nothing() {
        let r = box_k(&["finding"], false);
        let head = ["--title", "T", "--text", "body", "-"];
        // A refusal of `doc` keeps its message and its hint.
        let door = ScriptedDoor {
            inner: FakeDoor::new(&r),
            create: Create::Fail(|| {
                RecoverableError::with_hint("the collection is unknown", "reindex").into()
            }),
        };
        let (out, _) = add_through(&door, &head, "b\n", false).await;
        assert_eq!(out.code, 2, "{out:?}");
        assert_eq!(
            out.stdout,
            "NOT DONE — the collection is unknown\nreindex\n"
        );
        // A missing required field adds a concrete --<field> <value> flag hint when none is set.
        let req_root = Repo::new();
        let req_readme = "---\ntitle: K\nlifetime: ledger\nentry_kinds: [finding]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nfields:\n  severity:\n    type: enum\n    values: [high, med, low]\n    required: true\n---\n";
        req_root.write("docs/boxes/k/k/readme.md", req_readme);
        let req_door = ScriptedDoor {
            inner: FakeDoor::new(&req_root),
            create: Create::Fail(|| {
                RecoverableError::new(
                    "the entry cannot be created: field \"severity\" is required by the collection readme and the entry has none (one of high, med, low); fix each problem named",
                )
                .into()
            }),
        };
        let (out, _) = add_through(&req_door, &head, "b\n", false).await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout
                .contains("`--severity <value>` (e.g. `--severity high`)"),
            "{out:?}"
        );
        // Any other failure of the door is a refusal on one line too, not a traceback.
        let door = ScriptedDoor {
            inner: FakeDoor::new(&r),
            create: Create::Fail(|| anyhow::anyhow!("the librarian database is locked")),
        };
        let (out, _) = add_through(&door, &head, "b\n", true).await;
        assert_eq!(out.code, 2, "{out:?}");
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(
            v,
            json!({"done": false, "not_done": "the librarian database is locked"})
        );
        assert_eq!(
            std::fs::read_dir(r.path().join("docs/boxes/k/k"))
                .unwrap()
                .count(),
            1,
            "only the readme: nothing was filed"
        );
    }

    #[tokio::test]
    async fn add_prints_the_key_of_the_new_file_when_the_answer_of_the_door_names_none() {
        let r = box_k(&["finding"], false);
        let door = ScriptedDoor {
            inner: FakeDoor::new(&r),
            create: Create::Unkeyed,
        };
        let (out, _) = add_through(
            &door,
            &["--title", "Cache policy", "--text", "body", "-"],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout, "2026-11-21-cache-policy\n",
            "the key is the file's name"
        );
        assert!(r
            .path()
            .join("docs/boxes/k/k/2026-11-21-cache-policy.md")
            .exists());
    }

    #[tokio::test]
    async fn add_refuses_a_key_the_entry_does_not_have_and_names_the_keys_it_has() {
        // A key the entry does not have is refused, so a misspelt key (`source` at the top level,
        // which belongs in `fields`) is not dropped without a word.
        let r = box_k(&["finding"], false);
        let door = FakeDoor::new(&r);
        let (out, _) = add_through(
            &door,
            &[r#"{"title": "T", "body": "b", "source": "docs/x.md"}"#],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert_eq!(
            out.stdout,
            "NOT DONE — `source` is not a key of an entry; the keys are: entry_kind (or kind), title, body, status, fields, tags, distinct_from, relations\n"
        );
        assert!(door.calls().is_empty(), "nothing is filed");
    }

    /// [`add_through`] for a collection that declares `confidence`, with the notes of the parse added
    /// to the answer, as [`add`] adds them.
    async fn add_declaring(door: &dyn DocDoor, input: &str, json: bool) -> Outcome {
        let declared = BTreeMap::from([("confidence".to_string(), FieldType::Scalar)]);
        let mut parse_notes = Vec::new();
        let mut notes = Vec::new();
        let mut reason = String::new();
        let out = match parse(
            door.root(),
            &strings(&[input]),
            &declared,
            &mut "".as_bytes(),
            &mut parse_notes,
        ) {
            Ok(entry) => {
                let out = file(
                    door,
                    "k",
                    &entry,
                    json,
                    &mut notes,
                    &mut reason,
                    &Recorder::none(),
                )
                .await;
                super::super::read::with_notes(out, &parse_notes, json)
            }
            Err(r) => refused(json, &r),
        };
        out
    }

    #[tokio::test]
    async fn add_moves_a_declared_field_under_fields() {
        let note = "moved `confidence` under `fields`";
        let input = r#"{"title": "T", "kind": "finding", "body": "b", "confidence": "high"}"#;
        for json in [false, true] {
            let r = box_k(&["finding"], false);
            let door = FakeDoor::new(&r);
            let out = add_declaring(&door, input, json).await;
            assert_eq!(out.code, 0, "{json}: {out:?}");
            assert_eq!(
                create_call(&door)["extra"]["confidence"],
                "high",
                "{json}: the field is filed"
            );
            if json {
                let v: Value = serde_json::from_str(&out.stdout).unwrap();
                assert_eq!(v["done"], true, "{v}");
                assert_eq!(v["notes"], json!([note]), "{v}");
            } else {
                let notes: Vec<&str> = out
                    .stdout
                    .lines()
                    .filter(|l| l.starts_with("note: "))
                    .collect();
                assert_eq!(notes, [format!("note: {note}")], "{out:?}");
            }
        }
    }

    /// `add <args>` with `stdin` for a collection that declares the field `name` (no field for
    /// `None`), with the notes of the parse added to the answer, as [`add`] adds them.
    async fn add_args_declaring(
        door: &dyn DocDoor,
        name: Option<&str>,
        args: &[&str],
        stdin: &str,
        json: bool,
    ) -> Outcome {
        let declared: BTreeMap<String, FieldType> = name
            .map(|n| (n.to_string(), FieldType::Scalar))
            .into_iter()
            .collect();
        let mut parse_notes = Vec::new();
        let mut notes = Vec::new();
        let mut reason = String::new();
        match parse(
            door.root(),
            &strings(args),
            &declared,
            &mut stdin.as_bytes(),
            &mut parse_notes,
        ) {
            Ok(entry) => {
                let out = file(
                    door,
                    "k",
                    &entry,
                    json,
                    &mut notes,
                    &mut reason,
                    &Recorder::none(),
                )
                .await;
                super::super::read::with_notes(out, &parse_notes, json)
            }
            Err(r) => refused(json, &r),
        }
    }

    // A collection that declares a field named `reason` reads `--text reason -` as that field, as
    // it reads `reason` at the top level of the JSON: one reading. Without such a field the name
    // is read as the body, the one text of `add`.
    // mutation: rule 2 renames a declared field to the body, or no longer renames an undeclared one.
    #[tokio::test]
    async fn add_keeps_a_declared_text_name_as_its_field_and_reads_it_as_the_body_otherwise() {
        let text = ["--title", "T", "--kind", "finding", "--text", "reason", "-"];
        // `add` needs a body: with the field declared, the JSON gives it.
        let with_body: Vec<&str> = text.iter().copied().chain([r#"{"body": "b"}"#]).collect();
        for (declared, args, note) in [
            (
                Some("reason"),
                &with_body[..],
                "moved `reason` under `fields`",
            ),
            (
                None,
                &text[..],
                "read `--text reason` as `--text body`: `body` is the one text of this verb",
            ),
        ] {
            for json in [false, true] {
                let r = box_k(&["finding"], false);
                let door = FakeDoor::new(&r);
                let out = add_args_declaring(&door, declared, args, "why\n", json).await;
                assert_eq!(out.code, 0, "{declared:?} {json}: {out:?}");
                let create = create_call(&door);
                if declared.is_some() {
                    assert_eq!(create["extra"]["reason"], "why\n", "{create}");
                    assert_eq!(create["body"], "b", "the body is the JSON's: {create}");
                } else {
                    assert_eq!(create["body"], "why\n", "{create}");
                    assert!(create["extra"].get("reason").is_none(), "{create}");
                }
                if json {
                    let v: Value = serde_json::from_str(&out.stdout).unwrap();
                    assert_eq!(v["done"], true, "{v}");
                    assert_eq!(v["notes"], json!([note]), "{v}");
                } else {
                    let notes: Vec<&str> = out
                        .stdout
                        .lines()
                        .filter(|l| l.starts_with("note: "))
                        .collect();
                    assert_eq!(notes, [format!("note: {note}")], "{out:?}");
                }
            }
        }
    }

    #[tokio::test]
    async fn add_moves_a_top_level_revisit_by_under_fields() {
        let note = "moved `revisit_by` under `fields`";
        let input = r#"{"title": "T", "kind": "finding", "body": "b", "status": "blocked", "revisit_by": "2099-01-01"}"#;
        for json in [false, true] {
            let r = box_k(&["finding"], false);
            let door = FakeDoor::new(&r);
            let out = add_declaring(&door, input, json).await;
            assert_eq!(out.code, 0, "{json}: {out:?}");
            let create = create_call(&door);
            assert_eq!(create["status"], "blocked", "{json}: {create}");
            assert_eq!(
                create["extra"]["revisit_by"], "2099-01-01",
                "{json}: {create}"
            );
            if json {
                let v: Value = serde_json::from_str(&out.stdout).unwrap();
                assert_eq!(v["done"], true, "{v}");
                assert_eq!(v["notes"], json!([note]), "{v}");
            } else {
                let notes: Vec<&str> = out
                    .stdout
                    .lines()
                    .filter(|l| l.starts_with("note: "))
                    .collect();
                assert_eq!(notes, [format!("note: {note}")], "{out:?}");
            }
        }
    }

    #[tokio::test]
    async fn add_moves_a_top_level_revisit_when_under_fields() {
        let note = "moved `revisit_when` under `fields`";
        let input = r#"{"title": "T", "kind": "finding", "body": "b", "status": "blocked", "revisit_when": "a host exists"}"#;
        for json in [false, true] {
            let r = box_k(&["finding"], false);
            let door = FakeDoor::new(&r);
            let out = add_declaring(&door, input, json).await;
            assert_eq!(out.code, 0, "{json}: {out:?}");
            let create = create_call(&door);
            assert_eq!(
                create["extra"]["revisit_when"], "a host exists",
                "{json}: {create}"
            );
            if json {
                let v: Value = serde_json::from_str(&out.stdout).unwrap();
                assert_eq!(v["done"], true, "{v}");
                assert_eq!(v["notes"], json!([note]), "{v}");
            } else {
                let notes: Vec<&str> = out
                    .stdout
                    .lines()
                    .filter(|l| l.starts_with("note: "))
                    .collect();
                assert_eq!(notes, [format!("note: {note}")], "{out:?}");
            }
        }
    }

    #[tokio::test]
    async fn add_still_refuses_an_undeclared_top_level_key_and_files_nothing() {
        for input in [
            r#"{"title": "T", "kind": "finding", "bogus": "x"}"#,
            r#"{"title": "T", "kind": "finding", "confidence": "high", "bogus": "x"}"#,
            r#"{"title": "T", "kind": "finding", "revisit_by": "2099-01-01", "bogus": "x"}"#,
        ] {
            for json in [false, true] {
                let r = box_k(&["finding"], false);
                let before = files_of_box_k(&r);
                let door = FakeDoor::new(&r);
                let out = add_declaring(&door, input, json).await;
                assert_eq!(out.code, 2, "{input} {json}: {out:?}");
                assert!(
                    out.stdout.contains("`bogus` is not a key of an entry"),
                    "{input}: {out:?}"
                );
                assert!(!out.stdout.contains("note:"), "{input}: {out:?}");
                assert!(door.calls().is_empty(), "{input}: nothing is filed");
                assert_eq!(files_of_box_k(&r), before, "{input}: no file changed");
            }
        }
    }

    #[tokio::test]
    async fn add_refuses_a_field_given_both_at_the_top_and_under_fields() {
        for input in [
            r#"{"title": "T", "kind": "finding", "confidence": "a", "fields": {"confidence": "b"}}"#,
            r#"{"title": "T", "kind": "finding", "revisit_by": "2099-01-01", "fields": {"revisit_by": "2099-02-02"}}"#,
        ] {
            for json in [false, true] {
                let r = box_k(&["finding"], false);
                let before = files_of_box_k(&r);
                let door = FakeDoor::new(&r);
                let out = add_declaring(&door, input, json).await;
                assert_eq!(out.code, 2, "{input} {json}: {out:?}");
                assert!(
                    out.stdout
                        .contains("both at the top level and under `fields`"),
                    "{input}: {out:?}"
                );
                assert!(door.calls().is_empty(), "{input}: nothing is filed");
                assert_eq!(files_of_box_k(&r), before, "{input}: no file changed");
            }
        }
    }

    /// `git <args>` in `dir`, with the variables that redirect git removed and an identity.
    pub(super) fn git(dir: &Path, args: &[&str]) -> String {
        let mut cmd = std::process::Command::new("git");
        cmd.args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .arg("-C")
            .arg(dir)
            .args(args);
        for var in crate::util::git_env::GIT_REDIRECTING_ENV {
            cmd.env_remove(var);
        }
        let out = cmd.output().unwrap();
        assert!(out.status.success(), "git {args:?}: {:?}", out.stderr);
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// The repository of `r` with its files committed, a local identity, no signing and a hooks
    /// folder of its own, so the commit step reads no machine configuration.
    pub(super) fn committed(r: &Repo) {
        let root = r.path();
        for (k, v) in [
            ("user.name", "t"),
            ("user.email", "t@example.com"),
            ("commit.gpgsign", "false"),
        ] {
            git(root, &["config", k, v]);
        }
        let hooks = root.join(".git/no-hooks");
        std::fs::create_dir_all(&hooks).unwrap();
        git(root, &["config", "core.hooksPath", hooks.to_str().unwrap()]);
        git(root, &["add", "-A"]);
        git(root, &["commit", "-q", "-m", "first"]);
    }

    /// The `create` call the door got, as `file_entry_in` made it.
    fn create_call(door: &FakeDoor) -> Value {
        door.calls()
            .into_iter()
            .find(|c| c["action"] == "create")
            .expect("a create call")
    }

    fn in_90_days() -> String {
        (chrono::Local::now().date_naive() + chrono::Duration::days(90)).to_string()
    }

    const K_README: &str = "docs/boxes/k/k/readme.md";

    #[tokio::test]
    async fn add_of_kind_memory_to_a_box_without_the_kind_adds_it_to_the_readme_and_says_so() {
        let r = box_k(&["note", "decision"], true);
        committed(&r);
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let door = FakeDoor::new(&r);
        let (out, notes) = add_through(
            &door,
            &[
                "--kind",
                "memory",
                "--title",
                "Cache policy",
                "--text",
                "body",
                "-",
            ],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        let readme = std::fs::read_to_string(r.path().join(K_README)).unwrap();
        assert!(
            readme.contains("entry_kinds: [\"note\",\"decision\",\"memory\"]"),
            "{readme}"
        );
        assert!(
            readme.contains("anchored_kinds: [\"decision\",\"memory\"]"),
            "{readme}"
        );
        assert!(readme.contains("\"kept\":\"deferred\""), "{readme}");
        assert!(readme.contains("The readme body."), "{readme}");
        for change in [
            "added `memory` to entry_kinds",
            "added `memory` to anchored_kinds",
            "added the status `kept: deferred`",
        ] {
            assert_eq!(
                out.stdout.matches(change).count(),
                1,
                "one line names {change}: {}",
                out.stdout
            );
        }
        let create = create_call(&door);
        assert_eq!(create["status"], "kept", "{create}");
        assert_eq!(create["extra"]["revisit_by"], in_90_days(), "{create}");
        // The add commit holds the entry alone; the readme is the line the answer prints.
        assert_eq!(git(r.path(), &["rev-parse", "HEAD~1"]), head, "{notes}");
        let entry_key = out.stdout.lines().next().unwrap();
        assert_eq!(
            git(r.path(), &["show", "--name-only", "--format=", "HEAD"]),
            format!("docs/boxes/k/k/{entry_key}.md")
        );
        assert!(
            out.stdout.contains(&format!(
                "git add -- {K_README} && git commit -m 'docs(trackers): k: readme memory' -- {K_README}\n"
            )),
            "{}",
            out.stdout
        );
        assert!(
            !git(r.path(), &["status", "--porcelain", "--", K_README]).is_empty(),
            "the readme change is left uncommitted"
        );
    }

    /// The box `k` as the door writes a readme: JSON flow values, statuses in a non-alphabetical order.
    const JSON_README: &str = "---\ntitle: K\nlifetime: ledger\nentry_kinds: [\"finding\",\"decision\"]\nstatuses: {\"open\":\"open\",\"zeta\":\"blocked\",\"done\":\"terminal\"}\ninitial_status: open\ncommit: new-entries\n---\nThe readme body.\n";

    #[tokio::test]
    async fn a_refused_add_of_a_memory_leaves_the_readme_as_it_was() {
        let r = box_k(&["finding"], true);
        r.write(K_README, JSON_README);
        entry(&r, "2026-11-01-same", "Same", "open", false);
        committed(&r);
        let before = std::fs::read(r.path().join(K_README)).unwrap();
        let door = FakeDoor::new(&r);
        let (out, notes) = add_through(
            &door,
            &["--kind", "memory", "--title", "Same", "--text", "body", "-"],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?} {notes}");
        assert!(
            out.stdout.contains("already has this title"),
            "{}",
            out.stdout
        );
        assert_eq!(
            std::fs::read(r.path().join(K_README)).unwrap(),
            before,
            "nothing is written"
        );
        assert_eq!(
            *door.readme_updates.lock().unwrap(),
            2,
            "the set-up and its undo"
        );
    }

    #[tokio::test]
    async fn a_refused_add_whose_readme_cannot_be_put_back_exits_1_and_names_the_change() {
        let r = box_k(&["finding"], true);
        r.write(K_README, JSON_README);
        entry(&r, "2026-11-01-same", "Same", "open", false);
        committed(&r);
        let door = FakeDoor::readme_budget(&r, 1);
        let (out, notes) = add_through(
            &door,
            &["--kind", "memory", "--title", "Same", "--text", "body", "-"],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 1, "{out:?} {notes}");
        assert!(out.stdout.contains(K_README), "{}", out.stdout);
        assert!(
            out.stdout.contains("added `memory` to entry_kinds"),
            "{}",
            out.stdout
        );
        assert!(
            out.stdout.contains("already has this title"),
            "{}",
            out.stdout
        );
    }

    #[tokio::test]
    async fn the_added_status_keeps_the_order_of_the_statuses_the_readme_has() {
        let r = box_k(&["finding"], true);
        r.write(K_README, JSON_README);
        committed(&r);
        let door = FakeDoor::new(&r);
        let (out, notes) = add_through(
            &door,
            &[
                "--kind",
                "memory",
                "--title",
                "Cache policy",
                "--text",
                "body",
                "-",
            ],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        let readme = std::fs::read_to_string(r.path().join(K_README)).unwrap();
        assert!(
            readme.contains(
                "statuses: {\"open\":\"open\",\"zeta\":\"blocked\",\"done\":\"terminal\",\"kept\":\"deferred\"}\n"
            ),
            "{readme}"
        );
    }

    #[tokio::test]
    async fn add_of_kind_memory_to_a_box_with_memory_kinds_lists_memory_among_them() {
        let r = box_k(&["law", "gotcha"], false);
        r.write(
            K_README,
            "---\ntitle: K\nlifetime: ledger\nentry_kinds: [law, gotcha]\nmemory_kinds: [law, gotcha]\nstatuses: {new: open, in-force: deferred, done: terminal}\ninitial_status: new\n---\nBody.\n",
        );
        committed(&r);
        let door = FakeDoor::new(&r);
        let (out, notes) = add_through(
            &door,
            &[
                "--kind",
                "memory",
                "--title",
                "Cache policy",
                "--text",
                "body",
                "-",
            ],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        let readme = std::fs::read_to_string(r.path().join(K_README)).unwrap();
        assert!(
            readme.contains("memory_kinds: [\"law\",\"gotcha\",\"memory\"]"),
            "{readme}"
        );
        assert_eq!(
            out.stdout.matches("added `memory` to memory_kinds").count(),
            1,
            "{}",
            out.stdout
        );
        let today = chrono::NaiveDate::from_ymd_opt(2026, 11, 24).unwrap();
        let view = super::super::open::open_box(
            r.path(),
            "k",
            today,
            false,
            &super::super::core::Session::none(),
            false,
        )
        .unwrap()
        .stdout;
        assert!(view.contains("memories (1):\n  - Cache policy\n"), "{view}");
    }

    #[tokio::test]
    async fn add_of_kind_memory_without_status_starts_in_the_first_deferred_status() {
        let r = box_k(&["memory"], false);
        r.write(
            K_README,
            "---\ntitle: K\nlifetime: ledger\nentry_kinds: [law, memory]\nstatuses: {new: open, in-force: deferred, done: terminal}\ninitial_status: new\n---\nBody.\n",
        );
        committed(&r);
        let door = FakeDoor::new(&r);
        let (out, notes) = add_through(
            &door,
            &[
                "--kind",
                "memory",
                "--title",
                "Cache policy",
                "--text",
                "body",
                "-",
            ],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        let create = create_call(&door);
        assert_eq!(create["status"], "in-force", "{create}");
        assert_eq!(create["extra"]["revisit_by"], in_90_days(), "{create}");
        assert!(
            !out.stdout.contains("readme"),
            "the box had the kind: {}",
            out.stdout
        );
        assert!(
            door.calls().iter().all(|c| c["action"] == "create"),
            "no readme write"
        );
    }

    /// A session whose box `k` has a readme that names its entry types, as `types_line` says.
    fn typed_box(types_line: &str) -> super::super::door::worktree_testkit::Session {
        super::super::door::worktree_testkit::session_with_readme(
            &format!(
                "---\nkind: collection\ntitle: k\nlifetime: ledger\n{types_line}\n---\nThe readme body.\n"
            ),
            &[],
        )
    }

    /// The frontmatter of the entry an `add` of `args` files in [`typed_box`].
    async fn added_in_typed_box(types_line: &str, args: &[&str]) -> Value {
        let s = typed_box(types_line);
        let door = LibrarianDoor::new(&s.ctx).unwrap();
        let mut all = vec!["--title", "T", "--text", "body", "-"];
        all.extend_from_slice(args);
        let (out, notes) = add_through(&door, &all, "b\n", false).await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        let key = out.stdout.lines().next().unwrap();
        let text = std::fs::read_to_string(s.wt.join(format!("docs/boxes/k/k/{key}.md"))).unwrap();
        let (fm, _) = crate::markdown::frontmatter::parse(&text).unwrap();
        let fm = fm.unwrap();
        json!({"entry_kind": fm.extra["entry_kind"], "status": fm.status})
    }

    async fn added_kind_without_flag(types_line: &str) -> Value {
        added_in_typed_box(types_line, &[]).await["entry_kind"].clone()
    }

    #[tokio::test]
    async fn an_add_that_names_no_kind_takes_the_first_kind_of_a_one_type_collection() {
        // box of `type: task`: `add --title T` files kind "task".
        assert_eq!(added_kind_without_flag("type: task").await, "task");
    }

    // mutation: `file_decision` takes only the one kind of a box that declares one.
    #[tokio::test]
    async fn an_anchored_add_that_names_no_kind_takes_the_first_kind_of_a_one_type_collection() {
        let entry = added_in_typed_box("type: law", &["--anchor", "src/a.rs"]).await;
        assert_eq!(entry["entry_kind"], "law", "{entry}");
    }

    #[tokio::test]
    async fn an_add_starts_at_the_initial_status_of_its_kinds_type() {
        let entry = added_in_typed_box("types: [task, decision]", &["--kind", "decision"]).await;
        assert_eq!(entry["status"], "accepted", "{entry}");
    }

    // mutation: `memory_setup` changes the readme of a collection that names its types.
    #[tokio::test]
    async fn a_memory_add_never_writes_type_keys_into_a_typed_readme() {
        // `law` lists `memory_kinds`, `task` lists none.
        for types_line in ["type: task", "type: law"] {
            let s = typed_box(types_line);
            let door = LibrarianDoor::new(&s.ctx).unwrap();
            let readme = s.wt.join(K_README);
            let before = std::fs::read(&readme).unwrap();
            let (out, notes) = add_through(
                &door,
                &["--kind", "memory", "--title", "T", "--text", "body", "-"],
                "b\n",
                false,
            )
            .await;
            assert_eq!(out.code, 2, "{types_line}: {out:?} {notes}");
            assert!(
                out.stdout.contains("entry_kind \"memory\" is not declared"),
                "{types_line}: {}",
                out.stdout
            );
            assert_eq!(std::fs::read(&readme).unwrap(), before, "{types_line}");
        }
    }

    #[tokio::test]
    async fn add_of_kind_memory_with_a_status_keeps_it() {
        let r = box_k(&["memory"], false);
        committed(&r);
        let door = FakeDoor::new(&r);
        let (out, notes) = add_through(
            &door,
            &[
                "--kind",
                "memory",
                "--status",
                "blocked",
                "--title",
                "Cache policy",
                "--text",
                "body",
                "-",
            ],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        let create = create_call(&door);
        assert_eq!(create["status"], "blocked", "{create}");
        assert!(create["extra"]["revisit_by"].is_null(), "{create}");
    }

    /// Breaks if `--revisit_by` is dropped as an unknown flag again: the agent that meant a date gets
    /// an entry without one, and a note that names no way to give it.
    #[test]
    fn a_revisit_by_flag_is_read_as_the_field_and_says_so() {
        let notes_of = |a: &[&str]| {
            let mut notes = Vec::new();
            let parsed = add_args(&strings(a), &BTreeMap::new(), &mut notes).unwrap();
            (parsed, notes)
        };
        for flag in ["--revisit_by", "--revisit-by", "--Revisit_By"] {
            let (a, n) = notes_of(&["--title", "T", flag, "2026-12-31"]);
            assert_eq!(
                a.fields.get("revisit_by"),
                Some(&json!("2026-12-31")),
                "{flag}"
            );
            assert_eq!(
                n,
                ["read `--revisit_by 2026-12-31` as `fields.revisit_by`"],
                "{flag}"
            );
        }
        let (a, n) = notes_of(&["--revisit_by=2026-12-31", "--title", "T"]);
        assert_eq!(a.fields.get("revisit_by"), Some(&json!("2026-12-31")));
        assert_eq!(n.len(), 1, "{n:?}");
        // A flag with no value is ignored and says so, as every other flag does.
        let (a, n) = notes_of(&["--title", "T", "--revisit_by"]);
        assert!(a.fields.get("revisit_by").is_none());
        assert_eq!(n, [no_value_note("--revisit_by")]);
        // The date of the JSON input is the same field: both together are refused, as for a title.
        let mut obj = Map::new();
        obj.insert("fields".into(), json!({"revisit_by": "2026-12-30"}));
        let (a, _) = notes_of(&["--revisit_by", "2026-12-31"]);
        assert!(merge_field_flags(&mut obj, a.fields).is_err());
    }

    #[test]
    fn add_accepts_field_equals_repair_and_teaches_the_field_flag() {
        let declared = BTreeMap::from([(
            "severity".to_string(),
            FieldType::Enum(vec!["low".into(), "med".into(), "high".into()]),
        )]);
        for args in [
            vec!["--title", "T", "--field", "severity=high"],
            vec!["--title", "T", "--field=severity=high"],
        ] {
            let mut notes = Vec::new();
            let a = add_args(&strings(&args), &declared, &mut notes).unwrap();
            assert_eq!(a.fields.get("severity"), Some(&json!("high")), "{args:?}");
            assert_eq!(
                notes,
                ["read `--field severity=high` as `--severity high`"],
                "{args:?}"
            );
        }
        // Empty value after `=` emits a no-value note for the resolved field.
        let mut notes = Vec::new();
        let a = add_args(
            &strings(&["--title", "T", "--field", "severity="]),
            &declared,
            &mut notes,
        )
        .unwrap();
        assert!(a.fields.get("severity").is_none());
        assert_eq!(notes, [no_value_note("--severity")]);
    }

    #[test]
    fn add_prefers_a_declared_field_named_field_over_the_field_repair() {
        let declared = BTreeMap::from([("field".to_string(), FieldType::Scalar)]);
        let mut notes = Vec::new();
        let a = add_args(
            &strings(&["--title", "T", "--field", "alpha"]),
            &declared,
            &mut notes,
        )
        .unwrap();
        assert_eq!(a.fields.get("field"), Some(&json!("alpha")));
        assert!(notes.is_empty(), "{notes:?}");
    }

    #[test]
    fn add_refuses_unknown_or_malformed_field_flag() {
        let declared = BTreeMap::from([
            (
                "severity".to_string(),
                FieldType::Enum(vec!["low".into(), "high".into()]),
            ),
            ("tool".to_string(), FieldType::Scalar),
        ]);
        for args in [
            vec!["--title", "T", "--field", "bogus=high"],
            vec!["--title", "T", "--field", "severity"],
            vec!["--title", "T", "--field=severity"],
            vec!["--title", "T", "--field"],
        ] {
            let mut notes = Vec::new();
            let err = add_args(&strings(&args), &declared, &mut notes).unwrap_err();
            assert!(
                err.contains("--severity") && err.contains("--tool"),
                "{args:?}: {err}"
            );
        }
        let empty = BTreeMap::new();
        let mut notes = Vec::new();
        let err = add_args(
            &strings(&["--title", "T", "--field", "severity=high"]),
            &empty,
            &mut notes,
        )
        .unwrap_err();
        assert!(err.contains("declares no fields"), "{err}");
    }

    #[tokio::test]
    async fn add_with_a_revisit_by_flag_files_the_date_on_a_status_that_takes_one() {
        let r = box_k(&["finding"], false);
        committed(&r);
        let door = FakeDoor::new(&r);
        let (out, notes) = add_through(
            &door,
            &[
                "--kind",
                "finding",
                "--status",
                "blocked",
                "--revisit_by",
                "2099-01-01",
                "--title",
                "Cache policy",
                "--text",
                "body",
                "-",
            ],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        let create = create_call(&door);
        assert_eq!(create["status"], "blocked", "{create}");
        assert_eq!(create["extra"]["revisit_by"], "2099-01-01", "{create}");
    }

    /// Breaks if `--revisit_when` is dropped as an unknown flag: the agent that named the event gets
    /// an entry without it, and a refusal for the missing date.
    #[test]
    fn a_revisit_when_flag_is_read_as_the_field_and_says_so() {
        let notes_of = |a: &[&str]| {
            let mut notes = Vec::new();
            let parsed = add_args(&strings(a), &BTreeMap::new(), &mut notes).unwrap();
            (parsed, notes)
        };
        for flag in ["--revisit_when", "--revisit-when"] {
            let (a, n) = notes_of(&["--title", "T", flag, "a host exists"]);
            assert_eq!(
                a.fields.get("revisit_when"),
                Some(&json!("a host exists")),
                "{flag}"
            );
            assert_eq!(
                n,
                ["read `--revisit_when a host exists` as `fields.revisit_when`"],
                "{flag}"
            );
        }
        let (a, _) = notes_of(&["--revisit_when=x", "--title", "T"]);
        assert_eq!(a.fields.get("revisit_when"), Some(&json!("x")));
        let (a, n) = notes_of(&["--title", "T", "--revisit_when"]);
        assert!(a.fields.get("revisit_when").is_none());
        assert_eq!(n, [no_value_note("--revisit_when")]);
    }

    #[tokio::test]
    async fn add_with_a_revisit_when_flag_files_a_blocked_entry() {
        let r = box_k(&["finding"], false);
        committed(&r);
        let door = FakeDoor::new(&r);
        let (out, notes) = add_through(
            &door,
            &[
                "--kind",
                "finding",
                "--status",
                "blocked",
                "--revisit_when",
                "a Windows host exists",
                "--title",
                "Cache policy",
                "--text",
                "body",
                "-",
            ],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        let create = create_call(&door);
        assert_eq!(create["status"], "blocked", "{create}");
        assert_eq!(
            create["extra"]["revisit_when"], "a Windows host exists",
            "{create}"
        );
    }

    #[tokio::test]
    async fn add_commits_the_new_entry_when_the_readme_says_commit_new_entries_and_only_then() {
        // With `commit: new-entries`: one commit on top of HEAD that holds the new entry alone.
        let r = box_k(&["finding"], true);
        committed(&r);
        r.write("unrelated.txt", "a peer's dirty file\n");
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let door = FakeDoor::new(&r);
        let (out, notes) = add_through(
            &door,
            &["--title", "Cache policy", "--text", "body", "-"],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        assert_eq!(git(r.path(), &["rev-parse", "HEAD~1"]), head, "{notes}");
        let files = git(r.path(), &["show", "--name-only", "--format=", "HEAD"]);
        assert_eq!(files, "docs/boxes/k/k/2026-11-21-cache-policy.md");
        assert_eq!(
            git(r.path(), &["log", "-1", "--format=%s"]),
            "docs(trackers): k: add filed 1 entry"
        );
        assert!(notes.starts_with("committed "), "{notes}");

        // Without it: the entry stays in the working tree, HEAD does not move, and stderr says why.
        let r = box_k(&["finding"], false);
        committed(&r);
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let door = FakeDoor::new(&r);
        let (out, notes) = add_through(
            &door,
            &["--title", "Cache policy", "--text", "body", "-"],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(git(r.path(), &["rev-parse", "HEAD"]), head);
        assert!(
            notes.starts_with("not committed: the box's readme does not say commit: new-entries\n"),
            "{notes}"
        );
        assert!(r
            .path()
            .join("docs/boxes/k/k/2026-11-21-cache-policy.md")
            .is_file());
    }
    /// On an opted-in checkout `doc(create)` answers with `key` and the git-root-relative
    /// `rel_path` only (E4c-2): `add` still prints the key, and the commit step of
    /// `commit: new-entries` commits the new entry, named by the path the answer gives.
    // mutation: read only `abs_path` from the create answer (the commit step gets an empty path and
    // the entry is not committed).
    #[tokio::test]
    async fn add_on_an_opted_in_checkout_commits_the_entry_the_answer_names_by_rel_path() {
        let r = box_k(&["finding"], true);
        r.write(".gitignore", "/.codescout/derived.db*\n");
        committed(&r);
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let door = ScriptedDoor {
            inner: FakeDoor::new(&r),
            create: Create::Derived,
        };
        let (out, notes) = add_through(
            &door,
            &["--title", "Cache policy", "--text", "body", "-"],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        assert_eq!(out.stdout, "2026-11-21-cache-policy\n", "{out:?}");
        assert_eq!(git(r.path(), &["rev-parse", "HEAD~1"]), head, "{notes}");
        let files = git(r.path(), &["show", "--name-only", "--format=", "HEAD"]);
        assert_eq!(files, "docs/boxes/k/k/2026-11-21-cache-policy.md");
        assert!(notes.starts_with("committed "), "{notes}");
    }

    #[cfg(windows)]
    #[test]
    fn box_paths_strip_the_windows_verbatim_root_from_write_replies() {
        let root = Path::new(r"\\?\C:\dev\repo");
        let rel = "docs/boxes/k/k/entry.md";
        assert_eq!(
            created_repo_path(root, &format!("//?/C:/dev/repo/{rel}")),
            rel
        );
        assert_eq!(created_repo_path(root, &format!("C:/dev/repo/{rel}")), rel);

        let peer = format!("C:/dev/repo-other/{rel}");
        assert_eq!(created_repo_path(root, &peer), peer);
    }

    // ---- add --attach copies files beside the new entry -----------------------------------------

    /// A file outside the repository to attach: its folder (kept alive by the caller) and its
    /// absolute path.
    pub(super) fn outside_file(name: &str, bytes: &str) -> (tempfile::TempDir, String) {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join(name);
        std::fs::write(&p, bytes).unwrap();
        (d, p.to_string_lossy().into_owned())
    }

    /// The key the fake door gives the first entry titled "Cache policy".
    const CACHE_KEY: &str = "2026-11-21-cache-policy";

    /// The path of the file `name` of the entry `entry` of the box `k`, below `files/` or `.hidden/`.
    pub(super) fn k_file(folder: &str, entry: &str, name: &str) -> String {
        format!("docs/boxes/k/k/{folder}/{entry}/{name}")
    }

    /// The repository of `r` reads no excludes file of the machine: only its own `.gitignore` decides.
    pub(super) fn no_global_excludes(r: &Repo) {
        let empty = r.path().join(".git/empty-excludes");
        std::fs::write(&empty, "").unwrap();
        git(
            r.path(),
            &["config", "core.excludesFile", empty.to_str().unwrap()],
        );
    }

    // mutation: leave the attached file out of `created_rels`, or copy it after the commit step.
    #[tokio::test]
    async fn add_with_attach_copies_into_files_and_commits_it_with_the_entry() {
        let r = box_k(&["finding"], true);
        committed(&r);
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let (_d, src) = outside_file("a.pdf", "%PDF-1.7");
        let door = FakeDoor::new(&r);
        let (out, notes) = add_through(
            &door,
            &[
                "--title",
                "Cache policy",
                "--text",
                "body",
                "-",
                "--attach",
                &src,
            ],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        let file = k_file("files", CACHE_KEY, "a.pdf");
        assert_eq!(
            std::fs::read_to_string(r.path().join(&file)).unwrap(),
            "%PDF-1.7"
        );
        assert_eq!(git(r.path(), &["rev-parse", "HEAD~1"]), head, "{notes}");
        assert_eq!(
            git(r.path(), &["show", "--name-only", "--format=", "HEAD"]),
            format!("{NEW_ENTRY}\n{file}")
        );
        assert_eq!(
            git(r.path(), &["log", "-1", "--format=%s"]),
            "docs(trackers): k: add filed 1 entry + 1 file"
        );
        assert_eq!(
            out.stdout,
            format!("{CACHE_KEY}\nattached: {file} (committed)\n"),
            "the commit holds the file: no git line"
        );
    }

    // mutation: commit the hidden file, or skip `ensure_hidden_ignored`, or print no `.gitignore` line.
    #[tokio::test]
    async fn add_with_attach_hidden_copies_into_hidden_and_commits_only_the_entry() {
        let r = box_k(&["finding"], true);
        scan_contract(&r, true);
        no_global_excludes(&r);
        committed(&r);
        let (_d, src) = outside_file("scan.pdf", "secret");
        let door = FakeDoor::new(&r);
        let (out, notes) = add_through(
            &door,
            &[
                "--title",
                "Cache policy",
                "--text",
                "body",
                "-",
                "--attach",
                &src,
                "--hidden",
            ],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        let file = k_file(".hidden", CACHE_KEY, "scan.pdf");
        assert_eq!(
            std::fs::read_to_string(r.path().join(&file)).unwrap(),
            "secret"
        );
        let hash = k_file("files", CACHE_KEY, "hidden.sha256");
        assert_eq!(
            git(r.path(), &["show", "--name-only", "--format=", "HEAD"]),
            format!("{NEW_ENTRY}\n{hash}"),
            "the commit holds the entry and the hash of the hidden file, not the file"
        );
        assert_eq!(
            std::fs::read_to_string(r.path().join(&hash)).unwrap(),
            format!(
                "{}  scan.pdf\n",
                crate::librarian::lifecycle::hashes::sha256_hex(b"secret")
            ),
        );
        assert_eq!(
            std::fs::read_to_string(r.path().join(".gitignore")).unwrap(),
            ".hidden/\n"
        );
        assert_eq!(
            out.stdout,
            format!(
                "{CACHE_KEY}\nattached: {file} (hidden)\nattached: {hash} (committed)\n\
             added the line .hidden/ to .gitignore: the local files of a box are never committed\n\
             git add -- .gitignore && git commit -m 'docs(trackers): k: ignore .hidden/' -- .gitignore\n"
            )
        );
        assert_eq!(
            git(r.path(), &["status", "--porcelain"]),
            "?? .gitignore",
            "git does not see the hidden file"
        );
        // The next hidden attach finds the line: no `.gitignore` line.
        let (out, notes) = add_through(
            &door,
            &[
                "--title", "Other", "--text", "body", "-", "--attach", &src, "--hidden",
            ],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        assert!(!out.stdout.contains(".gitignore"), "{}", out.stdout);
    }

    // ---- the file contract gates a status write ----------------------------------------------

    /// The readme of the box `k` with the status `labelled` and a `files:` contract: a `finding` in
    /// `labelled` or `done` holds `input.html` and `expected.json`, both hidden. `{statuses}` is the
    /// `statuses:` line of the contract, or empty for every status.
    pub(super) fn contract_readme(statuses: &str) -> String {
        format!(
            "---\ntitle: K\nlifetime: ledger\nentry_kinds: [finding]\nstatuses: {{open: open, labelled: open, done: terminal, gone: terminal}}\ninitial_status: open\nfiles:\n  finding:\n{statuses}    required: [input.html, expected.json]\n    hidden: [input.html, expected.json]\n---\nThe readme body.\n"
        )
    }

    /// The contract binds `labelled` and `done`.
    pub(super) const LABELLED_AND_DONE: &str = "    statuses: [labelled, done]\n";

    /// The box `k` of [`contract_readme`] with [`LABELLED_AND_DONE`], in a git repository that reads
    /// no excludes file of the machine.
    pub(super) fn contract_box_k() -> Repo {
        let r = box_k(&["finding"], false);
        r.write(K_README, &contract_readme(LABELLED_AND_DONE));
        no_global_excludes(&r);
        r
    }

    /// Give the box `k` of `r` a contract that hides `scan.pdf` in `done` alone, so that a hidden
    /// attach of `scan.pdf` writes its hash line and an entry in `open` is never gated.
    pub(super) fn scan_contract(r: &Repo, commit: bool) {
        r.write(
            K_README,
            &format!(
                "---\ntitle: K\nlifetime: ledger\nentry_kinds: [finding]\nstatuses: {{open: open, blocked: blocked, done: terminal}}\ninitial_status: open\n{}files:\n  finding:\n    statuses: [done]\n    required: [scan.pdf]\n    hidden: [scan.pdf]\n---\nThe readme body.\n",
                if commit { "commit: new-entries\n" } else { "" }
            ),
        );
    }

    // mutation: hash every hidden file, so a file outside the contract gets a line `check` refuses.
    #[tokio::test]
    async fn an_extra_hidden_file_outside_the_contract_gets_no_hash_line() {
        let r = contract_box_k();
        committed(&r);
        let d = tempfile::tempdir().unwrap();
        let mut args: Vec<String> = [
            "--title",
            "Cache policy",
            "--text",
            "body",
            "-",
            "--status",
            "labelled",
        ]
        .map(String::from)
        .to_vec();
        for (name, bytes) in [
            ("input.html", "<p>x</p>"),
            ("expected.json", "{}"),
            ("notes.txt", "mine"),
        ] {
            let p = d.path().join(name);
            std::fs::write(&p, bytes).unwrap();
            args.extend(["--attach".to_string(), p.to_string_lossy().into_owned()]);
        }
        args.push("--hidden".into());
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let door = FakeDoor::new(&r);
        let (out, notes) = add_through(&door, &args, "b\n", false).await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        assert!(
            r.path()
                .join(k_file(".hidden", CACHE_KEY, "notes.txt"))
                .is_file(),
            "the extra file is attached: {}",
            out.stdout
        );
        let hash = file_text(&r, &k_file("files", CACHE_KEY, "hidden.sha256"));
        let h = crate::librarian::lifecycle::hashes::sha256_hex;
        assert_eq!(
            hash,
            format!(
                "{}  expected.json\n{}  input.html\n",
                h(b"{}"),
                h(b"<p>x</p>")
            )
        );
    }

    // mutation: a box without `files:` still writes a hash file and its `attached:` line.
    #[tokio::test]
    async fn a_box_without_a_files_contract_writes_no_hash_file_and_prints_no_extra_line() {
        let r = box_k(&["finding"], true);
        no_global_excludes(&r);
        r.write(".gitignore", ".hidden/\n");
        committed(&r);
        let (_d, src) = outside_file("scan.pdf", "secret");
        let door = FakeDoor::new(&r);
        let (out, notes) = add_through(
            &door,
            &[
                "--title",
                "Cache policy",
                "--text",
                "body",
                "-",
                "--attach",
                &src,
                "--hidden",
            ],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        let file = k_file(".hidden", CACHE_KEY, "scan.pdf");
        assert_eq!(file_text(&r, &file), "secret");
        assert!(!r
            .path()
            .join(k_file("files", CACHE_KEY, "hidden.sha256"))
            .exists());
        assert_eq!(
            out.stdout,
            format!("{CACHE_KEY}\nattached: {file} (hidden)\n")
        );
        assert_eq!(
            git(r.path(), &["show", "--name-only", "--format=", "HEAD"]),
            NEW_ENTRY
        );
    }

    // mutation: skip the gate in `file()`, or run it after `prepare_hidden`.
    #[tokio::test]
    async fn add_with_status_labelled_and_no_files_is_refused_and_writes_nothing() {
        let r = contract_box_k();
        let door = FakeDoor::new(&r);
        let before = files_of_box_k(&r);
        let (out, notes) = add_through(
            &door,
            &[
                "--title", "Case one", "--text", "body", "-", "--status", "labelled",
            ],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?} {notes}");
        let first = out.stdout.lines().next().unwrap();
        assert!(first.starts_with("NOT DONE — "), "{}", out.stdout);
        assert!(
            first.contains("\"Case one\"") && first.contains("labelled"),
            "the reason names the entry and the status: {}",
            out.stdout
        );
        for name in ["input.html", "expected.json"] {
            assert_eq!(
                out.stdout
                    .lines()
                    .filter(|l| l.contains(name) && l.contains("--hidden"))
                    .count(),
                1,
                "one line for {name}, with the remedy: {}",
                out.stdout
            );
        }
        assert!(door.calls().is_empty(), "no door call: {:?}", door.calls());
        assert_eq!(files_of_box_k(&r), before, "nothing is written");
    }

    // mutation: the refusal of `add` names the placeholder `<new>` or sends the agent to `edit`.
    #[tokio::test]
    async fn an_add_refusal_asks_for_the_attach_in_this_call() {
        let r = contract_box_k();
        let door = FakeDoor::new(&r);
        let (out, notes) = add_through(
            &door,
            &[
                "--title", "Case one", "--text", "body", "-", "--status", "labelled",
            ],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?} {notes}");
        for name in ["input.html", "expected.json"] {
            let want = format!(
                "{name}: required by the readme and not attached; add `--attach {name} --hidden` to this call"
            );
            assert!(out.stdout.lines().any(|l| l == want), "{}", out.stdout);
        }
        assert!(
            !out.stdout.contains("<new>") && !out.stdout.contains(" edit "),
            "{}",
            out.stdout
        );
    }

    // mutation: give the gate no planned files, or only the visible ones.
    #[tokio::test]
    async fn add_with_status_labelled_and_attach_of_all_required_files_lands() {
        let r = contract_box_k();
        committed(&r);
        let d = tempfile::tempdir().unwrap();
        let input = d.path().join("input.html");
        let expected = d.path().join("expected.json");
        std::fs::write(&input, "<p>x</p>").unwrap();
        std::fs::write(&expected, "{}").unwrap();
        let door = FakeDoor::new(&r);
        let (out, notes) = add_through(
            &door,
            &[
                "--title",
                "Cache policy",
                "--text",
                "body",
                "-",
                "--status",
                "labelled",
                "--attach",
                input.to_str().unwrap(),
                "--attach",
                expected.to_str().unwrap(),
                "--hidden",
            ],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        assert_eq!(create_call(&door)["status"], "labelled");
        for name in ["input.html", "expected.json"] {
            assert!(
                r.path().join(k_file(".hidden", CACHE_KEY, name)).is_file(),
                "{name}: {}",
                out.stdout
            );
        }
        let hash = file_text(&r, &k_file("files", CACHE_KEY, "hidden.sha256"));
        assert_eq!(hash.lines().count(), 2, "{hash}");
    }

    // mutation: gate every status, or read the status from `initial_status` when one is given.
    #[tokio::test]
    async fn an_add_in_a_status_outside_the_contract_is_not_gated() {
        let r = contract_box_k();
        let door = FakeDoor::new(&r);
        // No `--status`: the entry starts in `open`, which the contract does not bind.
        let (out, notes) = add_through(
            &door,
            &["--title", "Case one", "--text", "body", "-"],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        // A contract without `statuses` binds every status, `initial_status` among them.
        r.write(K_README, &contract_readme(""));
        let (out, notes) = add_through(
            &door,
            &["--title", "Case two", "--text", "body", "-"],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?} {notes}");
        assert!(out.stdout.contains("open"), "{}", out.stdout);
    }

    // mutation: run the gate after `prepare_hidden`, so a refused add leaves the `.gitignore` line.
    #[tokio::test]
    async fn a_refused_add_leaves_gitignore_as_it_was() {
        let r = contract_box_k();
        committed(&r);
        let (_d, src) = outside_file("input.html", "<p>x</p>");
        let door = FakeDoor::new(&r);
        let before = files_of_box_k(&r);
        let (out, notes) = add_through(
            &door,
            &[
                "--title", "Case one", "--text", "body", "-", "--status", "labelled", "--attach",
                &src, "--hidden",
            ],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?} {notes}");
        assert!(out.stdout.contains("expected.json"), "{}", out.stdout);
        assert!(
            !out.stdout.contains("input.html"),
            "the planned file counts: {}",
            out.stdout
        );
        assert!(!r.path().join(".gitignore").exists(), "no .gitignore line");
        assert!(door.calls().is_empty(), "no door call: {:?}", door.calls());
        assert_eq!(files_of_box_k(&r), before, "nothing is written");
    }

    // mutation: remove the gate from `file_entry_in`.
    #[tokio::test]
    async fn box_add_of_a_kind_whose_contract_binds_the_initial_status_is_refused() {
        let r = contract_box_k();
        r.write(K_README, &contract_readme(""));
        let door = FakeDoor::new(&r);
        let before = files_of_box_k(&r);
        let entry = NewBoxEntry {
            kind: Some("finding"),
            title: "Case one",
            body: "body\n",
            status: None,
            fields: None,
            tags: &[],
        };
        let err = file_entry_in(&door, "k", &entry, &AddContext::default())
            .await
            .expect_err("an add that breaks the contract is refused");
        let re = err
            .downcast_ref::<RecoverableError>()
            .unwrap_or_else(|| panic!("a refusal, not a failure: {err:#}"));
        let text = format!("{}\n{}", re.message, re.hint().unwrap_or_default());
        assert!(
            text.contains("add `--attach input.html --hidden` to this call"),
            "{text}"
        );
        assert!(
            door.calls().iter().all(|c| c["action"] != "create"),
            "no create call: {:?}",
            door.calls()
        );
        assert_eq!(files_of_box_k(&r), before, "no file is created");
    }

    #[tokio::test]
    async fn box_add_of_a_kind_without_a_contract_is_unchanged() {
        let r = box_k(&["finding"], false);
        let door = FakeDoor::new(&r);
        let entry = NewBoxEntry {
            kind: Some("finding"),
            title: "Case one",
            body: "body\n",
            status: None,
            fields: None,
            tags: &[],
        };
        let filed = file_entry_in(&door, "k", &entry, &AddContext::default()).await;
        assert!(filed.is_ok(), "{filed:?}");
        assert_eq!(create_call(&door)["status"], serde_json::Value::Null);
    }

    // The seam receives the `planned` list of the CLI, so the files that `--attach` supplies count.
    // mutation: pass no planned files from `file` to `file_entry_in` (or ignore them there).
    #[tokio::test]
    async fn add_with_the_attach_that_supplies_the_file_passes_at_the_seam() {
        let r = contract_box_k();
        r.write(K_README, &contract_readme(""));
        r.write(".gitignore", ".hidden/\n");
        committed(&r);
        let d = tempfile::tempdir().unwrap();
        let input = d.path().join("input.html");
        let expected = d.path().join("expected.json");
        std::fs::write(&input, "<p>x</p>").unwrap();
        std::fs::write(&expected, "{}").unwrap();
        let door = FakeDoor::new(&r);
        let (out, notes) = add_through(
            &door,
            &[
                "--title",
                "Cache policy",
                "--text",
                "body",
                "-",
                "--attach",
                input.to_str().unwrap(),
                "--attach",
                expected.to_str().unwrap(),
                "--hidden",
            ],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        for name in ["input.html", "expected.json"] {
            assert!(
                r.path().join(k_file(".hidden", CACHE_KEY, name)).is_file(),
                "{name}: {}",
                out.stdout
            );
        }
    }

    // mutation: check the sources after the entry is filed.
    #[tokio::test]
    async fn add_with_a_missing_attach_source_files_nothing() {
        let r = box_k(&["finding"], true);
        committed(&r);
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let d = tempfile::tempdir().unwrap();
        let missing = d.path().join("nope.pdf").to_string_lossy().into_owned();
        let door = FakeDoor::new(&r);
        let before = files_of_box_k(&r);
        let (out, notes) = add_through(
            &door,
            &[
                "--title",
                "Cache policy",
                "--text",
                "body",
                "-",
                "--attach",
                &missing,
            ],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?} {notes}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{}", out.stdout);
        assert!(out.stdout.contains(&missing), "{}", out.stdout);
        assert!(door.calls().is_empty(), "no door call: {:?}", door.calls());
        assert_eq!(files_of_box_k(&r), before);
        assert_eq!(git(r.path(), &["rev-parse", "HEAD"]), head);
    }

    // mutation: skip the ignore check of the hash file of a hidden attach, or run it after `.gitignore` changed.
    #[tokio::test]
    async fn add_with_attach_hidden_whose_hash_file_git_ignores_is_refused_and_leaves_no_trace() {
        let r = box_k(&["finding"], true);
        scan_contract(&r, true);
        no_global_excludes(&r);
        r.write(".gitignore", "*.sha256\n");
        committed(&r);
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let (_d, src) = outside_file("scan.pdf", "secret");
        let door = FakeDoor::new(&r);
        let before = files_of_box_k(&r);
        let (out, notes) = add_through(
            &door,
            &[
                "--title",
                "Cache policy",
                "--text",
                "body",
                "-",
                "--attach",
                &src,
                "--hidden",
            ],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?} {notes}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{}", out.stdout);
        assert!(
            out.stdout.contains("hidden.sha256") && out.stdout.contains(".gitignore:1:*.sha256"),
            "{}",
            out.stdout
        );
        assert!(door.calls().is_empty(), "no door call: {:?}", door.calls());
        assert_eq!(files_of_box_k(&r), before);
        assert_eq!(
            std::fs::read_to_string(r.path().join(".gitignore")).unwrap(),
            "*.sha256\n"
        );
        assert_eq!(git(r.path(), &["rev-parse", "HEAD"]), head);
    }

    // mutation: skip the ignore check of the committed destinations, or run it after filing.
    #[tokio::test]
    async fn add_with_an_attach_that_git_ignores_is_refused_and_files_nothing() {
        let r = box_k(&["finding"], true);
        no_global_excludes(&r);
        r.write(".gitignore", "*.log\n");
        committed(&r);
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let (_d, src) = outside_file("run.log", "log");
        let door = FakeDoor::new(&r);
        let before = files_of_box_k(&r);
        let args = |hidden: bool| {
            let mut a = vec![
                "--title".to_string(),
                "Cache policy".into(),
                "--text".into(),
                "body".into(),
                "-".into(),
                "--attach".into(),
                src.clone(),
            ];
            if hidden {
                a.push("--hidden".into());
            }
            a
        };
        let plain = args(false);
        let plain: Vec<&str> = plain.iter().map(String::as_str).collect();
        let (out, notes) = add_through(&door, &plain, "b\n", false).await;
        assert_eq!(out.code, 2, "{out:?} {notes}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{}", out.stdout);
        assert!(
            out.stdout.contains("run.log") && out.stdout.contains(".gitignore:1:*.log"),
            "names the rule: {}",
            out.stdout
        );
        assert!(out.stdout.contains("--hidden"), "{}", out.stdout);
        assert!(door.calls().is_empty(), "no door call: {:?}", door.calls());
        assert_eq!(files_of_box_k(&r), before);
        assert_eq!(git(r.path(), &["rev-parse", "HEAD"]), head);
        // The same file kept local is no commit, so git's ignore does not stand in the way.
        let hidden = args(true);
        let hidden: Vec<&str> = hidden.iter().map(String::as_str).collect();
        let (out, notes) = add_through(&door, &hidden, "b\n", false).await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        assert!(
            r.path()
                .join(k_file(".hidden", CACHE_KEY, "run.log"))
                .is_file(),
            "{}",
            out.stdout
        );
    }

    // mutation: count a `!` row of `git check-ignore -v` as an ignoring rule.
    #[tokio::test]
    async fn add_attaches_a_file_a_negated_rule_unignores_and_refuses_the_ignored_one() {
        let r = box_k(&["finding"], true);
        no_global_excludes(&r);
        r.write(".gitignore", "*.log\n!keep.log\n");
        committed(&r);
        let door = FakeDoor::new(&r);
        let (_d, keep) = outside_file("keep.log", "log");
        let (out, notes) = add_through(
            &door,
            &[
                "--title",
                "Cache policy",
                "--text",
                "body",
                "-",
                "--attach",
                &keep,
            ],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        assert!(
            r.path()
                .join(k_file("files", CACHE_KEY, "keep.log"))
                .is_file(),
            "{}",
            out.stdout
        );
        let (_e, other) = outside_file("other.log", "log");
        let (out, notes) = add_through(
            &door,
            &[
                "--title",
                "Other policy",
                "--text",
                "body",
                "-",
                "--attach",
                &other,
            ],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?} {notes}");
        assert!(
            out.stdout.contains("other.log") && out.stdout.contains(".gitignore:1:*.log"),
            "{}",
            out.stdout
        );
    }

    // mutation: `prepare_hidden` runs before filing checks, so a refused add dirties `.gitignore`.
    #[tokio::test]
    async fn a_refused_add_with_attach_hidden_leaves_gitignore_untouched() {
        let r = box_k(&["finding"], true);
        no_global_excludes(&r);
        entry_with(
            &r,
            "2026-11-05-cache-policy",
            "Cache policy",
            "open",
            false,
            GOAL_AND_NOW,
        );
        committed(&r);
        let (_d, src) = outside_file("s.pdf", "S");
        let door = FakeDoor::new(&r);
        // A live entry has the title: the door refuses the add, and `.gitignore` is untouched.
        let (out, notes) = add_through(
            &door,
            &[
                "--title",
                "Cache policy",
                "--text",
                "body",
                "-",
                "--attach",
                &src,
                "--hidden",
            ],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?} {notes}");
        assert!(
            !r.path().join(".gitignore").exists(),
            "no .gitignore created"
        );
        assert!(!out.stdout.contains(".gitignore"), "{}", out.stdout);
    }

    // mutation: heuristic override check misses `!*` or falsely blocks `!.hidden-example/` / `!.hidden/keep`.
    #[tokio::test]
    async fn add_attach_hidden_handles_wildcard_override_and_harmless_negations() {
        let (_d, src) = outside_file("scan.pdf", "secret");

        // 1. `docs/.gitignore` with `!*`: refused BEFORE filing, root `.gitignore` untouched.
        let r = box_k(&["finding"], true);
        no_global_excludes(&r);
        r.write("docs/.gitignore", "!*\n");
        committed(&r);
        let door = FakeDoor::new(&r);
        let (out, notes) = add_through(
            &door,
            &[
                "--title",
                "Wildcard blocked",
                "--text",
                "body",
                "-",
                "--attach",
                &src,
                "--hidden",
            ],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?} {notes}");
        assert!(out.stdout.contains("docs/.gitignore"), "{}", out.stdout);
        assert!(door.calls().is_empty(), "{:?}", door.calls());
        assert!(!r.path().join(".gitignore").exists());
        assert!(!r.path().join("docs/boxes/k/k/.hidden").exists());

        // 2. Harmless negations `!.hidden-example/` and `!.hidden/keep`: allowed and succeed cleanly.
        for pattern in ["!.hidden-example/\n", "!.hidden/keep\n"] {
            let r = box_k(&["finding"], true);
            no_global_excludes(&r);
            r.write("docs/.gitignore", pattern);
            committed(&r);
            let door = FakeDoor::new(&r);
            let (out, notes) = add_through(
                &door,
                &[
                    "--title",
                    "Harmless negation",
                    "--text",
                    "body",
                    "-",
                    "--attach",
                    &src,
                    "--hidden",
                ],
                "b\n",
                false,
            )
            .await;
            assert_eq!(out.code, 0, "{pattern:?}: {out:?} {notes}");
            assert_eq!(
                std::fs::read_to_string(r.path().join(".gitignore")).unwrap(),
                ".hidden/\n",
                "{pattern:?}"
            );
        }
    }

    // mutation: post-write `prepare_hidden` failure in `add` says `nothing is filed` or drops `.gitignore` tracking.
    #[tokio::test]
    async fn add_attach_hidden_post_write_prepare_hidden_failure_tracks_gitignore_and_words_cleanly(
    ) {
        struct SabotageAfterFileDoor {
            inner: FakeDoor,
        }
        #[async_trait::async_trait]
        impl DocDoor for SabotageAfterFileDoor {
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
            let r = box_k(&["finding"], true);
            no_global_excludes(&r);
            let door = SabotageAfterFileDoor {
                inner: FakeDoor::new(&r),
            };
            let rec = Recorder::none();
            let (out, notes) = add_as(
                &door,
                &rec,
                &[
                    "--title",
                    "Post write hidden fail",
                    "--text",
                    "body",
                    "-",
                    "--attach",
                    &src,
                    "--hidden",
                ],
                "b\n",
                json,
            )
            .await;
            assert_eq!(out.code, 1, "json={json}: {out:?} {notes}");
            assert_eq!(
                std::fs::read_to_string(r.path().join(".gitignore")).unwrap(),
                ".hidden/\n"
            );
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
                        .contains("is filed (docs/boxes/k/k/"),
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
                    out.stdout.contains("is filed (docs/boxes/k/k/")
                        && out.stdout.contains(") without its files:"),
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

    // mutation: `add --attach` takes the next flag as its path.
    #[test]
    fn add_attach_followed_by_a_flag_has_no_value_and_the_flag_is_read() {
        let mut notes = Vec::new();
        let a = add_args(
            &strings(&["--attach", "--title", "T", "--attach"]),
            &BTreeMap::new(),
            &mut notes,
        )
        .unwrap();
        assert!(a.attach.is_empty(), "{:?}", a.attach);
        assert_eq!(a.title.as_deref(), Some("T"));
        assert_eq!(notes, vec![no_value_note("--attach"); 2]);
    }

    // mutation: `--attach=F` is read as an argument `add` has no use for.
    #[test]
    fn add_attach_written_with_an_equals_sign_is_the_path() {
        let mut notes = Vec::new();
        let a = add_args(
            &strings(&["--attach=a.pdf", "--title", "T", "--attach=", "--hidden"]),
            &BTreeMap::new(),
            &mut notes,
        )
        .unwrap();
        assert_eq!(a.attach, ["a.pdf"], "{notes:?}");
        assert!(a.hidden);
        assert_eq!(notes, vec![no_value_note("--attach")]);
    }

    // mutation: drop the worktree test of `--hidden` from `add`, or run it after the entry is filed.
    #[tokio::test]
    async fn add_with_attach_hidden_in_a_linked_worktree_is_refused_naming_the_main_checkout() {
        use super::super::door::worktree_testkit::{session, snapshot};
        let s = session(None, &[]);
        let (_d, src) = outside_file("scan.pdf", "secret");
        let before = snapshot(&s.wt);
        let mut reason = String::new();
        let out = add(
            &s.wt,
            "k",
            &strings(&[
                "--title", "Scan", "--kind", "finding", "--text", "body", "-", "--attach", &src,
                "--hidden",
            ]),
            false,
            &mut "b\n".as_bytes(),
            &mut reason,
            &Recorder::none(),
        )
        .await
        .unwrap();
        assert_eq!(out.code, 2, "{out:?}");
        let main = crate::util::fs::to_forward_slash(&s.main);
        assert!(out.stdout.starts_with("NOT DONE — "), "{}", out.stdout);
        assert!(
            out.stdout
                .contains(&format!("codescout box --project {main} k add")),
            "{}",
            out.stdout
        );
        assert_eq!(snapshot(&s.wt), before, "nothing is written");
        // Without `--hidden` the file is committed on the worktree's branch: the attach runs there.
        let door = LibrarianDoor::new(&s.ctx).unwrap();
        let (out, notes) = add_through(
            &door,
            &[
                "--title", "Scan", "--kind", "finding", "--text", "body", "-", "--attach", &src,
            ],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        let key = out.stdout.lines().next().unwrap();
        assert!(
            s.wt.join(k_file("files", key, "scan.pdf")).is_file(),
            "{out:?}"
        );
    }

    // mutation: record the attached file in the batch chain, or print no line for it.
    #[tokio::test]
    async fn add_with_attach_in_a_batched_box_prints_the_git_line_for_the_file() {
        let r = batched_box();
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let (_d, src) = outside_file("a.pdf", "A");
        let door = FakeDoor::new(&r);
        let (out, notes) = add_as(
            &door,
            &rec("s1"),
            &[
                "--title",
                "Cache policy",
                "--text",
                "body",
                "-",
                "--attach",
                &src,
            ],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        let file = k_file("files", CACHE_KEY, "a.pdf");
        assert!(r.path().join(&file).is_file());
        let recs = records(&door);
        assert_eq!(
            recs.iter().map(|r| r.path.as_str()).collect::<Vec<_>>(),
            [NEW_ENTRY],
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

    // mutation: leave the attached file out of the lines of a box that never commits.
    #[tokio::test]
    async fn add_with_attach_in_a_box_that_never_commits_names_the_file_in_its_line() {
        let r = box_k(&["finding"], false);
        committed(&r);
        let (_d, src) = outside_file("a.pdf", "A");
        let door = FakeDoor::new(&r);
        let (out, notes) = add_through(
            &door,
            &[
                "--title",
                "Cache policy",
                "--text",
                "body",
                "-",
                "--attach",
                &src,
            ],
            "b\n",
            true,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        let file = k_file("files", CACHE_KEY, "a.pdf");
        assert_eq!(
            notes,
            format!(
                "not committed: the box's readme does not say commit: new-entries\n  {NEW_ENTRY}\n  {file}\n"
            )
        );
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(
            v["attached"],
            json!([{"path": file, "state": "committed", "unchanged": false}]),
            "{v}"
        );
    }

    // mutation: refuse the whole add when the attach fails after the entry is filed, or exit 0.
    #[tokio::test]
    async fn an_attach_that_fails_after_the_entry_is_filed_exits_1_and_names_the_entry() {
        let r = box_k(&["finding"], true);
        committed(&r);
        let held = r.path().join(k_file("files", CACHE_KEY, "a.pdf"));
        std::fs::create_dir_all(held.parent().unwrap()).unwrap();
        std::fs::write(&held, "old").unwrap();
        let (_d, src) = outside_file("a.pdf", "new");
        let door = FakeDoor::new(&r);
        let (out, notes) = add_through(
            &door,
            &[
                "--title",
                "Cache policy",
                "--text",
                "body",
                "-",
                "--attach",
                &src,
            ],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 1, "{out:?} {notes}");
        let first = out.stdout.lines().next().unwrap();
        assert!(first.starts_with("NOT DONE — "), "{}", out.stdout);
        assert!(first.contains(CACHE_KEY), "{}", out.stdout);
        assert!(
            first.contains("exists and holds other bytes"),
            "{}",
            out.stdout
        );
        assert_eq!(std::fs::read_to_string(&held).unwrap(), "old");
        assert_eq!(
            git(r.path(), &["show", "--name-only", "--format=", "HEAD"]),
            NEW_ENTRY,
            "the entry is filed and committed without the file"
        );
    }

    /// The box `k` in a repository whose `docs/.gitignore` says `!.hidden/`, which overrides the root
    /// line, with the readme `commit:` mode `mode` (`None`: never), all committed.
    fn box_under_an_override(mode: Option<&str>) -> Repo {
        let r = box_k(&["finding"], false);
        r.write(
            "docs/boxes/k/k/readme.md",
            &format!(
                "---\ntitle: K\nlifetime: ledger\nentry_kinds: [finding]\nstatuses: {{open: open, blocked: blocked, done: terminal}}\ninitial_status: open\n{}---\nThe readme body.\n",
                mode.map(|m| format!("commit: {m}\n")).unwrap_or_default()
            ),
        );
        r.write("docs/.gitignore", "!.hidden/\n");
        no_global_excludes(&r);
        committed(&r);
        r
    }

    // mutation: copy into a `.hidden/` git does not ignore, or append the line on every call.
    #[tokio::test]
    async fn a_hidden_attach_that_git_would_still_see_is_refused_before_anything_is_filed() {
        for mode in [Some("new-entries"), Some("batched"), None] {
            let r = box_under_an_override(mode);
            let head = git(r.path(), &["rev-parse", "HEAD"]);
            let (_d, src) = outside_file("scan.pdf", "secret");
            let door = FakeDoor::new(&r);
            for _attempt in 0..2 {
                let (out, notes) = add_as(
                    &door,
                    &rec("s1"),
                    &[
                        "--title",
                        "Cache policy",
                        "--text",
                        "body",
                        "-",
                        "--attach",
                        &src,
                        "--hidden",
                    ],
                    "b\n",
                    false,
                )
                .await;
                assert_eq!(out.code, 2, "{mode:?} {out:?} {notes}");
                assert!(out.stdout.starts_with("NOT DONE — "), "{}", out.stdout);
                assert!(out.stdout.contains("docs/.gitignore"), "{}", out.stdout);
                assert!(
                    !out.stdout
                        .contains("this call added the line .hidden/ to .gitignore"),
                    "{}",
                    out.stdout
                );
            }
            assert!(door.calls().is_empty(), "{mode:?}: {:?}", door.calls());
            assert!(
                !r.path().join("docs/boxes/k/k/.hidden").exists(),
                "{mode:?}: no .hidden folder"
            );
            assert_eq!(files_of_box_k(&r), ["readme.md"], "{mode:?}");
            assert!(
                !r.path().join(".gitignore").exists(),
                "{mode:?}: root .gitignore untouched on refusal"
            );
            assert_eq!(git(r.path(), &["rev-parse", "HEAD"]), head, "{mode:?}");
            assert!(records_or_none(r.path()).is_empty(), "{mode:?}");
        }
    }

    /// Every record of the checkout at `root`, or none when no record was ever written.
    fn records_or_none(root: &Path) -> Vec<BatchRecord> {
        match batch::read_records(root) {
            Ok(set) => set.by_session.into_values().flatten().collect(),
            Err(_) => Vec::new(),
        }
    }

    // mutation: copy the hidden file when the line cannot be written.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_hidden_attach_whose_gitignore_cannot_be_written_is_refused_naming_the_error() {
        use std::os::unix::fs::PermissionsExt;
        // Root ignores file modes, so the write would succeed.
        if unsafe { libc::geteuid() } == 0 {
            return;
        }
        let r = box_k(&["finding"], true);
        r.write(".gitignore", "target\n");
        no_global_excludes(&r);
        committed(&r);
        let gitignore = r.path().join(".gitignore");
        std::fs::set_permissions(&gitignore, std::fs::Permissions::from_mode(0o444)).unwrap();
        let (_d, src) = outside_file("scan.pdf", "secret");
        let door = FakeDoor::new(&r);
        let (out, notes) = add_through(
            &door,
            &[
                "--title",
                "Cache policy",
                "--text",
                "body",
                "-",
                "--attach",
                &src,
                "--hidden",
            ],
            "b\n",
            false,
        )
        .await;
        std::fs::set_permissions(&gitignore, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(out.code, 2, "{out:?} {notes}");
        assert!(
            out.stdout.contains("could not be added to .gitignore"),
            "{}",
            out.stdout
        );
        assert!(out.stdout.contains("ermission denied"), "{}", out.stdout);
        assert!(door.calls().is_empty(), "{:?}", door.calls());
        assert_eq!(std::fs::read_to_string(&gitignore).unwrap(), "target\n");
    }

    #[tokio::test]
    async fn a_committed_attach_under_an_override_of_hidden_still_works() {
        let r = box_under_an_override(Some("new-entries"));
        let (_d, src) = outside_file("a.pdf", "A");
        let door = FakeDoor::new(&r);
        let (out, notes) = add_through(
            &door,
            &[
                "--title",
                "Cache policy",
                "--text",
                "body",
                "-",
                "--attach",
                &src,
            ],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        let file = k_file("files", CACHE_KEY, "a.pdf");
        assert_eq!(
            git(r.path(), &["show", "--name-only", "--format=", "HEAD"]),
            format!("{NEW_ENTRY}\n{file}")
        );
        assert!(!r.path().join(".gitignore").exists(), "no line is needed");
    }

    #[test]
    fn a_source_found_only_at_the_root_is_said_in_one_note() {
        let r = Repo::new();
        std::fs::write(r.path().join("only-at-root-9c1e.txt"), "r").unwrap();
        let mut notes = Vec::new();
        let entry = parse(
            r.path(),
            &strings(&[
                "--title",
                "T",
                "--text",
                "body",
                "-",
                "--attach",
                "only-at-root-9c1e.txt",
            ]),
            &BTreeMap::new(),
            &mut "b\n".as_bytes(),
            &mut notes,
        )
        .unwrap();
        assert_eq!(entry.attach, [r.path().join("only-at-root-9c1e.txt")]);
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(
            notes[0].starts_with("understood only-at-root-9c1e.txt as ")
                && notes[0].ends_with("(relative to the project root)"),
            "{notes:?}"
        );
    }

    #[test]
    fn hidden_without_attach_is_a_note_and_attach_repeats() {
        let mut notes = Vec::new();
        let a = add_args(
            &strings(&["--title", "T", "--hidden"]),
            &BTreeMap::new(),
            &mut notes,
        )
        .unwrap();
        assert!(a.attach.is_empty());
        assert_eq!(
            notes,
            ["`--hidden` applies to `--attach`, and no `--attach` was given; ignored"]
        );
        let mut notes = Vec::new();
        let a = add_args(
            &strings(&["--attach", "a b.pdf", "--hidden", "--attach", "c.txt"]),
            &BTreeMap::new(),
            &mut notes,
        )
        .unwrap();
        assert_eq!(a.attach, ["a b.pdf", "c.txt"]);
        assert!(a.hidden);
        assert!(notes.is_empty(), "{notes:?}");
    }

    // ---- a batched box records its writes instead of committing them ----------------------------

    pub(super) const BATCHED_README: &str = "---\ntitle: K\nlifetime: ledger\nentry_kinds: [finding]\nstatuses: {open: open, blocked: blocked, done: terminal}\ninitial_status: open\ncommit: batched\n---\nThe readme body.\n";

    /// The box `k` with `commit: batched` and no entry, all committed.
    fn batched_box() -> Repo {
        let r = box_k(&["finding"], false);
        r.write("docs/boxes/k/k/readme.md", BATCHED_README);
        committed(&r);
        r
    }

    /// [`batched_box`] with the live entry `2026-11-05-cache-policy` (`body`), all committed.
    pub(super) fn batched_box_with_cache(body: &str) -> Repo {
        let r = box_k(&["finding"], false);
        r.write("docs/boxes/k/k/readme.md", BATCHED_README);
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

    /// The recorder of a session with the id `sid` and no registry.
    pub(super) fn rec(sid: &str) -> Recorder {
        Recorder::new(Some(sid.to_string()), None)
    }

    /// Every record of the repository of `door`, oldest first.
    pub(super) fn records(door: &FakeDoor) -> Vec<BatchRecord> {
        records_in(door.root())
    }

    /// Every record of the checkout at `root`, oldest first.
    pub(super) fn records_in(root: &Path) -> Vec<BatchRecord> {
        let set = batch::read_records(root).unwrap();
        assert!(set.torn.is_empty(), "{:?}", set.torn);
        let mut all: Vec<BatchRecord> = set.by_session.into_values().flatten().collect();
        all.sort_by(|a, b| a.at.cmp(&b.at));
        all
    }

    /// The blob that git makes of the working file `rel`.
    pub(super) fn blob(r: &Repo, rel: &str) -> Blob {
        Blob::Id(git(r.path(), &["hash-object", rel]))
    }

    /// The blob that `HEAD` holds at `rel`.
    pub(super) fn head_blob_of(r: &Repo, rel: &str) -> Blob {
        Blob::Id(git(r.path(), &["rev-parse", &format!("HEAD:{rel}")]))
    }

    const NEW_ENTRY: &str = "docs/boxes/k/k/2026-11-21-cache-policy.md";

    // mutation: `record_or_commit` commits a batched add, or writes no record.
    #[tokio::test]
    async fn a_batched_add_writes_records_and_makes_no_commit() {
        let r = batched_box();
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let door = FakeDoor::new(&r);
        let (out, notes) = add_as(
            &door,
            &rec("s1"),
            &["--title", "Cache policy", "--text", "body", "-"],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        assert_eq!(out.stdout, format!("2026-11-21-cache-policy\n{PENDING}\n"));
        assert_eq!(notes, "");
        let recs = records(&door);
        assert_eq!(recs.len(), 1, "{recs:?}");
        let one = &recs[0];
        assert_eq!(
            (
                one.box_key.as_str(),
                one.path.as_str(),
                one.verb.as_str(),
                one.session.as_str(),
                one.pid
            ),
            ("k", NEW_ENTRY, "add", "s1", None)
        );
        assert_eq!(one.pre, Blob::Absent);
        assert_eq!(one.post, blob(&r, NEW_ENTRY));
        assert_eq!(git(r.path(), &["rev-parse", "HEAD"]), head, "no commit");
        // `--json`: the answer says pending, and has no `commit` key.
        let (out, _) = add_as(
            &door,
            &rec("s1"),
            &["--title", "Other", "--text", "body", "-"],
            "b\n",
            true,
        )
        .await;
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(v["pending"], true, "{v}");
        assert!(v.get("commit").is_none(), "{v}");
        assert_eq!(records(&door).len(), 2);
    }

    // mutation: a batched box without a session id records, or does not commit the new entry.
    #[tokio::test]
    async fn a_batched_box_without_a_session_id_commits_add_at_once_and_prints_the_line_for_now() {
        let r = batched_box();
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let door = FakeDoor::new(&r);
        let (out, notes) = add_through(
            &door,
            &["--title", "Cache policy", "--text", "body", "-"],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        assert_eq!(out.stdout, "2026-11-21-cache-policy\n");
        assert!(notes.starts_with("committed "), "{notes}");
        assert!(
            !notes.contains("batched") && !out.stdout.contains("pending"),
            "{notes}"
        );
        assert_eq!(git(r.path(), &["rev-parse", "HEAD~1"]), head);
        assert_eq!(
            git(r.path(), &["show", "--name-only", "--format=", "HEAD"]),
            NEW_ENTRY
        );
        assert!(!door.root().join(batch::BATCH_DIR).exists(), "no record");

        // `now` of an existing entry: the commit line, no record.
        let r = batched_box_with_cache(GOAL_AND_NOW);
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let door = FakeDoor::new(&r);
        let out = rewrite_through(
            &door,
            "now",
            &["cache", "{\"text\": \"fresh state\"}"],
            "",
            false,
        )
        .await;
        assert_eq!(
                out.stdout,
                format!(
                    "2026-11-05-cache-policy\ngit add -- {CACHE} && git commit -m 'docs(trackers): k: now 2026-11-05-cache-policy' -- {CACHE}\n"
                )
            );
        assert_eq!(git(r.path(), &["rev-parse", "HEAD"]), head);
        assert!(!door.root().join(batch::BATCH_DIR).exists(), "no record");
    }

    // mutation: the veto is not read before a record is written.
    #[tokio::test]
    async fn the_box_commit_veto_records_nothing_and_prints_the_commit_line() {
        let r = batched_box_with_cache(GOAL_AND_NOW);
        git(r.path(), &["config", "codescout.boxCommit", "false"]);
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let door = FakeDoor::new(&r);
        let (out, notes) = rewrite_as(
            &door,
            &rec("s1"),
            "now",
            &["cache", "{\"text\": \"fresh state\"}"],
            "",
            false,
        )
        .await;
        assert_eq!(
                out.stdout,
                format!(
                    "2026-11-05-cache-policy\ngit add -- {CACHE} && git commit -m 'docs(trackers): k: now 2026-11-05-cache-policy' -- {CACHE}\n"
                )
            );
        assert_eq!(notes, "");
        let door = FakeDoor::new(&r);
        let (out, notes) = add_as(
            &door,
            &rec("s1"),
            &["--title", "Retry budget", "--text", "body", "-"],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(out.stdout, "2026-11-21-retry-budget\n");
        assert!(
            notes.starts_with(
                "not committed: git config codescout.boxCommit forbids it in this checkout\n"
            ),
            "{notes}"
        );
        assert_eq!(git(r.path(), &["rev-parse", "HEAD"]), head);
        assert!(!door.root().join(batch::BATCH_DIR).exists(), "no record");
    }

    // mutation: a write into a batched box is recorded on a spent branch, or the refusal of a new
    // entry exits 0, or the note says that the entry travels with the branch.
    #[tokio::test]
    async fn a_batched_write_on_a_spent_branch_is_refused_and_not_recorded() {
        let r = batched_box_with_cache(GOAL_AND_NOW);
        crate::cli::boxes::guard::tests::spend(r.path());
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let door = FakeDoor::new(&r);
        for json in [false, true] {
            let title = if json { "Retry budget" } else { "Queue depth" };
            let (out, notes) = add_as(
                &door,
                &rec("s1"),
                &["--title", title, "--text", "body", "-"],
                "b\n",
                json,
            )
            .await;
            assert_eq!(out.code, 1, "{out:?}");
            let (_, rest) = notes
                .split_once("; left in the working tree: ")
                .expect(&notes);
            let filed = rest.lines().next().unwrap();
            assert!(r.path().join(filed).is_file(), "{notes}");
            assert!(
                notes.starts_with("not committed: work is spent: "),
                "{notes}"
            );
            assert_eq!(notes.matches("spent").count(), 1, "{notes}");
            assert!(!notes.contains("travels"), "{notes}");
            assert!(notes.contains(" worktree add "), "{notes}");
            assert!(!notes.contains(" switch "), "{notes}");
            if json {
                serde_json::from_str::<Value>(&out.stdout).unwrap();
            }
        }
        let args = ["cache", "{\"text\": \"x\"}"];
        let (out, notes) = rewrite_as(&door, &rec("s1"), "now", &args, "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        let said = out.stdout.lines().nth(1).unwrap();
        assert!(
            said.starts_with("no commit line: work is spent: "),
            "{out:?}"
        );
        assert!(!format!("{notes}{}", out.stdout).contains("travels"));
        assert!(!notes.contains("spent"), "the answer says it: {notes}");
        assert_eq!(git(r.path(), &["rev-parse", "HEAD"]), head);
        assert!(!door.root().join(batch::BATCH_DIR).exists(), "no record");
    }

    // mutation: a verb of one of these kinds does not print the notes, or prints them twice, or
    // prints them on stdout.
    #[tokio::test]
    async fn each_write_off_the_target_says_so_once() {
        let off = "box: this checkout is on work, not dev; the entry travels with work\n";
        for batched in [false, true] {
            let r = batched_box_with_cache(GOAL_AND_NOW);
            if !batched {
                let readme = BATCHED_README.replace("commit: batched", "commit: new-entries");
                assert_ne!(readme, BATCHED_README);
                r.write("docs/boxes/k/k/readme.md", &readme);
                committed(&r);
            }
            git(r.path(), &["checkout", "-q", "-b", "work"]);
            git(r.path(), &["branch", "-f", "dev", "HEAD"]);
            git(
                r.path(),
                &[
                    "symbolic-ref",
                    "refs/remotes/origin/HEAD",
                    "refs/remotes/origin/dev",
                ],
            );
            let door = FakeDoor::new(&r);
            let add = ["--title", "Retry budget", "--text", "body", "-"];
            let add_rec = rec("s1");
            let (out, notes) = add_as(&door, &add_rec, &add, "b\n", true).await;
            assert_eq!(out.code, 0, "{out:?}");
            assert_eq!(notes.matches(off).count(), 1, "batched={batched}: {notes}");
            assert!(
                add_rec
                    .written_paths()
                    .iter()
                    .any(|p| p.ends_with("-retry-budget.md")),
                "batched={batched}: {:?}",
                add_rec.written_paths()
            );
            serde_json::from_str::<Value>(&out.stdout).unwrap();
            let now = ["cache", "{\"text\": \"x\"}"];
            let now_rec = rec("s1");
            let (out, notes) = rewrite_as(&door, &now_rec, "now", &now, "", true).await;
            assert_eq!(out.code, 0, "{out:?}");
            assert_eq!(notes, off, "batched={batched}");
            assert_eq!(now_rec.written_paths(), vec![CACHE.to_string()]);
            serde_json::from_str::<Value>(&out.stdout).unwrap();
            let reach = Reach::of(r.path(), "k", &[("k".into(), CACHE.into())]);
            let mut notes: Vec<u8> = Vec::new();
            let touched = Touched {
                changed: vec![("k".to_string(), CACHE.to_string())],
                unreadable: Vec::new(),
            };
            let guard = BranchGuard::new(r.path());
            let dec_rec = rec("s1");
            land_decision(
                &guard,
                r.path(),
                "reaffirm",
                &dec_rec,
                &mut notes,
                &reach,
                &[],
                &touched,
            );
            assert_eq!(dec_rec.written_paths(), vec![CACHE.to_string()]);
            guard.say(&mut notes);
            assert_eq!(String::from_utf8(notes).unwrap(), off, "batched={batched}");
        }
    }

    // mutation: the arm for a batched file with no pre-image goes back to naming it with no note.
    #[test]
    fn a_changed_file_of_a_batched_box_with_no_pre_image_is_said_not_recorded_and_stays_on_the_line(
    ) {
        let r = batched_box_with_cache(GOAL_AND_NOW);
        // The plan of `k` is there (it is batched); no file was read before the write.
        let reach = Reach::of(r.path(), "k", &[]);
        assert!(reach.plans.contains_key("k") && reach.pre.is_empty());
        let mut notes: Vec<u8> = Vec::new();
        let left = land_decision(
            &BranchGuard::new(r.path()),
            r.path(),
            "supersede",
            &rec("s1"),
            &mut notes,
            &reach,
            &[],
            &Touched {
                changed: vec![("k".to_string(), CACHE.to_string())],
                unreadable: Vec::new(),
            },
        );
        // The commit line still names the file, so nothing is lost; the note says why it is there.
        assert_eq!(left, vec![CACHE.to_string()]);
        let notes = String::from_utf8(notes).unwrap();
        assert_eq!(
            notes,
            format!("not recorded: {CACHE} was not read before the write\n")
        );
        assert!(!r.path().join(batch::BATCH_DIR).exists(), "no record");
    }

    // mutation: a failed record turns a written entry into a refusal or an error exit.
    #[tokio::test]
    async fn a_failed_record_is_said_on_stderr_and_the_written_entry_stays_a_success() {
        let r = batched_box_with_cache(GOAL_AND_NOW);
        // A file where the record folder's parent should be: the record cannot be written.
        r.write(".codescout/box/state", "not a folder\n");
        let door = FakeDoor::new(&r);
        let (out, notes) = add_as(
            &door,
            &rec("s1"),
            &["--title", "Retry budget", "--text", "body", "-"],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(out.stdout, "2026-11-21-retry-budget\n");
        let filed = "docs/boxes/k/k/2026-11-21-retry-budget.md";
        let line = commit_line("k", "add", "2026-11-21-retry-budget", &[filed]).unwrap();
        // The test runs in the folder of the crate, away from the root.
        let line = line.replace("git ", &format!("git -C {} ", door.root().display()));
        assert!(notes.starts_with("not recorded: "), "{notes}");
        assert!(
            notes.ends_with(&format!("commit by hand: {line}\n")),
            "{notes}"
        );
        assert!(door.root().join(filed).is_file(), "the entry stays");
        let (out, notes) = rewrite_as(
            &door,
            &rec("s1"),
            "now",
            &["cache", "{\"text\": \"x\"}"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout.starts_with("2026-11-05-cache-policy\ngit add"),
            "{out:?}"
        );
        assert!(notes.starts_with("not recorded: "), "{notes}");
    }

    // mutation: `add` takes a lock other than the one a flush takes.
    #[tokio::test]
    async fn the_lock_a_core_write_holds_is_the_lock_a_flush_takes() {
        let r = batched_box();
        let root = std::fs::canonicalize(r.path()).unwrap();
        let ctx = context_of(&root).await.unwrap();
        let _held = crate::cli::write_lock::take(&ctx, "box k add")
            .await
            .unwrap();
        let refused =
            crate::cli::write_lock::take_at(&root, Duration::from_millis(300), "box flush").await;
        let msg = match refused {
            Ok(_) => panic!("the flush took the lock a writer holds"),
            Err(e) => format!("{e:#}"),
        };
        assert!(
            msg.contains("codescout-cli box k add"),
            "the refusal names the holder: {msg}"
        );
    }

    pub(super) const GOAL_AND_NOW: &str = "## Goal\n\nkeep me\n\n## Now\n\nold state\n";
    pub(super) const CACHE: &str = "docs/boxes/k/k/2026-11-05-cache-policy.md";

    /// An entry of the box `k` with `body`; `archived` gives it an `archived:` line.
    pub(super) fn entry_with(
        r: &Repo,
        name: &str,
        title: &str,
        status: &str,
        archived: bool,
        body: &str,
    ) {
        let archived = if archived {
            "archived: 2026-11-02\n"
        } else {
            ""
        };
        r.write(
            &format!("docs/boxes/k/k/{name}.md"),
            &format!(
                "---\nentry_kind: finding\ntitle: {}\nstatus: {status}\nstatus_since: 2026-11-01\ncreated: 2026-11-01\n{archived}---\n{body}",
                serde_json::to_string(title).unwrap()
            ),
        );
    }

    pub(super) fn file_text(r: &Repo, rel: &str) -> String {
        std::fs::read_to_string(r.path().join(rel)).unwrap()
    }

    /// `now`, `edit` or `close` through `door` with `args` and `stdin`, as [`now`], [`edit`] and
    /// [`close`] run it after the context is open.
    pub(super) async fn rewrite_through(
        door: &FakeDoor,
        verb: &str,
        args: &[&str],
        stdin: &str,
        json: bool,
    ) -> Outcome {
        rewrite_as(door, &Recorder::none(), verb, args, stdin, json)
            .await
            .0
    }

    /// [`rewrite_through`] for the session of `rec`, with what went to stderr.
    pub(super) async fn rewrite_as(
        door: &FakeDoor,
        rec: &Recorder,
        verb: &str,
        args: &[&str],
        stdin: &str,
        json: bool,
    ) -> (Outcome, String) {
        let verb = [RewriteVerb::Now, RewriteVerb::Edit, RewriteVerb::Close]
            .into_iter()
            .find(|v| v.name() == verb)
            .expect("a verb that changes an entry");
        let mut notes = Vec::new();
        let out = match rewrite_args(
            door.root(),
            "k",
            verb,
            &strings(args),
            &mut stdin.as_bytes(),
            &mut Vec::new(),
        ) {
            Ok(rw) => rewrite(door, "k", &rw, json, rec, &mut notes).await,
            Err(r) => refused(json, &r),
        };
        (out, String::from_utf8(notes).unwrap())
    }

    #[test]
    fn the_commit_line_is_one_line_that_adds_then_commits_the_one_path() {
        assert_eq!(
            commit_line("k", "now", "2026-11-05-a", &["docs/k/2026-11-05-a.md"]).unwrap(),
            "git add -- docs/k/2026-11-05-a.md && git commit -m 'docs(trackers): k: now 2026-11-05-a' -- docs/k/2026-11-05-a.md"
        );
    }

    /// Run `line` with `sh -c` in `dir`.
    fn sh(dir: &Path, line: &str) -> std::process::Output {
        let mut cmd = std::process::Command::new("sh");
        cmd.args(["-c", line]).current_dir(dir);
        for var in crate::util::git_env::GIT_REDIRECTING_ENV {
            cmd.env_remove(var);
        }
        cmd.output().unwrap()
    }

    #[test]
    fn the_commit_line_round_trips_a_key_and_a_path_with_spaces_quotes_and_substitutions() {
        // A box key, an entry key and a directory made of what a shell would expand or split.
        let key = "k$(touch pwned-key)";
        let entry = "e`touch pwned-entry` \"q\" it's $HOME";
        let rel = "dir with space/$(touch pwned-path)/e`x`\"q\" it's.md";
        let r = Repo::new();
        committed_empty(&r);
        r.write(rel, "text\n");
        r.write("unrelated.txt", "a peer's file\n");
        git(r.path(), &["add", "unrelated.txt"]);
        let line = commit_line(key, "now", entry, &[rel]).unwrap();
        assert!(!line.contains('\n'), "{line:?}");
        let out = sh(r.path(), &line);
        assert!(
            out.status.success(),
            "{line}\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
        for pwned in ["pwned-key", "pwned-entry", "pwned-path"] {
            assert!(
                !r.path().join(pwned).exists(),
                "{pwned}: the shell expanded the line"
            );
            assert!(!r.path().join("dir with space").join(pwned).exists());
        }
        // The message is the text as given, and the commit holds that one path, not the file a
        // peer had staged.
        assert_eq!(
            git(r.path(), &["log", "-1", "--format=%s"]),
            format!("docs(trackers): {key}: now {entry}")
        );
        // `-z`: git prints a path with a quote or a backslash in C style otherwise.
        assert_eq!(
            git(
                r.path(),
                &["show", "-z", "--name-only", "--format=", "HEAD"]
            )
            .trim_end_matches('\0'),
            rel
        );
        assert_eq!(
            git(r.path(), &["diff", "--cached", "--name-only"]),
            "unrelated.txt"
        );
    }

    /// The line of a verb that wrote one file commits through the repository's own commit guards.
    // mutation: print `:(literal)<path>` in `commit_line`; the recorder then owns the path to no
    // one, and the guard refuses the commit.
    #[test]
    #[cfg(target_os = "linux")]
    fn the_printed_line_commits_through_the_repos_own_commit_guard() {
        the_line_of_these_files_commits_through_the_repos_hooks(&["docs/k/2026-11-05-a.md"]);
    }

    /// The line of a verb that wrote two files (`supersede`) commits through the same guards: the
    /// recorder reads each path of the `git add` command line, the guard finds both staged paths
    /// owned, and the one commit holds both files.
    // mutation: `git add` of `commit_line` names only the first path; git refuses the commit on the
    // second (`pathspec ... did not match`).
    #[test]
    #[cfg(target_os = "linux")]
    fn the_printed_line_of_two_files_commits_through_the_repos_own_commit_guard() {
        the_line_of_these_files_commits_through_the_repos_hooks(&[
            "docs/k/2026-11-05-a.md",
            "docs/k/2026-11-05-b.md",
        ]);
    }

    /// Commits the line `commit_line` prints for a verb that wrote `rels`, through the repository's
    /// own commit guards, as typed: the recorder of `git add` compares the paths on its command line
    /// with the staged paths as strings, and the foreign-index guard refuses a pathspec commit that
    /// captures a path with no owner. A peer's staged file is in the index when the line runs.
    #[cfg(target_os = "linux")]
    fn the_line_of_these_files_commits_through_the_repos_hooks(rels: &[&str]) {
        let scripts = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts");
        let guard = scripts.join("pre-commit-foreign-index.sh");
        let recorder = scripts.join("post-index-change-stage-log.sh");
        assert!(
            guard.exists() && recorder.exists(),
            "the repo's two hook scripts"
        );
        let r = Repo::new();
        let root = r.path();
        for (k, v) in [
            ("user.name", "t"),
            ("user.email", "t@example.com"),
            ("commit.gpgsign", "false"),
        ] {
            git(root, &["config", k, v]);
        }
        r.write("first.txt", "1\n");
        git(root, &["add", "first.txt"]);
        git(root, &["commit", "-q", "-m", "first"]);
        // The scripts and what they source, behind the two hooks, as `install-hooks.sh` wires them;
        // `bundled/` holds `session_context.py`, which `scripts/publish-identity.py` imports.
        for dir in ["scripts", "bundled"] {
            let copy = std::process::Command::new("cp")
                .arg("-r")
                .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join(dir))
                .arg(root.join(dir))
                .status()
                .unwrap();
            assert!(copy.success(), "cp -r {dir}");
        }
        for (hook, script) in [
            ("post-index-change", "post-index-change-stage-log.sh"),
            ("pre-commit", "pre-commit-foreign-index.sh"),
        ] {
            let text = format!(
                "#!/usr/bin/env bash\nexec \"$(git rev-parse --show-toplevel)/scripts/{script}\" \"$@\"\n"
            );
            // A child writes the hook: a fork of another test can hold a descriptor of this process
            // open, and git then cannot exec the hook (`ETXTBSY`), says so on stderr and exits 0.
            let wrote = std::process::Command::new("sh")
                .args(["-c", "printf %s \"$2\" > \"$1\" && chmod 755 \"$1\"", "sh"])
                .arg(root.join(".git/hooks").join(hook))
                .arg(text)
                .status()
                .unwrap();
            assert!(wrote.success(), "the hook {hook}");
        }
        let as_session = |sid: &str, line: &str| {
            let mut cmd = std::process::Command::new("sh");
            cmd.args(["-c", line])
                .current_dir(root)
                .env("CLAUDE_CODE_SESSION_ID", sid);
            for var in crate::util::git_env::GIT_REDIRECTING_ENV {
                cmd.env_remove(var);
            }
            // A Codex/Antigravity session or an exported context file makes `session_context.py`
            // answer "conflicting" or override `CLAUDE_CODE_SESSION_ID`: strip ambient session vars.
            for var in [
                "CODEX_SESSION_ID",
                "CODEX_THREAD_ID",
                "CODESCOUT_CONTEXT_FILE",
                "CODESCOUT_USAGE_DB",
                "ANTIGRAVITY_AGENT",
                "ANTIGRAVITY_CONVERSATION_ID",
                "ANTIGRAVITY_SOURCE_METADATA",
            ] {
                cmd.env_remove(var);
            }
            cmd.output().unwrap()
        };
        for rel in rels {
            r.write(rel, "text\n");
        }
        r.write("peer.txt", "a peer's file\n");
        let peer = as_session("sid-peer", "git add -- peer.txt");
        assert!(peer.status.success());

        let line = commit_line("k", "now", "2026-11-05-a", rels).unwrap();
        let out = as_session("sid-a", &line);

        assert!(
            out.status.success(),
            "{line}\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            git(root, &["show", "--name-only", "--format=", "HEAD"]),
            rels.join("\n")
        );
        assert_eq!(git(root, &["diff", "--cached", "--name-only"]), "peer.txt");
        // The recorder ran and named the peer: a test that ran no guard, or one that read two
        // sessions as "conflicting", has no `sid-peer` row for the file the commit left staged.
        let log = std::fs::read_to_string(root.join(".git/session-stage-log"))
            .expect("the recorder wrote a stage log");
        assert!(
            log.lines()
                .any(|l| l.starts_with("sid-peer\t") && l.contains("\tpeer.txt\t")),
            "{log:?}"
        );
    }

    #[test]
    fn a_line_break_in_a_key_gives_no_commit_line_and_the_answer_still_names_the_entry() {
        let (entry, rel) = ("e\nf", "docs/k/e\nf.md");
        let out = changed(false, "k", "now", entry, &[rel], Value::Null, &no_guard());
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.starts_with("e\nf\nno commit line: "), "{out:?}");
        assert!(!out.stdout.contains("git "), "no broken line: {out:?}");
        let out = changed(true, "k", "now", entry, &[rel], Value::Null, &no_guard());
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(v["done"], true, "{v}");
        assert_eq!(v["commit"], Value::Null, "{v}");
        assert!(
            v["commit_not_printed"]
                .as_str()
                .unwrap()
                .contains("line break"),
            "{v}"
        );
    }

    /// A repository with a first commit, a local identity and no hooks.
    fn committed_empty(r: &Repo) {
        r.write("first.txt", "1\n");
        committed(r);
    }

    #[test]
    fn a_commit_line_that_cannot_be_one_line_says_why() {
        for (key, entry, rel) in [
            ("k", "e\nf", "docs/e\nf.md"),
            ("k\r", "e", "docs/e.md"),
            ("k", "e", "docs/e\0.md"),
        ] {
            let why = commit_line(key, "now", entry, &[rel]).unwrap_err();
            assert!(
                why.contains("line break") && why.contains("by hand"),
                "{why}"
            );
        }
    }

    // mutation: `commit_line` prints a line for a path with a glob character; `git add -- 'e[x].md'`
    // also stages `ex.md` (measured with git 2026-11-23), and the same goes for `*`, `?` and a backslash.
    #[test]
    fn a_path_with_a_glob_character_gives_no_commit_line_and_says_why() {
        for rel in [
            "docs/k/e[x].md",
            "docs/k/e*.md",
            "docs/k/e?.md",
            "docs/k/e\\x.md",
        ] {
            let why = commit_line("k", "now", "e", &[rel]).unwrap_err();
            assert!(
                why.contains("glob character") && why.contains("by hand") && why.contains(rel),
                "{rel}: {why}"
            );
        }
        // A path without one still gets its line, whatever else it holds.
        assert!(commit_line("k", "now", "e", &["docs/k/a b-c_d.md"]).is_ok());
    }

    // ---- `supersede`, `reaffirm` and `add --anchor` -----------------------------------------------

    /// [`supersede_through`] for a session with no id; what went to stderr is dropped.
    async fn supersede_with(
        door: &FakeDoor,
        key: &str,
        olds: &[String],
        anchors: &[String],
        successor: &Successor,
        json: bool,
    ) -> Outcome {
        supersede_as(door, &Recorder::none(), key, olds, anchors, successor, json)
            .await
            .0
    }

    /// [`supersede_through`] for the session of `rec`, with what went to stderr.
    async fn supersede_as(
        door: &FakeDoor,
        rec: &Recorder,
        key: &str,
        olds: &[String],
        anchors: &[String],
        successor: &Successor,
        json: bool,
    ) -> (Outcome, String) {
        let mut notes = Vec::new();
        let out =
            supersede_through(door, key, olds, anchors, successor, json, rec, &mut notes).await;
        (out, String::from_utf8(notes).unwrap())
    }

    /// [`reaffirm_through`] for a session with no id; what went to stderr is dropped.
    async fn reaffirm_with(
        door: &FakeDoor,
        key: &str,
        entry: &str,
        anchors: &[String],
        reason: Option<&str>,
        json: bool,
    ) -> Outcome {
        reaffirm_as(door, &Recorder::none(), key, entry, anchors, reason, json)
            .await
            .0
    }

    /// [`reaffirm_through`] for the session of `rec`, with what went to stderr.
    async fn reaffirm_as(
        door: &FakeDoor,
        rec: &Recorder,
        key: &str,
        entry: &str,
        anchors: &[String],
        reason: Option<&str>,
        json: bool,
    ) -> (Outcome, String) {
        let mut notes = Vec::new();
        let out = reaffirm_through(door, key, entry, anchors, reason, json, rec, &mut notes).await;
        (out, String::from_utf8(notes).unwrap())
    }

    /// The box `k` with the kinds `decision` and `finding`, and `superseded` as a terminal status.
    fn decision_box() -> Repo {
        let r = Repo::new();
        r.write(
            "docs/boxes/k/k/readme.md",
            "---\ntitle: K\nlifetime: ledger\nentry_kinds: [decision, finding]\nstatuses: {open: open, done: terminal, superseded: terminal}\ninitial_status: open\n---\nThe readme body.\n",
        );
        r.write("src/a.rs", "pub fn a() {}\n");
        r
    }

    /// A decision file of the box `k`, `anchors` being frontmatter lines (newline-terminated).
    fn decision_entry(r: &Repo, name: &str, title: &str, anchors: &str, body: &str) -> String {
        let rel = format!("docs/boxes/k/k/{name}.md");
        r.write(
            &rel,
            &format!(
                "---\nentry_kind: decision\ntitle: {title}\nstatus: open\nstatus_since: 2026-11-01\ncreated: 2026-11-01\n{anchors}---\n{body}"
            ),
        );
        rel
    }

    fn a_rs_anchor() -> String {
        let hash = crate::librarian::lifecycle::anchor::hash_text("pub fn a() {}\n");
        format!("anchors:\n- \"src/a.rs sha256:{hash}\"\n")
    }

    pub(super) fn files_of_box_k(r: &Repo) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(r.path().join("docs/boxes/k/k"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn add_takes_anchor_flags_in_order_and_refuses_one_with_no_target() {
        let a = add_args(
            &strings(&[
                "--title",
                "T",
                "--anchor",
                "src/a.rs#f",
                "--anchor=docs/x.md#Head",
            ]),
            &BTreeMap::new(),
            &mut Vec::new(),
        )
        .unwrap();
        assert_eq!(a.anchors, ["src/a.rs#f", "docs/x.md#Head"]);
        for args in [
            &["--anchor"][..],
            &["--anchor", "--title", "T"][..],
            &["--anchor=", "src/a.rs"][..],
        ] {
            let why = add_args(&strings(args), &BTreeMap::new(), &mut Vec::new()).unwrap_err();
            assert!(why.contains("`--anchor` needs a target"), "{why}");
        }
        let entry = parse(
            Path::new("."),
            &strings(&[
                "--title", "T", "--text", "body", "-", "--anchor", "src/a.rs",
            ]),
            &BTreeMap::new(),
            &mut "b\n".as_bytes(),
            &mut Vec::new(),
        )
        .unwrap();
        assert_eq!(entry.anchors, ["src/a.rs"]);
    }

    #[test]
    fn an_add_written_another_way_is_read_as_meant_and_says_so() {
        let notes_of = |a: &[&str]| {
            let mut notes = Vec::new();
            let parsed = add_args(&strings(a), &BTreeMap::new(), &mut notes).unwrap();
            (parsed, notes)
        };
        let (a, n) = notes_of(&["--title", "A", "--title", "B", "--kind"]);
        assert_eq!(a.title.as_deref(), Some("B"));
        assert_eq!(
            n,
            [
                "`--title` was given twice; used the last, B, and not A",
                "`--kind` had no value; ignored"
            ]
        );
        // Loose words and a flag that `add` has not are ignored: the body is only ever the JSON or
        // a `--text body` source, so a call that lacks it is refused by its own words.
        let (a, n) = notes_of(&["--title", "T", "--encode", "some", "words"]);
        assert_eq!(a.title.as_deref(), Some("T"));
        assert_eq!(n.len(), 1, "{n:?}");
        assert!(n[0].starts_with("ignored --encode some words: "), "{n:?}");
    }

    #[tokio::test]
    async fn add_with_an_anchor_is_refused_for_a_kind_other_than_decision_and_writes_nothing() {
        let r = decision_box();
        committed(&r);
        let door = FakeDoor::new(&r);
        let before = files_of_box_k(&r);

        let (out, _) = add_through(
            &door,
            &[
                "--title", "Seen", "--kind", "finding", "--text", "body", "-", "--anchor",
                "src/a.rs",
            ],
            "b\n",
            false,
        )
        .await;

        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.starts_with(
                "NOT DONE — `--anchor` is only for a kind this box anchors (`decision`)"
            ) && out.stdout.contains("kind `finding`"),
            "{out:?}"
        );
        assert!(door.calls().is_empty(), "no door call: {:?}", door.calls());
        assert_eq!(files_of_box_k(&r), before);
    }

    #[tokio::test]
    async fn add_with_an_anchor_files_a_decision_and_hands_the_hashed_anchor_to_the_door() {
        let r = decision_box();
        committed(&r);
        let door = FakeDoor::new(&r);

        let (out, _) = add_through(
            &door,
            &[
                "--title", "Pick a", "--kind", "decision", "--text", "body", "-", "--anchor",
                "src/a.rs",
            ],
            "We pick a.\n",
            false,
        )
        .await;

        assert_eq!(out.code, 0, "{out:?}");
        let anchors = door.anchors();
        assert_eq!(anchors.len(), 1, "{anchors:?}");
        assert!(
            anchors[0].1[0].starts_with("src/a.rs sha256:") && anchors[0].1.len() == 1,
            "{anchors:?}"
        );
        assert!(files_of_box_k(&r).iter().any(|n| n.ends_with("pick-a.md")));
    }

    // mutation: run the commit step of `commit: new-entries` before the anchors are written, so the
    // commit holds the entry without its `anchors` block.
    #[tokio::test]
    async fn add_with_an_anchor_under_commit_new_entries_commits_the_file_with_its_anchor() {
        let r = decision_box();
        r.write(
            "docs/boxes/k/k/readme.md",
            "---\ntitle: K\nlifetime: ledger\nentry_kinds: [decision, finding]\nstatuses: {open: open, done: terminal, superseded: terminal}\ninitial_status: open\ncommit: new-entries\n---\nThe readme body.\n",
        );
        committed(&r);
        let door = RehashingDoor {
            inner: FakeDoor::new(&r),
        };

        let (out, notes) = add_through(
            &door,
            &[
                "--title", "Pick a", "--kind", "decision", "--text", "body", "-", "--anchor",
                "src/a.rs",
            ],
            "We pick a.\n",
            false,
        )
        .await;

        assert_eq!(out.code, 0, "{out:?} {notes}");
        let files = git(r.path(), &["show", "--name-only", "--format=", "HEAD"]);
        assert!(files.ends_with("pick-a.md"), "{files} {notes}");
        let committed_text = git(r.path(), &["show", &format!("HEAD:{files}")]);
        assert!(
            committed_text.contains("\"src/a.rs sha256:"),
            "the committed file holds the anchor: {committed_text}"
        );
        assert_eq!(git(r.path(), &["status", "--porcelain", "--", &files]), "");
    }

    #[tokio::test]
    async fn add_with_an_anchor_a_live_entry_holds_is_refused_naming_it_and_files_nothing() {
        let r = decision_box();
        let anchors = format!("anchors:\n- src/a.rs sha256:{}\n", "a".repeat(64));
        decision_entry(&r, "2026-11-01-pick-a", "Pick a", &anchors, "We pick a.\n");
        committed(&r);
        let door = FakeDoor::new(&r);
        let before = files_of_box_k(&r);

        let (out, _) = add_through(
            &door,
            &[
                "--title",
                "Another choice",
                "--kind",
                "decision",
                "--text",
                "body",
                "-",
                "--anchor",
                "src/a.rs",
            ],
            "x\n",
            false,
        )
        .await;

        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.starts_with(
                "NOT DONE — a live entry holds the same anchor: `2026-11-01-pick-a` (`Pick a`) already anchors src/a.rs"
            ),
            "{out:?}"
        );
        assert!(
            out.stdout
                .contains(r#"{"distinct_from": ["2026-11-01-pick-a"]}"#),
            "the hint names the way through: {out:?}"
        );
        assert_eq!(files_of_box_k(&r), before, "nothing was filed");
    }

    #[tokio::test]
    async fn add_with_distinct_from_files_the_entry_and_names_the_held_entry_as_related() {
        let r = decision_box();
        let anchors = format!("anchors:\n- src/a.rs sha256:{}\n", "a".repeat(64));
        decision_entry(&r, "2026-11-01-pick-a", "Pick a", &anchors, "We pick a.\n");
        committed(&r);
        let door = FakeDoor::new(&r);
        let json_arg = r#"{"title":"Another choice","distinct_from":["2026-11-01-pick-a"]}"#;

        let (out, _) = add_through(
            &door,
            &[
                "--kind", "decision", "--text", "body", "-", "--anchor", "src/a.rs", json_arg,
            ],
            "x\n",
            false,
        )
        .await;

        assert_eq!(out.code, 0, "{out:?}");
        let lines: Vec<&str> = out.stdout.lines().collect();
        assert!(lines[0].ends_with("another-choice"), "{out:?}");
        assert!(
            lines[1].starts_with("related: 2026-11-01-pick-a [anchor];"),
            "{out:?}"
        );
    }

    #[tokio::test]
    async fn add_into_a_box_that_shares_anchors_files_the_entry_and_names_the_holder_as_related() {
        let r = decision_box();
        r.write(
            "docs/boxes/k/k/readme.md",
            "---\ntitle: K\nlifetime: ledger\nentry_kinds: [decision, finding]\nanchored_kinds: [decision]\nshared_anchor_kinds: [decision]\nstatuses: {open: open, done: terminal, superseded: terminal}\ninitial_status: open\n---\nThe readme body.\n",
        );
        let anchors = format!("anchors:\n- src/a.rs sha256:{}\n", "a".repeat(64));
        decision_entry(&r, "2026-11-01-pick-a", "Pick a", &anchors, "We pick a.\n");
        committed(&r);
        let door = FakeDoor::new(&r);

        let (out, _) = add_through(
            &door,
            &[
                "--title",
                "Another choice",
                "--kind",
                "decision",
                "--text",
                "body",
                "-",
                "--anchor",
                "src/a.rs",
            ],
            "x\n",
            false,
        )
        .await;

        assert_eq!(out.code, 0, "{out:?}");
        let lines: Vec<&str> = out.stdout.lines().collect();
        assert!(lines[0].ends_with("another-choice"), "{out:?}");
        assert!(
            lines[1].starts_with("related: 2026-11-01-pick-a [anchor];"),
            "{out:?}"
        );
        assert!(
            r.path()
                .join(format!("docs/boxes/k/k/{}.md", lines[0].trim()))
                .exists(),
            "the second entry is filed beside the holder: {out:?}"
        );
    }

    #[tokio::test]
    async fn add_takes_distinct_from_as_an_array_of_keys_only() {
        let r = box_k(&["finding"], false);
        let door = FakeDoor::new(&r);
        let (out, _) = add_through(
            &door,
            &[r#"{"title":"T","body":"b","distinct_from":"one"}"#],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout
                .contains("`distinct_from` must be an array of entry keys"),
            "{out:?}"
        );
    }

    /// On an opted-in checkout `doc(create)` answers with `key` and `rel_path` only (E4c-2): the
    /// anchors of `add --kind decision --anchor` are written by the key of the new file.
    // mutation: take the id for `set_anchors` from `created["id"]` only (it is empty).
    #[tokio::test]
    async fn add_with_an_anchor_on_an_opted_in_checkout_writes_the_anchors_by_the_key() {
        let r = decision_box();
        committed(&r);
        let door = ScriptedDoor {
            inner: FakeDoor::new(&r),
            create: Create::Derived,
        };

        let (out, _) = add_through(
            &door,
            &[
                "--title", "Pick a", "--kind", "decision", "--text", "body", "-", "--anchor",
                "src/a.rs",
            ],
            "We pick a.\n",
            false,
        )
        .await;

        assert_eq!(out.code, 0, "{out:?}");
        let key = out.stdout.trim().to_string();
        let file = door.inner.root.join(format!("docs/boxes/k/k/{key}.md"));
        assert!(file.is_file(), "{out:?}");
        let anchors = door.inner.anchors();
        assert_eq!(anchors.len(), 1, "{anchors:?}");
        assert_eq!(
            anchors[0].0, key,
            "the anchors go to the key of the new file: {anchors:?}"
        );
        assert_eq!(anchors[0].1.len(), 1, "{anchors:?}");
    }

    #[tokio::test]
    async fn a_door_that_keeps_the_default_set_anchors_refuses_and_names_the_filed_entry() {
        let r = decision_box();
        committed(&r);
        let door = NoAnchors(FakeDoor::new(&r));
        let mut notes = Vec::new();
        let mut reason = String::new();
        let entry = parse(
            r.path(),
            &strings(&[
                "--title", "Pick a", "--kind", "decision", "--text", "body", "-", "--anchor",
                "src/a.rs",
            ]),
            &BTreeMap::new(),
            &mut "We pick a.\n".as_bytes(),
            &mut Vec::new(),
        )
        .unwrap();

        let out = file(
            &door,
            "k",
            &entry,
            false,
            &mut notes,
            &mut reason,
            &Recorder::none(),
        )
        .await;

        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
        assert!(
            out.stdout
                .contains("anchors are written by `codescout box` only"),
            "{out:?}"
        );
        assert!(
            out.stdout
                .contains("is filed, but its anchors are not written"),
            "{out:?}"
        );
        assert!(out.stdout.contains("reaffirm"), "{out:?}");
        assert!(
            files_of_box_k(&r).iter().any(|n| n.ends_with("pick-a.md")),
            "the entry is filed"
        );
    }

    #[test]
    fn supersede_and_reaffirm_arguments_are_read_as_their_usage_says() {
        let a = decision_args(
            true,
            &strings(&[
                "old-one", "old-two", "--title", "T", "--anchor", "src/a.rs", "--text", "body", "-",
            ]),
            &mut Vec::new(),
        )
        .unwrap();
        assert_eq!(a.names, ["old-one", "old-two"]);
        assert_eq!(a.title.as_deref(), Some("T"));
        assert_eq!(a.anchors, ["src/a.rs"]);
        let a = decision_args(
            true,
            &strings(&["old", "{\"title\": \"T\"}"]),
            &mut Vec::new(),
        )
        .unwrap();
        assert_eq!(a.names, ["old"]);
        assert_eq!(a.json.as_deref(), Some("{\"title\": \"T\"}"));
        let a = decision_args(
            false,
            &strings(&[
                "the-entry",
                "--anchor=x",
                "--anchor",
                "y",
                "--text",
                "reason",
                "-",
            ]),
            &mut Vec::new(),
        )
        .unwrap();
        assert_eq!(a.names, ["the-entry"]);
        assert_eq!(a.anchors, ["x", "y"]);

        for (supersede, args, says) in [
            (true, &[][..], "needs the key of the entry it replaces"),
            (false, &[][..], "needs an entry"),
            (
                false,
                &["a", "--title", "T"][..],
                "`--title` is not a flag of `reaffirm`",
            ),
            (
                true,
                &["a", "--old", "x"][..],
                "`--old` is not a flag of `supersede`",
            ),
            (
                false,
                &["a", "--project", "p"][..],
                "--project is not a flag of `reaffirm`",
            ),
        ] {
            let why = decision_args(supersede, &strings(args), &mut Vec::new()).unwrap_err();
            assert!(why.contains(says), "{args:?}: {why}");
        }
        // What is read as meant is not refused: each is noted, and the call goes on.
        for (supersede, args, note) in [
            (
                false,
                &["a", "b"][..],
                "ignored b: `reaffirm` takes one entry",
            ),
            (
                true,
                &["a", "--title"][..],
                "`--title` had no value; ignored",
            ),
            (
                true,
                &["a", "--title", "T", "--title", "U"][..],
                "`--title` was given twice; used the last, U, and not T",
            ),
        ] {
            let mut notes = Vec::new();
            let a = decision_args(supersede, &strings(args), &mut notes).unwrap();
            assert_eq!(a.names[0], "a", "{args:?}");
            assert!(
                notes.iter().any(|n| n.contains(note)),
                "{args:?}: {note:?} not in {notes:?}"
            );
        }
    }

    #[test]
    fn the_reason_of_reaffirm_is_the_one_text_field_reason() {
        let a = decision_args(
            false,
            &strings(&["e", "--text", "reason", "-"]),
            &mut Vec::new(),
        )
        .unwrap();
        assert_eq!(
            reason_of_args(&a, &mut "still holds\n".as_bytes())
                .unwrap()
                .as_deref(),
            Some("still holds\n")
        );
        let a = decision_args(false, &strings(&["e"]), &mut Vec::new()).unwrap();
        assert_eq!(reason_of_args(&a, &mut "".as_bytes()).unwrap(), None);
        let a = decision_args(
            false,
            &strings(&["e", "--text", "why", "-"]),
            &mut Vec::new(),
        )
        .unwrap();
        let r = reason_of_args(&a, &mut "x".as_bytes()).unwrap_err();
        assert!(
            r.reason.contains("`why` is not a field of `reaffirm`"),
            "{r:?}"
        );
        let a = decision_args(
            false,
            &strings(&["e", "--text", "reason", "-"]),
            &mut Vec::new(),
        )
        .unwrap();
        let r = reason_of_args(&a, &mut "  \n".as_bytes()).unwrap_err();
        assert!(r.reason.contains("the reason is empty"), "{r:?}");
    }

    #[test]
    fn reaffirm_reads_its_text_by_the_one_grammar_and_supersede_keeps_its_two_arguments() {
        for (args, stdin) in [
            (&["e", "--text", "-"][..], "still holds\n"),
            (&["e", "--text", "body", "-"][..], "still holds\n"),
            (&["e", "--text", "still holds\n"][..], ""),
        ] {
            let mut notes = Vec::new();
            let a = decision_args(false, &strings(args), &mut notes).unwrap();
            assert_eq!(notes.len(), 1, "{args:?}: {notes:?}");
            assert_eq!(
                reason_of_args(&a, &mut stdin.as_bytes())
                    .unwrap()
                    .as_deref(),
                Some("still holds\n"),
                "{args:?}"
            );
        }
        // `supersede` has no one text field: its `--text` keeps the field-and-source form.
        let err = decision_args(true, &strings(&["old", "--text", "-"]), &mut Vec::new())
            .expect_err("a lone dash on supersede");
        assert!(err.contains("needs a field and a source"), "{err}");
        let mut notes = Vec::new();
        let a = decision_args(true, &strings(&["old", "--text", "body", "-"]), &mut notes).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(a.texts.len(), 1);
    }

    /// `reaffirm` as [`reaffirm`] runs it up to the box function, through `door`, with the notes of the
    /// parse added to the answer.
    async fn reaffirm_noted(door: &FakeDoor, args: &[&str], stdin: &str, json: bool) -> Outcome {
        let mut notes = Vec::new();
        let parsed = decision_args(false, &strings(args), &mut notes)
            .map_err(Refusal::from)
            .and_then(|a| {
                let reason = reason_of_args(&a, &mut stdin.as_bytes())?;
                Ok((a.names[0].clone(), a.anchors, reason))
            });
        match parsed {
            Ok((entry, anchors, reason)) => {
                let out = reaffirm_with(door, "k", &entry, &anchors, reason.as_deref(), json).await;
                super::super::read::with_notes(out, &notes, json)
            }
            Err(r) => refused(json, &r),
        }
    }

    #[tokio::test]
    async fn reaffirm_says_what_it_read_of_its_text_in_text_and_in_json() {
        for (args, stdin, note) in [
            (
                &["keep-a", "--text", "-"][..],
                "measured again\n",
                "read `--text -` as `--text reason -`",
            ),
            (
                &["keep-a", "--text", "body", "-"][..],
                "measured again\n",
                "read `--text body` as `--text reason`: `reason` is the one text of this verb",
            ),
            (
                &["keep-a", "--text", "measured again"][..],
                "",
                "read `--text <text>` as the reason; next time `--text reason -`",
            ),
        ] {
            for json in [false, true] {
                let r = decision_box();
                let rel = decision_entry(
                    &r,
                    "2026-11-01-keep-a",
                    "Keep a",
                    &a_rs_anchor(),
                    "We keep a.\n",
                );
                committed(&r);
                let door = FakeDoor::new(&r);
                let out = reaffirm_noted(&door, args, stdin, json).await;
                assert_eq!(out.code, 0, "{args:?}: {out:?}");
                let text = std::fs::read_to_string(r.path().join(&rel)).unwrap();
                assert!(text.contains("measured again"), "{args:?}: {text}");
                if json {
                    let v: Value = serde_json::from_str(&out.stdout).unwrap();
                    assert_eq!(v["done"], true, "{args:?}: {v}");
                    assert_eq!(v["notes"], json!([note]), "{args:?}: {v}");
                } else {
                    assert!(out.stdout.starts_with("2026-11-01-keep-a\n"), "{out:?}");
                    let lines: Vec<&str> = out
                        .stdout
                        .lines()
                        .filter(|l| l.starts_with("note: "))
                        .collect();
                    assert_eq!(lines, [format!("note: {note}")], "{args:?}: {out:?}");
                }
            }
        }
    }

    #[tokio::test]
    async fn reaffirm_refuses_a_lone_text_that_two_readings_fit_and_writes_nothing() {
        let r = decision_box();
        let rel = decision_entry(
            &r,
            "2026-11-01-keep-a",
            "Keep a",
            &a_rs_anchor(),
            "We keep a.\n",
        );
        committed(&r);
        let before = std::fs::read_to_string(r.path().join(&rel)).unwrap();
        let door = FakeDoor::new(&r);
        for lone in ["{\"reason\":\"x\"}", "@in.json", "reason", "--encoded"] {
            let out = reaffirm_noted(&door, &["keep-a", "--text", lone], "x\n", false).await;
            assert_eq!(out.code, 2, "{lone}: {out:?}");
            assert!(out.stdout.starts_with("NOT DONE — "), "{lone}: {out:?}");
        }
        assert_eq!(
            std::fs::read_to_string(r.path().join(&rel)).unwrap(),
            before
        );
        assert!(door.anchors().is_empty(), "the door was not asked");
    }

    #[tokio::test]
    async fn supersede_prints_the_key_and_one_commit_line_that_names_every_file_written() {
        let r = decision_box();
        let old = "2026-11-01-old-choice";
        let old_rel = decision_entry(&r, old, "Old choice", "", "We chose old.\n");
        committed(&r);
        let door = FakeDoor::new(&r);
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let successor = Successor {
            title: "New choice".to_string(),
            body: "Because.\n".to_string(),
            fields: None,
            distinct_from: Vec::new(),
        };

        let out = supersede_with(
            &door,
            "k",
            &[old.to_string()],
            &["src/a.rs".to_string()],
            &successor,
            false,
        )
        .await;

        assert_eq!(out.code, 0, "{out:?}");
        let lines: Vec<&str> = out.stdout.lines().collect();
        assert_eq!(lines.len(), 2, "{out:?}");
        let new_key = lines[0];
        let new_rel = format!("docs/boxes/k/k/{new_key}.md");
        assert!(new_key.ends_with("-new-choice"), "{out:?}");
        assert_eq!(
            lines[1],
            format!(
                "git add -- {new_rel} {old_rel} && git commit -m 'docs(trackers): k: supersede {new_key}' -- {new_rel} {old_rel}"
            ),
            "the new entry first, then the closed old one, and nothing else"
        );
        let created = door
            .calls()
            .into_iter()
            .find(|c| c["action"] == "create")
            .unwrap();
        assert_eq!(
            created["body"],
            json!(format!("**Supersedes:** [[{old}]]\n\nBecause.\n"))
        );
        assert_eq!(door.anchors().len(), 1);
        let old_text = file_text(&r, &old_rel);
        assert!(old_text.contains("\nstatus: superseded\n"), "{old_text}");
        assert!(
            old_text.contains(&format!("## Closed\n\n**Superseded by:** [[{new_key}]]\n")),
            "{old_text}"
        );
        assert_eq!(
            git(r.path(), &["rev-parse", "HEAD"]),
            head,
            "nothing is committed"
        );
        assert_eq!(git(r.path(), &["diff", "--cached", "--name-only"]), "");

        // `--json` carries the same facts.
        let again = Successor {
            title: "Newer choice".to_string(),
            ..successor
        };
        let second = decision_entry(&r, "2026-11-02-second", "Second", "", "b\n");
        let out = supersede_with(
            &door,
            "k",
            &["2026-11-02-second".to_string()],
            &[],
            &again,
            true,
        )
        .await;
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(v["done"], true, "{v}");
        assert_eq!(v["closed"][0]["rel_path"], json!(second), "{v}");
        assert!(v["commit"].as_str().unwrap().contains(&second), "{v}");
    }

    #[tokio::test]
    async fn supersede_across_a_non_batched_and_batched_box_names_the_recorded_file_for_flush() {
        let r = decision_box();
        r.write(
            "docs/boxes/j/j/readme.md",
            "---\ntitle: J\nlifetime: ledger\nentry_kinds: [decision]\nstatuses: {open: open, superseded: terminal}\ninitial_status: open\ncommit: batched\n---\nBatched box.\n",
        );
        let old = "2026-11-01-old-batched";
        let old_rel = format!("docs/boxes/j/j/{old}.md");
        r.write(
            &old_rel,
            "---\nentry_kind: decision\nstatus: open\ntitle: Old batched\ncreated: 2026-11-01\nstatus_since: 2026-11-01\n---\nOld choice.\n",
        );
        committed(&r);
        let door = FakeDoor::new(&r);

        let (out, notes) = supersede_as(
            &door,
            &rec("s1"),
            "k",
            &[old.to_string()],
            &[],
            &new_choice(),
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        let lines: Vec<&str> = out.stdout.lines().collect();
        assert_eq!(lines.len(), 3, "{out:?}");
        let new_key = lines[0];
        let new_rel = format!("docs/boxes/k/k/{new_key}.md");
        assert!(
            lines[1].contains(&new_rel) && !lines[1].contains(&old_rel),
            "commit line must name only the unbatched file: {out:?}"
        );
        assert_eq!(
            lines[2],
            format!("recorded for `codescout box flush`: {old_rel}")
        );
        let recs = records(&door);
        let closed = record_of(&recs, &old_rel);
        assert_eq!(closed.box_key, "j");
        assert_eq!(closed.verb, "supersede");

        // `--json` carries `recorded` alongside `commit`.
        let old2 = "2026-11-02-old-batched-two";
        let old2_rel = format!("docs/boxes/j/j/{old2}.md");
        r.write(
            &old2_rel,
            "---\nentry_kind: decision\nstatus: open\ntitle: Old batched two\ncreated: 2026-11-02\nstatus_since: 2026-11-02\n---\nOld choice two.\n",
        );
        committed(&r);
        let again = Successor {
            title: "Newer choice".to_string(),
            body: "Because again.\n".to_string(),
            fields: None,
            distinct_from: Vec::new(),
        };
        let (out, notes) = supersede_as(
            &door,
            &rec("s1"),
            "k",
            &[old2.to_string()],
            &[],
            &again,
            true,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(v["done"], true, "{v}");
        let commit = v["commit"].as_str().unwrap();
        assert!(!commit.contains(&old2_rel), "{v}");
        assert_eq!(v["recorded"], json!([old2_rel]), "{v}");
        assert_eq!(v["closed"][0]["rel_path"], json!(old2_rel), "{v}");
    }

    /// On an opted-in checkout `doc(create)` answers with `key` and `rel_path` only (E4c-2):
    /// `supersede` still names the new decision's path in its commit line, labels the old one
    /// with its key, and writes the anchors by the new file's key.
    // mutation: read the new path from `created["abs_path"]` only (the commit line loses it), or
    // the anchors' id from `created["id"]` only (it is empty).
    #[tokio::test]
    async fn supersede_on_an_opted_in_checkout_names_the_new_decision_the_answer_gives_by_rel_path()
    {
        let r = decision_box();
        let old = "2026-11-01-old-choice";
        let old_rel = decision_entry(&r, old, "Old choice", "", "We chose old.\n");
        committed(&r);
        let door = ScriptedDoor {
            inner: FakeDoor::new(&r),
            create: Create::Derived,
        };
        let successor = Successor {
            title: "New choice".to_string(),
            body: "Because.\n".to_string(),
            fields: None,
            distinct_from: Vec::new(),
        };

        let out = supersede_through(
            &door,
            "k",
            &[old.to_string()],
            &["src/a.rs".to_string()],
            &successor,
            false,
            &Recorder::none(),
            &mut Vec::new(),
        )
        .await;

        assert_eq!(out.code, 0, "{out:?}");
        let lines: Vec<&str> = out.stdout.lines().collect();
        let new_key = lines[0];
        let new_rel = format!("docs/boxes/k/k/{new_key}.md");
        assert_eq!(
            lines[1],
            format!(
                "git add -- {new_rel} {old_rel} && git commit -m 'docs(trackers): k: supersede {new_key}' -- {new_rel} {old_rel}"
            ),
            "{out:?}"
        );
        let anchors = door.inner.anchors();
        assert_eq!(anchors.len(), 1, "{anchors:?}");
        assert_eq!(anchors[0].0, new_key, "{anchors:?}");
        assert!(file_text(&r, &old_rel).contains(&format!("**Superseded by:** [[{new_key}]]")));
    }

    #[tokio::test]
    async fn supersede_that_is_refused_prints_not_done_and_writes_nothing() {
        let r = decision_box();
        let old_rel = decision_entry(&r, "2026-11-01-old-choice", "Old choice", "", "x\n");
        committed(&r);
        let door = FakeDoor::new(&r);
        let before = (files_of_box_k(&r), file_text(&r, &old_rel));
        let successor = Successor {
            title: "New".to_string(),
            body: String::new(),
            fields: None,
            distinct_from: Vec::new(),
        };

        let out = supersede_with(
            &door,
            "k",
            &["2026-11-01-nothing".to_string()],
            &[],
            &successor,
            false,
        )
        .await;

        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout
                .starts_with("NOT DONE — no entry of this repository has the key"),
            "{out:?}"
        );
        assert_eq!((files_of_box_k(&r), file_text(&r, &old_rel)), before);
        assert!(door
            .calls()
            .iter()
            .all(|c| c["action"] != "create" && c["action"] != "update"));
    }

    #[tokio::test]
    async fn reaffirm_prints_the_key_and_the_commit_line_and_adds_the_reason() {
        let r = decision_box();
        let rel = decision_entry(
            &r,
            "2026-11-01-keep-a",
            "Keep a",
            &a_rs_anchor(),
            "We keep a.\n",
        );
        committed(&r);
        let door = FakeDoor::new(&r);

        // A fragment of the key names the entry; no `--anchor` hashes the stored target again.
        let out = reaffirm_with(&door, "k", "keep-a", &[], Some("measured again\n"), false).await;

        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout,
            format!(
                "2026-11-01-keep-a\ngit add -- {rel} && git commit -m 'docs(trackers): k: reaffirm 2026-11-01-keep-a' -- {rel}\n"
            )
        );
        let anchors = door.anchors();
        assert_eq!(anchors.len(), 1, "{anchors:?}");
        assert!(
            anchors[0].1[0].starts_with("src/a.rs sha256:"),
            "{anchors:?}"
        );
        let text = file_text(&r, &rel);
        assert!(
            text.ends_with(&format!(
                "We keep a.\n\n## Reaffirmed\n\n{}: measured again\n",
                chrono::Utc::now().date_naive()
            )),
            "{text}"
        );
        assert_eq!(git(r.path(), &["diff", "--cached", "--name-only"]), "");

        // An entry that does not exist is refused before any write (an archived one:
        // `reaffirm_of_an_archived_decision_is_refused_and_names_supersede`).
        let out = reaffirm_with(&door, "k", "zzz-nothing", &[], None, false).await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.starts_with("NOT DONE — no entry matches"),
            "{out:?}"
        );
    }
    // ---- a batched box records the decision verbs too --------------------------------------------

    const BATCHED_DECISIONS: &str = "---\ntitle: K\nlifetime: ledger\nentry_kinds: [decision, finding]\nstatuses: {open: open, done: terminal, superseded: terminal}\ninitial_status: open\ncommit: batched\n---\nThe readme body.\n";

    /// [`decision_box`] with `commit: batched`.
    fn batched_decision_box() -> Repo {
        let r = decision_box();
        r.write("docs/boxes/k/k/readme.md", BATCHED_DECISIONS);
        r
    }

    fn new_choice() -> Successor {
        Successor {
            title: "New choice".to_string(),
            body: "Because.\n".to_string(),
            fields: None,
            distinct_from: Vec::new(),
        }
    }

    /// The record of `path`, which there must be one of.
    fn record_of<'a>(recs: &'a [BatchRecord], path: &str) -> &'a BatchRecord {
        let hits: Vec<&BatchRecord> = recs.iter().filter(|x| x.path == path).collect();
        assert_eq!(hits.len(), 1, "{path}: {recs:?}");
        hits[0]
    }

    // mutation: `supersede_through` does not record, or records only the new decision.
    #[tokio::test]
    async fn a_batched_supersede_records_the_new_decision_and_each_closed_one() {
        let r = batched_decision_box();
        let old = "2026-11-01-old-choice";
        let old_rel = decision_entry(&r, old, "Old choice", "", "We chose old.\n");
        committed(&r);
        let before = head_blob_of(&r, &old_rel);
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let door = FakeDoor::new(&r);

        let (out, notes) = supersede_as(
            &door,
            &rec("s1"),
            "k",
            &[old.to_string()],
            &[],
            &new_choice(),
            false,
        )
        .await;

        assert_eq!(out.code, 0, "{out:?} {notes}");
        let lines: Vec<&str> = out.stdout.lines().collect();
        assert_eq!(lines.len(), 2, "{out:?}");
        assert!(lines[0].ends_with("-new-choice"), "{out:?}");
        assert_eq!(
            lines[1], PENDING,
            "the pending line replaces the commit line"
        );
        assert_eq!(notes, "");
        let new_rel = format!("docs/boxes/k/k/{}.md", lines[0]);
        let recs = records(&door);
        assert_eq!(recs.len(), 2, "one record for each file written: {recs:?}");
        let created = record_of(&recs, &new_rel);
        assert_eq!(created.pre, Blob::Absent);
        assert_eq!(created.post, blob(&r, &new_rel));
        let closed = record_of(&recs, &old_rel);
        assert_eq!(closed.pre, before);
        assert_eq!(closed.post, blob(&r, &old_rel));
        assert_ne!(closed.pre, closed.post);
        assert!(recs
            .iter()
            .all(|x| x.verb == "supersede" && x.session == "s1" && x.box_key == "k"));
        assert_eq!(git(r.path(), &["rev-parse", "HEAD"]), head, "no commit");
        assert_eq!(git(r.path(), &["diff", "--cached", "--name-only"]), "");

        // `--json`: the answer says pending, has no commit line and keeps `closed` and `anchors`.
        let old2 = "2026-11-02-older-choice";
        decision_entry(&r, old2, "Older choice", "", "We chose older.\n");
        committed(&r);
        let other = Successor {
            title: "Other choice".to_string(),
            body: String::new(),
            fields: None,
            distinct_from: Vec::new(),
        };
        let (out, _) = supersede_as(
            &door,
            &rec("s1"),
            "k",
            &[old2.to_string()],
            &[],
            &other,
            true,
        )
        .await;
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(v["pending"], true, "{v}");
        assert_eq!(v["commit"], Value::Null, "{v}");
        assert_eq!(v["closed"].as_array().map(Vec::len), Some(1), "{v}");
        assert_eq!(v["anchors"], 0, "{v}");
    }

    // mutation: `reaffirm_through` does not record, or records no pre-image.
    #[tokio::test]
    async fn a_batched_reaffirm_records_the_decision_pre_and_post() {
        let r = batched_decision_box();
        let rel = decision_entry(
            &r,
            "2026-11-01-keep-a",
            "Keep a",
            &a_rs_anchor(),
            "We keep a.\n",
        );
        committed(&r);
        let before = head_blob_of(&r, &rel);
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let door = FakeDoor::new(&r);

        let (out, notes) = reaffirm_as(
            &door,
            &rec("s1"),
            "k",
            "keep-a",
            &[],
            Some("measured again\n"),
            false,
        )
        .await;

        assert_eq!(out.code, 0, "{out:?} {notes}");
        assert_eq!(out.stdout, format!("2026-11-01-keep-a\n{PENDING}\n"));
        assert_eq!(notes, "");
        let recs = records(&door);
        assert_eq!(recs.len(), 1, "{recs:?}");
        assert_eq!(
            (recs[0].path.as_str(), recs[0].verb.as_str()),
            (rel.as_str(), "reaffirm")
        );
        assert_eq!(recs[0].pre, before);
        assert_eq!(recs[0].post, blob(&r, &rel));
        assert_ne!(recs[0].pre, recs[0].post);
        assert_eq!(git(r.path(), &["rev-parse", "HEAD"]), head, "no commit");
    }

    // mutation: a decision verb of a batched box records although the session has no id.
    #[tokio::test]
    async fn a_batched_box_without_a_session_id_prints_the_commit_line_for_a_decision_verb() {
        let r = batched_decision_box();
        let old = "2026-11-01-old-choice";
        let old_rel = decision_entry(&r, old, "Old choice", "", "We chose old.\n");
        let keep_rel = decision_entry(&r, "2026-11-01-keep-a", "Keep a", "", "We keep a.\n");
        committed(&r);
        let door = FakeDoor::new(&r);

        let out = supersede_with(&door, "k", &[old.to_string()], &[], &new_choice(), false).await;
        assert_eq!(out.code, 0, "{out:?}");
        let lines: Vec<&str> = out.stdout.lines().collect();
        assert_eq!(lines.len(), 2, "{out:?}");
        let new_rel = format!("docs/boxes/k/k/{}.md", lines[0]);
        assert_eq!(
            lines[1],
            format!(
                "git add -- {new_rel} {old_rel} && git commit -m 'docs(trackers): k: supersede {}' -- {new_rel} {old_rel}",
                lines[0]
            )
        );
        let out = reaffirm_with(&door, "k", "keep-a", &[], None, false).await;
        assert!(
            out.stdout.contains(&format!(
                "git commit -m 'docs(trackers): k: reaffirm 2026-11-01-keep-a' -- {keep_rel}"
            )),
            "{out:?}"
        );
        assert!(!door.root().join(batch::BATCH_DIR).exists(), "no record");
    }

    // mutation: a decision verb of a batched box records although `codescout.boxCommit` is false.
    #[tokio::test]
    async fn the_box_commit_veto_puts_every_file_of_a_decision_verb_on_the_line_and_records_nothing(
    ) {
        let r = batched_decision_box();
        let old = "2026-11-01-old-choice";
        let old_rel = decision_entry(&r, old, "Old choice", "", "We chose old.\n");
        let keep_rel = decision_entry(&r, "2026-11-01-keep-a", "Keep a", "", "We keep a.\n");
        committed(&r);
        git(r.path(), &["config", "codescout.boxCommit", "false"]);
        let door = FakeDoor::new(&r);

        let (out, notes) = supersede_as(
            &door,
            &rec("s1"),
            "k",
            &[old.to_string()],
            &[],
            &new_choice(),
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        let lines: Vec<&str> = out.stdout.lines().collect();
        assert_eq!(lines.len(), 2, "{out:?}");
        let new_rel = format!("docs/boxes/k/k/{}.md", lines[0]);
        assert_eq!(
            lines[1],
            format!(
                "git add -- {new_rel} {old_rel} && git commit -m 'docs(trackers): k: supersede {}' -- {new_rel} {old_rel}",
                lines[0]
            ),
            "every file the verb wrote is on the line"
        );
        // As `now` under the veto: the commit line is the whole answer, and stderr stays silent.
        assert_eq!(notes, "");

        let (out, notes) = reaffirm_as(&door, &rec("s1"), "k", "keep-a", &[], None, false).await;
        assert!(
            out.stdout.contains(&format!(
                "git commit -m 'docs(trackers): k: reaffirm 2026-11-01-keep-a' -- {keep_rel}"
            )),
            "{out:?}"
        );
        assert_eq!(notes, "");
        assert!(!door.root().join(batch::BATCH_DIR).exists(), "no record");
    }

    // mutation: a decision in a box that is not batched is recorded with the batched box's files.
    #[tokio::test]
    async fn a_supersede_records_the_files_of_a_batched_box_and_prints_the_line_for_the_rest() {
        let r = batched_decision_box();
        r.write(
            "docs/boxes/j/j/readme.md",
            "---\ntitle: J\nlifetime: ledger\nentry_kinds: [decision]\nstatuses: {open: open, superseded: terminal}\ninitial_status: open\n---\nThe readme body.\n",
        );
        let old = "2026-11-01-j-old";
        let old_rel = format!("docs/boxes/j/j/{old}.md");
        r.write(
            &old_rel,
            "---\nentry_kind: decision\ntitle: J old\nstatus: open\nstatus_since: 2026-11-01\ncreated: 2026-11-01\n---\nWe chose j.\n",
        );
        committed(&r);
        let door = FakeDoor::new(&r);

        let (out, notes) = supersede_as(
            &door,
            &rec("s1"),
            "k",
            &[old.to_string()],
            &[],
            &new_choice(),
            false,
        )
        .await;

        assert_eq!(out.code, 0, "{out:?} {notes}");
        let lines: Vec<&str> = out.stdout.lines().collect();
        assert_eq!(lines.len(), 3, "{out:?}");
        let new_rel = format!("docs/boxes/k/k/{}.md", lines[0]);
        let recs = records(&door);
        assert_eq!(recs.len(), 1, "only the batched box's file: {recs:?}");
        assert_eq!(recs[0].path, new_rel);
        assert_eq!(
            lines[1],
            format!(
                "git add -- {old_rel} && git commit -m 'docs(trackers): k: supersede {}' -- {old_rel}",
                lines[0]
            ),
            "the file of the box that is not batched stays on the line"
        );
        assert_eq!(
            lines[2],
            format!("recorded for `codescout box flush`: {new_rel}"),
            "the batched file recorded for flush is named alongside the commit line"
        );
        // Nothing went wrong, so stderr is silent: a box that is not batched is no failure to say.
        assert_eq!(notes, "");
    }

    // mutation: `land_decision` records every group under one box's key (or plan), so a decision
    // closed in a second batched box is filed under the box that took the new decision.
    #[tokio::test]
    async fn a_supersede_across_two_batched_boxes_records_each_file_under_its_own_box() {
        let r = batched_decision_box();
        r.write(
            "docs/boxes/j/j/readme.md",
            "---\ntitle: J\nlifetime: ledger\nentry_kinds: [decision]\nstatuses: {open: open, superseded: terminal}\ninitial_status: open\ncommit: batched\n---\nThe readme body.\n",
        );
        let old = "2026-11-01-j-old";
        let old_rel = format!("docs/boxes/j/j/{old}.md");
        r.write(
            &old_rel,
            "---\nentry_kind: decision\ntitle: J old\nstatus: open\nstatus_since: 2026-11-01\ncreated: 2026-11-01\n---\nWe chose j.\n",
        );
        committed(&r);
        let before = head_blob_of(&r, &old_rel);
        let door = FakeDoor::new(&r);

        let (out, notes) = supersede_as(
            &door,
            &rec("s1"),
            "k",
            &[old.to_string()],
            &[],
            &new_choice(),
            false,
        )
        .await;

        assert_eq!(out.code, 0, "{out:?} {notes}");
        let lines: Vec<&str> = out.stdout.lines().collect();
        assert_eq!(lines.len(), 2, "{out:?}");
        assert_eq!(lines[1], PENDING, "both files are recorded: no commit line");
        assert_eq!(notes, "");
        let new_rel = format!("docs/boxes/k/k/{}.md", lines[0]);
        let recs = records(&door);
        assert_eq!(recs.len(), 2, "one record for each file written: {recs:?}");
        let created = record_of(&recs, &new_rel);
        assert_eq!(created.box_key, "k", "the new decision is in the box `k`");
        assert_eq!(created.pre, Blob::Absent);
        let closed = record_of(&recs, &old_rel);
        assert_eq!(closed.box_key, "j", "the closed decision is in the box `j`");
        assert_eq!(closed.pre, before);
        assert_eq!(closed.post, blob(&r, &old_rel));
        assert_ne!(closed.pre, closed.post);
    }

    // mutation: the closed decision's box is keyed by the bare name of its collection even when two
    // boxes hold a collection of that name; `Reach::of` cannot load the bare name, finds no batched
    // plan, and leaves the file on the commit line unrecorded.
    #[tokio::test]
    async fn a_supersede_of_a_batched_old_whose_collection_name_two_boxes_share_records_it() {
        let r = decision_box();
        let readme = |title: &str, extra: &str| {
            format!(
                "---\ntitle: {title}\nlifetime: ledger\nentry_kinds: [decision]\nstatuses: {{open: open, superseded: terminal}}\ninitial_status: open\n{extra}---\nThe readme body.\n"
            )
        };
        r.write(
            "docs/boxes/j/c/readme.md",
            &readme("J", "commit: batched\n"),
        );
        r.write("docs/boxes/m/c/readme.md", &readme("M", ""));
        let old = "2026-11-01-old-shared-name";
        let old_rel = format!("docs/boxes/j/c/{old}.md");
        r.write(
            &old_rel,
            "---\nentry_kind: decision\nstatus: open\ntitle: Old shared name\ncreated: 2026-11-01\nstatus_since: 2026-11-01\n---\nOld choice.\n",
        );
        committed(&r);
        let door = FakeDoor::new(&r);

        let (out, notes) = supersede_as(
            &door,
            &rec("s1"),
            "k",
            &[old.to_string()],
            &[],
            &new_choice(),
            false,
        )
        .await;

        assert_eq!(out.code, 0, "{out:?} {notes}");
        let lines: Vec<&str> = out.stdout.lines().collect();
        assert_eq!(lines.len(), 3, "{out:?}");
        let new_rel = format!("docs/boxes/k/k/{}.md", lines[0]);
        assert!(
            lines[1].contains(&new_rel) && !lines[1].contains(&old_rel),
            "the commit line names only the unbatched new file: {out:?}"
        );
        assert_eq!(
            lines[2],
            format!("recorded for `codescout box flush`: {old_rel}")
        );
        let recs = records(&door);
        let closed = record_of(&recs, &old_rel);
        assert_eq!(
            closed.box_key, "j/c",
            "a name two boxes share is recorded by its full address"
        );
        assert_eq!(closed.verb, "supersede");
    }

    // mutation: a closed decision that cannot be read before the write is recorded anyway, or goes
    // unsaid on stderr, or is left off the commit line.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_batched_supersede_of_an_old_that_is_a_symbolic_link_says_so_and_keeps_it_on_the_line(
    ) {
        let r = batched_decision_box();
        let old = "2026-11-01-old-choice";
        let old_rel = decision_entry(&r, old, "Old choice", "", "We chose old.\n");
        // The old decision is a link to a file that holds it: `blob_of` refuses to read it.
        let target = "src/old-choice-target.md";
        r.write(
            target,
            &std::fs::read_to_string(r.path().join(&old_rel)).unwrap(),
        );
        std::fs::remove_file(r.path().join(&old_rel)).unwrap();
        std::os::unix::fs::symlink(r.path().join(target), r.path().join(&old_rel)).unwrap();
        committed(&r);
        let door = FakeDoor::new(&r);

        let (out, notes) = supersede_as(
            &door,
            &rec("s1"),
            "k",
            &[old.to_string()],
            &[],
            &new_choice(),
            false,
        )
        .await;

        assert_eq!(out.code, 0, "{out:?} {notes}");
        let lines: Vec<&str> = out.stdout.lines().collect();
        assert_eq!(lines.len(), 3, "{out:?}");
        let new_rel = format!("docs/boxes/k/k/{}.md", lines[0]);
        let recs = records(&door);
        assert_eq!(recs.len(), 1, "only the new decision is recorded: {recs:?}");
        assert_eq!(recs[0].path, new_rel);
        assert_eq!(
            lines[1],
            format!(
                "git add -- {old_rel} && git commit -m 'docs(trackers): k: supersede {}' -- {old_rel}",
                lines[0]
            ),
            "the link stays on the commit line"
        );
        assert_eq!(
            lines[2],
            format!("recorded for `codescout box flush`: {new_rel}"),
            "the new batched decision names its flush line"
        );
        assert!(
            notes.starts_with("not recorded: ") && notes.contains("is a symbolic link"),
            "{notes}"
        );
    }

    /// The file name of the one entry of the box `k` whose name ends with `-new-choice.md`.
    fn new_choice_file(r: &Repo) -> String {
        let names: Vec<String> = files_of_box_k(r)
            .into_iter()
            .filter(|n| n.ends_with("-new-choice.md"))
            .collect();
        assert_eq!(names.len(), 1, "{names:?}");
        names[0].clone()
    }

    // mutation: `supersede_through` returns its refusal before it records what `box_supersede` wrote.
    #[tokio::test]
    async fn a_batched_supersede_that_fails_on_the_second_old_records_what_it_wrote() {
        let r = batched_decision_box();
        let (a, b) = ("2026-11-01-old-a", "2026-11-01-old-b");
        let a_rel = decision_entry(&r, a, "Old a", "", "We chose a.\n");
        let b_rel = decision_entry(&r, b, "Old b", "", "We chose b.\n");
        committed(&r);
        let a_before = head_blob_of(&r, &a_rel);
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let door = FakeDoor::failing_update_of(&r, &b_rel);

        let (out, notes) = supersede_as(
            &door,
            &rec("s1"),
            "k",
            &[a.to_string(), b.to_string()],
            &[],
            &new_choice(),
            false,
        )
        .await;

        assert_eq!(out.code, 1, "{out:?} {notes}");
        assert!(
            out.stdout.starts_with("NOT DONE — the new entry "),
            "{out:?}"
        );
        assert!(
            !out.stdout.contains("git add"),
            "recorded files need no commit line: {out:?}"
        );
        let new_rel = format!("docs/boxes/k/k/{}", new_choice_file(&r));
        let recs = records(&door);
        assert_eq!(
            recs.len(),
            2,
            "the new decision and the first old one: {recs:?}"
        );
        let created = record_of(&recs, &new_rel);
        assert_eq!(created.pre, Blob::Absent);
        assert_eq!(created.post, blob(&r, &new_rel));
        let closed = record_of(&recs, &a_rel);
        assert_eq!(closed.pre, a_before);
        assert_eq!(closed.post, blob(&r, &a_rel));
        assert_ne!(closed.pre, closed.post);
        assert!(
            recs.iter().all(|x| x.path != b_rel),
            "the old that was not closed has no record: {recs:?}"
        );
        assert!(
            out.stdout.contains(&format!(
                "written and recorded for `codescout box flush`: {new_rel}, {a_rel}\n"
            )),
            "the refusal names the files that are recorded: {out:?}"
        );
        assert_eq!(git(r.path(), &["rev-parse", "HEAD"]), head, "no commit");
    }

    // mutation: the refusal of a failed `supersede` leaves the written files off the commit line.
    #[tokio::test]
    async fn a_supersede_that_fails_after_its_first_write_prints_the_line_for_the_files_it_wrote() {
        let r = decision_box();
        let (a, b) = ("2026-11-01-old-a", "2026-11-01-old-b");
        let a_rel = decision_entry(&r, a, "Old a", "", "We chose a.\n");
        let b_rel = decision_entry(&r, b, "Old b", "", "We chose b.\n");
        committed(&r);
        let door = FakeDoor::failing_update_of(&r, &b_rel);

        let out = supersede_with(
            &door,
            "k",
            &[a.to_string(), b.to_string()],
            &[],
            &new_choice(),
            false,
        )
        .await;

        assert_eq!(out.code, 1, "{out:?}");
        assert!(
            out.stdout.starts_with("NOT DONE — the new entry "),
            "{out:?}"
        );
        let new_file = new_choice_file(&r);
        let new_rel = format!("docs/boxes/k/k/{new_file}");
        let new_key = new_file.trim_end_matches(".md");
        let line = format!(
            "git add -- {new_rel} {a_rel} && git commit -m 'docs(trackers): k: supersede {new_key}' -- {new_rel} {a_rel}"
        );
        assert!(
            out.stdout.contains(&line),
            "the line names the new decision and the old one that was closed, and no other: {out:?}"
        );
        assert!(
            !out.stdout.contains(&b_rel),
            "the old one that was not closed is not on the line: {out:?}"
        );
        assert!(
            out.stdout
                .contains("codescout box k close 2026-11-01-old-b superseded"),
            "the repair command stays in the refusal: {out:?}"
        );
        assert!(
            !out.stdout.contains("written and recorded"),
            "a box that is not batched records nothing: {out:?}"
        );
    }

    // mutation: the failure path lands only what the door call returned Ok for, so a file the door
    // wrote and then refused is on no record.
    #[tokio::test]
    async fn a_batched_supersede_whose_second_old_is_written_and_then_refused_records_that_old_too()
    {
        let r = batched_decision_box();
        let (a, b) = ("2026-11-01-old-a", "2026-11-01-old-b");
        let a_rel = decision_entry(&r, a, "Old a", "", "We chose a.\n");
        let b_rel = decision_entry(&r, b, "Old b", "", "We chose b.\n");
        committed(&r);
        let a_before = head_blob_of(&r, &a_rel);
        let b_before = head_blob_of(&r, &b_rel);
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let door = FakeDoor::failing_after_update_of(&r, &b_rel);

        let (out, notes) = supersede_as(
            &door,
            &rec("s1"),
            "k",
            &[a.to_string(), b.to_string()],
            &[],
            &new_choice(),
            false,
        )
        .await;

        assert_eq!(out.code, 1, "{out:?} {notes}");
        assert!(
            out.stdout.starts_with("NOT DONE — the new entry "),
            "{out:?}"
        );
        assert!(
            !out.stdout.contains("git add"),
            "recorded files need no commit line: {out:?}"
        );
        let new_rel = format!("docs/boxes/k/k/{}", new_choice_file(&r));
        let recs = records(&door);
        assert_eq!(recs.len(), 3, "the new decision and both olds: {recs:?}");
        let created = record_of(&recs, &new_rel);
        assert_eq!(created.pre, Blob::Absent);
        assert_eq!(created.post, blob(&r, &new_rel));
        let first = record_of(&recs, &a_rel);
        assert_eq!(first.pre, a_before);
        assert_eq!(first.post, blob(&r, &a_rel));
        let second = record_of(&recs, &b_rel);
        assert_eq!(second.pre, b_before, "the pre-image is HEAD's");
        assert_eq!(second.post, blob(&r, &b_rel));
        assert_ne!(second.pre, second.post, "the door wrote the file");
        assert!(
            out.stdout.contains(&format!(
                "written and recorded for `codescout box flush`: {new_rel}, {a_rel}, {b_rel}\n"
            )),
            "the refusal names the files that are recorded: {out:?}"
        );
        assert_eq!(git(r.path(), &["rev-parse", "HEAD"]), head, "no commit");
    }

    // mutation: the failure path lands only what the door call returned Ok for, so a file the door
    // wrote and then refused is on no commit line.
    #[tokio::test]
    async fn a_supersede_whose_second_old_is_written_and_then_refused_prints_the_line_for_that_old_too(
    ) {
        let r = decision_box();
        let (a, b) = ("2026-11-01-old-a", "2026-11-01-old-b");
        let a_rel = decision_entry(&r, a, "Old a", "", "We chose a.\n");
        let b_rel = decision_entry(&r, b, "Old b", "", "We chose b.\n");
        committed(&r);
        let door = FakeDoor::failing_after_update_of(&r, &b_rel);

        let out = supersede_with(
            &door,
            "k",
            &[a.to_string(), b.to_string()],
            &[],
            &new_choice(),
            false,
        )
        .await;

        assert_eq!(out.code, 1, "{out:?}");
        let new_file = new_choice_file(&r);
        let new_rel = format!("docs/boxes/k/k/{new_file}");
        let new_key = new_file.trim_end_matches(".md");
        let line = format!(
            "written and not committed: git add -- {new_rel} {a_rel} {b_rel} && git commit -m 'docs(trackers): k: supersede {new_key}' -- {new_rel} {a_rel} {b_rel}"
        );
        assert!(
            out.stdout.contains(&line),
            "the line names the new decision and both olds: {out:?}"
        );
        assert!(
            !out.stdout.contains("written and recorded"),
            "a box that is not batched records nothing: {out:?}"
        );
    }

    // mutation: the refusal of a failed `supersede` under `--json` carries no commit line.
    #[tokio::test]
    async fn a_supersede_that_fails_after_its_first_write_says_so_under_json_too() {
        let r = decision_box();
        let (a, b) = ("2026-11-01-old-a", "2026-11-01-old-b");
        decision_entry(&r, a, "Old a", "", "We chose a.\n");
        let b_rel = decision_entry(&r, b, "Old b", "", "We chose b.\n");
        committed(&r);
        let door = FakeDoor::failing_update_of(&r, &b_rel);

        let out = supersede_with(
            &door,
            "k",
            &[a.to_string(), b.to_string()],
            &[],
            &new_choice(),
            true,
        )
        .await;

        assert_eq!(out.code, 1, "{out:?}");
        let v: Value = serde_json::from_str(&out.stdout).expect("one JSON object");
        assert_eq!(v["done"], false, "{v}");
        assert!(v["not_done"].is_string(), "{v}");
        assert!(
            v["hint"]
                .as_str()
                .is_some_and(|h| h.contains("written and not committed: git add -- ")),
            "{v}"
        );
    }

    // mutation: the refusal under `--json` keeps the written files inside the hint string only.
    #[tokio::test]
    async fn a_json_refusal_of_a_supersede_that_wrote_in_a_box_that_is_not_batched_lists_the_files_and_the_line(
    ) {
        let r = decision_box();
        let (a, b) = ("2026-11-01-old-a", "2026-11-01-old-b");
        let a_rel = decision_entry(&r, a, "Old a", "", "We chose a.\n");
        let b_rel = decision_entry(&r, b, "Old b", "", "We chose b.\n");
        committed(&r);
        let door = FakeDoor::failing_after_update_of(&r, &b_rel);

        let out = supersede_with(
            &door,
            "k",
            &[a.to_string(), b.to_string()],
            &[],
            &new_choice(),
            true,
        )
        .await;

        assert_eq!(out.code, 1, "{out:?}");
        let v: Value = serde_json::from_str(&out.stdout).expect("one JSON object");
        let new_file = new_choice_file(&r);
        let new_rel = format!("docs/boxes/k/k/{new_file}");
        let new_key = new_file.trim_end_matches(".md");
        assert_eq!(v["written"], json!([new_rel, a_rel, b_rel]), "{v}");
        assert_eq!(v["recorded"], json!([]), "{v}");
        let line = format!(
            "git add -- {new_rel} {a_rel} {b_rel} && git commit -m 'docs(trackers): k: supersede {new_key}' -- {new_rel} {a_rel} {b_rel}"
        );
        assert_eq!(v["commit"], json!(line), "{v}");
        assert!(
            v.get("commit_not_printed").is_none(),
            "a line that is printed has no reason: {v}"
        );
        assert!(
            v["hint"]
                .as_str()
                .is_some_and(|h| h.contains(&format!("written and not committed: {line}"))),
            "the hint says the same: {v}"
        );
    }

    // mutation: the refusal under `--json` lists no recorded file, or lists every written file as
    // left.
    #[tokio::test]
    async fn a_json_refusal_of_a_supersede_that_wrote_in_a_batched_box_lists_the_recorded_files() {
        let r = batched_decision_box();
        let (a, b) = ("2026-11-01-old-a", "2026-11-01-old-b");
        let a_rel = decision_entry(&r, a, "Old a", "", "We chose a.\n");
        let b_rel = decision_entry(&r, b, "Old b", "", "We chose b.\n");
        committed(&r);
        let door = FakeDoor::failing_after_update_of(&r, &b_rel);

        let (out, notes) = supersede_as(
            &door,
            &rec("s1"),
            "k",
            &[a.to_string(), b.to_string()],
            &[],
            &new_choice(),
            true,
        )
        .await;

        assert_eq!(out.code, 1, "{out:?} {notes}");
        let v: Value = serde_json::from_str(&out.stdout).expect("one JSON object");
        let new_rel = format!("docs/boxes/k/k/{}", new_choice_file(&r));
        assert_eq!(v["written"], json!([new_rel, a_rel, b_rel]), "{v}");
        assert_eq!(v["recorded"], v["written"], "every file is recorded: {v}");
        assert!(
            v.get("commit").is_none() && v.get("commit_not_printed").is_none(),
            "no file is left, so there is no commit line to name: {v}"
        );
    }

    // mutation: the reason that there is no commit line is only in the hint, or `commit` is left out
    // when the line cannot be printed.
    #[test]
    fn a_json_refusal_with_files_left_and_no_commit_line_says_why_and_a_refusal_without_writes_has_neither(
    ) {
        let r = Refusal::new("the catalog refused");
        let out = refused_after_writes(
            true,
            "k\nx",
            "supersede",
            "new-key",
            &["d/a.md", "d/b.md"],
            &["d/b.md".to_string()],
            r.clone(),
            &no_guard(),
        );
        let v: Value = serde_json::from_str(&out.stdout).expect("one JSON object");
        assert_eq!(v["written"], json!(["d/a.md", "d/b.md"]), "{v}");
        assert_eq!(v["recorded"], json!(["d/a.md"]), "{v}");
        assert!(v["commit"].is_null(), "{v}");
        assert!(
            v["commit_not_printed"]
                .as_str()
                .is_some_and(|why| why.contains("line break")),
            "{v}"
        );

        let out = refused_after_writes(true, "k", "supersede", "", &[], &[], r, &no_guard());
        let v: Value = serde_json::from_str(&out.stdout).expect("one JSON object");
        let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
        assert_eq!(
            keys,
            ["done", "not_done"],
            "the shape of a plain refusal: {v}"
        );
    }

    /// A door whose `set_anchors` rewrites the `anchors` block of the file, as the real one does, and
    /// which passes everything else to `inner`.
    struct RehashingDoor {
        inner: FakeDoor,
    }

    #[async_trait::async_trait]
    impl DocDoor for RehashingDoor {
        async fn call(&self, input: Value) -> Result<Value> {
            self.inner.call(input).await
        }

        fn root(&self) -> &Path {
            self.inner.root()
        }

        async fn set_anchors(&self, id: &str, anchors: &[Anchor]) -> Result<Value> {
            // `add` names its new entry by the id of the create answer, which this fake does not
            // index: then the file is the one entry of the box `k`.
            let path = self.inner.file_of(id).unwrap_or_else(|| {
                let dir = self.inner.root().join("docs/boxes/k/k");
                let entries: Vec<PathBuf> = std::fs::read_dir(dir)
                    .unwrap()
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| !p.ends_with("readme.md"))
                    .collect();
                assert_eq!(entries.len(), 1, "one entry file: {entries:?}");
                entries[0].clone()
            });
            let text = std::fs::read_to_string(&path).unwrap();
            let (head, body) = FakeDoor::split(&text);
            let mut lines: Vec<String> = head
                .lines()
                .filter(|l| !l.starts_with("anchors:") && !l.starts_with("- \""))
                .map(str::to_string)
                .collect();
            lines.pop(); // the closing fence
            lines.push("anchors:".to_string());
            lines.extend(anchors.iter().map(|a| format!("- \"{}\"", a.render())));
            lines.push("---".to_string());
            std::fs::write(&path, format!("{}\n{body}", lines.join("\n"))).unwrap();
            Ok(json!({"id": id, "rel_path": "x", "anchors": anchors.len()}))
        }
    }

    // mutation: `reaffirm_through` returns its refusal before it records the anchor write, so the repeat
    // reads its pre-image after that write and `flush` finds a chain that does not start at HEAD.
    #[tokio::test]
    async fn a_batched_reaffirm_that_fails_after_its_anchor_write_records_it_and_the_repeat_chains()
    {
        let r = batched_decision_box();
        let rel = decision_entry(
            &r,
            "2026-11-01-keep-a",
            "Keep a",
            &a_rs_anchor(),
            "We keep a.\n",
        );
        committed(&r);
        // `src/a.rs` changes, so the stored anchor no longer matches what `HEAD` holds.
        r.write("src/a.rs", "pub fn a() { 1 }\n");
        committed(&r);
        let before = head_blob_of(&r, &rel);
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let failing = RehashingDoor {
            inner: FakeDoor::failing_update_of(&r, &rel),
        };
        let mut notes = Vec::new();

        let out = reaffirm_through(
            &failing,
            "k",
            "keep-a",
            &[],
            None,
            false,
            &rec("s1"),
            &mut notes,
        )
        .await;

        assert_eq!(out.code, 1, "{out:?}");
        assert!(
            out.stdout
                .starts_with("NOT DONE — the anchors of `2026-11-01-keep-a` are re-hashed"),
            "{out:?}"
        );
        assert!(!out.stdout.contains("git add"), "{out:?}");
        let recs = records(&failing.inner);
        assert_eq!(recs.len(), 1, "the anchor write is recorded: {recs:?}");
        assert_eq!(recs[0].pre, before, "the pre-image is HEAD's");
        assert_eq!(recs[0].post, blob(&r, &rel));
        assert_ne!(
            recs[0].pre, recs[0].post,
            "the anchor write changed the file"
        );

        // The repeat the hint asks for succeeds, and its record chains onto the first.
        let door = RehashingDoor {
            inner: FakeDoor::new(&r),
        };
        let out = reaffirm_through(
            &door,
            "k",
            "keep-a",
            &[],
            None,
            false,
            &rec("s1"),
            &mut notes,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        let recs = records(&door.inner);
        assert_eq!(recs.len(), 2, "{recs:?}");
        let first = recs
            .iter()
            .find(|x| x.pre == before)
            .expect("a record at HEAD");
        let second = recs
            .iter()
            .find(|x| x.pre != before)
            .expect("a repeat record");
        assert_eq!(second.pre, first.post, "the chain links pre to post");
        assert_eq!(second.post, blob(&r, &rel));
        assert_eq!(git(r.path(), &["rev-parse", "HEAD"]), head, "no commit");
    }

    // mutation: the failure path lands only what the door call returned Ok for, so a status write that
    // the door made and then refused is on no record, and the repeat reads its pre-image after it.
    #[tokio::test]
    async fn a_batched_reaffirm_whose_status_write_lands_and_is_then_refused_records_it_and_the_repeat_chains(
    ) {
        let r = batched_decision_box();
        let rel = decision_entry(&r, "2026-11-01-keep-a", "Keep a", "", "We keep a.\n");
        committed(&r);
        let before = head_blob_of(&r, &rel);
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let failing = FakeDoor::failing_after_update_of(&r, &rel);

        let (out, notes) = reaffirm_as(
            &failing,
            &rec("s1"),
            "k",
            "keep-a",
            &[],
            Some("measured again\n"),
            false,
        )
        .await;

        assert_eq!(out.code, 1, "{out:?} {notes}");
        assert!(!out.stdout.contains("git add"), "{out:?}");
        let recs = records(&failing);
        assert_eq!(recs.len(), 1, "the status write is recorded: {recs:?}");
        assert_eq!(recs[0].pre, before, "the pre-image is HEAD's");
        assert_eq!(recs[0].post, blob(&r, &rel));
        assert_ne!(recs[0].pre, recs[0].post, "the door wrote the file");

        // The repeat succeeds, and its record chains onto the first.
        let door = FakeDoor::new(&r);
        let (out, notes) = reaffirm_as(
            &door,
            &rec("s1"),
            "k",
            "keep-a",
            &[],
            Some("measured once more\n"),
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        let recs = records(&door);
        assert_eq!(recs.len(), 2, "{recs:?}");
        let first = recs
            .iter()
            .find(|x| x.pre == before)
            .expect("a record at HEAD");
        let second = recs
            .iter()
            .find(|x| x.pre != before)
            .expect("a repeat record");
        assert_eq!(second.pre, first.post, "the chain links pre to post");
        assert_eq!(second.post, blob(&r, &rel));
        assert_eq!(git(r.path(), &["rev-parse", "HEAD"]), head, "no commit");
    }

    /// A door whose `set_anchors` rewrites the file as [`RehashingDoor`] does and then refuses, as the
    /// door that fails after the file is written does.
    struct RehashThenFailDoor {
        inner: RehashingDoor,
    }

    #[async_trait::async_trait]
    impl DocDoor for RehashThenFailDoor {
        async fn call(&self, input: Value) -> Result<Value> {
            self.inner.call(input).await
        }

        fn root(&self) -> &Path {
            self.inner.root()
        }

        async fn set_anchors(&self, id: &str, anchors: &[Anchor]) -> Result<Value> {
            self.inner.set_anchors(id, anchors).await?;
            Err(RecoverableError::new(format!(
                "the anchors of {id} are written, but the door then refused"
            ))
            .into())
        }
    }

    // mutation: the failure path lands only what the door call returned Ok for, so an anchor write that
    // the door made and then refused is on no record, and the repeat reads its pre-image after it.
    #[tokio::test]
    async fn a_batched_reaffirm_whose_anchors_are_written_and_then_refused_records_the_file() {
        let r = batched_decision_box();
        let rel = decision_entry(
            &r,
            "2026-11-01-keep-a",
            "Keep a",
            &a_rs_anchor(),
            "We keep a.\n",
        );
        committed(&r);
        // `src/a.rs` changes, so the stored anchor no longer matches what `HEAD` holds.
        r.write("src/a.rs", "pub fn a() { 1 }\n");
        committed(&r);
        let before = head_blob_of(&r, &rel);
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let door = RehashThenFailDoor {
            inner: RehashingDoor {
                inner: FakeDoor::new(&r),
            },
        };
        let mut notes = Vec::new();

        let out = reaffirm_through(
            &door,
            "k",
            "keep-a",
            &[],
            None,
            false,
            &rec("s1"),
            &mut notes,
        )
        .await;

        assert_eq!(out.code, 1, "{out:?}");
        assert!(out.stdout.contains("the door then refused"), "{out:?}");
        assert!(!out.stdout.contains("git add"), "{out:?}");
        let recs = records(&door.inner.inner);
        assert_eq!(recs.len(), 1, "the anchor write is recorded: {recs:?}");
        assert_eq!(recs[0].path, rel);
        assert_eq!(recs[0].pre, before, "the pre-image is HEAD's");
        assert_eq!(recs[0].post, blob(&r, &rel));
        assert_ne!(recs[0].pre, recs[0].post, "the door wrote the file");
        assert_eq!(git(r.path(), &["rev-parse", "HEAD"]), head, "no commit");
    }

    // mutation: `changed_after_failure` tests a candidate against `written` only, so an old key that
    // is given twice is listed twice and its two records make the chain Stuck.
    #[tokio::test]
    async fn a_batched_supersede_of_one_old_given_twice_records_it_once_after_a_write_then_refusal()
    {
        let r = batched_decision_box();
        let a = "2026-11-01-old-a";
        let a_rel = decision_entry(&r, a, "Old a", "", "We chose a.\n");
        committed(&r);
        let a_before = head_blob_of(&r, &a_rel);
        let door = FakeDoor::failing_after_update_of(&r, &a_rel);

        let (out, notes) = supersede_as(
            &door,
            &rec("s1"),
            "k",
            &[a.to_string(), a.to_string()],
            &[],
            &new_choice(),
            false,
        )
        .await;

        assert_eq!(out.code, 1, "{out:?} {notes}");
        let new_rel = format!("docs/boxes/k/k/{}", new_choice_file(&r));
        let recs = records(&door);
        assert_eq!(recs.len(), 2, "the new decision and the old one: {recs:?}");
        let old = record_of(&recs, &a_rel);
        assert_eq!(old.pre, a_before);
        assert_eq!(old.post, blob(&r, &a_rel));
        assert!(
            out.stdout.contains(&format!(
                "written and recorded for `codescout box flush`: {new_rel}, {a_rel}\n"
            )),
            "the old one is named once: {out:?}"
        );
    }

    // mutation: `changed_after_failure` counts a candidate that it cannot compare as changed, so the
    // second old decision, which the door never wrote, is named as written on the refusal.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_supersede_failing_on_the_first_old_says_the_unreadable_second_one_apart() {
        let r = batched_decision_box();
        let a = "2026-11-01-old-a";
        let b = "2026-11-01-old-b";
        let a_rel = decision_entry(&r, a, "Old a", "", "We chose a.\n");
        let b_rel = decision_entry(&r, b, "Old b", "", "We chose b.\n");
        committed(&r);
        // `b` is a link to a file: its blob cannot be read, before or after the call.
        let target = r.path().join("b-target.md");
        std::fs::rename(r.path().join(&b_rel), &target).unwrap();
        std::os::unix::fs::symlink(&target, r.path().join(&b_rel)).unwrap();
        let door = FakeDoor::failing_after_update_of(&r, &a_rel);

        let (out, notes) = supersede_as(
            &door,
            &rec("s1"),
            "k",
            &[a.to_string(), b.to_string()],
            &[],
            &new_choice(),
            false,
        )
        .await;

        assert_eq!(out.code, 1, "{out:?} {notes}");
        assert!(
            notes.contains(&format!(
                "could not read {b_rel} to tell whether it changed\n"
            )),
            "{notes}"
        );
        assert!(!notes.contains(&format!("{b_rel} was not")), "{notes}");
        assert!(
            !out.stdout.contains(&b_rel),
            "the unreadable file is on no commit line: {out:?}"
        );
        assert!(out.stdout.contains(&a_rel), "{out:?}");
    }

    // mutation: `changed_after_failure` counts a candidate that it cannot compare as changed, so a
    // file that the door never reached is named on the commit line as written.
    #[test]
    fn a_candidate_that_cannot_be_compared_is_listed_unreadable_and_one_that_is_absent_is_not() {
        let r = decision_box();
        let root = std::fs::canonicalize(r.path()).unwrap();
        let k = |name: &str| ("k".to_string(), format!("docs/boxes/k/k/{name}"));
        // The pre-image could not be read.
        let unreadable = k("unreadable.md");
        r.write(&unreadable.1, "now\n");
        // The file is not a regular file now, so its blob cannot be read.
        let folder = k("folder");
        std::fs::create_dir_all(root.join(&folder.1)).unwrap();
        // The file did not exist and does not now.
        let absent = k("absent.md");
        // The file holds what it held.
        let same = k("same.md");
        r.write(&same.1, "same\n");
        let pre = BTreeMap::from([
            (unreadable.1.clone(), Err("cannot read it".to_string())),
            (folder.1.clone(), Ok(Blob::Absent)),
            (absent.1.clone(), Ok(Blob::Absent)),
            (same.1.clone(), Ok(batch::blob_of(&root, &same.1).unwrap())),
        ]);
        let reach = Reach {
            plans: BTreeMap::new(),
            pre,
        };
        let candidates = vec![
            same.clone(),
            unreadable.clone(),
            absent.clone(),
            folder.clone(),
        ];

        let touched = changed_after_failure(&root, &reach, &Written::default(), &candidates);

        assert_eq!(touched.changed, Vec::<(String, String)>::new());
        assert_eq!(touched.unreadable, vec![unreadable, folder]);
    }

    #[tokio::test]
    async fn reaffirm_of_an_archived_decision_is_refused_and_names_supersede() {
        let r = decision_box();
        r.write(
            "docs/boxes/k/k/2026-09-01-gone.md",
            "---\nentry_kind: decision\ntitle: Gone\nstatus: open\nstatus_since: 2026-09-01\ncreated: 2026-09-01\narchived: 2026-09-02\n---\nWe kept it.\n",
        );
        committed(&r);
        let door = FakeDoor::new(&r);

        let out = reaffirm_with(&door, "k", "2026-09-01-gone", &[], None, false).await;

        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout
                .starts_with("NOT DONE — the entry 2026-09-01-gone is archived"),
            "{out:?}"
        );
        assert!(
            out.stdout
                .contains("codescout box k supersede 2026-09-01-gone --title"),
            "the refusal names the verb that reaches an archived decision: {out:?}"
        );
        // Under --json the hint travels in its own field.
        let out = reaffirm_with(&door, "k", "2026-09-01-gone", &[], None, true).await;
        let v: serde_json::Value = serde_json::from_str(&out.stdout).unwrap();
        assert!(
            v["hint"]
                .as_str()
                .is_some_and(|h| h.contains("supersede 2026-09-01-gone --title")),
            "{v}"
        );
        assert_eq!(files_of_box_k(&r), vec!["2026-09-01-gone.md", "readme.md"]);
    }

    // mutation: name `supersede` for an archived entry of a decision alone.
    #[tokio::test]
    async fn reaffirm_of_an_archived_memory_names_supersede() {
        let r = decision_box();
        r.write(
            "docs/boxes/k/k/readme.md",
            "---\ntitle: K\nlifetime: ledger\nentry_kinds: [memory]\nanchored_kinds: [memory]\njudged_kinds: [memory]\nstatuses: {open: open, superseded: terminal}\ninitial_status: open\n---\nThe readme body.\n",
        );
        r.write(
            "docs/boxes/k/k/old-fact.md",
            "---\nentry_kind: memory\ntitle: Old fact\nstatus: open\nstatus_since: 2026-09-01\ncreated: 2026-09-01\narchived: 2026-09-02\n---\nIt held.\n",
        );
        committed(&r);
        let door = FakeDoor::new(&r);

        let out = reaffirm_with(&door, "k", "old-fact", &[], None, false).await;

        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout
                .contains("codescout box k supersede old-fact --title"),
            "{out:?}"
        );
    }

    // mutation: name `supersede` for an archived entry of every kind (this box judges decisions
    // alone, so `supersede` refuses its laws).
    #[tokio::test]
    async fn reaffirm_of_an_archived_law_names_add_of_its_kind_and_not_supersede() {
        let r = decision_box();
        r.write(
            "docs/boxes/k/k/readme.md",
            "---\ntitle: K\nlifetime: ledger\nentry_kinds: [decision, law]\nanchored_kinds: [law]\nstatuses: {open: open, done: terminal, superseded: terminal}\ninitial_status: open\n---\nThe readme body.\n",
        );
        r.write(
            "docs/boxes/k/k/2026-09-01-old-law.md",
            "---\nentry_kind: law\ntitle: Old law\nstatus: open\nstatus_since: 2026-09-01\ncreated: 2026-09-01\narchived: 2026-09-02\n---\nIt held.\n",
        );
        committed(&r);
        let door = FakeDoor::new(&r);

        let out = reaffirm_with(&door, "k", "2026-09-01-old-law", &[], None, false).await;

        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.contains("codescout box k add --kind law"),
            "the refusal names the verb that files a law again: {out:?}"
        );
        assert!(!out.stdout.contains("supersede"), "{out:?}");
    }

    // mutation: take the decision branch of the left-force hint for every kind.
    #[tokio::test]
    async fn reaffirm_of_a_dropped_law_names_add_of_its_kind_and_writes_nothing() {
        let r = decision_box();
        r.write(
            "docs/boxes/k/k/readme.md",
            "---\ntitle: K\nlifetime: ledger\nentry_kinds: [decision, law]\nanchored_kinds: [law]\nstatuses: {open: open, dropped: terminal, superseded: terminal}\ninitial_status: open\n---\nThe readme body.\n",
        );
        r.write(
            "docs/boxes/k/k/2026-09-01-dead-law.md",
            "---\nentry_kind: law\ntitle: Dead law\nstatus: dropped\nstatus_since: 2026-09-02\ncreated: 2026-09-01\n---\nIt held.\n",
        );
        committed(&r);
        let door = FakeDoor::new(&r);

        let out = reaffirm_with(&door, "k", "2026-09-01-dead-law", &[], None, false).await;

        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains("has left force"), "{out:?}");
        assert!(
            out.stdout.contains("codescout box k add --kind law"),
            "{out:?}"
        );
        assert!(!out.stdout.contains("supersede"), "{out:?}");
        assert_eq!(
            files_of_box_k(&r),
            vec!["2026-09-01-dead-law.md", "readme.md"]
        );
    }

    #[test]
    fn the_commit_line_names_every_path_it_is_given_and_quotes_each() {
        assert_eq!(
            commit_line("k", "supersede", "new", &["a/new.md", "b/old one.md"]).unwrap(),
            "git add -- a/new.md 'b/old one.md' && git commit -m 'docs(trackers): k: supersede new' -- a/new.md 'b/old one.md'"
        );
        // Run it: the commit holds both files and not the file a peer had staged.
        let r = Repo::new();
        committed_empty(&r);
        r.write("a/new.md", "n\n");
        r.write("b/old one.md", "o\n");
        r.write("unrelated.txt", "peer\n");
        git(r.path(), &["add", "unrelated.txt"]);
        let line = commit_line("k", "supersede", "new", &["a/new.md", "b/old one.md"]).unwrap();
        let out = sh(r.path(), &line);
        assert!(
            out.status.success(),
            "{line}\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            git(r.path(), &["show", "--name-only", "--format=", "HEAD"]),
            "a/new.md\nb/old one.md"
        );
        assert_eq!(
            git(r.path(), &["diff", "--cached", "--name-only"]),
            "unrelated.txt"
        );
        // One path that cannot be carried gives no line at all.
        assert!(commit_line("k", "supersede", "new", &["a/new.md", "b/o\nld.md"]).is_err());
    }

    #[tokio::test]
    async fn reaffirm_reaches_a_decision_whose_anchors_list_does_not_read_so_that_anchor_repairs_it(
    ) {
        let r = decision_box();
        let corrupt = "anchors: [\"not an anchor\"]\n";
        let rel = decision_entry(&r, "2026-11-01-keep-a", "Keep a", corrupt, "We keep a.\n");
        committed(&r);
        let door = FakeDoor::new(&r);
        let before = file_text(&r, &rel);

        // `resolve` does not know the file (it does not parse as an entry), and no `--anchor` has
        // nothing to re-hash: the refusal names the repair, and nothing is written.
        let out = reaffirm_with(&door, "k", "keep-a", &[], None, false).await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout
                .starts_with("NOT DONE — the `anchors` list of `2026-11-01-keep-a` does not read")
                && out
                    .stdout
                    .contains("codescout box k reaffirm 2026-11-01-keep-a --anchor <target>"),
            "{out:?}"
        );
        assert_eq!(file_text(&r, &rel), before);
        assert!(door.anchors().is_empty());

        // With `--anchor` the decision is found by a fragment of its key and the list is replaced.
        let out = reaffirm_with(&door, "k", "keep-a", &["src/a.rs".to_string()], None, false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout.starts_with("2026-11-01-keep-a\ngit add -- "),
            "{out:?}"
        );
        let anchors = door.anchors();
        assert_eq!(anchors.len(), 1, "{anchors:?}");
        assert!(
            anchors[0].1[0].starts_with("src/a.rs sha256:"),
            "{anchors:?}"
        );
    }

    // mutation: `subject_rel` resolves the full stem of an unparsed file by fragment, so the pre-image
    // is read for another file than the one `locate_entry` writes.
    #[tokio::test]
    async fn reaffirm_of_a_corrupt_decision_named_by_a_fragment_that_ties_records_that_file() {
        let r = batched_decision_box();
        let corrupt = "anchors: [\"not an anchor\"]\n";
        let rel = decision_entry(
            &r,
            "2026-11-01-corrupt",
            "Corrupt",
            corrupt,
            "We keep it.\n",
        );
        decision_entry(&r, "2026-11-01-corrupt-x", "Corrupt x", "", "We keep x.\n");
        decision_entry(&r, "2026-11-02-corrupt-y", "Corrupt y", "", "We keep y.\n");
        committed(&r);
        let door = FakeDoor::new(&r);

        // "corrupt" fits both parsed decisions, so `resolve` ties and the unparsed file is the subject;
        // the full stem of that file is also a fragment of `2026-11-01-corrupt-x`.
        let (out, notes) = reaffirm_as(
            &door,
            &rec("s1"),
            "k",
            "corrupt",
            &["src/a.rs".to_string()],
            None,
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(notes, "");
        let recs = records(&door);
        assert_eq!(recs.len(), 1, "{recs:?}");
        assert_eq!(recs[0].path, rel);
    }

    // mutation: a path filter on `/archive/` in `reaffirm_subject`, `subject_rel` or `locate_entry`
    // (there is no archive folder; an entry is archived by its `archived:` line).
    #[tokio::test]
    async fn reaffirm_reaches_a_corrupt_decision_of_a_collection_named_archive_and_records_it() {
        let r = Repo::new();
        r.write("docs/boxes/archive/archive/readme.md", BATCHED_DECISIONS);
        r.write("src/a.rs", "pub fn a() {}\n");
        let rel = "docs/boxes/archive/archive/2026-11-01-keep-a.md";
        r.write(
            rel,
            "---\nentry_kind: decision\ntitle: Keep a\nstatus: open\nstatus_since: 2026-11-01\ncreated: 2026-11-01\nanchors: [\"not an anchor\"]\n---\nWe keep a.\n",
        );
        committed(&r);
        let door = FakeDoor::new(&r);

        let (out, notes) = reaffirm_as(
            &door,
            &rec("s1"),
            "archive",
            "keep-a",
            &["src/a.rs".to_string()],
            None,
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        assert_eq!(notes, "");
        let recs = records(&door);
        assert_eq!(recs.len(), 1, "{recs:?}");
        assert_eq!(recs[0].path, rel);
    }

    // mutation: a failed record of a decision verb is said without the files it covers.
    #[tokio::test]
    async fn a_failed_record_of_a_decision_verb_names_its_files_on_stderr() {
        let r = batched_decision_box();
        let old = "2026-11-01-old-choice";
        let old_rel = decision_entry(&r, old, "Old choice", "", "We chose old.\n");
        committed(&r);
        // A file where the record folder's parent should be: the record cannot be written.
        r.write(".codescout/box/state", "not a folder\n");
        let door = FakeDoor::new(&r);

        let (out, notes) = supersede_as(
            &door,
            &rec("s1"),
            "k",
            &[old.to_string()],
            &[],
            &new_choice(),
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        let lines: Vec<&str> = out.stdout.lines().collect();
        assert_eq!(lines.len(), 2, "{out:?}");
        let new_rel = format!("docs/boxes/k/k/{}.md", lines[0]);
        // The reason names the files it covers; the commit line on stdout is the only command.
        assert!(notes.starts_with("not recorded: "), "{notes}");
        assert!(
            notes.contains(&new_rel) && notes.contains(&old_rel),
            "{notes}"
        );
        assert!(!notes.contains("commit by hand"), "{notes}");
        assert!(
            lines[1].contains(&new_rel) && lines[1].contains(&old_rel),
            "{out:?}"
        );
    }

    // ---- box writes from a linked worktree (E6a-R7) -----------------------------------------------

    const PICK_A: &str = "docs/boxes/k/k/2026-11-01-pick-a.md";
    const PICK_B: &str = "docs/boxes/k/k/2026-11-01-pick-b.md";

    /// `now`, `edit` or `close` through `door` with `args` and `stdin`, as [`rewrite_run`] runs it
    /// after the context is open.
    async fn rewrite_on(
        door: &dyn DocDoor,
        verb: RewriteVerb,
        args: &[&str],
        stdin: &str,
    ) -> Outcome {
        rewrite_for(door, &Recorder::none(), verb, args, stdin).await
    }

    /// [`rewrite_on`] for the session of `rec`.
    async fn rewrite_for(
        door: &dyn DocDoor,
        rec: &Recorder,
        verb: RewriteVerb,
        args: &[&str],
        stdin: &str,
    ) -> Outcome {
        let mut notes = Vec::new();
        match rewrite_args(
            door.root(),
            "k",
            verb,
            &strings(args),
            &mut stdin.as_bytes(),
            &mut Vec::new(),
        ) {
            Ok(rw) => rewrite(door, "k", &rw, false, rec, &mut notes).await,
            Err(r) => refused(false, &r),
        }
    }

    /// E6a-R7: `now` in a linked worktree of an opted-in checkout changes the worktree's entry, the
    /// main checkout's files stay as they were, and a list there shows the entry.
    // mutation: add a refusal of every linked worktree before the door; or let the door name the
    // entry by the hash of the worktree's path.
    #[tokio::test]
    async fn now_in_a_linked_worktree_writes_the_worktree_entry_and_lists_it() {
        use super::super::door::worktree_testkit::{session, snapshot, LOCK_WAIT, LOCK_WAIT_TEXT};
        let s = session(None, &[(LOCK_WAIT, LOCK_WAIT_TEXT)]);
        let door = LibrarianDoor::new(&s.ctx).unwrap();
        let main_before = snapshot(&s.main);

        let out = rewrite_on(
            &door,
            RewriteVerb::Now,
            &["Lock wait", "--text", "body", "-"],
            "measuring\n",
        )
        .await;

        assert_eq!(out.code, 0, "{out:?}");
        let text = std::fs::read_to_string(s.wt.join(LOCK_WAIT)).unwrap();
        assert!(text.contains("## Now\n\nmeasuring"), "{text}");
        assert_eq!(
            snapshot(&s.main),
            main_before,
            "the main checkout is as it was"
        );
        let listed = crate::memory::intent::boxes::box_list(&door, "k")
            .await
            .unwrap();
        assert_eq!(listed["count"], json!(1), "{listed}");
        assert_eq!(
            listed["entries"][0]["path"],
            json!(crate::util::fs::to_forward_slash(&s.wt.join(LOCK_WAIT))),
            "the list names the worktree's file: {listed}"
        );
    }

    /// E6a-R7: `add` in a linked worktree files the entry in the worktree's folder, a list there
    /// shows it, and the main checkout's files stay as they were.
    #[tokio::test]
    async fn add_in_a_linked_worktree_lands_in_the_worktree_and_a_list_there_shows_it() {
        use super::super::door::worktree_testkit::{session, snapshot};
        let s = session(None, &[]);
        let door = LibrarianDoor::new(&s.ctx).unwrap();
        let main_before = snapshot(&s.main);

        let (out, notes) = add_through(
            &door,
            &[
                "--title",
                "Born here",
                "--kind",
                "finding",
                "--text",
                "body",
                "-",
            ],
            "x\n",
            false,
        )
        .await;

        assert_eq!(out.code, 0, "{out:?} {notes}");
        let key = out.stdout.trim().to_string();
        assert!(
            s.wt.join(format!("docs/boxes/k/k/{key}.md")).is_file(),
            "the entry is a file of the worktree: {out:?}"
        );
        assert_eq!(
            snapshot(&s.main),
            main_before,
            "the main checkout is as it was"
        );
        let listed = crate::memory::intent::boxes::box_list(&door, "k")
            .await
            .unwrap();
        assert_eq!(
            listed["entries"][0]["title"],
            json!("Born here"),
            "{listed}"
        );
    }

    /// E6a-R7: an unbatched `commit: new-entries` add made in a linked worktree commits on the
    /// worktree's own branch: its commit step runs git in the verb's root. The main checkout's
    /// branch does not move.
    // mutation: run the commit step in the main checkout's root.
    #[tokio::test]
    async fn an_unbatched_add_in_a_worktree_commits_on_the_worktrees_branch() {
        use super::super::door::worktree_testkit::session;
        let s = session(Some("new-entries"), &[]);
        for (k, v) in [
            ("user.name", "t"),
            ("user.email", "t@example.com"),
            ("commit.gpgsign", "false"),
        ] {
            git(&s.main, &["config", k, v]);
        }
        let hooks = s.main.join(".git/no-hooks");
        std::fs::create_dir_all(&hooks).unwrap();
        git(
            &s.main,
            &["config", "core.hooksPath", hooks.to_str().unwrap()],
        );
        let door = LibrarianDoor::new(&s.ctx).unwrap();
        let (main_head, wt_head) = (
            git(&s.main, &["rev-parse", "HEAD"]),
            git(&s.wt, &["rev-parse", "HEAD"]),
        );

        let (out, notes) = add_through(
            &door,
            &[
                "--title",
                "Born here",
                "--kind",
                "finding",
                "--text",
                "body",
                "-",
            ],
            "x\n",
            false,
        )
        .await;

        assert_eq!(out.code, 0, "{out:?} {notes}");
        let key = out.stdout.trim().to_string();
        assert_eq!(git(&s.wt, &["rev-parse", "HEAD~1"]), wt_head, "{notes}");
        assert_eq!(
            git(&s.wt, &["show", "--name-only", "--format=", "HEAD"]),
            format!("docs/boxes/k/k/{key}.md")
        );
        assert_eq!(git(&s.wt, &["branch", "--show-current"]), "feat");
        assert_eq!(
            git(&s.main, &["rev-parse", "HEAD"]),
            main_head,
            "the main checkout's branch did not move"
        );
    }

    /// A batched add in a linked worktree records in the worktree's own state
    /// folder and commits nothing: the main checkout holds no record and its files are as they were.
    // mutation: record in the main checkout's state folder, or commit the add.
    #[tokio::test]
    async fn a_batched_add_in_a_worktree_records_in_the_worktree_and_leaves_main_alone() {
        use super::super::door::worktree_testkit::{session, snapshot};
        let s = session(Some("batched"), &[]);
        let door = LibrarianDoor::new(&s.ctx).unwrap();
        let (main_before, wt_head) = (snapshot(&s.main), git(&s.wt, &["rev-parse", "HEAD"]));

        let (out, notes) = add_as(
            &door,
            &rec("sess-w"),
            &[
                "--title",
                "Born here",
                "--kind",
                "finding",
                "--text",
                "body",
                "-",
            ],
            "x\n",
            false,
        )
        .await;

        assert_eq!(out.code, 0, "{out:?} {notes}");
        let key = out.stdout.lines().next().unwrap().to_string();
        assert_eq!(out.stdout, format!("{key}\n{PENDING}\n"), "{notes}");
        let rel = format!("docs/boxes/k/k/{key}.md");
        assert!(
            s.wt.join(&rel).is_file(),
            "the entry is a file of the worktree"
        );
        let recs = records_in(&s.wt);
        assert_eq!(recs.len(), 1, "{recs:?}");
        assert_eq!(
            (
                recs[0].path.as_str(),
                recs[0].verb.as_str(),
                recs[0].session.as_str()
            ),
            (rel.as_str(), "add", "sess-w")
        );
        assert_eq!(recs[0].pre, Blob::Absent);
        assert_eq!(recs[0].post, batch::blob_read(&s.wt, &rel).unwrap());
        assert!(
            !s.main.join(batch::BATCH_DIR).exists(),
            "the main checkout holds no record"
        );
        assert_eq!(
            snapshot(&s.main),
            main_before,
            "the main checkout is as it was"
        );
        assert_eq!(
            git(&s.wt, &["rev-parse", "HEAD"]),
            wt_head,
            "nothing is committed"
        );
    }

    /// `now`, `edit` and `close` of an entry of a batched box in a linked worktree each record
    /// their write in the worktree's own state folder: the chain of blobs links, ends at the
    /// working file, and the main checkout's entry is as it was.
    // mutation: record in the main checkout's folder, or skip the record of one verb.
    #[tokio::test]
    async fn now_edit_and_close_of_a_batched_entry_in_a_worktree_record_their_writes() {
        use super::super::door::worktree_testkit::{session, snapshot, LOCK_WAIT, LOCK_WAIT_TEXT};
        let s = session(Some("batched"), &[(LOCK_WAIT, LOCK_WAIT_TEXT)]);
        let door = LibrarianDoor::new(&s.ctx).unwrap();
        let main_before = snapshot(&s.main);
        let me = rec("sess-w");

        for (verb, args, stdin) in [
            (
                RewriteVerb::Now,
                vec!["Lock wait", "--text", "body", "-"],
                "measuring\n",
            ),
            (
                RewriteVerb::Edit,
                vec!["Lock wait", "--old", "main body", "--new", "worktree body"],
                "",
            ),
            (RewriteVerb::Close, vec!["Lock wait", "done"], ""),
        ] {
            let out = rewrite_for(&door, &me, verb, &args, stdin).await;
            assert_eq!(out.code, 0, "{out:?}");
            assert!(out.stdout.contains(PENDING), "{out:?}");
        }

        let recs = records_in(&s.wt);
        assert_eq!(
            recs.iter().map(|r| r.verb.as_str()).collect::<Vec<_>>(),
            ["now", "edit", "close"],
            "{recs:?}"
        );
        assert!(
            recs.iter()
                .all(|r| r.path == LOCK_WAIT && r.session == "sess-w"),
            "{recs:?}"
        );
        assert_eq!(recs[1].pre, recs[0].post, "the chain links");
        assert_eq!(recs[2].pre, recs[1].post, "the chain links");
        assert_eq!(
            recs[2].post,
            batch::blob_read(&s.wt, LOCK_WAIT).unwrap(),
            "the chain ends at the working file"
        );
        assert!(
            !s.main.join(batch::BATCH_DIR).exists(),
            "the main checkout holds no record"
        );
        assert_eq!(
            snapshot(&s.main),
            main_before,
            "the main checkout is as it was"
        );
    }

    /// A split `add` (an `entry_cap`) in a batched box, in a linked worktree: the index entry and
    /// every child are recorded, each with the bytes that are on disk after the `**Part of:**` line
    /// went into the child, so one flush commits them all.
    // mutation: record the index entry only, or record a child before its `**Part of:**` line.
    #[tokio::test]
    async fn a_split_add_in_a_batched_box_records_the_index_and_every_child() {
        use super::super::door::worktree_testkit::{readme, session_with_readme};
        let capped = readme("k", "finding, decision", Some("batched")).replace(
            "initial_status: open\n",
            "initial_status: open\nentry_cap: 200\n",
        );
        assert!(capped.contains("entry_cap: 200"), "{capped}");
        let s = session_with_readme(&capped, &[]);
        let door = LibrarianDoor::new(&s.ctx).unwrap();
        let part = "word ".repeat(22);
        let body = format!("Intro.\n\n## Part one\n\n{part}\n\n## Part two\n\n{part}\n");
        assert!(body.len() > 200, "precondition: the body is over the cap");

        let (out, notes) = add_as(
            &door,
            &rec("sess-w"),
            &[
                "--title",
                "Two parts",
                "--kind",
                "finding",
                "--text",
                "body",
                "-",
            ],
            &body,
            false,
        )
        .await;

        assert_eq!(out.code, 0, "{out:?} {notes}");
        assert!(out.stdout.contains(PENDING), "{out:?}");
        let dir = s.wt.join("docs/boxes/k/k");
        let mut filed: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".md") && n != "readme.md")
            .map(|n| format!("docs/boxes/k/k/{n}"))
            .collect();
        filed.sort();
        assert_eq!(filed.len(), 3, "an index entry and two children: {filed:?}");
        let recs = records_in(&s.wt);
        let mut recorded: Vec<String> = recs.iter().map(|r| r.path.clone()).collect();
        recorded.sort();
        assert_eq!(recorded, filed, "every file the split wrote is recorded");
        for r in &recs {
            assert_eq!(r.pre, Blob::Absent, "{r:?}");
            assert_eq!(r.post, batch::blob_read(&s.wt, &r.path).unwrap(), "{r:?}");
        }
        let with_part_of = filed
            .iter()
            .filter(|p| {
                std::fs::read_to_string(s.wt.join(p))
                    .unwrap()
                    .contains("**Part of:**")
            })
            .count();
        assert_eq!(with_part_of, 2, "each child names its index entry");
    }

    /// E6a-R1 through the verbs: a worktree whose derived index cannot be read refuses the write that
    /// resolves a document, with the refusal of the index, and writes nothing.
    #[tokio::test]
    async fn a_broken_index_refuses_a_box_write_in_a_worktree() {
        use super::super::door::worktree_testkit::{session, snapshot, LOCK_WAIT, LOCK_WAIT_TEXT};
        let s = session(None, &[(LOCK_WAIT, LOCK_WAIT_TEXT)]);
        let door = LibrarianDoor::new(&s.ctx).unwrap();
        crate::librarian::tools::testfixture::break_derived_index(&s.wt);
        let (main_before, wt_before) = (snapshot(&s.main), snapshot(&s.wt));

        let out = rewrite_on(
            &door,
            RewriteVerb::Now,
            &["Lock wait", "--text", "body", "-"],
            "measuring\n",
        )
        .await;

        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout
                .contains(crate::librarian::tools::testfixture::BROKEN_INDEX_REFUSAL),
            "{out:?}"
        );
        assert_eq!(snapshot(&s.main), main_before);
        assert_eq!(snapshot(&s.wt), wt_before);
    }

    /// E6a-R7: `close`, `supersede`, `reaffirm`, `promote` and `end` in a linked worktree write the
    /// worktree's files and leave the main checkout's byte for byte as they were.
    #[tokio::test]
    async fn close_supersede_and_reaffirm_in_a_linked_worktree_write_the_worktree_files() {
        use super::super::door::worktree_testkit::{
            decision, session, snapshot, LOCK_WAIT, LOCK_WAIT_TEXT,
        };
        let (pick_a, pick_b) = (decision("Pick a"), decision("Pick b"));
        let s = session(
            None,
            &[
                (LOCK_WAIT, LOCK_WAIT_TEXT),
                (PICK_A, pick_a.as_str()),
                (PICK_B, pick_b.as_str()),
            ],
        );
        let door = LibrarianDoor::new(&s.ctx).unwrap();
        let main_before = snapshot(&s.main);

        let out = close_through(
            &door,
            "k",
            &strings(&["Lock wait", "done", "--text", "reason", "-"]),
            "seen\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "close: {out:?}");
        let closed = std::fs::read_to_string(s.wt.join(LOCK_WAIT)).unwrap();
        assert!(closed.contains("status: done"), "{closed}");

        let out = supersede_through(
            &door,
            "k",
            &["2026-11-01-pick-a".to_string()],
            &[],
            &Successor {
                title: "New choice".to_string(),
                body: "Because.\n".to_string(),
                fields: None,
                distinct_from: Vec::new(),
            },
            false,
            &Recorder::none(),
            &mut Vec::new(),
        )
        .await;
        assert_eq!(out.code, 0, "supersede: {out:?}");
        let new_key = out.stdout.lines().next().unwrap().to_string();
        assert!(new_key.ends_with("-new-choice"), "{out:?}");
        assert!(
            s.wt.join(format!("docs/boxes/k/k/{new_key}.md")).is_file(),
            "the successor is a file of the worktree"
        );
        let old = std::fs::read_to_string(s.wt.join(PICK_A)).unwrap();
        assert!(old.contains("status: superseded"), "{old}");

        let out = reaffirm_through(
            &door,
            "k",
            "2026-11-01-pick-b",
            &[],
            Some("measured again\n"),
            false,
            &Recorder::none(),
            &mut Vec::new(),
        )
        .await;
        assert_eq!(out.code, 0, "reaffirm: {out:?}");
        assert_ne!(std::fs::read_to_string(s.wt.join(PICK_B)).unwrap(), pick_b);

        assert_eq!(
            snapshot(&s.main),
            main_before,
            "the main checkout is as it was"
        );
    }

    #[tokio::test]
    async fn add_splices_relations_normalizes_aliases_and_enforces_closed_world_shapes() {
        let r = Repo::new();
        r.write(
            "docs/boxes/k/k/readme.md",
            "---\ntitle: K\nlifetime: ledger\nentry_kinds: [fragment, feature]\n\
             statuses: {draft: open, current: open, done: terminal}\ninitial_status: draft\n\
             relations:\n  provides:\n    to_types: [feature]\n    to_status: [current]\n    min: 1\n    max: 1\n    when_status: [current]\n---\n\
             ## Entry template\n\n**Holds:** piece summary\n",
        );
        r.write(
            "docs/boxes/k/k/feat-live.md",
            "---\nentry_kind: feature\ntitle: Live feat\nstatus: current\nstatus_since: 2026-11-20\ncreated: 2026-11-20\n---\nLive.\n",
        );
        r.write(
            "docs/boxes/k/k/feat-two.md",
            "---\nentry_kind: feature\ntitle: Second feat\nstatus: current\nstatus_since: 2026-11-20\ncreated: 2026-11-20\n---\nSecond.\n",
        );
        r.write(
            "docs/boxes/k/k/feat-draft.md",
            "---\nentry_kind: feature\ntitle: Draft feat\nstatus: draft\nstatus_since: 2026-11-20\ncreated: 2026-11-20\n---\nDraft.\n",
        );
        let door = FakeDoor::new(&r);

        // 1. Guard: unknown relation refused with FailureWitness and 0 writes.
        let (bad_rel, _) = add_through(
            &door,
            &[
                "--title",
                "Bad rel",
                "--kind",
                "fragment",
                "--rel",
                "made_up=feat-live",
            ],
            "",
            false,
        )
        .await;
        assert_eq!(bad_rel.code, 2, "{bad_rel:?}");
        assert!(
            bad_rel.stdout.contains("[ontology.unknown_relation]")
                && bad_rel.stdout.contains("remedy: codescout box"),
            "{}",
            bad_rel.stdout
        );
        assert!(door.calls().is_empty());

        // 2. Guard: missing target key refused with FailureWitness and 0 writes.
        let (missing_target, _) = add_through(
            &door,
            &[
                "--title",
                "Missing target",
                "--kind",
                "fragment",
                "--depends-on",
                "no-such-key",
            ],
            "",
            false,
        )
        .await;
        assert_eq!(missing_target.code, 2, "{missing_target:?}");
        assert!(
            missing_target
                .stdout
                .contains("[graph.broken_relation_target]")
                && missing_target.stdout.contains("remedy: codescout box"),
            "{}",
            missing_target.stdout
        );
        assert!(door.calls().is_empty());

        // 3. Guard: `when_status: [current]` requires `min: 1` `provides` -> refused without it,
        //    while `status: draft` is exempt from `when_status: [current]`.
        let (min_breach, _) = add_through(
            &door,
            &[
                "--title",
                "Needs provides",
                "--kind",
                "fragment",
                "--status",
                "current",
            ],
            "",
            false,
        )
        .await;
        assert_eq!(min_breach.code, 2, "{min_breach:?}");
        assert!(
            min_breach.stdout.contains("[shape.min_count]"),
            "{}",
            min_breach.stdout
        );
        assert!(door.calls().is_empty());

        // 4. Guard: `to_status: [current]` refuses `feat-draft`, and `max: 1` refuses 2 targets.
        let (status_breach, _) = add_through(
            &door,
            &[
                "--title",
                "Wrong target status",
                "--kind",
                "fragment",
                "--status",
                "current",
                "--rel",
                "provides=feat-draft",
            ],
            "",
            false,
        )
        .await;
        assert_eq!(status_breach.code, 2, "{status_breach:?}");
        assert!(
            status_breach.stdout.contains("[shape.target_status]"),
            "{}",
            status_breach.stdout
        );

        let (max_breach, _) = add_through(
            &door,
            &[
                "--title",
                "Too many provides",
                "--kind",
                "fragment",
                "--status",
                "current",
                "--rel",
                "provides=feat-live",
                "--rel",
                "provides",
                "feat-two",
            ],
            "",
            false,
        )
        .await;
        assert_eq!(max_breach.code, 2, "{max_breach:?}");
        assert!(
            max_breach.stdout.contains("[shape.max_count]"),
            "{}",
            max_breach.stdout
        );
        assert!(door.calls().is_empty());

        // 5. Positive: valid `--rel provides=feat-live` + alias `--waits-on feat-two` succeeds in 1
        //    create call, expands `## Entry template`, splices canonical `## Relations`, and prints
        //    one `understood:` line for the `waits_on` alias!
        let (ok, _) = add_through(
            &door,
            &[
                "--title",
                "Good fragment",
                "--kind",
                "fragment",
                "--status",
                "current",
                "--rel",
                "provides=feat-live",
                "--waits-on",
                "feat-two",
            ],
            "",
            false,
        )
        .await;
        assert_eq!(ok.code, 0, "{ok:?}");
        assert_eq!(door.calls().len(), 1, "one atomic create call");
        assert!(
            ok.stdout
                .contains("understood: waits_on: read as depends_on (**Depends on:**)"),
            "{}",
            ok.stdout
        );
        let key = ok.stdout.lines().next().unwrap();
        let written =
            std::fs::read_to_string(r.path().join(format!("docs/boxes/k/k/{key}.md"))).unwrap();
        assert!(written.contains("**Holds:** piece summary"), "{written}");
        assert!(
            written.contains(
                "## Relations\n\n**Depends on:** [[feat-two]]\n\n**Provides:** [[feat-live]]\n"
            ),
            "{written}"
        );

        // 6. `status_aliases` on `add --status <alias>` resolves before checking `when_status`,
        //    AND inverse `--blocks <target>` catches a shape breach on `<target>` at write time!
        r.write(
            "docs/boxes/k/k/readme.md",
            "---\nkind: collection\ntitle: K\nlifetime: ledger\nentry_kinds: [fragment, feature]\n\
             statuses: {draft: open, current: open, done: terminal}\n\
             status_aliases: {live_alias: current}\n\
             initial_status: draft\n\
             relations:\n  provides:\n    to_types: [feature]\n    min: 1\n    when_status: [current]\n  depends_on:\n    to_types: [feature]\n---\n\
             ## Entry template\n\n**Holds:** piece summary\n",
        );
        let door_alias = FakeDoor::new(&r);
        let (alias_min, _) = add_through(
            &door_alias,
            &[
                "--title",
                "Alias triggers when_status",
                "--kind",
                "fragment",
                "--status",
                "live_alias",
            ],
            "",
            false,
        )
        .await;
        assert_eq!(alias_min.code, 2, "{alias_min:?}");
        assert!(
            alias_min.stdout.contains("[shape.min_count]"),
            "{}",
            alias_min.stdout
        );

        // Adding a `fragment` with `--blocks feat-live` materializes `feat-live --depends_on--> new_fragment`,
        // breaching `depends_on: {to_types: [feature]}` on `feat-live`!
        let (inv_breach, _) = add_through(
            &door_alias,
            &[
                "--title",
                "Inverse shape breach",
                "--kind",
                "fragment",
                "--status",
                "draft",
                "--blocks",
                "feat-live",
            ],
            "",
            false,
        )
        .await;
        assert_eq!(inv_breach.code, 2, "{inv_breach:?}");
        assert!(
            inv_breach.stdout.contains("[shape.target_type]"),
            "{}",
            inv_breach.stdout
        );
        assert!(door_alias.calls().is_empty());
    }

    #[tokio::test]
    async fn add_relates_to_accepts_address_qualified_key_and_gives_actionable_remedy_for_invalid_targets(
    ) {
        let r = Repo::new();
        r.write(
            "docs/boxes/k/k/readme.md",
            "---\nkind: collection\ntitle: Bugs\nlifetime: ledger\nentry_kinds: [bug]\n\
             statuses: {open: open, fixed: terminal}\ninitial_status: open\n---\nBugs.\n",
        );
        r.write(
            "docs/boxes/quality/frictions/readme.md",
            "---\nkind: collection\ntitle: Frictions\nlifetime: ledger\nentry_kinds: [friction]\n\
             statuses: {inbox: open, done: terminal}\ninitial_status: inbox\n---\nFrictions.\n",
        );
        r.write(
            "docs/boxes/quality/frictions/2026-12-26-sample-friction.md",
            "---\nkind: entry\nentry_kind: friction\ntitle: Sample friction\nstatus: inbox\n\
             status_since: 2026-12-26\ncreated: 2026-12-26\n---\nFriction detail.\n",
        );
        let door = FakeDoor::new(&r);

        // 1. Valid `<box>/<collection>/<key>` on `--relates-to` succeeds, splices bare `[[key]]`,
        //    and prints an `understood:` line teaching the bare key.
        let (ok, _) = add_through(
            &door,
            &[
                "--title",
                "Linked bug",
                "--kind",
                "bug",
                "--relates-to",
                "quality/frictions/2026-12-26-sample-friction",
                "--text",
                "body",
                "-",
            ],
            "Detail.\n",
            false,
        )
        .await;
        assert_eq!(ok.code, 0, "{ok:?}");
        assert!(
            ok.stdout.contains(
                "understood: relates_to: quality/frictions/2026-12-26-sample-friction read as 2026-12-26-sample-friction"
            ),
            "{}",
            ok.stdout
        );
        let key = ok.stdout.lines().next().unwrap();
        let written =
            std::fs::read_to_string(r.path().join(format!("docs/boxes/k/k/{key}.md"))).unwrap();
        assert!(
            written.contains("**Relates to:** [[2026-12-26-sample-friction]]"),
            "{written}"
        );

        // 2. `--rel relates_to=<box>/<collection>/<key>` works identically to `--relates-to`.
        let (ok_rel, _) = add_through(
            &door,
            &[
                "--title",
                "Linked bug via rel",
                "--kind",
                "bug",
                "--rel",
                "relates_to=quality/frictions/2026-12-26-sample-friction",
                "--text",
                "body",
                "-",
            ],
            "Detail.\n",
            false,
        )
        .await;
        assert_eq!(ok_rel.code, 0, "{ok_rel:?}");
        assert!(
            ok_rel.stdout.contains(
                "understood: relates_to: quality/frictions/2026-12-26-sample-friction read as 2026-12-26-sample-friction"
            ),
            "{}",
            ok_rel.stdout
        );

        // 3. Wrong box prefix refuses honestly and tells the agent to drop the address prefix
        //    and names the actual collection (`quality/frictions`), not the wrong prefix.
        let (wrong_box, _) = add_through(
            &door,
            &[
                "--title",
                "Wrong box bug",
                "--kind",
                "bug",
                "--relates-to",
                "k/k/2026-12-26-sample-friction",
                "--text",
                "body",
                "-",
            ],
            "Detail.\n",
            false,
        )
        .await;
        assert_eq!(wrong_box.code, 2, "{wrong_box:?}");
        assert!(
            wrong_box.stdout.contains("[graph.broken_relation_target]")
                && wrong_box.stdout.contains("drop")
                && wrong_box.stdout.contains("2026-12-26-sample-friction")
                && wrong_box
                    .stdout
                    .contains("codescout box quality/frictions list"),
            "{}",
            wrong_box.stdout
        );
    }
}
