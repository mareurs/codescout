//! The verbs that change an entry that exists: `codescout box <key> now`, `edit` and `close`, and
//! [`lands_elsewhere`], the check that the entry a write names is the entry the box functions
//! reach. The module doc of the parent has the grammar and the output.

use std::io::{Read, Write};
use std::path::Path;

use anyhow::Result;
use serde_json::{Map, Value};

use super::super::batch;
use super::super::door::LibrarianDoor;
use super::super::read::{resolve, rows, Row};
use super::super::record::{
    changed_files, record_or_commit, say_not_recorded, Landing, Lock, Recorder, Step, Writes,
};
use super::{
    changed, context_of, ignored_note, input_of, is_json_arg, no_value_note, pending_answer,
    project_flag, refusal_of, refused, take_last, text_arg, unknown_box, worktree_write_refusal,
    Flag, Refusal, Source,
};
use crate::cli::hot_view::Outcome;
use crate::cli::text_fields::TextArg;
use crate::librarian::lifecycle::collection::load_collection_lenient;
use crate::librarian::lifecycle::schema::CommitMode;
use crate::memory::intent::boxes::{
    box_close_with, box_edit, box_now, box_set, normalise, DocDoor,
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
}

/// What `now`, `edit` and `close` do to an entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Change {
    Now {
        text: String,
    },
    Edit {
        old: String,
        new: String,
    },
    /// Set the `title` and the declared `fields` of the entry, by `edit`; a `null` field is deleted.
    /// It leaves the body as it is.
    Set {
        title: Option<String>,
        fields: Map<String, Value>,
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
            Change::Edit { .. } | Change::Set { .. } => RewriteVerb::Edit,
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
    /// The words after the entry (`now`: the text) or after the status (`close`: the reason).
    words: Option<String>,
}

/// Read the arguments of `verb`: the entry, the status after it (`close`), `--old` and `--new`
/// (`edit`), `--text`, `--encoded` and one JSON object. A flag given twice keeps its last value, a
/// flag without its value and a flag the verb does not have are ignored, and so are the words that
/// no use is found for; each says so in `notes`. The words after the entry of `now` are its text,
/// and the words after the status of `close` are its reason. `--project` (moved before the key
/// when it names a directory) and a `--text` without its field and source are refused.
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
            "--old" | "--new" if verb.takes_old_and_new() => {
                let slot = if arg == "--old" {
                    &mut a.old
                } else {
                    &mut a.new
                };
                match args.get(i + 1) {
                    Some(value) => take_last(slot, arg, value, notes),
                    None => notes.push(no_value_note(arg)),
                }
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
    if let Some(at) = rest.iter().position(|r| is_json_arg(r)) {
        a.json = Some(rest.remove(at).to_string());
    }
    if !rest.is_empty() {
        a.entry = Some(rest.remove(0).to_string());
    }
    if verb.takes_status() && !rest.is_empty() {
        a.status = Some(rest.remove(0).to_string());
    }
    if !rest.is_empty() {
        match verb {
            RewriteVerb::Now => {
                a.words = Some(rest.join(" "));
                notes.push("read the words after the entry as the text".to_string());
            }
            RewriteVerb::Close => {
                a.words = Some(rest.join(" "));
                notes.push("read the words after the status as the reason".to_string());
            }
            RewriteVerb::Edit => notes.push(ignored_note(
                &rest,
                "`edit` changes the body with --old and --new, or the frontmatter with a JSON \
                 object {\"title\": …, \"fields\": {…}}",
            )),
        }
    }
    Ok(a)
}

/// The change that `obj` holds for `verb`, or the refusal of what breaks its contract.
fn change_of(verb: RewriteVerb, obj: &Map<String, Value>) -> Result<Change, Refusal> {
    let (allowed, keys): (&[&str], &str) = match verb {
        RewriteVerb::Now => (&["text", "body"], "text (or body)"),
        RewriteVerb::Edit => (
            &["old", "new", "title", "fields"],
            "old, new (the body), or title, fields (the frontmatter)",
        ),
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
            let fields = match obj.get("fields") {
                None | Some(Value::Null) => Map::new(),
                Some(Value::Object(m)) => m.clone(),
                Some(_) => {
                    return Err(Refusal::new(
                        "`fields` must be a JSON object such as {\"confidence\": \"medium\"}",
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
            let sets = title.is_some() || !fields.is_empty();
            let body = obj.contains_key("old") || obj.contains_key("new");
            if sets && body {
                return Err(Refusal::new(
                    "`old` and `new` change the body, `title` and `fields` change the frontmatter; \
                     give one kind of change per call",
                ));
            }
            if sets {
                return Ok(Change::Set { title, fields });
            }
            if !body {
                return Err(Refusal::new(
                    if obj.contains_key("fields") || obj.contains_key("title") {
                        "nothing to change: `title` and `fields` are empty or null"
                    } else {
                        "no change was given: give `old` and `new` (the body), or `title` and \
                         `fields` (the frontmatter)"
                    },
                ));
            }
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
pub(super) fn rewrite_args(
    verb: RewriteVerb,
    args: &[String],
    stdin: &mut dyn Read,
    notes: &mut Vec<String>,
) -> Result<(String, Change), Refusal> {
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
            ],
            "no change was given: pass --old T --new T, or one JSON object {\"old\": …, \"new\": …} \
             (the body) or {\"title\": …, \"fields\": {…}} (the frontmatter) as an argument or on \
             stdin",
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
                Flag::new("the words after the status", "text", Some("reason"), &a.words),
            ],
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
pub(in super::super) fn lands_elsewhere(all: &[Row<'_>], row: &Row<'_>) -> Option<Refusal> {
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
/// title), and the box function ([`box_now`], [`box_edit`], [`box_set`], [`box_close_with`]) is given its title.
/// `close` of an entry that is closed already is refused by [`box_close_with`], naming its status.
/// A box that cannot be read whole is left to the box function, which refuses it in its own words.
/// Nothing is committed: the answer is the key of the entry and the one `git add … && git commit …`
/// line to run ([`commit_line`]).
pub(super) async fn rewrite(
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
        Change::Set { title, fields } => {
            box_set(door, key, &subject, title.as_deref(), fields).await
        }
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
        RewriteVerb::Close,
        args,
        &mut stdin.as_bytes(),
        &mut parse_notes,
    ) {
        Ok((entry, change)) => {
            let out = rewrite(
                door,
                key,
                &entry,
                &change,
                json,
                &Recorder::none(),
                &mut notes,
            )
            .await;
            super::super::read::with_notes(out, &parse_notes, json)
        }
        Err(r) => refused(json, &r),
    }
}

/// `codescout box <key> <verb> <args>` for `now`, `edit` and `close` in the checkout `root`: refuse
/// a linked worktree where the write cannot run there ([`worktree_write_refusal`]), read the input,
/// open the context, take the project write lock once for every door call and change the entry
/// ([`rewrite`]).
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
    if let Some(r) = worktree_write_refusal(root, key, name) {
        return Ok(refused(json, &r));
    }
    if let Some(r) = unknown_box(root, key) {
        return Ok(refused(json, &r));
    }
    let mut parse_notes = Vec::new();
    let (entry, change) = match rewrite_args(verb, args, stdin, &mut parse_notes) {
        Ok(parsed) => parsed,
        Err(r) => return Ok(refused(json, &r)),
    };
    let ctx = context_of(root).await?;
    let _lock = crate::cli::write_lock::take(&ctx, &format!("box {key} {name}")).await?;
    let door = LibrarianDoor::new(&ctx)?;
    let out = rewrite(
        &door,
        key,
        &entry,
        &change,
        json,
        rec,
        &mut std::io::stderr(),
    )
    .await;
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
    use super::super::super::batch::Blob;
    use super::super::super::record::PENDING;
    use super::super::super::tests::Repo;
    use super::super::tests::{
        batched_box_with_cache, blob, box_k, committed, entry_with, file_text, git, head_blob_of,
        rec, records, rewrite_as, rewrite_through, strings, FakeDoor, BATCHED_README, CACHE,
        GOAL_AND_NOW,
    };
    use super::*;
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
    async fn edit_refuses_a_mix_of_body_and_frontmatter_and_a_bad_fields_value() {
        let r = box_with_cache(GOAL_AND_NOW);
        let door = FakeDoor::new(&r);
        let cases: &[(&[&str], &str)] = &[
            (
                &[
                    "cache",
                    "{\"old\": \"a\", \"new\": \"b\", \"fields\": {\"x\": 1}}",
                ],
                "one kind of change per call",
            ),
            (
                &[
                    "cache",
                    "{\"title\": \"t\", \"old\": \"a\", \"new\": \"b\"}",
                ],
                "one kind of change per call",
            ),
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
            (
                &["cache", "{\"status\": \"done\"}"],
                "`status` is not a key",
            ),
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
        // A flag given twice keeps the last, and one with no value is ignored.
        let (p, n) = notes_of(
            RewriteVerb::Edit,
            &["cache", "--old", "a", "--old", "b", "--new"],
        );
        assert_eq!(p.old.as_deref(), Some("b"));
        assert_eq!(p.new, None);
        assert_eq!(
            n,
            [
                "`--old` was given twice; used the last, b, and not a",
                "`--new` had no value; ignored"
            ]
        );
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

    // mutation: let `lands_elsewhere` count archived entries, or prefer closed entries to live ones.
    #[test]
    fn lands_elsewhere_agrees_with_the_search_of_the_box_functions_for_every_title_shape() {
        use crate::memory::intent::boxes::title_lands_on;
        let r = box_k(&["finding"], false);
        for (name, title, status, archived) in [
            // Two live entries with one title: a tie.
            ("2026-11-05-cache-a", "Cache policy", "open", false),
            ("2026-11-04-cache-b", "Cache policy", "open", false),
            // A closed entry and a live one: the live one is found, the closed one is not.
            ("2026-10-01-old-draft", "Retry budget", "done", false),
            ("2026-11-02-retry", "Retry budget", "open", false),
            // Two closed entries: a tie.
            ("2026-10-02-old-one", "Old title", "done", false),
            ("2026-10-03-old-two", "Old title", "done", false),
            // A title of one entry, live and closed.
            ("2026-11-06-solo", "Solo", "open", false),
            ("2026-10-04-only-closed", "Only closed", "done", false),
            // An archived entry beside a live one, and an archived entry alone: neither is theirs.
            ("2026-09-01-cache-old", "Cache policy", "open", true),
            ("2026-09-02-archived-only", "Archived only", "open", true),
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
        let mut reached = Vec::new();
        for row in &all {
            let box_functions = !row.node.archived
                && matches!(
                    title_lands_on(&table, &row.node.meta.title),
                    Ok(path) if path == row.node.rel_path
                );
            assert_eq!(
                lands_elsewhere(&all, row).is_none(),
                box_functions,
                "{}: the command line and the box functions disagree on where a write lands",
                row.node.key
            );
            if box_functions {
                reached.push(row.node.key.to_string());
            }
        }
        reached.sort();
        assert_eq!(
            reached,
            [
                "2026-10-04-only-closed",
                "2026-11-02-retry",
                "2026-11-06-solo"
            ],
            "the table has both outcomes"
        );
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
}
