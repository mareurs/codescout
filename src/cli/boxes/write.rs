//! The core verbs that write: `codescout box <key> add`, `now`, `edit` and `close`.
//!
//! A write goes through the `doc` door ([`DocDoor`]) and runs the box function that the memory route
//! runs too ([`file_entry`], [`box_now`], [`box_edit`], [`box_close_with`]), so both routes write one
//! way, except that `close` refuses an entry that is closed already while `memory(action="close")`
//! closes it again. The dispatcher runs a write in the async path of `run`
//! (`src/cli/boxes/mod.rs`); each verb
//! takes the project write lock once for every door call of the verb, and refuses a root inside a
//! linked git worktree before it opens anything ([`linked_worktree`]).
//!
//! `now <entry>`, `edit <entry>` and `close <entry> <status>` change an entry that exists. The entry
//! is named as `show` names it ([`resolve`]: a key, a fragment of a key or of the title; a tie is
//! refused and listed), and the box function is given its title, so a write that would reach
//! another entry than the one named (two entries of one title, an archived entry) is refused first
//! ([`lands_elsewhere`]). `now` takes `--text body -` (raw) or `{"text": …}`; `edit` takes
//! `--old T --new T` or `{"old": …, "new": …}`; `close` takes the status after the entry and
//! `--text reason -` or `{"status": …, "text": …}`, the reason being optional and an entry that is
//! closed already being refused. All take `--text FIELD SOURCE` and `--encoded` as `add` does. None
//! commits: the answer is the key and the one `git add -- <path> && git commit -m … -- <path>` line
//! to run ([`commit_line`]).
//!
//! Input: `--title T`, `--kind K`, `--status S`, `--text <field> <source>` (repeatable, `-` is
//! stdin), `--encoded`, or one JSON object as the first argument or on stdin, with the keys
//! `entry_kind` (or `kind`), `title`, `body`, `status` and `fields` (`doc(create)`'s `extra`). The
//! JSON comes from stdin only when neither a JSON argument nor `--title` is given. The JSON is
//! refused when one of its strings holds a control character an escape decoded to, unless
//! `--encoded`; a `--text` source is raw and not checked ([`crate::cli::text_fields`]).
//!
//! Output: the key of the new entry on one line (`--json`: `{"done", "box", "key", "path"}`). When
//! the readme says `commit: new-entries`, the entry is committed by the step the script verbs use
//! ([`commit_new_entries`]), and what that step did goes to stderr. A refusal is `NOT DONE —
//! <reason>` (and its hint on the lines after it), exit 2, and nothing is written.

use std::io::{Read, Write};
use std::path::Path;

use anyhow::Result;
use serde_json::{json, Map, Value};

use super::commit::commit_new_entries;
use super::door::LibrarianDoor;
use super::read::{resolve, rows, Row};
use super::run_verb::{commit_reason, conclude, files_in, VerbRun};
use crate::cli::hot_view::{one_line, Outcome};
use crate::cli::text_fields::{
    apply_text, check_stdin_use, find_control_escape, guard_refusal, parse_error_hint, read_source,
    TextArg,
};
use crate::librarian::lifecycle::collection::{load_collection, load_collection_lenient};
use crate::memory::intent::boxes::{
    box_close_with, box_edit, box_now, file_entry, linked_worktree, normalise, DocDoor,
    LinkedWorktree, LiveDuplicate, NewBoxEntry,
};
use crate::tools::RecoverableError;
use crate::util::text::shell_quote;

/// A refusal of a write: the reason (one line) and what to do, which may span lines.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Refusal {
    reason: String,
    hint: Option<String>,
}

impl Refusal {
    fn new(reason: impl Into<String>) -> Refusal {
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
fn refused(json: bool, r: &Refusal) -> Outcome {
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
        format!("{v}\n")
    } else {
        match &r.hint {
            Some(hint) => format!("NOT DONE — {reason}\n{hint}\n"),
            None => format!("NOT DONE — {reason}\n"),
        }
    };
    Outcome { code: 2, stdout }
}

/// The arguments of `add`, before any input is read.
#[derive(Debug, Default, PartialEq, Eq)]
struct AddArgs {
    title: Option<String>,
    kind: Option<String>,
    status: Option<String>,
    texts: Vec<TextArg>,
    encoded: bool,
    /// The first argument that is not a flag, when it starts with `{`.
    json: Option<String>,
}
impl AddArgs {
    /// The input `add` reads: JSON comes from stdin only when neither a JSON argument nor
    /// `--title` is given.
    fn source(&self) -> Source<'_> {
        Source {
            json: self.json.as_deref(),
            flags: vec![
                Flag::new("--title", "title", None, &self.title),
                Flag::new("--kind", "kind", Some("entry_kind"), &self.kind),
                Flag::new("--status", "status", None, &self.status),
            ],
            texts: &self.texts,
            encoded: self.encoded,
            json_on_stdin: self.json.is_none() && self.title.is_none(),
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

/// The `--text FIELD SOURCE` at `args[i]`, or why it is refused.
fn text_arg(args: &[String], i: usize) -> Result<TextArg, String> {
    let (Some(field), Some(source)) = (args.get(i + 1), args.get(i + 2)) else {
        return Err(
            "`--text` needs a field and a source: --text FIELD SOURCE (`-` is stdin)".to_string(),
        );
    };
    Ok(TextArg {
        field: field.clone(),
        source: source.clone(),
    })
}

/// The refusal of `--project` after the box key: it is a flag of `box`, before the key.
fn project_flag(verb: &str) -> String {
    format!(
        "--project is not a flag of `{verb}`; give it before the box key: \
         codescout box --project <dir> <key> {verb}"
    )
}

/// Read the arguments of `add`. A flag given twice, a flag without its value, `--project` (a flag
/// of `box`, which goes before the key) and any other argument are refused.
fn add_args(args: &[String]) -> Result<AddArgs, String> {
    let mut a = AddArgs::default();
    let mut rest: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--title" | "--kind" | "--status" => {
                let value = args
                    .get(i + 1)
                    .ok_or_else(|| format!("`{arg}` needs a value"))?;
                let slot = match arg {
                    "--title" => &mut a.title,
                    "--kind" => &mut a.kind,
                    _ => &mut a.status,
                };
                if slot.is_some() {
                    return Err(format!("`{arg}` is given twice; give it once"));
                }
                *slot = Some(value.clone());
                i += 2;
            }
            "--text" => {
                a.texts.push(text_arg(args, i)?);
                i += 3;
            }
            "--encoded" => {
                a.encoded = true;
                i += 1;
            }
            "--project" => return Err(project_flag("add")),
            _ => {
                rest.push(arg);
                i += 1;
            }
        }
    }
    if rest
        .first()
        .is_some_and(|r| r.trim_start().starts_with('{'))
    {
        a.json = Some(rest.remove(0).to_string());
    }
    if !rest.is_empty() {
        return Err(format!("unexpected argument(s): {}", rest.join(" ")));
    }
    Ok(a)
}

/// One JSON object from `raw`, which came from `origin` (`"stdin"` or the first argument).
fn parse_object(raw: &str, origin: &str) -> Result<Map<String, Value>, Refusal> {
    let value: Value = serde_json::from_str(raw).map_err(|e| Refusal {
        reason: if origin == "stdin" {
            format!("the input on stdin is not JSON ({e}); send one JSON object")
        } else {
            format!(
                "the first argument starts with `{{` but is not JSON ({e}); give one JSON \
                 object, or send the JSON on stdin"
            )
        },
        hint: parse_error_hint(raw, &e),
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
        Some(raw) => parse_object(raw, "argument")?,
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
            let (reason, hint) = guard_refusal(&hit);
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
        let body = read_source(&text.source, stdin)?;
        apply_text(&mut value, &text.field, body, &text.source)?;
    }
    match value {
        Value::Object(obj) => Ok(obj),
        _ => unreachable!("the input stays an object"),
    }
}

/// The keys an entry object of `add` may hold.
const ENTRY_KEYS: &str = "entry_kind (or kind), title, body, status, fields";

/// The entry `add` files, as its input gave it.
#[derive(Debug, Clone, PartialEq)]
struct AddEntry {
    kind: Option<String>,
    title: String,
    body: String,
    status: Option<String>,
    fields: Option<Value>,
}

/// The entry of `obj`, or the refusal of what breaks the contract of `add`: a key that is not one of
/// the entry's keys, and a field that is missing, empty or not a string.
fn entry_of(obj: &Map<String, Value>) -> Result<AddEntry, Refusal> {
    if let Some(other) = obj.keys().find(|k| {
        !matches!(
            k.as_str(),
            "entry_kind" | "kind" | "title" | "body" | "status" | "fields"
        )
    }) {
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
    let body = text("body")?
        .ok_or_else(|| Refusal::new("`body` is missing or empty; it must be a non-empty string"))?;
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
    Ok(AddEntry {
        kind,
        title: title.trim().to_string(),
        body,
        status,
        fields,
    })
}

/// The entry `args` and `stdin` describe, or the refusal of the input.
fn parse(args: &[String], stdin: &mut dyn Read) -> Result<AddEntry, Refusal> {
    let a = add_args(args)?;
    entry_of(&input_of(&a.source(), stdin)?)
}

/// The refusal of a box write whose checkout is a linked worktree, naming the main checkout.
fn worktree_refusal(key: &str, verb: &str, wt: &LinkedWorktree) -> Refusal {
    let slash = crate::util::fs::to_forward_slash;
    let (checkout, main) = (slash(&wt.checkout), slash(&wt.main));
    Refusal {
        reason: format!(
            "`codescout box {key} {verb}` writes a box entry, and the checkout {checkout} is a linked \
             worktree of the main checkout {main}: an entry written from a worktree is not \
             reachable from the next call, so box writes are refused here"
        ),
        hint: Some(format!(
            "run it in the main checkout: codescout box --project {main} {key} {verb} …; list, show \
             and `find <text>` read this worktree's box folder"
        )),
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

/// `codescout box <key> add <args>` in the checkout `root`, through the librarian door: refuse a
/// linked worktree, read the input, open the context of `cli::open_ctx`, take the project write
/// lock once for every door call, and file the entry ([`file`]). What the commit step did goes to
/// stderr; `reason` gets the words of a failed commit step for the usage row (a refusal's reason is
/// on the first line of the answer).
pub async fn add(
    root: &Path,
    key: &str,
    args: &[String],
    json: bool,
    stdin: &mut dyn Read,
    reason: &mut String,
) -> Result<Outcome> {
    if let Some(wt) = linked_worktree(root) {
        return Ok(refused(json, &worktree_refusal(key, "add", &wt)));
    }
    let entry = match parse(args, stdin) {
        Ok(entry) => entry,
        Err(r) => return Ok(refused(json, &r)),
    };
    let ctx = context_of(root).await?;
    let _lock = crate::cli::write_lock::take(&ctx, &format!("box {key} add")).await?;
    let door = LibrarianDoor::new(&ctx)?;
    Ok(file(&door, key, &entry, json, &mut std::io::stderr(), reason).await)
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
) -> Outcome {
    let root = door.root();
    // Read before the entry is filed, as a script verb's run does: the files of the box folder
    // before (a created file must be new) and its commit rule. A box that cannot be loaded is
    // `file_entry`'s refusal to word.
    let plan = match load_collection(root, key) {
        Ok(loaded) => {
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
    let new = NewBoxEntry {
        kind: entry.kind.as_deref(),
        title: &entry.title,
        body: &entry.body,
        status: entry.status.as_deref(),
        fields: entry.fields.as_ref(),
    };
    let created = match file_entry(door, key, &new).await {
        Ok(created) => created,
        Err(e) => return refused(json, &refusal_of(e)),
    };
    let abs = created["abs_path"].as_str().unwrap_or_default();
    let rel = Path::new(abs)
        .strip_prefix(root)
        .map(crate::util::fs::to_forward_slash)
        .unwrap_or_else(|_| abs.to_string());
    let entry_key = created["key"].as_str().map_or_else(
        || {
            let name = rel.rsplit('/').next().unwrap_or(&rel);
            name.strip_suffix(".md").unwrap_or(name).to_string()
        },
        str::to_string,
    );
    let code = match plan {
        Some((dir, schema, before)) => {
            let run = VerbRun {
                code: 0,
                created: vec![rel.clone()],
                before,
                stdout_tail: String::new(),
                stderr_tail: String::new(),
            };
            let result = commit_new_entries(root, &dir, &schema, key, "add", &run);
            *reason = commit_reason(&result);
            conclude(result, &run, notes)
        }
        None => 0,
    };
    let stdout = if json {
        format!(
            "{}\n",
            json!({"done": true, "box": key, "key": entry_key, "path": rel})
        )
    } else {
        format!("{entry_key}\n")
    };
    Outcome { code, stdout }
}

/// A refusal of [`file_entry`] as the command line words it: a live duplicate with the remedy to
/// update that entry instead, a refusal of `doc` with its message and hint, any other failure on one
/// line.
fn refusal_of(e: anyhow::Error) -> Refusal {
    if let Some(dup) = e.downcast_ref::<LiveDuplicate>() {
        return Refusal::new(format!(
            "{dup}; do not file it again, update that entry instead"
        ));
    }
    if let Some(r) = e.downcast_ref::<RecoverableError>() {
        return Refusal {
            reason: r.message.clone(),
            hint: r.guidance.as_ref().map(|g| g.text().to_string()),
        };
    }
    Refusal::new(one_line(&e))
}
/// The verbs that change an entry that exists. Each place that depends on the verb matches it
/// exhaustively, so a new verb cannot take the grammar of another by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RewriteVerb {
    Now,
    Edit,
    Close,
}

impl RewriteVerb {
    fn name(self) -> &'static str {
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
}

/// What `now`, `edit` and `close` do to an entry.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Change {
    Now {
        text: String,
    },
    Edit {
        old: String,
        new: String,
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
            Change::Edit { .. } => RewriteVerb::Edit,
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
    old: Option<String>,
    new: Option<String>,
    texts: Vec<TextArg>,
    encoded: bool,
    /// The argument that starts with `{`.
    json: Option<String>,
}

/// Read the arguments of `verb`: the entry, the status after it (`close`), `--old` and `--new`
/// (`edit`), `--text`, `--encoded` and one JSON object. A flag given twice, a flag without its
/// value, a flag the verb does not have, `--project` and any other argument are refused.
fn rewrite_flags(verb: RewriteVerb, args: &[String]) -> Result<RewriteArgs, String> {
    let name = verb.name();
    let mut a = RewriteArgs::default();
    let mut rest: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--old" | "--new" if verb.takes_old_and_new() => {
                let value = args
                    .get(i + 1)
                    .ok_or_else(|| format!("`{arg}` needs a value"))?;
                let slot = if arg == "--old" {
                    &mut a.old
                } else {
                    &mut a.new
                };
                if slot.is_some() {
                    return Err(format!("`{arg}` is given twice; give it once"));
                }
                *slot = Some(value.clone());
                i += 2;
            }
            "--text" => {
                a.texts.push(text_arg(args, i)?);
                i += 3;
            }
            "--encoded" => {
                a.encoded = true;
                i += 1;
            }
            "--project" => return Err(project_flag(name)),
            flag if flag.starts_with("--") => {
                return Err(format!("`{flag}` is not a flag of `{name}`"));
            }
            _ => {
                rest.push(arg);
                i += 1;
            }
        }
    }
    if let Some(at) = rest.iter().position(|r| r.trim_start().starts_with('{')) {
        a.json = Some(rest.remove(at).to_string());
    }
    if !rest.is_empty() {
        a.entry = Some(rest.remove(0).to_string());
    }
    if verb.takes_status() && !rest.is_empty() {
        a.status = Some(rest.remove(0).to_string());
    }
    if !rest.is_empty() {
        return Err(format!("unexpected argument(s): {}", rest.join(" ")));
    }
    Ok(a)
}

/// The change that `obj` holds for `verb`, or the refusal of what breaks its contract.
fn change_of(verb: RewriteVerb, obj: &Map<String, Value>) -> Result<Change, Refusal> {
    let (allowed, keys): (&[&str], &str) = match verb {
        RewriteVerb::Now => (&["text", "body"], "text (or body)"),
        RewriteVerb::Edit => (&["old", "new"], "old, new"),
        RewriteVerb::Close => (&["status", "text", "reason"], "status, text (or reason)"),
    };
    if let Some(other) = obj.keys().find(|k| !allowed.contains(&k.as_str())) {
        return Err(Refusal::new(format!(
            "`{other}` is not a key of `{}`; the keys are: {keys}",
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
            Ok(Change::Edit { old, new })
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

/// The entry argument and the change of `verb` that `args` and `stdin` give, or the refusal of the
/// input. The entry is named before any input is read.
fn rewrite_args(
    verb: RewriteVerb,
    args: &[String],
    stdin: &mut dyn Read,
) -> Result<(String, Change), Refusal> {
    let name = verb.name();
    let a = rewrite_flags(verb, args)?;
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
            ],
            "no change was given: pass --old T --new T, or one JSON object {\"old\": …, \"new\": …} \
             as an argument or on stdin",
        ),
        RewriteVerb::Now => (
            Vec::new(),
            "no text was given: pass --text body - (or a file), or one JSON object {\"text\": …} \
             as an argument or on stdin",
        ),
        RewriteVerb::Close => (
            vec![Flag::new("status", "status", None, &a.status)],
            "no status was given: pass it after the entry (codescout box <key> close <entry> \
             <status>), or one JSON object {\"status\": …, \"text\": …} as an argument or on stdin",
        ),
    };
    let json_on_stdin =
        a.json.is_none() && a.texts.is_empty() && flags.iter().all(|f| f.value.is_none());
    let src = Source {
        json: a.json.as_deref(),
        flags,
        texts: &a.texts,
        encoded: a.encoded,
        json_on_stdin,
        none_given,
    };
    let change = change_of(verb, &input_of(&src, stdin)?)?;
    Ok((entry, change))
}

/// The refusal for the entry `row` when a write on it would reach another entry or none. The box
/// functions find an entry by its normalised title, live ones before closed ones, and archived
/// entries are not theirs to find, so the entry that `resolve` chose is written only when that
/// search ends on it. The hint names what can make the title name `row` alone: a live entry can
/// be closed, a closed one only retitled (closing the live entry that shares its title leaves two
/// closed ones, which are a tie too).
fn lands_elsewhere(all: &[Row<'_>], row: &Row<'_>) -> Option<Refusal> {
    let key = row.node.key.as_str();
    if row.node.archived {
        return Some(Refusal::new(format!(
            "the entry {key} is archived; a write changes the entries that are not in archive/"
        )));
    }
    let title = normalise(&row.node.meta.title);
    let same: Vec<&Row<'_>> = all
        .iter()
        .filter(|r| !r.node.archived && normalise(&r.node.meta.title) == title)
        .collect();
    let live: Vec<&Row<'_>> = same.iter().copied().filter(|r| r.live).collect();
    let found = if live.is_empty() { &same } else { &live };
    if found.len() == 1 && found[0].node.key == row.node.key {
        return None;
    }
    let others: Vec<&str> = same
        .iter()
        .filter(|r| r.node.key != row.node.key)
        .map(|r| r.node.key.as_str())
        .collect();
    let remedy = if row.live {
        "retitle or close all but one of them"
    } else {
        "retitle one of them"
    };
    Some(Refusal::new(format!(
        "the entry {key} has the title {:?}, which {} also has: a write finds its entry by title, \
         so it would not reach {key}; {remedy} so that the title names one entry",
        row.node.meta.title,
        others.join(", ")
    )))
}

/// `now`, `edit` or `close` (`change`) on the entry of the box `key` that `entry` names, through
/// `door`. The entry is named as `show` names it ([`resolve`]: a key, a fragment of a key or a
/// title), and the box function ([`box_now`], [`box_edit`], [`box_close_with`]) is given its title.
/// `close` moves a live entry only: one that is closed already is refused, naming its status. A box
/// that cannot be read whole is left to the box function, which refuses it in its own words.
/// Nothing is committed: the answer is the key of the entry and the one `git add … && git commit …`
/// line to run ([`commit_line`]).
async fn rewrite(
    door: &dyn DocDoor,
    key: &str,
    entry: &str,
    change: &Change,
    json: bool,
) -> Outcome {
    let root = door.root();
    let (subject, located) = match load_collection_lenient(root, key) {
        Ok(loaded) if loaded.unread.is_empty() => {
            let all = rows(&loaded);
            let row = match resolve(&all, entry, key) {
                Ok(row) => row,
                Err(why) => return refused(json, &Refusal::new(why)),
            };
            if let Some(r) = lands_elsewhere(&all, row) {
                return refused(json, &r);
            }
            if matches!(change, Change::Close { .. }) && !row.live {
                return refused(json, &already_closed(key, row));
            }
            (
                row.node.meta.title.clone(),
                Some((row.node.key.to_string(), row.node.rel_path.clone())),
            )
        }
        _ => (entry.to_string(), None),
    };
    let done = match change {
        Change::Now { text } => box_now(door, key, &subject, text).await,
        Change::Edit { old, new } => box_edit(door, key, &subject, old, new).await,
        Change::Close { status, reason } => {
            box_close_with(door, key, &subject, status, reason.as_deref()).await
        }
    };
    let answer = match done {
        Ok(answer) => answer,
        Err(e) => return refused(json, &refusal_of(e)),
    };
    // The key and the path are the resolved entry's. The box functions refuse a box that cannot be
    // read whole, so an answer without a resolved entry is not expected; its path is the fallback.
    let (entry_key, rel) = located.unwrap_or_else(|| located_by(root, &answer));
    changed(json, key, change.verb().name(), &entry_key, &rel)
}

/// The refusal of a `close` on the entry `row`, which is in a terminal status already.
fn already_closed(box_key: &str, row: &Row<'_>) -> Refusal {
    let (key, status) = (row.node.key.as_str(), &row.node.meta.status);
    Refusal {
        reason: format!(
            "the entry {key} is closed already: its status is `{status}`; `close` moves an entry \
             that is not closed"
        ),
        hint: Some(format!(
            "change what a closed entry says with: codescout box {box_key} edit {key} --old T --new T"
        )),
    }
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

/// The answer of a `now`, `edit` or `close` that wrote: the key of the entry and the line to commit it
/// ([`commit_line`]). The write is done, so a path or key that no one-line command can carry is
/// said, not printed broken.
fn changed(json: bool, key: &str, verb: &str, entry_key: &str, rel: &str) -> Outcome {
    let commit = commit_line(key, verb, entry_key, rel);
    let stdout = match (json, &commit) {
        (true, Ok(line)) => format!(
            "{}\n",
            json!({"done": true, "box": key, "key": entry_key, "path": rel, "commit": line})
        ),
        (true, Err(why)) => format!(
            "{}\n",
            json!({"done": true, "box": key, "key": entry_key, "path": rel, "commit": null, "commit_not_printed": why})
        ),
        (false, Ok(line)) => format!("{entry_key}\n{line}\n"),
        (false, Err(why)) => format!("{entry_key}\nno commit line: {why}\n"),
    };
    Outcome { code: 0, stdout }
}

/// `codescout box <key> <verb> <args>` for `now`, `edit` and `close` in the checkout `root`: refuse
/// a linked worktree, read the input, open the context, take the project write lock once for every
/// door call and change the entry ([`rewrite`]).
async fn rewrite_run(
    root: &Path,
    key: &str,
    verb: RewriteVerb,
    args: &[String],
    json: bool,
    stdin: &mut dyn Read,
) -> Result<Outcome> {
    let name = verb.name();
    if let Some(wt) = linked_worktree(root) {
        return Ok(refused(json, &worktree_refusal(key, name, &wt)));
    }
    let (entry, change) = match rewrite_args(verb, args, stdin) {
        Ok(parsed) => parsed,
        Err(r) => return Ok(refused(json, &r)),
    };
    let ctx = context_of(root).await?;
    let _lock = crate::cli::write_lock::take(&ctx, &format!("box {key} {name}")).await?;
    let door = LibrarianDoor::new(&ctx)?;
    Ok(rewrite(&door, key, &entry, &change, json).await)
}

/// `codescout box <key> now <entry> …`: replace the `## Now` section of the entry, or add it. The
/// last parameter is the one of [`add`], which a failed commit step fills; `now` commits nothing.
pub async fn now(
    root: &Path,
    key: &str,
    args: &[String],
    json: bool,
    stdin: &mut dyn Read,
    _reason: &mut String,
) -> Result<Outcome> {
    rewrite_run(root, key, RewriteVerb::Now, args, json, stdin).await
}

/// `codescout box <key> edit <entry> …`: replace the one occurrence of `old` in the entry.
pub async fn edit(
    root: &Path,
    key: &str,
    args: &[String],
    json: bool,
    stdin: &mut dyn Read,
    _reason: &mut String,
) -> Result<Outcome> {
    rewrite_run(root, key, RewriteVerb::Edit, args, json, stdin).await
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
) -> Result<Outcome> {
    rewrite_run(root, key, RewriteVerb::Close, args, json, stdin).await
}

/// The line that commits a changed entry, as one line: `git add -- <path> && git commit -m <message>
/// -- <path>`. The `add` is for an entry git does not track yet (a box whose readme does not say
/// `commit: new-entries` leaves its entries untracked), and the pathspec after `--` commits that file
/// alone, whatever else is staged. The verb prints the line and runs none of it. The message and the
/// path hold user text (the key of the box, the file stem of the entry), so each goes through
/// [`shell_quote`], which single-quotes a word that has a character outside `[A-Za-z0-9_@%+=:,./-]`;
/// a text that cannot be one shell word on one line (a line break, a carriage return, a NUL) gives
/// the reason there is no line.
///
/// The path is a pathspec as git reads it: a file name with glob characters (`e[x].md`) also
/// matches the files the glob names. An entry key is a slug (`^[a-z0-9]+(-[a-z0-9]+)*$`), so the file
/// of an entry made by a verb holds none; a file named by hand with glob characters is committed by
/// hand. The line stays the plain form because the repository's own commit guards read it as typed:
/// `scripts/post-index-change-stage-log.sh` compares the paths of the `git add` command line with the
/// staged path as strings, so a `:(literal)` prefix leaves the staged path with no owner, and the
/// guard then refuses the commit; and `GIT_LITERAL_PATHSPECS=1` in front of `git commit` reaches the
/// hooks, where `pre-commit-dead-artifact-ids.sh` and `pre-commit-orphaned-citations.sh` list the
/// staged files with the glob `-- '*.md'` and find none.
fn commit_line(key: &str, verb: &str, entry: &str, rel: &str) -> Result<String, String> {
    let quoted = |what: &str, text: &str| {
        shell_quote(text).ok_or_else(|| {
            format!("the {what} holds a line break, a carriage return or a NUL, which no one-line command can carry; commit the entry by hand")
        })
    };
    let message = quoted(
        "box key or entry key",
        &format!("docs(trackers): {key}: {verb} {entry}"),
    )?;
    let path = quoted("path of the entry", rel)?;
    Ok(format!(
        "git add -- {path} && git commit -m {message} -- {path}"
    ))
}

#[cfg(test)]
mod tests {
    use super::super::tests::Repo;
    use super::*;
    use std::path::PathBuf;
    use std::sync::Mutex;

    /// A door that records each input and answers `create` by writing the entry file, as `doc`
    /// does, with the key `<n>-<title words>`, and `get` and `update` of an entry file by reading
    /// and rewriting its body. Every other action is refused.
    struct FakeDoor {
        root: PathBuf,
        calls: Mutex<Vec<Value>>,
    }
    impl FakeDoor {
        fn new(r: &Repo) -> FakeDoor {
            FakeDoor {
                root: std::fs::canonicalize(r.path()).unwrap(),
                calls: Mutex::new(Vec::new()),
            }
        }

        fn calls(&self) -> Vec<Value> {
            self.calls.lock().unwrap().clone()
        }

        /// The file of the box `k` whose catalog id is `id`.
        fn file_of(&self, id: &str) -> Option<PathBuf> {
            let mut dirs = vec![self.root.join("docs/trackers/ledgers/k")];
            while let Some(dir) = dirs.pop() {
                for e in std::fs::read_dir(&dir).ok()?.flatten() {
                    let path = e.path();
                    if path.is_dir() {
                        dirs.push(path);
                    } else if crate::librarian::ids::artifact_id_from_abs(&path) == id {
                        return Some(path);
                    }
                }
            }
            None
        }

        /// The frontmatter (up to and with its closing fence) and the body of an entry file.
        fn split(text: &str) -> (&str, &str) {
            let end = text[3..].find("\n---\n").expect("a frontmatter") + 3 + 5;
            text.split_at(end)
        }

        /// `doc(get, full)`: the body of the entry; an id the folder has no file for is the refusal the
        /// catalog gives for a row it lacks.
        fn get(&self, input: &Value) -> Result<Value> {
            let id = input["id"].as_str().unwrap();
            let Some(path) = self.file_of(id) else {
                return Err(RecoverableError::new(format!("unknown artifact id {id}")).into());
            };
            let text = std::fs::read_to_string(path).unwrap();
            Ok(json!({"id": id, "body": FakeDoor::split(&text).1}))
        }

        /// `doc(update)` with a `body` patch, and a `status` patch when it has one: the file with its
        /// frontmatter kept, the status line changed.
        fn update(&self, input: &Value) -> Result<Value> {
            let id = input["id"].as_str().unwrap();
            let path = self.file_of(id).expect("an update of a known entry");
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
            let body = input["patch"]["body"].as_str().unwrap();
            std::fs::write(&path, format!("{head}{body}")).unwrap();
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
            let rel = format!("docs/trackers/ledgers/{collection}/{key}.md");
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
                "id": "x",
                "abs_path": crate::util::fs::to_forward_slash(&abs),
                "key": key,
                "collection": collection,
            }))
        }

        fn root(&self) -> &Path {
            &self.root
        }
    }

    /// The box `k` with the entry kinds `kinds`, the statuses `open`, `blocked` and `done`
    /// (terminal), and `commit: new-entries` when `commit`.
    fn box_k(kinds: &[&str], commit: bool) -> Repo {
        let r = Repo::new();
        r.write(
            "docs/trackers/ledgers/k/readme.md",
            &format!(
                "---\ntitle: K\nentry_kinds: [{}]\nstatuses: {{open: open, blocked: blocked, done: terminal}}\ninitial_status: open\n{}---\nThe readme body.\n",
                kinds.join(", "),
                if commit { "commit: new-entries\n" } else { "" }
            ),
        );
        r
    }

    /// An entry of the box `k` of the kind `finding`.
    fn entry(r: &Repo, name: &str, title: &str, status: &str, archived: bool) {
        let sub = if archived { "archive/" } else { "" };
        r.write(
            &format!("docs/trackers/ledgers/k/{sub}{name}.md"),
            &format!(
                "---\nentry_kind: finding\ntitle: {}\nstatus: {status}\nstatus_since: 2026-11-01\ncreated: 2026-11-01\n---\nBody.\n",
                serde_json::to_string(title).unwrap()
            ),
        );
    }

    fn strings(args: &[&str]) -> Vec<String> {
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
        let mut notes = Vec::new();
        let mut reason = String::new();
        let out = match parse(&strings(args), &mut stdin.as_bytes()) {
            Ok(entry) => file(door, "k", &entry, json, &mut notes, &mut reason).await,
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
        assert_eq!(
            v["path"], "docs/trackers/ledgers/k/2026-11-22-other.md",
            "{v}"
        );
        // A `--text` source is raw: its tab and CR reach the door as they are.
        assert_eq!(door.calls()[1]["body"], "raw\ttab\r\n");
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
            (vec!["not json"], "", "unexpected argument(s): not json"),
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
            (
                vec![payload, "--encode"],
                "",
                "unexpected argument(s): --encode",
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
                .contains("/docs/trackers/ledgers/k/2026-11-01-cache-policy.md (`Cache policy!`)"),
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
        assert!(!r
            .path()
            .join("docs/trackers/ledgers/k/2026-11-21-u.md")
            .exists());
    }

    /// What a [`ScriptedDoor`] answers to `create` in place of the wrapped door.
    enum Create {
        /// The door refuses, with this error.
        Fail(fn() -> anyhow::Error),
        /// The door files the entry and answers without its `key`.
        Unkeyed,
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
            }
        }

        fn root(&self) -> &Path {
            self.inner.root()
        }
    }

    #[tokio::test]
    async fn add_files_a_title_that_only_the_readme_of_the_box_has() {
        // The readme of the box is its schema, not an entry: its title blocks nothing.
        let r = box_k(&["finding"], false);
        let readme =
            std::fs::read_to_string(r.path().join("docs/trackers/ledgers/k/readme.md")).unwrap();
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
            std::fs::read_dir(r.path().join("docs/trackers/ledgers/k"))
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
            .join("docs/trackers/ledgers/k/2026-11-21-cache-policy.md")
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
            "NOT DONE — `source` is not a key of an entry; the keys are: entry_kind (or kind), title, body, status, fields\n"
        );
        assert!(door.calls().is_empty(), "nothing is filed");
    }

    /// `git <args>` in `dir`, with the variables that redirect git removed and an identity.
    fn git(dir: &Path, args: &[&str]) -> String {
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
    fn committed(r: &Repo) {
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

    #[tokio::test]
    async fn add_in_a_linked_worktree_is_refused_naming_the_main_checkout() {
        let r = box_k(&["finding"], false);
        committed(&r);
        let wt = r.path().join("wt");
        git(r.path(), &["worktree", "add", "-q", wt.to_str().unwrap()]);
        let main = crate::util::fs::to_forward_slash(&std::fs::canonicalize(r.path()).unwrap());
        let mut reason = String::new();
        let out = add(
            &wt,
            "k",
            &strings(&["--title", "T", "--text", "body", "-"]),
            false,
            &mut "b\n".as_bytes(),
            &mut reason,
        )
        .await
        .unwrap();
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
        assert!(
            out.stdout
                .contains(&format!("linked worktree of the main checkout {main}:")),
            "{out:?}"
        );
        assert!(
            out.stdout
                .contains(&format!("codescout box --project {main} k add")),
            "the remedy names the main checkout: {out:?}"
        );
        let entries = std::fs::read_dir(wt.join("docs/trackers/ledgers/k"))
            .unwrap()
            .count();
        assert_eq!(
            entries, 1,
            "only the readme: nothing was written in the worktree"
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
        assert_eq!(files, "docs/trackers/ledgers/k/2026-11-21-cache-policy.md");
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
            .join("docs/trackers/ledgers/k/2026-11-21-cache-policy.md")
            .is_file());
    }
    const GOAL_AND_NOW: &str = "## Goal\n\nkeep me\n\n## Now\n\nold state\n";
    const CACHE: &str = "docs/trackers/ledgers/k/2026-11-05-cache-policy.md";

    /// An entry of the box `k` with `body`, in the folder or in `archive/`.
    fn entry_with(r: &Repo, name: &str, title: &str, status: &str, archived: bool, body: &str) {
        let sub = if archived { "archive/" } else { "" };
        r.write(
            &format!("docs/trackers/ledgers/k/{sub}{name}.md"),
            &format!(
                "---\nentry_kind: finding\ntitle: {}\nstatus: {status}\nstatus_since: 2026-11-01\ncreated: 2026-11-01\n---\n{body}",
                serde_json::to_string(title).unwrap()
            ),
        );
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

    fn file_text(r: &Repo, rel: &str) -> String {
        std::fs::read_to_string(r.path().join(rel)).unwrap()
    }

    /// `now`, `edit` or `close` through `door` with `args` and `stdin`, as [`now`], [`edit`] and
    /// [`close`] run it after the context is open.
    async fn rewrite_through(
        door: &FakeDoor,
        verb: &str,
        args: &[&str],
        stdin: &str,
        json: bool,
    ) -> Outcome {
        let verb = [RewriteVerb::Now, RewriteVerb::Edit, RewriteVerb::Close]
            .into_iter()
            .find(|v| v.name() == verb)
            .expect("a verb that changes an entry");
        match rewrite_args(verb, &strings(args), &mut stdin.as_bytes()) {
            Ok((entry, change)) => rewrite(door, "k", &entry, &change, json).await,
            Err(r) => refused(json, &r),
        }
    }
    /// What `now` on `entry` says on stdout.
    async fn now_says(door: &FakeDoor, entry: &str) -> String {
        rewrite_through(door, "now", &[entry, "{\"text\": \"x\"}"], "", false)
            .await
            .stdout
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
        let out =
            rewrite_through(&door, "now", &["cache", "{\"text\": \"again\"}"], "", true).await;
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(
            v,
            json!({
                "done": true, "box": "k", "key": "2026-11-05-cache-policy", "path": CACHE,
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
                file_text(r, "docs/trackers/ledgers/k/2026-11-05-cache-a.md"),
                file_text(r, "docs/trackers/ledgers/k/2026-11-04-cache-b.md"),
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
    async fn a_write_that_would_land_on_another_entry_than_the_one_named_is_refused() {
        // The box functions find an entry by its title. Two live entries of one title: the key names
        // one of them, but the title is a tie, so the write is refused and names both.
        let r = box_k(&["finding"], false);
        entry_with(
            &r,
            "2026-11-05-cache-a",
            "Cache policy",
            "open",
            false,
            GOAL_AND_NOW,
        );
        entry_with(
            &r,
            "2026-11-04-cache-b",
            "Cache policy",
            "open",
            false,
            GOAL_AND_NOW,
        );
        // A closed entry whose title a live entry holds too: a write on the closed one would land on
        // the live one.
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
        // An archived entry cannot be written.
        entry_with(&r, "2026-09-01-gone", "Gone", "open", true, GOAL_AND_NOW);
        let door = FakeDoor::new(&r);
        for (wanted, says) in [
            ("2026-11-05-cache-a", "2026-11-04-cache-b"),
            ("2026-10-01-old-draft", "2026-11-02-retry"),
            ("2026-09-01-gone", "is archived"),
        ] {
            let out =
                rewrite_through(&door, "now", &[wanted, "{\"text\": \"x\"}"], "", false).await;
            assert_eq!(out.code, 2, "{wanted}: {out:?}");
            assert!(out.stdout.starts_with("NOT DONE — "), "{wanted}: {out:?}");
            assert!(out.stdout.contains(says), "{wanted}: {out:?}");
        }
        assert_eq!(door.calls(), Vec::<Value>::new(), "nothing was written");
        // A closed entry that no live entry shares a title with can still be written.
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
            // The flags of another verb, and a flag given twice.
            (
                "now",
                &["cache", "--old", "a"],
                "",
                "`--old` is not a flag of `now`",
            ),
            (
                "edit",
                &["cache", "--old", "a", "--old", "b", "--new", "x"],
                "",
                "`--old` is given twice",
            ),
            (
                "now",
                &["cache", "x", "y"],
                "",
                "unexpected argument(s): x y",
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

    #[tokio::test]
    async fn now_in_a_linked_worktree_is_refused() {
        let r = box_with_cache(GOAL_AND_NOW);
        let wt = r.path().join("wt");
        git(r.path(), &["worktree", "add", "-q", wt.to_str().unwrap()]);
        let main = crate::util::fs::to_forward_slash(&std::fs::canonicalize(r.path()).unwrap());
        let wt_before = std::fs::read_to_string(wt.join(CACHE)).unwrap();
        let mut reason = String::new();
        let out = now(
            &wt,
            "k",
            &strings(&["cache", "--text", "body", "-"]),
            false,
            &mut "b\n".as_bytes(),
            &mut reason,
        )
        .await
        .unwrap();
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
        assert!(
            out.stdout
                .contains(&format!("linked worktree of the main checkout {main}:")),
            "{out:?}"
        );
        assert!(
            out.stdout
                .contains(&format!("codescout box --project {main} k now …")),
            "the remedy names the verb and the main checkout: {out:?}"
        );
        assert_eq!(
            std::fs::read_to_string(wt.join(CACHE)).unwrap(),
            wt_before,
            "nothing was written in the worktree"
        );
        // `edit` is refused the same way.
        let out = edit(
            &wt,
            "k",
            &strings(&["cache", "--old", "a", "--new", "b"]),
            false,
            &mut "".as_bytes(),
            &mut reason,
        )
        .await
        .unwrap();
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout
                .contains(&format!("codescout box --project {main} k edit …")),
            "{out:?}"
        );
    }

    #[test]
    fn the_commit_line_is_one_line_that_adds_then_commits_the_one_path() {
        assert_eq!(
            commit_line("k", "now", "2026-11-05-a", "docs/k/2026-11-05-a.md").unwrap(),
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
        let line = commit_line(key, "now", entry, rel).unwrap();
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

    /// The repository's own commit guards read the printed line as typed: the recorder of
    /// `git add` compares the paths on its command line with the staged path as strings, and the
    /// foreign-index guard refuses a pathspec commit that captures a path with no owner. A peer's
    /// staged file is in the index when the line runs.
    // mutation: print `:(literal)<path>` in `commit_line`; the recorder then owns the path to no
    // one, and the guard refuses the commit.
    #[test]
    #[cfg(target_os = "linux")]
    fn the_printed_line_commits_through_the_repos_own_commit_guard() {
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
        // The scripts and what they source, behind the two hooks, as `install-hooks.sh` wires them.
        let copy = std::process::Command::new("cp")
            .arg("-r")
            .arg(&scripts)
            .arg(root.join("scripts"))
            .status()
            .unwrap();
        assert!(copy.success(), "cp -r scripts");
        for (hook, script) in [
            ("post-index-change", "post-index-change-stage-log.sh"),
            ("pre-commit", "pre-commit-foreign-index.sh"),
        ] {
            let path = root.join(".git/hooks").join(hook);
            std::fs::write(
                &path,
                format!(
                    "#!/usr/bin/env bash\nexec \"$(git rev-parse --show-toplevel)/scripts/{script}\" \"$@\"\n"
                ),
            )
            .unwrap();
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let as_session = |sid: &str, line: &str| {
            let mut cmd = std::process::Command::new("sh");
            cmd.args(["-c", line])
                .current_dir(root)
                .env("CLAUDE_CODE_SESSION_ID", sid);
            for var in crate::util::git_env::GIT_REDIRECTING_ENV {
                cmd.env_remove(var);
            }
            cmd.output().unwrap()
        };
        let rel = "docs/k/2026-11-05-a.md";
        r.write(rel, "text\n");
        r.write("peer.txt", "a peer's file\n");
        let peer = as_session("sid-peer", "git add -- peer.txt");
        assert!(peer.status.success());

        let line = commit_line("k", "now", "2026-11-05-a", rel).unwrap();
        let out = as_session("sid-a", &line);

        assert!(
            out.status.success(),
            "{line}\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            git(root, &["show", "--name-only", "--format=", "HEAD"]),
            rel
        );
        assert_eq!(git(root, &["diff", "--cached", "--name-only"]), "peer.txt");
    }

    #[test]
    fn a_line_break_in_a_key_gives_no_commit_line_and_the_answer_still_names_the_entry() {
        let (entry, rel) = ("e\nf", "docs/k/e\nf.md");
        let out = changed(false, "k", "now", entry, rel);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.starts_with("e\nf\nno commit line: "), "{out:?}");
        assert!(!out.stdout.contains("git "), "no broken line: {out:?}");
        let out = changed(true, "k", "now", entry, rel);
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
            let why = commit_line(key, "now", entry, rel).unwrap_err();
            assert!(
                why.contains("line break") && why.contains("by hand"),
                "{why}"
            );
        }
    }
    /// The readme of the box `k` with two terminal statuses, `done` and `dropped`.
    fn two_terminals(r: &Repo) {
        r.write(
                "docs/trackers/ledgers/k/readme.md",
                "---\ntitle: K\nentry_kinds: [finding]\nstatuses: {open: open, blocked: blocked, done: terminal, dropped: terminal}\ninitial_status: open\n---\nThe readme body.\n",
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
        let retry = "docs/trackers/ledgers/k/2026-11-06-retry-budget.md";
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
                "done": true, "box": "k", "key": "2026-11-06-retry-budget", "path": retry,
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
        let file = "docs/trackers/ledgers/k/2026-10-01-old-draft.md";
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
                    .contains("codescout box k edit 2026-10-01-old-draft"),
                "the hint names the verb that still works: {out:?}"
            );
            assert_eq!(file_text(&r, file), before, "{status}: nothing was written");
        }
        assert_eq!(door.calls(), Vec::<Value>::new(), "the door was not asked");
    }

    #[tokio::test]
    async fn close_in_a_linked_worktree_is_refused() {
        let r = box_with_cache(GOAL_AND_NOW);
        let wt = r.path().join("wt");
        git(r.path(), &["worktree", "add", "-q", wt.to_str().unwrap()]);
        let main = crate::util::fs::to_forward_slash(&std::fs::canonicalize(r.path()).unwrap());
        let wt_before = std::fs::read_to_string(wt.join(CACHE)).unwrap();
        let mut reason = String::new();
        let out = close(
            &wt,
            "k",
            &strings(&["cache", "done", "--text", "reason", "-"]),
            false,
            &mut "because\n".as_bytes(),
            &mut reason,
        )
        .await
        .unwrap();
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
        assert!(
            out.stdout
                .contains(&format!("linked worktree of the main checkout {main}:")),
            "{out:?}"
        );
        assert!(
            out.stdout
                .contains(&format!("codescout box --project {main} k close …")),
            "the remedy names the verb and the main checkout: {out:?}"
        );
        assert_eq!(
            std::fs::read_to_string(wt.join(CACHE)).unwrap(),
            wt_before,
            "nothing was written in the worktree"
        );
    }

    #[tokio::test]
    async fn close_reads_its_status_and_reason_by_the_grammar_of_add_and_not_the_flags_of_edit() {
        let r = box_with_cache(GOAL_AND_NOW);
        let door = FakeDoor::new(&r);
        let cases: &[(&[&str], &str, &str)] = &[
            (&[], "", "`close` needs an entry"),
            (&["cache"], "", "no status was given"),
            (&["cache", "  "], "", "`status` is missing or empty"),
            (&["cache", "done", "x"], "", "unexpected argument(s): x"),
            // The flags of `edit` are not the flags of `close`.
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

    #[tokio::test]
    async fn close_never_lands_on_another_entry_than_the_one_named() {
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
                file_text(r, "docs/trackers/ledgers/k/2026-11-05-cache-a.md"),
                file_text(r, "docs/trackers/ledgers/k/2026-11-04-cache-b.md"),
            )
        };
        let before = files(&r);
        // Two live entries of one title: the title is a tie, and the refusal names the other one.
        let out = rewrite_through(&door, "close", &["2026-11-05-cache-a", "done"], "", false).await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout
                .contains("the entry 2026-11-05-cache-a has the title \"Cache policy\", which 2026-11-04-cache-b also has"),
            "{out:?}"
        );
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
        let closed = "docs/trackers/ledgers/k/2026-10-01-old-draft.md";
        let closed_before = file_text(&r, closed);
        let out = rewrite_through(&door, "close", &["2026-11-02-retry", "done"], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(file_text(&r, "docs/trackers/ledgers/k/2026-11-02-retry.md")
            .contains("\nstatus: done\n"));
        assert_eq!(file_text(&r, closed), closed_before);
    }

    #[tokio::test]
    async fn the_hint_of_a_write_that_lands_elsewhere_names_only_what_can_work() {
        let r = box_k(&["finding"], false);
        for (name, title, status) in [
            ("2026-11-05-cache-a", "Cache policy", "open"),
            ("2026-11-04-cache-b", "Cache policy", "open"),
            ("2026-10-01-old-draft", "Retry budget", "done"),
            ("2026-11-02-retry", "Retry budget", "open"),
            ("2026-10-02-old-one", "Old title", "done"),
            ("2026-10-03-old-two", "Old title", "done"),
        ] {
            entry_with(&r, name, title, status, false, GOAL_AND_NOW);
        }
        let door = FakeDoor::new(&r);
        // A live entry that shares its title with another live one: closing the others works.
        let said = now_says(&door, "2026-11-05-cache-a").await;
        assert!(
            said.contains("retitle or close all but one of them"),
            "{said}"
        );
        // A closed entry that shares its title with a live one: closing the live one leaves two
        // closed entries of that title, which are a tie again, so only retitling works.
        let said = now_says(&door, "2026-10-01-old-draft").await;
        assert!(said.contains("2026-11-02-retry"), "{said}");
        assert!(said.contains("retitle one of them"), "{said}");
        assert!(!said.contains("close all but one"), "{said}");
        // Two closed entries of one title are a tie, and they cannot be closed again either.
        let said = now_says(&door, "2026-10-02-old-one").await;
        assert!(said.contains("retitle one of them"), "{said}");
        assert!(!said.contains("close all but one"), "{said}");
        assert_eq!(door.calls(), Vec::<Value>::new(), "nothing was written");
    }
}
