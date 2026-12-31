//! The core verb `codescout box <key> promote <entry> (--to <box>/<collection> | --to-file <path>)`: the lesson of
//! an entry goes to a place that lasts, and the entry says where.
//!
//! `--to <box>/<collection>` (or a collection's bare name, when one box holds it) files a new entry
//! in that collection through its own `add` path (`file_entry_in`: the
//! schema, the kind and the duplicate title are checked there), with `--kind`, `--title` and
//! `--text body -` when given and the kind, title and body of the source otherwise. The body ends
//! with the line `**Promoted from:** [[<source key>]]`. The source then moves to the status
//! `promoted` ([`box_close_with`]) with the line `**Promoted to:** [[<target key>]]` as its `## Closed`
//! section. `--to-file <path>` writes no target: the file must exist, and the source's line is
//! `**Promoted to:** <path>`.
//!
//! Each `--anchor TARGET` goes to that `add` with the anchors of the source that the target takes
//! ([`merged_anchors`]), and `--distinct-from KEY` declares a live entry that holds one of them
//! different, as `add` does.
//!
//! The files of the entry move with it ([`move_entry_files`]): after the target is filed (its key is
//! known only then) `files/<old key>/` and `.hidden/<old key>/` go to the same folders under the new
//! key in the target box, so each file keeps its state, and the links of the new body follow them
//! ([`rewrite_file_links`]). Local files are settled before anything is filed: a linked worktree
//! refuses them, and the target box's `.hidden/` must be one git ignores ([`hidden_ready`]). A
//! destination that holds other bytes is found once the key is known: the target entry then exists
//! and the refusal names the way on ([`files_failed`]). `--to-file` leaves the files and says so.
//!
//! Everything that can refuse is checked before the first write: the source resolves and is not
//! closed, its readme declares `promoted: terminal`, the target is another box, a file target
//! exists, the file contract of the source (its close) and of the target (its add, with the files that
//! move counted) hold, and the hash file the target entry gets, written from the target contract, can
//! be read and written. The target is written first and the source second, so a refusal of the target leaves the
//! source as it was. If the source write fails after the target write, the target entry exists and the
//! refusal names it with the command that finishes the job by hand ([`close_failed`]); a second
//! `promote` would meet the duplicate title of the target.
//!
//! Nothing is committed. The answer is the key of the target entry (the path of the file with
//! `--to-file`), one line per folder of files that moved, and one `git add -- <source> <target> && git
//! commit -m … -- <source> <target>` line ([`commit_line`]) that also names the committed files that
//! moved (never a local one), so the halves of a promotion are committed together or not at all.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::Path;

use anyhow::Result;
use serde_json::{json, Map, Value};

use super::contract::{gate, PlannedFile, StatusWrite};
use super::door::LibrarianDoor;
use super::files::{
    entry_files, file_values, gitignore_dirty, hidden_added, move_entry_files, prepare_hidden_for,
    refuse_ignored, rewrite_file_links, with_gitignore_note, EntryFile, ANY_KEY,
};
use super::guard::{BranchGuard, Redo};
use super::read::{found_elsewhere, resolve, rows};
use super::record::{commit_line, Recorder};
use super::write::{
    anchor_arg, consume_field_flag, context_of, ignored_note, is_anchor, lands_elsewhere,
    no_value_note, project_flag, refusal_of, refused, take_last, text_arg_for, unknown_box,
    Refusal,
};
use crate::cli::hot_view::Outcome;
use crate::cli::text_fields::read_text;
use crate::librarian::kg::hydrate::parse_distinct_from_cli_arg;
use crate::librarian::lifecycle::anchor::{parse_target, prepare, prepare_exact, Anchor};
use crate::librarian::lifecycle::collection::{load_collection_lenient, resolve as address_of};
use crate::librarian::lifecycle::entry::{missing_required_entry_fields, validate_entry_fields};
use crate::librarian::lifecycle::layout::{FILES_DIR, HIDDEN_DIR};
use crate::librarian::lifecycle::schema::{CollectionSchema, FileContract, StatusClass};
use crate::memory::intent::boxes::{
    anchors_overlap, box_close_with, box_rewrite, file_entry_in, linked_worktree, AddContext,
    DocDoor, LinkedWorktree, LiveDuplicate, NearDuplicate, NewBoxEntry,
};
use crate::memory::intent::decisions::{file_decision_in, FiledWithoutAnchors};
use crate::util::text::shell_quote;

/// The status a promoted entry takes; the source readme declares it terminal.
pub(super) const PROMOTED: &str = "promoted";

/// Where the lesson goes.
#[derive(Debug, PartialEq, Eq)]
enum Target {
    /// A new entry in this collection: its address `<box>/<collection>`, or its bare name when one
    /// box holds it.
    Box(String),
    /// A file that exists, which is not written.
    File(String),
}

/// The arguments of `promote`, read before anything is opened.
#[derive(Debug, PartialEq, Eq)]
struct PromoteArgs {
    entry: String,
    target: Target,
    kind: Option<String>,
    title: Option<String>,
    body: Option<String>,
    field_flags: Vec<String>,
    /// Each `--anchor TARGET`, in the order given.
    anchors: Vec<String>,
    /// The key of each `--distinct-from KEY`.
    distinct_from: Vec<String>,
}

/// Read `args` (and the `--text body` source from `stdin`): the entry, one of `--to` and `--to-file`,
/// and the new entry's kind, title, body and declared fields. Field flags are kept in input order
/// for validation against the destination schema, and `--anchor` and `--distinct-from` for its `add`.
/// Repeated built-in flags, flags without values,
/// and leftover positional arguments are noted.
/// `--project` (moved before the key when it names a directory), both targets, no entry, no
/// target, an `--anchor` or `--distinct-from` without its value, and a flag of the new entry's `add`
/// with `--to-file` are refused.
fn parse(
    args: &[String],
    stdin: &mut dyn Read,
    notes: &mut Vec<String>,
) -> Result<PromoteArgs, Refusal> {
    let (mut to, mut to_file, mut kind, mut title, mut body_source) =
        (None, None, None, None, None);
    let mut entry: Option<String> = None;
    let mut extra: Vec<&str> = Vec::new();
    let mut field_flags = Vec::new();
    let (mut anchors, mut distinct_from) = (Vec::new(), Vec::new());
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        if is_anchor(arg) {
            let (target, used) = anchor_arg(args, i)?;
            anchors.push(target);
            i += used;
            continue;
        }
        if let Some((key, used)) = parse_distinct_from_cli_arg(args, i)? {
            distinct_from.push(key);
            i += used;
            continue;
        }
        let slot = match arg {
            "--to" => Some(&mut to),
            "--to-file" => Some(&mut to_file),
            "--kind" => Some(&mut kind),
            "--title" => Some(&mut title),
            _ => None,
        };
        if let Some(slot) = slot {
            match args.get(i + 1) {
                Some(value) => take_last(slot, arg, value, notes),
                None => notes.push(no_value_note(arg)),
            }
            i += 2;
            continue;
        }
        match arg {
            "--text" => {
                let (text, used) = text_arg_for(args, i, Some("body"), notes)?;
                if text.field != "body" {
                    notes.push(format!(
                        "ignored `--text {}`: the only text of `promote` is `body`",
                        super::read::clipped(&text.field)
                    ));
                } else {
                    if body_source.is_some() {
                        notes.push("`--text body` was given twice; used the last".to_string());
                    }
                    body_source = Some(text);
                }
                i += used;
            }
            "--project" => return Err(Refusal::new(project_flag("promote"))),
            flag if flag.starts_with("--") => {
                field_flags.push(flag.to_string());
                i += 1;
                if !flag.contains('=') && args.get(i).is_some_and(|word| !word.starts_with("--")) {
                    field_flags.push(args[i].clone());
                    i += 1;
                }
            }
            _ if entry.is_none() => {
                entry = Some(arg.to_string());
                i += 1;
            }
            _ => {
                extra.push(arg);
                i += 1;
            }
        }
    }
    if !extra.is_empty() {
        notes.push(ignored_note(
            &extra,
            "`promote` takes one entry; ask for each of the others in its own call",
        ));
    }
    let Some(entry) = entry else {
        return Err(Refusal::new(
            "`promote` needs an entry: codescout box <key> promote <entry> --to <box>; <entry> is a \
             key, a fragment of a key or a title",
        ));
    };
    let target = match (to, to_file) {
        (Some(_), Some(_)) => {
            return Err(Refusal::new(
                "`--to` and `--to-file` are both given: a promotion has one target",
            ))
        }
        (Some(to), None) => Target::Box(to),
        (None, Some(path)) => {
            let of_the_add = [
                (!anchors.is_empty()).then_some("--anchor"),
                (!distinct_from.is_empty()).then_some("--distinct-from"),
                field_flags.first().map(String::as_str),
            ];
            if let Some(flag) = of_the_add.into_iter().flatten().next() {
                return Err(Refusal::new(format!(
                    "`{flag}` needs `--to <box>`; `--to-file` writes no entry"
                )));
            }
            if kind.is_some() || title.is_some() || body_source.is_some() {
                notes.push(
                    "ignored `--kind`, `--title` and `--text`: they describe the new entry of \
                     `--to <box>`, and `--to-file` writes no entry"
                        .to_string(),
                );
                (kind, title, body_source) = (None, None, None);
            }
            if path.contains(['\n', '\r', '\0']) {
                return Err(Refusal::new(
                    "the path of `--to-file` holds a line break or a NUL",
                ));
            }
            Target::File(path)
        }
        (None, None) => return Err(Refusal::new(
            "no target was given: pass --to <box> (a new entry there) or --to-file <path> (a file \
                 that exists)",
        )),
    };
    let body = match body_source {
        Some(text) => Some(read_text(&text, stdin).map_err(Refusal::new)?),
        None => None,
    };
    Ok(PromoteArgs {
        entry,
        target,
        kind,
        title,
        body,
        field_flags,
        anchors,
        distinct_from,
    })
}

/// `codescout box <key> promote <args>` in the checkout `root`: read the input, open the context,
/// take the project write lock once for both writes and promote ([`promote_in`]).
pub async fn promote(
    root: &Path,
    key: &str,
    args: &[String],
    json: bool,
    stdin: &mut dyn Read,
    rec: &Recorder,
) -> Result<Outcome> {
    if let Some(r) = unknown_box(root, key) {
        return Ok(refused(json, &r));
    }
    let mut parse_notes = Vec::new();
    let parsed = match parse(args, stdin, &mut parse_notes) {
        Ok(parsed) => parsed,
        Err(r) => return Ok(refused(json, &r)),
    };
    let ctx = context_of(root).await?;
    let _lock = crate::cli::write_lock::take(&ctx, &format!("box {key} promote")).await?;
    let door = LibrarianDoor::new(&ctx)?.with_recorder(rec);
    let out = promote_in(&door, key, &parsed, json, &mut std::io::stderr(), rec).await;
    Ok(super::read::with_notes(out, &parse_notes, json))
}

/// Promote the entry of the box `key` that `args.entry` names, through `door`. The notes of the
/// drift guard go to `notes`; `rec` knows the call, for the remedy of a spent branch.
async fn promote_in(
    door: &dyn DocDoor,
    key: &str,
    args: &PromoteArgs,
    json: bool,
    notes: &mut dyn Write,
    rec: &Recorder,
) -> Outcome {
    let guard = BranchGuard::new(door.root());
    guard.before_write();
    let out = match steps(door, key, args, &guard, rec).await {
        Ok(done) => {
            // The new entry comes wholly from the source and the call, so the target makes it
            // again from its own copy of the source.
            if let Placed::Entry { .. } = &done.placed {
                let back = done
                    .moved
                    .iter()
                    .map(|(old, new)| (new.clone(), old.clone()))
                    .collect();
                let redo = rec.redo(key, "promote", &args.entry, &done.source.key);
                guard.instead(&done.source.rel, redo, back);
            }
            let mut out = answer(json, key, &done, &guard);
            out.code = i32::from(done.unanchored);
            super::read::with_notes(out, &done.notes, json)
        }
        Err(Stop::Refused(r)) => return refused(json, &r),
        Err(Stop::Failed(r)) => Outcome {
            code: 1,
            ..refused(json, &r)
        },
    };
    guard.say(notes);
    out
}

/// Why a promotion stopped: refused before anything was written (exit 2), or failed after the
/// target was filed (exit 1).
enum Stop {
    Refused(Refusal),
    Failed(Refusal),
}

impl From<Refusal> for Stop {
    fn from(r: Refusal) -> Stop {
        Stop::Refused(r)
    }
}

impl Stop {
    /// The same stop with its refusal changed by `f`.
    fn map(self, f: impl FnOnce(Refusal) -> Refusal) -> Stop {
        match self {
            Stop::Refused(r) => Stop::Refused(f(r)),
            Stop::Failed(r) => Stop::Failed(f(r)),
        }
    }
}

/// The source entry, read before anything is written.
struct Source {
    key: String,
    rel: String,
    title: String,
    body: String,
    /// The collection folder of the box, as the loader names it, its schema and the kind of the
    /// entry: what the file contract gate reads.
    dir: String,
    schema: CollectionSchema,
    kind: String,
    /// The tags of the entry: the new entry carries them, so the area survives the move.
    tags: Vec<String>,
    /// The declared field values of the entry: the new entry carries those its box also declares.
    fields: BTreeMap<String, Value>,
    /// The anchors of the entry: the new entry carries those its box takes ([`merged_anchors`]).
    anchors: Vec<Anchor>,
}

/// Where the lesson went.
enum Placed {
    Entry {
        box_key: String,
        key: String,
        rel: String,
    },
    File(String),
}

/// What a promotion did.
struct Done {
    source: Source,
    placed: Placed,
    /// The child entries of a body the target box split under its `entry_cap`, repo-relative.
    children: Vec<String>,
    /// The files that moved with the entry to the target box, `(old, new)`, repo-relative.
    moved: Vec<(String, String)>,
    /// The committed files of the move for the commit line: each new path, and each old path git
    /// tracks (a path git never saw would make `git add` fail).
    committed: Vec<String>,
    /// The files of the source that `--to-file` leaves where they are.
    stay: Vec<EntryFile>,
    /// `.gitignore` gained the line `.hidden/` so the target box keeps the local files out of git.
    gitignore: bool,
    /// Whether the printed commit line of `.gitignore` also takes changes no commit has.
    gitignore_dirty: bool,
    /// The new entry is filed, but its anchors could not be written: the call exits 1.
    unanchored: bool,
    /// What was read differently from how it was written: the retitling of a key that collided.
    notes: Vec<String>,
}

/// The source entry that `args.entry` names in the box `key`, when it can be promoted: it resolves to
/// one entry that a write by title reaches, it is not closed, and the readme declares `promoted:
/// terminal`.
fn source_of(root: &Path, key: &str, entry: &str) -> Result<Source, Refusal> {
    let loaded = load_collection_lenient(root, key).map_err(|e| Refusal::new(e.to_string()))?;
    if let Some(file) = loaded.unread.first() {
        return Err(Refusal::new(format!(
            "box `{key}` has {} file(s) that cannot be read ({}: {}): a write reads the whole folder",
            loaded.unread.len(),
            file.rel_path,
            file.reason
        )));
    }
    let all = rows(&loaded);
    let row = resolve(&all, entry, key)
        .map_err(|why| Refusal::new(found_elsewhere(root, key, entry, why)))?;
    if let Some(r) = lands_elsewhere(row) {
        return Err(r);
    }
    let (entry_key, status) = (row.node.key.as_str(), &row.node.meta.status);
    if !row.live {
        return Err(Refusal::new(format!(
            "the entry {entry_key} is closed already: its status is `{status}`; `promote` moves an \
             entry that is not closed"
        )));
    }
    match loaded.node().schema.statuses.get(PROMOTED) {
        Some(StatusClass::Terminal) => {}
        _ if !loaded.node().schema.types.is_empty() => {
            // A typed readme takes its statuses from the type and refuses a `statuses` key, so the
            // line that an untyped readme is told to add would only meet a second refusal.
            let schema = &loaded.node().schema;
            let terminals: Vec<&str> = schema
                .statuses
                .iter()
                .filter(|(_, class)| matches!(class, StatusClass::Terminal))
                .map(|(name, _)| name.as_str())
                .collect();
            return Err(Refusal {
                reason: format!(
                    "box `{key}` takes its statuses from the type {}, which has no `{PROMOTED}` \
                     status, so an entry cannot be promoted out of it",
                    schema.types.join(", ")
                ),
                hint: Some(format!(
                    "file the entry in the target box with `add`, then close this one with a \
                     terminal status of its type ({})",
                    terminals.join(", ")
                )),
            });
        }
        declared => {
            let said = match declared {
                Some(class) => {
                    format!("declares `{PROMOTED}` as `{class:?}`, not as a terminal status")
                }
                None => format!("does not declare the status `{PROMOTED}`"),
            };
            return Err(Refusal {
                reason: format!("box `{key}` {said}, so an entry cannot be promoted out of it"),
                hint: Some(format!(
                    "add the line `promoted: terminal` to the statuses of the readme of box `{key}`"
                )),
            });
        }
    }
    let text = std::fs::read_to_string(root.join(&row.node.rel_path))
        .map_err(|e| Refusal::new(format!("{}: {e}", row.node.rel_path)))?;
    let (_, body) = crate::markdown::frontmatter::parse(&text)
        .map_err(|e| Refusal::new(format!("{}: {e}", row.node.rel_path)))?;
    Ok(Source {
        key: entry_key.to_string(),
        rel: row.node.rel_path.clone(),
        title: row.node.meta.title.clone(),
        body: body.to_string(),
        dir: loaded.dir.clone(),
        schema: loaded.node().schema.clone(),
        kind: row.node.meta.entry_kind.clone(),
        tags: row.node.meta.tags.clone(),
        fields: row.node.meta.fields.clone(),
        anchors: row.node.meta.anchors.clone(),
    })
}

/// The target body: `body` and, after a blank line, the line that names the source.
fn with_provenance(body: &str, source_key: &str) -> String {
    let line = format!("**Promoted from:** [[{source_key}]]\n");
    match body.trim_end() {
        "" => line,
        text => format!("{text}\n\n{line}"),
    }
}

/// A word of a printed command, quoted when a shell would split or expand it.
pub(super) fn quoted(text: &str) -> String {
    shell_quote(text).unwrap_or_else(|| format!("{text:?}"))
}

/// The close of the source as the remedy of the drift guard names it: the new entry goes to the
/// target as it is, so a second `promote` there would file it twice.
fn close_again(key: &str, source_key: &str, line: &str) -> Redo {
    super::write::close_as(key, source_key, PROMOTED, line)
}

/// Tell `guard` the old paths among the committed files of a move: git tracks each, and it is gone.
fn carry_moved(root: &Path, guard: &BranchGuard<'_>, committed: &[String]) {
    for old in committed.iter().filter(|rel| !root.join(rel).exists()) {
        guard.carries(old);
    }
}

/// The command that closes the source by hand: `close` takes the status and the reason as one JSON
/// object, so the command needs no stdin and runs as printed.
fn close_command(key: &str, source_key: &str, line: &str) -> String {
    let object = json!({"status": PROMOTED, "text": line}).to_string();
    format!(
        "codescout box {} close {} {}",
        quoted(key),
        quoted(source_key),
        quoted(&object)
    )
}

/// The `promote` of the same source with a title of the caller's, to put in a hint.
fn retry_command(key: &str, source_key: &str, to: &str, args: &PromoteArgs) -> String {
    let kind = args
        .kind
        .as_deref()
        .map(|k| format!(" --kind {}", quoted(k)))
        .unwrap_or_default();
    let fields = args
        .field_flags
        .iter()
        .map(|word| format!(" {}", quoted(word)))
        .collect::<String>();
    let flags = |name: &str, values: &[String]| {
        values
            .iter()
            .map(|value| format!(" {name} {}", quoted(value)))
            .collect::<String>()
    };
    let anchors = flags("--anchor", &args.anchors);
    let distinct = flags("--distinct-from", &args.distinct_from);
    format!(
        "codescout box {} promote {} --to {}{kind}{fields}{anchors}{distinct} --title '<new title>'",
        quoted(key),
        quoted(source_key),
        quoted(to)
    )
}

/// The refusal of the target step, with a hint when the caller gave no `--title`: the new entry then
/// has the title of the source, and a source filed on the day of its promotion gives the same key
/// (keys are repository-wide), which `doc` refuses with "give a title that makes another key".
/// `retry` is the command that promotes again under another title.
fn titled(mut r: Refusal, args: &PromoteArgs, retry: &str) -> Refusal {
    if args.title.is_none() && r.hint.is_none() && r.reason.contains("give a title") {
        r.hint = Some(format!(
            "the new entry takes the title of the source; give it another:\n{retry}"
        ));
    }
    r
}

/// The refusal of the target step `file_entry`, worded for `promote`. A live entry with the title of
/// the new one (what a second `promote` meets after a source write failed) keeps the wording of `add`
/// and gets a hint that names `--title`, and, when that entry is the target of an earlier promotion of
/// this source, the command that closes the source ([`close_command`]). An anchor that a live entry
/// holds gets the flag of `promote` that files the new entry beside it.
fn target_refused(
    e: anyhow::Error,
    args: &PromoteArgs,
    source: &Source,
    root: &Path,
    key: &str,
    to: &str,
) -> Refusal {
    let retry = retry_command(key, &source.key, to, args);
    if let Some(near) = e.downcast_ref::<NearDuplicate>() {
        let flags: Vec<String> = near
            .matches
            .iter()
            .map(|m| format!("--distinct-from {}", m.key))
            .collect();
        return Refusal {
            reason: near.to_string(),
            hint: Some(format!(
                "to file it beside that entry, repeat the `promote` with `{}`",
                flags.join(" ")
            )),
        };
    }
    let Some(dup) = e.downcast_ref::<LiveDuplicate>() else {
        return titled(refusal_of(e), args, &retry);
    };
    let name = dup.path.rsplit('/').next().unwrap_or(&dup.path);
    let existing = name.strip_suffix(".md").unwrap_or(name).to_string();
    let orphan = std::fs::read_to_string(root.join(&dup.path))
        .is_ok_and(|text| text.contains(&format!("**Promoted from:** [[{}]]", source.key)));
    let mut r = refusal_of(e);
    r.hint = Some(if orphan {
        let line = format!("**Promoted to:** [[{existing}]]");
        format!(
            "{existing} is the target of an earlier promotion of {src} whose source write failed; \
             finish it:\n{}\nor file a second entry under another title (--title T):\n{retry}",
            close_command(key, &source.key, &line),
            src = source.key
        )
    } else {
        format!("give the new entry another title (--title T):\n{retry}")
    });
    r
}

/// A suffixed key stem for a promoted entry whose default key already exists (for example, when
/// promoted on the same day as its source): `<base>-<n>`, trimming `<base>` at a `-` boundary when
/// needed so the slug stays within [`SLUG_MAX`]. Keeps the entry's title intact.
fn suffixed_stem(source_key: &str, title: &str, n: u32) -> Option<String> {
    use crate::librarian::lifecycle::naming::{slug, SLUG_MAX};
    let suffix = format!("-{n}");
    let base = if source_key.len() >= 11
        && source_key.as_bytes()[4] == b'-'
        && source_key.as_bytes()[7] == b'-'
        && source_key.as_bytes()[10] == b'-'
        && source_key[..4].bytes().all(|b| b.is_ascii_digit())
        && source_key[5..7].bytes().all(|b| b.is_ascii_digit())
        && source_key[8..10].bytes().all(|b| b.is_ascii_digit())
    {
        let date = &source_key[..10];
        let mut s = slug(title).unwrap_or_else(|| source_key[11..].to_string());
        let max_slug = SLUG_MAX.saturating_sub(suffix.len());
        if s.len() > max_slug {
            let cut = s[..max_slug].rfind('-').unwrap_or(max_slug);
            s.truncate(cut);
            s.truncate(s.trim_end_matches('-').len());
        }
        format!("{date}-{s}{suffix}")
    } else {
        let mut s = slug(title).unwrap_or_else(|| source_key.to_string());
        let max_slug = SLUG_MAX.saturating_sub(suffix.len());
        if s.len() > max_slug {
            let cut = s[..max_slug].rfind('-').unwrap_or(max_slug);
            s.truncate(cut);
            s.truncate(s.trim_end_matches('-').len());
        }
        format!("{s}{suffix}")
    };
    crate::librarian::identity::key::Key::parse(&base)
        .ok()
        .map(|k| k.to_string())
}

/// The refusal for a source that could not be closed after the target was written: the source is
/// unchanged, the target entry exists, and the command that finishes the job is named, as the last
/// line of the hint. A second `promote` would meet the duplicate title of the target entry.
fn close_failed(
    key: &str,
    source: &Source,
    line: &str,
    target: &Placed,
    parts: &[&str],
    why: &str,
) -> Refusal {
    let Placed::Entry {
        box_key,
        key: target_key,
        rel,
    } = target
    else {
        return Refusal::new(why);
    };
    // The parts of a split body are filed too: the commit of the promotion needs them.
    let parts = if parts.is_empty() {
        String::new()
    } else {
        format!(" and its split parts {}", parts.join(", "))
    };
    Refusal {
        reason: format!(
            "the entry {target_key} was filed in box `{box_key}` ({rel}{parts}), but moving {} to `{PROMOTED}` \
             failed: {why}; box `{key}` is unchanged",
            source.key
        ),
        hint: Some(format!(
            "finish by hand:\n{}",
            close_command(key, &source.key, line)
        )),
    }
}

/// The file that `--to-file` names, as the repo-relative path with forward slashes that the source
/// records: it exists, is a file (not a directory), and lies inside the project root once links and
/// `..` are resolved.
fn file_target(root: &Path, path: &str) -> Result<String, Refusal> {
    let hint =
        "name a file inside the project (a relative path is read from the project root), or \
                use `--to <box>`";
    let joined = root.join(path);
    if !joined.exists() {
        return Err(Refusal {
            reason: format!("the file {path} does not exist, so it cannot be the target"),
            hint: Some(hint.to_string()),
        });
    }
    let unreadable =
        |e: std::io::Error| Refusal::new(format!("the file {path} cannot be read: {e}"));
    let file = joined.canonicalize().map_err(unreadable)?;
    if !file.is_file() {
        return Err(Refusal {
            reason: format!("{path} is not a file, so it cannot be the target"),
            hint: Some(hint.to_string()),
        });
    }
    let base = root.canonicalize().map_err(unreadable)?;
    match file.strip_prefix(&base) {
        Ok(rel) => Ok(crate::util::fs::to_forward_slash(rel)),
        Err(_) => Err(Refusal {
            reason: format!(
                "the file {path} is outside the project root {}, so it cannot be the target",
                crate::util::fs::to_forward_slash(&base)
            ),
            hint: Some(hint.to_string()),
        }),
    }
}

/// Check, then write the target, move the files of the entry and close the source ([`promote`]). A
/// target whose key equals a key that exists (e.g. the source was filed on the day of its
/// promotion, and the new entry takes its title) is filed again with a `-2` (`-3`, …) key suffix
/// within `SLUG_MAX` via `extra.fixed_stem`, keeping the full original title intact and noting the
/// chosen key; an explicit `--title` that collides still refuses. The local files of the entry are
/// settled before anything is filed ([`hidden_ready`]).
async fn steps(
    door: &dyn DocDoor,
    key: &str,
    args: &PromoteArgs,
    guard: &BranchGuard<'_>,
    rec: &Recorder,
) -> Result<Done, Stop> {
    let root = door.root();
    let source = source_of(root, key, &args.entry)?;
    if let Target::Box(to) = &args.target {
        // The same collection, whichever way each side names it (an address or a bare name).
        let same = match (address_of(root, to), address_of(root, key)) {
            (Ok(target), Ok(source)) => target == source,
            _ => to == key,
        };
        if same {
            return Err(Stop::Refused(Refusal::new(format!(
                "the target `--to {to}` is the same box as the source: a promotion moves a lesson to \
                 another box"
            ))));
        }
    }
    // The close at the end is gated by the file contract of the readme: asked before anything is
    // filed or moved, so a source that breaks it is refused with nothing written.
    let write = StatusWrite {
        box_key: key,
        verb: "close",
        dir: &source.dir,
        entry: &source.key,
        entry_key: Some(&source.key),
        kind: &source.kind,
        status: PROMOTED,
        attach_via: None,
    };
    gate(root, &source.schema, &write, &[])?;
    let files = entry_files(root, parent_of(&source.rel), &source.key);
    // The target is filed in its initial status: its contract is asked before `.gitignore` changes.
    let target = match &args.target {
        Target::Box(to) => target_planned(root, to, key, args, &source, &files)?,
        Target::File(_) => TargetPlan::default(),
    };
    let gitignore = match &args.target {
        Target::Box(to) => {
            committed_ready(root, to, &source, &files)?;
            hidden_ready(root, key, to, &source, &files)?
        }
        Target::File(_) => false,
    };
    if gitignore {
        rec.note_written(".gitignore");
    }
    deliver(
        door, key, args, source, files, &target, gitignore, guard, rec,
    )
    .await
    .map_err(|stop| {
        let dirty = gitignore_dirty(root, gitignore);
        stop.map(|r| with_gitignore_note(r, key, gitignore, dirty, guard))
    })
}

/// The files of the entry as the contract counts them once they stand under the target: each by its
/// name below `files/<key>/` or `.hidden/<key>/`, its bytes read where they are now. The hash file is
/// not one of them: the lines of the hidden ones come from the files.
fn moved_files_as_planned(
    root: &Path,
    from_dir: &str,
    files: &[EntryFile],
    contract: Option<&FileContract>,
) -> Vec<PlannedFile> {
    files
        .iter()
        .filter_map(|f| {
            let name = f.rel.split_once('/')?.1.split_once('/')?.1;
            if name == crate::librarian::lifecycle::hashes::HASH_FILE {
                return None;
            }
            // Only the side the contract names counts, as in the pre-flight (`evaluate` reads that
            // side alone): a copy of the name on the other side is a matter of `check`, and must not
            // become a planned file of the wrong state.
            if contract.is_some_and(|c| f.hidden != c.hidden.iter().any(|h| h == name)) {
                return None;
            }
            Some(PlannedFile {
                name: name.to_string(),
                hidden: f.hidden,
                bytes: std::fs::read(root.join(from_dir).join(&f.rel)).ok()?,
            })
        })
        .collect()
}

/// What the filing in the target box needs, planned before anything is filed ([`target_planned`]): the
/// files that move with the entry as the target contract counts them, and, when the target kind has a
/// contract, the hash lines the target entry will hold.
#[derive(Default)]
struct TargetPlan {
    /// The kind the pre-flight chose: the kind the filing writes, so the two never differ. `None`
    /// when the target box could not be read (the filing words its refusal).
    kind: Option<String>,
    planned: Vec<PlannedFile>,
    hashes: Option<super::files::HashPlan>,
    fields: Option<Value>,
    /// The anchors of the new entry ([`merged_anchors`]).
    anchors: MergedAnchors,
    notes: Vec<String>,
}

/// The anchors of a new entry, as [`merged_anchors`] put them together.
#[derive(Clone, Default)]
pub(super) struct MergedAnchors {
    /// The anchors to write: those of the source, then those of the call.
    pub(super) all: Vec<String>,
    /// Those of `all` that only the source brings, with the text they had there.
    same: Vec<String>,
    /// Those of `all` that only the source brings, whose text changed since.
    changed: Vec<String>,
    /// The notes for the anchors that [`MergedAnchors::leave`] took out.
    left: Vec<String>,
}

impl MergedAnchors {
    /// The anchors that only the source brings.
    pub(super) fn carried(&self) -> Vec<String> {
        self.same.iter().chain(&self.changed).cloned().collect()
    }

    /// Take out each carried anchor that overlaps one of `held`, the anchors of the live entries that
    /// refused the filing with `why`. `false`: there is none, so an anchor of the call is refused.
    pub(super) fn leave(&mut self, held: &[String], why: &str) -> bool {
        let mut out = self.carried();
        out.retain(|target| held.iter().any(|held| anchors_overlap(target, held)));
        if out.is_empty() {
            return false;
        }
        for list in [&mut self.all, &mut self.same, &mut self.changed] {
            list.retain(|target| !out.contains(target));
        }
        self.left.push(left_note(&out, why));
        true
    }

    /// [`MergedAnchors::leave`] for holders whose anchors may not all be known: when no carried anchor
    /// overlaps `known`, take out all of them.
    pub(super) fn leave_known(&mut self, known: &[String], why: &str) -> bool {
        self.leave(known, why) || self.leave(&self.carried(), why)
    }

    /// What to say of the anchors of the source in the box `to`, where the entry `key` is filed. When
    /// `failed` says why its anchors are not written, the last note names the command for them.
    pub(super) fn notes(&self, to: &str, key: &str, failed: Option<&str>) -> Vec<String> {
        let mut notes = self.left.clone();
        if let Some(why) = failed {
            let flags: String = self
                .all
                .iter()
                .map(|target| format!(" --anchor {}", quoted(target)))
                .collect();
            let to = quoted(to);
            notes.push(format!(
                "{why}; write them with: codescout box {to} reaffirm {key}{flags}"
            ));
            return notes;
        }
        if !self.same.is_empty() {
            let said = anchors_said(&self.same);
            notes.push(format!("carried {said} from the source"));
        }
        if !self.changed.is_empty() {
            notes.push(format!(
                "carried {} from the source; it changed since the source was anchored, so check \
                 that the entry still holds",
                anchors_said(&self.changed)
            ));
        }
        notes
    }
}

/// `targets` in the words of a note.
fn anchors_said(targets: &[String]) -> String {
    match targets {
        [one] => format!("the anchor {one}"),
        many => format!("the anchors {}", many.join(", ")),
    }
}

/// The note for `targets` of the source that the new entry does not get, because of `why`.
fn left_note(targets: &[String], why: &str) -> String {
    format!("left {} of the source: {why}", anchors_said(targets))
}

/// The anchors of a new entry: each target of `source` (with the hash its entry holds, when it holds
/// one) that can be anchored now, then each target of `given`, the `--anchor` flags of the call. The
/// filing drops a repeated one, and it refuses what is wrong with a target of `given`, as `add` does.
/// A target that only the source brings never stops the promotion: `notes` names one that is left
/// behind, and the answer one whose text changed since the source was anchored.
pub(super) fn merged_anchors(
    root: &Path,
    source: &[(String, Option<String>)],
    given: &[String],
    notes: &mut Vec<String>,
) -> MergedAnchors {
    let spelled = |raw: &str| parse_target(raw).map_or_else(|_| raw.to_string(), |t| t.to_string());
    let named: Vec<String> = given.iter().map(|raw| spelled(raw)).collect();
    let mut merged = MergedAnchors::default();
    for (target, hash) in source {
        let mut target = target.clone();
        if !named.contains(&spelled(&target)) {
            let one = std::slice::from_ref(&target);
            // A stored anchor names its symbol whole, so it is never read as another symbol.
            let now = match hash {
                Some(_) => prepare_exact(root, one),
                None => prepare(root, one),
            };
            let now = match now {
                Ok(now) => now.into_iter().next(),
                Err(why) => {
                    notes.push(format!("left an anchor of the source: {why}"));
                    continue;
                }
            };
            let changed = hash.is_some() && now.as_ref().map(|a| &a.hash) != hash.as_ref();
            // The whole name is what a live entry that holds the same anchor has.
            target = now.map_or(target, |anchor| anchor.target.to_string());
            if merged.all.contains(&target) {
                continue;
            }
            if changed {
                merged.changed.push(target.clone());
            } else if !named.contains(&target) {
                merged.same.push(target.clone());
            }
        }
        merged.all.push(target);
    }
    merged.all.extend_from_slice(given);
    merged
}

/// The anchors of the entry `source` promoted into the box `to` as `kind` ([`merged_anchors`]). A
/// file of the entry moves with it, so an anchor on one would name no file: one of the source is
/// left, and one of the call is refused.
fn anchors_for(
    root: &Path,
    (to, schema, kind): (&str, &CollectionSchema, &str),
    source: &Source,
    given: &[String],
    notes: &mut Vec<String>,
) -> Result<MergedAnchors, Refusal> {
    const MOVES: &str = "the file moves with the entry";
    let dir = parent_of(&source.rel);
    let own = [FILES_DIR, HIDDEN_DIR].map(|top| format!("{dir}/{top}/{}/", source.key));
    let moves = |path: &str| own.iter().any(|folder| path.starts_with(folder.as_str()));
    if let Some(raw) = given
        .iter()
        .find(|raw| parse_target(raw).is_ok_and(|t| moves(t.path())))
    {
        return Err(Refusal {
            reason: format!("anchor `{raw}`: {MOVES}, so the anchor would name no file"),
            hint: Some(format!(
                "promote without it; once the move is committed: codescout box {} reaffirm <new \
                 entry> --anchor <new path>",
                quoted(to)
            )),
        });
    }
    let (mut held, mut left) = (Vec::new(), Vec::new());
    for a in &source.anchors {
        if moves(a.target.path()) {
            left.push(a.target.to_string());
        } else {
            held.push((a.target.to_string(), Some(a.hash.clone())));
        }
    }
    if !left.is_empty() {
        notes.push(left_note(&left, MOVES));
    }
    if !held.is_empty() && !schema.anchored().contains(&kind) {
        let targets: Vec<String> = held.drain(..).map(|(target, _)| target).collect();
        let why = format!("box `{to}` takes no anchor on a `{kind}`");
        notes.push(left_note(&targets, &why));
    }
    Ok(merged_anchors(root, &held, given, notes))
}

/// Validate the destination's field flags against the kind of the new entry. A field the target also
/// declares keeps the value of the source (`carried`) unless a flag sets it or the target refuses
/// that value; `notes` names the fields carried.
fn target_fields(
    schema: &CollectionSchema,
    kind: &str,
    flags: &[String],
    carried: &BTreeMap<String, Value>,
    notes: &mut Vec<String>,
) -> Result<Option<Value>, Refusal> {
    let mut fields = Map::new();
    let mut i = 0;
    while let Some(flag) = flags.get(i) {
        let used = consume_field_flag(
            &mut fields,
            flag,
            flags.get(i + 1).map(String::as_str),
            &schema.fields,
            notes,
        )
        .ok_or_else(|| {
            Refusal::new(format!(
                "`{flag}` is not a flag of `promote` or a field declared by the target collection"
            ))
        })?;
        i += used;
    }
    let mut inherited = Vec::new();
    for (name, value) in carried {
        if fields.contains_key(name) || !schema.fields.contains_key(name) {
            continue;
        }
        let one = BTreeMap::from([(name.clone(), value.clone())]);
        if validate_entry_fields(schema, &one).is_empty() {
            fields.insert(name.clone(), value.clone());
            inherited.push(name.as_str());
        }
    }
    if !inherited.is_empty() {
        notes.push(format!(
            "carried {} from the source; a `--<field> <value>` sets it again",
            inherited.join(", ")
        ));
    }
    let fields = fields.into_iter().collect::<BTreeMap<_, _>>();
    let missing = missing_required_entry_fields(schema, kind, &fields);
    let hint = super::write::required_field_flag_hint(&missing).unwrap_or_else(|| {
        "set fields declared by the target collection with `--<field> <value>`".into()
    });
    let problems = missing
        .into_iter()
        .chain(validate_entry_fields(schema, &fields))
        .map(|problem| problem.to_string())
        .collect::<Vec<_>>();
    if !problems.is_empty() {
        return Err(Refusal {
            reason: format!("the target fields are invalid: {}", problems.join("; ")),
            hint: Some(hint),
        });
    }
    Ok((!fields.is_empty()).then(|| json!(fields)))
}

/// The file contract of the target box, asked before anything is filed or moved: the entry is filed in
/// the initial status of its kind in the target readme, and a kind whose contract binds that status takes it only
/// with the files it requires. The files of the source count, as they will stand under the target
/// ([`moved_files_as_planned`], by the contract of the target kind). A kind with a contract also gets
/// its hash lines planned (`plan_moved_hashes` in `files`: the source hash file is read, an ignored target hash
/// file refused), so everything `deliver` reads or checks afterwards is read or checked here. A target
/// box that cannot be read is left to the filing when there are no field flags. A readable target
/// must resolve a declared kind before field checks or attachment preparation.
fn target_planned(
    root: &Path,
    to: &str,
    source_box: &str,
    args: &PromoteArgs,
    source: &Source,
    files: &[EntryFile],
) -> Result<TargetPlan, Refusal> {
    let target = match load_collection_lenient(root, to) {
        Ok(target) => target,
        Err(_) if args.field_flags.is_empty() => {
            return Ok(TargetPlan {
                anchors: MergedAnchors {
                    all: args.anchors.clone(),
                    ..MergedAnchors::default()
                },
                ..TargetPlan::default()
            })
        }
        Err(error) => return Err(refusal_of(error.into())),
    };
    let schema = target.schema();
    // The order of choice: `--kind`; the kind of the source entry when the target declares it; the
    // default kind of the target. Two readings that differ are never guessed between: `--kind` wins.
    let declares = |kind: &str| schema.entry_kinds.iter().any(|declared| declared == kind);
    let from_source = args.kind.is_none() && declares(&source.kind);
    let chosen = if from_source {
        Some(source.kind.as_str())
    } else {
        args.kind.as_deref().or_else(|| schema.default_kind())
    };
    let mut notes = Vec::new();
    let kind = match chosen {
        Some(kind) if declares(kind) => {
            // Said only when the source kind changed the answer: a target whose default kind is
            // the source kind would have filed it as it is.
            if from_source && schema.default_kind() != Some(kind) {
                notes.push(format!("took the kind `{kind}` of the source entry"));
            }
            kind
        }
        unsettled => {
            let choices = schema.entry_kinds.join(", ");
            let reason = match unsettled {
                Some(kind) => format!(
                    "entry kind {kind:?} is not declared by box `{to}`. Available kinds are {choices}"
                ),
                None => format!(
                    "no entry kind was given, and box `{to}` declares {} entry kinds: {choices}",
                    schema.entry_kinds.len()
                ),
            };
            return Err(Refusal {
                reason,
                hint: Some("pass `--kind <kind>` with one of the declared kinds".into()),
            });
        }
    };
    let fields = target_fields(schema, kind, &args.field_flags, &source.fields, &mut notes)?;
    let into = (to, schema, kind);
    let anchors = anchors_for(root, into, source, &args.anchors, &mut notes)?;
    let planned =
        moved_files_as_planned(root, parent_of(&source.rel), files, schema.files.get(kind));
    let title = format!("{:?}", args.title.as_deref().unwrap_or(&source.title));
    let write = StatusWrite {
        box_key: to,
        verb: "add",
        dir: &target.dir,
        entry: &title,
        entry_key: None,
        kind,
        status: schema.initial_for(kind),
        // A promote takes no `--attach`: a file the target needs is attached to the source entry.
        attach_via: Some((source_box, &source.key)),
    };
    gate(root, schema, &write, &planned)?;
    let hashes = if schema.files.contains_key(kind) {
        let source_hash = crate::librarian::lifecycle::file_contract::hash_file_rel(
            parent_of(&source.rel),
            &source.key,
        );
        let hashed = super::contract::hashed_names(schema, kind);
        Some(super::files::plan_moved_hashes(
            root,
            &target.dir,
            &source_hash,
            (source_box, &source.key),
            hashed,
            &planned,
        )?)
    } else {
        None
    };
    Ok(TargetPlan {
        kind: Some(kind.to_string()),
        planned,
        hashes,
        fields,
        anchors,
        notes,
    })
}

/// The folder of the repo-relative file `rel`.
fn parent_of(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// Before anything is filed: refuse committed files of the entry that git ignores in the target box
/// `to` ([`refuse_ignored`]), where `git add` would refuse their new paths. A target box that cannot
/// be read is left to the filing, which words its refusal.
fn committed_ready(
    root: &Path,
    to: &str,
    source: &Source,
    files: &[EntryFile],
) -> Result<(), Refusal> {
    if !files.iter().any(|f| !f.hidden) {
        return Ok(());
    }
    let Ok(target) = load_collection_lenient(root, to) else {
        return Ok(());
    };
    let dir = target.dir.trim_matches('/');
    let dests: Vec<String> = files
        .iter()
        .filter(|f| !f.hidden)
        .filter_map(|f| {
            f.rel
                .split_once('/')
                .and_then(|(_, rest)| rest.split_once('/'))
        })
        .map(|(_, below)| format!("{dir}/{FILES_DIR}/{ANY_KEY}/{below}"))
        .collect();
    refuse_ignored(
        root,
        &dests,
        &format!(
            "move them to {}/{HIDDEN_DIR}/{}/ to keep them on this machine only",
            parent_of(&source.rel),
            source.key
        ),
        "nothing is filed",
    )
}

/// Before anything is filed, for an entry with local files (below `.hidden/`, here or in the main
/// checkout of a linked worktree): refuse a linked worktree, where a local file lives in one checkout
/// only, naming the main checkout; then make git ignore the `.hidden/` folder of the target box
/// ([`prepare_hidden_for`]). `Ok(true)` when `.gitignore` gained the line. A target box that cannot
/// be read is left to the filing, which words its refusal.
fn hidden_ready(
    root: &Path,
    key: &str,
    to: &str,
    source: &Source,
    files: &[EntryFile],
) -> Result<bool, Refusal> {
    let from_dir = parent_of(&source.rel);
    let wt = linked_worktree(root);
    let hidden_in_main = wt.as_ref().is_some_and(|wt| {
        entry_files(&wt.main, from_dir, &source.key)
            .iter()
            .any(|f| f.hidden)
    });
    if !hidden_in_main && !files.iter().any(|f| f.hidden) {
        return Ok(false);
    }
    if let Some(wt) = wt {
        return Err(hidden_in_a_worktree(key, &source.key, to, &wt));
    }
    let Ok(target) = load_collection_lenient(root, to) else {
        return Ok(false);
    };
    prepare_hidden_for(
        root,
        &target.dir,
        &format!(
            "the entry {} has local files below .hidden/, which stay out of git in box `{to}`",
            source.key
        ),
        &format!("move them to files/{}/ to commit them", source.key),
        "nothing is filed",
    )
    .map_err(|e| e.refusal)
}

/// The refusal of a promotion of an entry with local files in the linked worktree `wt`: a local file
/// lives in the checkout that holds it, and git deletes the worktree's local files with it.
fn hidden_in_a_worktree(key: &str, source_key: &str, to: &str, wt: &LinkedWorktree) -> Refusal {
    let slash = crate::util::fs::to_forward_slash;
    let (checkout, main) = (slash(&wt.checkout), slash(&wt.main));
    Refusal {
        reason: format!(
            "the entry {source_key} has local files below .hidden/, and the checkout {checkout} is a \
             linked worktree of the main checkout {main}: a local file lives in the checkout that \
             holds it, and git deletes the worktree's local files with it"
        ),
        hint: Some(format!(
            "run it in the main checkout: codescout box --project {} {} promote {} --to {}",
            quoted(&main),
            quoted(key),
            quoted(source_key),
            quoted(to)
        )),
    }
}

/// What [`file_new`] did.
struct FiledNew {
    /// The answer of the filing.
    created: Value,
    /// Whether the anchors are written: the entry is filed either way.
    anchored: bool,
}

/// File `new` in the box `to` through its `add`, with the anchors of `merged`, and say in `notes`
/// what became of them. An anchor that only the source brings and a live entry holds is left behind.
async fn file_new(
    door: &dyn DocDoor,
    to: &str,
    new: &NewBoxEntry<'_>,
    ctx: &AddContext<'_>,
    merged: &MergedAnchors,
    notes: &mut Vec<String>,
) -> Result<FiledNew> {
    let mut merged = merged.clone();
    let filed = loop {
        let ctx = AddContext {
            anchors: &merged.all,
            ..*ctx
        };
        let filed = file_with(door, to, new, &ctx).await;
        let refused = filed.as_ref().err();
        if let Some(near) = refused.and_then(|e| e.downcast_ref::<NearDuplicate>()) {
            let held: Vec<String> = near
                .matches
                .iter()
                .flat_map(|m| m.anchors.clone())
                .collect();
            // Nothing is filed yet: file it again without the anchors that are held.
            if merged.leave(&held, &near.to_string()) {
                continue;
            }
        }
        break filed;
    };
    let (created, failed) = match filed {
        Ok(created) => (created, None),
        Err(e) => {
            let unanchored = e.downcast_ref::<FiledWithoutAnchors>();
            let Some(created) = unanchored.map(|filed| filed.created.clone()) else {
                return Err(e);
            };
            (created, Some(refusal_of(e).reason))
        }
    };
    let key = created["key"].as_str().unwrap_or("<entry>");
    notes.extend(merged.notes(to, key, failed.as_deref()));
    Ok(FiledNew {
        anchored: failed.is_none(),
        created,
    })
}

/// The `add` that `ctx` asks for: the one that writes anchors when it has some.
async fn file_with(
    door: &dyn DocDoor,
    to: &str,
    new: &NewBoxEntry<'_>,
    ctx: &AddContext<'_>,
) -> Result<Value> {
    if ctx.anchors.is_empty() {
        file_entry_in(door, to, new, ctx).await
    } else {
        file_decision_in(door, to, new, ctx).await
    }
}

/// The writes of [`steps`], once everything that can refuse first was checked: file the target, move
/// the files of the entry beside it and point the links of every filed entry at them, then close the
/// source.
#[allow(clippy::too_many_arguments)]
async fn deliver(
    door: &dyn DocDoor,
    key: &str,
    args: &PromoteArgs,
    source: Source,
    files: Vec<EntryFile>,
    target: &TargetPlan,
    gitignore: bool,
    guard: &BranchGuard<'_>,
    rec: &Recorder,
) -> Result<Done, Stop> {
    let root = door.root();
    let mut notes = target.notes.clone();
    // The entries filed in the target box: the new entry, then the children of a split body.
    let mut filed: Vec<Filed> = Vec::new();
    let mut unanchored = false;
    let placed = match &args.target {
        Target::File(path) => Placed::File(file_target(root, path)?),
        Target::Box(to) => {
            let title = args.title.as_deref().unwrap_or(&source.title);
            let body = with_provenance(args.body.as_deref().unwrap_or(&source.body), &source.key);
            let new = NewBoxEntry {
                kind: target.kind.as_deref().or(args.kind.as_deref()),
                title,
                body: &body,
                status: None,
                fields: target.fields.as_ref(),
                tags: &source.tags,
            };
            // The source holds its anchors until it is closed: they pass to the new entry.
            let replaced = [source.key.as_str()];
            let ctx = AddContext {
                distinct_from: &args.distinct_from,
                replaces: &replaced,
                planned: &target.planned,
                ..AddContext::default()
            };
            let merged = &target.anchors;
            let first = file_new(door, to, &new, &ctx, merged, &mut notes).await;
            let (new_entry, used) = match first {
                Ok(filed) => (filed, title.to_string()),
                Err(e) => {
                    let refusal = target_refused(e, args, &source, root, key, to);
                    if args.title.is_some() || !refusal.reason.contains("give a title") {
                        return Err(refusal.into());
                    }
                    let mut last_err = refusal;
                    let mut filed_stem = None;
                    for n in 2..=20u32 {
                        let Some(candidate) = suffixed_stem(&source.key, title, n) else {
                            break;
                        };
                        let retry_ctx = AddContext {
                            fixed_stem: Some(&candidate),
                            ..ctx
                        };
                        match file_new(door, to, &new, &retry_ctx, merged, &mut notes).await {
                            Ok(filed) => {
                                let target_key = filed.created["key"]
                                    .as_str()
                                    .unwrap_or(&candidate)
                                    .to_string();
                                notes.push(format!(
                                    "the key {} already exists; filed under key `{target_key}` with the full title",
                                    source.key
                                ));
                                filed_stem = Some(filed);
                                break;
                            }
                            Err(e) => {
                                let r = target_refused(e, args, &source, root, key, to);
                                let collide = r.reason.contains("give a title");
                                last_err = r;
                                if !collide {
                                    return Err(last_err.into());
                                }
                            }
                        }
                    }
                    match filed_stem {
                        Some(filed) => (filed, title.to_string()),
                        None => return Err(last_err.into()),
                    }
                }
            };
            let FiledNew { created, anchored } = new_entry;
            unanchored = !anchored;
            let understood = created["understood"].as_array().into_iter().flatten();
            notes.extend(understood.filter_map(Value::as_str).map(str::to_string));
            let rel = rel_of(root, &created);
            let name = rel.rsplit('/').next().unwrap_or(&rel);
            let target_key = created["key"].as_str().map_or_else(
                || name.strip_suffix(".md").unwrap_or(name).to_string(),
                str::to_string,
            );
            filed.push(Filed {
                title: used,
                key: target_key.clone(),
                rel: rel.clone(),
            });
            for child in created["children"].as_array().into_iter().flatten() {
                let path = child["path"].as_str().unwrap_or_default();
                let at = if Path::new(path).is_absolute() {
                    json!({ "abs_path": path })
                } else {
                    json!({ "rel_path": path })
                };
                filed.push(Filed {
                    title: child["title"].as_str().unwrap_or_default().to_string(),
                    key: child["key"].as_str().unwrap_or_default().to_string(),
                    rel: rel_of(root, &at),
                });
            }
            Placed::Entry {
                box_key: to.clone(),
                key: target_key,
                rel,
            }
        }
    };
    for entry in &filed {
        rec.note_written(&entry.rel);
    }
    let line = match &placed {
        Placed::Entry { key, .. } => format!("**Promoted to:** [[{key}]]"),
        Placed::File(path) => format!("**Promoted to:** {path}"),
    };
    let (mut moved, mut stale) = (Vec::new(), Vec::new());
    let mut hash_pair: Option<(String, String)> = None;
    let mut stay = Vec::new();
    // The files that move with the entry still count for the contract at the close.
    let planned = moved_files_as_planned(
        root,
        parent_of(&source.rel),
        &files,
        source.schema.files.get(&source.kind),
    );
    match &placed {
        Placed::Entry {
            box_key,
            key: target_key,
            rel,
        } if !files.is_empty() => {
            moved = move_entry_files(
                root,
                parent_of(&source.rel),
                &source.key,
                parent_of(rel),
                target_key,
            )
            .map_err(|e| {
                let failed = FailedMove {
                    placed: &placed,
                    filed: &filed,
                    files: &files,
                    guard,
                };
                Stop::Failed(files_failed(
                    root,
                    key,
                    &source,
                    &line,
                    &failed,
                    &e.to_string(),
                ))
            })?;
            // The target entry holds the hash lines its own contract wants, planned before anything
            // was filed (`target_planned`); only an error of the file system can remain here.
            for p in committed_paths(root, &moved, parent_of(rel)) {
                rec.note_written(&p);
            }
            let any_moved = !moved.is_empty();
            if let Some(plan) = &target.hashes {
                let dir = parent_of(rel);
                super::files::apply_hash_plan(root, dir, target_key, plan).map_err(|e| {
                    // The files moved already, and only the hash file is missing.
                    let failed = FailedMove {
                        placed: &placed,
                        filed: &filed,
                        files: &files,
                        guard,
                    };
                    let mut hint: Vec<String> = e.hint.into_iter().collect();
                    hint.extend(way_on(root, key, &source, &line, &failed));
                    Stop::Failed(Refusal {
                        reason: format!(
                            "the entry {target_key} was filed in box `{box_key}` ({rel}) and the \
                             files of {} moved, but its hash file could not be set: {}; box \
                             `{key}` is not closed",
                            source.key, e.reason
                        ),
                        hint: Some(hint.join("\n")),
                    })
                })?;
                // A hash file that came along and stands is one of the moved files; one the plan
                // created, or removed, is named to the commit line and not to the answer.
                use crate::librarian::lifecycle::file_contract::hash_file_rel;
                let new_hash = hash_file_rel(dir, target_key);
                let in_moved = moved.iter().any(|(_, new)| *new == new_hash);
                let stands = root.join(&new_hash).exists();
                if !stands {
                    moved.retain(|(_, new)| *new != new_hash);
                }
                if in_moved != stands {
                    let pair = (hash_file_rel(parent_of(&source.rel), &source.key), new_hash);
                    for p in committed_paths(root, std::slice::from_ref(&pair), dir)
                        .into_iter()
                        .filter(|p| p != &pair.1 || root.join(p).exists())
                    {
                        rec.note_written(&p);
                    }
                    hash_pair = Some(pair);
                }
            }
            if any_moved {
                for entry in &filed {
                    if let Some(why) = point_links(
                        door,
                        root,
                        box_key,
                        entry,
                        (parent_of(&source.rel), &source.key),
                        target_key,
                    )
                    .await
                    {
                        notes.push(why.clone());
                        stale.push(why);
                    }
                }
            }
        }
        Placed::File(_) => stay = files,
        _ => {}
    }
    box_close_with(door, key, &source.key, PROMOTED, Some(&line), &planned)
        .await
        .map_err(|e| {
            let parts: Vec<&str> = filed.iter().skip(1).map(|f| f.rel.as_str()).collect();
            let mut r = close_failed(key, &source, &line, &placed, &parts, &refusal_of(e).reason);
            if let Placed::Entry { rel, key: new, .. } = &placed {
                let folders = moved_folders(&moved, parent_of(rel), new);
                if !folders.is_empty() {
                    r.reason.push_str(&format!(
                        "; the files of {} moved to {}",
                        source.key,
                        folders.join(" and ")
                    ));
                }
            }
            for why in &stale {
                r.reason.push_str(&format!("; {why}"));
            }
            // A promotion to a file has written nothing; one to a box has filed its target entry.
            match &placed {
                Placed::Entry { .. } => Stop::Failed(r),
                Placed::File(_) => Stop::Refused(r),
            }
        })?;
    rec.note_written(&source.rel);
    let committed = match &placed {
        Placed::Entry { rel, .. } => {
            let dir = parent_of(rel);
            let mut paths = committed_paths(root, &moved, dir);
            // The hash file the rewrite set: its old path when git tracked it (a deletion if it is
            // gone), its new path when it stands.
            if let Some(pair) = &hash_pair {
                let new = &pair.1;
                paths.extend(
                    committed_paths(root, std::slice::from_ref(pair), dir)
                        .into_iter()
                        .filter(|p| p != new || root.join(p).exists()),
                );
            }
            paths
        }
        Placed::File(_) => Vec::new(),
    };
    // The first filed entry is the new entry; the others are the children of a split body.
    let children = filed.into_iter().skip(1).map(|f| f.rel).collect();
    Ok(Done {
        source,
        placed,
        children,
        moved,
        committed,
        stay,
        gitignore,
        gitignore_dirty: gitignore_dirty(root, gitignore),
        unanchored,
        notes,
    })
}

/// An entry a promotion filed in the target box: the new entry, or a child of a body split under
/// the box's `entry_cap`.
struct Filed {
    title: String,
    key: String,
    /// Repo-relative.
    rel: String,
}

/// The file a `doc(create)` answer (or a child of one) names, relative to `root`: its `abs_path`
/// when it has one, else its git-root-relative `rel_path` (the answer of an opted-in checkout,
/// E4c-2), which `created_path` reads either way.
fn rel_of(root: &Path, created: &Value) -> String {
    let abs = crate::memory::intent::boxes::created_path(root, created);
    Path::new(&abs)
        .strip_prefix(root)
        .map(crate::util::fs::to_forward_slash)
        .unwrap_or(abs)
}

/// Point the links of the filed `entry` of the box `box_key` at the files of `new_key`
/// ([`rewrite_file_links`], through the door). An entry whose file holds no link of `old_key` is
/// not written. A failed write is said in the note it returns.
async fn point_links(
    door: &dyn DocDoor,
    root: &Path,
    box_key: &str,
    entry: &Filed,
    (from_dir, old_key): (&str, &str),
    new_key: &str,
) -> Option<String> {
    let to_dir = parent_of(&entry.rel);
    if std::fs::read_to_string(root.join(&entry.rel))
        .is_ok_and(|text| rewrite_file_links(&text, from_dir, old_key, to_dir, new_key) == text)
    {
        return None;
    }
    let change = |b: &str| Ok(rewrite_file_links(b, from_dir, old_key, to_dir, new_key));
    let e = box_rewrite(door, box_key, &entry.title, change)
        .await
        .err()?;
    Some(format!(
        "the links of {} still name files/{old_key}/ and .hidden/{old_key}/ ({}); edit them to \
         name files/{new_key}/ and .hidden/{new_key}/",
        entry.key,
        refusal_of(e).reason
    ))
}

/// Whether the repo-relative `rel` lies below the `.hidden/` folder of the box folder `dir`.
fn is_hidden(rel: &str, dir: &str) -> bool {
    rel.strip_prefix(dir)
        .and_then(|r| r.strip_prefix('/'))
        .is_some_and(|r| r.starts_with(&format!("{HIDDEN_DIR}/")))
}

/// The folders `moved` filled below the box folder `dir` for the entry `key`: `<dir>/files/<key>/`
/// and `<dir>/.hidden/<key>/`, each when a file went there.
fn moved_folders(moved: &[(String, String)], dir: &str, key: &str) -> Vec<String> {
    [false, true]
        .into_iter()
        .filter(|hidden| moved.iter().any(|(_, new)| is_hidden(new, dir) == *hidden))
        .map(|hidden| {
            let top = if hidden { HIDDEN_DIR } else { FILES_DIR };
            format!("{dir}/{top}/{key}/")
        })
        .collect()
}

/// The paths the commit line names for the committed files of `moved` (those not below the
/// `.hidden/` folder of the target box folder `dir`): each old path git tracks, then each new one.
/// An old path git never saw is left out, or `git add` would fail on it.
fn committed_paths(root: &Path, moved: &[(String, String)], dir: &str) -> Vec<String> {
    let ours: Vec<&(String, String)> = moved
        .iter()
        .filter(|(_, new)| !is_hidden(new, dir))
        .collect();
    if ours.is_empty() {
        return Vec::new();
    }
    let out = super::batch::git(root)
        .args(["ls-files", "-z", "--"])
        .args(ours.iter().map(|(old, _)| old.as_str()))
        .output();
    let tracked: Vec<String> = out
        .ok()
        .filter(|o| o.status.success())
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .split_terminator('\0')
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let mut paths = Vec::new();
    for (old, new) in ours {
        if tracked.contains(old) {
            paths.push(old.clone());
        }
        paths.push(new.clone());
    }
    paths
}

/// How many times `pat` occurs in `text`, overlapping occurrences included.
fn occurrences(text: &str, pat: &str) -> usize {
    let (mut n, mut at) = (0, 0);
    while let Some(i) = text[at..].find(pat) {
        n += 1;
        at += i + text[at + i..].chars().next().map_or(1, char::len_utf8);
    }
    n
}

/// One `edit` command for each line of the entry file `text` that links the folders of `from`
/// (directory, key), in the order to run them, each turning the line to the folders of `to`.
/// `edit` replaces the one occurrence of its `--old`: a line that occurs more than once is named with
/// the lines around it until it is unique (a JSON `{"old", "new"}` carries the line breaks), against
/// the text as the commands before it leave it.
fn link_edits(
    box_key: &str,
    entry_key: &str,
    text: &str,
    (from_dir, old): (&str, &str),
    (to_dir, new): (&str, &str),
) -> Vec<String> {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    // `edit` reads the body: a window never reaches across the frontmatter.
    let body_start = match lines.first().map(String::as_str) {
        Some("---") => lines
            .iter()
            .skip(1)
            .position(|l| l == "---")
            .map_or(0, |i| i + 2),
        _ => 0,
    };
    let mut cmds = Vec::new();
    for i in 0..lines.len() {
        let pointed = rewrite_file_links(&lines[i], from_dir, old, to_dir, new);
        if pointed == lines[i] {
            continue;
        }
        let (lo, hi) = if i >= body_start {
            (body_start, lines.len() - 1)
        } else {
            (0, body_start.saturating_sub(1))
        };
        let whole = lines.join("\n");
        let (mut s, mut e) = (i, i);
        while occurrences(&whole, &lines[s..=e].join("\n")) > 1 {
            if (e - s) % 2 == 0 && s > lo {
                s -= 1;
            } else if e < hi {
                e += 1;
            } else if s > lo {
                s -= 1;
            } else {
                break;
            }
        }
        let before = lines[s..=e].join("\n");
        lines[i] = pointed;
        let after = lines[s..=e].join("\n");
        let change = if s == e {
            format!("--old {} --new {}", quoted(&before), quoted(&after))
        } else {
            quoted(&json!({"old": before, "new": after}).to_string())
        };
        cmds.push(format!(
            "codescout box {} edit {} {change}",
            quoted(box_key),
            quoted(entry_key)
        ));
    }
    cmds
}

/// What [`files_failed`] reads of a move that failed after the target was filed.
struct FailedMove<'a> {
    placed: &'a Placed,
    /// The entries filed in the target box, whose links still name the old key.
    filed: &'a [Filed],
    /// The files of the source before the move.
    files: &'a [EntryFile],
    guard: &'a BranchGuard<'a>,
}

/// The refusal for files that could not move after the target was written: the target entry
/// exists and the source is not closed. The reason says which folders moved already (a move that
/// failed partway) or that the source box is unchanged; the hint is the whole way on: the folders
/// still to move, one `edit` per line of a filed entry that links the old folders, the command that
/// closes the source, and the line that commits the promotion, which names the committed files at
/// their new paths and never a local one ([`close_failed`] for the close itself).
fn files_failed(
    root: &Path,
    key: &str,
    source: &Source,
    line: &str,
    failed: &FailedMove<'_>,
    why: &str,
) -> Refusal {
    let Placed::Entry {
        box_key,
        key: new,
        rel,
    } = failed.placed
    else {
        return Refusal::new(why);
    };
    let (from, to, old) = (parent_of(&source.rel), parent_of(rel), source.key.as_str());
    let left = entry_files(root, from, old);
    let folder = |dir: &str, hidden: bool, k: &str| {
        format!("{dir}/{}/{k}/", if hidden { HIDDEN_DIR } else { FILES_DIR })
    };
    let had = |hidden: bool| failed.files.iter().any(|f| f.hidden == hidden);
    let is_left = |hidden: bool| left.iter().any(|f| f.hidden == hidden);
    let moved: Vec<String> = [false, true]
        .into_iter()
        .filter(|h| had(*h) && !is_left(*h))
        .map(|h| folder(to, h, new))
        .collect();
    // `cp -R A/. B/` fills B whether it exists or not; `mv A/ B/` would nest A in an existing B.
    let to_move: Vec<String> = [false, true]
        .into_iter()
        .filter(|h| is_left(*h))
        .map(|h| {
            let (src, dest) = (folder(from, h, old), folder(to, h, new));
            format!(
                "mkdir -p {d} && cp -R {} {d} && rm -r {}",
                quoted(&format!("{src}.")),
                quoted(&src),
                d = quoted(&dest)
            )
        })
        .collect();
    let state = if moved.is_empty() {
        format!("box `{key}` is unchanged")
    } else {
        format!(
            "{} moved already, and box `{key}` is not closed",
            moved.join(" and ")
        )
    };
    let mut hint = Vec::new();
    if !to_move.is_empty() {
        hint.push(format!(
            "clear the cause first ({}), then run: {}",
            why.replace('\n', " "),
            to_move.join(" && ")
        ));
    }
    hint.extend(way_on(root, key, source, line, failed));
    Refusal {
        reason: format!(
            "the entry {new} was filed in box `{box_key}` ({rel}), but the files of {old} could not \
             move: {why}; {state}"
        ),
        hint: Some(hint.join("\n")),
    }
}

/// The lines of a hint that finish a promotion whose target is filed and whose files stand under it:
/// one `edit` per line of a filed entry that links the old folders, the command that closes the
/// source, and the line that commits the promotion, which names the committed files at their new
/// paths and never a local one.
fn way_on(
    root: &Path,
    key: &str,
    source: &Source,
    line: &str,
    failed: &FailedMove<'_>,
) -> Vec<String> {
    let Placed::Entry {
        box_key,
        key: new,
        rel,
    } = failed.placed
    else {
        return Vec::new();
    };
    let (from, to, old) = (parent_of(&source.rel), parent_of(rel), source.key.as_str());
    let mut hint = Vec::new();
    let edits: Vec<String> = failed
        .filed
        .iter()
        .flat_map(|entry| {
            let text = std::fs::read_to_string(root.join(&entry.rel)).unwrap_or_default();
            link_edits(box_key, &entry.key, &text, (from, old), (to, new))
        })
        .collect();
    if !edits.is_empty() {
        hint.push("point the links of the new entry at them:".to_string());
        hint.extend(edits);
    }
    hint.push("close the source:".to_string());
    hint.push(close_command(key, &source.key, line));
    let pairs: Vec<(String, String)> = failed
        .files
        .iter()
        .filter(|f| !f.hidden)
        .map(|f| {
            (
                format!("{from}/{}", f.rel),
                format!("{to}/{}", rewrite_file_links(&f.rel, from, old, to, new)),
            )
        })
        .collect();
    let committed = committed_paths(root, &pairs, to);
    let mut paths = vec![source.rel.as_str()];
    paths.extend(failed.filed.iter().map(|e| e.rel.as_str()));
    paths.extend(committed.iter().map(String::as_str));
    let guard = failed.guard;
    guard.again(&source.rel, close_again(key, &source.key, line));
    carry_moved(root, guard, &committed);
    match guard.commit_line(key, "promote", old, &paths) {
        Ok(git) => {
            hint.push(
                "commit the promotion with this line, in place of the one close prints:".into(),
            );
            hint.push(git);
        }
        Err(why) => hint.push(format!("no commit line: {why}")),
    }
    hint
}

/// The answer of a promotion that wrote: the key of the new entry (the path of a file target), one
/// line per folder of files that moved (or the one line that says they stay, with `--to-file`), the
/// `.gitignore` line when this call added it, and the one line that commits both entry files and the
/// committed files that moved ([`commit_line`]); a path or key that no one-line command can carry is
/// said, not printed broken. No printed git line names a local file.
fn answer(json: bool, key: &str, done: &Done, guard: &BranchGuard<'_>) -> Outcome {
    let Done {
        source,
        placed,
        children,
        moved,
        committed,
        stay,
        gitignore,
        gitignore_dirty,
        ..
    } = done;
    let mut paths = vec![source.rel.as_str()];
    let (first, target) = match placed {
        Placed::Entry { box_key, key, rel } => {
            paths.push(rel);
            (
                key.clone(),
                json!({"box": box_key, "key": key, "path": rel}),
            )
        }
        Placed::File(path) => (path.clone(), json!({"file": path})),
    };
    paths.extend(children.iter().map(String::as_str));
    paths.extend(committed.iter().map(String::as_str));
    let mut lines = Vec::new();
    if let Placed::Entry { rel, key: new, .. } = placed {
        let (from, to) = (parent_of(&source.rel), parent_of(rel));
        for folder in moved_folders(moved, to, new) {
            let hidden = is_hidden(&folder, to);
            let n = moved
                .iter()
                .filter(|(_, path)| is_hidden(path, to) == hidden)
                .count();
            let top = if hidden { HIDDEN_DIR } else { FILES_DIR };
            lines.push(format!(
                "moved {from}/{top}/{}/ to {folder} ({})",
                source.key,
                files_count(n, hidden)
            ));
        }
    }
    if !stay.is_empty() {
        let folders: Vec<String> = [false, true]
            .into_iter()
            .filter_map(|hidden| {
                let n = stay.iter().filter(|f| f.hidden == hidden).count();
                let top = if hidden { HIDDEN_DIR } else { FILES_DIR };
                (n > 0).then(|| format!("{top}/{}/ ({})", source.key, files_count(n, hidden)))
            })
            .collect();
        lines.push(format!("files stay in {key}: {}", folders.join(", ")));
    }
    let line = match placed {
        Placed::Entry { key, .. } => format!("**Promoted to:** [[{key}]]"),
        Placed::File(path) => format!("**Promoted to:** {path}"),
    };
    guard.again(&source.rel, close_again(key, &source.key, &line));
    carry_moved(guard.root(), guard, committed);
    if let Placed::Entry { rel, .. } = placed {
        for (_, new) in moved
            .iter()
            .filter(|(_, new)| is_hidden(new, parent_of(rel)))
        {
            guard.hides(new);
        }
    }
    if *gitignore {
        guard.carries(".gitignore");
    }
    let commit = guard.commit_line(key, "promote", &source.key, &paths);
    // Where no commit is made, the refusal of the promotion names `.gitignore` too.
    let ignore = gitignore.then(|| match guard.refuses() {
        true => None,
        false => Some(commit_line(key, "ignore", ".hidden/", &[".gitignore"])),
    });
    if let Some(line) = &ignore {
        lines.push(hidden_added(*gitignore_dirty));
        lines.extend(line.clone().map(|line| line.unwrap_or_else(|why| why)));
    }
    let stdout = match (json, &commit) {
        (true, commit) => {
            let mut v = json!({
                "done": true, "box": key, "key": source.key, "path": source.rel, "target": target,
            });
            match commit {
                Ok(line) => v["commit"] = json!(line),
                Err(why) => {
                    v["commit"] = Value::Null;
                    v["commit_not_printed"] = json!(why);
                }
            }
            if let (false, Placed::Entry { rel, .. }) = (moved.is_empty(), placed) {
                v["moved"] = json!(moved
                    .iter()
                    .map(|(from, to)| json!({
                        "from": from,
                        "to": to,
                        "state": if is_hidden(to, parent_of(rel)) { "hidden" } else { "committed" },
                    }))
                    .collect::<Vec<_>>());
            }
            if !stay.is_empty() {
                v["files_stay"] = file_values(parent_of(&source.rel), stay);
            }
            if let Some(line) = &ignore {
                v["gitignore"] = json!({
                    "path": ".gitignore", "note": hidden_added(*gitignore_dirty),
                    "commit": line.as_ref().and_then(|line| line.as_ref().ok()),
                });
            }
            format!("{v}\n")
        }
        (false, commit) => {
            let last = match commit {
                Ok(line) => line.clone(),
                Err(why) => format!("no commit line: {why}"),
            };
            let mut text = format!("{first}\n");
            for line in lines.iter().chain(std::iter::once(&last)) {
                text.push_str(line);
                text.push('\n');
            }
            text
        }
    };
    Outcome { code: 0, stdout }
}

/// `1 committed file`, `2 hidden files`.
fn files_count(n: usize, hidden: bool) -> String {
    let state = if hidden { "hidden" } else { "committed" };
    format!("{n} {state} file{}", if n == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::super::tests::Repo;
    use super::super::write::close_through;
    use super::*;
    use crate::error::RecoverableError;
    use crate::librarian::lifecycle::relations::{is_backward, relation_labels, relations};
    use std::path::PathBuf;
    use std::sync::Mutex;

    /// A door over every box of the repository: it answers `create` by writing the entry file, as
    /// `doc` does, `get` and `update` of an entry file by reading and rewriting its body, and fails
    /// every `update` when `fail_update`. Every other action is refused.
    struct PromoteDoor {
        root: PathBuf,
        calls: Mutex<Vec<Value>>,
        fail_update: bool,
        /// Refuse a `create` whose title has no `(from` in it, with the refusal `doc` gives for a
        /// key that exists.
        collide_plain: bool,
        /// Fail an `update` whose new body holds this text.
        fail_body: Option<String>,
    }

    impl PromoteDoor {
        fn new(r: &Repo) -> PromoteDoor {
            PromoteDoor {
                root: std::fs::canonicalize(r.path()).unwrap(),
                calls: Mutex::new(Vec::new()),
                fail_update: false,
                collide_plain: false,
                fail_body: None,
            }
        }

        fn actions(&self) -> Vec<String> {
            self.calls
                .lock()
                .unwrap()
                .iter()
                .map(|c| c["action"].as_str().unwrap_or_default().to_string())
                .collect()
        }

        fn file_of(&self, id: &str) -> Option<PathBuf> {
            let mut dirs = vec![self.root.join("docs/boxes")];
            while let Some(dir) = dirs.pop() {
                for e in std::fs::read_dir(&dir).ok()?.flatten() {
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

        fn split(text: &str) -> (&str, &str) {
            let end = text[3..].find("\n---\n").expect("a frontmatter") + 3 + 5;
            text.split_at(end)
        }
    }

    #[async_trait::async_trait]
    impl DocDoor for PromoteDoor {
        async fn call(&self, input: Value) -> Result<Value> {
            self.calls.lock().unwrap().push(input.clone());
            match input["action"].as_str() {
                Some("get") => {
                    let id = input["id"].as_str().unwrap();
                    let Some(path) = self.file_of(id) else {
                        return Err(RecoverableError::new(format!(
                            "`id`: no committed or working-tree document of this checkout has \
                                 the key `{id}`"
                        ))
                        .into());
                    };
                    let text = std::fs::read_to_string(path).unwrap();
                    return Ok(json!({"id": id, "body": PromoteDoor::split(&text).1}));
                }
                Some("update") => {
                    let failing = self.fail_body.as_deref().is_some_and(|text| {
                        input["patch"]["body"]
                            .as_str()
                            .is_some_and(|body| body.contains(text))
                    });
                    if failing {
                        anyhow::bail!("the entry file is locked");
                    }
                    if self.fail_update {
                        anyhow::bail!("the librarian database is locked");
                    }
                    let id = input["id"].as_str().unwrap();
                    let path = self.file_of(id).expect("an update of a known entry");
                    let text = std::fs::read_to_string(&path).unwrap();
                    let mut head = PromoteDoor::split(&text).0.to_string();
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
                    return Ok(json!({"id": id}));
                }
                Some("create") => {
                    if self.collide_plain
                        && !input
                            .get("extra")
                            .and_then(|e| e.get("fixed_stem"))
                            .and_then(Value::as_str)
                            .is_some_and(|s| s.ends_with("-2") || s.ends_with("-3"))
                    {
                        return Err(RecoverableError::new(
                            "the new entry x.md has the key \"k\", which y.md already has (keys are \
                             repository-wide); give a title that makes another key",
                        )
                        .into());
                    }
                }
                _ => anyhow::bail!("the fake door answers create, get and update only"),
            }
            let slug = input["title"]
                .as_str()
                .unwrap()
                .to_lowercase()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join("-");
            let key = format!("2026-11-22-{slug}");
            let collection = input["collection"].as_str().unwrap();
            let abs = self
                .root
                .join(format!("docs/boxes/{collection}/{collection}/{key}.md"));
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
    }

    const SRC: &str = "docs/boxes/s/s/2026-11-05-cache-policy.md";
    const SRC_KEY: &str = "2026-11-05-cache-policy";
    /// The entry of the box `n`: keys are repository-wide, and the fake door finds a file by key.
    const N_KEY: &str = "2026-11-05-cache-policy-n";

    fn readme(r: &Repo, key: &str, kinds: &str, statuses: &str) {
        r.write(
            &format!("docs/boxes/{key}/{key}/readme.md"),
            &format!(
                "---\ntitle: {key}\nlifetime: ledger\nentry_kinds: [{kinds}]\nstatuses: {{{statuses}}}\ninitial_status: open\n---\nThe readme body.\n"
            ),
        );
    }

    fn entry(r: &Repo, box_key: &str, name: &str, title: &str, status: &str) {
        r.write(
            &format!("docs/boxes/{box_key}/{box_key}/{name}.md"),
            &format!(
                "---\nentry_kind: finding\ntitle: {title}\nstatus: {status}\nstatus_since: 2026-11-05\ncreated: 2026-11-05\n---\nCache everything.\n"
            ),
        );
    }

    /// The source box `s` (declares `promoted: terminal`) with one open entry `Cache policy`; the
    /// target box `t` with the one kind `lesson`; the box `m` with two kinds; the source box `n`,
    /// which does not declare `promoted`, with one entry.
    fn boxes() -> Repo {
        let r = Repo::new();
        readme(
            &r,
            "s",
            "finding",
            "open: open, promoted: terminal, done: terminal",
        );
        readme(&r, "t", "lesson", "open: open, done: terminal");
        readme(&r, "m", "a, b", "open: open, done: terminal");
        readme(&r, "n", "finding", "open: open, done: terminal");
        entry(&r, "s", SRC_KEY, "Cache policy", "open");
        entry(&r, "n", N_KEY, "Cache policy", "open");
        r
    }

    fn strings(args: &[&str]) -> Vec<String> {
        args.iter().map(|s| s.to_string()).collect()
    }

    async fn run(door: &dyn DocDoor, key: &str, args: &[&str], stdin: &str, json: bool) -> Outcome {
        match parse(&strings(args), &mut stdin.as_bytes(), &mut Vec::new()) {
            Ok(parsed) => {
                promote_in(door, key, &parsed, json, &mut Vec::new(), &Recorder::none()).await
            }
            Err(r) => refused(json, &r),
        }
    }

    fn text_of(r: &Repo, rel: &str) -> String {
        std::fs::read_to_string(r.path().join(rel)).unwrap()
    }

    fn files_of(r: &Repo, box_key: &str) -> Vec<String> {
        let mut names: Vec<String> =
            std::fs::read_dir(r.path().join(format!("docs/boxes/{box_key}/{box_key}")))
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
        names.sort();
        names
    }

    fn git(dir: &Path, args: &[&str]) -> String {
        let out = std::process::Command::new("git")
            .current_dir(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=/dev/null",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8(out.stdout)
            .unwrap()
            .trim_end()
            .to_string()
    }

    #[tokio::test]
    async fn promote_writes_both_labels_and_sets_promoted() {
        let r = boxes();
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        let target_key = out.stdout.lines().next().unwrap().to_string();
        let target = text_of(&r, &format!("docs/boxes/t/t/{target_key}.md"));
        assert!(target.contains("Cache everything."), "{target}");
        assert!(
            target.ends_with(&format!("\n\n**Promoted from:** [[{SRC_KEY}]]\n")),
            "{target}"
        );
        let from = relations(&target);
        let from = from
            .iter()
            .find(|rel| rel.label == "Promoted from")
            .unwrap_or_else(|| panic!("no Promoted from relation: {from:?}"));
        assert!(is_backward(&from.label));
        let source = text_of(&r, SRC);
        assert!(source.contains("\nstatus: promoted\n"), "{source}");
        assert!(
            source.contains(&format!("**Promoted to:** [[{target_key}]]")),
            "{source}"
        );
        assert!(
            relation_labels(&source)
                .values()
                .any(|l| l == "Promoted to"),
            "{source}"
        );
        assert!(
            source.contains("Cache everything."),
            "the body stays: {source}"
        );
    }

    // The new entry carries the tags of the source, so the area survives the move.
    // mutation: `deliver` files the new entry with no tags.
    #[tokio::test]
    async fn promote_carries_the_tags_of_the_source_to_the_new_entry() {
        let r = boxes();
        r.write(
            SRC,
            "---\nentry_kind: finding\ntitle: Cache policy\nstatus: open\nstatus_since: 2026-11-05\ncreated: 2026-11-05\ntags: [retrieval, system]\n---\nCache everything.\n",
        );
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        let created: Vec<Value> = door
            .calls
            .lock()
            .unwrap()
            .iter()
            .filter(|c| c["action"] == "create")
            .cloned()
            .collect();
        assert_eq!(created.len(), 1, "{created:?}");
        assert_eq!(
            created[0]["tags"],
            json!(["retrieval", "system"]),
            "{created:?}"
        );
    }

    // `promote` is a move: a field the target also declares keeps the value the source holds, unless
    // a flag of the call sets it; a field only the source declares stays behind. Before, the new entry
    // had neither `source` nor `marked_by` and 19 lessons needed a script to carry them.
    // docs/boxes/quality/frictions/2026-12-15-box-promote-drops-the-source-s-own-field-values-when-the.md
    #[tokio::test]
    async fn promote_carries_the_source_values_of_the_fields_the_target_also_declares() {
        let r = boxes();
        r.write(
            "docs/boxes/s/s/readme.md",
            "---\ntitle: s\nlifetime: ledger\nentry_kinds: [finding]\n\
             statuses: {open: open, promoted: terminal, done: terminal}\ninitial_status: open\n\
             fields:\n  source: {type: scalar}\n  marked_by: {type: scalar}\n  only_here: {type: scalar}\n---\n\
             The readme body.\n",
        );
        r.write(
            "docs/boxes/t/t/readme.md",
            "---\ntitle: t\nlifetime: ledger\nentry_kinds: [lesson]\n\
             statuses: {open: open, done: terminal}\ninitial_status: open\n\
             fields:\n  source: {type: scalar}\n  marked_by: {type: scalar}\n---\n\
             The readme body.\n",
        );
        r.write(
            SRC,
            "---\nentry_kind: finding\ntitle: Cache policy\nstatus: open\nstatus_since: 2026-11-05\n\
             created: 2026-11-05\nsource: agent\nmarked_by: ana\nonly_here: x\n---\nCache everything.\n",
        );
        let door = PromoteDoor::new(&r);
        let out = run(
            &door,
            "s",
            &["cache", "--to", "t", "--marked_by", "bob"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        let created: Vec<Value> = door
            .calls
            .lock()
            .unwrap()
            .iter()
            .filter(|c| c["action"] == "create")
            .cloned()
            .collect();
        assert_eq!(created.len(), 1, "{created:?}");
        assert_eq!(
            created[0]["extra"],
            json!({"source": "agent", "marked_by": "bob"}),
            "carried `source`, the flag wins for `marked_by`, `only_here` stays: {created:?}"
        );
    }

    #[tokio::test]
    async fn promote_takes_the_kind_title_and_body_of_the_caller() {
        let r = boxes();
        let door = PromoteDoor::new(&r);
        let out = run(
            &door,
            "s",
            &[
                "cache",
                "--to",
                "t",
                "--kind",
                "lesson",
                "--title",
                "Cache rule",
                "--text",
                "body",
                "-",
            ],
            "Always cache.\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(out.stdout.lines().next().unwrap(), "2026-11-22-cache-rule");
        let target = text_of(&r, "docs/boxes/t/t/2026-11-22-cache-rule.md");
        assert!(target.contains("title: \"Cache rule\""), "{target}");
        assert!(target.contains("Always cache.\n"), "{target}");
        assert!(!target.contains("Cache everything."), "{target}");
    }

    #[tokio::test]
    async fn promote_reads_a_lone_text_dash_as_the_body() {
        let r = boxes();
        let door = PromoteDoor::new(&r);
        let mut notes = Vec::new();
        let parsed = parse(
            &strings(&["cache", "--to", "t", "--text", "-"]),
            &mut "From stdin.\n".as_bytes(),
            &mut notes,
        )
        .unwrap();
        assert_eq!(parsed.body.as_deref(), Some("From stdin.\n"));
        assert_eq!(notes, ["read `--text -` as `--text body -`"]);
        let out = run(
            &door,
            "s",
            &["cache", "--to", "t", "--text", "-"],
            "From stdin.\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        let key = out.stdout.lines().next().unwrap();
        let target = text_of(&r, &format!("docs/boxes/t/t/{key}.md"));
        assert!(target.contains("From stdin.\n"), "{target}");
        assert!(!target.contains("Cache everything."), "{target}");
    }

    /// [`promote`] up to the box functions, through `door`, with the notes of the parse added to the
    /// answer.
    async fn run_noted(
        door: &dyn DocDoor,
        key: &str,
        args: &[&str],
        stdin: &str,
        json: bool,
    ) -> Outcome {
        let mut notes = Vec::new();
        match parse(&strings(args), &mut stdin.as_bytes(), &mut notes) {
            Ok(parsed) => {
                let out =
                    promote_in(door, key, &parsed, json, &mut Vec::new(), &Recorder::none()).await;
                super::super::read::with_notes(out, &notes, json)
            }
            Err(r) => refused(json, &r),
        }
    }

    #[tokio::test]
    async fn promote_says_what_it_read_of_its_text_in_text_and_in_json() {
        for (args, stdin, note) in [
            (
                &["cache", "--to", "t", "--text", "-"][..],
                "From stdin.\n",
                "read `--text -` as `--text body -`",
            ),
            (
                &["cache", "--to", "t", "--text", "From stdin."][..],
                "",
                "read `--text <text>` as the body; next time `--text body -`",
            ),
        ] {
            for json in [false, true] {
                let r = boxes();
                let door = PromoteDoor::new(&r);
                let out = run_noted(&door, "s", args, stdin, json).await;
                assert_eq!(out.code, 0, "{args:?}: {out:?}");
                if json {
                    let v: Value = serde_json::from_str(&out.stdout).unwrap();
                    assert_eq!(v["done"], true, "{args:?}: {v}");
                    assert_eq!(v["notes"], json!([note]), "{args:?}: {v}");
                } else {
                    let lines: Vec<&str> = out
                        .stdout
                        .lines()
                        .filter(|l| l.starts_with("note: "))
                        .collect();
                    assert_eq!(lines, [format!("note: {note}")], "{args:?}: {out:?}");
                }
                let name = files_of(&r, "t")
                    .into_iter()
                    .find(|f| f != "readme.md")
                    .expect("the new entry");
                let target = text_of(&r, &format!("docs/boxes/t/t/{name}"));
                assert!(target.contains("From stdin."), "{args:?}: {target}");
            }
        }
    }

    #[tokio::test]
    async fn promote_refuses_a_lone_text_that_two_readings_fit_and_writes_nothing() {
        let r = boxes();
        let door = PromoteDoor::new(&r);
        let source_before = text_of(&r, SRC);
        let target_before = files_of(&r, "t");
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("body.md");
        std::fs::write(&file, "x").unwrap();
        let path = file.to_str().unwrap();
        for lone in ["{\"body\":\"x\"}", "@in.json", path, "--encoded", "body"] {
            let args = ["cache", "--to", "t", "--text", lone];
            let out = run_noted(&door, "s", &args, "x\n", false).await;
            assert_eq!(out.code, 2, "{lone}: {out:?}");
            assert!(out.stdout.starts_with("NOT DONE — "), "{lone}: {out:?}");
        }
        assert_eq!(text_of(&r, SRC), source_before);
        assert_eq!(files_of(&r, "t"), target_before);
    }

    #[tokio::test]
    async fn promote_validates_the_targets_field_flags_before_writing() {
        let r = boxes();
        r.write(
            "docs/boxes/t/t/readme.md",
            "---\ntitle: T\nlifetime: ledger\nentry_kinds: [lesson]\n\
         statuses: {open: open, done: terminal}\ninitial_status: open\nfields:\n\
         \x20 severity: {type: enum, values: [med, high], required: true}\n\
         \x20 areas: {type: list}\n\x20 effort: {type: number}\n---\n",
        );
        with_files(&r, &["a.py"], &["b.pdf"]);
        let door = PromoteDoor::new(&r);
        let source_before = text_of(&r, SRC);
        let target_before = files_of(&r, "t");
        for (fields, message) in [
            (&[][..], "field \"severity\" is required"),
            (
                &["--severity", "low"][..],
                "field \"severity\" does not fit",
            ),
            (&["--bogus=value"][..], "`--bogus=value` is not a flag"),
        ] {
            let mut args = vec!["cache", "--to", "t"];
            args.extend_from_slice(fields);
            let out = run(&door, "s", &args, "", false).await;
            assert_eq!(out.code, 2, "{out:?}");
            assert!(out.stdout.contains(message), "{out:?}");
            assert_eq!(text_of(&r, SRC), source_before);
            assert_eq!(files_of(&r, "t"), target_before);
            assert!(!r.path().join(".gitignore").exists(), "{out:?}");
            assert_eq!(
                text_of(&r, &format!("{S_DIR}/.hidden/{SRC_KEY}/b.pdf")),
                "b.pdf"
            );
            assert!(door.actions().is_empty(), "{out:?}");
        }

        let args = [
            "--severity=med",
            "cache",
            "--to",
            "t",
            "--areas",
            "a b",
            "--areas=c",
            "--effort",
            "3",
        ];
        let parsed = parse(&strings(&args), &mut "".as_bytes(), &mut Vec::new()).unwrap();
        let retry = retry_command("s", "cache", "t", &parsed);
        assert!(retry.contains("--severity=med"), "{retry}");
        assert!(retry.contains("--areas=c"), "{retry}");

        let out = run(&door, "s", &args, "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(text_of(&r, SRC).contains("\nstatus: promoted\n"));
        let calls = door.calls.lock().unwrap();
        let create = calls
            .iter()
            .find(|call| call["action"] == "create")
            .unwrap();
        assert_eq!(
            create["extra"],
            json!({"severity": "med", "areas": ["a b", "c"], "effort": 3})
        );
    }

    #[tokio::test]
    async fn promote_accepts_field_equals_repair_and_teaches_the_field_flag() {
        let r = boxes();
        r.write(
            "docs/boxes/t/t/readme.md",
            "---\ntitle: T\nlifetime: ledger\nentry_kinds: [lesson]\n\
         statuses: {open: open, done: terminal}\ninitial_status: open\nfields:\n\
         \x20 severity: {type: enum, values: [med, high], required: true}\n---\n",
        );
        let door = PromoteDoor::new(&r);
        let out = run(
            &door,
            "s",
            &["cache", "--to", "t", "--field", "severity=high"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout
                .contains("note: read `--field severity=high` as `--severity high`"),
            "{out:?}"
        );
        let calls = door.calls.lock().unwrap();
        let create = calls
            .iter()
            .find(|call| call["action"] == "create")
            .unwrap();
        assert_eq!(create["extra"], json!({"severity": "high"}));
    }

    #[tokio::test]
    async fn promote_to_a_box_that_refuses_the_entry_leaves_the_source_byte_identical() {
        let r = boxes();
        let before = text_of(&r, SRC);
        let target_before = files_of(&r, "m");
        let door = PromoteDoor::new(&r);
        // `m` declares two kinds and none is given: the refusal is the target step's (`file_entry`).
        let out = run(&door, "s", &["cache", "--to", "m"], "", false).await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.contains("declares 2 entry kinds: a, b"),
            "{out:?}"
        );
        assert_eq!(text_of(&r, SRC), before);
        assert_eq!(files_of(&r, "m"), target_before);
        assert_eq!(door.actions(), Vec::<String>::new(), "no door call at all");
        // The same call with a kind the target takes goes through, so the refusal above was the
        // target's and nothing else stopped it.
        let out = run(
            &door,
            "s",
            &["cache", "--to", "m", "--kind", "a"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(text_of(&r, SRC).contains("\nstatus: promoted\n"));
    }

    /// An entry filed on the day of its promotion gives the new entry the key it already has: the
    /// target is filed again with a `-2` key suffix while keeping the full source title, and a
    /// note says so. A title that was given is never changed.
    #[tokio::test]
    async fn a_key_that_collides_files_the_target_again_with_a_suffixed_key_and_full_title() {
        let r = boxes();
        let mut door = PromoteDoor::new(&r);
        door.collide_plain = true;
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        let note = out
            .stdout
            .lines()
            .find_map(|l| l.strip_prefix("note: "))
            .expect(&out.stdout);
        assert!(note.contains("filed under key `"), "{note}");
        assert!(note.contains("with the full title"), "{note}");
        assert!(!note.contains("(from s)"), "{note}");
        assert_eq!(door.actions().iter().filter(|a| *a == "create").count(), 2);
        {
            let calls = door.calls.lock().unwrap();
            let second_create = calls
                .iter()
                .filter(|c| c["action"] == "create")
                .nth(1)
                .unwrap();
            assert_eq!(second_create["title"], json!("Cache policy"));
            assert!(
                second_create["extra"]["fixed_stem"]
                    .as_str()
                    .is_some_and(|s| s.ends_with("-2")),
                "{second_create}"
            );
        }
        assert!(
            text_of(&r, SRC).contains("\nstatus: promoted\n"),
            "the source is closed"
        );
        // Under `--json` the note is a field of the object.
        let r = boxes();
        let mut door = PromoteDoor::new(&r);
        door.collide_plain = true;
        let out = run(&door, "s", &["cache", "--to", "t"], "", true).await;
        let v: Value = serde_json::from_str(out.stdout.trim()).unwrap();
        assert!(
            v["notes"][0]
                .as_str()
                .unwrap()
                .contains("with the full title"),
            "{v}"
        );
        // A title that was given is not guessed at: the refusal stands, and nothing is written.
        let r = boxes();
        let before = text_of(&r, SRC);
        let mut door = PromoteDoor::new(&r);
        door.collide_plain = true;
        let out = run(
            &door,
            "s",
            &["cache", "--to", "t", "--title", "Plain"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert_eq!(text_of(&r, SRC), before);
    }

    /// A suffixed stem stays within `SLUG_MAX` and keeps its `-2` / `-3` suffix.
    #[test]
    fn a_suffixed_stem_keeps_its_suffix_within_slug_max() {
        use crate::librarian::lifecycle::naming::SLUG_MAX;
        assert_eq!(
            suffixed_stem("2026-11-21-short-one", "short one", 2).as_deref(),
            Some("2026-11-21-short-one-2")
        );
        let long =
            "box verbs do not share one vocabulary across every verb of the core and scripts";
        let key =
            suffixed_stem("2026-11-21-box-verbs-do-not-share-one-vocabulary", long, 2).unwrap();
        assert!(key.ends_with("-2"), "{key}");
        let slug_part = &key[11..];
        assert!(slug_part.len() <= SLUG_MAX, "{slug_part}");
        assert!(!slug_part.contains("--"), "{slug_part}");
    }

    // mutation: answer a miss in the box without the look into the others.
    #[tokio::test]
    async fn promote_of_an_entry_of_another_box_names_the_box_that_holds_it() {
        let r = boxes();
        entry(&r, "t", "2026-11-06-lock-order", "Lock order", "open");
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["lock-order", "--to", "t"], "", false).await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout
                .lines()
                .next()
                .unwrap()
                .ends_with("; found in t/t: 2026-11-06-lock-order"),
            "{out:?}"
        );
    }

    #[tokio::test]
    async fn promote_refuses_a_target_box_that_does_not_exist_and_writes_nothing() {
        let r = boxes();
        let before = text_of(&r, SRC);
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "nope"], "", false).await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
        assert_eq!(text_of(&r, SRC), before);
        // The door was asked to read (is there such a box?) and never to write.
        assert!(
            door.actions().iter().all(|a| a == "get"),
            "{:?}",
            door.actions()
        );
    }

    #[tokio::test]
    async fn promote_refuses_when_the_source_readme_does_not_declare_promoted_terminal() {
        let r = boxes();
        let before = text_of(&r, &format!("docs/boxes/n/n/{N_KEY}.md"));
        let door = PromoteDoor::new(&r);
        let out = run(&door, "n", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains("promoted: terminal"), "{out:?}");
        assert_eq!(text_of(&r, &format!("docs/boxes/n/n/{N_KEY}.md")), before);
        assert_eq!(files_of(&r, "t"), ["readme.md"], "no target was written");
        assert_eq!(door.actions(), Vec::<String>::new());
    }

    #[tokio::test]
    async fn promote_refuses_a_terminal_source_and_makes_no_second_target() {
        let r = boxes();
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(files_of(&r, "t").len(), 2);
        // The entry is promoted now: a second call refuses and files nothing.
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains("closed already"), "{out:?}");
        assert!(out.stdout.contains("`promoted`"), "{out:?}");
        assert_eq!(files_of(&r, "t").len(), 2, "no second target");
    }

    /// The readme of the source box `s` with a contract on `finding`: it requires `required` (and
    /// hides `hidden`) and binds every status, `promoted` among them.
    fn contract_readme_s(r: &Repo, required: &str, hidden: &str) {
        r.write(
            "docs/boxes/s/s/readme.md",
            &format!(
                "---\ntitle: s\nlifetime: ledger\nentry_kinds: [finding]\nstatuses: {{open: open, promoted: terminal, done: terminal}}\ninitial_status: open\nfiles:\n  finding:\n    required: [{required}]\n    hidden: [{hidden}]\n---\nThe readme body.\n"
            ),
        );
    }

    /// `promote` closes its source through `box_close_with`, where the file contract is asked; it
    /// is asked first, before the target is filed or a file moves, so a refusal writes nothing.
    // mutation: remove the pre-flight gate of `steps`.
    #[tokio::test]
    async fn promote_into_a_status_the_contract_binds_is_refused_and_leaves_the_source_byte_identical(
    ) {
        let r = boxes();
        contract_readme_s(&r, "scan.pdf", "");
        with_files(&r, &["a.py"], &[]);
        let before = text_of(&r, SRC);
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.contains("scan.pdf"),
            "the refusal names the file: {out:?}"
        );
        assert_eq!(files_of(&r, "t"), ["readme.md"], "no target was filed");
        assert_eq!(door.actions(), Vec::<String>::new(), "no door call at all");
        let source = text_of(&r, SRC);
        assert_eq!(source, before, "the source is byte identical");
        assert!(source.contains("\nstatus: open\n"), "{source}");
        assert_eq!(
            text_of(&r, &format!("{S_DIR}/files/{SRC_KEY}/a.py")),
            "a.py",
            "its files folder is as it was"
        );
    }

    /// A hash file the target needs but git ignores: refused before anything is filed, naming the rule.
    // mutation: remove the hash file pre-flight of `target_planned`.
    #[tokio::test]
    async fn promote_into_a_target_whose_hash_file_git_ignores_is_refused_and_files_nothing() {
        let r = boxes();
        contract_readme_t(&r, "b.pdf", "b.pdf");
        r.write(".gitignore", &format!("*.sha256\n{S_DIR}/.hidden/\n"));
        with_files(&r, &[], &["b.pdf"]);
        git(r.path(), &["add", "-A"]);
        git(r.path(), &["commit", "-q", "-m", "first"]);
        let (src, ignore) = (text_of(&r, SRC), text_of(&r, ".gitignore"));
        let target_before = files_of(&r, "t");
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.contains("*.sha256"),
            "the rule is named: {out:?}"
        );
        assert_eq!(files_of(&r, "t"), target_before, "nothing was filed");
        assert!(!r.path().join(format!("{T_DIR}/files")).exists());
        assert!(!r.path().join(format!("{T_DIR}/.hidden")).exists());
        assert_eq!(text_of(&r, SRC), src, "the source is byte identical");
        assert_eq!(
            text_of(&r, &format!("{S_DIR}/.hidden/{SRC_KEY}/b.pdf")),
            "b.pdf"
        );
        assert_eq!(text_of(&r, ".gitignore"), ignore, "no .gitignore change");
        assert_eq!(door.actions(), Vec::<String>::new(), "no door call");
    }

    /// A hash file of the source that does not parse, with a source contract that does not bind
    /// `promoted`: refused before anything is filed, with the fix of the hash file.
    // mutation: remove the hash file pre-flight of `target_planned`.
    #[tokio::test]
    async fn promote_with_a_corrupt_source_hash_file_into_a_hashing_target_is_refused_first() {
        let r = boxes();
        contract_readme_t(&r, "b.pdf", "b.pdf");
        r.write(
            "docs/boxes/s/s/readme.md",
            "---\ntitle: s\nlifetime: ledger\nentry_kinds: [finding]\nstatuses: {open: open, promoted: terminal, done: terminal}\ninitial_status: open\nfiles:\n  finding:\n    statuses: [done]\n    required: [a.py]\n    hidden: []\n---\nThe readme body.\n",
        );
        r.write(".gitignore", &format!("{S_DIR}/.hidden/\n"));
        with_files(&r, &[], &["b.pdf"]);
        r.write(
            &format!("{S_DIR}/files/{SRC_KEY}/hidden.sha256"),
            "garbage\n",
        );
        git(r.path(), &["add", "-A"]);
        git(r.path(), &["commit", "-q", "-m", "first"]);
        let ignore = text_of(&r, ".gitignore");
        let src = text_of(&r, SRC);
        let target_before = files_of(&r, "t");
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.contains("and attach again"),
            "the fix is named: {out:?}"
        );
        assert_eq!(files_of(&r, "t"), target_before, "nothing was filed");
        assert_eq!(text_of(&r, ".gitignore"), ignore, "no .gitignore change");
        assert_eq!(
            text_of(&r, &format!("{S_DIR}/files/{SRC_KEY}/hidden.sha256")),
            "garbage\n",
            "the source files folder is as it was"
        );
        assert_eq!(text_of(&r, SRC), src, "the source is byte identical");
        assert_eq!(door.actions(), Vec::<String>::new(), "no door call");
    }

    /// The rewrite reads the source hash file whenever the target kind has a contract, even one that
    /// hides nothing: the corrupt file is refused before anything is filed.
    // mutation: the pre-flight does not plan the hash file.
    #[tokio::test]
    async fn promote_with_a_corrupt_source_hash_file_into_a_target_that_hides_nothing_is_refused_first(
    ) {
        let r = boxes();
        contract_readme_t(&r, "a.py", "");
        r.write(".gitignore", &format!("{S_DIR}/.hidden/\n"));
        with_files(&r, &["a.py"], &[]);
        r.write(
            &format!("{S_DIR}/files/{SRC_KEY}/hidden.sha256"),
            "garbage\n",
        );
        git(r.path(), &["add", "-A"]);
        git(r.path(), &["commit", "-q", "-m", "first"]);
        let (src, ignore) = (text_of(&r, SRC), text_of(&r, ".gitignore"));
        let target_before = files_of(&r, "t");
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains("and attach again"), "{out:?}");
        assert_eq!(files_of(&r, "t"), target_before, "nothing was filed");
        assert_eq!(text_of(&r, ".gitignore"), ignore);
        assert_eq!(text_of(&r, SRC), src, "the source is byte identical");
        assert_eq!(
            text_of(&r, &format!("{S_DIR}/files/{SRC_KEY}/a.py")),
            "a.py",
            "the source files folder is as it was"
        );
        assert_eq!(door.actions(), Vec::<String>::new(), "no door call");
    }

    /// An entry whose only file is its hash file (its hidden file lives on another clone) still has
    /// its links repointed, and the answer says the folder moved.
    // mutation: drop the hash pair from `moved` whether or not a hash file stands at the target (an
    // unconditional `retain`).
    #[tokio::test]
    async fn promote_of_an_entry_holding_only_its_hash_file_repoints_its_links() {
        let r = boxes();
        r.write(
            "docs/boxes/t/t/readme.md",
            "---\ntitle: t\nlifetime: ledger\nentry_kinds: [lesson]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nfiles:\n  lesson:\n    statuses: [done]\n    required: [b.pdf]\n    hidden: [b.pdf]\n---\nThe readme body.\n",
        );
        r.write(".gitignore", ".hidden/\n");
        with_files(&r, &[], &[]);
        r.write(
            SRC,
            &format!(
                "---\nentry_kind: finding\ntitle: Cache policy\nstatus: open\nstatus_since: 2026-11-05\ncreated: 2026-11-05\n---\nCache everything. See files/{SRC_KEY}/hidden.sha256.\n"
            ),
        );
        let hex = crate::librarian::lifecycle::hashes::sha256_hex(b"b.pdf");
        let lines = [("b.pdf".to_string(), hex.clone())].into_iter().collect();
        r.write(
            &format!("{S_DIR}/files/{SRC_KEY}/hidden.sha256"),
            &crate::librarian::lifecycle::hashes::render(&lines),
        );
        git(r.path(), &["add", "-A"]);
        git(r.path(), &["commit", "-q", "-m", "first"]);
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            text_of(&r, &format!("{T_DIR}/files/{NEW_KEY}/hidden.sha256")),
            format!("{hex}  b.pdf\n")
        );
        assert!(!r.path().join(format!("{S_DIR}/files/{SRC_KEY}")).exists());
        let target = text_of(&r, TGT);
        assert!(
            target.contains(&format!("files/{NEW_KEY}/hidden.sha256")),
            "{target}"
        );
        assert!(
            out.stdout.contains("moved"),
            "the answer says it moved: {out:?}"
        );
    }

    /// A source whose contract hides `b.pdf` and a target whose contract hides it and binds `done`
    /// alone: the readmes of the two boxes of the hash-rule tests.
    fn hash_rule_boxes(r: &Repo) {
        r.write(
            "docs/boxes/s/s/readme.md",
            "---\ntitle: s\nlifetime: ledger\nentry_kinds: [finding]\nstatuses: {open: open, promoted: terminal, done: terminal}\ninitial_status: open\nfiles:\n  finding:\n    statuses: [done]\n    required: [b.pdf]\n    hidden: [b.pdf]\n---\nThe readme body.\n",
        );
        r.write(
            "docs/boxes/t/t/readme.md",
            "---\ntitle: t\nlifetime: ledger\nentry_kinds: [lesson]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nfiles:\n  lesson:\n    statuses: [done]\n    required: [b.pdf]\n    hidden: [b.pdf]\n---\nThe readme body.\n",
        );
        r.write(".gitignore", &format!("{S_DIR}/.hidden/\n"));
        with_files(r, &[], &["b.pdf"]);
    }

    /// The source hash file records other bytes for `b.pdf` than the file now holds: promote does not
    /// bless them again, it refuses before anything is filed.
    // mutation: remove the comparison of the planned bytes with the recorded line.
    #[tokio::test]
    async fn promote_of_a_hidden_file_that_changed_since_its_hash_was_recorded_is_refused() {
        let r = boxes();
        hash_rule_boxes(&r);
        let was = crate::librarian::lifecycle::hashes::sha256_hex(b"original");
        let lines = [("b.pdf".to_string(), was.clone())].into_iter().collect();
        r.write(
            &format!("{S_DIR}/files/{SRC_KEY}/hidden.sha256"),
            &crate::librarian::lifecycle::hashes::render(&lines),
        );
        git(r.path(), &["add", "-A"]);
        git(r.path(), &["commit", "-q", "-m", "first"]);
        let (src, ignore) = (text_of(&r, SRC), text_of(&r, ".gitignore"));
        let target_before = files_of(&r, "t");
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 2, "{out:?}");
        let now = crate::librarian::lifecycle::hashes::sha256_hex(b"b.pdf");
        assert!(
            out.stdout.contains(&now[..12]) && out.stdout.contains(&was[..12]),
            "both hashes are named: {out:?}"
        );
        assert!(
            out.stdout.contains(&format!(
                "codescout box s edit {SRC_KEY} --attach b.pdf --hidden"
            )),
            "the remedy is named: {out:?}"
        );
        assert_eq!(files_of(&r, "t"), target_before, "nothing was filed");
        assert_eq!(text_of(&r, SRC), src, "the source is byte identical");
        assert_eq!(text_of(&r, ".gitignore"), ignore);
        assert_eq!(
            text_of(&r, &format!("{S_DIR}/.hidden/{SRC_KEY}/b.pdf")),
            "b.pdf"
        );
        assert_eq!(door.actions(), Vec::<String>::new(), "no door call");
    }

    /// The same boxes with a line that matches the file: the promotion goes through and the target
    /// keeps that line.
    // mutation: refuse every planned hidden file that has a recorded line.
    #[tokio::test]
    async fn promote_of_a_hidden_file_whose_recorded_hash_matches_keeps_the_line() {
        let r = boxes();
        hash_rule_boxes(&r);
        let hex = crate::librarian::lifecycle::hashes::sha256_hex(b"b.pdf");
        let lines = [("b.pdf".to_string(), hex.clone())].into_iter().collect();
        r.write(
            &format!("{S_DIR}/files/{SRC_KEY}/hidden.sha256"),
            &crate::librarian::lifecycle::hashes::render(&lines),
        );
        git(r.path(), &["add", "-A"]);
        git(r.path(), &["commit", "-q", "-m", "first"]);
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            text_of(&r, &format!("{T_DIR}/files/{NEW_KEY}/hidden.sha256")),
            format!("{hex}  b.pdf\n")
        );
    }

    /// A relative link below `files/` that resolves at the source and dangles at the target still
    /// stands at its new path, and the commit line names it.
    // mutation: name a new path only when something exists at it or at the old one.
    #[cfg(unix)]
    #[tokio::test]
    async fn promote_names_a_moved_link_that_dangles_at_the_target_in_the_commit_line() {
        let r = boxes();
        r.write(".gitignore", ".hidden/\n");
        with_files(&r, &["a.py"], &[]);
        r.write(&format!("{S_DIR}/only-here.txt"), "x");
        std::os::unix::fs::symlink(
            "../../only-here.txt",
            r.path().join(format!("{S_DIR}/files/{SRC_KEY}/link.txt")),
        )
        .unwrap();
        git(r.path(), &["add", "-A"]);
        git(r.path(), &["commit", "-q", "-m", "first"]);
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout
                .contains(&format!("{T_DIR}/files/{NEW_KEY}/link.txt")),
            "the commit line names the link at its new path: {out:?}"
        );
    }

    /// A hidden file the target contract hashes, moved from a source whose box has no contract (so no
    /// hash file stands beside it): the target entry gets the hash line the contract wants, and the
    /// move into a bound status that follows is not refused for a missing line.
    // mutation: skip `apply_hash_plan` in `deliver`.
    #[tokio::test]
    async fn promote_writes_the_hash_line_a_target_contract_wants_for_a_moved_hidden_file() {
        let r = boxes();
        contract_readme_t(&r, "b.pdf", "b.pdf");
        r.write(".gitignore", ".hidden/\n");
        with_files(&r, &[], &["b.pdf"]);
        git(r.path(), &["add", "-A"]);
        git(r.path(), &["commit", "-q", "-m", "first"]);
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout
                .contains(&format!("{T_DIR}/files/{NEW_KEY}/hidden.sha256")),
            "the commit line names the hash file written: {out:?}"
        );
        assert!(
            !out.stdout
                .contains(&format!("{S_DIR}/files/{SRC_KEY}/hidden.sha256")),
            "no old path that never existed: {out:?}"
        );
        let hex = crate::librarian::lifecycle::hashes::sha256_hex(b"b.pdf");
        assert_eq!(
            text_of(&r, &format!("{T_DIR}/files/{NEW_KEY}/hidden.sha256")),
            format!("{hex}  b.pdf\n")
        );
        use crate::librarian::lifecycle::file_contract::{gate_status, StatusWrite};
        let target = load_collection_lenient(r.path(), "t").unwrap();
        let write = StatusWrite {
            box_key: "t",
            verb: "edit",
            dir: &target.dir,
            entry: NEW_KEY,
            entry_key: Some(NEW_KEY),
            kind: "lesson",
            status: "done",
            attach_via: None,
        };
        let verdict = gate_status(r.path(), target.schema(), &write, &[]);
        assert!(verdict.is_ok(), "a later move is not refused: {verdict:?}");
    }

    /// The moved hash file of the source holds a line for a name the target contract does not hide:
    /// the target keeps no such line.
    // mutation: keep every line of the moved hash file.
    #[tokio::test]
    async fn promote_drops_the_hash_lines_the_target_contract_does_not_hide() {
        let r = boxes();
        contract_readme_t(&r, "b.pdf", "b.pdf");
        r.write(".gitignore", ".hidden/\n");
        with_files(&r, &[], &["b.pdf", "c.pdf"]);
        let lines = ["b.pdf", "c.pdf"]
            .into_iter()
            .map(|n| {
                (
                    n.to_string(),
                    crate::librarian::lifecycle::hashes::sha256_hex(n.as_bytes()),
                )
            })
            .collect();
        r.write(
            &format!("{S_DIR}/files/{SRC_KEY}/hidden.sha256"),
            &crate::librarian::lifecycle::hashes::render(&lines),
        );
        git(r.path(), &["add", "-A"]);
        git(r.path(), &["commit", "-q", "-m", "first"]);
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        let hex = crate::librarian::lifecycle::hashes::sha256_hex(b"b.pdf");
        assert_eq!(
            text_of(&r, &format!("{T_DIR}/files/{NEW_KEY}/hidden.sha256")),
            format!("{hex}  b.pdf\n"),
            "no line for c.pdf"
        );
    }

    /// A line for a hidden file that is not on this clone and that the target contract hashes is kept.
    // mutation: write only the lines of the files that moved.
    #[tokio::test]
    async fn promote_keeps_the_hash_line_of_a_hidden_file_that_is_not_on_this_clone() {
        let r = boxes();
        // The contract binds `done` alone, so the `open` the entry is filed in needs no file.
        r.write(
            "docs/boxes/t/t/readme.md",
            "---\ntitle: t\nlifetime: ledger\nentry_kinds: [lesson]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nfiles:\n  lesson:\n    statuses: [done]\n    required: [b.pdf]\n    hidden: [b.pdf]\n---\nThe readme body.\n",
        );
        r.write(".gitignore", ".hidden/\n");
        with_files(&r, &["a.py"], &[]);
        let hex = crate::librarian::lifecycle::hashes::sha256_hex(b"b.pdf");
        let lines = [("b.pdf".to_string(), hex.clone())].into_iter().collect();
        r.write(
            &format!("{S_DIR}/files/{SRC_KEY}/hidden.sha256"),
            &crate::librarian::lifecycle::hashes::render(&lines),
        );
        git(r.path(), &["add", "-A"]);
        git(r.path(), &["commit", "-q", "-m", "first"]);
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            text_of(&r, &format!("{T_DIR}/files/{NEW_KEY}/hidden.sha256")),
            format!("{hex}  b.pdf\n")
        );
    }

    /// A source that keeps the contract is promoted, and its files that move to the target still
    /// count at the close: the committed one, and a hidden one with its hash line.
    // mutation: pass no planned files to the close of `deliver`.
    #[tokio::test]
    async fn promote_of_a_source_that_keeps_the_contract_moves_its_files_and_closes() {
        let r = boxes();
        contract_readme_s(&r, "a.py", "");
        r.write(".gitignore", ".hidden/\n");
        with_files(&r, &["a.py"], &[]);
        git(r.path(), &["add", "-A"]);
        git(r.path(), &["commit", "-q", "-m", "first"]);
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            text_of(&r, &format!("{T_DIR}/files/{NEW_KEY}/a.py")),
            "a.py"
        );
        assert!(text_of(&r, SRC).contains("\nstatus: promoted\n"));

        let r = boxes();
        contract_readme_s(&r, "b.pdf", "b.pdf");
        r.write(".gitignore", ".hidden/\n");
        with_files(&r, &[], &["b.pdf"]);
        let lines = [(
            "b.pdf".to_string(),
            crate::librarian::lifecycle::hashes::sha256_hex(b"b.pdf"),
        )]
        .into_iter()
        .collect();
        r.write(
            &format!("{S_DIR}/files/{SRC_KEY}/hidden.sha256"),
            &crate::librarian::lifecycle::hashes::render(&lines),
        );
        git(r.path(), &["add", "-A"]);
        git(r.path(), &["commit", "-q", "-m", "first"]);
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            text_of(&r, &format!("{T_DIR}/.hidden/{NEW_KEY}/b.pdf")),
            "b.pdf"
        );
        assert!(text_of(&r, SRC).contains("\nstatus: promoted\n"));
    }

    /// The readme of the target box `t` with a contract on `lesson`: it requires `required` and binds
    /// every status, the `open` the target is filed in among them.
    fn contract_readme_t(r: &Repo, required: &str, hidden: &str) {
        r.write(
            "docs/boxes/t/t/readme.md",
            &format!(
                "---\ntitle: t\nlifetime: ledger\nentry_kinds: [lesson]\nstatuses: {{open: open, done: terminal}}\ninitial_status: open\nfiles:\n  lesson:\n    required: [{required}]\n    hidden: [{hidden}]\n---\nThe readme body.\n"
            ),
        );
    }

    /// The target contract requires a file the source lacks: the refusal names the verb that fixes it,
    /// `edit <source entry> --attach`, and never `--attach` on `add`, which promote does not take.
    // mutation: drop the `attach_via` of the `StatusWrite` in `target_planned`.
    #[tokio::test]
    async fn promote_refused_by_a_target_contract_names_the_attach_on_the_source_entry() {
        let r = boxes();
        contract_readme_t(&r, "b.pdf", "");
        with_files(&r, &["a.py"], &[]);
        git(r.path(), &["add", "-A"]);
        git(r.path(), &["commit", "-q", "-m", "first"]);
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains("required by the readme"), "{out:?}");
        assert!(
            !out.stdout.contains("to this call"),
            "promote takes no --attach: {out:?}"
        );
        assert!(
            out.stdout
                .contains(&format!("box s edit {SRC_KEY} --attach b.pdf")),
            "the remedy attaches to the source entry: {out:?}"
        );
    }

    /// The target is filed in its initial status, which its contract binds: the files that move with
    /// the entry count, at the pre-flight and at the seam of the filing.
    // mutation: pass no planned files to the `file_entry_in` calls of `deliver`.
    #[tokio::test]
    async fn promote_into_a_target_whose_contract_the_moved_files_keep_files_and_moves_them() {
        let r = boxes();
        contract_readme_t(&r, "a.py", "");
        r.write(".gitignore", ".hidden/\n");
        with_files(&r, &["a.py"], &[]);
        git(r.path(), &["add", "-A"]);
        git(r.path(), &["commit", "-q", "-m", "first"]);
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            text_of(&r, &format!("{T_DIR}/files/{NEW_KEY}/a.py")),
            "a.py"
        );
        assert!(text_of(&r, SRC).contains("\nstatus: promoted\n"));
    }

    /// A target contract that requires a file the source lacks: refused before anything is filed or
    /// moved, naming the file.
    // mutation: remove the target pre-flight of `steps`.
    #[tokio::test]
    async fn promote_into_a_target_whose_contract_the_source_files_break_is_refused_and_writes_nothing(
    ) {
        let r = boxes();
        contract_readme_t(&r, "scan.pdf", "");
        // A local file makes the filing prepare `.gitignore`: the pre-flight comes before that.
        with_files(&r, &["a.py"], &["b.pdf"]);
        let before = text_of(&r, SRC);
        let target_before = files_of(&r, "t");
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.contains("scan.pdf"),
            "the refusal names the file: {out:?}"
        );
        assert!(
            !r.path().join(".gitignore").exists(),
            "`.gitignore` is not touched by a refused promotion"
        );
        assert_eq!(files_of(&r, "t"), target_before, "no target was filed");
        assert!(!r.path().join(format!("{T_DIR}/files")).exists());
        assert_eq!(door.actions(), Vec::<String>::new(), "no door call at all");
        assert_eq!(text_of(&r, SRC), before, "the source is byte identical");
        assert_eq!(
            text_of(&r, &format!("{S_DIR}/files/{SRC_KEY}/a.py")),
            "a.py",
            "its files folder is as it was"
        );
    }

    /// `evaluate` reads the side of a file that the contract names. A stray copy of a committed name
    /// below `.hidden/` is `check`'s matter: the pre-flight passes it, and so must the close.
    // mutation: plan both copies of a name, whatever side the contract names.
    #[tokio::test]
    async fn promote_of_a_source_with_a_stray_hidden_copy_of_a_committed_file_is_not_refused_at_the_close(
    ) {
        let r = boxes();
        contract_readme_s(&r, "a.py", "");
        r.write(".gitignore", ".hidden/\n");
        with_files(&r, &["a.py"], &["a.py"]);
        git(r.path(), &["add", "-A"]);
        git(r.path(), &["commit", "-q", "-m", "first"]);
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            text_of(&r, &format!("{T_DIR}/files/{NEW_KEY}/a.py")),
            "a.py"
        );
        assert!(text_of(&r, SRC).contains("\nstatus: promoted\n"));
    }

    #[tokio::test]
    async fn promote_to_file_records_the_path_and_writes_nothing_else() {
        let r = boxes();
        r.write("docs/lessons.md", "# Lessons\n");
        let door = PromoteDoor::new(&r);
        let out = run(
            &door,
            "s",
            &["cache", "--to-file", "docs/lessons.md"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        let source = text_of(&r, SRC);
        assert!(source.contains("\nstatus: promoted\n"), "{source}");
        assert!(
            source.contains("**Promoted to:** docs/lessons.md"),
            "{source}"
        );
        assert!(
            relation_labels(&source)
                .values()
                .any(|l| l == "Promoted to"),
            "{source}"
        );
        assert_eq!(text_of(&r, "docs/lessons.md"), "# Lessons\n");
        assert_eq!(files_of(&r, "t"), ["readme.md"]);
        assert!(
            !door.actions().iter().any(|a| a == "create"),
            "{:?}",
            door.actions()
        );
        // The commit line holds the source alone.
        let line = out.stdout.lines().nth(1).unwrap();
        assert_eq!(
            line,
            format!(
                "git add -- {SRC} && git commit -m 'docs(trackers): s: promote {SRC_KEY}' -- {SRC}"
            )
        );
    }

    // mutation: exit 1 for every failed close (a promotion to a file has written nothing).
    #[tokio::test]
    async fn a_failed_close_of_a_promotion_to_a_file_is_refused_with_exit_2() {
        let r = boxes();
        r.write("docs/lessons.md", "# Lessons\n");
        let before = text_of(&r, SRC);
        let mut door = PromoteDoor::new(&r);
        door.fail_update = true;
        let out = run(
            &door,
            "s",
            &["cache", "--to-file", "docs/lessons.md"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "nothing was written: {out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
        assert!(out.stdout.contains("locked"), "{out:?}");
        assert_eq!(text_of(&r, SRC), before);
        assert_eq!(text_of(&r, "docs/lessons.md"), "# Lessons\n");
    }

    #[tokio::test]
    async fn promote_to_a_missing_file_is_refused() {
        let r = boxes();
        let before = text_of(&r, SRC);
        let door = PromoteDoor::new(&r);
        let out = run(
            &door,
            "s",
            &["cache", "--to-file", "docs/none.md"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains("docs/none.md"), "{out:?}");
        assert!(out.stdout.contains("does not exist"), "{out:?}");
        assert_eq!(text_of(&r, SRC), before);
        assert_eq!(door.actions(), Vec::<String>::new());
    }

    #[tokio::test]
    async fn promote_to_the_same_box_is_refused() {
        let r = boxes();
        let before = text_of(&r, SRC);
        let door = PromoteDoor::new(&r);
        let out = run(
            &door,
            "s",
            &["cache", "--to", "s", "--kind", "finding"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains("same box"), "{out:?}");
        assert_eq!(text_of(&r, SRC), before);
        assert_eq!(files_of(&r, "s").len(), 2);
        assert_eq!(door.actions(), Vec::<String>::new());
    }

    // mutation: look the box up after the arguments are parsed, as the verb did.
    #[tokio::test]
    async fn promote_on_an_unknown_box_names_the_box_before_it_reads_the_arguments() {
        let r = boxes();
        // No `--to` and no entry: bad arguments that a box that is there would refuse in other words.
        let out = promote(
            r.path(),
            "nosuch",
            &strings(&[]),
            false,
            &mut "".as_bytes(),
            &Recorder::none(),
        )
        .await
        .unwrap();
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout
                .starts_with("NOT DONE — no collection \"nosuch\" has a readme"),
            "{out:?}"
        );
        let out = promote(
            r.path(),
            "s",
            &strings(&[]),
            false,
            &mut "".as_bytes(),
            &Recorder::none(),
        )
        .await
        .unwrap();
        assert_eq!(out.code, 2, "{out:?}");
        assert!(!out.stdout.contains("no collection"), "{out:?}");
    }

    #[tokio::test]
    async fn promote_prints_one_commit_line_naming_both_paths_and_commits_nothing() {
        let r = boxes();
        git(r.path(), &["add", "-A"]);
        git(r.path(), &["commit", "-q", "-m", "first"]);
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        let target_key = "2026-11-22-cache-policy";
        let target_rel = format!("docs/boxes/t/t/{target_key}.md");
        assert_eq!(
            out.stdout,
            format!(
                "{target_key}\ngit add -- {SRC} {target_rel} && git commit -m 'docs(trackers): s: promote {SRC_KEY}' -- {SRC} {target_rel}\n"
            )
        );
        assert_eq!(git(r.path(), &["rev-parse", "HEAD"]), head, "no commit");
        assert_eq!(git(r.path(), &["diff", "--cached", "--name-only"]), "");
        // The printed line is runnable and commits both files in one commit.
        let line = out.stdout.lines().nth(1).unwrap();
        let ran = std::process::Command::new("sh")
            .current_dir(r.path())
            .args(["-c", &format!("{} ", line.replace("git commit", "git -c user.name=t -c user.email=t@example.com -c commit.gpgsign=false -c core.hooksPath=/dev/null commit"))])
            .output()
            .unwrap();
        assert!(
            ran.status.success(),
            "{}",
            String::from_utf8_lossy(&ran.stderr)
        );
        let mut committed: Vec<String> =
            git(r.path(), &["show", "--name-only", "--format=", "HEAD"])
                .lines()
                .map(str::to_string)
                .collect();
        committed.sort();
        assert_eq!(committed, [SRC.to_string(), target_rel.clone()]);
        // `--json` carries the line and both ends.
        let r = boxes();
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", true).await;
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(v["done"], true, "{v}");
        assert_eq!(v["box"], "s", "{v}");
        assert_eq!(v["key"], SRC_KEY, "{v}");
        assert_eq!(v["path"], SRC, "{v}");
        assert_eq!(
            v["target"],
            json!({"box": "t", "key": target_key, "path": target_rel}),
            "{v}"
        );
        assert!(v["commit"].as_str().unwrap().contains(&target_rel), "{v}");
    }
    /// [`PromoteDoor`] answering `create` as the derived path of an opted-in checkout does (E4c-2):
    /// `key` and the git-root-relative `rel_path`, with no `id` and no `abs_path`.
    struct DerivedPromoteDoor(PromoteDoor);

    #[async_trait::async_trait]
    impl DocDoor for DerivedPromoteDoor {
        async fn call(&self, input: Value) -> Result<Value> {
            let is_create = input["action"] == "create";
            let answer = self.0.call(input).await?;
            if !is_create {
                return Ok(answer);
            }
            let abs = answer["abs_path"].as_str().unwrap();
            let rel = Path::new(abs)
                .strip_prefix(&self.0.root)
                .map(crate::util::fs::to_forward_slash)
                .unwrap();
            Ok(json!({"key": answer["key"], "rel_path": rel, "collection": answer["collection"]}))
        }

        fn root(&self) -> &Path {
            self.0.root()
        }
    }

    /// On an opted-in checkout `doc(create)` names the target entry by `key` and `rel_path` only:
    /// `promote` still names the target by its key and its path, in the label, the commit line and
    /// the `--json` target.
    // mutation: read the target's path from `created["abs_path"]` only (the path is empty).
    #[tokio::test]
    async fn promote_on_an_opted_in_checkout_names_the_target_the_answer_gives_by_rel_path() {
        let r = boxes();
        let door = DerivedPromoteDoor(PromoteDoor::new(&r));
        let out = run(&door, "s", &["cache", "--to", "t"], "", true).await;
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        let target_key = "2026-11-22-cache-policy";
        let target_rel = format!("docs/boxes/t/t/{target_key}.md");
        assert_eq!(v["done"], true, "{v}");
        assert_eq!(
            v["target"],
            json!({"box": "t", "key": target_key, "path": target_rel}),
            "{v}"
        );
        assert!(v["commit"].as_str().unwrap().contains(&target_rel), "{v}");
        assert!(
            text_of(&r, SRC).contains(&format!("**Promoted to:** [[{target_key}]]")),
            "the source names the target by its key"
        );
    }

    #[tokio::test]
    async fn a_failed_source_write_after_the_target_write_leaves_the_source_unchanged_and_names_the_orphan(
    ) {
        let r = boxes();
        let before = text_of(&r, SRC);
        let mut door = PromoteDoor::new(&r);
        door.fail_update = true;
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(
            out.code, 1,
            "the target is filed, so it failed after writing: {out:?}"
        );
        assert_eq!(text_of(&r, SRC), before, "the source is unchanged");
        assert!(
            out.stdout.contains("2026-11-22-cache-policy"),
            "the orphan: {out:?}"
        );
        assert!(
            r.path()
                .join("docs/boxes/t/t/2026-11-22-cache-policy.md")
                .exists(),
            "the target was written"
        );
        // The hint is a command that runs as printed (no stdin): through `close` it finishes the job.
        let args = printed_args(&out.stdout, "codescout box s close");
        assert_eq!(args[..3], ["s", "close", SRC_KEY]);
        assert_eq!(
            args.len(),
            4,
            "the status and the reason are one JSON object: {args:?}"
        );
        let good = PromoteDoor::new(&r);
        let done = close_through(&good, "s", &args[2..], "", false).await;
        assert_eq!(done.code, 0, "{done:?}");
        let source = text_of(&r, SRC);
        assert!(source.contains("\nstatus: promoted\n"), "{source}");
        assert!(
            source.contains("**Promoted to:** [[2026-11-22-cache-policy]]"),
            "{source}"
        );
        assert!(
            relation_labels(&source)
                .values()
                .any(|l| l == "Promoted to"),
            "{source}"
        );
    }

    #[tokio::test]
    async fn a_live_title_in_the_target_names_title_and_keeps_the_wording_of_add() {
        let r = boxes();
        r.write(
            "docs/boxes/t/t/2026-11-01-other.md",
            "---\nentry_kind: lesson\ntitle: Cache policy\nstatus: open\nstatus_since: 2026-11-01\ncreated: 2026-11-01\n---\nAnother lesson.\n",
        );
        let before = text_of(&r, SRC);
        let door = PromoteDoor::new(&r);
        let out = run(
            &door,
            "s",
            &["cache", "--to", "t", "--kind", "lesson"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.contains("a live entry already has this title"),
            "{out:?}"
        );
        assert!(out.stdout.contains("update that entry instead"), "{out:?}");
        // The hint is the whole next command; the entry is not the orphan of this source.
        assert!(
            out.stdout.lines().last().unwrap().eq(&format!(
                "codescout box s promote {SRC_KEY} --to t --kind lesson --title '<new title>'"
            )),
            "{out:?}"
        );
        assert!(!out.stdout.contains("codescout box s close"), "{out:?}");
        assert_eq!(text_of(&r, SRC), before);
        assert!(!door
            .actions()
            .iter()
            .any(|a| a == "create" || a == "update"));
    }

    #[tokio::test]
    async fn a_second_promote_after_an_orphan_names_the_close_command_that_finishes_it() {
        let r = boxes();
        let mut bad = PromoteDoor::new(&r);
        bad.fail_update = true;
        let out = run(&bad, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 1, "the target is filed: {out:?}");
        // The same call again meets the orphan's title.
        let good = PromoteDoor::new(&r);
        let out = run(&good, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains("update that entry instead"), "{out:?}");
        assert!(out.stdout.contains("--title '<new title>'"), "{out:?}");
        assert!(out.stdout.contains("an earlier promotion"), "{out:?}");
        let args = printed_args(&out.stdout, "codescout box s close");
        let done = close_through(&good, "s", &args[2..], "", false).await;
        assert_eq!(done.code, 0, "{done:?}");
        let source = text_of(&r, SRC);
        assert!(source.contains("\nstatus: promoted\n"), "{source}");
        assert!(
            source.contains("**Promoted to:** [[2026-11-22-cache-policy]]"),
            "{source}"
        );
    }

    /// The arguments after `codescout box` of the line of `stdout` that starts with `prefix`, split by
    /// a shell as a person pasting the line would have them.
    fn printed_args(stdout: &str, prefix: &str) -> Vec<String> {
        let line = stdout
            .lines()
            .find(|l| l.starts_with(prefix))
            .unwrap_or_else(|| panic!("no line starts with `{prefix}`: {stdout}"));
        let rest = line.strip_prefix("codescout box ").unwrap();
        let out = std::process::Command::new("sh")
            .args(["-c", &format!("printf '%s\\0' {rest}")])
            .output()
            .unwrap();
        assert!(out.status.success(), "{line}");
        String::from_utf8(out.stdout)
            .unwrap()
            .split_terminator('\0')
            .map(str::to_string)
            .collect()
    }

    /// The words of a printed `codescout box …` line, split by a shell as a person pasting it would.
    fn shell_words(line: &str) -> Vec<String> {
        let rest = line.strip_prefix("codescout box ").unwrap();
        let out = std::process::Command::new("sh")
            .args(["-c", &format!("printf '%s\\0' {rest}")])
            .output()
            .unwrap();
        assert!(out.status.success(), "{line}");
        String::from_utf8(out.stdout)
            .unwrap()
            .split_terminator('\0')
            .map(str::to_string)
            .collect()
    }

    // bug 2026-11-25-a-recovery-hint-of-promote-or-edit-is-a-dead-end-when-one: a linking line that
    // occurs twice in the entry is named with the lines around it, so `edit` finds one place.
    #[tokio::test]
    async fn the_edits_of_a_failed_move_name_one_place_each_when_a_line_occurs_twice() {
        let r = boxes();
        with_files(&r, &["a.py"], &[]);
        let line = format!("See files/{SRC_KEY}/a.py");
        r.write(
            SRC,
            &format!(
                "---\nentry_kind: finding\ntitle: Cache policy\nstatus: open\nstatus_since: 2026-11-05\ncreated: 2026-11-05\n---\n{line}\nfirst\n{line}\nsecond\n{line}\nfirst\n{line}\n"
            ),
        );
        git(r.path(), &["add", "-A"]);
        git(r.path(), &["commit", "-q", "-m", "first"]);
        r.write(&format!("{T_DIR}/files/{NEW_KEY}/a.py"), "other");
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 1, "{out:?}");
        let edits: Vec<Vec<String>> = out
            .stdout
            .lines()
            .filter(|l| l.starts_with("codescout box t edit"))
            .map(shell_words)
            .collect();
        assert!(edits.len() >= 2, "{out:?}");
        // The move command fills an existing empty destination; `mv A/ B/` would nest A in it.
        let cmd = out
            .stdout
            .lines()
            .find_map(|l| l.split_once(", then run: ").map(|(_, c)| c))
            .unwrap_or_else(|| panic!("no move command: {out:?}"));
        // The hint names the cause before the command: the file of other bytes it would overwrite.
        let cause = out
            .stdout
            .lines()
            .find_map(|l| l.split_once(", then run: ").map(|(c, _)| c))
            .unwrap();
        assert!(
            cause.contains(&format!(
                "{T_DIR}/files/{NEW_KEY}/a.py exists and holds other bytes"
            )),
            "{cause}"
        );
        std::fs::remove_file(r.path().join(format!("{T_DIR}/files/{NEW_KEY}/a.py"))).unwrap();
        let status = std::process::Command::new("sh")
            .args(["-c", cmd])
            .current_dir(r.path())
            .status()
            .unwrap();
        assert!(status.success(), "{cmd}");
        assert_eq!(
            text_of(&r, &format!("{T_DIR}/files/{NEW_KEY}/a.py")),
            "a.py"
        );
        assert!(!r.path().join(format!("{S_DIR}/files/{SRC_KEY}")).exists());
        let good = PromoteDoor::new(&r);
        for words in &edits {
            let (old, new) = if words[3] == "--old" {
                (words[4].clone(), words[6].clone())
            } else {
                let v: Value = serde_json::from_str(&words[3]).unwrap();
                (
                    v["old"].as_str().unwrap().to_string(),
                    v["new"].as_str().unwrap().to_string(),
                )
            };
            crate::memory::intent::boxes::box_edit(&good, "t", "Cache policy", &old, &new)
                .await
                .unwrap_or_else(|e| panic!("{words:?} is a dead end: {e}\n{out:?}"));
        }
        let target = text_of(&r, TGT);
        assert!(!target.contains(&format!("files/{SRC_KEY}/")), "{target}");
        assert_eq!(
            target.matches(&format!("See files/{NEW_KEY}/a.py")).count(),
            4,
            "{target}"
        );
    }

    // The one failure `mkdir -p` in the printed move changes: the folder `files/` of the target box
    // is no folder, so the move cannot create the destination. The hint names that cause, and after
    // it is cleared the command creates the parents and moves the file.
    #[tokio::test]
    async fn the_move_command_of_a_failed_move_creates_a_missing_parent() {
        let r = boxes();
        with_files(&r, &["a.py", "c.py"], &[]);
        r.write(&format!("{T_DIR}/files"), "not a folder");
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 1, "{out:?}");
        let (cause, cmd) = out
            .stdout
            .lines()
            .find_map(|l| l.split_once(", then run: "))
            .unwrap_or_else(|| panic!("no move command: {out:?}"));
        assert!(cause.contains("clear the cause first ("), "{cause}");
        assert!(
            cause.contains(&format!("{T_DIR}/files/{NEW_KEY}/a.py")),
            "{cause}"
        );
        // Every file the move cannot place is named, not the first alone.
        assert!(
            cause.contains(&format!("{T_DIR}/files/{NEW_KEY}/c.py")),
            "{cause}"
        );
        std::fs::remove_file(r.path().join(format!("{T_DIR}/files"))).unwrap();
        let status = std::process::Command::new("sh")
            .args(["-c", cmd])
            .current_dir(r.path())
            .status()
            .unwrap();
        assert!(status.success(), "{cmd}");
        assert_eq!(
            text_of(&r, &format!("{T_DIR}/files/{NEW_KEY}/a.py")),
            "a.py"
        );
        assert_eq!(
            text_of(&r, &format!("{T_DIR}/files/{NEW_KEY}/c.py")),
            "c.py"
        );
        assert!(!r.path().join(format!("{S_DIR}/files/{SRC_KEY}")).exists());
    }

    #[test]
    fn the_arguments_name_one_entry_and_one_target() {
        let p = |a: &[&str]| parse(&strings(a), &mut "".as_bytes(), &mut Vec::new());
        let says = |a: &[&str], what: &str| {
            let r = p(a).unwrap_err();
            assert!(r.reason.contains(what), "{a:?}: {r:?}");
        };
        says(&[], "needs an entry");
        says(&["e"], "no target was given");
        says(&["e", "--to", "t", "--to-file", "f"], "both given");
        // A flag with no value is ignored, so what it left out is what is refused.
        says(&["e", "--to"], "no target was given");
        says(
            &["e", "--to-file", "f", "--severity", "med"],
            "needs `--to <box>`",
        );
        says(&["e", "--to", "t", "--project", "p"], "--project");
        assert_eq!(
            p(&["e", "--to", "t"]).unwrap(),
            PromoteArgs {
                entry: "e".into(),
                target: Target::Box("t".into()),
                kind: None,
                title: None,
                body: None,
                field_flags: Vec::new(),
                anchors: Vec::new(),
                distinct_from: Vec::new(),
            }
        );
    }

    #[test]
    fn a_promotion_written_another_way_is_read_as_meant_and_says_so() {
        let notes_of = |a: &[&str]| {
            let mut notes = Vec::new();
            let parsed = parse(&strings(a), &mut "".as_bytes(), &mut notes).unwrap();
            (parsed, notes)
        };
        let (p, n) = notes_of(&["e", "--to", "t", "--to", "u"]);
        assert_eq!(p.target, Target::Box("u".into()));
        assert_eq!(n, ["`--to` was given twice; used the last, u, and not t"]);
        let (_, n) = notes_of(&["e", "--to", "t", "--kind"]);
        assert_eq!(n, ["`--kind` had no value; ignored"]);
        let (_, n) = notes_of(&["e", "x", "y", "--to", "t"]);
        assert_eq!(
            n,
            ["ignored x y: `promote` takes one entry; ask for each of the others in its own call"]
        );
        let (_, n) = notes_of(&["e", "--to", "t", "--text", "note", "-"]);
        assert_eq!(
            n,
            ["ignored `--text note`: the only text of `promote` is `body`"]
        );
        // The flags of the new entry mean nothing with `--to-file`: they are ignored.
        let (p, n) = notes_of(&["e", "--to-file", "f", "--kind", "k"]);
        assert_eq!(p.target, Target::File("f".into()));
        assert_eq!(p.kind, None);
        assert!(
            n[0].starts_with("ignored `--kind`, `--title` and `--text`"),
            "{n:?}"
        );
    }

    #[test]
    fn a_key_collision_of_the_source_title_names_the_whole_next_command() {
        let args = |title: Option<&str>| PromoteArgs {
            entry: "e".into(),
            target: Target::Box("t".into()),
            kind: None,
            title: title.map(str::to_string),
            body: None,
            field_flags: Vec::new(),
            anchors: Vec::new(),
            distinct_from: Vec::new(),
        };
        let collision = || {
            Refusal::new(
                "the new entry x.md has the key \"k\", which y.md already has (keys are \
                 repository-wide); give a title that makes another key",
            )
        };
        let retry = retry_command("s", SRC_KEY, "t", &args(None));
        assert_eq!(
            retry,
            format!("codescout box s promote {SRC_KEY} --to t --title '<new title>'")
        );
        let said = titled(collision(), &args(None), &retry);
        assert!(
            said.hint.unwrap().ends_with(&format!("\n{retry}")),
            "the command is the last line"
        );
        // With a title the caller knows; another refusal has nothing to add.
        assert_eq!(titled(collision(), &args(Some("x")), &retry), collision());
        let other = Refusal::new("the entry cannot be created: bogus");
        assert_eq!(titled(other.clone(), &args(None), &retry), other);
        // A key or a kind that a shell would split or expand is quoted.
        let odd = PromoteArgs {
            kind: Some("a b".into()),
            ..args(None)
        };
        assert_eq!(
            retry_command("s", "k$x", "t", &odd),
            "codescout box s promote 'k$x' --to t --kind 'a b' --title '<new title>'"
        );
        // The anchors and the entries declared different are part of the call.
        let anchored = PromoteArgs {
            anchors: strings(&["src/a.rs#f", "docs/x.md#A b"]),
            distinct_from: strings(&["k-1"]),
            ..args(None)
        };
        assert_eq!(
            retry_command("s", "k", "t", &anchored),
            "codescout box s promote k --to t --anchor 'src/a.rs#f' --anchor 'docs/x.md#A b' \
             --distinct-from k-1 --title '<new title>'"
        );
    }

    #[tokio::test]
    async fn promote_to_a_directory_an_outside_file_or_an_escape_is_refused() {
        let r = boxes();
        r.write("docs/sub/x.md", "x\n");
        let outside = tempfile::tempdir().unwrap();
        let outside_file = outside.path().join("elsewhere.md");
        std::fs::write(&outside_file, "x\n").unwrap();
        // A file next to the project folder, reached by `..`.
        let name = format!("promote-escape-{}.md", std::process::id());
        let beside = r.path().parent().unwrap().join(&name);
        std::fs::write(&beside, "x\n").unwrap();
        let before = text_of(&r, SRC);
        let door = PromoteDoor::new(&r);
        let escape = format!("../{name}");
        let mut said = Vec::new();
        for (path, says) in [
            ("docs/sub", "is not a file"),
            (
                outside_file.to_str().unwrap(),
                "is outside the project root",
            ),
            (escape.as_str(), "is outside the project root"),
        ] {
            let out = run(&door, "s", &["cache", "--to-file", path], "", false).await;
            said.push((path.to_string(), says, out));
        }
        std::fs::remove_file(&beside).unwrap();
        for (path, says, out) in said {
            assert_eq!(out.code, 2, "{path}: {out:?}");
            assert!(out.stdout.contains(says), "{path}: {out:?}");
        }
        assert_eq!(text_of(&r, SRC), before, "nothing was written");
        assert_eq!(door.actions(), Vec::<String>::new());
    }

    #[tokio::test]
    async fn promote_to_file_records_the_repo_relative_path_with_forward_slashes() {
        for spell in ["./docs/lessons.md", "docs/sub/../lessons.md", "<absolute>"] {
            let r = boxes();
            r.write("docs/lessons.md", "# Lessons\n");
            r.write("docs/sub/keep.md", "k\n");
            let path = if spell == "<absolute>" {
                let root = std::fs::canonicalize(r.path()).unwrap();
                crate::util::fs::to_forward_slash(&root.join("docs/lessons.md"))
            } else {
                spell.to_string()
            };
            let door = PromoteDoor::new(&r);
            let out = run(&door, "s", &["cache", "--to-file", &path], "", false).await;
            assert_eq!(out.code, 0, "{spell}: {out:?}");
            assert_eq!(
                out.stdout.lines().next().unwrap(),
                "docs/lessons.md",
                "{spell}"
            );
            let source = text_of(&r, SRC);
            assert!(
                source.contains("**Promoted to:** docs/lessons.md"),
                "{spell}: {source}"
            );
            assert!(
                !source.contains(&format!("**Promoted to:** {path}")) || path == "docs/lessons.md",
                "{spell}: the path is the repo-relative one, not the one typed: {source}"
            );
        }
    }

    /// E6a-R7: `promote` in a linked worktree of an opted-in checkout files the lesson in the
    /// worktree's target box and closes the source there; the main checkout's files stay as they
    /// were.
    #[tokio::test]
    async fn promote_in_a_linked_worktree_writes_the_worktree_files() {
        use super::super::door::worktree_testkit::{
            readme, session, snapshot, LOCK_WAIT, LOCK_WAIT_TEXT,
        };
        let lessons = readme("lessons", "lesson", None);
        let s = session(
            None,
            &[
                (LOCK_WAIT, LOCK_WAIT_TEXT),
                ("docs/boxes/lessons/lessons/readme.md", lessons.as_str()),
            ],
        );
        let door = LibrarianDoor::new(&s.ctx).unwrap();
        let main_before = snapshot(&s.main);

        let out = promote_in(
            &door,
            "k",
            &PromoteArgs {
                entry: "Lock wait".to_string(),
                target: Target::Box("lessons".to_string()),
                kind: None,
                title: None,
                body: None,
                field_flags: Vec::new(),
                anchors: Vec::new(),
                distinct_from: Vec::new(),
            },
            false,
            &mut Vec::new(),
            &Recorder::none(),
        )
        .await;

        assert_eq!(out.code, 0, "{out:?}");
        let source = std::fs::read_to_string(s.wt.join(LOCK_WAIT)).unwrap();
        assert!(source.contains("status: promoted"), "{source}");
        let lessons_dir = s.wt.join("docs/boxes/lessons/lessons");
        let filed: Vec<String> = std::fs::read_dir(&lessons_dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n != "readme.md")
            .collect();
        assert_eq!(filed.len(), 1, "one lesson in the worktree: {filed:?}");
        assert_eq!(
            snapshot(&s.main),
            main_before,
            "the main checkout is as it was"
        );
    }

    /// Promote `Lock wait` of the box `k`, through the librarian, into a box `typed` whose readme
    /// names its entry types as `types_line` says; `extra` follows `--to typed`. Returns the answer,
    /// whether the source is as it was, and the `entry_kind` and `severity` of each entry `typed`
    /// then holds.
    async fn promote_into_typed(types_line: &str, extra: &[&str]) -> (Outcome, bool, Vec<Value>) {
        use super::super::door::worktree_testkit::{session, LOCK_WAIT, LOCK_WAIT_TEXT};
        let typed = format!(
            "---\nkind: collection\ntitle: typed\nlifetime: ledger\n{types_line}\n---\nThe readme body.\n"
        );
        let s = session(
            None,
            &[
                (LOCK_WAIT, LOCK_WAIT_TEXT),
                ("docs/boxes/typed/typed/readme.md", typed.as_str()),
            ],
        );
        let door = LibrarianDoor::new(&s.ctx).unwrap();
        let mut args = vec!["Lock wait", "--to", "typed"];
        args.extend_from_slice(extra);
        let out = run(&door, "k", &args, "", false).await;
        let source = std::fs::read_to_string(s.wt.join(LOCK_WAIT)).unwrap();
        let filed = std::fs::read_dir(s.wt.join("docs/boxes/typed/typed"))
            .unwrap()
            .flatten()
            .filter(|e| e.file_name() != "readme.md")
            .map(|e| {
                let text = std::fs::read_to_string(e.path()).unwrap();
                let (fm, _) = crate::markdown::frontmatter::parse(&text).unwrap();
                let fm = fm.unwrap();
                json!({
                    "entry_kind": fm.extra.get("entry_kind"),
                    "severity": fm.extra.get("severity"),
                })
            })
            .collect();
        (out, source == LOCK_WAIT_TEXT, filed)
    }

    // mutation: `target_fields` asks the union of every type's required fields, not those of the
    // kind of the new entry.
    #[tokio::test]
    async fn promote_into_a_mixed_ledger_asks_only_the_required_fields_of_the_kind() {
        const MIXED: &str = "types: [bug, task]";

        let (out, _, filed) = promote_into_typed(MIXED, &["--kind", "task"]).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(filed, [json!({"entry_kind": "task", "severity": null})]);

        let (out, source_kept, filed) = promote_into_typed(MIXED, &["--kind", "bug"]).await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.contains("the target fields are invalid")
                && out.stdout.contains("field \"severity\" is required")
                && out.stdout.contains("`--severity <value>`"),
            "{out:?}"
        );
        assert!(source_kept, "{out:?}");
        assert_eq!(filed, Vec::<Value>::new());

        let (out, _, filed) =
            promote_into_typed(MIXED, &["--kind", "bug", "--severity", "med"]).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(filed, [json!({"entry_kind": "bug", "severity": "med"})]);

        // In a mixed ledger the caller must select a kind before its fields are checked.
        let (out, source_kept, filed) = promote_into_typed(MIXED, &[]).await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains("no entry kind was given"), "{out:?}");
        assert!(out.stdout.contains("--kind"), "{out:?}");
        assert!(!out.stdout.contains("severity"), "{out:?}");
        assert!(source_kept, "{out:?}");
        assert_eq!(filed, Vec::<Value>::new());
    }

    #[tokio::test]
    async fn promote_checks_the_destination_kind_before_preparing_hidden_files() {
        let r = boxes();
        r.write(
            "docs/boxes/t/t/readme.md",
            "---\ntitle: T\nlifetime: ledger\ntypes: [bug, task]\n---\n",
        );
        with_files(&r, &[], &["b.pdf"]);
        let door = PromoteDoor::new(&r);
        let source_before = text_of(&r, SRC);
        let target_before = files_of(&r, "t");
        let attachment = format!("{S_DIR}/.hidden/{SRC_KEY}/b.pdf");

        for (fields, message) in [
            (&["--severity", "med"][..], "no entry kind was given"),
            (
                &["--kind", "absent", "--severity", "med"][..],
                "entry kind \"absent\"",
            ),
        ] {
            let mut args = vec!["cache", "--to", "t"];
            args.extend_from_slice(fields);
            let out = run(&door, "s", &args, "", false).await;
            assert_eq!(out.code, 2, "{out:?}");
            assert!(out.stdout.contains(message), "{out:?}");
            assert!(out.stdout.contains("--kind"), "{out:?}");
            assert!(!r.path().join(".gitignore").exists(), "{out:?}");
            assert_eq!(text_of(&r, SRC), source_before);
            assert_eq!(text_of(&r, &attachment), "b.pdf");
            assert_eq!(files_of(&r, "t"), target_before);
            assert!(door.actions().is_empty(), "{out:?}");
        }
    }

    #[tokio::test]
    async fn promote_into_a_one_type_ledger_files_its_default_kind() {
        let (out, _, filed) = promote_into_typed("type: task", &[]).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(filed, [json!({"entry_kind": "task", "severity": null})]);
    }

    /// The note of a promotion that took the kind of [`SRC`] (`finding`).
    const SOURCE_KIND_NOTE: &str = "took the kind `finding` of the source entry";

    /// The `entry_kind` of each entry the box `box_key` holds, read from the files on disk.
    fn kinds_filed(r: &Repo, box_key: &str) -> Vec<String> {
        files_of(r, box_key)
            .into_iter()
            .filter(|name| name != "readme.md")
            .map(|name| {
                text_of(r, &format!("docs/boxes/{box_key}/{box_key}/{name}"))
                    .lines()
                    .find_map(|line| line.strip_prefix("entry_kind: "))
                    .expect("an entry_kind line")
                    .to_string()
            })
            .collect()
    }

    /// [`boxes`] and the box `f`, which declares the kind of [`SRC`] (`finding`) and `lesson`, and
    /// so has no default kind.
    fn boxes_with_f() -> Repo {
        let r = boxes();
        readme(&r, "f", "lesson, finding", "open: open, done: terminal");
        r
    }

    /// The `note:` lines of a text answer.
    fn note_lines(stdout: &str) -> Vec<String> {
        stdout
            .lines()
            .filter(|l| l.starts_with("note: "))
            .map(str::to_string)
            .collect()
    }

    // mutation: `target_planned` stops reading `source.kind`, or `deliver` files with `args.kind`.
    #[tokio::test]
    async fn promote_takes_the_source_kind_the_target_declares() {
        for json in [false, true] {
            let r = boxes_with_f();
            let door = PromoteDoor::new(&r);
            let out = run(&door, "s", &["cache", "--to", "f"], "", json).await;
            assert_eq!(out.code, 0, "json={json}: {out:?}");
            if json {
                let v: Value = serde_json::from_str(&out.stdout).unwrap();
                assert_eq!(v["done"], true, "{v}");
                assert_eq!(v["notes"], json!([SOURCE_KIND_NOTE]), "{v}");
            } else {
                assert_eq!(
                    note_lines(&out.stdout),
                    [format!("note: {SOURCE_KIND_NOTE}")],
                    "{out:?}"
                );
            }
            // The written kind, read from the file, is the planned kind.
            assert_eq!(kinds_filed(&r, "f"), ["finding"], "json={json}");
            assert!(text_of(&r, SRC).contains("\nstatus: promoted\n"));
        }
    }

    #[tokio::test]
    async fn promote_without_kind_still_refuses_when_the_target_lacks_the_source_kind() {
        let r = boxes();
        let door = PromoteDoor::new(&r);
        let (source_before, target_before) = (text_of(&r, SRC), files_of(&r, "m"));
        let reason = "no entry kind was given, and box `m` declares 2 entry kinds: a, b";
        let hint = "pass `--kind <kind>` with one of the declared kinds";
        for json in [false, true] {
            let out = run(&door, "s", &["cache", "--to", "m"], "", json).await;
            assert_eq!(out.code, 2, "json={json}: {out:?}");
            if json {
                let v: Value = serde_json::from_str(&out.stdout).unwrap();
                assert_eq!(
                    v,
                    json!({"done": false, "not_done": reason, "hint": hint}),
                    "{v}"
                );
            } else {
                assert_eq!(out.stdout, format!("NOT DONE — {reason}\n{hint}\n"));
            }
            assert_eq!(text_of(&r, SRC), source_before);
            assert_eq!(files_of(&r, "m"), target_before);
            assert!(door.actions().is_empty(), "{out:?}");
        }
    }

    #[tokio::test]
    async fn an_explicit_kind_wins_over_the_source_kind() {
        for json in [false, true] {
            let r = boxes_with_f();
            let door = PromoteDoor::new(&r);
            let out = run(
                &door,
                "s",
                &["cache", "--to", "f", "--kind", "lesson"],
                "",
                json,
            )
            .await;
            assert_eq!(out.code, 0, "json={json}: {out:?}");
            if json {
                let v: Value = serde_json::from_str(&out.stdout).unwrap();
                assert_eq!(v["done"], true, "{v}");
                assert!(v.get("notes").is_none(), "{v}");
            } else {
                assert_eq!(note_lines(&out.stdout), Vec::<String>::new(), "{out:?}");
            }
            assert_eq!(kinds_filed(&r, "f"), ["lesson"], "json={json}");
        }
    }

    // The kind is the same with or without the source kind: nothing was repaired, so nothing is said.
    #[tokio::test]
    async fn promote_says_nothing_when_the_default_kind_is_the_source_kind() {
        for json in [false, true] {
            let r = boxes();
            readme(&r, "g", "finding", "open: open, done: terminal");
            let door = PromoteDoor::new(&r);
            let out = run(&door, "s", &["cache", "--to", "g"], "", json).await;
            assert_eq!(out.code, 0, "json={json}: {out:?}");
            if json {
                let v: Value = serde_json::from_str(&out.stdout).unwrap();
                assert_eq!(v["done"], true, "{v}");
                assert!(v.get("notes").is_none(), "{v}");
            } else {
                assert_eq!(note_lines(&out.stdout), Vec::<String>::new(), "{out:?}");
            }
            assert_eq!(kinds_filed(&r, "g"), ["finding"], "json={json}");
        }
    }

    // A source kind the target does not declare is no reading: the default kind of the target
    // stays, with no note.
    #[tokio::test]
    async fn promote_files_the_default_kind_when_the_target_lacks_the_source_kind() {
        for json in [false, true] {
            let r = boxes();
            let door = PromoteDoor::new(&r);
            let out = run(&door, "s", &["cache", "--to", "t"], "", json).await;
            assert_eq!(out.code, 0, "json={json}: {out:?}");
            if json {
                let v: Value = serde_json::from_str(&out.stdout).unwrap();
                assert_eq!(v["done"], true, "{v}");
                assert!(v.get("notes").is_none(), "{v}");
            } else {
                assert_eq!(note_lines(&out.stdout), Vec::<String>::new(), "{out:?}");
            }
            assert_eq!(kinds_filed(&r, "t"), ["lesson"], "json={json}");
        }
    }

    /// The key and the path of the entry a promotion of [`SRC`] to `t` files (the test door's day).
    const NEW_KEY: &str = "2026-11-22-cache-policy";
    const TGT: &str = "docs/boxes/t/t/2026-11-22-cache-policy.md";
    const S_DIR: &str = "docs/boxes/s/s";
    const T_DIR: &str = "docs/boxes/t/t";

    /// [`SRC`] with a body that links its files, and the files `committed` below `files/<key>/` and
    /// `hidden` below `.hidden/<key>/`, each holding its own name.
    fn with_files(r: &Repo, committed: &[&str], hidden: &[&str]) {
        r.write(
            SRC,
            &format!(
                "---\nentry_kind: finding\ntitle: Cache policy\nstatus: open\nstatus_since: 2026-11-05\ncreated: 2026-11-05\n---\nCache everything. See files/{SRC_KEY}/a.py and [scan](.hidden/{SRC_KEY}/b.pdf).\n"
            ),
        );
        for (top, names) in [("files", committed), (".hidden", hidden)] {
            for name in names {
                r.write(&format!("{S_DIR}/{top}/{SRC_KEY}/{name}"), name);
            }
        }
    }

    /// Run the git lines of `stdout` (each line that starts with `git `) in `dir`, as printed.
    fn run_git_lines(dir: &Path, stdout: &str) {
        for line in stdout.lines().filter(|l| l.starts_with("git ")) {
            let line = line.replace(
                "git commit",
                "git -c user.name=t -c user.email=t@example.com -c commit.gpgsign=false -c core.hooksPath=/dev/null commit",
            );
            let ran = std::process::Command::new("sh")
                .current_dir(dir)
                .args(["-c", &line])
                .output()
                .unwrap();
            assert!(
                ran.status.success(),
                "{line}: {}",
                String::from_utf8_lossy(&ran.stderr)
            );
        }
    }

    #[tokio::test]
    async fn promote_moves_the_files_and_rewrites_the_links_of_the_new_entry() {
        let r = boxes();
        r.write(".gitignore", ".hidden/\n");
        with_files(&r, &["a.py"], &["b.pdf"]);
        git(r.path(), &["add", "-A"]);
        git(r.path(), &["commit", "-q", "-m", "first"]);
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            text_of(&r, &format!("{T_DIR}/files/{NEW_KEY}/a.py")),
            "a.py"
        );
        assert_eq!(
            text_of(&r, &format!("{T_DIR}/.hidden/{NEW_KEY}/b.pdf")),
            "b.pdf"
        );
        assert!(!r.path().join(format!("{S_DIR}/files/{SRC_KEY}")).exists());
        assert!(!r.path().join(format!("{S_DIR}/.hidden/{SRC_KEY}")).exists());
        let target = text_of(&r, TGT);
        assert!(
            target.contains(&format!(
                "See files/{NEW_KEY}/a.py and [scan](.hidden/{NEW_KEY}/b.pdf)."
            )),
            "{target}"
        );
        assert!(
            target.contains(&format!("**Promoted from:** [[{SRC_KEY}]]")),
            "{target}"
        );
        assert!(
            text_of(&r, SRC).contains(&format!("files/{SRC_KEY}/a.py")),
            "the source keeps its own links"
        );
        let old_a = format!("{S_DIR}/files/{SRC_KEY}/a.py");
        let new_a = format!("{T_DIR}/files/{NEW_KEY}/a.py");
        let paths = format!("{SRC} {TGT} {old_a} {new_a}");
        assert_eq!(
            out.stdout,
            format!(
                "{NEW_KEY}\n\
                 moved {S_DIR}/files/{SRC_KEY}/ to {T_DIR}/files/{NEW_KEY}/ (1 committed file)\n\
                 moved {S_DIR}/.hidden/{SRC_KEY}/ to {T_DIR}/.hidden/{NEW_KEY}/ (1 hidden file)\n\
                 git add -- {paths} && git commit -m 'docs(trackers): s: promote {SRC_KEY}' -- {paths}\n"
            )
        );
        // No printed git line names a hidden file, and no line names the hidden file at all.
        for line in out.stdout.lines().filter(|l| l.starts_with("git ")) {
            assert!(!line.contains(".hidden"), "{line}");
        }
        assert!(!out.stdout.contains("b.pdf"), "{out:?}");
        // The line runs as printed: one commit holds both entries and the move of the committed file.
        run_git_lines(r.path(), &out.stdout);
        let mut committed: Vec<String> = git(
            r.path(),
            &["show", "--name-only", "--no-renames", "--format=", "HEAD"],
        )
        .lines()
        .map(str::to_string)
        .collect();
        committed.sort();
        let mut want = vec![SRC.to_string(), TGT.to_string(), old_a, new_a];
        want.sort();
        assert_eq!(committed, want);
        assert_eq!(git(r.path(), &["status", "--porcelain"]), "");
    }

    /// The line that commits `.gitignore` takes the whole file, so a peer's uncommitted edit of it
    /// rides along: `promote` says so after the note, in the text and in the `gitignore` object.
    #[tokio::test]
    async fn promote_warns_when_gitignore_holds_other_uncommitted_changes() {
        for json in [false, true] {
            let r = boxes();
            r.write(".gitignore", "target/\n");
            git(r.path(), &["add", "-A"]);
            git(r.path(), &["commit", "-q", "-m", "first"]);
            r.write(".gitignore", "target/\npeer/\n");
            with_files(&r, &[], &["b.pdf"]);
            let door = PromoteDoor::new(&r);
            let out = run(&door, "s", &["cache", "--to", "t"], "", json).await;
            assert_eq!(out.code, 0, "{out:?}");
            let warning = "also holds changes no commit has";
            if json {
                let v: Value = serde_json::from_str(&out.stdout).unwrap();
                let note = v["gitignore"]["note"].as_str().unwrap();
                assert!(
                    note.starts_with(super::super::files::HIDDEN_ADDED),
                    "{note}"
                );
                assert!(note.contains(warning), "{note}");
            } else {
                assert!(out.stdout.contains(warning), "{out:?}");
            }
        }
    }

    #[tokio::test]
    async fn promote_keeps_the_state_of_each_file() {
        let r = boxes();
        with_files(&r, &[], &["b.pdf"]);
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            text_of(&r, &format!("{T_DIR}/.hidden/{NEW_KEY}/b.pdf")),
            "b.pdf"
        );
        assert!(
            !r.path().join(format!("{T_DIR}/files")).exists(),
            "a hidden file stays hidden"
        );
        assert!(super::super::files::hidden_is_ignored(r.path(), T_DIR));
        let lines: Vec<&str> = out.stdout.lines().collect();
        assert_eq!(
            lines,
            [
                NEW_KEY.to_string(),
                format!(
                    "moved {S_DIR}/.hidden/{SRC_KEY}/ to {T_DIR}/.hidden/{NEW_KEY}/ (1 hidden file)"
                ),
                super::super::files::HIDDEN_ADDED.to_string(),
                "git add -- .gitignore && git commit -m 'docs(trackers): s: ignore .hidden/' -- .gitignore".to_string(),
                format!(
                    "git add -- {SRC} {TGT} && git commit -m 'docs(trackers): s: promote {SRC_KEY}' -- {SRC} {TGT}"
                ),
            ]
        );
        // `--json` names each file with its state.
        let r = boxes();
        r.write(".gitignore", ".hidden/\n");
        with_files(&r, &["a.py"], &["b.pdf"]);
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", true).await;
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(
            v["moved"],
            json!([
                {"from": format!("{S_DIR}/.hidden/{SRC_KEY}/b.pdf"), "to": format!("{T_DIR}/.hidden/{NEW_KEY}/b.pdf"), "state": "hidden"},
                {"from": format!("{S_DIR}/files/{SRC_KEY}/a.py"), "to": format!("{T_DIR}/files/{NEW_KEY}/a.py"), "state": "committed"},
            ]),
            "{v}"
        );
        // git never saw the old path, so the line names the new one alone, and runs as printed.
        assert!(
            !v["commit"]
                .as_str()
                .unwrap()
                .contains(&format!("{S_DIR}/files/")),
            "{v}"
        );
        run_git_lines(r.path(), v["commit"].as_str().unwrap());
        assert!(v.get("gitignore").is_none(), "git ignored it already: {v}");
        assert!(!v["commit"].as_str().unwrap().contains(".hidden"), "{v}");
    }

    #[tokio::test]
    async fn promote_to_file_leaves_the_files_and_says_so() {
        let r = boxes();
        r.write("docs/lessons.md", "# Lessons\n");
        with_files(&r, &["a.py", "c.txt"], &["b.pdf"]);
        let door = PromoteDoor::new(&r);
        let out = run(
            &door,
            "s",
            &["cache", "--to-file", "docs/lessons.md"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        let lines: Vec<&str> = out.stdout.lines().collect();
        assert_eq!(lines[0], "docs/lessons.md");
        assert_eq!(
            lines[1],
            format!(
                "files stay in s: files/{SRC_KEY}/ (2 committed files), .hidden/{SRC_KEY}/ (1 hidden file)"
            )
        );
        assert!(
            lines[2].starts_with(&format!("git add -- {SRC} && ")),
            "{out:?}"
        );
        assert_eq!(lines.len(), 3, "{out:?}");
        for name in ["a.py", "c.txt"] {
            assert_eq!(
                text_of(&r, &format!("{S_DIR}/files/{SRC_KEY}/{name}")),
                name
            );
        }
        assert_eq!(
            text_of(&r, &format!("{S_DIR}/.hidden/{SRC_KEY}/b.pdf")),
            "b.pdf"
        );
        // An entry with no files says nothing of them.
        let r = boxes();
        r.write("docs/lessons.md", "# Lessons\n");
        let door = PromoteDoor::new(&r);
        let out = run(
            &door,
            "s",
            &["cache", "--to-file", "docs/lessons.md"],
            "",
            false,
        )
        .await;
        assert_eq!(out.stdout.lines().count(), 2, "{out:?}");
    }

    #[tokio::test]
    async fn promote_refuses_hidden_files_the_target_box_cannot_keep_out_of_git() {
        let r = boxes();
        r.write(&format!("{T_DIR}/.gitignore"), "!.hidden/\n");
        with_files(&r, &["a.py"], &["b.pdf"]);
        let before = text_of(&r, SRC);
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
        assert!(
            out.stdout
                .contains(&format!("git would not ignore {T_DIR}/.hidden/")),
            "{out:?}"
        );
        assert!(
            out.stdout.contains(&format!("{T_DIR}/.gitignore")),
            "{out:?}"
        );
        assert!(out.stdout.contains("nothing is filed"), "{out:?}");
        assert_eq!(files_of(&r, "t"), [".gitignore", "readme.md"]);
        assert_eq!(text_of(&r, SRC), before);
        assert_eq!(
            text_of(&r, &format!("{S_DIR}/files/{SRC_KEY}/a.py")),
            "a.py"
        );
        assert_eq!(
            text_of(&r, &format!("{S_DIR}/.hidden/{SRC_KEY}/b.pdf")),
            "b.pdf"
        );
        assert!(!door
            .actions()
            .iter()
            .any(|a| a == "create" || a == "update"));
    }

    // mutation: skip the ignore check of the committed files at the target, or run it after filing.
    #[tokio::test]
    async fn promote_refuses_committed_files_the_target_box_ignores() {
        let r = boxes();
        r.write(&format!("{T_DIR}/.gitignore"), "*.log\n");
        with_files(&r, &["a.py", "run.log"], &[]);
        let before = text_of(&r, SRC);
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
        assert!(
            out.stdout.contains(&format!("{T_DIR}/.gitignore:1:*.log"))
                && out.stdout.contains("run.log")
                && out.stdout.contains("nothing is filed"),
            "{out:?}"
        );
        assert_eq!(files_of(&r, "t"), [".gitignore", "readme.md"]);
        assert_eq!(text_of(&r, SRC), before);
        assert_eq!(
            text_of(&r, &format!("{S_DIR}/files/{SRC_KEY}/run.log")),
            "run.log"
        );
        assert!(!door
            .actions()
            .iter()
            .any(|a| a == "create" || a == "update"));
    }

    // mutation: count a `!` row of `git check-ignore -v` as an ignoring rule.
    #[tokio::test]
    async fn promote_moves_a_file_a_negated_rule_unignores_and_refuses_the_ignored_one() {
        for (name, code) in [("keep.log", 0), ("other.log", 2)] {
            let r = boxes();
            r.write(&format!("{T_DIR}/.gitignore"), "*.log\n!keep.log\n");
            with_files(&r, &[name], &[]);
            let door = PromoteDoor::new(&r);
            let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
            assert_eq!(out.code, code, "{name}: {out:?}");
            let moved = r
                .path()
                .join(format!("{T_DIR}/files/{NEW_KEY}/{name}"))
                .is_file();
            assert_eq!(moved, code == 0, "{name}: {out:?}");
            if code == 2 {
                assert!(
                    out.stdout.contains(&format!("{T_DIR}/.gitignore:1:*.log")),
                    "{out:?}"
                );
            }
        }
    }

    #[tokio::test]
    async fn promote_onto_a_folder_with_other_bytes_moves_no_file_and_names_the_way_on() {
        let r = boxes();
        with_files(&r, &["a.py"], &[]);
        git(r.path(), &["add", "-A"]);
        git(r.path(), &["commit", "-q", "-m", "first"]);
        let orphan = format!("{T_DIR}/files/{NEW_KEY}/a.py");
        r.write(&orphan, "other");
        let before = text_of(&r, SRC);
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(
            out.code, 1,
            "the target is filed, so it failed after writing: {out:?}"
        );
        assert!(
            out.stdout
                .contains(&format!("{orphan} exists and holds other bytes")),
            "{out:?}"
        );
        assert!(out.stdout.contains("box `s` is unchanged"), "{out:?}");
        assert_eq!(text_of(&r, SRC), before, "the source is not closed");
        assert_eq!(
            text_of(&r, &format!("{S_DIR}/files/{SRC_KEY}/a.py")),
            "a.py"
        );
        assert_eq!(text_of(&r, &orphan), "other");
        // The hint is the whole way on: the folder to move, the edit that points the links of the
        // new entry at it, the close, and the line that commits the promotion.
        assert!(
            out.stdout.contains(&format!(
                "cp -R {S_DIR}/files/{SRC_KEY}/. {T_DIR}/files/{NEW_KEY}/ && rm -r {S_DIR}/files/{SRC_KEY}/"
            )),
            "{out:?}"
        );
        let edit = printed_args(&out.stdout, "codescout box t edit");
        assert_eq!(edit[..4], ["t", "edit", NEW_KEY, "--old"], "{edit:?}");
        assert_eq!(edit[5], "--new", "{edit:?}");
        assert_eq!(
            edit[6],
            rewrite_file_links(&edit[4], S_DIR, SRC_KEY, T_DIR, NEW_KEY),
            "{edit:?}"
        );
        assert!(
            edit[6].contains(&format!("files/{NEW_KEY}/a.py")),
            "{edit:?}"
        );
        let close = printed_args(&out.stdout, "codescout box s close");
        assert_eq!(close[..3], ["s", "close", SRC_KEY]);
        let git_lines: Vec<&str> = out
            .stdout
            .lines()
            .filter(|l| l.starts_with("git "))
            .collect();
        let (old_a, new_a) = (format!("{S_DIR}/files/{SRC_KEY}/a.py"), orphan.clone());
        assert_eq!(git_lines.len(), 1, "{out:?}");
        assert!(
            git_lines[0].starts_with(&format!("git add -- {SRC} {TGT} {old_a} {new_a} && ")),
            "{out:?}"
        );
        // Followed as printed, the hint leaves nothing undone.
        std::fs::remove_dir_all(r.path().join(format!("{T_DIR}/files/{NEW_KEY}"))).unwrap();
        std::fs::rename(
            r.path().join(format!("{S_DIR}/files/{SRC_KEY}")),
            r.path().join(format!("{T_DIR}/files/{NEW_KEY}")),
        )
        .unwrap();
        let good = PromoteDoor::new(&r);
        crate::memory::intent::boxes::box_edit(&good, "t", "Cache policy", &edit[4], &edit[6])
            .await
            .unwrap();
        let closed = close_through(&good, "s", &close[2..], "", false).await;
        assert_eq!(closed.code, 0, "{closed:?}");
        run_git_lines(r.path(), git_lines[0]);
        let target = text_of(&r, TGT);
        assert!(
            target.contains(&format!("files/{NEW_KEY}/a.py")),
            "{target}"
        );
        assert!(!target.contains(&format!("files/{SRC_KEY}/")), "{target}");
        assert_eq!(git(r.path(), &["status", "--porcelain"]), "");
        // The same bytes are no conflict.
        let r = boxes();
        with_files(&r, &["a.py"], &[]);
        r.write(&format!("{T_DIR}/files/{NEW_KEY}/a.py"), "a.py");
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(!r.path().join(format!("{S_DIR}/files/{SRC_KEY}")).exists());
        assert!(out.stdout.contains("(1 committed file)"), "{out:?}");
    }

    /// A move that fails after one folder moved says which moved and which is left, and the hint
    /// names only the folder that is left.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_move_that_fails_partway_names_what_moved_and_what_is_left() {
        use std::os::unix::fs::PermissionsExt;
        // Root ignores file modes, so the write would succeed.
        if unsafe { libc::geteuid() } == 0 {
            return;
        }
        let r = boxes();
        r.write(".gitignore", ".hidden/\n");
        with_files(&r, &["a.py"], &["b.pdf"]);
        let locked = r.path().join(format!("{T_DIR}/.hidden"));
        std::fs::create_dir_all(&locked).unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
        if std::fs::create_dir(locked.join("probe")).is_ok() {
            std::fs::remove_dir(locked.join("probe")).unwrap();
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
            return; // running as root: the permission does not stop the move
        }
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "t"], "", false).await;
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(out.code, 1, "{out:?}");
        assert!(
            out.stdout.contains(&format!(
                "{T_DIR}/files/{NEW_KEY}/ moved already, and box `s` is not closed"
            )),
            "{out:?}"
        );
        assert!(!out.stdout.contains("is unchanged"), "{out:?}");
        assert!(
            out.stdout.contains(&format!(
                "cp -R {S_DIR}/.hidden/{SRC_KEY}/. {T_DIR}/.hidden/{NEW_KEY}/ && rm -r {S_DIR}/.hidden/{SRC_KEY}/"
            )),
            "{out:?}"
        );
        assert!(
            !out.stdout.contains(&format!("cp -R {S_DIR}/files/")),
            "the moved folder is not named again: {out:?}"
        );
        assert_eq!(
            text_of(&r, &format!("{T_DIR}/files/{NEW_KEY}/a.py")),
            "a.py"
        );
        assert_eq!(
            text_of(&r, &format!("{S_DIR}/.hidden/{SRC_KEY}/b.pdf")),
            "b.pdf"
        );
        for line in out.stdout.lines().filter(|l| l.starts_with("git ")) {
            assert!(!line.contains(".hidden"), "{line}");
        }
    }

    /// A target box that splits the body under its `entry_cap` files the parts as child entries:
    /// the links of every part follow the files, which go to the folder of the index key.
    #[tokio::test]
    async fn promote_into_a_box_that_splits_the_body_points_the_links_of_every_part() {
        let split_box = |r: &Repo| {
            r.write(
                "docs/boxes/c/c/readme.md",
                "---\ntitle: c\nlifetime: ledger\nentry_kinds: [lesson]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nentry_cap: 200\n---\nThe readme body.\n",
            );
            r.write(".gitignore", ".hidden/\n");
            r.write(
                SRC,
                &format!(
                    "---\nentry_kind: finding\ntitle: Cache policy\nstatus: open\nstatus_since: 2026-11-05\ncreated: 2026-11-05\n---\nCache everything.\n\n## Part one\n\nThe first part links files/{SRC_KEY}/a.py and says a little more to have a length.\n\n## Part two\n\nThe second part links [scan](.hidden/{SRC_KEY}/b.pdf) and a little more text.\n"
                ),
            );
            r.write(&format!("{S_DIR}/files/{SRC_KEY}/a.py"), "a.py");
            r.write(&format!("{S_DIR}/.hidden/{SRC_KEY}/b.pdf"), "b.pdf");
        };
        let c_dir = "docs/boxes/c/c";
        let parts = ["2026-11-22-part-one", "2026-11-22-part-two"];
        let r = boxes();
        split_box(&r);
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "c"], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            text_of(&r, &format!("{c_dir}/files/{NEW_KEY}/a.py")),
            "a.py"
        );
        assert_eq!(
            text_of(&r, &format!("{c_dir}/.hidden/{NEW_KEY}/b.pdf")),
            "b.pdf"
        );
        let one = text_of(&r, &format!("{c_dir}/{}.md", parts[0]));
        let two = text_of(&r, &format!("{c_dir}/{}.md", parts[1]));
        assert!(one.contains(&format!("files/{NEW_KEY}/a.py")), "{one}");
        assert!(two.contains(&format!(".hidden/{NEW_KEY}/b.pdf")), "{two}");
        for name in [NEW_KEY, parts[0], parts[1]] {
            let text = text_of(&r, &format!("{c_dir}/{name}.md"));
            assert!(
                !text.contains(&format!("files/{SRC_KEY}/"))
                    && !text.contains(&format!(".hidden/{SRC_KEY}/")),
                "{name}: {text}"
            );
        }
        // A rewrite that fails on one part is named in a note, and the others are rewritten.
        let r = boxes();
        split_box(&r);
        let mut door = PromoteDoor::new(&r);
        door.fail_body = Some(format!(".hidden/{NEW_KEY}/b.pdf"));
        let out = run(&door, "s", &["cache", "--to", "c"], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        let note = out
            .stdout
            .lines()
            .find(|l| l.starts_with("note: ") && l.contains(parts[1]))
            .unwrap_or_else(|| panic!("no note names {}: {}", parts[1], out.stdout));
        assert!(note.contains("still name"), "{note}");
        assert!(text_of(&r, &format!("{c_dir}/{}.md", parts[0]))
            .contains(&format!("files/{NEW_KEY}/a.py")));
        assert!(text_of(&r, &format!("{c_dir}/{}.md", parts[1]))
            .contains(&format!(".hidden/{SRC_KEY}/b.pdf")));
    }

    /// A split promote whose close fails has filed the index entry and its parts: the refusal names
    /// them all, or the parts stay untracked after the agent finishes by hand.
    #[tokio::test]
    async fn a_split_promote_whose_close_fails_names_the_index_entry_and_its_parts() {
        let r = boxes();
        r.write(
            "docs/boxes/c/c/readme.md",
            "---\ntitle: c\nlifetime: ledger\nentry_kinds: [lesson]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nentry_cap: 200\n---\nThe readme body.\n",
        );
        r.write(
            SRC,
            "---\nentry_kind: finding\ntitle: Cache policy\nstatus: open\nstatus_since: 2026-11-05\ncreated: 2026-11-05\n---\nCache everything.\n\n## Part one\n\nThe first part says a little more and more again, to have a length over the cap.\n\n## Part two\n\nThe second part says a little more and more again, to have a length over the cap.\n",
        );
        let mut door = PromoteDoor::new(&r);
        door.fail_body = Some("**Promoted to:**".to_string());
        let out = run(&door, "s", &["cache", "--to", "c"], "", false).await;
        assert_eq!(out.code, 1, "{out:?}");
        let c_dir = "docs/boxes/c/c";
        assert!(
            out.stdout.contains(&format!("{c_dir}/{NEW_KEY}.md")),
            "{}",
            out.stdout
        );
        for part in ["2026-11-22-part-one", "2026-11-22-part-two"] {
            assert!(
                out.stdout.contains(&format!("{c_dir}/{part}.md")),
                "{}",
                out.stdout
            );
        }
    }

    /// A target box that splits the body under its `entry_cap`: the commit line names every child
    /// entry beside the index entry, or the children stay untracked after the agent runs it.
    #[tokio::test]
    async fn promote_into_a_box_that_splits_the_body_commits_every_part() {
        let r = boxes();
        r.write(
            "docs/boxes/c/c/readme.md",
            "---\ntitle: c\nlifetime: ledger\nentry_kinds: [lesson]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nentry_cap: 200\n---\nThe readme body.\n",
        );
        r.write(
            SRC,
            "---\nentry_kind: finding\ntitle: Cache policy\nstatus: open\nstatus_since: 2026-11-05\ncreated: 2026-11-05\n---\nCache everything.\n\n## Part one\n\nThe first part says a little more and more again, to have a length over the cap.\n\n## Part two\n\nThe second part says a little more and more again, to have a length over the cap.\n",
        );
        let c_dir = "docs/boxes/c/c";
        let door = PromoteDoor::new(&r);
        let out = run(&door, "s", &["cache", "--to", "c"], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        let git = out.stdout.lines().last().unwrap_or_default();
        let paths = [
            SRC.to_string(),
            format!("{c_dir}/{NEW_KEY}.md"),
            format!("{c_dir}/2026-11-22-part-one.md"),
            format!("{c_dir}/2026-11-22-part-two.md"),
        ]
        .join(" ");
        assert_eq!(
            git,
            format!(
                "git add -- {paths} && git commit -m 'docs(trackers): s: promote {SRC_KEY}' -- {paths}"
            ),
            "{}",
            out.stdout
        );
    }

    #[tokio::test]
    async fn a_second_promote_after_the_files_moved_has_nothing_to_move() {
        let r = boxes();
        with_files(&r, &["a.py"], &[]);
        let mut bad = PromoteDoor::new(&r);
        bad.fail_update = true;
        let out = run(&bad, "s", &["cache", "--to", "t"], "", false).await;
        assert_eq!(out.code, 1, "the target is filed: {out:?}");
        assert!(
            out.stdout.contains(&format!(
                "the files of {SRC_KEY} moved to {T_DIR}/files/{NEW_KEY}/"
            )),
            "{out:?}"
        );
        assert!(
            out.stdout.contains(&format!("still name files/{SRC_KEY}/")),
            "the rewrite of the links failed too: {out:?}"
        );
        assert_eq!(
            text_of(&r, &format!("{T_DIR}/files/{NEW_KEY}/a.py")),
            "a.py"
        );
        let good = PromoteDoor::new(&r);
        let out = run(
            &good,
            "s",
            &["cache", "--to", "t", "--title", "Cache rule"],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(!out.stdout.contains("moved"), "{out:?}");
        assert_eq!(
            text_of(&r, &format!("{T_DIR}/files/{NEW_KEY}/a.py")),
            "a.py"
        );
    }

    /// A local file lives in the checkout that holds it: a promotion in a linked worktree of an entry
    /// with files below `.hidden/` (there or in the main checkout) is refused, naming the main
    /// checkout, before anything is written; committed files move in the worktree.
    #[tokio::test]
    async fn promote_in_a_linked_worktree_refuses_hidden_files_and_moves_committed_ones() {
        use super::super::door::worktree_testkit::{
            readme, session, snapshot, LOCK_WAIT, LOCK_WAIT_TEXT,
        };
        let key = "2026-11-01-lock-wait";
        let committed = format!("docs/boxes/k/k/files/{key}/a.py");
        let lessons = readme("lessons", "lesson", None);
        let s = session(
            None,
            &[
                (LOCK_WAIT, LOCK_WAIT_TEXT),
                ("docs/boxes/lessons/lessons/readme.md", lessons.as_str()),
                (committed.as_str(), "A"),
            ],
        );
        let hidden = s.main.join(format!("docs/boxes/k/k/.hidden/{key}/b.pdf"));
        std::fs::create_dir_all(hidden.parent().unwrap()).unwrap();
        std::fs::write(&hidden, "B").unwrap();
        let door = LibrarianDoor::new(&s.ctx).unwrap();
        let (main_before, wt_before) = (snapshot(&s.main), snapshot(&s.wt));
        let args = PromoteArgs {
            entry: "Lock wait".to_string(),
            target: Target::Box("lessons".to_string()),
            kind: None,
            title: None,
            body: None,
            field_flags: Vec::new(),
            anchors: Vec::new(),
            distinct_from: Vec::new(),
        };
        let out = promote_in(&door, "k", &args, false, &mut Vec::new(), &Recorder::none()).await;
        assert_eq!(out.code, 2, "{out:?}");
        let main = crate::util::fs::to_forward_slash(&s.main);
        assert!(out.stdout.contains("linked worktree"), "{out:?}");
        assert!(
            out.stdout
                .contains(&format!("codescout box --project {main} k promote")),
            "{out:?}"
        );
        assert_eq!(snapshot(&s.main), main_before);
        assert_eq!(snapshot(&s.wt), wt_before, "nothing is written");
        // Without the local file, the committed file moves with the entry in the worktree.
        std::fs::remove_file(&hidden).unwrap();
        let out = promote_in(&door, "k", &args, false, &mut Vec::new(), &Recorder::none()).await;
        assert_eq!(out.code, 0, "{out:?}");
        let new_key = out.stdout.lines().next().unwrap();
        assert_eq!(
            std::fs::read_to_string(
                s.wt.join(format!("docs/boxes/lessons/lessons/files/{new_key}/a.py"))
            )
            .unwrap(),
            "A"
        );
        assert!(!s.wt.join(&committed).exists());
        assert!(
            s.main.join(&committed).exists(),
            "the main checkout keeps its copy"
        );
    }

    /// The source of the anchor tests: the decision `Pick a` of the box `k`, anchored on `src/a.rs`.
    const PICK_A: &str = "docs/boxes/k/k/2026-11-01-pick-a.md";

    /// The readme of a box that anchors `bug` and shares its anchors, as `quality/bugs` does.
    const BUGS_README: &str = "---\nkind: collection\ntitle: bugs\nlifetime: ledger\nentry_kinds: [bug, note]\nfields:\n  severity:\n    type: enum\n    values: [high, med, low]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nanchored_kinds: [bug]\nshared_anchor_kinds: [bug]\n---\nThe readme body.\n";

    /// A checkout with [`PICK_A`], the box `bugs` ([`BUGS_README`]), `src/b.rs` and `more`.
    fn anchored_session(more: &[(&str, &str)]) -> super::super::door::worktree_testkit::Session {
        use super::super::door::worktree_testkit::{decision, session};
        let source = decision("Pick a");
        let mut files = vec![
            (PICK_A, source.as_str()),
            ("docs/boxes/bugs/bugs/readme.md", BUGS_README),
            ("src/b.rs", "pub fn b() {}\n"),
        ];
        files.extend_from_slice(more);
        session(None, &files)
    }

    /// `promote <args>` out of the box `k` through the librarian door of `s`.
    async fn promote_from_k(
        s: &super::super::door::worktree_testkit::Session,
        args: &[&str],
    ) -> Outcome {
        let door = LibrarianDoor::new(&s.ctx).unwrap();
        run(&door, "k", args, "", false).await
    }

    /// The text of the entry file `rel` and the targets of its `anchors`, in the order written.
    fn anchors_in(root: &Path, rel: &str) -> (String, Vec<String>) {
        let text = std::fs::read_to_string(root.join(rel)).unwrap();
        let (fm, _) = crate::markdown::frontmatter::parse(&text).unwrap();
        let entry = crate::librarian::lifecycle::entry::parse_entry(&fm.unwrap()).unwrap();
        let targets = entry.anchors.iter().map(|a| a.target.to_string());
        (text, targets.collect())
    }

    // mutation: file with `file_entry_in`, drop the anchors of the source, or merge without the
    // deduplication.
    #[tokio::test]
    async fn promote_forwards_each_anchor_after_those_of_the_source_and_writes_none_twice() {
        let s = anchored_session(&[]);
        let out = promote_from_k(
            &s,
            &[
                "Pick a",
                "--to",
                "bugs",
                "--kind",
                "bug",
                "--severity",
                "low",
                "--anchor",
                "src/a.rs",
                "--anchor",
                "src/b.rs",
                "--anchor=./src/b.rs",
            ],
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        let key = out.stdout.lines().next().unwrap();
        let (text, targets) = anchors_in(&s.wt, &format!("docs/boxes/bugs/bugs/{key}.md"));
        assert_eq!(targets, ["src/a.rs", "src/b.rs"], "{text}");
        assert!(text.contains("severity: low"), "{text}");
        assert!(
            text.contains("**Promoted from:** [[2026-11-01-pick-a]]"),
            "{text}"
        );
        let source = std::fs::read_to_string(s.wt.join(PICK_A)).unwrap();
        assert!(source.contains("status: promoted"), "{source}");
        assert!(
            source.contains(&format!("**Promoted to:** [[{key}]]")),
            "{source}"
        );
    }

    // mutation: forward the anchors of the source to a kind the target does not anchor, or say
    // nothing of those left behind.
    #[tokio::test]
    async fn the_anchors_of_the_source_follow_it_only_where_the_target_takes_them() {
        // A kind that takes anchors keeps them, and the answer says so.
        let s = anchored_session(&[]);
        let out = promote_from_k(&s, &["Pick a", "--to", "bugs", "--kind", "bug"]).await;
        assert_eq!(out.code, 0, "{out:?}");
        let key = out.stdout.lines().next().unwrap();
        let (_, targets) = anchors_in(&s.wt, &format!("docs/boxes/bugs/bugs/{key}.md"));
        assert_eq!(targets, ["src/a.rs"]);
        assert_eq!(
            note_lines(&out.stdout),
            ["note: carried the anchor src/a.rs from the source"]
        );
        // A kind that takes none is filed without them, as before `--anchor` existed.
        let s = anchored_session(&[]);
        let out = promote_from_k(&s, &["Pick a", "--to", "bugs", "--kind", "note"]).await;
        assert_eq!(out.code, 0, "{out:?}");
        let key = out.stdout.lines().next().unwrap();
        let (_, targets) = anchors_in(&s.wt, &format!("docs/boxes/bugs/bugs/{key}.md"));
        assert_eq!(targets, Vec::<String>::new());
        assert_eq!(
            note_lines(&out.stdout),
            ["note: left the anchor src/a.rs of the source: box `bugs` takes no anchor on a `note`"]
        );
    }

    // mutation: hand an anchor of the source that cannot be hashed to the filing, which refuses it.
    #[tokio::test]
    async fn an_anchor_of_the_source_that_no_longer_holds_is_named_and_does_not_stop_the_promotion()
    {
        let gone = super::super::door::worktree_testkit::decision("Gone")
            .replace("src/a.rs sha256", "src/gone.rs sha256");
        let changed = super::super::door::worktree_testkit::decision("Changed")
            .replace("src/a.rs sha256", "src/b.rs sha256");
        let s = anchored_session(&[
            ("docs/boxes/k/k/2026-11-01-gone.md", gone.as_str()),
            ("docs/boxes/k/k/2026-11-01-changed.md", changed.as_str()),
        ]);
        let args = |title| [title, "--to", "bugs", "--kind", "bug"];
        let out = promote_from_k(&s, &args("Gone")).await;
        assert_eq!(out.code, 0, "{out:?}");
        let key = out.stdout.lines().next().unwrap();
        let (_, targets) = anchors_in(&s.wt, &format!("docs/boxes/bugs/bugs/{key}.md"));
        assert_eq!(targets, Vec::<String>::new());
        assert_eq!(
            note_lines(&out.stdout),
            ["note: left an anchor of the source: anchor `src/gone.rs`: the file does not exist"]
        );
        // The file changed after the source was anchored: the new hash must not hide that.
        let out = promote_from_k(&s, &args("Changed")).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            note_lines(&out.stdout),
            ["note: carried the anchor src/b.rs from the source; it changed since the source was anchored, so check that the entry still holds"]
        );
    }

    // mutation: skip the anchors when the kind takes none, or word the refusal here and not in `add`.
    #[tokio::test]
    async fn an_anchor_the_target_does_not_take_is_refused_as_add_refuses_it() {
        let s = anchored_session(&[]);
        std::fs::write(s.wt.join("src/new.rs"), "fn n() {}\n").unwrap();
        let before = super::super::door::worktree_testkit::snapshot(&s.wt);
        for (kind, target, reason) in [
            ("note", "src/b.rs", "NOT DONE — `--anchor` is only for a kind this box anchors (`bug`), and this entry is of kind `note`"),
            ("bug", "src/none.rs", "NOT DONE — anchor `src/none.rs`: the file does not exist"),
            ("bug", "src/new.rs", "NOT DONE — anchor `src/new.rs`: git does not track the file"),
        ] {
            let args = ["Pick a", "--to", "bugs", "--kind", kind, "--anchor", target];
            let out = promote_from_k(&s, &args).await;
            assert_eq!(out.code, 2, "{args:?}: {out:?}");
            assert!(out.stdout.starts_with(reason), "{args:?}: {out:?}");
            assert_eq!(
                super::super::door::worktree_testkit::snapshot(&s.wt),
                before,
                "{args:?}: nothing is written"
            );
        }
    }

    // mutation: read a flag as the target of `--anchor`, or let `--to-file` drop the anchor.
    #[test]
    fn an_anchor_with_no_target_or_with_to_file_is_refused() {
        let reason = |a: &[&str]| {
            parse(&strings(a), &mut "".as_bytes(), &mut Vec::new())
                .unwrap_err()
                .reason
        };
        for args in [
            &["e", "--to", "t", "--anchor"][..],
            &["e", "--to", "t", "--anchor", ""][..],
            &["e", "--to", "t", "--anchor="][..],
            &["e", "--anchor", "--to", "t"][..],
        ] {
            assert!(
                reason(args).starts_with("`--anchor` needs a target"),
                "{args:?}"
            );
        }
        assert_eq!(
            reason(&["e", "--to-file", "f", "--anchor", "src/a.rs"]),
            "`--anchor` needs `--to <box>`; `--to-file` writes no entry"
        );
        assert_eq!(
            reason(&["e", "--to-file", "f", "--distinct-from", "k"]),
            "`--distinct-from` needs `--to <box>`; `--to-file` writes no entry"
        );
    }

    // mutation: file the retry of a key that exists without the anchors, or without the fixed stem.
    #[tokio::test]
    async fn a_source_filed_today_is_promoted_with_its_anchors_under_a_suffixed_key() {
        let today = chrono::Utc::now().date_naive();
        let source = super::super::door::worktree_testkit::decision("Same day");
        let rel = format!("docs/boxes/k/k/{today}-same-day.md");
        let s = anchored_session(&[(rel.as_str(), source.as_str())]);
        let args = [
            "Same day", "--to", "bugs", "--kind", "bug", "--anchor", "src/b.rs",
        ];
        let out = promote_from_k(&s, &args).await;
        assert_eq!(out.code, 0, "{out:?}");
        let key = out.stdout.lines().next().unwrap();
        assert_eq!(key, format!("{today}-same-day-2"));
        let (_, targets) = anchors_in(&s.wt, &format!("docs/boxes/bugs/bugs/{key}.md"));
        assert_eq!(targets, ["src/a.rs", "src/b.rs"]);
    }

    // mutation: refuse `--distinct-from`, the remedy that the refusal of a held anchor names.
    #[tokio::test]
    async fn an_anchor_a_live_entry_holds_is_refused_and_the_flag_the_refusal_names_files_it() {
        let held = super::super::door::worktree_testkit::decision("Rely on a");
        let rules = super::super::door::worktree_testkit::readme("rules", "decision", None);
        let s = anchored_session(&[
            ("docs/boxes/rules/rules/readme.md", rules.as_str()),
            (
                "docs/boxes/rules/rules/2026-11-01-rely-on-a.md",
                held.as_str(),
            ),
        ]);
        // The source entry holds the anchor too, and does not stand against its own promotion.
        let args = ["Pick a", "--to", "rules", "--anchor", "src/a.rs"];
        let before = super::super::door::worktree_testkit::snapshot(&s.wt);
        let out = promote_from_k(&s, &args).await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.contains("a live entry holds the same anchor")
                && out.stdout.contains("--distinct-from 2026-11-01-rely-on-a"),
            "{out:?}"
        );
        assert!(
            !out.stdout.contains("--distinct-from 2026-11-01-pick-a"),
            "the source is being promoted: {out:?}"
        );
        assert_eq!(
            super::super::door::worktree_testkit::snapshot(&s.wt),
            before
        );
        let mut again = args.to_vec();
        again.extend(["--distinct-from", "2026-11-01-rely-on-a"]);
        let out = promote_from_k(&s, &again).await;
        assert_eq!(out.code, 0, "{out:?}");
        let key = out.stdout.lines().next().unwrap();
        let (_, targets) = anchors_in(&s.wt, &format!("docs/boxes/rules/rules/{key}.md"));
        assert_eq!(targets, ["src/a.rs"]);
    }

    // mutation: refuse the call for an anchor that only the source brings.
    #[tokio::test]
    async fn an_anchor_of_the_source_that_a_live_entry_holds_is_left_and_names_the_holder() {
        let held = super::super::door::worktree_testkit::decision("Rely on a");
        let rules = super::super::door::worktree_testkit::readme("rules", "decision", None);
        let s = anchored_session(&[
            ("docs/boxes/rules/rules/readme.md", rules.as_str()),
            (
                "docs/boxes/rules/rules/2026-11-01-rely-on-a.md",
                held.as_str(),
            ),
        ]);
        let args = ["Pick a", "--to", "rules", "--anchor", "src/b.rs"];
        let out = promote_from_k(&s, &args).await;
        assert_eq!(out.code, 0, "{out:?}");
        let key = out.stdout.lines().next().unwrap();
        let (_, targets) = anchors_in(&s.wt, &format!("docs/boxes/rules/rules/{key}.md"));
        assert_eq!(targets, ["src/b.rs"], "the anchor of the call stays");
        let notes = note_lines(&out.stdout);
        assert_eq!(notes.len(), 1, "no word of a carried anchor: {notes:?}");
        assert!(
            notes[0].starts_with(
                "note: left the anchor src/a.rs of the source: a live entry holds the same anchor: `2026-11-01-rely-on-a`"
            ),
            "{notes:?}"
        );
        let source = std::fs::read_to_string(s.wt.join(PICK_A)).unwrap();
        assert!(source.contains("status: promoted"), "{source}");
    }

    /// A decision anchored on `src/b.rs` and `src/a.rs`, in the order written.
    fn on_b_and_a(title: &str) -> String {
        let hash = crate::librarian::lifecycle::anchor::hash_text("pub fn b() {}\n");
        super::super::door::worktree_testkit::decision(title).replace(
            "anchors:\n",
            &format!("anchors:\n- \"src/b.rs sha256:{hash}\"\n"),
        )
    }

    // mutation: leave every anchor of the source behind when a live entry holds one of them.
    #[tokio::test]
    async fn only_the_anchor_that_a_live_entry_holds_is_left() {
        let held = super::super::door::worktree_testkit::decision("Rely on a");
        let rules = super::super::door::worktree_testkit::readme("rules", "decision", None);
        let source = on_b_and_a("Pick a");
        let s = anchored_session(&[
            (PICK_A, source.as_str()),
            ("docs/boxes/rules/rules/readme.md", rules.as_str()),
            (
                "docs/boxes/rules/rules/2026-11-01-rely-on-a.md",
                held.as_str(),
            ),
        ]);
        let out = promote_from_k(&s, &["Pick a", "--to", "rules"]).await;
        assert_eq!(out.code, 0, "{out:?}");
        let key = out.stdout.lines().next().unwrap();
        let (_, targets) = anchors_in(&s.wt, &format!("docs/boxes/rules/rules/{key}.md"));
        assert_eq!(targets, ["src/b.rs"]);
        let notes = note_lines(&out.stdout);
        assert_eq!(notes.len(), 2, "{notes:?}");
        assert!(
            notes[0].starts_with(
                "note: left the anchor src/a.rs of the source: a live entry holds the same anchor: `2026-11-01-rely-on-a`"
            ),
            "{notes:?}"
        );
        assert_eq!(
            notes[1],
            "note: carried the anchor src/b.rs from the source"
        );
    }

    // mutation: refuse the call when the anchors of the holder are not known, or take out an anchor of
    // the call.
    #[test]
    fn the_anchors_of_an_unknown_holder_take_out_all_that_only_the_source_brings() {
        let list = |targets: &[&str]| targets.iter().map(|t| t.to_string()).collect::<Vec<_>>();
        let mut merged = MergedAnchors {
            all: list(&["a.rs", "b.rs", "d.rs", "c.rs"]),
            same: list(&["a.rs", "b.rs"]),
            changed: list(&["d.rs"]),
            ..MergedAnchors::default()
        };
        assert!(merged.leave_known(&list(&["a.rs"]), "one"));
        assert_eq!(merged.all, ["b.rs", "d.rs", "c.rs"]);
        assert!(merged.leave_known(&[], "two"));
        assert_eq!(merged.all, ["c.rs"], "the anchor of the call stays");
        assert!(
            !merged.leave_known(&list(&["c.rs"]), "three"),
            "so the call is refused"
        );
        assert_eq!(
            merged.notes("k", "e", None),
            [
                "left the anchor a.rs of the source: one",
                "left the anchors b.rs, d.rs of the source: two"
            ]
        );
    }

    // mutation: name an anchor that was left behind in the command that writes the anchors, or drop
    // the note that names it.
    #[tokio::test]
    async fn the_command_for_the_anchors_names_only_those_that_can_be_written() {
        use super::super::door::worktree_testkit::{decision, readme};
        let r = boxes();
        r.write("docs/boxes/t/t/readme.md", &readme("t", "decision", None));
        r.write(
            "docs/boxes/t/t/2026-11-01-rely-on-a.md",
            &decision("Rely on a"),
        );
        r.write("src/a.rs", "pub fn a() {}\n");
        r.write("src/b.rs", "pub fn b() {}\n");
        let source = on_b_and_a("Cache policy").replace("kind: decision", "kind: finding");
        r.write(SRC, &source);
        git(r.path(), &["add", "-A"]);
        git(r.path(), &["commit", "-q", "-m", "first"]);
        // `PromoteDoor` keeps the default `set_anchors`, which refuses.
        let door = PromoteDoor::new(&r);
        let args = ["cache", "--to", "t", "--kind", "decision"];
        let out = run(&door, "s", &args, "", false).await;
        assert_eq!(out.code, 1, "{out:?}");
        let notes = note_lines(&out.stdout);
        assert!(
            notes[0].starts_with("note: left the anchor src/a.rs of the source: a live entry"),
            "{notes:?}"
        );
        assert!(
            notes[1].ends_with(" reaffirm 2026-11-22-cache-policy --anchor src/b.rs"),
            "{notes:?}"
        );
        assert_eq!(notes.len(), 2, "{notes:?}");
    }

    // mutation: read a stored anchor as `--anchor` reads one, or drop what the filing understood.
    #[tokio::test]
    async fn a_symbol_the_call_names_short_is_said_whole_and_a_stored_one_is_never_guessed() {
        let stored = super::super::door::worktree_testkit::decision("Stored")
            .replace("src/a.rs sha256", "src/c.rs#helper sha256");
        let s = anchored_session(&[
            ("docs/boxes/k/k/2026-11-01-stored.md", stored.as_str()),
            (
                "src/c.rs",
                "struct S;\nimpl S {\n    fn helper(&self) {}\n}\n",
            ),
        ]);
        let bug = ["--to", "bugs", "--kind", "bug"];
        // `helper` was a function of its own when the entry was anchored; now only a method has it.
        let out = promote_from_k(&s, &[&["Stored"][..], &bug[..]].concat()).await;
        assert_eq!(out.code, 0, "{out:?}");
        let key = out.stdout.lines().next().unwrap();
        let (_, targets) = anchors_in(&s.wt, &format!("docs/boxes/bugs/bugs/{key}.md"));
        assert_eq!(targets, Vec::<String>::new());
        assert!(
            out.stdout
                .contains("note: left an anchor of the source: anchor `src/c.rs#helper`"),
            "{out:?}"
        );
        let given = ["--anchor", "src/c.rs#helper"];
        let out = promote_from_k(&s, &[&["Pick a"][..], &bug[..], &given[..]].concat()).await;
        assert_eq!(out.code, 0, "{out:?}");
        let key = out.stdout.lines().next().unwrap();
        let (_, targets) = anchors_in(&s.wt, &format!("docs/boxes/bugs/bugs/{key}.md"));
        assert_eq!(targets.len(), 2, "{targets:?}");
        assert_ne!(targets[1], "src/c.rs#helper", "the whole name is written");
        assert!(
            out.stdout.contains(&format!(
                "note: anchor: src/c.rs#helper read as {}",
                targets[1]
            )),
            "{out:?}"
        );
    }

    // mutation: write an anchor on a file that this call moves away.
    #[tokio::test]
    async fn an_anchor_on_a_file_that_moves_with_the_entry_is_not_written() {
        let own = "docs/boxes/k/k/files/2026-11-01-own/data.txt";
        let source = super::super::door::worktree_testkit::decision("Own")
            .replace("src/a.rs sha256", &format!("{own} sha256"));
        let s = anchored_session(&[
            ("docs/boxes/k/k/2026-11-01-own.md", source.as_str()),
            (own, "data\n"),
        ]);
        let before = super::super::door::worktree_testkit::snapshot(&s.wt);
        let args = ["Own", "--to", "bugs", "--kind", "bug", "--anchor", own];
        let out = promote_from_k(&s, &args).await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.starts_with(&format!(
                "NOT DONE — anchor `{own}`: the file moves with the entry"
            )),
            "{out:?}"
        );
        assert_eq!(
            super::super::door::worktree_testkit::snapshot(&s.wt),
            before
        );
        let out = promote_from_k(&s, &args[..5]).await;
        assert_eq!(out.code, 0, "{out:?}");
        let key = out.stdout.lines().next().unwrap();
        let (_, targets) = anchors_in(&s.wt, &format!("docs/boxes/bugs/bugs/{key}.md"));
        assert_eq!(targets, Vec::<String>::new());
        assert_eq!(
            note_lines(&out.stdout),
            [format!(
                "note: left the anchor {own} of the source: the file moves with the entry"
            )]
        );
    }

    // mutation: stop at anchors that are not written (the target is filed, the source stays open), or
    // answer exit 0 for them; on the first filing or on the retry of a key that exists.
    #[tokio::test]
    async fn a_target_filed_without_its_anchors_is_finished_and_exits_1_with_the_command_for_them()
    {
        for collide in [false, true] {
            let r = boxes();
            r.write("docs/boxes/t/t/readme.md", BUGS_README);
            r.write("src/a.rs", "pub fn a() {}\n");
            with_files(&r, &["a.py"], &[]);
            git(r.path(), &["add", "-A"]);
            git(r.path(), &["commit", "-q", "-m", "first"]);
            // `PromoteDoor` keeps the default `set_anchors`, which refuses.
            let mut door = PromoteDoor::new(&r);
            door.collide_plain = collide;
            let args = [
                "cache", "--to", "t", "--kind", "bug", "--anchor", "src/a.rs",
            ];
            let out = run(&door, "s", &args, "", false).await;
            assert_eq!(out.code, 1, "{out:?}");
            let key = "2026-11-22-cache-policy";
            assert_eq!(out.stdout.lines().next(), Some(key), "{out:?}");
            assert!(
                out.stdout.contains(&format!(
                    "note: the entry `{key}` is filed, but its anchors are not written: anchors are \
                     written by `codescout box` only; write them with: codescout box t reaffirm {key} \
                     --anchor src/a.rs\n"
                )),
                "{out:?}"
            );
            assert!(text_of(&r, SRC).contains("\nstatus: promoted\n"));
            assert_eq!(
                text_of(&r, &format!("docs/boxes/t/t/files/{key}/a.py")),
                "a.py",
                "the files moved too"
            );
        }
    }
}
