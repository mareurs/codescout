//! The core verbs that write: `codescout box <key> add`, `now`, `edit`, `close`, `supersede` and
//! `reaffirm`. The last two are the decision verbs: [`box_supersede`] and [`box_reaffirm`] run
//! every check before the first write, commit nothing, and print one commit line that names every
//! file written ([`commit_line`]); `add` also takes `--anchor TARGET` for a decision.
//!
//! A write goes through the `doc` door ([`DocDoor`]) and runs the box function that the memory route
//! runs too ([`file_entry`], [`box_now`], [`box_edit`], [`box_close_with`]), so both routes write one
//! way (`close` of an entry that is closed already is refused by [`box_close_with`], on both
//! routes). The dispatcher runs a write in the async path of `run`
//! (`src/cli/boxes/mod.rs`); each verb
//! takes the project write lock once for every door call of the verb. A root inside a linked git
//! worktree ([`linked_worktree`]) writes where the write gate is open (the checkout has opted in to
//! the derived index and the rollback switch is not set) and the box is not batched, in the
//! worktree's own files; otherwise the verb refuses before it opens anything
//! ([`worktree_write_refusal`]).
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
//! to run ([`commit_line`]). In a box that says `commit: batched`, `add`, `now`, `edit` and `close` of
//! a session record the write instead ([`record_or_commit`]) and the answer is the key and
//! [`PENDING`]; `codescout box flush` commits it.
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

use super::batch;
use super::door::LibrarianDoor;
use super::read::{resolve, rows, Row};
use super::record::{
    changed_files, commit_line, record_or_commit, say_not_recorded, Landing, Lock, Recorder, Step,
    Writes, PENDING,
};
use super::run_verb::{commit_reason, conclude, files_in, VerbRun};
use crate::cli::hot_view::{one_line, Outcome};
use crate::cli::text_fields::{
    apply_text, check_stdin_use, find_control_escape, guard_refusal, parse_error_hint, read_source,
    TextArg,
};
use crate::librarian::lifecycle::collection::{load_collection, load_collection_lenient};
use crate::librarian::lifecycle::schema::CommitMode;
use crate::memory::intent::boxes::{
    box_close_with, box_edit, box_now, box_write_runs_in_a_worktree, file_entry, linked_worktree,
    normalise, DocDoor, LinkedWorktree, LiveDuplicate, NewBoxEntry,
};
use crate::memory::intent::decisions::{box_reaffirm, box_supersede, file_decision};
use crate::tools::RecoverableError;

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
    /// Each `--anchor TARGET`, in the order given.
    anchors: Vec<String>,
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
pub(super) fn text_arg(args: &[String], i: usize) -> Result<TextArg, String> {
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

/// The target after the `--anchor` at `args[i]`, or why it is refused.
fn anchor_arg(args: &[String], i: usize) -> Result<String, String> {
    match args.get(i + 1) {
        Some(target) if !target.starts_with("--") && !target.trim().is_empty() => {
            Ok(target.clone())
        }
        _ => Err("`--anchor` needs a target: --anchor path, --anchor path#symbol or --anchor doc.md#heading".to_string()),
    }
}

/// The refusal of `--project` after the box key: it is a flag of `box`, before the key.
pub(super) fn project_flag(verb: &str) -> String {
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
            "--anchor" => {
                a.anchors.push(anchor_arg(args, i)?);
                i += 2;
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
    /// The `--anchor` targets; only a decision takes them.
    anchors: Vec<String>,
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
        anchors: Vec::new(),
    })
}

/// The entry `args` and `stdin` describe, or the refusal of the input.
fn parse(args: &[String], stdin: &mut dyn Read) -> Result<AddEntry, Refusal> {
    let a = add_args(args)?;
    let mut entry = entry_of(&input_of(&a.source(), stdin)?)?;
    entry.anchors = a.anchors;
    Ok(entry)
}

/// The refusal of a box write whose checkout is a linked worktree, naming the main checkout.
pub(super) fn worktree_refusal(key: &str, verb: &str, wt: &LinkedWorktree) -> Refusal {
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
/// [`worktree_refusal`] as the text of one `NOT DONE`: the reason, then the hint on the next line.
pub(super) fn worktree_refusal_text(key: &str, verb: &str, wt: &LinkedWorktree) -> String {
    let r = worktree_refusal(key, verb, wt);
    match r.hint {
        Some(hint) => format!("{}\n{hint}", r.reason),
        None => r.reason,
    }
}

/// The refusal of a box write at `root` that cannot run there, or `None` when it can (E6a-R7): a
/// root that is no linked worktree writes as always; a linked worktree writes where the write gate
/// is open and the box `key` is not batched ([`box_write_runs_in_a_worktree`]), and is refused
/// naming the main checkout ([`worktree_refusal`]) otherwise. The gate is read without opening the
/// context, so a refusal never opens one ([`write_gate_is_open`]).
///
/// An unbatched `commit: new-entries` add made in a worktree commits on the worktree's own branch:
/// its commit step runs git in the verb's root (`commit_new_entries`), and an unbatched write
/// records nothing outside the checkout (a batched box's pending records are the state directory
/// the refusal protects).
pub(super) fn worktree_write_refusal(root: &Path, key: &str, verb: &str) -> Option<Refusal> {
    worktree_write_refusal_with(
        root,
        key,
        verb,
        crate::librarian::derived_writes_off_in_env(),
    )
}

/// [`worktree_write_refusal`] with the rollback switch (`writes_off`) given, so a test sets it
/// without touching the environment.
pub(super) fn worktree_write_refusal_with(
    root: &Path,
    key: &str,
    verb: &str,
    writes_off: bool,
) -> Option<Refusal> {
    let wt = linked_worktree(root)?;
    if box_write_runs_in_a_worktree(write_gate_is_open(&wt, writes_off), root, key) {
        return None;
    }
    Some(worktree_refusal(key, verb, &wt))
}

/// The write gate of [`derived_writes_open`](crate::librarian::tools::derived_writes_open) for a
/// command-line call in the linked worktree `wt`, decided before the context exists: the rollback
/// switch is not set (`writes_off`) and the checkout has opted in to the derived index
/// ([`opted_in`](crate::librarian::derived::guard::opted_in), the test `derived_checkout` makes). A
/// checkout whose opt-in cannot be read has not shown one: the gate is closed, as it is for a write
/// on the context.
fn write_gate_is_open(wt: &LinkedWorktree, writes_off: bool) -> bool {
    if writes_off {
        return false;
    }
    match crate::librarian::derived::guard::opted_in(&wt.checkout) {
        Ok(opted_in) => opted_in,
        Err(e) => {
            tracing::warn!(
                "a box write in a worktree is refused: the opt-in could not be read: {e:#}"
            );
            false
        }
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
/// The answer of a `now`, `edit` or `close` that wrote and recorded: the key of the entry and the
/// pending line (`--json`: `"commit": null` and `"pending": true`).
fn pending_answer(json: bool, key: &str, entry_key: &str, rel: &str) -> Outcome {
    let stdout = if json {
        format!(
            "{}\n",
            json!({"done": true, "box": key, "key": entry_key, "path": rel, "commit": null, "pending": true})
        )
    } else {
        format!("{entry_key}\n{PENDING}\n")
    };
    Outcome { code: 0, stdout }
}

/// `codescout box <key> add <args>` in the checkout `root`, through the librarian door: refuse a
/// linked worktree where the write cannot run there ([`worktree_write_refusal`]), read the input,
/// open the context of `cli::open_ctx`, take the project write lock once for every door call, and
/// file the entry ([`file`]). What the commit step did goes to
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
    if let Some(r) = worktree_write_refusal(root, key, "add") {
        return Ok(refused(json, &r));
    }
    let entry = match parse(args, stdin) {
        Ok(entry) => entry,
        Err(r) => return Ok(refused(json, &r)),
    };
    let ctx = context_of(root).await?;
    let _lock = crate::cli::write_lock::take(&ctx, &format!("box {key} add")).await?;
    let door = LibrarianDoor::new(&ctx)?;
    Ok(file(
        &door,
        key,
        &entry,
        json,
        &mut std::io::stderr(),
        reason,
        rec,
    )
    .await)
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
    let filed = if entry.anchors.is_empty() {
        file_entry(door, key, &new).await
    } else {
        file_decision(door, key, &new, &entry.anchors).await
    };
    let created = match filed {
        Ok(created) => created,
        Err(e) => return refused(json, &refusal_of(e)),
    };
    // The old catalog names the file by `abs_path`, the derived path of an opted-in checkout by its
    // git-root-relative `rel_path` only (E4c-2): `created_path` reads either.
    let abs = crate::memory::intent::boxes::created_path(root, &created);
    let abs = abs.as_str();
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
    let mut pending = false;
    let code = match plan {
        Some((dir, schema, before)) => {
            let run = VerbRun {
                code: 0,
                created: vec![rel.clone()],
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
                    say_not_recorded(notes, key, "add", &why, std::slice::from_ref(&rel));
                    0
                }
                Step::Line => 0,
            }
        }
        None => 0,
    };
    let stdout = match (json, pending) {
        (true, false) => format!(
            "{}\n",
            json!({"done": true, "box": key, "key": entry_key, "path": rel})
        ),
        (true, true) => format!(
            "{}\n",
            json!({"done": true, "box": key, "key": entry_key, "path": rel, "pending": true})
        ),
        (false, false) => format!("{entry_key}\n"),
        (false, true) => format!("{entry_key}\n{PENDING}\n"),
    };
    Outcome { code, stdout }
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
pub(super) fn lands_elsewhere(all: &[Row<'_>], row: &Row<'_>) -> Option<Refusal> {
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
/// `close` of an entry that is closed already is refused by [`box_close_with`], naming its status.
/// A box that cannot be read whole is left to the box function, which refuses it in its own words.
/// Nothing is committed: the answer is the key of the entry and the one `git add … && git commit …`
/// line to run ([`commit_line`]).
async fn rewrite(
    door: &dyn DocDoor,
    key: &str,
    entry: &str,
    change: &Change,
    json: bool,
    rec: &Recorder,
    notes: &mut dyn Write,
) -> Outcome {
    let root = door.root();
    let (subject, located, plan) = match load_collection_lenient(root, key) {
        Ok(loaded) if loaded.unread.is_empty() => {
            let all = rows(&loaded);
            let row = match resolve(&all, entry, key) {
                Ok(row) => row,
                Err(why) => return refused(json, &Refusal::new(why)),
            };
            if let Some(r) = lands_elsewhere(&all, row) {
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
            (
                row.node.meta.title.clone(),
                Some((row.node.key.to_string(), row.node.rel_path.clone())),
                plan,
            )
        }
        _ => (entry.to_string(), None, None),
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
    let verb = change.verb().name();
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
            };
            match pre {
                None => record_or_commit(&landing, Writes::Changed(&[])),
                Some(Ok(pre)) => {
                    let files = changed_files(root, &rel, pre);
                    record_or_commit(&landing, Writes::Changed(&files))
                }
                Some(Err(e)) => Step::NotRecorded(format!("{e:#}")),
            }
        }
        None => Step::Line,
    };
    match step {
        Step::Pending => pending_answer(json, key, &entry_key, &rel),
        Step::NotRecorded(why) => {
            say_not_recorded(notes, key, verb, &why, std::slice::from_ref(&rel));
            changed(json, key, verb, &entry_key, &[rel.as_str()], Value::Null)
        }
        // `Commit` is for new files: a changed entry is never committed here.
        Step::Line | Step::Commit(_) => {
            changed(json, key, verb, &entry_key, &[rel.as_str()], Value::Null)
        }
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
fn changed(
    json: bool,
    key: &str,
    verb: &str,
    entry_key: &str,
    rels: &[&str],
    extra: Value,
) -> Outcome {
    let commit = commit_line(key, verb, entry_key, rels);
    let path = rels.first().copied().unwrap_or_default();
    let with_extra = |mut v: Value| {
        if let (Value::Object(map), Value::Object(more)) = (&mut v, &extra) {
            map.extend(more.clone());
        }
        v
    };
    let stdout = match (json, &commit) {
        (true, Ok(line)) => format!(
            "{}\n",
            with_extra(
                json!({"done": true, "box": key, "key": entry_key, "path": path, "commit": line})
            )
        ),
        (true, Err(why)) => format!(
            "{}\n",
            with_extra(
                json!({"done": true, "box": key, "key": entry_key, "path": path, "commit": null, "commit_not_printed": why})
            )
        ),
        (false, Ok(line)) => format!("{entry_key}\n{line}\n"),
        (false, Err(why)) => format!("{entry_key}\nno commit line: {why}\n"),
    };
    Outcome { code: 0, stdout }
}

/// `close` through `door` with `args` (the arguments after the verb) and `stdin`, as [`close`] runs it
/// after the context is open, for a session with no id: the box tests of `promote` run the command
/// line that a refusal prints through it.
#[cfg(test)]
pub(super) async fn close_through(
    door: &dyn DocDoor,
    key: &str,
    args: &[String],
    stdin: &str,
    json: bool,
) -> Outcome {
    let mut notes = Vec::new();
    match rewrite_args(RewriteVerb::Close, args, &mut stdin.as_bytes()) {
        Ok((entry, change)) => {
            rewrite(
                door,
                key,
                &entry,
                &change,
                json,
                &Recorder::none(),
                &mut notes,
            )
            .await
        }
        Err(r) => refused(json, &r),
    }
}

/// `codescout box <key> <verb> <args>` for `now`, `edit` and `close` in the checkout `root`: refuse
/// a linked worktree where the write cannot run there ([`worktree_write_refusal`]), read the input,
/// open the context, take the project write lock once for every door call and change the entry
/// ([`rewrite`]).
async fn rewrite_run(
    root: &Path,
    key: &str,
    verb: RewriteVerb,
    args: &[String],
    json: bool,
    stdin: &mut dyn Read,
    rec: &Recorder,
) -> Result<Outcome> {
    let name = verb.name();
    if let Some(r) = worktree_write_refusal(root, key, name) {
        return Ok(refused(json, &r));
    }
    let (entry, change) = match rewrite_args(verb, args, stdin) {
        Ok(parsed) => parsed,
        Err(r) => return Ok(refused(json, &r)),
    };
    let ctx = context_of(root).await?;
    let _lock = crate::cli::write_lock::take(&ctx, &format!("box {key} {name}")).await?;
    let door = LibrarianDoor::new(&ctx)?;
    Ok(rewrite(
        &door,
        key,
        &entry,
        &change,
        json,
        rec,
        &mut std::io::stderr(),
    )
    .await)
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
    rec: &Recorder,
) -> Result<Outcome> {
    rewrite_run(root, key, RewriteVerb::Now, args, json, stdin, rec).await
}

/// `codescout box <key> edit <entry> …`: replace the one occurrence of `old` in the entry.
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

/// The arguments of `supersede` and `reaffirm`, before any input is read.
#[derive(Debug, Default, PartialEq, Eq)]
struct DecisionArgs {
    /// `supersede`: the keys of the decisions it replaces. `reaffirm`: the one entry.
    names: Vec<String>,
    title: Option<String>,
    anchors: Vec<String>,
    texts: Vec<TextArg>,
    encoded: bool,
    /// `supersede` only: the argument that starts with `{`.
    json: Option<String>,
}

/// Read the arguments of `supersede` (`supersede` is true) or `reaffirm`: the names, `--anchor`
/// (repeatable), `--text`, `--encoded`, and for `supersede` also `--title` and one JSON object. A
/// flag given twice, a flag without its value, a flag the verb does not have, `--project` and any
/// other argument are refused.
fn decision_args(supersede: bool, args: &[String]) -> Result<DecisionArgs, String> {
    let name = if supersede { "supersede" } else { "reaffirm" };
    let mut a = DecisionArgs::default();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--title" if supersede => {
                let value = args
                    .get(i + 1)
                    .ok_or_else(|| format!("`{arg}` needs a value"))?;
                if a.title.is_some() {
                    return Err(format!("`{arg}` is given twice; give it once"));
                }
                a.title = Some(value.clone());
                i += 2;
            }
            "--text" => {
                a.texts.push(text_arg(args, i)?);
                i += 3;
            }
            "--anchor" => {
                a.anchors.push(anchor_arg(args, i)?);
                i += 2;
            }
            "--encoded" => {
                a.encoded = true;
                i += 1;
            }
            "--project" => return Err(project_flag(name)),
            flag if flag.starts_with("--") => {
                return Err(format!("`{flag}` is not a flag of `{name}`"));
            }
            _ if supersede && arg.trim_start().starts_with('{') && a.json.is_none() => {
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
            "`supersede` needs the key of the decision it replaces: codescout box <key> supersede \
             <old>... --title T --text body -"
                .to_string()
        } else {
            "`reaffirm` needs an entry: codescout box <key> reaffirm <entry> …; <entry> is a key, a \
             fragment of a key or a title"
                .to_string()
        });
    }
    if !supersede && a.names.len() > 1 {
        return Err(format!(
            "unexpected argument(s): {}",
            a.names[1..].join(" ")
        ));
    }
    Ok(a)
}

/// The decision `supersede` files, as its input gave it.
#[derive(Debug, Clone, PartialEq)]
struct Successor {
    title: String,
    body: String,
    fields: Option<Value>,
}

/// The successor of `obj`: a `title`, an optional `body` (the `**Supersedes:**` lines stand above
/// it, so a supersession may have none) and optional `fields`.
fn successor_of(obj: &Map<String, Value>) -> Result<Successor, Refusal> {
    if let Some(other) = obj
        .keys()
        .find(|k| !matches!(k.as_str(), "title" | "body" | "fields"))
    {
        return Err(Refusal::new(format!(
            "`{other}` is not a key of a supersession; the keys are: title, body, fields (the kind \
             is `decision`, and `--anchor` gives the anchors)"
        )));
    }
    let title = match obj.get("title") {
        Some(Value::String(s)) if !s.trim().is_empty() => s.trim().to_string(),
        _ => {
            return Err(Refusal::new(
                "`title` is missing or empty; give the new decision a title: --title T",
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
    Ok(Successor {
        title,
        body,
        fields,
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
/// in the checkout `root`: refuse a linked worktree where the write cannot run there
/// ([`worktree_write_refusal`]), read the input, open the context, take the project write lock
/// once for every door call and run [`supersede_through`]. The last parameter
/// is the one of [`add`], which a failed commit step fills; `supersede` commits nothing.
pub async fn supersede(
    root: &Path,
    key: &str,
    args: &[String],
    json: bool,
    stdin: &mut dyn Read,
    _reason: &mut String,
) -> Result<Outcome> {
    if let Some(r) = worktree_write_refusal(root, key, "supersede") {
        return Ok(refused(json, &r));
    }
    let parsed = decision_args(true, args)
        .map_err(Refusal::from)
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
            let successor = successor_of(&input_of(&src, stdin)?)?;
            Ok((a.names, a.anchors, successor))
        });
    let (names, anchors, successor) = match parsed {
        Ok(parsed) => parsed,
        Err(r) => return Ok(refused(json, &r)),
    };
    let ctx = context_of(root).await?;
    let _lock = crate::cli::write_lock::take(&ctx, &format!("box {key} supersede")).await?;
    let door = LibrarianDoor::new(&ctx)?;
    Ok(supersede_through(&door, key, &names, &anchors, &successor, json).await)
}

/// `supersede` through `door` ([`box_supersede`]). Nothing is committed: the answer is the key of
/// the new decision and the one `git add … && git commit …` line that commits every file written,
/// the new decision first and then each decision it closed.
async fn supersede_through(
    door: &dyn DocDoor,
    key: &str,
    olds: &[String],
    anchors: &[String],
    successor: &Successor,
    json: bool,
) -> Outcome {
    let entry = NewBoxEntry {
        kind: None,
        title: &successor.title,
        body: &successor.body,
        status: None,
        fields: successor.fields.as_ref(),
    };
    let olds: Vec<&str> = olds.iter().map(String::as_str).collect();
    let done = match box_supersede(door, key, &olds, &entry, anchors).await {
        Ok(done) => done,
        Err(e) => return refused(json, &refusal_of(e)),
    };
    let new_key = done["key"].as_str().unwrap_or_default();
    let new_rel = done["rel_path"].as_str().unwrap_or_default();
    let closed = done["closed"].as_array().cloned().unwrap_or_default();
    let rels: Vec<&str> = std::iter::once(new_rel)
        .chain(closed.iter().filter_map(|c| c["rel_path"].as_str()))
        .collect();
    changed(
        json,
        key,
        "supersede",
        new_key,
        &rels,
        json!({"closed": closed, "anchors": done["anchors"]}),
    )
}

/// `codescout box <key> reaffirm <entry> [--anchor TARGET]... [--text reason -]` in the checkout
/// `root`: refuse a linked worktree where the write cannot run there ([`worktree_write_refusal`]),
/// read the input, open the context, take the project write lock once for every door call and run
/// [`reaffirm_through`].
pub async fn reaffirm(
    root: &Path,
    key: &str,
    args: &[String],
    json: bool,
    stdin: &mut dyn Read,
    _reason: &mut String,
) -> Result<Outcome> {
    if let Some(r) = worktree_write_refusal(root, key, "reaffirm") {
        return Ok(refused(json, &r));
    }
    let parsed = decision_args(false, args)
        .map_err(Refusal::from)
        .and_then(|a| {
            let reason = reason_of_args(&a, stdin)?;
            Ok((a.names[0].clone(), a.anchors, reason))
        });
    let (entry, anchors, reason) = match parsed {
        Ok(parsed) => parsed,
        Err(r) => return Ok(refused(json, &r)),
    };
    let ctx = context_of(root).await?;
    let _lock = crate::cli::write_lock::take(&ctx, &format!("box {key} reaffirm")).await?;
    let door = LibrarianDoor::new(&ctx)?;
    Ok(reaffirm_through(&door, key, &entry, &anchors, reason.as_deref(), json).await)
}

/// The key that `reaffirm` hands the box function for `entry`: the entry as `show` names it
/// ([`resolve`]), which must not be archived (a write changes the entries that are not in
/// `archive/`). A decision whose `anchors` list does not read is not an entry to `resolve`, so a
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
        Ok(row) if row.node.archived => Err(Refusal {
            reason: format!(
                "the entry {} is archived; a write changes the entries that are not in archive/",
                row.node.key
            ),
            hint: Some(format!(
                "an archived decision is replaced, not reaffirmed: codescout box {key} supersede {} \
                 --title <title> --text body -",
                row.node.key
            )),
        }),
        Ok(row) => Ok(row.node.key.to_string()),
        Err(why) => {
            let wanted = entry.trim().to_lowercase();
            let stems: Vec<String> = super::read::unparsed_only(&loaded)
                .into_iter()
                .filter(|p| !p.contains("/archive/"))
                .map(|p| {
                    let name = p.rsplit('/').next().unwrap_or(p);
                    name.strip_suffix(".md").unwrap_or(name).to_string()
                })
                .collect();
            let exact: Vec<&String> = stems.iter().filter(|s| **s == wanted).collect();
            let fits: Vec<&String> = stems.iter().filter(|s| s.contains(&wanted)).collect();
            match (exact.as_slice(), fits.as_slice()) {
                ([one], _) | ([], [one]) if !wanted.is_empty() => Ok((*one).clone()),
                _ => Err(Refusal::new(why)),
            }
        }
    }
}

/// `reaffirm` through `door` ([`box_reaffirm`]). Nothing is committed: the answer is the key of the
/// entry and the one `git add … && git commit …` line to run.
async fn reaffirm_through(
    door: &dyn DocDoor,
    key: &str,
    entry: &str,
    anchors: &[String],
    reason: Option<&str>,
    json: bool,
) -> Outcome {
    let subject = match reaffirm_subject(door.root(), key, entry) {
        Ok(subject) => subject,
        Err(r) => return refused(json, &r),
    };
    let done = match box_reaffirm(door, key, &subject, Some(anchors), reason).await {
        Ok(done) => done,
        Err(e) => return refused(json, &refusal_of(e)),
    };
    let entry_key = done["key"].as_str().unwrap_or_default();
    let rel = done["rel_path"].as_str().unwrap_or_default();
    changed(
        json,
        key,
        "reaffirm",
        entry_key,
        &[rel],
        json!({"anchors": done["anchors"]}),
    )
}

#[cfg(test)]
mod tests {
    use super::super::batch::{self, BatchRecord, Blob};
    use super::super::tests::Repo;
    use super::*;
    use crate::librarian::lifecycle::anchor::Anchor;
    use std::path::PathBuf;
    use std::sync::Mutex;
    use std::time::Duration;

    /// A door that records each input and answers `create` by writing the entry file, as `doc`
    /// does, with the key `<n>-<title words>`, and `get` and `update` of an entry file by reading
    /// and rewriting its body. Every other action is refused.
    struct FakeDoor {
        root: PathBuf,
        calls: Mutex<Vec<Value>>,
        /// The `(id, anchors rendered)` of each `set_anchors` call.
        anchors: Mutex<Vec<(String, Vec<String>)>>,
        /// Whether an update to the status `done` moves the file into `archive/`.
        archives: bool,
    }
    impl FakeDoor {
        fn new(r: &Repo) -> FakeDoor {
            FakeDoor {
                root: std::fs::canonicalize(r.path()).unwrap(),
                calls: Mutex::new(Vec::new()),
                anchors: Mutex::new(Vec::new()),
                archives: false,
            }
        }
        /// A door that archives an entry closed as `done`.
        fn archiving(r: &Repo) -> FakeDoor {
            FakeDoor {
                archives: true,
                ..FakeDoor::new(r)
            }
        }

        fn anchors(&self) -> Vec<(String, Vec<String>)> {
            self.anchors.lock().unwrap().clone()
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
            if self.archives && input["patch"]["status"].as_str() == Some("done") {
                let to = self.root.join("docs/trackers/ledgers/k/archive");
                std::fs::create_dir_all(&to).unwrap();
                std::fs::rename(&path, to.join(path.file_name().unwrap())).unwrap();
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
        let out = match parse(&strings(args), &mut stdin.as_bytes()) {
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
            &Recorder::none(),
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
        assert_eq!(files, "docs/trackers/ledgers/k/2026-11-21-cache-policy.md");
        assert!(notes.starts_with("committed "), "{notes}");
    }

    // ---- a batched box records its writes instead of committing them ----------------------------

    const BATCHED_README: &str = "---\ntitle: K\nentry_kinds: [finding]\nstatuses: {open: open, blocked: blocked, done: terminal}\ninitial_status: open\ncommit: batched\n---\nThe readme body.\n";

    /// The box `k` with `commit: batched` and no entry, all committed.
    fn batched_box() -> Repo {
        let r = box_k(&["finding"], false);
        r.write("docs/trackers/ledgers/k/readme.md", BATCHED_README);
        committed(&r);
        r
    }

    /// [`batched_box`] with the live entry `2026-11-05-cache-policy` (`body`), all committed.
    fn batched_box_with_cache(body: &str) -> Repo {
        let r = box_k(&["finding"], false);
        r.write("docs/trackers/ledgers/k/readme.md", BATCHED_README);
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
    fn rec(sid: &str) -> Recorder {
        Recorder::new(Some(sid.to_string()), None)
    }

    /// Every record of the repository of `door`, oldest first.
    fn records(door: &FakeDoor) -> Vec<BatchRecord> {
        let set = batch::read_records(door.root()).unwrap();
        assert!(set.torn.is_empty(), "{:?}", set.torn);
        let mut all: Vec<BatchRecord> = set.by_session.into_values().flatten().collect();
        all.sort_by(|a, b| a.at.cmp(&b.at));
        all
    }

    /// The blob that git makes of the working file `rel`.
    fn blob(r: &Repo, rel: &str) -> Blob {
        Blob::Id(git(r.path(), &["hash-object", rel]))
    }

    /// The blob that `HEAD` holds at `rel`.
    fn head_blob_of(r: &Repo, rel: &str) -> Blob {
        Blob::Id(git(r.path(), &["rev-parse", &format!("HEAD:{rel}")]))
    }

    const NEW_ENTRY: &str = "docs/trackers/ledgers/k/2026-11-21-cache-policy.md";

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
                "done": true, "box": "k", "key": "2026-11-05-cache-policy", "path": CACHE,
                "commit": null, "pending": true,
            })
        );
        assert_eq!(records(&door).len(), 3);
    }

    // mutation: `changed_files` records the old path only.
    #[tokio::test]
    async fn close_into_archive_records_the_old_path_removed_and_the_new_path_created() {
        let r = batched_box_with_cache(GOAL_AND_NOW);
        let before = head_blob_of(&r, CACHE);
        let door = FakeDoor::archiving(&r);
        let (out, notes) =
            rewrite_as(&door, &rec("s1"), "close", &["cache", "done"], "", false).await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        assert!(out.stdout.ends_with(&format!("{PENDING}\n")), "{out:?}");
        let archived = "docs/trackers/ledgers/k/archive/2026-11-05-cache-policy.md";
        assert!(!r.path().join(CACHE).exists() && r.path().join(archived).is_file());
        let recs = records(&door);
        assert_eq!(recs.len(), 2, "{recs:?}");
        assert_eq!(recs[0].path, CACHE);
        assert_eq!((&recs[0].pre, &recs[0].post), (&before, &Blob::Absent));
        assert_eq!(recs[1].path, archived);
        assert_eq!(
            (&recs[1].pre, &recs[1].post),
            (&Blob::Absent, &blob(&r, archived))
        );
        assert!(recs.iter().all(|x| x.verb == "close" && x.session == "s1"));
    }
    // mutation: `changed_files` builds the archive path from the folder of the entry, not by the rule.
    #[tokio::test]
    async fn close_of_an_entry_in_a_grouping_folder_records_the_archive_path_of_the_naming_rule() {
        use crate::librarian::lifecycle::{layout::place, naming::archive_rel_path};
        let r = box_k(&["finding"], false);
        r.write("docs/trackers/ledgers/k/readme.md", BATCHED_README);
        entry_with(
            &r,
            "2026/2026-11-05-cache-policy",
            "Cache policy",
            "open",
            false,
            GOAL_AND_NOW,
        );
        committed(&r);
        let old = "docs/trackers/ledgers/k/2026/2026-11-05-cache-policy.md";
        let door = FakeDoor::archiving(&r);
        let (out, notes) =
            rewrite_as(&door, &rec("s1"), "close", &["cache", "done"], "", false).await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        // Grouping subfolders flatten into the collection's `archive/`.
        let want = archive_rel_path(old, &place(old).unwrap().unwrap()).unwrap();
        assert_eq!(
            want,
            "docs/trackers/ledgers/k/archive/2026-11-05-cache-policy.md"
        );
        assert!(r.path().join(&want).is_file() && !r.path().join(old).exists());
        let recs = records(&door);
        let paths: Vec<&str> = recs.iter().map(|x| x.path.as_str()).collect();
        assert_eq!(paths, [old, want.as_str()], "{recs:?}");
        assert_eq!(recs[1].pre, Blob::Absent);
        assert_eq!(recs[1].post, blob(&r, &want));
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
        let out = rewrite_through(&door, "now", &["cache", "{\"text\": \"x\"}"], "", false).await;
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
            &["cache", "{\"text\": \"x\"}"],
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

    // mutation: a failed record turns a written entry into a refusal or an error exit.
    #[tokio::test]
    async fn a_failed_record_is_said_on_stderr_and_the_written_entry_stays_a_success() {
        let r = batched_box_with_cache(GOAL_AND_NOW);
        // A file where the record folder's parent should be: the record cannot be written.
        r.write(".codescout/state", "not a folder\n");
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
        let filed = "docs/trackers/ledgers/k/2026-11-21-retry-budget.md";
        let line = commit_line("k", "add", "2026-11-21-retry-budget", &[filed]).unwrap();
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
        rewrite_as(door, &Recorder::none(), verb, args, stdin, json)
            .await
            .0
    }

    /// [`rewrite_through`] for the session of `rec`, with what went to stderr.
    async fn rewrite_as(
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
        let out = match rewrite_args(verb, &strings(args), &mut stdin.as_bytes()) {
            Ok((entry, change)) => rewrite(door, "k", &entry, &change, json, rec, &mut notes).await,
            Err(r) => refused(json, &r),
        };
        (out, String::from_utf8(notes).unwrap())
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
            &Recorder::none(),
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
            &Recorder::none(),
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

        let line = commit_line("k", "now", "2026-11-05-a", &[rel]).unwrap();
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
        let out = changed(false, "k", "now", entry, &[rel], Value::Null);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.starts_with("e\nf\nno commit line: "), "{out:?}");
        assert!(!out.stdout.contains("git "), "no broken line: {out:?}");
        let out = changed(true, "k", "now", entry, &[rel], Value::Null);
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
                    .contains("`edit` changes what a closed entry says")
                    && out.stdout.contains("doc(action=\"update\""),
                "the hint names what works instead: {out:?}"
            );
            assert_eq!(file_text(&r, file), before, "{status}: nothing was written");
        }
        // The refusal is the box function's, raised before the entry is read for a write: the door
        // is not asked at all, so it saw no `get` and no `update`.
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
            &Recorder::none(),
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

    // ---- `supersede`, `reaffirm` and `add --anchor` -----------------------------------------------

    /// The box `k` with the kinds `decision` and `finding`, and `superseded` as a terminal status.
    fn decision_box() -> Repo {
        let r = Repo::new();
        r.write(
            "docs/trackers/ledgers/k/readme.md",
            "---\ntitle: K\nentry_kinds: [decision, finding]\nstatuses: {open: open, done: terminal, superseded: terminal}\ninitial_status: open\n---\nThe readme body.\n",
        );
        r.write("src/a.rs", "pub fn a() {}\n");
        r
    }

    /// A decision file of the box `k`, `anchors` being frontmatter lines (newline-terminated).
    fn decision_entry(r: &Repo, name: &str, title: &str, anchors: &str, body: &str) -> String {
        let rel = format!("docs/trackers/ledgers/k/{name}.md");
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

    fn files_of_box_k(r: &Repo) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(r.path().join("docs/trackers/ledgers/k"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn add_takes_anchor_flags_in_order_and_refuses_one_with_no_target() {
        let a = add_args(&strings(&[
            "--title",
            "T",
            "--anchor",
            "src/a.rs#f",
            "--anchor",
            "docs/x.md#Head",
        ]))
        .unwrap();
        assert_eq!(a.anchors, ["src/a.rs#f", "docs/x.md#Head"]);
        for args in [&["--anchor"][..], &["--anchor", "--title", "T"][..]] {
            let why = add_args(&strings(args)).unwrap_err();
            assert!(why.contains("`--anchor` needs a target"), "{why}");
        }
        let entry = parse(
            &strings(&[
                "--title", "T", "--text", "body", "-", "--anchor", "src/a.rs",
            ]),
            &mut "b\n".as_bytes(),
        )
        .unwrap();
        assert_eq!(entry.anchors, ["src/a.rs"]);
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
            out.stdout
                .starts_with("NOT DONE — `--anchor` is only for an entry of kind `decision`")
                && out.stdout.contains("kind `finding`"),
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

    /// On an opted-in checkout `doc(create)` answers with `key` and `rel_path` only (E4c-2): the
    /// anchors of `add --kind decision --anchor` are written by the old catalog's id of the new
    /// file, which `created_old_id` derives from its path.
    // mutation: take the id for `set_anchors` from `created["id"]` only (it is empty).
    #[tokio::test]
    async fn add_with_an_anchor_on_an_opted_in_checkout_writes_the_anchors_by_the_old_id() {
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
        let file = door
            .inner
            .root
            .join(format!("docs/trackers/ledgers/k/{key}.md"));
        assert!(file.is_file(), "{out:?}");
        let anchors = door.inner.anchors();
        assert_eq!(anchors.len(), 1, "{anchors:?}");
        assert_eq!(
            anchors[0].0,
            crate::librarian::ids::artifact_id_from_abs(&file),
            "the anchors go to the new file's old id: {anchors:?}"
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
            &strings(&[
                "--title", "Pick a", "--kind", "decision", "--text", "body", "-", "--anchor",
                "src/a.rs",
            ]),
            &mut "We pick a.\n".as_bytes(),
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
        )
        .unwrap();
        assert_eq!(a.names, ["old-one", "old-two"]);
        assert_eq!(a.title.as_deref(), Some("T"));
        assert_eq!(a.anchors, ["src/a.rs"]);
        let a = decision_args(true, &strings(&["old", "{\"title\": \"T\"}"])).unwrap();
        assert_eq!(a.names, ["old"]);
        assert_eq!(a.json.as_deref(), Some("{\"title\": \"T\"}"));
        let a = decision_args(
            false,
            &strings(&["the-entry", "--anchor", "x", "--text", "reason", "-"]),
        )
        .unwrap();
        assert_eq!(a.names, ["the-entry"]);

        for (supersede, args, says) in [
            (true, &[][..], "needs the key of the decision it replaces"),
            (false, &[][..], "needs an entry"),
            (false, &["a", "b"][..], "unexpected argument(s): b"),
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
            (true, &["a", "--title"][..], "`--title` needs a value"),
            (
                true,
                &["a", "--title", "T", "--title", "U"][..],
                "given twice",
            ),
            (
                false,
                &["a", "--project", "p"][..],
                "--project is not a flag of `reaffirm`",
            ),
        ] {
            let why = decision_args(supersede, &strings(args)).unwrap_err();
            assert!(why.contains(says), "{args:?}: {why}");
        }
    }

    #[test]
    fn the_reason_of_reaffirm_is_the_one_text_field_reason() {
        let a = decision_args(false, &strings(&["e", "--text", "reason", "-"])).unwrap();
        assert_eq!(
            reason_of_args(&a, &mut "still holds\n".as_bytes())
                .unwrap()
                .as_deref(),
            Some("still holds\n")
        );
        let a = decision_args(false, &strings(&["e"])).unwrap();
        assert_eq!(reason_of_args(&a, &mut "".as_bytes()).unwrap(), None);
        let a = decision_args(false, &strings(&["e", "--text", "why", "-"])).unwrap();
        let r = reason_of_args(&a, &mut "x".as_bytes()).unwrap_err();
        assert!(
            r.reason.contains("`why` is not a field of `reaffirm`"),
            "{r:?}"
        );
        let a = decision_args(false, &strings(&["e", "--text", "reason", "-"])).unwrap();
        let r = reason_of_args(&a, &mut "  \n".as_bytes()).unwrap_err();
        assert!(r.reason.contains("the reason is empty"), "{r:?}");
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
        };

        let out = supersede_through(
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
        let new_rel = format!("docs/trackers/ledgers/k/{new_key}.md");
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
        let out = supersede_through(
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

    /// On an opted-in checkout `doc(create)` answers with `key` and `rel_path` only (E4c-2):
    /// `supersede` still names the new decision's path in its commit line, labels the old one
    /// with its key, and writes the anchors by the new file's old id.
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
        };

        let out = supersede_through(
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
        let new_key = lines[0];
        let new_rel = format!("docs/trackers/ledgers/k/{new_key}.md");
        assert_eq!(
            lines[1],
            format!(
                "git add -- {new_rel} {old_rel} && git commit -m 'docs(trackers): k: supersede {new_key}' -- {new_rel} {old_rel}"
            ),
            "{out:?}"
        );
        let anchors = door.inner.anchors();
        assert_eq!(anchors.len(), 1, "{anchors:?}");
        assert_eq!(
            anchors[0].0,
            crate::librarian::ids::artifact_id_from_abs(&door.inner.root.join(&new_rel)),
            "{anchors:?}"
        );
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
        };

        let out = supersede_through(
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
        let out =
            reaffirm_through(&door, "k", "keep-a", &[], Some("measured again\n"), false).await;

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

        // An entry that does not exist, and an archived one, are refused before any write.
        let out = reaffirm_through(&door, "k", "zzz-nothing", &[], None, false).await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.starts_with("NOT DONE — no entry matches"),
            "{out:?}"
        );
    }
    #[tokio::test]
    async fn reaffirm_of_an_archived_decision_is_refused_and_names_supersede() {
        let r = decision_box();
        r.write(
            "docs/trackers/ledgers/k/archive/2026-09-01-gone.md",
            "---\nentry_kind: decision\ntitle: Gone\nstatus: open\nstatus_since: 2026-09-01\ncreated: 2026-09-01\n---\nWe kept it.\n",
        );
        committed(&r);
        let door = FakeDoor::new(&r);

        let out = reaffirm_through(&door, "k", "2026-09-01-gone", &[], None, false).await;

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
        let out = reaffirm_through(&door, "k", "2026-09-01-gone", &[], None, true).await;
        let v: serde_json::Value = serde_json::from_str(&out.stdout).unwrap();
        assert!(
            v["hint"]
                .as_str()
                .is_some_and(|h| h.contains("supersede 2026-09-01-gone --title")),
            "{v}"
        );
        assert_eq!(files_of_box_k(&r), vec!["archive", "readme.md"]);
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
        let out = reaffirm_through(&door, "k", "keep-a", &[], None, false).await;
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
        let out =
            reaffirm_through(&door, "k", "keep-a", &["src/a.rs".to_string()], None, false).await;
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

    #[tokio::test]
    async fn supersede_and_reaffirm_in_a_linked_worktree_are_refused_naming_the_main_checkout() {
        let r = decision_box();
        decision_entry(&r, "2026-11-01-keep-a", "Keep a", "", "We keep a.\n");
        committed(&r);
        let wt = r.path().join("wt");
        git(r.path(), &["worktree", "add", "-q", wt.to_str().unwrap()]);
        let main = crate::util::fs::to_forward_slash(&std::fs::canonicalize(r.path()).unwrap());
        let mut reason = String::new();

        let out = supersede(
            &wt,
            "k",
            &strings(&["2026-11-01-keep-a", "--title", "T"]),
            false,
            &mut "".as_bytes(),
            &mut reason,
        )
        .await
        .unwrap();
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout
                .starts_with("NOT DONE — `codescout box k supersede` writes a box entry"),
            "{out:?}"
        );
        assert!(
            out.stdout.contains(&format!("main checkout {main}")),
            "{out:?}"
        );

        let out = reaffirm(
            &wt,
            "k",
            &strings(&["2026-11-01-keep-a"]),
            false,
            &mut "".as_bytes(),
            &mut reason,
        )
        .await
        .unwrap();
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout
                .starts_with("NOT DONE — `codescout box k reaffirm` writes a box entry"),
            "{out:?}"
        );
    }

    // ---- box writes from a linked worktree (E6a-R7) -----------------------------------------------

    const PICK_A: &str = "docs/trackers/ledgers/k/2026-11-01-pick-a.md";
    const PICK_B: &str = "docs/trackers/ledgers/k/2026-11-01-pick-b.md";

    /// `now`, `edit` or `close` through `door` with `args` and `stdin`, as [`rewrite_run`] runs it
    /// after the context is open.
    async fn rewrite_on(
        door: &dyn DocDoor,
        verb: RewriteVerb,
        args: &[&str],
        stdin: &str,
    ) -> Outcome {
        let mut notes = Vec::new();
        match rewrite_args(verb, &strings(args), &mut stdin.as_bytes()) {
            Ok((entry, change)) => {
                rewrite(
                    door,
                    "k",
                    &entry,
                    &change,
                    false,
                    &Recorder::none(),
                    &mut notes,
                )
                .await
            }
            Err(r) => refused(false, &r),
        }
    }

    /// The `NOT DONE` text of a box write refused in the linked worktree `wt` of `main`, for the
    /// verb `verb` of the box `k`, as the refusal words it today.
    fn worktree_refusal_output(wt: &Path, main: &Path, verb: &str) -> String {
        let slash = crate::util::fs::to_forward_slash;
        let (wt, main) = (slash(wt), slash(main));
        format!(
            "NOT DONE — `codescout box k {verb}` writes a box entry, and the checkout {wt} is a linked \
             worktree of the main checkout {main}: an entry written from a worktree is not \
             reachable from the next call, so box writes are refused here\n\
             run it in the main checkout: codescout box --project {main} k {verb} …; list, show \
             and `find <text>` read this worktree's box folder\n"
        )
    }

    /// E6a-R7: with the write gate open `now` in a linked worktree changes the worktree's entry, the
    /// main checkout's files stay as they were, and a list there shows the entry.
    // mutation: leave `worktree_write_refusal` refusing every linked worktree (the verb then stops
    // before the door); or let the door name the entry by the hash of the worktree's path.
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
            s.wt.join(format!("docs/trackers/ledgers/k/{key}.md"))
                .is_file(),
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
            format!("docs/trackers/ledgers/k/{key}.md")
        );
        assert_eq!(git(&s.wt, &["branch", "--show-current"]), "feat");
        assert_eq!(
            git(&s.main, &["rev-parse", "HEAD"]),
            main_head,
            "the main checkout's branch did not move"
        );
    }

    /// E6a-R7: a batched box keeps the refusal in a linked worktree of an opted-in checkout, on the
    /// verbs' own entry points, before any context is opened: the text is the one that names the
    /// main checkout. An unbatched box is let through by the same test.
    // mutation: drop the batched test from `worktree_write_refusal`.
    #[tokio::test]
    async fn a_batched_box_in_a_linked_worktree_is_still_refused() {
        use super::super::door::worktree_testkit::{session, snapshot};
        let s = session(Some("batched"), &[]);
        let (main_before, wt_before) = (snapshot(&s.main), snapshot(&s.wt));

        let mut reason = String::new();
        let out = add(
            &s.wt,
            "k",
            &strings(&["--title", "T", "--text", "body", "-"]),
            false,
            &mut "b\n".as_bytes(),
            &mut reason,
            &Recorder::none(),
        )
        .await
        .unwrap();
        assert_eq!(out.code, 2, "{out:?}");
        assert_eq!(out.stdout, worktree_refusal_output(&s.wt, &s.main, "add"));
        for verb in ["now", "edit", "close"] {
            let out = rewrite_run(
                &s.wt,
                "k",
                [RewriteVerb::Now, RewriteVerb::Edit, RewriteVerb::Close]
                    .into_iter()
                    .find(|v| v.name() == verb)
                    .unwrap(),
                &strings(&["Lock wait", "x"]),
                false,
                &mut "".as_bytes(),
                &Recorder::none(),
            )
            .await
            .unwrap();
            assert_eq!(out.stdout, worktree_refusal_output(&s.wt, &s.main, verb));
        }
        assert_eq!(snapshot(&s.main), main_before);
        assert_eq!(snapshot(&s.wt), wt_before);

        // The same checkout with an unbatched box: nothing refuses.
        let open = session(None, &[]);
        assert_eq!(
            worktree_write_refusal_with(&open.wt, "k", "add", false),
            None
        );
        assert_eq!(
            worktree_write_refusal_with(&s.wt, "k", "add", false),
            Some(worktree_refusal(
                "k",
                "add",
                &linked_worktree(&s.wt).expect("a linked worktree")
            ))
        );
    }

    /// E6a-R7: the refusal stays word for word where the write gate is closed: the rollback switch
    /// is set on an opted-in checkout, or the checkout has not opted in (the four refusal tests
    /// above run the verbs' entry points on one).
    #[tokio::test]
    async fn a_linked_worktree_on_a_checkout_that_has_not_opted_in_is_still_refused_naming_the_main_checkout(
    ) {
        use super::super::door::worktree_testkit::session;
        let s = session(None, &[]);
        let r = worktree_write_refusal_with(&s.wt, "k", "now", true)
            .expect("the rollback switch closes the gate");
        assert_eq!(
            refused(false, &r).stdout,
            worktree_refusal_output(&s.wt, &s.main, "now")
        );

        // A checkout that has not committed the opt-in line.
        let plain = box_k(&["finding"], false);
        committed(&plain);
        let wt = plain.path().join("wt");
        git(
            plain.path(),
            &["worktree", "add", "-q", wt.to_str().unwrap()],
        );
        let main = std::fs::canonicalize(plain.path()).unwrap();
        for writes_off in [false, true] {
            let r = worktree_write_refusal_with(&wt, "k", "add", writes_off)
                .expect("a checkout that has not opted in refuses");
            assert_eq!(
                refused(false, &r).stdout,
                worktree_refusal_output(&std::fs::canonicalize(&wt).unwrap(), &main, "add")
            );
        }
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
            },
            false,
        )
        .await;
        assert_eq!(out.code, 0, "supersede: {out:?}");
        let new_key = out.stdout.lines().next().unwrap().to_string();
        assert!(new_key.ends_with("-new-choice"), "{out:?}");
        assert!(
            s.wt.join(format!("docs/trackers/ledgers/k/{new_key}.md"))
                .is_file(),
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
}
