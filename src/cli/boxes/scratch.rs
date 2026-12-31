//! `codescout box scratch <verb>`: the notes of one agent session, in a box outside git.
//!
//! The box of a session is `<resident root>/<repo>/boxes/<session id>/` ([`resident::scratch_dir`]),
//! laid out as a single-collection box of a checkout: the collection readme at
//! `docs/boxes/scratch/scratch/readme.md`, made from the built-in template `scratch` by the first
//! `add`, and one file per entry beside it. The verbs write with the pure functions of
//! `lifecycle/write.rs` and the atomic writes of `util::fs`; they run no git command, make no commit
//! and do not open the catalog. The one exception is `promote`, which files the entry in a box of the
//! checkout through that box's own `add` ([`write::add`]).
//!
//! The session is [`Session::id`]; `--session <id>` on any verb but `add` addresses the box of another
//! session (to close or promote what a finished session left).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use chrono::{DateTime, NaiveDate, Utc};
use serde_json::{json, Value};

use super::commit;
use super::liveness::Liveness;
use super::new::{commit_commands, is_at_root, ROOT_LEDGER, ROOT_LEDGER_NAME};
use super::read::{self, resolve, rows};
use super::record::Recorder;
use super::templates;
use super::{not_done, write, BoxArgs, Session};
use crate::cli::hot_view::{one_line, Outcome};
use crate::cli::text_fields::{read_source, read_text};
use crate::librarian::current_project::lookup_git_root;
use crate::librarian::identity::key::Key;
use crate::librarian::lifecycle::box_folder::box_keys;
use crate::librarian::lifecycle::collection::{
    collection_readme, load_collection_dir, LoadedCollection,
};
use crate::librarian::lifecycle::refs::enum_meant;
use crate::librarian::lifecycle::resident::{self, EXPIRED_LOG};
use crate::librarian::lifecycle::schema::{
    FieldType, StatusClass, KEY_LIFETIME, KEY_TEMPLATE, KEY_TEMPLATE_VERSION,
};
use crate::librarian::lifecycle::tree::EntryNode;
use crate::librarian::lifecycle::write::{
    change_status, new_entry, update_entry, EntryFile, NewEntry, UpdateSpec,
};
use crate::markdown::frontmatter;
use crate::util::fs::{atomic_write, write_new_utf8};

/// The name of the template and of the box and collection inside a scratch folder.
const SCRATCH: &str = "scratch";

/// The `tag` of the `call:box` usage row of every scratch call: one query on it finds them all.
pub(super) const USAGE_TAG: &str = "scratchpad";

/// The collection folder inside a scratch folder.
const COLLECTION_DIR: &str = "docs/boxes/scratch/scratch";

/// The status `promote` sets; `close` does not take it.
const PROMOTED: &str = "promoted";

/// The kind of an entry added without `--kind`.
const DEFAULT_KIND: &str = "note";

/// The file in a box folder, beside `docs/`, that holds [`resident::checkout_id`] of the checkout
/// that made the box. The box folder is shared by every repository of one folder name; the promote
/// step of the root view moves only a box whose record is its own.
const CHECKOUT_RECORD: &str = "checkout";

// cap-class: NOT_A_CAP — bounds the attempts to find a free key for one add; when every suffix is
// taken the add is refused by name, and nothing is cut short
const MAX_KEY_SUFFIX: u32 = 100;

/// The refusal of a call with no session id.
const NO_SESSION: &str = "no session id (CLAUDE_CODE_SESSION_ID, CODEX_SESSION_ID or ANTIGRAVITY_CONVERSATION_ID); a note for later sessions goes in a worklog: codescout box new worklog <box>/<collection> --title <t>";

/// The target of a kind when `promote` is given no `--to`: a bare collection name, or the role of
/// that name in `.codescout/box/roles.toml`; or an address (`question` and `ruling` go to the root
/// ledger; its template declares `question`, and takes a `ruling` as [`PROMOTE_KINDS`] says).
const PROMOTE_TARGETS: &[(&str, &str)] = &[
    ("friction", "frictions"),
    ("residual", "residuals"),
    ("question", ROOT_LEDGER),
    ("ruling", ROOT_LEDGER),
];

/// The kind an entry is filed as in a target that does not declare the kind of the entry and
/// declares this one ([`filed_kind`]): kind of the entry, kind in the target.
const PROMOTE_KINDS: &[(&str, &str)] = &[("ruling", "decision")];

/// A field the destination wants that `promote` fills when the destination declares it and the call
/// gave none: kind, field, value.
const PROMOTE_FIELDS: &[(&str, &str, &str)] = &[("friction", "severity", "med")];

/// The verbs, in the order the refusal of an unknown one names them.
const VERBS: &str = "add, list, show, edit, close, promote, handoff, end";

const USAGE: &str = concat!(
    "codescout box scratch <verb>: this session's notes, outside git; nothing is committed\n",
    "  add --title T [--kind note|todo|question|ruling|plan|friction|residual] [--anchor TARGET]... [--rel R=K]... [--text body -]\n",
    "                  an open plan is not shown to later sessions in the root view, and publishes live anchors/relations to overlay.db\n",
    "  list            the open entries (--all: every entry); also with no verb\n",
    "  show <entry> [--full]\n",
    "  edit <entry> [--old T --new T]... [--title T] [--anchor TARGET]... [--unanchor TARGET]... [--rel R=K]... [--unrel R=K]... [--text body|old|new -]  update a live entry\n",
    "  close <entry> done|dropped [WORDS|-] [--text reason -]\n",
    "  promote <entry> [--to BOX/COLL] [--kind K] [--anchor TARGET]... [--distinct-from KEY]... [--<field> V]  file it in a box of the checkout; friction, residual, question and ruling have a default target; a ruling goes as decision where the target declares that and no ruling; --<field> V goes to the destination\n",
    "  handoff --to <session> [--to-project <dir>] [--label <text>]  move the open entries, plans excepted, to that session's box\n",
    "  end             remove the box; every entry closed or promoted first\n",
    "  --session <id>  on any verb but add: the box of another session\n",
);

/// What the verbs need besides the words of the call: the checkout, where the box of a session
/// is, who writes into the checkout, and the day.
struct Place<'a> {
    /// The git root of the checkout (`promote` files there).
    root: &'a Path,
    /// The folder the call runs in: a relative `handoff --to-project` starts here.
    cwd: &'a Path,
    /// The scratch folder of a session id in the checkout given first, or why there is none.
    dir_in: &'a dyn Fn(&Path, &str) -> Result<PathBuf, String>,
    rec: &'a Recorder,
    today: NaiveDate,
}

/// Whether the call is `codescout box scratch …`.
pub(super) fn is_scratch(args: &BoxArgs) -> bool {
    !args.root_form && args.key.as_deref() == Some(SCRATCH)
}

/// Whether the call is `codescout box scratch [...] promote ...` (the one scratch verb that files
/// an entry into a repository box collection rather than only touching the outside-git scratch dir).
pub(super) fn is_promote(args: &BoxArgs) -> bool {
    if !is_scratch(args) || args.help {
        return false;
    }
    let (words, _) = words_of(args);
    if words.iter().any(|w| super::is_help_word(w)) || words.first().is_some_and(|w| w == "help") {
        return false;
    }
    let Ok((_, rest)) = take_session(&words) else {
        return false;
    };
    rest.first().is_some_and(|w| w == "promote")
}

/// The words of the call after the key (the verb first), without `--json`, and whether it asks
/// for JSON: every word after `scratch` is the binary's.
fn words_of(args: &BoxArgs) -> (Vec<String>, bool) {
    let words: Vec<String> = args.verb.iter().chain(&args.args).cloned().collect();
    read::without_json(&words, args.json)
}

/// Whether a `codescout box scratch …` call asks for JSON.
pub(super) fn wants_json(args: &BoxArgs) -> bool {
    words_of(args).1
}

/// What the scratch verb of `args` says about a stdin it left unread, in the shape of
/// [`super::unread_note`]; `None` for a verb that says nothing and for a call for help.
pub(super) fn unread_note(args: &BoxArgs) -> Option<&'static str> {
    let (words, _) = words_of(args);
    if args.help || words.iter().any(|w| super::is_help_word(w) || w == "help") {
        return None;
    }
    let (_, rest) = take_session(&words).ok()?;
    match rest.first()?.as_str() {
        "add" if super::gives_a_text(&rest) => None,
        "add" => Some(
            "stdin was not read; that is right when a loop or a script feeds it, but if it holds \
             the body of this entry, that body was not written: send it with \
             `scratch edit <entry> --text body -`",
        ),
        "edit" => Some(
            "stdin was not read; that is right when a loop or a script feeds it, but if it holds \
             a change for this entry, that change was not made: this verb takes no JSON, send a \
             new body with `--text body -`",
        ),
        // A closed scratch entry takes no more text: only the next close can give one.
        "close" => Some(
            "stdin was not read; that is right when a loop or a script feeds it, but if it holds \
             the reason for this entry, that reason was not written and a closed scratch entry \
             takes none: next time `close <entry> done|dropped -`",
        ),
        _ => None,
    }
}

/// Rule 4 of the verb slot ([`super::verb_slot`]) for `codescout box scratch`: the exact key of an
/// entry of the scratch box in the place of the verb is `show <key>`, with the note. `run` calls it
/// right after `moved`, which has no session, and before it builds the usage row, so the row
/// names `show`. A call that `moved` already read, or that is no scratch call, comes back as it
/// came; so does one whose root does not resolve.
pub(super) fn entry_key_as_show(
    args: BoxArgs,
    cwd: &Path,
    session: &Session,
) -> (BoxArgs, Option<super::natural::Reading>) {
    if !is_scratch(&args) {
        return (args, None);
    }
    let Ok(root) = super::project_root(&args, cwd) else {
        return (args, None);
    };
    entry_key_as_show_in(args, session, &|id| resident::scratch_dir(&root, id))
}

/// [`entry_key_as_show`] with the scratch folder of a session id given. The box is the one
/// `--session <id>` names, else the session's own; a verb of the box, a flag, a call that asks for
/// help, a box that does not exist or a word that is no key of its entries leave the call as it
/// came.
fn entry_key_as_show_in(
    mut args: BoxArgs,
    session: &Session,
    dir_of: &dyn Fn(&str) -> Result<PathBuf, String>,
) -> (BoxArgs, Option<super::natural::Reading>) {
    let Some(verb) = args.verb.clone() else {
        return (args, None);
    };
    if verb.starts_with('-')
        || VERBS.split(", ").any(|known| known == verb)
        || args.help
        || args.args.iter().any(|w| super::is_help_word(w))
    {
        return (args, None);
    }
    let Ok((other, _)) = take_session(&args.args) else {
        return (args, None);
    };
    let Some(dir) = other
        .or_else(|| session.id.clone())
        .and_then(|id| dir_of(&id).ok())
    else {
        return (args, None);
    };
    if !dir.join(COLLECTION_DIR).join("readme.md").is_file() {
        return (args, None);
    }
    let is_key = load_collection_dir(&dir, COLLECTION_DIR)
        .is_ok_and(|loaded| loaded.node().entries.iter().any(|e| e.key.as_str() == verb));
    if !is_key {
        return (args, None);
    }
    args.args.insert(0, verb.clone());
    args.verb = Some("show".to_string());
    let note = format!("read `{verb}` as `show {verb}`");
    (args, Some(super::natural::Reading { note, usage: None }))
}

/// Run `codescout box scratch <verb> …` from `cwd`: the box of a session lives under the resident
/// root of the checkout that holds `cwd` (`$CODESCOUT_RESIDENT_ROOT`, see [`resident`]).
pub(super) async fn run(
    args: &BoxArgs,
    cwd: &Path,
    session: &Session,
    stdin: &mut dyn Read,
) -> Outcome {
    let (words, json) = words_of(args);
    let root = match super::project_root(args, cwd) {
        Ok(root) => root,
        Err(e) => {
            return not_done(
                json,
                &format!(
                    "{}; run codescout box scratch inside a git checkout",
                    one_line(&e)
                ),
            )
        }
    };
    let dir_in = |root: &Path, id: &str| resident::scratch_dir(root, id);
    let rec = Recorder::of(session);
    let place = Place {
        root: &root,
        cwd,
        dir_in: &dir_in,
        rec: &rec,
        today: Utc::now().date_naive(),
    };
    run_in(&words, args.help, json, session, stdin, &place).await
}

/// [`run`] with the words of the call (the verb first) and the place given.
async fn run_in(
    words: &[String],
    help: bool,
    json: bool,
    session: &Session,
    stdin: &mut dyn Read,
    place: &Place<'_>,
) -> Outcome {
    if help
        || words.iter().any(|w| super::is_help_word(w))
        || words.first().is_some_and(|w| w == "help")
    {
        return usage(json);
    }
    // `--session` is taken out first, wherever it stands; then a flag in the place of the verb, or
    // no word at all, makes the verb `list`.
    let (other, words) = match take_session(words) {
        Ok(taken) => taken,
        Err(why) => return not_done(json, &why),
    };
    let (verb, rest) = match words.split_first() {
        Some((verb, rest)) if !verb.starts_with('-') => (verb.as_str(), rest),
        _ => ("list", &words[..]),
    };
    if verb == "add" && other.is_some() {
        return not_done(
            json,
            "`add` writes only the box of this session, and `--session` names another; drop --session",
        );
    }
    let own = other.is_none();
    let Some(id) = other.or_else(|| session.id.clone()) else {
        return not_done(json, NO_SESSION);
    };
    let dir = match (place.dir_in)(place.root, &id) {
        Ok(dir) => dir,
        Err(why) => return not_done(json, &why),
    };
    let scratch = Scratch {
        dir: &dir,
        id: &id,
        own,
        json,
        today: place.today,
    };
    if !VERBS.split(", ").any(|known| known == verb) {
        return not_done(
            json,
            &format!("`{verb}` is not a verb of a scratch box; the verbs are {VERBS} (codescout box scratch --help)"),
        );
    }
    if verb != "add" {
        if let Some(why) = scratch.lost_readme() {
            return not_done(json, &why);
        }
    }
    // `handoff` answers a missing box itself: there is nothing to move.
    if !matches!(verb, "add" | "handoff") && !scratch.exists() {
        return scratch.missing(verb == "list");
    }
    let done = match verb {
        "add" => scratch.add(rest, stdin, Some(place.root)),
        "list" => read::list_in(&dir, SCRATCH, rest, json, false),
        "show" => read::show_named(&dir, SCRATCH, &scratch.named(), rest, json),
        "edit" => scratch.edit(rest, stdin, Some(place.root)),
        "close" => scratch.close(rest, stdin, Some(place.root)),
        "promote" => scratch.promote(rest, place).await,
        "handoff" => scratch.handoff(rest, place),
        _ => scratch.end(Some(place.root)),
    };
    done.unwrap_or_else(|e| not_done(json, &one_line(&e)))
}

fn usage(json: bool) -> Outcome {
    let stdout = if json {
        format!("{}\n", json!({"shown": true, "help": USAGE}))
    } else {
        USAGE.to_string()
    };
    Outcome { code: 0, stdout }
}

/// `--session <id>` (or `--session=<id>`) taken out of `words`, wherever it stands; a second one
/// is refused, and so is a flag without its value.
fn take_session(words: &[String]) -> Result<(Option<String>, Vec<String>), String> {
    let mut id = None;
    let mut rest = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let word = &words[i];
        let value = if word == "--session" {
            i += 1;
            Some(
                words
                    .get(i)
                    .cloned()
                    .ok_or("`--session` needs the id of a session: --session <id>".to_string())?,
            )
        } else {
            word.strip_prefix("--session=").map(str::to_string)
        };
        match value {
            Some(value) if id.is_some() => {
                return Err(format!(
                    "`--session` is given twice ({value:?} the second time); give it once"
                ))
            }
            Some(value) => id = Some(value),
            None => rest.push(word.clone()),
        }
        i += 1;
    }
    Ok((id, rest))
}

/// The box of one session, as one call sees it.
struct Scratch<'a> {
    /// The scratch folder of the session.
    dir: &'a Path,
    id: &'a str,
    /// Whether it is the box of the session that calls.
    own: bool,
    json: bool,
    today: NaiveDate,
}

/// What a write of a scratch verb leaves in the log of an entry.
fn actor(id: &str) -> String {
    format!("codescout:{id}")
}

/// A refusal of the write functions, on one line.
fn problems_text(problems: &[crate::librarian::lifecycle::write::WriteProblem]) -> String {
    problems
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(" | ")
}

fn validate_scratch_anchor_target(raw: &str) -> Result<String, String> {
    let before_hash = raw.split(" sha256:").next().unwrap_or(raw).trim();
    crate::librarian::lifecycle::anchor::parse_target(before_hash)
        .map(|t| t.to_string())
        .map_err(|e| e.to_string())
}

fn normalize_scratch_rel_target(
    raw: &str,
    rel_name: &str,
    notes: &mut Vec<String>,
) -> Result<String, String> {
    let trimmed = raw.trim();
    let inner = trimmed
        .strip_prefix("[[")
        .and_then(|s| s.strip_suffix("]]"))
        .unwrap_or(trimmed);
    let without_label = inner.split('|').next().unwrap_or(inner).trim();
    if without_label.is_empty() || without_label.chars().any(char::is_whitespace) {
        return Err(format!(
            "relation `{rel_name}` target {raw:?} is not a valid entry key"
        ));
    }
    let bare = match without_label.rsplit_once('/') {
        Some((_, tail)) if !tail.is_empty() => {
            notes.push(format!(
                "understood `{without_label}` as `{tail}` for `{rel_name}`"
            ));
            tail
        }
        _ => without_label,
    };
    Ok(bare.to_owned())
}

fn prepare_scratch_relations(
    adds: &[(String, String)],
    removes: &[(String, String)],
    notes: &mut Vec<String>,
) -> Result<
    (
        crate::librarian::kg::hydrate::PreparedRelationEdits,
        Vec<(String, String)>,
    ),
    String,
> {
    let empty_custom = std::collections::BTreeSet::new();
    let mut prep = crate::librarian::kg::hydrate::PreparedRelationEdits::default();
    let mut removed_pairs = Vec::new();
    for (raw_rel, raw_target) in adds {
        let resolved = crate::librarian::kg::ontology::resolve_cli_relation(raw_rel, &empty_custom)
            .map_err(|valid| {
                format!(
                    "unknown relation `{raw_rel}`; valid relations: {}",
                    valid.join(", ")
                )
            })?;
        if resolved.was_alias {
            notes.push(format!(
                "understood `{}` as `{}` (**{}:**)",
                resolved.written_rel, resolved.target_rel, resolved.target_label
            ));
        }
        let bare = normalize_scratch_rel_target(raw_target, &resolved.target_rel, notes)?;
        prep.adds
            .push((resolved.target_label, format!("[[{bare}]]")));
    }
    for (raw_rel, raw_target) in removes {
        let resolved = crate::librarian::kg::ontology::resolve_cli_relation(raw_rel, &empty_custom)
            .map_err(|valid| {
                format!(
                    "unknown relation `{raw_rel}`; valid relations: {}",
                    valid.join(", ")
                )
            })?;
        if resolved.was_alias {
            notes.push(format!(
                "understood `{}` as `{}`",
                resolved.written_rel, resolved.target_rel
            ));
        }
        let bare = normalize_scratch_rel_target(raw_target, &resolved.target_rel, notes)?;
        removed_pairs.push((resolved.target_rel.clone(), bare.clone()));
        let labels = crate::librarian::kg::hydrate::candidate_removal_labels(
            &resolved.target_rel,
            &resolved.target_label,
        );
        prep.removes.push((labels, format!("[[{bare}]]")));
    }
    Ok((prep, removed_pairs))
}

fn apply_scratch_anchors_and_relations(
    body: &str,
    add_anchors: &[String],
    remove_anchors: &[String],
    rel_edits: &crate::librarian::kg::hydrate::PreparedRelationEdits,
) -> Result<String, String> {
    let mut current = if !rel_edits.adds.is_empty() || !rel_edits.removes.is_empty() {
        crate::librarian::kg::hydrate::apply_relation_edits_to_body(body, rel_edits)
            .map_err(|e| e.to_string())?
    } else {
        body.to_owned()
    };

    if !remove_anchors.is_empty() {
        let norm_removes: Vec<String> = remove_anchors
            .iter()
            .map(|rem| {
                validate_scratch_anchor_target(rem).unwrap_or_else(|_| rem.trim().to_owned())
            })
            .collect();
        let kept: Vec<&str> = current
            .lines()
            .filter(|line| {
                let Some(rest) = line.trim().strip_prefix("**Anchor:**") else {
                    return true;
                };
                let rest = rest.trim();
                let raw = rest
                    .strip_prefix('`')
                    .and_then(|s| s.strip_suffix('`'))
                    .unwrap_or(rest)
                    .trim();
                let target = validate_scratch_anchor_target(raw).unwrap_or_else(|_| raw.to_owned());
                !norm_removes.iter().any(|rem| rem == &target)
            })
            .collect();
        current = if kept.is_empty() {
            String::new()
        } else {
            format!("{}\n", kept.join("\n"))
        };
    }

    if !add_anchors.is_empty() {
        let (existing_anchors, _) = extract_scratch_anchors_and_rels(&current);
        let mut new_lines = Vec::new();
        for anc in add_anchors {
            if !existing_anchors.contains(anc) && !new_lines.contains(anc) {
                new_lines.push(anc.clone());
            }
        }
        if !new_lines.is_empty() {
            let trimmed = current.trim_end();
            let mut out = if trimmed.is_empty() {
                String::new()
            } else {
                format!("{trimmed}\n\n")
            };
            for anc in new_lines {
                let _ = writeln!(out, "**Anchor:** `{anc}`");
            }
            current = out;
        }
    }
    Ok(current)
}

/// Extract normalized `**Anchor:** \`<target>\`` items and `(canonical_rel, target_key)` relation
/// pairs from a scratch entry's Markdown body.
pub(super) fn extract_scratch_anchors_and_rels(body: &str) -> (Vec<String>, Vec<(String, String)>) {
    let mut anchors = Vec::new();
    for line in body.lines() {
        if let Some(rest) = line.trim().strip_prefix("**Anchor:**") {
            let rest = rest.trim();
            let raw = rest
                .strip_prefix('`')
                .and_then(|s| s.strip_suffix('`'))
                .unwrap_or(rest)
                .trim();
            if !raw.is_empty() {
                let norm = validate_scratch_anchor_target(raw).unwrap_or_else(|_| raw.to_owned());
                if !anchors.contains(&norm) {
                    anchors.push(norm);
                }
            }
        }
    }
    let empty_custom = std::collections::BTreeSet::new();
    let full_doc = format!("---\ntitle: t\n---\n\n{body}");
    let mut rels = Vec::new();
    for r in crate::librarian::lifecycle::relations::relations_outside_events(&full_doc) {
        let Some(res) =
            crate::librarian::kg::ontology::classify_relation_label(&r.label, &empty_custom)
        else {
            continue;
        };
        if let crate::librarian::identity::grammar::Reference::File { repo: None, key }
        | crate::librarian::identity::grammar::Reference::Entry {
            repo: None, key, ..
        } = r.reference
        {
            let pair = (res.canonical_rel, key.as_str().to_owned());
            if !rels.contains(&pair) {
                rels.push(pair);
            }
        }
    }
    (anchors, rels)
}

/// Extract `(target_rel, full_target)` pairs (preserving direction such as `blocks` vs
/// `depends_on` and `:TOKEN` suffixes such as `K:T-1`) from a scratch entry's Markdown body,
/// for `--unrel` matching and dropped-link notes.
fn extract_scratch_written_rels(body: &str) -> Vec<(String, String)> {
    let empty_custom = std::collections::BTreeSet::new();
    let full_doc = format!("---\ntitle: t\n---\n\n{body}");
    let mut rels = Vec::new();
    for r in crate::librarian::lifecycle::relations::relations_outside_events(&full_doc) {
        let Some(res) =
            crate::librarian::kg::ontology::classify_relation_label(&r.label, &empty_custom)
        else {
            continue;
        };
        let target = match r.reference {
            crate::librarian::identity::grammar::Reference::File { repo: None, key } => {
                key.as_str().to_owned()
            }
            crate::librarian::identity::grammar::Reference::Entry {
                repo: None,
                key,
                token,
            } => format!("{}:{token}", key.as_str()),
            _ => continue,
        };
        let pair = (res.target_rel, target);
        if !rels.contains(&pair) {
            rels.push(pair);
        }
    }
    rels
}

/// The box and collection `promote` files an entry of `kind` in. With `to`, a name with no `/` that a
/// role of `.codescout/box/roles.toml` has becomes the role's address and anything else stays as
/// given. With no `to`, the bare name of the kind in [`PROMOTE_TARGETS`], through the same role lookup.
/// As in `roles::apply`, a live box of that name wins over its role.
fn target_of(root: &Path, kind: &str, to: Option<&str>) -> Result<String, String> {
    let named = match to {
        Some(to) if to.contains('/') => return Ok(to.to_string()),
        Some(to) => to,
        None => PROMOTE_TARGETS
            .iter()
            .find(|(k, _)| *k == kind)
            .map(|(_, name)| *name)
            .ok_or_else(|| {
                let kinds: Vec<&str> = PROMOTE_TARGETS.iter().map(|(k, _)| *k).collect();
                format!(
                    "`{kind}` has no default target; give --to <box>/<collection>; kinds with one: {}",
                    kinds.join(", ")
                )
            })?,
    };
    let live = box_keys(root).iter().any(|k| k.as_str() == named);
    Ok(super::roles::load(root)
        .remove(named)
        .filter(|_| !live)
        .unwrap_or_else(|| named.to_string()))
}

/// The words of [`no_target_text`] for an entry of the caller's own box.
const PROMOTE_IT: &str = "promote it with";

/// The words of [`no_target_text`] and [`step_lines`] for the entries of the gone sessions.
const PROMOTE_THERE: &str = "codescout box scratch --session <id> promote <entry>";

/// Why the checkout `root` has no default target for `kind`, in one line: `Some` only for a kind
/// of [`PROMOTE_TARGETS`] whose target ([`target_of`] with no `--to`) names no collection that loads.
/// It says what to do: make the root ledger, promote with `--to`, by the words `promote`, or set the
/// role.
fn no_target_text(root: &Path, kind: &str, promote: &str) -> Option<String> {
    let (_, role) = PROMOTE_TARGETS.iter().find(|(k, _)| *k == kind)?;
    let found = target_of(root, kind, None)
        .ok()
        .and_then(|to| target_collections(root, &to));
    found.is_none().then(|| {
        if role.contains('/') {
            // The one address of [`PROMOTE_TARGETS`] is the root ledger.
            format!("no target for {kind} here: {role} is missing; make it with: codescout box new {ROOT_LEDGER_NAME} --title Runtime, or {promote} --to <box>/<collection>")
        } else {
            format!(
                "no target for {kind} here: {promote} --to <box>/<collection>, or set [roles] {role} = \"<box>/<collection>\" in .codescout/box/roles.toml"
            )
        }
    })
}

/// Whether a declared field of type `ty` takes `value`: a free scalar or list does, an enum when it
/// lists the value or `add` reads the value as one it lists (`med` as `medium`); any other type is
/// left to the caller to name.
fn accepts(ty: &FieldType, value: &str) -> bool {
    match ty {
        FieldType::Scalar | FieldType::List => true,
        FieldType::Enum(values) => {
            values.iter().any(|v| v == value) || enum_meant(values, value).is_some()
        }
        _ => false,
    }
}

/// The value after the flag at `args[i]`, or why there is none.
fn value_of(args: &[String], i: usize) -> Result<String, String> {
    args.get(i + 1)
        .cloned()
        .ok_or_else(|| format!("`{}` needs a value", args[i]))
}

/// The `--text` at `args[i]` for the one field `field`, read as every box verb reads it
/// ([`write::text_arg_for`]): the text it reads and how many arguments it took.
fn text_of(
    args: &[String],
    i: usize,
    field: &'static str,
    notes: &mut Vec<String>,
    stdin: &mut dyn Read,
) -> Result<(String, usize), String> {
    let (arg, used) = write::text_arg_for(args, i, Some(field), notes)?;
    if arg.field != field {
        return Err(format!(
            "this verb takes `--text {field} <source>`, not the field {:?}; give --text {field} -",
            arg.field
        ));
    }
    Ok((read_text(&arg, stdin)?, used))
}

impl Scratch<'_> {
    fn overlay_ctx(&self) -> crate::librarian::kg::overlay::OverlayContext {
        let derived_resident = self
            .dir
            .parent()
            .filter(|p| p.file_name() == Some(std::ffi::OsStr::new("boxes")))
            .and_then(Path::parent)
            .and_then(Path::parent)
            .map(Path::to_path_buf);
        let mut ctx = crate::librarian::kg::overlay::OverlayContext::from_session_and_home(
            Some(self.id.to_owned()),
            crate::platform::home_dir(),
        );
        if derived_resident.is_some() {
            ctx.resident_root = derived_resident;
        }
        ctx
    }

    /// The box as a command names it after `codescout box `: `scratch`, and `--session <id>` when it is
    /// another session's, so every next step a verb prints acts on the box the call ran on.
    fn named(&self) -> String {
        if self.own {
            SCRATCH.to_string()
        } else {
            format!("{SCRATCH} --session {}", self.id)
        }
    }

    fn readme(&self) -> PathBuf {
        self.dir.join(COLLECTION_DIR).join("readme.md")
    }

    fn exists(&self) -> bool {
        self.readme().is_file()
    }

    /// The refusal of a box whose folder cannot be read, or that lost its readme and still holds
    /// entry files, with the step that brings it back: every verb but `add` needs the readme, and an answer that says "no scratch
    /// box" would read as "no open work". `None` for a box with a readme and for one that is not
    /// there.
    fn lost_readme(&self) -> Option<String> {
        if self.exists() {
            return None;
        }
        let listed = match std::fs::read_dir(self.dir.join(COLLECTION_DIR)) {
            Ok(listed) => listed,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
            Err(e) => {
                return Some(format!(
                    "the scratch box of session {} is there and cannot be read: {e} ({})",
                    self.id,
                    self.dir.join(COLLECTION_DIR).display()
                ))
            }
        };
        let entries = listed
            .flatten()
            .filter(|e| {
                e.file_name()
                    .to_str()
                    .is_some_and(|n| n.to_ascii_lowercase().ends_with(".md"))
            })
            .count();
        if entries == 0 {
            return None;
        }
        let files = if entries == 1 { "file" } else { "files" };
        let next = if self.own {
            "codescout box scratch add --title <t> writes the readme again, and the entries are back"
        } else {
            "the next `codescout box scratch add` of that session writes it again"
        };
        Some(format!(
            "the scratch box of session {} holds {entries} entry {files} and no readme.md, so its \
             entries cannot be read; {next}",
            self.id
        ))
    }

    /// The answer for a verb on a session that has no box: `list` is an empty list naming the
    /// scope checked; anything else is refused with the next step.
    fn missing(&self, list: bool) -> Outcome {
        let add = "codescout box scratch add --title <t>";
        if list {
            if self.own {
                let stdout = if self.json {
                    format!(
                        "{}\n",
                        json!({"shown": true, "key": SCRATCH, "entries": []})
                    )
                } else {
                    format!("no scratch box for this session yet; {add} makes it\n")
                };
                return Outcome { code: 0, stdout };
            }
            let boxes = self.dir.parent().unwrap_or(self.dir);
            let stdout = if self.json {
                format!(
                    "{}\n",
                    json!({
                        "shown": true,
                        "key": SCRATCH,
                        "session": self.id,
                        "entries": [],
                        "note": format!("session {} has no scratch box (checked {})", self.id, boxes.display())
                    })
                )
            } else {
                format!(
                    "no scratch box for session {} (checked {})\n",
                    self.id,
                    boxes.display()
                )
            };
            return Outcome { code: 0, stdout };
        }
        let reason = if self.own {
            format!("this session has no scratch box yet; {add} makes it")
        } else {
            let boxes = self.dir.parent().unwrap_or(self.dir);
            format!(
                "session {} has no scratch box; the sessions that have one are the folders of {}",
                self.id,
                boxes.display()
            )
        };
        not_done(self.json, &reason)
    }

    fn load(&self) -> Result<LoadedCollection, anyhow::Error> {
        Ok(load_collection_dir(self.dir, COLLECTION_DIR)?)
    }

    /// Make the box from the template `scratch` when it has no readme; whether this call made it.
    /// A readme another call wrote first is kept. With `root` (the checkout the box belongs to), the
    /// repository it belongs to is recorded in [`CHECKOUT_RECORD`] after the readme: the folder is
    /// shared by every repository of that folder name, and the promote step of the root view moves
    /// only the boxes of its own.
    fn ensure(&self, root: Option<&Path>) -> Result<bool, String> {
        let readme = self.readme();
        if readme.is_file() {
            return Ok(false);
        }
        let template = templates::builtin()
            .into_iter()
            .find(|t| t.name == SCRATCH)
            .ok_or("the binary has no built-in template scratch; reinstall codescout")?;
        let title = Session::short_label(self.id);
        let mut extra = template.extra.clone();
        extra.insert(KEY_LIFETIME.into(), json!(template.lifetime.name()));
        extra.insert(KEY_TEMPLATE.into(), json!(template.name));
        extra.insert(KEY_TEMPLATE_VERSION.into(), json!(template.version));
        let body = template.body.replace("{title}", &title);
        let text = collection_readme(&title, &extra, &body).map_err(|errs| {
            errs.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(" | ")
        })?;
        match write_new_utf8(&readme, &text) {
            Ok(()) => {
                // A box with no record is never promoted; it expires as before.
                if let Some(id) = root.and_then(|r| resident::checkout_id(r).ok()) {
                    let _ = atomic_write(&self.dir.join(CHECKOUT_RECORD), &format!("{id}\n"));
                }
                Ok(true)
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::AlreadyExists
                    && readme.symlink_metadata().is_ok() =>
            {
                Ok(false)
            }
            Err(e) => Err(format!(
                "cannot write {}: {e}; make the folder writable",
                readme.display()
            )),
        }
    }

    /// `add --title T [--kind K] [--text body SOURCE]`: one entry, under the first free key. `root` is
    /// the checkout of the call: the box records it when this add makes the box ([`Scratch::ensure`]),
    /// and a kind of [`PROMOTE_TARGETS`] is answered with a line when that checkout has no target for it.
    fn add(
        &self,
        args: &[String],
        stdin: &mut dyn Read,
        root: Option<&Path>,
    ) -> Result<Outcome, anyhow::Error> {
        let (mut title, mut kind, mut body) = (None, None, None);
        let mut anchors: Vec<String> = Vec::new();
        let mut rel_adds: Vec<(String, String)> = Vec::new();
        let mut notes = Vec::new();
        let mut i = 0;
        let parsed: Result<(), String> = (|| {
            while i < args.len() {
                if let Some((_is_remove, raw_rel, raw_target, used)) =
                    crate::librarian::kg::hydrate::parse_rel_cli_arg(args, i, false)?
                {
                    rel_adds.push((raw_rel, raw_target));
                    i += used;
                    continue;
                }
                match args[i].as_str() {
                    "--title" => {
                        title = Some(value_of(args, i)?);
                        i += 2;
                    }
                    "--kind" => {
                        kind = Some(value_of(args, i)?);
                        i += 2;
                    }
                    "--anchor" => {
                        let raw = value_of(args, i)?;
                        let norm = validate_scratch_anchor_target(&raw)?;
                        if !anchors.contains(&norm) {
                            anchors.push(norm);
                        }
                        i += 2;
                    }
                    arg if arg.starts_with("--anchor=") => {
                        let raw = arg.strip_prefix("--anchor=").unwrap_or_default();
                        if raw.trim().is_empty() {
                            return Err("`--anchor` needs a value".to_owned());
                        }
                        let norm = validate_scratch_anchor_target(raw)?;
                        if !anchors.contains(&norm) {
                            anchors.push(norm);
                        }
                        i += 1;
                    }
                    "--text" => {
                        let (text, used) = text_of(args, i, "body", &mut notes, stdin)?;
                        body = Some(text);
                        i += used;
                    }
                    "--body" => {
                        let source = value_of(args, i)?;
                        notes.push("read `--body` as `--text`".to_string());
                        let as_text = ["--text".to_string(), source];
                        let (text, _) = text_of(&as_text, 0, "body", &mut notes, stdin)?;
                        body = Some(text);
                        i += 2;
                    }
                    word if title.is_none() && !word.starts_with('-') => {
                        notes.push(format!("read {word:?} as the title"));
                        title = Some(word.to_string());
                        i += 1;
                    }
                    word if write::revisit_flag(word).is_some() => {
                        let (key, inline) =
                            write::revisit_flag(word).expect("matched by the guard");
                        let (date, used) = match (inline, args.get(i + 1)) {
                            (Some(date), _) => (Some(date), 1),
                            (None, Some(next)) if !next.starts_with("--") => {
                                (Some(next.as_str()), 2)
                            }
                            _ => (None, 1),
                        };
                        match date.filter(|d| !d.trim().is_empty()) {
                            Some(date) => notes.push(format!(
                                "ignored `--{key} {}`: a scratch entry has no revisit and expires {SCRATCH_TTL_DAYS} days after the session stops; to keep it, file the entry in a box: `codescout box <box> add --status <blocked or deferred status> --{key} {}`",
                                read::clipped(date),
                                read::clipped(date)
                            )),
                            None => notes.push(write::no_value_note(&format!("--{key}"))),
                        }
                        i += used;
                    }
                    word => {
                        notes.push(format!(
                            "ignored {word:?}: add takes --title, --kind, --anchor, --rel and --text body"
                        ));
                        i += 1;
                    }
                }
            }
            Ok(())
        })();
        if let Err(why) = parsed {
            return Ok(not_done(self.json, &why));
        }
        let Some(title) = title.filter(|t| !t.trim().is_empty()) else {
            return Ok(not_done(
                self.json,
                "add needs a title; codescout box scratch add --title <t>",
            ));
        };
        let (rel_edits, _) = match prepare_scratch_relations(&rel_adds, &[], &mut notes) {
            Ok(prep) => prep,
            Err(why) => return Ok(not_done(self.json, &why)),
        };
        if !anchors.is_empty() || !rel_edits.adds.is_empty() {
            let base = body.as_deref().unwrap_or("");
            match apply_scratch_anchors_and_relations(base, &anchors, &[], &rel_edits) {
                Ok(spliced) => body = Some(spliced),
                Err(why) => return Ok(not_done(self.json, &why)),
            }
        }
        let made = match self.ensure(root) {
            Ok(made) => made,
            Err(why) => return Ok(not_done(self.json, &why)),
        };
        let loaded = self.load()?;
        let schema = loaded.schema();
        let kind = kind.unwrap_or_else(|| DEFAULT_KIND.to_string());
        if !schema.entry_kinds.contains(&kind) {
            return Ok(not_done(
                self.json,
                &format!(
                    "{kind:?} is not a kind of a scratch box; give --kind {}",
                    schema.entry_kinds.join(", --kind ")
                ),
            ));
        }
        let entry = new_entry(
            schema,
            &loaded.dir,
            loaded.template.as_deref(),
            &NewEntry {
                entry_kind: &kind,
                title: &title,
                status: None,
                tags: Vec::new(),
                valid: None,
                revisit_by: None,
                revisit_when: None,
                fields: Default::default(),
                body: body.as_deref(),
            },
            self.today,
            &actor(self.id),
        );
        let entry = match entry {
            Ok(entry) => entry,
            Err(problems) => return Ok(not_done(self.json, &problems_text(&problems))),
        };
        let (key, path) = match self.write_free(&loaded.dir, &entry) {
            Ok(written) => written,
            Err(why) => return Ok(not_done(self.json, &why)),
        };
        if kind == PLAN_KIND {
            if let Some(checkout) = root {
                let written_body = frontmatter::parse(&entry.text)
                    .map(|(_, b)| b)
                    .unwrap_or("");
                let (plan_anchors, plan_rels) = extract_scratch_anchors_and_rels(written_body);
                let _ = crate::librarian::kg::overlay::upsert_plan(
                    checkout,
                    self.id,
                    key.as_str(),
                    &title,
                    &plan_anchors,
                    &plan_rels,
                    &self.overlay_ctx(),
                );
            }
        }
        if made {
            notes.push(format!(
                "made the scratch box of session {} in {}",
                self.id,
                self.dir.display()
            ));
        }
        if let Some(line) = root.and_then(|r| no_target_text(r, &kind, PROMOTE_IT)) {
            notes.push(line);
        }
        let stdout = if self.json {
            format!(
                "{}\n",
                json!({"done": true, "key": key.as_str(), "path": path.display().to_string()})
            )
        } else {
            format!("{key}\n")
        };
        Ok(read::with_notes(
            Outcome { code: 0, stdout },
            &notes,
            self.json,
        ))
    }

    /// Write `entry` under its key, or, when a file holds that key, under the key with the first
    /// free suffix `-2`, `-3`, …: two writers of one session never replace each other's entry.
    fn write_free(
        &self,
        collection_dir: &str,
        entry: &EntryFile,
    ) -> Result<(Key, PathBuf), String> {
        let mut key = entry.key.clone();
        for suffix in 2..=MAX_KEY_SUFFIX + 1 {
            let path = self.dir.join(collection_dir).join(format!("{key}.md"));
            match write_new_utf8(&path, &entry.text) {
                Ok(()) => return Ok((key, path)),
                Err(e)
                    if e.kind() == std::io::ErrorKind::AlreadyExists
                        && path.symlink_metadata().is_ok() =>
                {
                    key = Key::parse(&format!("{}-{suffix}", entry.key)).map_err(|e| {
                        format!("no free key after {}: {e}; give another title", entry.key)
                    })?;
                }
                Err(e) => {
                    return Err(format!(
                        "cannot write {}: {e}; make the folder writable",
                        path.display()
                    ))
                }
            }
        }
        Err(format!(
            "the key {} and its {MAX_KEY_SUFFIX} suffixes are taken; give another title",
            entry.key
        ))
    }

    /// The entry `wanted` names, with its file and the text of the file.
    fn entry(&self, loaded: &LoadedCollection, wanted: &str) -> Result<Found, String> {
        let all = rows(loaded);
        let row = resolve(&all, wanted, &self.named())?;
        let path = self.dir.join(&row.node.rel_path);
        let text = std::fs::read_to_string(&path)
            .map_err(|e| format!("cannot read {}: {e}; check the file", path.display()))?;
        Ok(Found {
            key: row.node.key.to_string(),
            status: row.node.meta.status.clone(),
            live: row.live,
            title: row.node.meta.title.clone(),
            kind: row.node.meta.entry_kind.clone(),
            path,
            text,
        })
    }

    /// `text` moved to `status`, with `closed` as its `## Closed` section when given.
    fn closed_text(
        &self,
        loaded: &LoadedCollection,
        text: &str,
        status: &str,
        closed: Option<&str>,
    ) -> Result<String, String> {
        let moved = change_status(
            text,
            loaded.schema(),
            status,
            None,
            self.today,
            &actor(self.id),
        )
        .map_err(|problems| problems_text(&problems))?;
        Ok(match closed.map(str::trim).filter(|c| !c.is_empty()) {
            Some(closed) => format!("{}\n\n## Closed\n\n{closed}\n", moved.trim_end()),
            None => moved,
        })
    }

    /// `edit <entry> [--old T --new T]... [--title T] [--anchor TARGET]... [--unanchor TARGET]... [--rel R=K]... [--unrel R=K]... [--text body|old|new SOURCE]`.
    fn edit(
        &self,
        args: &[String],
        stdin: &mut dyn Read,
        root: Option<&Path>,
    ) -> Result<Outcome, anyhow::Error> {
        let mut wanted: Option<String> = None;
        let mut title: Option<String> = None;
        let mut body: Option<String> = None;
        let mut olds: Vec<String> = Vec::new();
        let mut news: Vec<String> = Vec::new();
        let mut anchor_adds: Vec<String> = Vec::new();
        let mut anchor_removes: Vec<String> = Vec::new();
        let mut rel_adds: Vec<(String, String)> = Vec::new();
        let mut rel_removes: Vec<(String, String)> = Vec::new();
        let mut notes: Vec<String> = Vec::new();
        let mut i = 0;
        while i < args.len() {
            match crate::librarian::kg::hydrate::parse_rel_cli_arg(args, i, true) {
                Ok(Some((is_remove, raw_rel, raw_target, used))) => {
                    if is_remove {
                        rel_removes.push((raw_rel, raw_target));
                    } else {
                        rel_adds.push((raw_rel, raw_target));
                    }
                    i += used;
                    continue;
                }
                Ok(None) => {}
                Err(why) => return Ok(not_done(self.json, &why)),
            }
            let arg = args[i].as_str();
            let (name, inline) = match arg.split_once('=') {
                Some((name, value)) if name.starts_with("--") => (name, Some(value)),
                _ => (arg, None),
            };
            match name {
                "--anchor" | "--unanchor" => {
                    let value = match inline {
                        Some(v) if !v.trim().is_empty() => v.to_string(),
                        Some(_) => {
                            return Ok(not_done(self.json, &format!("`{name}` needs a value")))
                        }
                        None => match args.get(i + 1) {
                            Some(v) if !v.starts_with("--") && !v.trim().is_empty() => v.clone(),
                            _ => {
                                return Ok(not_done(self.json, &format!("`{name}` needs a value")))
                            }
                        },
                    };
                    let norm = match validate_scratch_anchor_target(&value) {
                        Ok(t) => t,
                        Err(why) => return Ok(not_done(self.json, &why)),
                    };
                    i += if inline.is_some() { 1 } else { 2 };
                    if name == "--anchor" {
                        if !anchor_adds.contains(&norm) {
                            anchor_adds.push(norm);
                        }
                    } else if !anchor_removes.contains(&norm) {
                        anchor_removes.push(norm);
                    }
                }
                "--old" | "--new" | "--title" => {
                    let value = match inline {
                        Some(v) => v.to_string(),
                        None => match args.get(i + 1) {
                            Some(v) => v.clone(),
                            None => {
                                return Ok(not_done(self.json, &format!("`{name}` needs a value")));
                            }
                        },
                    };
                    i += if inline.is_some() { 1 } else { 2 };
                    match name {
                        "--old" => olds.push(value),
                        "--new" => news.push(value),
                        _ => write::take_last(&mut title, "--title", &value, &mut notes),
                    }
                }
                // No single text field (`body`, `old`, `new`), matching core `edit`: refuses
                // `--text reason|text <src>` and lone `--text -` instead of overwriting `body`.
                "--text" => match write::text_arg_for(args, i, None, &mut notes) {
                    Ok((text_arg, used)) => {
                        let content = match read_text(&text_arg, stdin) {
                            Ok(c) => c,
                            Err(why) => return Ok(not_done(self.json, &why)),
                        };
                        match text_arg.field.as_str() {
                            "body" => body = Some(content),
                            "old" => olds.push(content),
                            "new" => news.push(content),
                            other => {
                                return Ok(not_done(
                                    self.json,
                                    &format!(
                                        "`{other}` is not a field of `scratch edit`; give --text body, --text old, or --text new"
                                    ),
                                ));
                            }
                        }
                        i += used;
                    }
                    Err(why) => return Ok(not_done(self.json, &why)),
                },
                flag if flag.starts_with("--") => {
                    return Ok(not_done(
                        self.json,
                        &format!(
                            "`{flag}` is not a flag of `scratch edit`; edit takes --old, --new, --title, --anchor, --unanchor, --rel, --unrel, and --text body|old|new"
                        ),
                    ));
                }
                // Never ignored: the caller sent something on stdin that no other word names.
                "-" => {
                    return Ok(not_done(
                        self.json,
                        "a lone `-` is not read by `scratch edit`; to replace the body with stdin, give `--text body -`",
                    ));
                }
                _ if wanted.is_none() => {
                    wanted = Some(arg.to_string());
                    i += 1;
                }
                word => {
                    notes.push(format!(
                        "ignored {word:?}: edit takes one entry, --old/--new, --title, --anchor/--unanchor, --rel/--unrel, or --text body"
                    ));
                    i += 1;
                }
            }
        }
        let Some(wanted) = wanted else {
            return Ok(not_done(
                self.json,
                &format!(
                    "edit needs an entry; codescout box {} edit <entry> [--old T --new T]... [--title T] [--anchor TARGET]... [--unanchor TARGET]... [--rel R=K]... [--unrel R=K]... [--text body -]",
                    self.named()
                ),
            ));
        };
        if olds.len() != news.len() {
            return Ok(not_done(
                self.json,
                &format!(
                    "`--old` was given {} times and `--new` {}; they come in pairs, `--old T --new T` each",
                    olds.len(),
                    news.len()
                ),
            ));
        }
        let has_pairs = !olds.is_empty();
        if body.is_some() && has_pairs {
            return Ok(not_done(
                self.json,
                "`--text body` replaces the whole body and cannot be combined with `--old` or `--new`; give one or the other",
            ));
        }
        let has_body_change = body.is_some() || has_pairs;
        let has_graph_change = !anchor_adds.is_empty()
            || !anchor_removes.is_empty()
            || !rel_adds.is_empty()
            || !rel_removes.is_empty();
        if !has_body_change && title.is_none() && !has_graph_change {
            return Ok(not_done(
                self.json,
                "no change was given; pass --old T --new T, --text body -, --title T, --anchor TARGET, --unanchor TARGET, --rel R=K, or --unrel R=K",
            ));
        }
        let (rel_edits, removed_rel_pairs) = if has_graph_change {
            match prepare_scratch_relations(&rel_adds, &rel_removes, &mut notes) {
                Ok((prep, removed)) => (Some(prep), removed),
                Err(why) => return Ok(not_done(self.json, &why)),
            }
        } else {
            (None, Vec::new())
        };
        if let Some(t) = &title {
            if t.trim().is_empty() {
                return Ok(not_done(
                    self.json,
                    "`--title` is empty; give a non-empty title",
                ));
            }
        }
        if let Some(b) = &body {
            if b.trim().is_empty() {
                return Ok(not_done(
                    self.json,
                    "`body` is empty; give the replacement body text",
                ));
            }
        }
        let loaded = self.load()?;
        let found = match self.entry(&loaded, &wanted) {
            Ok(found) => found,
            Err(why) => return Ok(not_done(self.json, &why)),
        };
        if !found.live {
            return Ok(not_done(
                self.json,
                &format!(
                    "the entry {} is already {}; only an open entry can be edited",
                    found.key, found.status
                ),
            ));
        }
        let base_after_title = if let Some(new_title) = title.as_deref() {
            let spec = UpdateSpec {
                title: Some(new_title.trim()),
                ..Default::default()
            };
            match update_entry(
                &found.text,
                loaded.schema(),
                &spec,
                self.today,
                &actor(self.id),
            ) {
                Ok(text) => text,
                Err(problems) => return Ok(not_done(self.json, &problems_text(&problems))),
            }
        } else {
            found.text.clone()
        };
        let updated = if !has_body_change && rel_edits.is_none() {
            base_after_title
        } else {
            let (_, old_body) = match frontmatter::parse(&base_after_title) {
                Ok(parsed) => parsed,
                Err(e) => return Ok(not_done(self.json, &one_line(&e))),
            };
            let prefix = &base_after_title[..base_after_title.len() - old_body.len()];
            let (before_anchors, _) = extract_scratch_anchors_and_rels(old_body);
            let before_written_rels = extract_scratch_written_rels(old_body);
            let replaced_whole_body = body.is_some();
            let mut new_body = if let Some(replacement) = body {
                if replacement.ends_with('\n') {
                    replacement
                } else {
                    format!("{replacement}\n")
                }
            } else if has_pairs {
                let mut current = old_body.to_string();
                let pairs: Vec<(String, String)> = olds.into_iter().zip(news).collect();
                let total = pairs.len();
                for (at, (old, new)) in pairs.into_iter().enumerate() {
                    if old.is_empty() {
                        return Ok(not_done(
                            self.json,
                            "`--old` is empty; pass the text to replace, copied from the entry",
                        ));
                    }
                    let count = current.matches(&old).count();
                    match count {
                        1 => {
                            current = current.replacen(&old, &new, 1);
                        }
                        _ => {
                            let label = if total == 1 {
                                String::new()
                            } else {
                                format!("pair {} of {total}: ", at + 1)
                            };
                            let msg = if count == 0 {
                                format!("{label}`old` was not found in the entry; read it with `codescout box {} show {} --full`", self.named(), found.key)
                            } else {
                                format!("{label}`old` was found {count} times in the entry; add surrounding text until it occurs once")
                            };
                            return Ok(not_done(self.json, &msg));
                        }
                    }
                }
                if total > 1 {
                    notes.push(format!(
                        "applied {total} --old/--new pairs in order; none is written unless every one applies"
                    ));
                }
                current
            } else {
                old_body.to_string()
            };
            if let Some(ref rel_prep) = rel_edits {
                let (pre_graph_anchors, _) = extract_scratch_anchors_and_rels(&new_body);
                let pre_graph_written_rels = extract_scratch_written_rels(&new_body);
                for anc in &anchor_removes {
                    let matched = pre_graph_anchors.contains(anc)
                        || (replaced_whole_body && before_anchors.contains(anc));
                    if !matched {
                        notes.push(format!("`--unanchor {anc}` matched no anchor on the entry"));
                    }
                }
                for (rel, target) in &removed_rel_pairs {
                    let matched = pre_graph_written_rels
                        .iter()
                        .any(|(r, k)| r == rel && k == target)
                        || (replaced_whole_body
                            && before_written_rels
                                .iter()
                                .any(|(r, k)| r == rel && k == target));
                    if !matched {
                        notes.push(format!(
                            "`--unrel {rel}={target}` matched no relation on the entry"
                        ));
                    }
                }
                new_body = match apply_scratch_anchors_and_relations(
                    &new_body,
                    &anchor_adds,
                    &anchor_removes,
                    rel_prep,
                ) {
                    Ok(b) => b,
                    Err(why) => return Ok(not_done(self.json, &why)),
                };
            }
            if replaced_whole_body {
                let (after_anchors, _) = extract_scratch_anchors_and_rels(&new_body);
                let after_written_rels = extract_scratch_written_rels(&new_body);
                let mut dropped: Vec<String> = Vec::new();
                for anc in &before_anchors {
                    if !after_anchors.contains(anc) && !anchor_removes.contains(anc) {
                        dropped.push(format!("anchor `{anc}`"));
                    }
                }
                for pair in &before_written_rels {
                    if !after_written_rels.contains(pair) && !removed_rel_pairs.contains(pair) {
                        dropped.push(format!("rel {}={}", pair.0, pair.1));
                    }
                }
                if !dropped.is_empty() {
                    notes.push(format!(
                        "`--text body` replaced the body and dropped previous links: {}; pass --anchor/--rel to keep them",
                        dropped.join(", ")
                    ));
                }
            }
            format!("{prefix}{new_body}")
        };
        atomic_write(&found.path, &updated)?;
        if found.kind == PLAN_KIND {
            if let Some(checkout) = root {
                let effective_title = title
                    .as_deref()
                    .map(str::trim)
                    .unwrap_or(found.title.as_str());
                let post_body = frontmatter::parse(&updated).map(|(_, b)| b).unwrap_or("");
                let (plan_anchors, plan_rels) = extract_scratch_anchors_and_rels(post_body);
                let _ = crate::librarian::kg::overlay::upsert_plan(
                    checkout,
                    self.id,
                    &found.key,
                    effective_title,
                    &plan_anchors,
                    &plan_rels,
                    &self.overlay_ctx(),
                );
            }
        }
        let stdout = if self.json {
            format!(
                "{}\n",
                json!({"done": true, "key": found.key, "path": found.path.display().to_string()})
            )
        } else {
            format!("{}\n", found.key)
        };
        Ok(read::with_notes(
            Outcome { code: 0, stdout },
            &notes,
            self.json,
        ))
    }

    /// `close <entry> done|dropped [WORDS|-] [--text reason SOURCE]`.
    fn close(
        &self,
        args: &[String],
        stdin: &mut dyn Read,
        root: Option<&Path>,
    ) -> Result<Outcome, anyhow::Error> {
        let mut words = Vec::new();
        let mut reason = None;
        let mut notes = Vec::new();
        let mut i = 0;
        while i < args.len() {
            if args[i] == "--text" {
                match text_of(args, i, "reason", &mut notes, stdin) {
                    Ok((text, used)) => {
                        reason = Some(text);
                        i += used;
                    }
                    Err(why) => return Ok(not_done(self.json, &why)),
                }
            } else if args[i] == "--encoded" {
                i += 1;
            } else if args[i].starts_with("--") {
                // A word after the status is the reason: an unknown flag would be written as text.
                return Ok(not_done(
                    self.json,
                    &format!(
                        "`{}` is not a flag of `scratch close`; give the reason as words after the status, or `--text reason -`",
                        args[i]
                    ),
                ));
            } else {
                words.push(args[i].as_str());
                i += 1;
            }
        }
        let (Some(wanted), Some(status)) = (words.first(), words.get(1)) else {
            return Ok(not_done(
                self.json,
                &format!(
                    "close needs an entry and a status; codescout box {} close <entry> done|dropped",
                    self.named()
                ),
            ));
        };
        // The words after the status are the reason, and a lone `-` there is stdin, as in the
        // `close` of a box.
        let after = &words[2..];
        if !after.is_empty() {
            if after.len() > 1 && after.last() == Some(&"-") {
                return Ok(not_done(
                    self.json,
                    &write::words_and_dash("close <entry> <status>", "reason"),
                ));
            }
            if reason.is_some() {
                return Ok(not_done(
                    self.json,
                    "the words after the status and `--text reason` both give the reason; give the reason once",
                ));
            }
            let text = if after == ["-"] {
                notes.push("read `-` as the reason on stdin".to_string());
                match read_source("-", stdin) {
                    Ok(text) => text,
                    Err(why) => return Ok(not_done(self.json, &why)),
                }
            } else {
                notes.push("read the words after the status as the reason".to_string());
                after.join(" ")
            };
            if text.trim().is_empty() {
                return Ok(not_done(
                    self.json,
                    "the reason is empty; give the text of the reason, or leave it out",
                ));
            }
            reason = Some(text);
        }
        let loaded = self.load()?;
        if *status == PROMOTED {
            return Ok(not_done(
                self.json,
                &format!(
                    "`promoted` is set by promote; run codescout box {} promote <entry> --to <box>/<collection>",
                    self.named()
                ),
            ));
        }
        if loaded.schema().statuses.get(*status) != Some(&StatusClass::Terminal) {
            return Ok(not_done(
                self.json,
                &format!(
                    "{status:?} does not close an entry of a scratch box; give done or dropped"
                ),
            ));
        }
        let found = match self.entry(&loaded, wanted) {
            Ok(found) => found,
            Err(why) => return Ok(not_done(self.json, &why)),
        };
        if !found.live {
            return Ok(not_done(
                self.json,
                &format!(
                    "{} is {} already; nothing to close",
                    found.key, found.status
                ),
            ));
        }
        let text = match self.closed_text(&loaded, &found.text, status, reason.as_deref()) {
            Ok(text) => text,
            Err(why) => return Ok(not_done(self.json, &why)),
        };
        atomic_write(&found.path, &text)?;
        if found.kind == PLAN_KIND {
            if let Some(checkout) = root {
                let _ = crate::librarian::kg::overlay::remove_plan(
                    checkout,
                    self.id,
                    &found.key,
                    &self.overlay_ctx(),
                );
            }
        }
        let stdout = if self.json {
            format!(
                "{}\n",
                json!({"done": true, "key": found.key, "status": status})
            )
        } else {
            format!("{} {status}\n", found.key)
        };
        Ok(read::with_notes(
            Outcome { code: 0, stdout },
            &notes,
            self.json,
        ))
    }

    /// `promote <entry> [--to <box>/<collection>] [--kind K] [--anchor TARGET]...
    /// [--distinct-from KEY]... [--<field> V]...`: the entry, whole, goes to a box of the checkout
    /// through its own `add`, and only then is it `promoted` here. With no `--to`, the kind of the
    /// entry picks the target ([`target_of`]). The `**Anchor:**` lines of the entry that the target
    /// takes go with the `--anchor` flags ([`merged_anchors`](super::promote::merged_anchors)).
    async fn promote(&self, args: &[String], place: &Place<'_>) -> Result<Outcome, anyhow::Error> {
        let (mut wanted, mut to, mut kind) = (None, None, None);
        let mut flags: Vec<String> = Vec::new();
        let (mut anchors, mut distinct_from) = (Vec::new(), Vec::new());
        let mut notes = Vec::new();
        let mut i = 0;
        while i < args.len() {
            let arg = args[i].as_str();
            if write::is_anchor(&args[i]) {
                match write::anchor_arg(args, i) {
                    Ok((target, used)) => {
                        anchors.push(target);
                        i += used;
                        continue;
                    }
                    Err(why) => return Ok(not_done(self.json, &why)),
                }
            }
            match crate::librarian::kg::hydrate::parse_distinct_from_cli_arg(args, i) {
                Ok(Some((key, used))) => {
                    distinct_from.push(key);
                    i += used;
                    continue;
                }
                Ok(None) => {}
                Err(why) => return Ok(not_done(self.json, &why)),
            }
            let (name, inline) = match arg.split_once('=') {
                Some((name, value)) if name.starts_with("--") => (name, Some(value)),
                _ => (arg, None),
            };
            match name {
                "--to-file" => {
                    return Ok(not_done(
                        self.json,
                        "a scratch entry is promoted into a box of the checkout; give --to <box>/<collection>",
                    ))
                }
                "--to" | "--kind" | "--title" => {
                    let value = match inline {
                        Some(value) => value.to_string(),
                        None => match value_of(args, i) {
                            Ok(value) => value,
                            Err(why) => return Ok(not_done(self.json, &why)),
                        },
                    };
                    i += if inline.is_some() { 1 } else { 2 };
                    match name {
                        "--to" => to = Some(value),
                        "--kind" => kind = Some(value),
                        _ => notes.push(format!(
                            "ignored `--title {}`: a scratch entry keeps its title",
                            read::clipped(&value)
                        )),
                    }
                }
                "--text" => {
                    let used = match write::text_arg_for(args, i, None, &mut Vec::new()) {
                        Ok((_, used)) => used,
                        Err(why) => return Ok(not_done(self.json, &why)),
                    };
                    notes.push(format!(
                        "ignored `--text {} {}`: a scratch entry is promoted whole",
                        read::clipped(&args[i + 1]),
                        read::clipped(&args[i + 2])
                    ));
                    i += used;
                }
                _ if wanted.is_none() && !arg.starts_with('-') => {
                    wanted = Some(arg.to_string());
                    i += 1;
                }
                _ if arg.starts_with("--") && arg.len() > 2 => {
                    // A field of the destination, checked against it once the target is known.
                    flags.push(arg.to_string());
                    i += 1;
                    if inline.is_none() && args.get(i).is_some_and(|word| !word.starts_with("--")) {
                        flags.push(args[i].clone());
                        i += 1;
                    }
                }
                _ => {
                    notes.push(format!(
                        "ignored {arg:?}: promote takes an entry, --to, --kind, --anchor, --distinct-from and the fields of the destination"
                    ));
                    i += 1;
                }
            }
        }
        let Some(wanted) = wanted else {
            return Ok(not_done(
                self.json,
                &format!(
                    "promote needs an entry; codescout box {} promote <entry> [--to <box>/<collection>]",
                    self.named()
                ),
            ));
        };
        let loaded = self.load()?;
        let found = match self.entry(&loaded, &wanted) {
            Ok(found) => found,
            Err(why) => return Ok(not_done(self.json, &why)),
        };
        if !found.live {
            return Ok(not_done(
                self.json,
                &format!(
                    "{} is {} already; only an open entry is promoted",
                    found.key, found.status
                ),
            ));
        }
        if to.is_none() {
            if let Some(why) = no_target_text(place.root, &found.kind, PROMOTE_IT) {
                return Ok(not_done(self.json, &why));
            }
        }
        let to = match target_of(place.root, &found.kind, to.as_deref()) {
            Ok(to) => to,
            Err(why) => return Ok(not_done(self.json, &why)),
        };
        let mut fields = match self.fields_of(&flags, &to, place.root, &mut notes) {
            Ok(fields) => fields,
            Err(refused) => return Ok(refused),
        };
        let given = kind.as_deref();
        let targets = target_collections(place.root, &to).unwrap_or_default();
        let kind = match given {
            Some(kind) => kind,
            None => {
                let kind = filed_kind(&targets, &found.kind);
                if kind != found.kind {
                    notes.push(format!(
                        "filed as `{kind}`: {to} does not declare `{}`",
                        found.kind
                    ));
                }
                kind
            }
        };
        // Where the kind takes no anchors, the `**Anchor:**` lines stay in the body, as they were.
        let takes = |c: &LoadedCollection| {
            let schema = c.schema();
            schema.entry_kinds.iter().any(|k| k == kind) && schema.anchored().contains(&kind)
        };
        let mut held = Vec::new();
        if targets.iter().any(takes) {
            let body = frontmatter::parse(&found.text).map(|(_, body)| body);
            let (lines, _) = extract_scratch_anchors_and_rels(body.unwrap_or_default());
            held.extend(lines.into_iter().map(|target| (target, None)));
        }
        let mut merged = super::promote::merged_anchors(place.root, &held, &anchors, &mut notes);
        fields.extend(
            distinct_from
                .into_iter()
                .map(|key| ("distinct-from".to_string(), key)),
        );
        let out = loop {
            let flags = merged.all.iter().map(|a| ("anchor".to_string(), a.clone()));
            let with: Vec<_> = fields.iter().cloned().chain(flags).collect();
            let out = self
                .promote_entry(&found, &to, kind, &with, place, Mover::Agent)
                .await?;
            let Some((why, holders)) = held_anchor(&out, self.json) else {
                break out;
            };
            // Only an anchor of the call stops the promotion; one of the entry is left behind. When
            // no anchor of the holders is known here, all are left.
            let known = anchors_held_by(place.root, &holders, &self.overlay_ctx());
            if merged.leave_known(&known, &why) {
                continue;
            }
            let hint = format!(
                "to file it beside that entry, repeat the `promote` with `--distinct-from {}`",
                holders.join(" --distinct-from ")
            );
            return Ok(with_hint(not_done(self.json, &why), &hint, self.json));
        };
        let unanchored = filed_without_anchors(&out.stdout, self.json);
        let failed = unanchored.as_ref().map(|_| "the anchors are not written");
        let key = unanchored.as_deref().unwrap_or_default();
        notes.extend(merged.notes(&to, key, failed));
        // A refusal carries no notes, as the target's own refusal never did; a target that does not
        // take the kind adds the call that files it.
        Ok(if out.code == 2 {
            match kind_hint(place.root, &found, &to, given) {
                Some(hint) => with_hint(out, &hint, self.json),
                None => out,
            }
        } else {
            read::with_notes(out, &notes, self.json)
        })
    }

    /// The `--<field> V` flags of the call as the fields of the destination `to`: those it declares,
    /// read as `add` reads them. A flag it does not declare is refused as core `promote` refuses it, and
    /// a destination that does not exist is refused in `add`'s words. A flag with no value is dropped
    /// with a note.
    fn fields_of(
        &self,
        flags: &[String],
        to: &str,
        root: &Path,
        notes: &mut Vec<String>,
    ) -> Result<Vec<(String, String)>, Outcome> {
        let mut fields = Vec::new();
        if flags.is_empty() {
            return Ok(fields);
        }
        let aimed = super::names::aim(root, to);
        if let super::names::Aim::Collection(target) = &aimed {
            if let Some(r) = write::unknown_box(root, target) {
                return Err(write::refused(self.json, &r));
            }
        }
        let declared = write::declared_fields(root, &aimed);
        let mut i = 0;
        while let Some(flag) = flags.get(i) {
            let next = flags.get(i + 1).map(String::as_str);
            let Some((name, _ty, word, used, via_field_flag)) =
                write::parse_field_flag(flag, next, &declared)
            else {
                return Err(not_done(
                    self.json,
                    &format!(
                        "`{flag}` is not a flag of `promote` or a field declared by the target collection"
                    ),
                ));
            };
            match word {
                Some(value) => {
                    fields.push((name.to_string(), value.to_string()));
                    if via_field_flag {
                        notes.push(write::field_repair_note(name, value));
                    }
                }
                None => notes.push(write::no_value_note(&format!("--{name}"))),
            }
            i += used;
        }
        Ok(fields)
    }

    /// File `found`, whole, in `to` through its own `add` with the fields of the destination
    /// (`fields`, which also holds each `anchor` and `distinct-from` of the call, and the defaults of [`PROMOTE_FIELDS`] for a declared field the call did not
    /// give). `kind` is its kind in `to`: the `--kind` of the call, or [`filed_kind`]. The
    /// `**Promoted from:**` line names the root view that moved it, when `mover` is one. Returns
    /// the outcome of `write::add` and the commit step's failure reason (empty when none failed).
    async fn file_in_target(
        &self,
        found: &Found,
        to: &str,
        kind: &str,
        fields: &[(String, String)],
        place: &Place<'_>,
        mover: Mover<'_>,
    ) -> Result<(Outcome, String), anyhow::Error> {
        let body = frontmatter::parse(&found.text)
            .map(|(_, body)| body.trim().to_string())
            .unwrap_or_default();
        let from = format!("{}{}", promoted_from(self.id, &found.key), mover.said());
        let body = if body.is_empty() {
            format!("{from}\n")
        } else {
            format!("{body}\n\n{from}\n")
        };
        let mut add_args: Vec<String> = [
            "--title",
            &found.title,
            "--kind",
            kind,
            "--text",
            "body",
            "-",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        for (name, value) in fields {
            add_args.push(format!("--{name}"));
            add_args.push(value.clone());
        }
        let declared = write::declared_fields(place.root, &super::names::aim(place.root, to));
        for (for_kind, field, value) in PROMOTE_FIELDS {
            let fits = declared
                .iter()
                .find(|(d, _)| d.eq_ignore_ascii_case(field))
                .is_some_and(|(_, ty)| accepts(ty, value));
            let given = fields.iter().any(|(n, _)| n.eq_ignore_ascii_case(field));
            if *for_kind == kind && fits && !given {
                add_args.push(format!("--{field}"));
                add_args.push((*value).to_string());
            }
        }
        let mut reason = String::new();
        let filed = write::add(
            place.root,
            to,
            &add_args,
            self.json,
            &mut body.as_bytes(),
            &mut reason,
            place.rec,
        )
        .await?;
        Ok((filed, reason))
    }

    /// The entry `found`, whole, filed in `to` through its own `add` with the fields of the
    /// destination (`fields`, and the defaults of [`PROMOTE_FIELDS`] for a declared field the call
    /// did not give), and only then `promoted` here. `kind` is its kind in `to`: the `--kind` of the
    /// call, or [`filed_kind`]. The `**Promoted from:**` line names the root view that moved it, when
    /// `mover` is one.
    async fn promote_entry(
        &self,
        found: &Found,
        to: &str,
        kind: &str,
        fields: &[(String, String)],
        place: &Place<'_>,
        mover: Mover<'_>,
    ) -> Result<Outcome, anyhow::Error> {
        let loaded = self.load()?;
        let (filed, reason) = self
            .file_in_target(found, to, kind, fields, place, mover)
            .await?;
        Ok(self.finish_promotion(&loaded, found, to, place.root, filed, &reason))
    }

    /// The rest of [`Scratch::promote_entry`] once the target answered with `filed` and `reason`: the
    /// source is `promoted` when the target filed the entry, and it stays as it was when not.
    fn finish_promotion(
        &self,
        loaded: &LoadedCollection,
        found: &Found,
        to: &str,
        root: &Path,
        mut filed: Outcome,
        reason: &str,
    ) -> Outcome {
        // The target filed the entry when its answer names the key. Exit 2, a `NOT DONE` answer or a
        // JSON answer without `"done": true` is its refusal, and the scratch entry stays as it was;
        // exit 1 with a key is an entry filed whose commit step failed.
        let Some((target_key, not_committed)) = filed_as(&mut filed, reason, to, self.json) else {
            return filed;
        };
        let marked = self.mark_promoted(loaded, found, to, &target_key);
        if marked.is_ok() && found.kind == PLAN_KIND {
            let _ = crate::librarian::kg::overlay::remove_plan(
                root,
                self.id,
                &found.key,
                &self.overlay_ctx(),
            );
        }
        let mut out = filed;
        match marked {
            Ok(()) => {
                if self.json {
                    out.stdout = with_keys(
                        &out.stdout,
                        &[
                            ("scratch_entry", json!(found.key)),
                            ("scratch_status", json!(PROMOTED)),
                        ],
                    );
                } else {
                    out.stdout
                        .push_str(&format!("scratch entry {}: promoted\n", found.key));
                }
            }
            Err(why) => {
                out.code = 1;
                let line = not_marked_line(&target_key, &found.key, &why, &self.named());
                if self.json {
                    out.stdout = with_keys(&out.stdout, &[("scratch_not_marked", json!(line))]);
                } else {
                    out.stdout.push_str(&format!("{line}\n"));
                }
            }
        }
        if let Some(line) = &not_committed {
            if self.json {
                out.stdout = with_keys(&out.stdout, &[("target_not_committed", json!(line))]);
            } else {
                out.stdout.push_str(&format!("{line}\n"));
            }
        }
        out
    }

    /// The source `found` moved to `promoted`, its `## Closed` section naming the entry `target_key`
    /// of `to`.
    fn mark_promoted(
        &self,
        loaded: &LoadedCollection,
        found: &Found,
        to: &str,
        target_key: &str,
    ) -> Result<(), String> {
        let closed = format!("**Promoted to:** {to}, entry {target_key}");
        self.closed_text(loaded, &found.text, PROMOTED, Some(&closed))
            .and_then(|text| {
                atomic_write(&found.path, &text)
                    .map_err(|e| format!("cannot write {}: {e}", found.path.display()))
            })
    }

    /// `handoff --to <session> [--to-project <dir>] [--label <text>]`: the open entries that are
    /// not plans move to the scratch box of the session `--to`, under the same kind, and are `done`
    /// here. A plan stays, open: it is the task of this session. An entry the target holds already
    /// ([`Scratch::handed_as`]) is not written a second time, so a call that stopped halfway is
    /// run again. An entry that cannot move stays open and is named; the others still move.
    fn handoff(&self, args: &[String], place: &Place<'_>) -> Result<Outcome, anyhow::Error> {
        let (mut to, mut to_project, mut label) = (None, None, None);
        let mut notes = Vec::new();
        let mut i = 0;
        while i < args.len() {
            let arg = args[i].as_str();
            let (name, inline) = match arg.split_once('=') {
                Some((name, value)) if name.starts_with("--") => (name, Some(value)),
                _ => (arg, None),
            };
            let slot = match name {
                "--to" => &mut to,
                "--to-project" => &mut to_project,
                "--label" => &mut label,
                _ => {
                    notes.push(format!(
                        "ignored {arg:?}: handoff takes --to, --to-project and --label"
                    ));
                    i += 1;
                    continue;
                }
            };
            match inline {
                Some(value) => {
                    *slot = Some(value.to_string());
                    i += 1;
                }
                None => match args.get(i + 1).filter(|next| !next.starts_with("--")) {
                    Some(value) => {
                        *slot = Some(value.clone());
                        i += 2;
                    }
                    None => {
                        return Ok(not_done(self.json, &format!("`{arg}` needs a value")));
                    }
                },
            }
        }
        let Some(target) = to else {
            return Ok(not_done(
                self.json,
                &format!(
                    "handoff needs the session that takes the entries; codescout box {} handoff --to <session id>",
                    self.named()
                ),
            ));
        };
        if let Err(why) = resident::check_session_id(&target) {
            return Ok(not_done(self.json, &why));
        }
        let root = match to_project.as_deref() {
            None => place.root.to_path_buf(),
            Some(dir) => {
                let found = std::fs::canonicalize(place.cwd.join(dir))
                    .ok()
                    .and_then(|start| lookup_git_root(&start));
                match found {
                    Some(root) => root,
                    None => {
                        return Ok(not_done(
                            self.json,
                            &format!("`--to-project {dir}` is not a folder of a git checkout; give the path of one"),
                        ))
                    }
                }
            }
        };
        let dir = match (place.dir_in)(&root, &target) {
            Ok(dir) => dir,
            Err(why) => return Ok(not_done(self.json, &why)),
        };
        // One folder is one box: the same session in this repository, from any of its checkouts.
        if dir == self.dir {
            return Ok(not_done(
                self.json,
                "source and target scratch boxes are the same; give --to the id of another session",
            ));
        }
        let mut done = Handoff::default();
        if !self.exists() {
            done.no_box = true;
            return Ok(self.handed_off(&target, &done, &notes));
        }
        let loaded = self.load()?;
        let mut moving = Vec::new();
        for row in rows(&loaded).iter().filter(|row| row.live) {
            let key = row.node.key.to_string();
            if row.node.meta.entry_kind == PLAN_KIND {
                done.plans_open.push(key);
            } else {
                moving.push(key);
            }
        }
        for unparsed in &loaded.node().unparsed {
            notes.push(format!("{unparsed} does not parse and stays where it is"));
        }
        if moving.is_empty() {
            return Ok(self.handed_off(&target, &done, &notes));
        }
        let dest = Scratch {
            dir: &dir,
            id: &target,
            own: false,
            json: self.json,
            today: self.today,
        };
        match dest.ensure(Some(&root)) {
            Ok(true) => notes.push(format!(
                "made the scratch box of session {target} in {}",
                dir.display()
            )),
            Ok(false) => {}
            Err(why) => return Ok(not_done(self.json, &why)),
        }
        let held = dest.load()?;
        let label = label.as_deref().and_then(label_of);
        for key in &moving {
            let moved = self.entry(&loaded, key).and_then(|found| {
                self.hand_over(&loaded, &found, &dest, &held, label.as_deref())
                    .map(|(to_key, held_already)| {
                        let entry =
                            json!({"from_key": found.key, "to_key": to_key, "kind": found.kind});
                        (entry, held_already)
                    })
            });
            match moved {
                Ok((entry, true)) => done.skipped.push(entry),
                Ok((entry, false)) => done.moved.push(entry),
                Err(why) => done.failed.push((key.clone(), why)),
            }
        }
        Ok(self.handed_off(&target, &done, &notes))
    }

    /// One entry of this box into `dest`, then `done` here: its key there, and whether `dest`
    /// held it before this call. The source is closed only after the target holds the entry.
    fn hand_over(
        &self,
        loaded: &LoadedCollection,
        found: &Found,
        dest: &Scratch<'_>,
        held: &LoadedCollection,
        label: Option<&str>,
    ) -> Result<(String, bool), String> {
        let (to_key, held_already) = match dest.handed_as(held, self.id, found) {
            Some(key) => (key, true),
            None => (dest.take_over(held, found, self.id, label)?, false),
        };
        let reason = format!("Handed off to session {} as {to_key}.", dest.id);
        let text = self.closed_text(loaded, &found.text, "done", Some(&reason))?;
        atomic_write(&found.path, &text)
            .map_err(|e| format!("cannot write {}: {e}", found.path.display()))?;
        Ok((to_key, held_already))
    }

    /// The key of the entry of this box, open or closed, that is the copy of the entry `found` of
    /// session `from`: its kind, its title (under any label) and its text ([`is_copy_of`]). The
    /// handoff line alone is not enough: a key is free again once the box that held it is removed,
    /// and an entry closed for an older one of that key would be lost.
    fn handed_as(&self, held: &LoadedCollection, from: &str, found: &Found) -> Option<String> {
        let labelled = format!("] {}", found.title);
        held.node()
            .entries
            .iter()
            .filter(|entry| {
                entry.meta.entry_kind == found.kind
                    && (entry.meta.title == found.title || entry.meta.title.ends_with(&labelled))
            })
            .find(|entry| {
                std::fs::read_to_string(self.dir.join(&entry.rel_path))
                    .is_ok_and(|text| is_copy_of(&text, from, found))
            })
            .map(|entry| entry.key.to_string())
    }

    /// The entry `found` of session `from` written as a new entry of this box, under its handoff
    /// line; its key.
    fn take_over(
        &self,
        held: &LoadedCollection,
        found: &Found,
        from: &str,
        label: Option<&str>,
    ) -> Result<String, String> {
        if !held.schema().entry_kinds.contains(&found.kind) {
            return Err(format!(
                "the box of session {} takes no kind {:?}",
                self.id, found.kind
            ));
        }
        let line = handoff_line(label, from, &found.key);
        let body = match body_of(&found.text) {
            "" => format!("{line}\n"),
            body => format!("{line}\n\n{body}\n"),
        };
        let title = match label {
            Some(label) if !found.title.starts_with(&format!("[{label}] ")) => {
                format!("[{label}] {}", found.title)
            }
            _ => found.title.clone(),
        };
        let entry = new_entry(
            held.schema(),
            &held.dir,
            held.template.as_deref(),
            &NewEntry {
                entry_kind: &found.kind,
                title: &title,
                status: None,
                tags: Vec::new(),
                valid: None,
                revisit_by: None,
                revisit_when: None,
                fields: Default::default(),
                body: Some(&body),
            },
            self.today,
            &actor(from),
        )
        .map_err(|problems| problems_text(&problems))?;
        self.write_free(&held.dir, &entry)
            .map(|(key, _)| key.to_string())
    }

    /// The answer of a `handoff` that ran to its end.
    fn handed_off(&self, target: &str, done: &Handoff, notes: &[String]) -> Outcome {
        let nothing = done.no_box.then(|| {
            format!(
                "nothing to hand off: session {} has no scratch box",
                self.id
            )
        });
        let not_moved = (!done.failed.is_empty()).then(|| {
            let failed: Vec<String> = done
                .failed
                .iter()
                .map(|(key, why)| format!("{key}: {why}"))
                .collect();
            format!(
                "not handed off, still open here: {}; run the same call again once that is fixed",
                failed.join("; ")
            )
        });
        let stdout = if self.json {
            let mut answer = json!({
                "done": not_moved.is_none(),
                "from": self.id,
                "to": target,
                "moved": done.moved,
                "skipped": done.skipped,
                "plans_open": done.plans_open,
            });
            if let Some(nothing) = &nothing {
                answer["note"] = json!(nothing);
            }
            if let Some(not_moved) = &not_moved {
                answer["not_done"] = json!(not_moved);
            }
            format!("{answer}\n")
        } else {
            let entries = |n: usize| if n == 1 { "entry" } else { "entries" };
            let (moved, skipped) = (done.moved.len(), done.skipped.len());
            let mut text = match nothing {
                Some(nothing) => nothing,
                None if moved + skipped == 0 && done.failed.is_empty() => {
                    format!("nothing to hand off to session {target}: no open entry to move")
                }
                None => format!("handed off {moved} {} to session {target}", entries(moved)),
            };
            if skipped > 0 {
                let _ = write!(
                    text,
                    "; {skipped} {} already there, closed here",
                    entries(skipped)
                );
            }
            text.push('\n');
            let plans = done.plans_open.len();
            if plans > 0 {
                let _ = writeln!(
                    text,
                    "{plans} open {} not moved: {}",
                    if plans == 1 { "plan" } else { "plans" },
                    done.plans_open.join(", ")
                );
            }
            match &not_moved {
                Some(not_moved) => format!("NOT DONE — {not_moved}\n{text}"),
                None => text,
            }
        };
        let code = if not_moved.is_some() { 2 } else { 0 };
        read::with_notes(Outcome { code, stdout }, notes, self.json)
    }

    /// `end`: remove the box when no entry is open, else refuse and name the open ones.
    fn end(&self, root: Option<&Path>) -> Result<Outcome, anyhow::Error> {
        let loaded = self.load()?;
        let open: Vec<String> = rows(&loaded)
            .iter()
            .filter(|row| row.live)
            .map(|row| row.node.key.to_string())
            .chain(
                loaded
                    .node()
                    .unparsed
                    .iter()
                    .map(|u| format!("{u} (does not parse)")),
            )
            .collect();
        if !open.is_empty() {
            return Ok(not_done(
                self.json,
                &format!(
                    "{} open: {}; close or promote each: codescout box {} close <entry> done|dropped",
                    if open.len() == 1 { "1 entry is".to_string() } else { format!("{} entries are", open.len()) },
                    open.join(", "),
                    self.named()
                ),
            ));
        }
        std::fs::remove_dir_all(self.dir)?;
        if let Some(checkout) = root {
            let _ = crate::librarian::kg::overlay::remove_session_plans(
                checkout,
                self.id,
                &self.overlay_ctx(),
            );
        }
        let stdout = if self.json {
            format!(
                "{}\n",
                json!({"done": true, "removed": self.dir.display().to_string()})
            )
        } else {
            format!("removed the scratch box of session {}\n", self.id)
        };
        Ok(Outcome { code: 0, stdout })
    }
}

/// An entry of a scratch box, read for a write.
struct Found {
    key: String,
    status: String,
    live: bool,
    title: String,
    kind: String,
    path: PathBuf,
    text: String,
}

/// Who moves a scratch entry into a box of the checkout: the agent with its own `promote`, or the
/// root view of a call (its session id, `None` when it has none).
#[derive(Debug, Clone, Copy)]
enum Mover<'a> {
    Agent,
    RootView { caller: Option<&'a str> },
}

impl Mover<'_> {
    /// What the `**Promoted from:**` line says after its entry: nothing for the agent.
    fn said(&self) -> String {
        match self {
            Mover::Agent => String::new(),
            Mover::RootView { caller: Some(id) } => {
                format!(" (moved by the root view of session {id})")
            }
            Mover::RootView { caller: None } => {
                " (moved by the root view of a call with no session)".to_string()
            }
        }
    }
}

/// The `**Promoted from:**` line of the entry `key` of the scratch box of session `id`, without the
/// mover.
fn promoted_from(id: &str, key: &str) -> String {
    format!("**Promoted from:** scratch box of session {id}, entry {key}")
}

/// Whether `text` holds the `**Promoted from:**` line of the entry `key` of session `id`, with or
/// without its mover.
fn carries_promoted_from(text: &str, id: &str, key: &str) -> bool {
    let line = promoted_from(id, key);
    text.lines().map(str::trim_end).any(|l| {
        l == line
            || l.strip_prefix(line.as_str())
                .is_some_and(|rest| rest.starts_with(" (moved by "))
    })
}

/// What one `handoff` did.
#[derive(Default)]
struct Handoff {
    /// `{from_key, to_key, kind}` of each entry written in the target.
    moved: Vec<Value>,
    /// The same of each entry the target held already.
    skipped: Vec<Value>,
    /// The keys of the open plans, which stay.
    plans_open: Vec<String>,
    /// The key of each entry that could not move, and why.
    failed: Vec<(String, String)>,
    /// The source session has no scratch box.
    no_box: bool,
}

/// `--label` on one line: control characters and backticks as spaces, runs of spaces as one.
/// `None` when nothing is left.
fn label_of(text: &str) -> Option<String> {
    let text = text.replace(|c: char| c.is_control() || c == '`', " ");
    let words: Vec<&str> = text.split_whitespace().collect();
    (!words.is_empty()).then(|| words.join(" "))
}

/// The line at the top of an entry handed off: the entry `key` of session `from`, under the label
/// of that session when it has one.
fn handoff_line(label: Option<&str>, from: &str, key: &str) -> String {
    match label {
        Some(label) => format!("**Handed off from:** `{label}` (`{from}`, `{key}`)"),
        None => format!("**Handed off from:** `{from}` (`{key}`)"),
    }
}

/// The body of the entry file `text`, trimmed; empty when the file does not parse.
fn body_of(text: &str) -> &str {
    frontmatter::parse(text).map_or("", |(_, body)| body.trim())
}

/// Whether the entry file `text` is the copy of the entry `found` of session `from`: its first line
/// is the [`handoff_line`] of that entry, under any label or none, and the rest is the text of
/// `found`, with or without a `## Closed` section the target added.
fn is_copy_of(text: &str, from: &str, found: &Found) -> bool {
    let body = body_of(text);
    let (first, rest) = body.split_once('\n').unwrap_or((body, ""));
    let first = first.trim_end();
    let labelled_end = format!("` (`{from}`, `{}`)", found.key);
    let of_found = first == handoff_line(None, from, &found.key)
        || (first.starts_with("**Handed off from:** `") && first.ends_with(&labelled_end));
    of_found
        && rest
            .trim_start()
            .strip_prefix(body_of(&found.text))
            .is_some_and(|after| {
                let after = after.trim_start();
                after.is_empty() || after.starts_with("## Closed")
            })
}

/// The collections of the checkout `root` that `to` names: the one it aims at, or each collection of
/// the box it names. `None` when it names none that loads.
fn target_collections(root: &Path, to: &str) -> Option<Vec<LoadedCollection>> {
    use crate::librarian::lifecycle::collection::load_collection_lenient;
    let found: Vec<LoadedCollection> = match super::names::aim(root, to) {
        super::names::Aim::Collection(target) => load_collection_lenient(root, &target)
            .ok()
            .into_iter()
            .collect(),
        super::names::Aim::Box { collections, .. } => collections
            .iter()
            .filter_map(|a| load_collection_lenient(root, &a.to_string()).ok())
            .collect(),
    };
    (!found.is_empty()).then_some(found)
}

/// The entry kinds that `targets` declare, in order and once each.
fn kinds_of(targets: &[LoadedCollection]) -> Vec<String> {
    let mut kinds: Vec<String> = Vec::new();
    for collection in targets {
        for kind in &collection.schema().entry_kinds {
            if !kinds.contains(kind) {
                kinds.push(kind.clone());
            }
        }
    }
    kinds
}

/// The kind an entry of `kind` is filed as in `targets` when the call gives no `--kind`: its own, or
/// the one of [`PROMOTE_KINDS`] when they declare that one and not its own.
fn filed_kind<'a>(targets: &[LoadedCollection], kind: &'a str) -> &'a str {
    let Some((_, there)) = PROMOTE_KINDS.iter().find(|(from, _)| *from == kind) else {
        return kind;
    };
    let kinds = kinds_of(targets);
    let declares = |kind: &str| kinds.iter().any(|k| k == kind);
    if !declares(kind) && declares(there) {
        there
    } else {
        kind
    }
}

/// The line a refused `promote` of the scratch entry `found` gets when its target `to` does not take
/// its kind, `given` with `--kind` or else [`filed_kind`]: the `--kind` form that files it there, or,
/// for a mapped kind that several collections of `to` declare, the kind it was read as. A call with
/// no `--kind` also reads the default target of the entry, when that one takes it. `None` when the
/// refusal has another cause.
fn kind_hint(root: &Path, found: &Found, to: &str, given: Option<&str>) -> Option<String> {
    let targets = target_collections(root, to)?;
    let kind = given.unwrap_or_else(|| filed_kind(&targets, &found.kind));
    let takers = targets
        .iter()
        .filter(|c| c.schema().entry_kinds.iter().any(|k| k == kind))
        .count();
    let mut line = match takers {
        0 => {
            let declared = Some(kinds_of(&targets)).filter(|kinds| !kinds.is_empty())?;
            format!(
                "promote {} --to {to} --kind {} files it there as that kind",
                found.key,
                declared.join("|")
            )
        }
        2.. if given.is_none() && kind != found.kind => format!(
            "`{}` is read as `{kind}` here: give --to <box>/<collection>",
            found.kind
        ),
        _ => return None,
    };
    if given.is_some() {
        return Some(line);
    }
    if let Ok(default) = target_of(root, &found.kind, None) {
        let targets = target_collections(root, &default).unwrap_or_default();
        let there = filed_kind(&targets, &found.kind);
        if kinds_of(&targets).iter().any(|k| k == there) {
            line.push_str(&format!("; with no --to it goes to {default}"));
            if there != found.kind {
                line.push_str(&format!(" as {there}"));
            }
        }
    }
    Some(line)
}

/// The refusal `out` with the line `hint`: a second line of the text, or the key `hint` of the JSON.
fn with_hint(mut out: Outcome, hint: &str, json: bool) -> Outcome {
    if json {
        out.stdout = with_keys(&out.stdout, &[("hint", json!(hint))]);
    } else {
        if !out.stdout.ends_with('\n') {
            out.stdout.push('\n');
        }
        out.stdout.push_str(&format!("{hint}\n"));
    }
    out
}

/// The entry of `targets` that holds the `**Promoted from:**` line of the scratch entry
/// `found` of session `id`: the entry a run filed before it stopped. Only the entries with the title
/// of `found` are read.
fn filed_before<'a>(
    root: &Path,
    targets: &'a [LoadedCollection],
    found: &Found,
    id: &str,
) -> Option<&'a EntryNode> {
    targets
        .iter()
        .flat_map(|loaded| loaded.node().entries.iter())
        .filter(|entry| entry.meta.title == found.title)
        .find(|entry| {
            std::fs::read_to_string(root.join(&entry.rel_path))
                .is_ok_and(|text| carries_promoted_from(&text, id, &found.key))
        })
}

/// The files that an entry of `kind` waits for in scratch before filing: a collection of `targets`
/// that takes it commits a new entry at once, and git does not hold the readmes that the commit
/// asks for ([`commit::missing_from_head`]). `Err` is the cause when git does not answer: the
/// entry waits then too.
fn not_in_git(
    place: &Place<'_>,
    targets: &[LoadedCollection],
    kind: &str,
) -> Result<Vec<String>, &'static str> {
    let mut files: Vec<String> = Vec::new();
    for target in targets {
        let dir = &target.node().dir;
        let takes = target.schema().entry_kinds.iter().any(|k| k == kind);
        if takes && place.rec.commits_at_once(target.schema().commit) {
            let missing = commit::missing_from_head(place.root, dir, &[]);
            files.extend(missing.map_err(|_| NO_GIT_ANSWER)?);
        }
    }
    Ok(files)
}

/// Child entry keys listed under a `## Parts` heading (`- [[<key>]] ...`, as `file_split` writes
/// them). Preserves order and deduplicates.
fn parts_child_keys(body: &str) -> Vec<String> {
    let lines: Vec<&str> = body.lines().collect();
    let headings = crate::markdown::headings::parse_all_headings(body);
    let mut keys = Vec::new();
    for (idx, h) in headings.iter().enumerate() {
        if h.level != 2 {
            continue;
        }
        let title =
            crate::markdown::headings::strip_inline_formatting(h.text.trim_start_matches('#'));
        if !title.trim().eq_ignore_ascii_case("parts") {
            continue;
        }
        let end = headings
            .iter()
            .skip(idx + 1)
            .find(|next| next.level <= 2)
            .map_or(lines.len(), |next| next.line - 1);
        for line in &lines[h.line..end] {
            let trimmed = line.trim();
            let Some(rest) = trimmed.strip_prefix("- [[") else {
                continue;
            };
            let Some((inside, _)) = rest.split_once("]]") else {
                continue;
            };
            let raw_key = inside.split('|').next().unwrap_or(inside).trim();
            if Key::parse(raw_key).is_ok() && !keys.iter().any(|k| k == raw_key) {
                keys.push(raw_key.to_string());
            }
        }
    }
    keys
}

/// Whether `text` carries the `**Part of:**` back-link pointing at `index_key` (either bare
/// `[[<index_key>]]` or qualified `[[<box>/<coll>/<index_key>]]`).
fn carries_part_of(text: &str, index_key: &str) -> bool {
    let bare = format!("[[{index_key}]]");
    let qualified_suffix = format!("/{index_key}]]");
    text.lines().map(str::trim).any(|line| {
        let Some(rest) = line.strip_prefix("**Part of:**") else {
            return false;
        };
        let rest = rest.trim();
        rest == bare || (rest.starts_with("[[") && rest.ends_with(&qualified_suffix))
    })
}

/// The files belonging to a filed entry and any split children listed in its `## Parts` section.
struct SplitFiles {
    /// The entry itself plus any listed `## Parts` child files present on disk.
    existing: Vec<String>,
    /// Listed `## Parts` child paths absent or unreadable on disk (populated for capped
    /// collections where `## Parts` names `file_split` children).
    missing_on_disk: Vec<String>,
}

/// Resolve `rel` plus any split child entry paths listed in `## Parts` on `rel`.
///
/// For a collection declaring `entry_cap`, every listed `## Parts` child is tracked: any file
/// present on disk is included in `existing` (even if an interrupted `file_split` wrote the index
/// before adding `**Part of:**` back-links), and any absent/non-file child is recorded in
/// `missing_on_disk` so settlement cannot silently drop lost content or emit a failing `git add`.
/// For a collection without `entry_cap`, only existing files carrying `**Part of:**` are included
/// so hand-written `## Parts` links to other collections do not block settlement.
fn entry_and_split_children(root: &Path, target: &LoadedCollection, rel: &str) -> SplitFiles {
    let mut existing = vec![rel.to_string()];
    let mut missing_on_disk = Vec::new();
    let Some(index_key) = Path::new(rel).file_stem().and_then(|s| s.to_str()) else {
        return SplitFiles {
            existing,
            missing_on_disk,
        };
    };
    let Ok(text) = std::fs::read_to_string(root.join(rel)) else {
        return SplitFiles {
            existing,
            missing_on_disk,
        };
    };
    let capped = target.schema().entry_cap.is_some();
    let body = body_of(&text);
    for child_key in parts_child_keys(body) {
        let child_rel = target
            .node()
            .entries
            .iter()
            .find(|e| e.key.as_str() == child_key)
            .map(|e| e.rel_path.clone())
            .unwrap_or_else(|| format!("{}/{child_key}.md", target.node().dir));
        if existing.contains(&child_rel) || missing_on_disk.contains(&child_rel) {
            continue;
        }
        let full = root.join(&child_rel);
        if capped {
            if std::fs::symlink_metadata(&full).is_ok_and(|m| m.is_file()) {
                existing.push(child_rel);
            } else {
                missing_on_disk.push(child_rel);
            }
        } else if std::fs::read_to_string(&full)
            .is_ok_and(|child_text| carries_part_of(&child_text, index_key))
        {
            existing.push(child_rel);
        }
    }
    SplitFiles {
        existing,
        missing_on_disk,
    }
}

/// Whether a pending batch record in `.codescout/box/state/batched/*.jsonl` satisfies
/// `batch::judge(...) == Verdict::Eligible` (valid chain from HEAD, working tree matches the last
/// recorded `post`, and no publish hold; uncommitted readmes on batched targets are checked
/// separately by `flush`).
#[cfg(test)]
fn covered_by_batch_record(root: &Path, rel: &str) -> bool {
    batch_uncovered(root, &[rel.to_string()]).is_empty()
}

/// The subset of `paths` that do NOT have a pending batch record in
/// `.codescout/box/state/batched/*.jsonl` passing `batch::judge(...) == Verdict::Eligible`
/// (uncommitted readmes on batched targets are checked separately by `flush`).
fn batch_uncovered(root: &Path, paths: &[String]) -> Vec<String> {
    if paths.is_empty() {
        return Vec::new();
    }
    let Ok(base) = super::flush::head_commit(root) else {
        return paths.to_vec();
    };
    let Ok(set) = super::batch::read_records(root) else {
        return paths.to_vec();
    };
    let chains = super::batch::chains(&set);
    let held = super::flush::held_once(|sid: &str| super::flush::hold_exists(root, sid));
    paths
        .iter()
        .filter(|rel| {
            let Some(chain) = chains.iter().find(|c| c.path == **rel) else {
                return true;
            };
            let (Ok(head), Ok(work)) = (
                super::batch::head_blob(root, &base, rel),
                super::batch::blob_read(root, rel),
            ) else {
                return true;
            };
            super::batch::judge(chain, &head, &work, &held) != super::batch::Verdict::Eligible
        })
        .cloned()
        .collect()
}

/// Why a filed target entry is not yet settled enough to close its scratch source.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Unsettled {
    /// Entry and any split children are safely landed.
    Settled,
    /// Existing working-tree files that still need to be committed.
    NeedsCommit(Vec<String>),
    /// Split child paths listed in `## Parts` that are missing from disk (do not emit `git add`).
    SplitChildMissing(Vec<String>),
}

/// Whether a filed entry `rel` (and any split child entries under it) in `target` is safely landed
/// or still unsettled before its scratch source may be marked `promoted`:
/// - Any missing split child on disk returns [`Unsettled::SplitChildMissing`];
/// - `CommitMode::Never`: the collection does not commit entries automatically;
/// - `CommitMode::NewEntries`: `HEAD` holds the readmes, `rel`, and every split child (or
///   `codescout.boxCommit` is false);
/// - `CommitMode::Batched`: every entry file (`rel` and its split children) is either held by
///   `HEAD` (or `codescout.boxCommit` is false) or covered by a pending batch record passing
///   `batch::judge(...) == Verdict::Eligible`.
///
/// `Err(NO_GIT_ANSWER)` when git cannot be asked.
fn entry_unsettled(
    root: &Path,
    target: &LoadedCollection,
    rel: &str,
) -> Result<Unsettled, &'static str> {
    use crate::librarian::lifecycle::schema::CommitMode;
    let split = entry_and_split_children(root, target, rel);
    if !split.missing_on_disk.is_empty() {
        return Ok(Unsettled::SplitChildMissing(split.missing_on_disk));
    }
    if target.schema().commit == CommitMode::Never {
        return Ok(Unsettled::Settled);
    }
    let file_refs: Vec<&str> = split.existing.iter().map(String::as_str).collect();
    let missing = commit::missing_from_head(root, &target.node().dir, &file_refs)
        .map_err(|_| NO_GIT_ANSWER)?;
    match target.schema().commit {
        CommitMode::Never => Ok(Unsettled::Settled),
        CommitMode::NewEntries => Ok(if missing.is_empty() {
            Unsettled::Settled
        } else {
            Unsettled::NeedsCommit(missing)
        }),
        CommitMode::Batched => {
            let (missing_entries, missing_readmes): (Vec<String>, Vec<String>) = missing
                .into_iter()
                .partition(|p| split.existing.iter().any(|f| f == p));
            let uncovered = batch_uncovered(root, &missing_entries);
            if uncovered.is_empty() {
                Ok(Unsettled::Settled)
            } else {
                let mut out = missing_readmes;
                out.extend(uncovered);
                Ok(Unsettled::NeedsCommit(out))
            }
        }
    }
}

/// [`entry_unsettled`] for `rel` across the collection of `targets` that owns it.
fn unsettled_for_entry(
    root: &Path,
    targets: &[LoadedCollection],
    rel: &str,
) -> Result<Unsettled, &'static str> {
    let mut files = Vec::new();
    let mut missing_children = Vec::new();
    for target in targets {
        let dir = &target.node().dir;
        if rel.starts_with(&format!("{dir}/")) {
            match entry_unsettled(root, target, rel)? {
                Unsettled::Settled => {}
                Unsettled::NeedsCommit(paths) => files.extend(paths),
                Unsettled::SplitChildMissing(children) => missing_children.extend(children),
            }
        }
    }
    if !missing_children.is_empty() {
        Ok(Unsettled::SplitChildMissing(missing_children))
    } else if !files.is_empty() {
        Ok(Unsettled::NeedsCommit(files))
    } else {
        Ok(Unsettled::Settled)
    }
}

/// The line for a promote whose target answered with exit 1 and a key: the entry is filed, and a
/// step after the filing failed. A failed commit leaves the files in the working tree; a failed step
/// after a good commit leaves nothing to commit.
fn not_committed_line(target_key: &str, to: &str, why: &str) -> String {
    let why = if why.is_empty() { "exit 1" } else { why };
    if why.starts_with("commit step failed after the commit succeeded") {
        format!("the target entry {target_key} is filed and committed in {to}, but a later step failed ({why})")
    } else if super::guard::is_refusal(why) {
        format!("the target entry {target_key} is filed in {to} and not committed ({why}); stderr names the commands that take it to the target branch")
    } else {
        format!("the target entry {target_key} is filed in {to}, but its commit step failed ({why}); stderr names its files, commit those left in the working tree by hand")
    }
}

/// The line for a promote whose target filed the entry but whose source could not be marked.
fn not_marked_line(target_key: &str, entry: &str, why: &str, named: &str) -> String {
    format!(
        "the target entry {target_key} is filed, and the scratch entry {entry} is not marked promoted ({why}); close it by hand: codescout box {named} close {entry} dropped"
    )
}

/// The key of the entry an `add` filed: the first line of its text, or its `key` under `--json`;
/// `None` for a refusal (a `NOT DONE` line, or a JSON answer without `"done": true`).
fn target_key_of(stdout: &str, json: bool) -> Option<String> {
    if json {
        let v: Value = serde_json::from_str(stdout.trim()).ok()?;
        if v.get("done") != Some(&Value::Bool(true)) {
            return None;
        }
        v.get("key")?.as_str().map(str::to_string)
    } else {
        let first = stdout.lines().next()?;
        (!first.starts_with("NOT DONE") && !first.trim().is_empty()).then(|| first.to_string())
    }
}

/// The reason and the hint of a refusal, `NOT DONE — <reason>` and the lines after it or the JSON
/// object, or `None` for another answer.
fn refusal_in(stdout: &str, json: bool) -> Option<(String, String)> {
    if json {
        let v: Value = serde_json::from_str(stdout.trim()).ok()?;
        let hint = v["hint"].as_str().unwrap_or_default().to_string();
        return Some((v["not_done"].as_str()?.to_string(), hint));
    }
    let text = stdout.strip_prefix("NOT DONE — ")?;
    let (reason, hint) = text.split_once('\n').unwrap_or((text, ""));
    Some((reason.to_string(), hint.to_string()))
}

/// The reason of an `add` refused for an anchor that a live entry holds, and the key of each such
/// entry, as the `--distinct-from` flags of its hint name them.
fn held_anchor(out: &Outcome, json: bool) -> Option<(String, Vec<String>)> {
    let (reason, hint) = refusal_in(&out.stdout, json)?;
    if out.code != 2 || !reason.starts_with("a live entry holds the same anchor: ") {
        return None;
    }
    let mut words = hint.split_whitespace().map(|w| w.trim_matches('`'));
    let mut holders = Vec::new();
    while let Some(word) = words.next() {
        if word == "--distinct-from" {
            holders.push(words.next()?.to_string());
        }
    }
    Some((reason, holders))
}

/// The anchors that the entries `keys` hold: entries of the checkout `root`, and live ones of the
/// other worktrees of its repository, which `ctx` reads.
fn anchors_held_by(
    root: &Path,
    keys: &[String],
    ctx: &crate::librarian::kg::overlay::OverlayContext,
) -> Vec<String> {
    let here = crate::librarian::kg::hydrate::load_kg_input_readonly(root)
        .anchors
        .into_iter()
        .filter(|a| keys.contains(&a.src_key))
        .map(|a| match a.target_fragment {
            Some(fragment) => format!("{}#{fragment}", a.target_path),
            None => a.target_path,
        });
    let elsewhere = crate::librarian::kg::overlay::active_sibling_decisions_readonly(root, ctx)
        .into_iter()
        .filter(|decision| keys.contains(&decision.entry_key))
        .flat_map(|decision| decision.anchors);
    here.chain(elsewhere).collect()
}

/// The key under which the target `to` filed the entry, by the answer `filed` of its `add`, and the
/// line that says it is not committed. `None` for a refusal: the scratch entry then stays as it was.
/// An entry filed without its anchors is filed: `add` stops before its commit step, and it answers
/// with the exit code of a refusal, which becomes 1 here.
fn filed_as(
    filed: &mut Outcome,
    reason: &str,
    to: &str,
    json: bool,
) -> Option<(String, Option<String>)> {
    if let Some(key) = filed_without_anchors(&filed.stdout, json) {
        // The hint of `add` names no target; the note of the promotion names the command with them.
        if let Some((why, _)) = refusal_in(&filed.stdout, json) {
            filed.stdout = not_done(json, &why).stdout;
        }
        filed.code = 1;
        let line = format!("the target entry {key} is filed in {to} and not committed");
        return Some((key, Some(line)));
    }
    let key = target_key_of(&filed.stdout, json).filter(|_| filed.code != 2)?;
    let line = (filed.code != 0).then(|| not_committed_line(&key, to, &flat(reason)));
    Some((key, line))
}

/// The key of the entry an `add` filed before it failed to write its anchors
/// (`file_decision_in`), which it answers as a refusal.
fn filed_without_anchors(stdout: &str, json: bool) -> Option<String> {
    let (reason, _) = refusal_in(stdout, json)?;
    let (key, _) = reason
        .strip_prefix("the entry `")?
        .split_once("` is filed, but its anchors are not written: ")?;
    Some(key.to_string())
}

/// The JSON object `stdout` with `keys` added; any other text is left as it is.
fn with_keys(stdout: &str, keys: &[(&str, Value)]) -> String {
    match serde_json::from_str::<Value>(stdout.trim()) {
        Ok(Value::Object(mut object)) => {
            for (name, value) in keys {
                object.insert((*name).to_string(), value.clone());
            }
            format!("{}\n", Value::Object(object))
        }
        _ => stdout.to_string(),
    }
}

/// How long a scratch box of a session that is not live stays after its newest file changed.
pub(super) const SCRATCH_TTL_DAYS: u64 = 14;

/// The entry kind the sweep of the root view does not count, list or report: an open entry of it
/// costs a later session nothing.
const PLAN_KIND: &str = "plan";

/// A box with a file changed less than this long ago is never removed, and its entries are never
/// promoted by the root view.
pub(super) const SCRATCH_FRESH_GUARD_SECS: u64 = 3600;

/// The most listed boxes the root view's text shows, soonest expiry first; the rest are counted.
const SCRATCH_LISTED_SHOWN: usize = 3;

/// What the root view says of the scratch box of one other session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ScratchLine {
    pub session: String,
    /// The open entries, a file that does not parse counted as one; a `plan` is not counted.
    pub open: usize,
    pub action: ScratchAction,
}

/// What the sweep of the root view did with one scratch box. `RemovedPlansOnly`: every open entry
/// is a `plan`; the box was [`SCRATCH_TTL_DAYS`] old and gets no line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ScratchAction {
    Listed { expires: NaiveDate },
    RemovedTerminal,
    RemovedPlansOnly,
    Expired { dropped: usize },
    KeptCannotLog { why: String },
    KeptUnreadable { why: String },
    KeptCannotRemove { why: String },
}

/// The report of the scratch boxes of the other sessions under `boxes_dir`, and their expiry, as
/// the root view runs it at `now`.
///
/// Per box folder (skipping `own`, [`EXPIRED_LOG`] and any name [`resident::check_session_id`]
/// refuses): a live session's box is left alone; a box with a file changed less than
/// [`SCRATCH_FRESH_GUARD_SECS`] ago is only listed; a box with no open entry is removed; a box
/// whose open entries are all `plan` stays, unlisted, until it is [`SCRATCH_TTL_DAYS`] old, then is
/// removed with no line (a plan is neither counted nor listed): the session may be resumed and
/// work on from its plan; a box with other open entries is listed until its newest file is that old, then each
/// open entry, plans included, gets one line in [`EXPIRED_LOG`] and, only when every line is
/// written, the box is removed. A box that cannot be read is never removed. A missing or
/// unreadable `boxes_dir` reports nothing.
pub(super) fn report_and_expire(
    boxes_dir: &Path,
    own: Option<&str>,
    liveness: &dyn Fn(&str) -> Liveness,
    now: SystemTime,
) -> Vec<ScratchLine> {
    report_in(boxes_dir, own, liveness, now, true)
}

/// Read-only variant of [`report_and_expire`] for `--json` root views: lists open and unreadable
/// scratch boxes of other sessions without removing directories or appending to [`EXPIRED_LOG`].
pub(super) fn report_only(
    boxes_dir: &Path,
    own: Option<&str>,
    liveness: &dyn Fn(&str) -> Liveness,
    now: SystemTime,
) -> Vec<ScratchLine> {
    report_in(boxes_dir, own, liveness, now, false)
}

fn report_in(
    boxes_dir: &Path,
    own: Option<&str>,
    liveness: &dyn Fn(&str) -> Liveness,
    now: SystemTime,
    expire: bool,
) -> Vec<ScratchLine> {
    session_box_ids(boxes_dir, own)
        .into_iter()
        .filter_map(|id| {
            let action = sweep_one(boxes_dir, &id, liveness, now, expire)?;
            Some(ScratchLine {
                session: id,
                open: action.0,
                action: action.1,
            })
        })
        .collect()
}

/// The step of the root view that promotes the open entries of a kind of [`PROMOTE_TARGETS`] in the
/// scratch boxes of the sessions that are gone, into the checkout of the call, before the view reads
/// the boxes ([`promote_dead_in`], worded by [`step_lines`]). Any other call gets no line.
pub(super) async fn promote_dead(args: &BoxArgs, cwd: &Path, session: &Session) -> Vec<String> {
    if !super::skeleton::is_bare_view(args) {
        return Vec::new();
    }
    // A root that cannot be resolved is the view's own refusal; no scratch folder, no box.
    let Ok(root) = super::project_root(args, cwd) else {
        return Vec::new();
    };
    // The scratch boxes are shared by every worktree of the repository: an entry promoted here would
    // live only on the worktree's branch, and a branch dropped unmerged would lose it. Only the main
    // checkout promotes.
    if crate::util::path_security::is_linked_worktree(&root) {
        return Vec::new();
    }
    let Ok(boxes_dir) = resident::scratch_boxes_dir(&root) else {
        return Vec::new();
    };
    let liveness = super::liveness::liveness_from(crate::platform::home_dir());
    let rec = Recorder::of(session);
    let all = promote_dead_in(
        &root,
        cwd,
        &boxes_dir,
        session.id.as_deref(),
        &*liveness,
        &rec,
        SystemTime::now(),
        SCRATCH_PROMOTE_BUDGET,
    )
    .await;
    step_lines(&root, cwd, &all, super::wants_json(args))
}

/// How long the promote step of the text root view may spend starting new promotions (read-only
/// `--json` skips the promote step). Before each entry starts, the remaining budget is checked; an
/// in-flight filing finishes its write, commit, and scratch mark so it never leaves an untracked
/// orphan file behind, and any remaining entries wait for the next root view.
// cap-class: NOT_A_CAP — a time bound on the promote step; no listing or result is shortened, and an entry left open is counted and named with its cause in the root view
const SCRATCH_PROMOTE_BUDGET: Duration = Duration::from_millis(1500);

/// The cause of an entry left open because the step ran out of [`SCRATCH_PROMOTE_BUDGET`].
// cap-class: NOT_A_CAP — the text of a cause line, not a bound on any result
const BUDGET_SPENT: &str = "time budget spent";

/// The cause of an entry left open because another writer held the project write lock.
const LOCK_BUSY: &str = "write lock busy";

/// How the drift guard judges the checkout: the short cause of a refusal, or `None`. `Err` when the
/// answer did not come within `wait`; the git runs end on a thread of their own, which nothing waits
/// for.
async fn branch_cause(root: &Path, wait: Duration) -> Result<Option<&'static str>, ()> {
    let (tell, told) = tokio::sync::oneshot::channel();
    let root = root.to_path_buf();
    std::thread::spawn(move || {
        let _ = tell.send(super::guard::BranchGuard::new(&root).short_cause());
    });
    match tokio::time::timeout(wait, told).await {
        Ok(Ok(cause)) => Ok(cause),
        Ok(Err(_)) | Err(_) => Err(()),
    }
}

/// The cause of an entry left open because the derived index of the checkout is not built.
const INDEX_COLD: &str = "index cold";

/// The cause of an entry left open because its target is not in git ([`not_in_git`]).
const NOT_IN_GIT: &str = "target not in git";

/// The cause of an entry left open because git did not say whether it holds the target.
const NO_GIT_ANSWER: &str = "cannot ask git";

/// The cause of an entry left open because a split child listed in its `## Parts` is missing on
/// disk.
const SPLIT_CHILD_MISSING: &str = "split child missing";

/// What the promote step of the root view did with one scratch box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Promoted {
    pub session: String,
    pub promoted: usize,
    pub left: usize,
    /// Why its entries left open stay open: each short cause with its number of entries, in the
    /// order they were met.
    pub causes: Vec<(String, usize)>,
    /// What to do about the causes, and why a target refused: a line each, which [`step_lines`]
    /// prints once for all boxes.
    pub help: BTreeSet<String>,
    /// The files that its entries left open wait for ([`not_in_git`]).
    pub missing: Vec<String>,
}

impl Promoted {
    fn line(&self) -> String {
        let id8 = Session::short_label(&self.session);
        let mut line = format!(
            "scratch: {id8}: promoted {}, left open {}",
            self.promoted, self.left
        );
        match self.causes.as_slice() {
            [] => {}
            [(cause, _)] => {
                let _ = write!(line, " ({cause})");
            }
            several => {
                let counted: Vec<String> =
                    several.iter().map(|(c, n)| format!("{c}: {n}")).collect();
                let _ = write!(line, " ({})", counted.join(", "));
            }
        }
        line
    }
}

/// The lines of the promote step for the checkout `root`: [`promote_lines`], then each line of
/// [`Promoted::help`] once, capped at [`SCRATCH_LISTED_SHOWN`] with the rest counted (`--json`
/// gives them all), then the one command that commits every file the entries left open wait for.
/// The help and the command have their own lines because several boxes share a cause and the boxes
/// are capped. The command works from the folder `cwd`.
fn step_lines(root: &Path, cwd: &Path, all: &[Promoted], json: bool) -> Vec<String> {
    let mut lines = promote_lines(all, json);
    let help: BTreeSet<&String> = all.iter().flat_map(|p| &p.help).collect();
    let shown = if json {
        help.len()
    } else {
        SCRATCH_LISTED_SHOWN
    };
    lines.extend(
        help.iter()
            .take(shown)
            .map(|text| format!("scratch: {text}")),
    );
    if help.len() > shown {
        lines.push(format!(
            "scratch: {} more reasons ({PROMOTE_THERE} gives the one of an entry)",
            help.len() - shown
        ));
    }
    let files: BTreeSet<&str> = all
        .iter()
        .flat_map(|p| p.missing.iter().map(String::as_str))
        .collect();
    if !files.is_empty() {
        let files: Vec<&str> = files.into_iter().collect();
        let from_root = is_at_root(root, cwd);
        let (mut add, commit) = commit_commands(root, from_root, &files, "docs: box files");
        if files.iter().any(|f| super::skeleton::is_ignored(root, f)) {
            add = super::skeleton::forced_add(&add, from_root, root);
        }
        lines.push(format!("scratch: {NOT_IN_GIT}; run: {add} && {commit}"));
    }
    lines
}

/// The lines of the promote step: one per box, the boxes with an entry left open capped at
/// [`SCRATCH_LISTED_SHOWN`] and the rest counted on one line (`--json` gives them all).
pub(super) fn promote_lines(all: &[Promoted], json: bool) -> Vec<String> {
    let (mut lines, mut shown, mut more) = (Vec::new(), 0, 0);
    for p in all {
        if p.left > 0 && !json {
            if shown == SCRATCH_LISTED_SHOWN {
                more += 1;
                continue;
            }
            shown += 1;
        }
        lines.push(p.line());
    }
    if more > 0 {
        lines.push(format!(
            "scratch: {more} more boxes with entries left open ({} --json)",
            super::box_command()
        ));
    }
    lines
}

/// [`promote_dead`] for the checkout `root` and the scratch boxes under `boxes_dir`, at `now`,
/// within `budget`. `cwd` is the folder the call runs in: a command it prints works from there.
#[allow(clippy::too_many_arguments)]
pub(super) async fn promote_dead_in(
    root: &Path,
    cwd: &Path,
    boxes_dir: &Path,
    own: Option<&str>,
    liveness: &dyn Fn(&str) -> Liveness,
    rec: &Recorder,
    now: SystemTime,
    budget: Duration,
) -> Vec<Promoted> {
    let today = DateTime::<Utc>::from(now).date_naive();
    let dir_in = |_: &Path, id: &str| Ok(boxes_dir.join(id));
    let place = Place {
        root,
        cwd,
        dir_in: &dir_in,
        rec,
        today,
    };
    let mut step = PromoteStep {
        place: &place,
        deadline: Instant::now() + budget,
        lock_root: crate::cli::write_lock::lock_root_for(root, root),
        mover: Mover::RootView { caller: own },
        halt: None,
        branch_asked: false,
        waits: BTreeMap::new(),
        missing: Vec::new(),
        help: BTreeSet::new(),
        checkout: resident::checkout_id(root).ok(),
    };
    let mut all = Vec::new();
    for id in session_box_ids(boxes_dir, own) {
        if let Some(p) = step.promote_box(boxes_dir, &id, liveness, now).await {
            all.push(p);
        }
    }
    all
}

/// One run of the promote step: where it files, until when it may run, which lock it must find
/// free, who it says moved the entries, the cause that stopped it, once one did, and which
/// repository it files for ([`resident::checkout_id`]; `None` when git cannot say, and then no box
/// is its own).
struct PromoteStep<'a> {
    place: &'a Place<'a>,
    deadline: Instant,
    lock_root: PathBuf,
    mover: Mover<'a>,
    halt: Option<&'static str>,
    /// The drift guard lets this checkout commit: asked once, before the first filing.
    branch_asked: bool,
    /// [`not_in_git`] of each target and kind asked for so far.
    waits: BTreeMap<(String, String), Result<Vec<String>, &'static str>>,
    /// The files that the entries of the box at hand wait for.
    missing: Vec<String>,
    /// [`Promoted::help`] of the box at hand.
    help: BTreeSet<String>,
    checkout: Option<String>,
}

impl PromoteStep<'_> {
    /// The box of `id`: what was done, or `None` when it was left alone or held no open entry to
    /// promote. A live session's box, a box with a file changed less than
    /// [`SCRATCH_FRESH_GUARD_SECS`] ago and a box that cannot be read are left alone (the sweep of
    /// the view reports the last), as is a box that does not record this checkout's repository
    /// ([`CHECKOUT_RECORD`]).
    async fn promote_box(
        &mut self,
        boxes_dir: &Path,
        id: &str,
        liveness: &dyn Fn(&str) -> Liveness,
        now: SystemTime,
    ) -> Option<Promoted> {
        if matches!(liveness(id), Liveness::Live { .. }) {
            return None;
        }
        let dir = boxes_dir.join(id);
        // The folder is shared by every repository of one folder name: a box another repository
        // made, and one that records no repository (an older binary made it), is not this step's.
        let recorded = std::fs::read_to_string(dir.join(CHECKOUT_RECORD)).ok();
        match (&self.checkout, recorded) {
            (Some(own), Some(recorded)) if recorded.trim_end() == own => {}
            _ => return None,
        }
        // A clock that puts a file in the future makes it fresh, as in `sweep_one`.
        let newest = newest_mtime(&dir).ok()??;
        if now.duration_since(newest).unwrap_or_default().as_secs() < SCRATCH_FRESH_GUARD_SECS {
            return None;
        }
        let scratch = Scratch {
            dir: &dir,
            id,
            own: false,
            json: false,
            today: self.place.today,
        };
        let loaded = scratch.load().ok()?;
        let keys: Vec<String> = rows(&loaded)
            .iter()
            .filter(|row| {
                row.live
                    && PROMOTE_TARGETS
                        .iter()
                        .any(|(kind, _)| *kind == row.node.meta.entry_kind)
            })
            .map(|row| row.node.key.to_string())
            .collect();
        if keys.is_empty() {
            return None;
        }
        let mut p = Promoted {
            session: id.to_string(),
            promoted: 0,
            left: 0,
            causes: Vec::new(),
            help: BTreeSet::new(),
            missing: Vec::new(),
        };
        for key in &keys {
            match self.promote_one(&scratch, &loaded, key).await {
                Ok(()) => p.promoted += 1,
                Err(cause) => {
                    p.left += 1;
                    match p.causes.iter_mut().find(|(c, _)| *c == cause) {
                        Some((_, n)) => *n += 1,
                        None => p.causes.push((cause, 1)),
                    }
                }
            }
        }
        p.missing = std::mem::take(&mut self.missing);
        p.help = std::mem::take(&mut self.help);
        Some(p)
    }

    /// The open entry `key` promoted as `promote <entry>` with no `--to` would: to the default target
    /// of its kind, with no field given. An entry the target already holds with this entry's
    /// `**Promoted from:**` line (a run that stopped between the target's `add` and the mark of the
    /// source) is marked, and filed no second time. The step never waits on the project write lock:
    /// a lock held by another writer, a spent budget, or a checkout where the drift guard refuses a
    /// commit, stops it, and every entry after that stays open. A target that is not in git yet takes
    /// nothing ([`not_in_git`]). `Err` is the short cause the entry stays open.
    async fn promote_one(
        &mut self,
        scratch: &Scratch<'_>,
        loaded: &LoadedCollection,
        key: &str,
    ) -> Result<(), String> {
        if let Some(cause) = self.halt {
            return Err(cause.to_string());
        }
        let Some(remaining) = self
            .deadline
            .checked_duration_since(Instant::now())
            .filter(|r| !r.is_zero())
        else {
            return Err(self.stop(BUDGET_SPENT));
        };
        let root = self.place.root;
        let found = scratch
            .entry(loaded, key)
            .map_err(|_| "cannot read the entry".to_string())?;
        let no_target = format!("no target for kind {}", found.kind);
        let to = target_of(root, &found.kind, None).map_err(|_| no_target.clone())?;
        let Some(targets) = target_collections(root, &to) else {
            self.help
                .extend(no_target_text(root, &found.kind, PROMOTE_THERE));
            return Err(no_target);
        };
        let kind = filed_kind(&targets, &found.kind);
        let filed = filed_before(root, &targets, &found, scratch.id);
        let unsettled = match filed {
            Some(entry) => unsettled_for_entry(root, &targets, &entry.rel_path),
            None => self
                .waits
                .entry((to.clone(), kind.to_string()))
                .or_insert_with(|| not_in_git(self.place, &targets, kind))
                .clone()
                .map(|files| {
                    if files.is_empty() {
                        Unsettled::Settled
                    } else {
                        Unsettled::NeedsCommit(files)
                    }
                }),
        };
        match unsettled.map_err(str::to_string)? {
            Unsettled::Settled => {}
            Unsettled::NeedsCommit(waits) => {
                // The view asks for a commit only where the drift guard lets this checkout commit.
                self.ask_branch(remaining).await?;
                self.missing.extend(waits);
                return Err(NOT_IN_GIT.to_string());
            }
            Unsettled::SplitChildMissing(children) => {
                self.help
                    .insert(format!("{SPLIT_CHILD_MISSING}: {}", children.join(", ")));
                return Err(SPLIT_CHILD_MISSING.to_string());
            }
        }
        if let Some(entry) = filed {
            return scratch
                .mark_promoted(loaded, &found, &to, entry.key.as_str())
                .map_err(|_| "cannot mark the scratch entry".to_string());
        }
        // A cold derived index is built by the add below, on a thread that a spent budget cannot
        // cancel: the root view would then outlast the 3000 ms the hook gives it. A later write
        // builds it, and a later root view promotes.
        if !crate::librarian::derived::reader::is_built(root) {
            return Err(self.stop(INDEX_COLD));
        }
        // An entry filed on a spent branch is not committed and stays in a checkout nobody merges:
        // it is better off in scratch, for the next root view on another branch.
        if !self.branch_asked {
            self.ask_branch(remaining).await?;
            if self
                .deadline
                .checked_duration_since(Instant::now())
                .is_none_or(|r| r.is_zero())
            {
                return Err(self.stop(BUDGET_SPENT));
            }
        }
        // Try the lock once: a free one is taken and dropped, a held one stops the step. Once the
        // filing starts, let it complete rather than dropping it mid-flight on timeout: dropping
        // between file creation and commit/mark leaves an untracked target file and an unmarked
        // scratch entry that loops forever on every subsequent root view.
        match crate::cli::write_lock::take_at(
            &self.lock_root,
            Duration::ZERO,
            "box scratch promote",
        )
        .await
        {
            Ok(guard) => drop(guard),
            Err(_) => return Err(self.stop(LOCK_BUSY)),
        }
        let (filed, reason) = match scratch
            .file_in_target(&found, &to, kind, &[], self.place, self.mover)
            .await
        {
            Err(_) => return Err(format!("error writing {to}")),
            Ok(done) => done,
        };
        let target_key = match target_key_of(&filed.stdout, false) {
            Some(key) if filed.code != 2 => key,
            _ => {
                let done = settled(
                    root,
                    scratch,
                    loaded,
                    &found,
                    &to,
                    &filed,
                    &mut self.missing,
                    &mut self.help,
                );
                let refused = refused_by(&to);
                if done.as_ref() == Err(&refused) {
                    // The refusal, then its hint, which often holds the fix.
                    let said = flat(&filed.stdout);
                    let reason = said.strip_prefix("NOT DONE — ").unwrap_or(&said);
                    self.help.insert(format!("{refused}: {reason}"));
                }
                return done;
            }
        };
        if let Some(cause) =
            self.uncommitted_after_add(&targets, kind, &target_key, filed.code, &reason)
        {
            return Err(cause);
        }
        scratch
            .mark_promoted(loaded, &found, &to, &target_key)
            .map_err(|_| "filed, and the scratch entry is not marked".to_string())
    }

    /// Whether an entry of `kind` that `write::add` just filed into one of `targets` failed its
    /// commit step or is still unsettled ([`entry_unsettled`]: neither in `HEAD`, vetoed, nor
    /// covered by a pending batch record). `None` means the scratch source may be marked
    /// `promoted`; `Some(cause)` leaves the source open with that cause.
    fn uncommitted_after_add(
        &mut self,
        targets: &[LoadedCollection],
        kind: &str,
        target_key: &str,
        filed_code: i32,
        reason: &str,
    ) -> Option<String> {
        use crate::librarian::lifecycle::schema::CommitMode;
        if super::guard::is_refusal(reason) {
            self.branch_asked = false;
        }
        let file_name = format!("{target_key}.md");
        let landed = targets.iter().find(|t| {
            t.schema().entry_kinds.iter().any(|k| k == kind)
                && self
                    .place
                    .root
                    .join(&t.node().dir)
                    .join(&file_name)
                    .is_file()
        });
        if let Some(target) = landed {
            let rel = format!("{}/{file_name}", target.node().dir);
            return match entry_unsettled(self.place.root, target, &rel) {
                Ok(Unsettled::Settled) => {
                    // For `CommitMode::Never`, `entry_unsettled` returns `Settled` when no split
                    // child is missing, yet `write::add` can still exit non-zero (for instance an
                    // attach failure). For `NewEntries` and `Batched`, `Settled` means HEAD holds
                    // all files (including `CommitStands`), `boxCommit` is vetoed, or eligible
                    // batch records cover them.
                    (target.schema().commit == CommitMode::Never && filed_code != 0)
                        .then(|| commit_refusal_cause(reason))
                }
                Ok(_) if filed_code != 0 => Some(commit_refusal_cause(reason)),
                Ok(Unsettled::NeedsCommit(missing)) => {
                    self.missing.extend(missing);
                    Some(NOT_IN_GIT.to_string())
                }
                Ok(Unsettled::SplitChildMissing(children)) => {
                    self.help
                        .insert(format!("{SPLIT_CHILD_MISSING}: {}", children.join(", ")));
                    Some(SPLIT_CHILD_MISSING.to_string())
                }
                Err(_) if filed_code != 0 && !reason.trim().is_empty() => {
                    Some(commit_refusal_cause(reason))
                }
                Err(_) => Some(NO_GIT_ANSWER.to_string()),
            };
        }
        (filed_code != 0).then(|| commit_refusal_cause(reason))
    }

    /// Ask the drift guard, once per step, whether this checkout may commit; a refusal stops the step.
    async fn ask_branch(&mut self, wait: Duration) -> Result<(), String> {
        if self.branch_asked {
            return Ok(());
        }
        match branch_cause(self.place.root, wait).await {
            Ok(None) => self.branch_asked = true,
            Ok(Some(cause)) => return Err(self.stop(cause)),
            Err(()) => return Err(self.stop(BUDGET_SPENT)),
        }
        Ok(())
    }

    /// Stop the step for `cause`: every entry after this one stays open with it.
    fn stop(&mut self, cause: &'static str) -> String {
        self.halt = Some(cause);
        cause.to_string()
    }
}

/// The short one-line cause for a promotion whose target commit did not hold the file: the first
/// line of the commit step's reason, or `"not committed"` when it gave none.
fn commit_refusal_cause(reason: &str) -> String {
    let first = reason.lines().next().map(str::trim).unwrap_or_default();
    if first.is_empty() {
        "not committed".to_string()
    } else {
        first.to_string()
    }
}

/// The cause of an entry left open because its target `to` refused it for a reason of its own.
fn refused_by(to: &str) -> String {
    format!("{to} refused it")
}

/// What a non-filing answer `out` of the target's `add` for the entry `found` means for the step:
/// a refusal for a live entry with this title may be the twin another root view filed a moment ago
/// (its `**Promoted from:**` line is this entry's), which marks the source only once
/// [`unsettled_for_entry`] says it is safely landed.
#[allow(clippy::too_many_arguments)]
fn settled(
    root: &Path,
    scratch: &Scratch<'_>,
    loaded: &LoadedCollection,
    found: &Found,
    to: &str,
    out: &Outcome,
    missing: &mut Vec<String>,
    help: &mut BTreeSet<String>,
) -> Result<(), String> {
    if out.stdout.contains("a live entry already has this title") {
        let targets = target_collections(root, to).unwrap_or_default();
        match filed_before(root, &targets, found, scratch.id) {
            Some(entry) => {
                match unsettled_for_entry(root, &targets, &entry.rel_path)
                    .map_err(str::to_string)?
                {
                    Unsettled::Settled => scratch
                        .mark_promoted(loaded, found, to, entry.key.as_str())
                        .map_err(|_| "cannot mark the scratch entry".to_string()),
                    Unsettled::NeedsCommit(waits) => {
                        missing.extend(waits);
                        Err(NOT_IN_GIT.to_string())
                    }
                    Unsettled::SplitChildMissing(children) => {
                        help.insert(format!("{SPLIT_CHILD_MISSING}: {}", children.join(", ")));
                        Err(SPLIT_CHILD_MISSING.to_string())
                    }
                }
            }
            None => Err(format!("{to} holds a live entry with this title")),
        }
    } else {
        Err(refused_by(to))
    }
}

/// The ids of the scratch boxes under `boxes_dir`, sorted: every folder but `own`, [`EXPIRED_LOG`]
/// and a name [`resident::check_session_id`] refuses. A missing or unreadable `boxes_dir` has none.
fn session_box_ids(boxes_dir: &Path, own: Option<&str>) -> Vec<String> {
    let Ok(read) = std::fs::read_dir(boxes_dir) else {
        return Vec::new();
    };
    let mut ids: Vec<String> = read
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|id| {
            id != EXPIRED_LOG && Some(id.as_str()) != own && resident::check_session_id(id).is_ok()
        })
        .collect();
    ids.sort_unstable();
    ids
}

/// [`report_and_expire`] / [`report_only`] for the box of `id`: its open count and what was done,
/// or `None` when the root view says nothing of it. When `expire` is `false` (read-only `--json`),
/// nothing is removed and [`EXPIRED_LOG`] is never written.
fn sweep_one(
    boxes_dir: &Path,
    id: &str,
    liveness: &dyn Fn(&str) -> Liveness,
    now: SystemTime,
    expire: bool,
) -> Option<(usize, ScratchAction)> {
    if matches!(liveness(id), Liveness::Live { .. }) {
        return None;
    }
    let dir = boxes_dir.join(id);
    let newest = match newest_mtime(&dir) {
        Ok(newest) => newest,
        Err(why) => return Some((0, ScratchAction::KeptUnreadable { why })),
    };
    // A clock that puts a file in the future makes it fresh.
    let age = newest.map(|t| now.duration_since(t).unwrap_or_default());
    let fresh = age.is_some_and(|age| age.as_secs() < SCRATCH_FRESH_GUARD_SECS);
    let loaded = match load_collection_dir(&dir, COLLECTION_DIR) {
        Ok(loaded) => loaded,
        Err(_) if fresh => return None,
        Err(e) => {
            return Some((
                0,
                ScratchAction::KeptUnreadable {
                    why: flat(&e.to_string()),
                },
            ))
        }
    };
    let all = rows(&loaded);
    let open: Vec<_> = all.iter().filter(|row| row.live).collect();
    // A `plan` is for the session that wrote it: a later session has nothing to do about it, so it is
    // not counted or listed; expiry still names it.
    let counted = open
        .iter()
        .filter(|row| row.node.meta.entry_kind != PLAN_KIND)
        .count();
    let unparsed = &loaded.node().unparsed;
    let count = counted + unparsed.len();
    // `newest` is `Some` here: the readme loaded.
    let newest = newest?;
    let expires =
        DateTime::<Utc>::from(newest + Duration::from_secs(SCRATCH_TTL_DAYS * 86_400)).date_naive();
    if fresh {
        return (count > 0).then_some((count, ScratchAction::Listed { expires }));
    }
    if count == 0 {
        if !expire {
            return None;
        }
        // A box with entries stays, unlisted, for the documented 14 days: closed entries and their
        // reasons stay auditable, and a session resumed the next day finds its open plan. An empty
        // box (no entries at all) can be removed once past the fresh guard.
        let old = age.unwrap_or_default().as_secs() >= SCRATCH_TTL_DAYS * 86_400;
        if !all.is_empty() && !old {
            return None;
        }
        let done = if open.is_empty() {
            ScratchAction::RemovedTerminal
        } else {
            ScratchAction::RemovedPlansOnly
        };
        return Some((0, remove_box(&dir, done)));
    }
    if age.unwrap_or_default().as_secs() < SCRATCH_TTL_DAYS * 86_400 {
        return Some((count, ScratchAction::Listed { expires }));
    }
    // A file that does not parse cannot be named in the log, so its box is never dropped.
    if !unparsed.is_empty() {
        return Some((
            count,
            ScratchAction::KeptUnreadable {
                why: format!(
                    "{} files do not parse: {}",
                    unparsed.len(),
                    unparsed.join(", ")
                ),
            },
        ));
    }
    if !expire {
        return Some((count, ScratchAction::Listed { expires }));
    }
    let date = DateTime::<Utc>::from(now).date_naive();
    let lines: String = open
        .iter()
        .map(|row| {
            format!(
                "{date}\t{id}\t{}\t{}\t{}\n",
                row.node.key,
                flat(&row.node.meta.entry_kind),
                flat(&row.node.meta.title)
            )
        })
        .collect();
    if let Err(e) = append_synced(&boxes_dir.join(EXPIRED_LOG), &lines) {
        return Some((
            count,
            ScratchAction::KeptCannotLog {
                why: flat(&e.to_string()),
            },
        ));
    }
    Some((
        count,
        remove_box(
            &dir,
            ScratchAction::Expired {
                dropped: open.len(),
            },
        ),
    ))
}

/// `done` when `dir` is removed (or another sweep removed it first), else why it is kept.
fn remove_box(dir: &Path, done: ScratchAction) -> ScratchAction {
    match std::fs::remove_dir_all(dir) {
        Ok(()) => done,
        Err(_) if dir.symlink_metadata().is_err() => done,
        Err(e) => ScratchAction::KeptCannotRemove {
            why: flat(&format!("{}: {e}", dir.display())),
        },
    }
}

/// Append `text` to `log` and wait until it is on disk.
fn append_synced(log: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write as _;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)?;
    file.write_all(text.as_bytes())?;
    file.flush()?;
    file.sync_data()
}

/// The latest modification time of any file below `dir`, at any depth (a folder's own time is not
/// counted; a link counts as a file and is not followed); `None` when it holds no file.
fn newest_mtime(dir: &Path) -> Result<Option<SystemTime>, String> {
    let read = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut newest = None;
    for entry in read {
        let entry = entry.map_err(|e| format!("{}: {e}", dir.display()))?;
        let path = entry.path();
        let kind = entry
            .file_type()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let time = if kind.is_dir() {
            newest_mtime(&path)?
        } else {
            let meta = path
                .symlink_metadata()
                .and_then(|m| m.modified())
                .map_err(|e| format!("{}: {e}", path.display()))?;
            Some(meta)
        };
        newest = newest.max(time);
    }
    Ok(newest)
}

/// `text` on one line: every run of whitespace, a tab or a newline included, is one space.
fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The root view's lines of the scratch boxes of other sessions: every line of a box the sweep
/// removed or kept, in the order given, then the [`SCRATCH_LISTED_SHOWN`] listed boxes that expire
/// soonest and one line that counts the rest (`--json` lists them all).
pub(super) fn scratch_text(lines: &[ScratchLine]) -> String {
    let mut listed: Vec<(&ScratchLine, NaiveDate)> = Vec::new();
    let mut text = String::new();
    for line in lines {
        let id = &line.session;
        let id8 = Session::short_label(id);
        let said = match &line.action {
            ScratchAction::Listed { expires } => {
                listed.push((line, *expires));
                continue;
            }
            ScratchAction::RemovedPlansOnly => continue,
            ScratchAction::RemovedTerminal => format!("removed {id8} (every entry was terminal)"),
            ScratchAction::Expired { dropped } => format!(
                "removed {id8}, dropped {dropped} open entries (named in boxes/{EXPIRED_LOG})"
            ),
            ScratchAction::KeptCannotLog { why } => format!(
                "kept {id8}: cannot write {EXPIRED_LOG} ({})",
                flat(why)
            ),
            ScratchAction::KeptUnreadable { why } => format!(
                "kept {id8}: cannot read it ({}); fix or remove its folder by hand ({} scratch --session {id} list)",
                flat(why),
                super::box_command()
            ),
            ScratchAction::KeptCannotRemove { why } => format!(
                "kept {id8}: cannot remove it ({}); remove its folder by hand",
                flat(why)
            ),
        };
        let _ = writeln!(text, "scratch: {said}");
    }
    listed.sort_by(|(a, a_expires), (b, b_expires)| {
        a_expires
            .cmp(b_expires)
            .then_with(|| a.session.cmp(&b.session))
    });
    for (line, expires) in listed.iter().take(SCRATCH_LISTED_SHOWN) {
        let id = &line.session;
        let id8 = Session::short_label(id);
        let _ = writeln!(
            text,
            "scratch: {id8} {} open, expires {expires} ({} scratch --session {id} list)",
            line.open,
            super::box_command()
        );
    }
    if let Some(more) = listed
        .len()
        .checked_sub(SCRATCH_LISTED_SHOWN)
        .filter(|n| *n > 0)
    {
        let _ = writeln!(
            text,
            "scratch: {more} more boxes of other sessions with open entries ({} --json)",
            super::box_command()
        );
    }
    text
}

/// A box of the session `id` in its folder `dir` with one open entry `title`, made by the real
/// `add`: for the tests of the views that report scratch boxes.
#[cfg(test)]
pub(super) fn add_for_test(dir: &Path, id: &str, title: &str) {
    let scratch = Scratch {
        dir,
        id,
        own: true,
        json: false,
        today: Utc::now().date_naive(),
    };
    let args = ["--title".to_string(), title.to_string()];
    let out = scratch.add(&args, &mut "".as_bytes(), None).unwrap();
    assert_eq!(out.code, 0, "{out:?}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::boxes::tests::Repo;
    use crate::cli::boxes::verb_slot::{README_WORDS, READ_WORDS};
    use crate::librarian::lifecycle::collection::load_collection_dir;
    use crate::librarian::lifecycle::schema::Lifetime;

    /// A checkout, and a resident root outside it.
    struct T {
        checkout: Repo,
        resident: tempfile::TempDir,
    }

    /// `--help` and `-h` each print the usage of `scratch`, wherever they stand among its words, and
    /// the call acts on nothing: no entry is added.
    // mutation: drop `-h` from `run_in`.
    #[tokio::test]
    async fn both_help_words_print_the_usage_and_add_nothing() {
        let t = T::new();
        for word in ["--help", "-h"] {
            let out = t
                .call(&session("s-help"), &["add", "--title", "X", word], "")
                .await;
            assert_eq!(out.code, 0, "{out:?}");
            assert_eq!(out.stdout, USAGE, "{word}");
        }
        let listed = t.call(&session("s-help"), &["list"], "").await;
        assert!(!listed.stdout.contains("X"), "{listed:?}");
    }

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, 29).unwrap()
    }

    fn session(id: &str) -> Session {
        Session::new(Some(id.to_string()), None)
    }

    impl T {
        fn new() -> T {
            T {
                checkout: Repo::new(),
                resident: tempfile::tempdir().unwrap(),
            }
        }

        /// The scratch folder of the session `id`.
        fn dir(&self, id: &str) -> PathBuf {
            resident::scratch_dir_under(self.checkout.path(), self.resident.path(), id).unwrap()
        }

        fn entry_path(&self, id: &str, key: &str) -> PathBuf {
            self.dir(id).join(COLLECTION_DIR).join(format!("{key}.md"))
        }

        /// `codescout box scratch <words>` as `session`, with `stdin`.
        async fn call(&self, session: &Session, words: &[&str], stdin: &str) -> Outcome {
            let words: Vec<String> = words.iter().map(|w| w.to_string()).collect();
            let dir_in =
                |root: &Path, id: &str| resident::scratch_dir_under(root, self.resident.path(), id);
            let rec = Recorder::none();
            let place = Place {
                root: self.checkout.path(),
                cwd: self.checkout.path(),
                dir_in: &dir_in,
                rec: &rec,
                today: today(),
            };
            run_in(&words, false, false, session, &mut stdin.as_bytes(), &place).await
        }

        /// [`T::call`] with `--json`.
        async fn call_json(&self, session: &Session, words: &[&str]) -> Outcome {
            let words: Vec<String> = words.iter().map(|w| w.to_string()).collect();
            let dir_in =
                |root: &Path, id: &str| resident::scratch_dir_under(root, self.resident.path(), id);
            let rec = Recorder::none();
            let place = Place {
                root: self.checkout.path(),
                cwd: self.checkout.path(),
                dir_in: &dir_in,
                rec: &rec,
                today: today(),
            };
            run_in(&words, false, true, session, &mut "".as_bytes(), &place).await
        }

        /// [`T::call_json`] with `stdin`.
        async fn call_json_stdin(&self, session: &Session, words: &[&str], stdin: &str) -> Outcome {
            let words: Vec<String> = words.iter().map(|w| w.to_string()).collect();
            let dir_in =
                |root: &Path, id: &str| resident::scratch_dir_under(root, self.resident.path(), id);
            let rec = Recorder::none();
            let place = Place {
                root: self.checkout.path(),
                cwd: self.checkout.path(),
                dir_in: &dir_in,
                rec: &rec,
                today: today(),
            };
            run_in(&words, false, true, session, &mut stdin.as_bytes(), &place).await
        }

        /// `add --title <title>` as `id`; the key it printed.
        async fn add(&self, id: &str, title: &str) -> String {
            let out = self
                .call(&session(id), &["add", "--title", title], "")
                .await;
            assert_eq!(out.code, 0, "{out:?}");
            out.stdout.lines().next().unwrap().to_string()
        }

        fn loaded(&self, id: &str) -> LoadedCollection {
            load_collection_dir(&self.dir(id), COLLECTION_DIR).unwrap()
        }

        fn git_status(&self) -> String {
            self.git(&["status", "--porcelain", "--untracked-files=all"])
        }

        /// An opted-in checkout, every file committed: what a real `add` of the checkout needs.
        fn commit_all(&self) {
            self.checkout
                .write(".gitignore", "/.codescout/derived.db*\n");
            self.git(&["add", "-A"]);
            self.git(&[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.com",
                "commit",
                "-q",
                "-m",
                "fixture",
            ]);
        }

        fn git(&self, args: &[&str]) -> String {
            let mut cmd = std::process::Command::new("git");
            cmd.args(["-c", "commit.gpgsign=false"])
                .args(args)
                .current_dir(self.checkout.path());
            for var in crate::util::git_env::GIT_REDIRECTING_ENV {
                cmd.env_remove(var);
            }
            let out = cmd.output().unwrap();
            assert!(out.status.success(), "{out:?}");
            String::from_utf8(out.stdout).unwrap()
        }
    }

    fn status_of(t: &T, id: &str, key: &str) -> String {
        let loaded = t.loaded(id);
        let node = loaded.node();
        let entry = node.entries.iter().find(|e| e.key.as_str() == key).unwrap();
        entry.meta.status.clone()
    }

    /// The text of the entry `key` of the box of `id`.
    fn text_of_entry(t: &T, id: &str, key: &str) -> String {
        std::fs::read_to_string(t.entry_path(id, key)).unwrap()
    }

    /// The body of the entry `key` of the box of `id`.
    fn body_of_entry(t: &T, id: &str, key: &str) -> String {
        frontmatter::parse(&text_of_entry(t, id, key))
            .unwrap()
            .1
            .trim()
            .to_string()
    }

    /// `(key, entry_kind, title)` of every entry of the box of `id`, by kind.
    fn entries_of(t: &T, id: &str) -> Vec<(String, String, String)> {
        let mut entries: Vec<_> = t
            .loaded(id)
            .node()
            .entries
            .iter()
            .map(|e| {
                (
                    e.key.to_string(),
                    e.meta.entry_kind.clone(),
                    e.meta.title.clone(),
                )
            })
            .collect();
        entries.sort_by(|a, b| a.1.cmp(&b.1));
        entries
    }

    /// An entry of `kind` with the body `body` in the box of `id`; its key.
    async fn add_body(t: &T, id: &str, kind: &str, title: &str, body: &str) -> String {
        let args = [
            "add", "--kind", kind, "--title", title, "--text", "body", "-",
        ];
        let out = t.call(&session(id), &args, body).await;
        assert_eq!(out.code, 0, "{out:?}");
        out.stdout.lines().next().unwrap().to_string()
    }

    const MOVED_KINDS: [&str; 6] = ["friction", "note", "question", "residual", "ruling", "todo"];

    // mutation: change the kind on the way, drop the label prefix or the handoff line, leave the
    // source open, close it `dropped`, or commit or write anything in the checkout.
    #[tokio::test]
    async fn handoff_moves_the_open_entries_to_the_target_under_their_kinds() {
        let t = T::new();
        t.commit_all();
        let head = t.git(&["rev-parse", "HEAD"]);
        let mut keys = Vec::new();
        for kind in MOVED_KINDS {
            let title = format!("T {kind}");
            keys.push(add_body(&t, "child", kind, &title, "What happened.\n").await);
        }
        let closed = t.add("child", "Done already").await;
        t.call(&session("child"), &["close", &closed, "done"], "")
            .await;

        let args = ["handoff", "--to", "parent", "--label", "wt-x"];
        let out = t.call(&session("child"), &args, "").await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout
                .starts_with("handed off 6 entries to session parent\n"),
            "{out:?}"
        );

        let held = entries_of(&t, "parent");
        assert_eq!(
            held.iter().map(|e| e.1.as_str()).collect::<Vec<_>>(),
            MOVED_KINDS,
            "{held:?}"
        );
        for ((to_key, kind, title), from_key) in held.iter().zip(&keys) {
            assert_eq!(title, &format!("[wt-x] T {kind}"));
            assert_eq!(status_of(&t, "parent", to_key), "open");
            assert_eq!(
                body_of_entry(&t, "parent", to_key),
                format!("**Handed off from:** `wt-x` (`child`, `{from_key}`)\n\nWhat happened.")
            );
            assert_eq!(status_of(&t, "child", from_key), "done");
            let source = text_of_entry(&t, "child", from_key);
            assert!(
                source.contains(&format!(
                    "## Closed\n\nHanded off to session parent as {to_key}.\n"
                )),
                "{source}"
            );
        }
        assert_eq!(t.git_status(), "");
        assert_eq!(t.git(&["rev-parse", "HEAD"]), head);
        let record = std::fs::read_to_string(t.dir("parent").join(CHECKOUT_RECORD)).unwrap();
        assert_eq!(
            record.trim_end(),
            resident::checkout_id(t.checkout.path()).unwrap()
        );
    }

    // mutation: copy a plan, close it, or leave it out of `plans_open`.
    #[tokio::test]
    async fn handoff_leaves_an_open_plan_where_it_is() {
        let t = T::new();
        let plan = add_body(&t, "child", "plan", "The task", "Steps.\n").await;
        add_body(&t, "child", "note", "A fact", "").await;
        let before = text_of_entry(&t, "child", &plan);

        let out = t
            .call_json(&session("child"), &["handoff", "--to", "parent"])
            .await;
        assert_eq!(out.code, 0, "{out:?}");
        let answer: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(answer["done"], json!(true));
        assert_eq!(answer["from"], json!("child"));
        assert_eq!(answer["to"], json!("parent"));
        assert_eq!(answer["plans_open"], json!([plan]));
        assert_eq!(answer["skipped"], json!([]));
        assert_eq!(answer["moved"].as_array().unwrap().len(), 1, "{answer}");
        assert_eq!(answer["moved"][0]["kind"], json!("note"));
        assert_eq!(text_of_entry(&t, "child", &plan), before);
        let held = entries_of(&t, "parent");
        assert_eq!(held.len(), 1, "{held:?}");
        assert_eq!(held[0].2, "A fact");
        assert_eq!(json!(held[0].0), answer["moved"][0]["to_key"]);
        // An entry with no body is the handoff line alone.
        let from_key = answer["moved"][0]["from_key"].as_str().unwrap();
        assert_eq!(
            body_of_entry(&t, "parent", &held[0].0),
            format!("**Handed off from:** `child` (`{from_key}`)")
        );
        let text = t
            .call(&session("child"), &["handoff", "--to", "parent"], "")
            .await;
        assert_eq!(
            text.stdout,
            format!("nothing to hand off to session parent: no open entry to move\n1 open plan not moved: {plan}\n")
        );
    }

    // mutation: make the target box before there is an entry to put in it, or refuse a session
    // that has no box.
    #[tokio::test]
    async fn handoff_with_nothing_to_move_makes_no_target_box() {
        let t = T::new();
        let out = t
            .call_json(&session("empty"), &["handoff", "--to", "parent"])
            .await;
        assert_eq!(out.code, 0, "{out:?}");
        let answer: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(
            answer,
            json!({
                "done": true,
                "from": "empty",
                "to": "parent",
                "moved": [],
                "skipped": [],
                "plans_open": [],
                "note": "nothing to hand off: session empty has no scratch box",
            })
        );
        add_body(&t, "child", "plan", "The task", "").await;
        let out = t
            .call(&session("child"), &["handoff", "--to", "parent"], "")
            .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(!t.dir("parent").exists(), "{out:?}");
        assert!(!t.dir("empty").exists());
    }

    // mutation: write the entry again, leave the source open, or look for the labelled form of the
    // handoff line only.
    #[tokio::test]
    async fn a_handoff_run_again_writes_no_second_entry_and_closes_the_source() {
        for label in [&["--label", "wt-x"][..], &[]] {
            let t = T::new();
            let key = add_body(&t, "child", "note", "A fact", "Body.\n").await;
            let open = text_of_entry(&t, "child", &key);
            let args = [&["handoff", "--to", "parent"][..], label].concat();
            let out = t.call(&session("child"), &args, "").await;
            assert_eq!(out.code, 0, "{out:?}");
            let held = entries_of(&t, "parent");
            // The state of a run that stopped between the write and the close.
            std::fs::write(t.entry_path("child", &key), &open).unwrap();
            // The target closing its copy does not bring a second one.
            t.call(&session("parent"), &["close", &held[0].0, "done"], "")
                .await;

            let out = t.call_json(&session("child"), &args).await;
            assert_eq!(out.code, 0, "{out:?}");
            let answer: Value = serde_json::from_str(&out.stdout).unwrap();
            assert_eq!(answer["moved"], json!([]), "{label:?}");
            assert_eq!(
                answer["skipped"],
                json!([{"from_key": key, "to_key": held[0].0, "kind": "note"}]),
                "{label:?}"
            );
            assert_eq!(entries_of(&t, "parent"), held, "{label:?}");
            assert_eq!(status_of(&t, "child", &key), "done");
        }
    }

    // mutation: take the source checkout in place of `--to-project`, or record the source in the
    // target box.
    #[tokio::test]
    async fn handoff_to_another_project_writes_the_box_of_that_checkout() {
        let t = T::new();
        let other = Repo::new();
        add_body(&t, "child", "todo", "Follow up", "").await;
        let dest = other.path().to_str().unwrap();
        // The same session id in another repository is another box.
        let args = ["handoff", "--to", "child", "--to-project", dest];
        let out = t.call(&session("child"), &args, "").await;
        assert_eq!(out.code, 0, "{out:?}");
        let dir = resident::scratch_dir_under(other.path(), t.resident.path(), "child").unwrap();
        assert_ne!(dir, t.dir("child"));
        let held = load_collection_dir(&dir, COLLECTION_DIR).unwrap();
        assert_eq!(held.node().entries.len(), 1);
        assert_eq!(held.node().entries[0].meta.entry_kind, "todo");
        assert_eq!(
            std::fs::read_to_string(dir.join(CHECKOUT_RECORD))
                .unwrap()
                .trim_end(),
            resident::checkout_id(other.path()).unwrap()
        );
    }

    // mutation: accept a missing or unsafe `--to`, the box of the source itself (also named through
    // `--to-project`), or a `--to-project` that is no checkout.
    #[tokio::test]
    async fn handoff_refuses_a_target_it_cannot_take() {
        let t = T::new();
        let key = add_body(&t, "child", "note", "A fact", "").await;
        let here = t.checkout.path().to_str().unwrap().to_string();
        let outside = tempfile::tempdir().unwrap();
        let outside = outside.path().to_str().unwrap().to_string();
        let cases: [(&[&str], &str); 6] = [
            (&["handoff"], "handoff needs the session"),
            (&["handoff", "--to"], "`--to` needs a value"),
            (
                &["handoff", "--to", "../up"],
                "not one plain path component",
            ),
            (&["handoff", "--to", "child"], "are the same"),
            (
                &["handoff", "--to", "child", "--to-project", &here],
                "are the same",
            ),
            (
                &["handoff", "--to", "parent", "--to-project", &outside],
                "is not a folder of a git checkout",
            ),
        ];
        for (args, why) in cases {
            let out = t.call(&session("child"), args, "").await;
            assert_eq!(out.code, 2, "{args:?} {out:?}");
            assert!(out.stdout.contains(why), "{args:?} {out:?}");
        }
        assert_eq!(status_of(&t, "child", &key), "open");
        assert!(!t.dir("parent").exists());
    }

    // mutation: keep the control characters or backticks of a label, or prefix a title that has
    // the label already.
    #[tokio::test]
    async fn a_label_is_one_line_and_is_not_prefixed_twice() {
        let t = T::new();
        add_body(&t, "child", "note", "[wt x] A fact", "").await;
        let args = ["handoff", "--to=parent", "--label", " wt`\n x "];
        let out = t.call(&session("child"), &args, "").await;
        assert_eq!(out.code, 0, "{out:?}");
        let held = entries_of(&t, "parent");
        assert_eq!(held[0].2, "[wt x] A fact");
        assert!(
            body_of_entry(&t, "parent", &held[0].0).starts_with("**Handed off from:** `wt x` ("),
            "{held:?}"
        );
    }

    // mutation: match the handoff line without the source session, or without its key.
    #[tokio::test]
    async fn a_handoff_tells_apart_the_sources_and_keys_of_alike_entries() {
        let t = T::new();
        add_body(&t, "child-a", "note", "Same", "Body.\n").await;
        add_body(&t, "child-b", "note", "Same", "Body.\n").await;
        for child in ["child-a", "child-b"] {
            let args = ["handoff", "--to", "parent"];
            let out = t.call(&session(child), &args, "").await;
            assert_eq!(out.code, 0, "{out:?}");
        }
        assert_eq!(entries_of(&t, "parent").len(), 2);
        add_body(&t, "child-a", "note", "Other", "Body.\n").await;
        let out = t
            .call_json(&session("child-a"), &["handoff", "--to", "parent"])
            .await;
        let answer: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(answer["moved"].as_array().unwrap().len(), 1, "{answer}");
        assert_eq!(entries_of(&t, "parent").len(), 3);
    }

    /// A key is free again once its box is removed: the entry that takes it is another entry, and
    /// closing it as "already there" would lose it.
    // mutation: match on the handoff line alone, or on it and the title.
    #[tokio::test]
    async fn a_new_entry_under_a_freed_key_is_handed_off() {
        for (kind, body) in [("note", "Second.\n"), ("note", ""), ("todo", "First.\n")] {
            let t = T::new();
            let args = ["handoff", "--to", "parent"];
            let first = add_body(&t, "child", "note", "Flaky test", "First.\n").await;
            t.call(&session("child"), &args, "").await;
            let out = t.call(&session("child"), &["end"], "").await;
            assert_eq!(out.code, 0, "{out:?}");
            let second = add_body(&t, "child", kind, "Flaky test", body).await;
            assert_eq!(first, second, "the fixture needs the same key");

            let out = t.call_json(&session("child"), &args).await;
            let answer: Value = serde_json::from_str(&out.stdout).unwrap();
            assert_eq!(answer["skipped"], json!([]), "{kind} {body:?}");
            let to_key = answer["moved"][0]["to_key"].as_str().unwrap();
            assert_eq!(entries_of(&t, "parent").len(), 2, "{kind} {body:?}");
            assert!(
                body_of_entry(&t, "parent", to_key).ends_with(body.trim()),
                "{kind} {body:?}"
            );
        }
    }

    // mutation: compare the whole body of the target, so its closing reason makes a second copy.
    #[tokio::test]
    async fn a_copy_the_target_closed_with_a_reason_is_still_the_copy() {
        let t = T::new();
        let args = ["handoff", "--to", "parent"];
        let key = add_body(&t, "child", "note", "A fact", "Body.\n").await;
        let open = text_of_entry(&t, "child", &key);
        t.call(&session("child"), &args, "").await;
        std::fs::write(t.entry_path("child", &key), &open).unwrap();
        let held = entries_of(&t, "parent");
        let close = ["close", &held[0].0, "done", "--text", "reason", "-"];
        let out = t.call(&session("parent"), &close, "Seen.\n").await;
        assert_eq!(out.code, 0, "{out:?}");

        let out = t.call(&session("child"), &args, "").await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(entries_of(&t, "parent"), held);
        assert_eq!(status_of(&t, "child", &key), "done");
    }

    // mutation: close the source before the target holds the entry, stop at the first entry that
    // cannot move, or drop the note of a file that does not parse.
    #[tokio::test]
    async fn an_entry_that_cannot_move_stays_open_and_the_others_move() {
        let t = T::new();
        t.add("parent", "Theirs").await;
        let readme = t.dir("parent").join(COLLECTION_DIR).join("readme.md");
        let schema = std::fs::read_to_string(&readme).unwrap();
        std::fs::write(&readme, schema.replace("- note\n", "")).unwrap();
        let note = add_body(&t, "child", "note", "A fact", "").await;
        let todo = add_body(&t, "child", "todo", "Follow up", "").await;
        std::fs::write(
            t.entry_path("child", "2026-11-29-broken"),
            "---\n: [\n---\n",
        )
        .unwrap();

        let out = t
            .call(&session("child"), &["handoff", "--to", "parent"], "")
            .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE"), "{out:?}");
        assert!(out.stdout.contains(&note), "{out:?}");
        assert!(out.stdout.contains("handed off 1 entry"), "{out:?}");
        assert!(out.stdout.contains("does not parse"), "{out:?}");
        assert_eq!(status_of(&t, "child", &note), "open");
        assert_eq!(status_of(&t, "child", &todo), "done");
        // Nothing moves this time, and there is still an entry to move.
        let out = t
            .call(&session("child"), &["handoff", "--to", "parent"], "")
            .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(!out.stdout.contains("nothing to hand off"), "{out:?}");
    }

    // mutation: take a relative `--to-project` from the source checkout in place of the cwd.
    #[tokio::test]
    async fn a_relative_to_project_starts_at_the_folder_of_the_call() {
        let t = T::new();
        let other = Repo::new();
        add_body(&t, "child", "note", "A fact", "").await;
        let cwd = other.path().join("sub");
        std::fs::create_dir(&cwd).unwrap();
        let dir_in =
            |root: &Path, id: &str| resident::scratch_dir_under(root, t.resident.path(), id);
        let rec = Recorder::none();
        let place = Place {
            root: t.checkout.path(),
            cwd: &cwd,
            dir_in: &dir_in,
            rec: &rec,
            today: today(),
        };
        let words: Vec<String> = ["handoff", "--to", "parent", "--to-project", ".."]
            .map(String::from)
            .into();
        let child = session("child");
        let out = run_in(&words, false, false, &child, &mut "".as_bytes(), &place).await;
        assert_eq!(out.code, 0, "{out:?}");
        let dir = resident::scratch_dir_under(other.path(), t.resident.path(), "parent").unwrap();
        assert!(dir.join(COLLECTION_DIR).is_dir(), "{out:?}");
        assert!(!t.dir("parent").exists());
    }

    /// `--session` names the source: the entries of a finished session move, and two entries of one
    /// title both arrive.
    // mutation: take the box of the caller as the source, or overwrite the entry of the same key.
    #[tokio::test]
    async fn handoff_of_another_session_keeps_entries_of_one_title_apart() {
        let t = T::new();
        add_body(&t, "child", "note", "Same", "one\n").await;
        t.add("parent", "Same").await;
        let args = ["--session", "child", "handoff", "--to", "parent"];
        let out = t.call(&session("caller"), &args, "").await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(entries_of(&t, "parent").len(), 2);
        assert!(!t.dir("caller").exists());
    }

    /// The line `add` of a friction or residual appends where the checkout has no target for it.
    const NO_FRICTION_TARGET: &str = "no target for friction here: promote it with --to <box>/<collection>, or set [roles] frictions = \"<box>/<collection>\" in .codescout/box/roles.toml";

    // mutation: say it for a note, say it where the target exists, or leave it out where it does
    // not.
    #[tokio::test]
    async fn add_of_a_friction_says_when_the_checkout_has_no_target_for_it() {
        let t = T::new();
        let note = t.call(&session("s-1"), &["add", "--title", "N"], "").await;
        assert!(!note.stdout.contains("no target"), "{note:?}");
        let args = ["add", "--kind", "friction", "--title", "F"];
        let out = t.call(&session("s-1"), &args, "").await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.contains(NO_FRICTION_TARGET), "{out:?}");
        // A residual names its own role.
        let out = t
            .call(
                &session("s-1"),
                &["add", "--kind", "residual", "--title", "R"],
                "",
            )
            .await;
        assert!(out.stdout.contains("no target for residual here: promote it with --to <box>/<collection>, or set [roles] residuals = "), "{out:?}");
        // A collection of the bare name is a target; so is a role.
        t.checkout.write(
            "docs/boxes/quality/frictions/readme.md",
            "---\ntitle: C\nlifetime: ledger\nentry_kinds: [friction]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\nThe readme body.\n",
        );
        let out = t.call(&session("s-2"), &args, "").await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(!out.stdout.contains("no target"), "{out:?}");
    }

    // mutation: refuse in `add`'s unknown-box words, which name neither the role file nor `--to`.
    #[tokio::test]
    async fn promote_with_no_target_names_the_role_file_and_the_to_form() {
        let t = T::new();
        let key = t
            .call(
                &session("s-1"),
                &["add", "--kind", "friction", "--title", "F"],
                "",
            )
            .await
            .stdout
            .lines()
            .next()
            .unwrap()
            .to_string();
        let out = t.call(&session("s-1"), &["promote", &key], "").await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains(NO_FRICTION_TARGET), "{out:?}");
        assert_eq!(status_of(&t, "s-1", &key), "open");
    }

    // mutation: write the entry under the checkout root instead of the resident folder.
    #[tokio::test]
    async fn add_writes_outside_the_checkout_and_git_status_is_clean() {
        let t = T::new();
        let key = t.add("s-1", "First note").await;
        assert_eq!(key, "2026-11-29-first-note");
        let file = t.entry_path("s-1", &key);
        assert!(file.is_file(), "{file:?}");
        let repo = t.checkout.path().canonicalize().unwrap();
        let resident = t.resident.path().canonicalize().unwrap();
        assert!(
            file.starts_with(
                resident
                    .join(repo.file_name().unwrap())
                    .join("boxes/s-1/docs/boxes/scratch")
            ),
            "{file:?}"
        );
        assert!(!file.starts_with(&repo), "{file:?}");
        assert_eq!(t.git_status(), "", "the checkout is untouched");
        assert_eq!(t.loaded("s-1").node().entries.len(), 1);
    }

    // mutation: render the readme without the template's `lifetime`, or with a problem the loader
    // reports.
    #[tokio::test]
    async fn the_first_add_creates_the_box_from_the_template() {
        let t = T::new();
        let out = t.call(&session("s-1"), &["add", "--title", "A"], "").await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout.contains("made the scratch box of session s-1"),
            "the first add says it made the box: {out:?}"
        );
        let readme =
            std::fs::read_to_string(t.dir("s-1").join(COLLECTION_DIR).join("readme.md")).unwrap();
        assert!(readme.contains("\nlifetime: scratch\n"), "{readme}");
        assert!(readme.contains("\ntemplate: scratch\n"), "{readme}");
        assert!(readme.contains("# Scratch: session s-1\n"), "{readme}");
        let loaded = t.loaded("s-1");
        assert!(
            loaded.tree.problems.is_empty(),
            "{:?}",
            loaded.tree.problems
        );
        assert_eq!(loaded.schema().lifetime, Lifetime::Scratch);
        // The second add does not say it again.
        let again = t.call(&session("s-1"), &["add", "--title", "B"], "").await;
        assert!(!again.stdout.contains("made the scratch box"), "{again:?}");
    }

    #[tokio::test]
    async fn a_subagent_with_the_same_id_writes_into_the_same_box() {
        let t = T::new();
        let parent = t.add("s-1", "From the parent").await;
        let child = t.add("s-1", "From the subagent").await;
        assert_ne!(parent, child);
        let boxes: Vec<_> = std::fs::read_dir(t.dir("s-1").parent().unwrap())
            .unwrap()
            .collect();
        assert_eq!(boxes.len(), 1, "one box: {boxes:?}");
        let loaded = t.loaded("s-1");
        let mut keys: Vec<&str> = loaded
            .node()
            .entries
            .iter()
            .map(|e| e.key.as_str())
            .collect();
        keys.sort_unstable();
        let mut want = [parent.as_str(), child.as_str()];
        want.sort_unstable();
        assert_eq!(keys, want);
    }

    // mutation: overwrite the file of the same key (atomic_write), or refuse the second add.
    #[tokio::test]
    async fn two_adds_in_the_same_second_give_two_keys() {
        let t = T::new();
        let first = t.add("s-1", "Same title").await;
        let second = t.add("s-1", "Same title").await;
        let third = t.add("s-1", "Same title").await;
        assert_eq!(first, "2026-11-29-same-title");
        assert_eq!(second, "2026-11-29-same-title-2");
        assert_eq!(third, "2026-11-29-same-title-3");
        for key in [&first, &second, &third] {
            assert!(t.entry_path("s-1", key).is_file(), "{key}");
        }
        let loaded = t.loaded("s-1");
        assert!(
            loaded.tree.problems.is_empty(),
            "{:?}",
            loaded.tree.problems
        );
        assert_eq!(loaded.node().entries.len(), 3);
    }

    #[tokio::test]
    async fn a_codex_session_gets_its_root_sessions_box() {
        let t = T::new();
        let codex = Session::from_ids(None, Some("abc-123".to_string()), None);
        let id = codex.id.clone().unwrap();
        let out = t.call(&codex, &["add", "--title", "From codex"], "").await;
        assert_eq!(out.code, 0, "{out:?}");
        let key = out.stdout.lines().next().unwrap();
        assert!(t.entry_path(&id, key).is_file(), "box named by {id}");
        assert_eq!(
            t.dir(&id).file_name().unwrap().to_str().unwrap(),
            "_codex-abc-123"
        );
    }

    /// Breaks if a scratch `add` reads the date as a title or as a second loose word, or says nothing
    /// of why the date is dropped: the agent then believes the entry will come back on that day.
    #[tokio::test]
    async fn add_with_a_revisit_by_says_a_scratch_entry_has_no_date_and_keeps_the_title() {
        let t = T::new();
        for words in [
            &["add", "--revisit_by", "2027-01-01", "--title", "T"][..],
            &["add", "--title", "T", "--revisit_by=2027-01-01"][..],
            &["add", "--title", "T", "--revisit-by", "2027-01-01"][..],
        ] {
            let out = t.call(&session("s-1"), words, "").await;
            assert_eq!(out.code, 0, "{words:?}: {out:?}");
            let ignored: Vec<&str> = out
                .stdout
                .lines()
                .filter(|l| l.starts_with("note: ignored"))
                .collect();
            assert_eq!(ignored.len(), 1, "{words:?}: {out:?}");
            assert!(
                ignored[0].starts_with(
                    "note: ignored `--revisit_by 2027-01-01`: a scratch entry has no revisit and expires 14 days after the session stops"
                ),
                "{words:?}: {}",
                ignored[0]
            );
            assert!(
                ignored[0].contains("codescout box <box> add --status"),
                "the note names the way to keep a date: {}",
                ignored[0]
            );
            let key = out.stdout.lines().next().unwrap();
            let text = std::fs::read_to_string(t.entry_path("s-1", key)).unwrap();
            assert!(text.contains("\ntitle: T\n"), "{words:?}: {text}");
        }
        // A flag with no value is ignored, as it is for every other flag.
        let out = t
            .call(
                &session("s-1"),
                &["add", "--title", "U", "--revisit_by"],
                "",
            )
            .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout
                .contains("note: `--revisit_by` had no value; ignored"),
            "{out:?}"
        );
    }

    /// Breaks if a scratch `add` takes the event of `--revisit_when` for a title or a second loose
    /// word, or names `--revisit_by` in the note: the agent would copy the wrong flag into `box add`.
    #[tokio::test]
    async fn add_with_a_revisit_when_says_a_scratch_entry_has_no_revisit_and_keeps_the_title() {
        let t = T::new();
        for words in [
            &[
                "add",
                "--revisit_when",
                "the Windows host is up",
                "--title",
                "T",
            ][..],
            &[
                "add",
                "--title",
                "T",
                "--revisit_when=the Windows host is up",
            ][..],
            &[
                "add",
                "--title",
                "T",
                "--revisit-when",
                "the Windows host is up",
            ][..],
        ] {
            let out = t.call(&session("s-1"), words, "").await;
            assert_eq!(out.code, 0, "{words:?}: {out:?}");
            let ignored: Vec<&str> = out
                .stdout
                .lines()
                .filter(|l| l.starts_with("note: ignored"))
                .collect();
            assert_eq!(ignored.len(), 1, "{words:?}: {out:?}");
            assert!(
                ignored[0].starts_with(
                    "note: ignored `--revisit_when the Windows host is up`: a scratch entry has no revisit and expires 14 days after the session stops"
                ),
                "{words:?}: {}",
                ignored[0]
            );
            assert!(
                ignored[0].contains("--revisit_when the Windows host is up`")
                    && !ignored[0].contains("--revisit_by"),
                "the note names the flag the agent gave: {}",
                ignored[0]
            );
            let key = out.stdout.lines().next().unwrap();
            let text = std::fs::read_to_string(t.entry_path("s-1", key)).unwrap();
            assert!(text.contains("\ntitle: T\n"), "{words:?}: {text}");
        }
        let out = t
            .call(
                &session("s-1"),
                &["add", "--title", "U", "--revisit_when"],
                "",
            )
            .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout
                .contains("note: `--revisit_when` had no value; ignored"),
            "{out:?}"
        );
    }

    #[tokio::test]
    async fn no_session_id_is_refused_with_worklog() {
        let t = T::new();
        for words in [&["add", "--title", "T"][..], &["list"][..], &[][..]] {
            let out = t.call(&Session::none(), words, "").await;
            assert_eq!(out.code, 2, "{out:?}");
            assert_eq!(
                out.stdout,
                "NOT DONE — no session id (CLAUDE_CODE_SESSION_ID, CODEX_SESSION_ID or ANTIGRAVITY_CONVERSATION_ID); a note for later sessions goes in a worklog: codescout box new worklog <box>/<collection> --title <t>\n",
                "{words:?}"
            );
        }
        assert_eq!(
            std::fs::read_dir(t.resident.path()).unwrap().count(),
            0,
            "nothing written"
        );
    }

    /// A ledger `k/k` in the checkout with the entry kinds `kinds`.
    fn ledger(t: &T, kinds: &str) {
        t.checkout.write(
            "docs/boxes/k/k/readme.md",
            &format!(
                "---\ntitle: K\nlifetime: ledger\nentry_kinds: [{kinds}]\nstatuses: {{open: open, done: terminal}}\ninitial_status: open\n---\nThe readme body.\n"
            ),
        );
    }

    // mutation: promote without the body, without the last line, or leave the source open.
    #[tokio::test]
    async fn promote_writes_the_full_entry_and_marks_the_source_promoted() {
        let t = T::new();
        ledger(&t, "ruling, note");
        t.commit_all();
        let out = t
            .call(
                &session("s-1"),
                &[
                    "add",
                    "--kind",
                    "ruling",
                    "--title",
                    "Use one lock",
                    "--text",
                    "body",
                    "-",
                ],
                "One lock for every writer.\n\nThe second paragraph.\n",
            )
            .await;
        assert_eq!(out.code, 0, "{out:?}");
        let key = out.stdout.lines().next().unwrap().to_string();
        let out = t
            .call(&session("s-1"), &["promote", &key, "--to", "k"], "")
            .await;
        assert_eq!(out.code, 0, "{out:?}");
        let target_key = out.stdout.lines().next().unwrap().to_string();
        let target = std::fs::read_to_string(
            t.checkout
                .path()
                .join(format!("docs/boxes/k/k/{target_key}.md")),
        )
        .unwrap();
        assert!(target.contains("\ntitle: Use one lock\n"), "{target}");
        assert!(target.contains("\nentry_kind: ruling\n"), "{target}");
        assert!(
            target.contains("One lock for every writer.\n\nThe second paragraph.\n"),
            "{target}"
        );
        assert!(
            target.trim_end().ends_with(&format!(
                "**Promoted from:** scratch box of session s-1, entry {key}"
            )),
            "{target}"
        );
        assert_eq!(status_of(&t, "s-1", &key), "promoted");
        let source = std::fs::read_to_string(t.entry_path("s-1", &key)).unwrap();
        assert!(
            source.contains(&format!(
                "## Closed\n\n**Promoted to:** k, entry {target_key}\n"
            )),
            "{source}"
        );
        assert!(
            out.stdout
                .contains(&format!("scratch entry {key}: promoted")),
            "{out:?}"
        );
    }

    // mutation: mark the source promoted before the target answers, or whatever it answers.
    #[tokio::test]
    async fn a_refused_promote_leaves_the_source_byte_identical() {
        let t = T::new();
        ledger(&t, "finding");
        t.commit_all();
        let key = t.add("s-1", "A note").await;
        let before = std::fs::read(t.entry_path("s-1", &key)).unwrap();
        // An unknown box, and a kind the target does not declare.
        for to in [&["--to", "unknown/box"][..], &["--to", "k"][..]] {
            let mut words = vec!["promote", key.as_str()];
            words.extend_from_slice(to);
            let out = t.call(&session("s-1"), &words, "").await;
            assert_eq!(out.code, 2, "{to:?}: {out:?}");
            assert!(out.stdout.starts_with("NOT DONE — "), "{to:?}: {out:?}");
            assert_eq!(
                std::fs::read(t.entry_path("s-1", &key)).unwrap(),
                before,
                "{to:?}"
            );
            assert_eq!(status_of(&t, "s-1", &key), "open");
        }
        assert!(
            !t.checkout
                .path()
                .join("docs/boxes/k/k")
                .read_dir()
                .unwrap()
                .any(|e| { e.unwrap().file_name() != "readme.md" }),
            "no target entry"
        );
    }

    /// A ledger collection at `docs/boxes/<address>` that takes the entry kinds `kinds`, with the
    /// readme lines `extra` (a `fields:` block, say).
    fn collection_at(t: &T, address: &str, kinds: &str, extra: &str) {
        t.checkout.write(
            &format!("docs/boxes/{address}/readme.md"),
            &format!(
                "---\ntitle: C\nlifetime: ledger\nentry_kinds: [{kinds}]\nstatuses: {{open: open, done: terminal}}\ninitial_status: open\n{extra}---\nThe readme body.\n"
            ),
        );
    }

    /// The `severity` field of the real `quality/frictions`: a required enum.
    const SEVERITY: &str =
        "fields:\n  severity:\n    type: enum\n    values: [low, med, high]\n    required: true\n";

    /// `add --kind <kind> --title <title>` as `s-1`; the key it printed.
    async fn add_kind(t: &T, kind: &str, title: &str) -> String {
        let out = t
            .call(
                &session("s-1"),
                &[
                    "add", "--kind", kind, "--title", title, "--text", "body", "-",
                ],
                "What happened.\n",
            )
            .await;
        assert_eq!(out.code, 0, "{out:?}");
        out.stdout.lines().next().unwrap().to_string()
    }

    /// The text of the entry `key` filed in the collection folder `dir` of the checkout.
    fn filed(t: &T, dir: &str, key: &str) -> String {
        std::fs::read_to_string(t.checkout.path().join(format!("{dir}/{key}.md")))
            .unwrap_or_else(|e| panic!("{dir}/{key}.md: {e}"))
    }

    // mutation: refuse a promote with no `--to`, or file under a name that is not the bare
    // collection name of the kind.
    #[tokio::test]
    async fn promote_with_no_to_files_a_residual_in_the_collection_named_residuals() {
        let t = T::new();
        collection_at(&t, "runtime/residuals", "residual", "");
        t.commit_all();
        let key = add_kind(&t, "residual", "Left over").await;
        let out = t.call(&session("s-1"), &["promote", &key], "").await;
        assert_eq!(out.code, 0, "{out:?}");
        let target_key = out.stdout.lines().next().unwrap().to_string();
        let target = filed(&t, "docs/boxes/runtime/residuals", &target_key);
        assert!(target.contains("\nentry_kind: residual\n"), "{target}");
        assert!(
            target.trim_end().ends_with(&format!(
                "**Promoted from:** scratch box of session s-1, entry {key}"
            )),
            "{target}"
        );
        assert_eq!(status_of(&t, "s-1", &key), "promoted");
        let filed_entries =
            std::fs::read_dir(t.checkout.path().join("docs/boxes/runtime/residuals"))
                .unwrap()
                .filter(|e| e.as_ref().unwrap().file_name() != "readme.md")
                .count();
        assert_eq!(filed_entries, 1, "one target entry");
    }

    // mutation: drop the `PROMOTE_FIELDS` pair, or send it when the destination does not declare
    // the field.
    #[tokio::test]
    async fn promote_with_no_to_files_a_friction_in_frictions_with_the_default_severity() {
        let t = T::new();
        collection_at(&t, "quality/frictions", "friction", SEVERITY);
        t.commit_all();
        let key = add_kind(&t, "friction", "A retry").await;
        let out = t.call(&session("s-1"), &["promote", &key], "").await;
        assert_eq!(out.code, 0, "{out:?}");
        let target_key = out.stdout.lines().next().unwrap().to_string();
        let target = filed(&t, "docs/boxes/quality/frictions", &target_key);
        assert!(target.contains("\nseverity: med\n"), "{target}");
        assert_eq!(status_of(&t, "s-1", &key), "promoted");
    }

    // mutation: let the default overwrite the value of the call, or send both.
    #[tokio::test]
    async fn a_given_severity_wins_over_the_default() {
        let t = T::new();
        collection_at(&t, "quality/frictions", "friction", SEVERITY);
        t.commit_all();
        for (n, flags) in [&["--severity", "high"][..], &["--severity=high"][..]]
            .into_iter()
            .enumerate()
        {
            let key = add_kind(&t, "friction", &format!("A retry {n}")).await;
            let mut words = vec!["promote", key.as_str()];
            words.extend_from_slice(flags);
            let out = t.call(&session("s-1"), &words, "").await;
            assert_eq!(out.code, 0, "{flags:?}: {out:?}");
            let target_key = out.stdout.lines().next().unwrap().to_string();
            let target = filed(&t, "docs/boxes/quality/frictions", &target_key);
            assert!(target.contains("\nseverity: high\n"), "{flags:?}: {target}");
            assert!(!target.contains("severity: med"), "{flags:?}: {target}");
        }
    }

    // mutation: read the bare name without the roles of `roles.toml`.
    #[tokio::test]
    async fn a_role_of_roles_toml_names_the_target() {
        let t = T::new();
        collection_at(&t, "quality/frictions", "friction", SEVERITY);
        collection_at(&t, "quality/other", "friction", SEVERITY);
        t.checkout.write(
            ".codescout/box/roles.toml",
            "[roles]\nfrictions = \"quality/other\"\n",
        );
        t.commit_all();
        let key = add_kind(&t, "friction", "A retry").await;
        let out = t.call(&session("s-1"), &["promote", &key], "").await;
        assert_eq!(out.code, 0, "{out:?}");
        let target_key = out.stdout.lines().next().unwrap().to_string();
        let target = filed(&t, "docs/boxes/quality/other", &target_key);
        assert!(target.contains("\nseverity: med\n"), "{target}");
        assert!(
            !t.checkout
                .path()
                .join(format!("docs/boxes/quality/frictions/{target_key}.md"))
                .exists(),
            "nothing in the box the bare name would have named"
        );
        assert_eq!(status_of(&t, "s-1", &key), "promoted", "{out:?}");
    }

    // mutation: file a note somewhere when no default is known, or name no kind in the refusal.
    #[tokio::test]
    async fn a_kind_with_no_default_and_no_to_is_refused_and_the_entry_stays_open() {
        let t = T::new();
        collection_at(&t, "quality/frictions", "friction, note", SEVERITY);
        t.commit_all();
        let key = t.add("s-1", "A plain note").await;
        let before = std::fs::read(t.entry_path("s-1", &key)).unwrap();
        let out = t.call(&session("s-1"), &["promote", &key], "").await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
        assert!(out.stdout.contains("friction, residual"), "{out:?}");
        assert!(out.stdout.contains("`note`"), "{out:?}");
        assert_eq!(std::fs::read(t.entry_path("s-1", &key)).unwrap(), before);
        assert_eq!(status_of(&t, "s-1", &key), "open");
    }

    // mutation: mark the entry promoted when the default collection is missing.
    #[tokio::test]
    async fn a_missing_default_collection_leaves_the_entry_open() {
        let t = T::new();
        collection_at(&t, "runtime/residuals", "residual", "");
        t.commit_all();
        let key = add_kind(&t, "friction", "A retry").await;
        let before = std::fs::read(t.entry_path("s-1", &key)).unwrap();
        let out = t.call(&session("s-1"), &["promote", &key], "").await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
        assert!(out.stdout.contains("frictions"), "{out:?}");
        assert_eq!(std::fs::read(t.entry_path("s-1", &key)).unwrap(), before);
        assert_eq!(status_of(&t, "s-1", &key), "open");

        // The target of a question is an address, not a role: no `[roles]` line names it.
        let question = add_kind(&t, "question", "Keep X?").await;
        let out = t.call(&session("s-1"), &["promote", &question], "").await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.contains(&format!("{ROOT_LEDGER} is missing")),
            "{out:?}"
        );
        assert!(!out.stdout.contains("[roles]"), "{out:?}");
        assert_eq!(status_of(&t, "s-1", &question), "open");
    }

    // mutation: drop `question` from `PROMOTE_TARGETS`, or aim it at a collection other than the
    // root ledger.
    #[tokio::test]
    async fn promote_with_no_to_files_a_question_in_the_root_ledger() {
        let t = T::new();
        collection_at(&t, ROOT_LEDGER, "note, question", "");
        t.commit_all();
        let key = add_kind(&t, "question", "Keep X or move it to its own kind?").await;
        let out = t.call(&session("s-1"), &["promote", &key], "").await;
        assert_eq!(out.code, 0, "{out:?}");
        let target_key = out.stdout.lines().next().unwrap().to_string();
        let target = filed(&t, &format!("docs/boxes/{ROOT_LEDGER}"), &target_key);
        assert!(target.contains("\nentry_kind: question\n"), "{target}");
        assert_eq!(status_of(&t, "s-1", &key), "promoted");
    }

    // mutation: drop `ruling` from `PROMOTE_TARGETS`, file it under its own kind (the ledger refuses
    // it), or change the kind with no word of it.
    #[tokio::test]
    async fn promote_with_no_to_files_a_ruling_in_the_root_ledger_as_a_decision() {
        let t = T::new();
        collection_at(&t, ROOT_LEDGER, "note, decision", "");
        t.commit_all();
        let key = add_kind(&t, "ruling", "Use one lock").await;
        let out = t.call(&session("s-1"), &["promote", &key], "").await;
        assert_eq!(out.code, 0, "{out:?}");
        let target_key = out.stdout.lines().next().unwrap().to_string();
        let target = filed(&t, &format!("docs/boxes/{ROOT_LEDGER}"), &target_key);
        assert!(target.contains("\nentry_kind: decision\n"), "{target}");
        assert!(target.contains("\nstatus: open\n"), "{target}");
        assert!(
            out.stdout.contains(&format!(
                "\nnote: filed as `decision`: {ROOT_LEDGER} does not declare `ruling`\n"
            )),
            "{out:?}"
        );
        assert_eq!(status_of(&t, "s-1", &key), "promoted");
    }

    // mutation: map a ruling to `decision` whatever the target declares.
    #[tokio::test]
    async fn a_ruling_stays_a_ruling_where_the_target_declares_that_kind() {
        let t = T::new();
        collection_at(&t, ROOT_LEDGER, "note, decision, ruling", "");
        t.commit_all();
        let key = add_kind(&t, "ruling", "Use one lock").await;
        let out = t.call(&session("s-1"), &["promote", &key], "").await;
        assert_eq!(out.code, 0, "{out:?}");
        let target_key = out.stdout.lines().next().unwrap().to_string();
        let target = filed(&t, &format!("docs/boxes/{ROOT_LEDGER}"), &target_key);
        assert!(target.contains("\nentry_kind: ruling\n"), "{target}");
        assert!(!out.stdout.contains("filed as"), "{out:?}");
        assert_eq!(status_of(&t, "s-1", &key), "promoted");
    }

    // mutation: let the mapping overwrite the `--kind` of the call, also when it is `ruling` itself.
    #[tokio::test]
    async fn a_given_kind_wins_over_the_kind_a_ruling_is_mapped_to() {
        let t = T::new();
        collection_at(&t, ROOT_LEDGER, "note, decision", "");
        t.commit_all();
        let key = add_kind(&t, "ruling", "Use one lock").await;
        let out = t
            .call(&session("s-1"), &["promote", &key, "--kind", "ruling"], "")
            .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.contains(&format!(
                "\npromote {key} --to {ROOT_LEDGER} --kind note|decision files it there as that kind\n"
            )),
            "{out:?}"
        );
        assert_eq!(status_of(&t, "s-1", &key), "open");

        let out = t
            .call(&session("s-1"), &["promote", &key, "--kind", "note"], "")
            .await;
        assert_eq!(out.code, 0, "{out:?}");
        let target_key = out.stdout.lines().next().unwrap().to_string();
        let target = filed(&t, &format!("docs/boxes/{ROOT_LEDGER}"), &target_key);
        assert!(target.contains("\nentry_kind: note\n"), "{target}");
        assert!(!out.stdout.contains("filed as"), "{out:?}");
        assert_eq!(status_of(&t, "s-1", &key), "promoted");
    }

    // mutation: file a ruling as a `decision` the target does not declare, name no fix in the
    // refusal, leave out the default target that takes a ruling as a `decision`, or give the `--kind`
    // hint when the target refused the mapped kind for another cause.
    #[tokio::test]
    async fn a_ruling_refused_by_its_target_names_the_fix_and_stays_open() {
        let t = T::new();
        collection_at(&t, "runtime/residuals", "residual", "");
        collection_at(&t, ROOT_LEDGER, "note, decision", "");
        t.commit_all();
        let key = add_kind(&t, "ruling", "Use one lock").await;
        let out = t
            .call(
                &session("s-1"),
                &["promote", &key, "--to", "runtime/residuals"],
                "",
            )
            .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.contains(&format!(
                "\npromote {key} --to runtime/residuals --kind residual files it there as that kind; with no --to it goes to {ROOT_LEDGER} as decision\n"
            )),
            "{out:?}"
        );
        assert_eq!(status_of(&t, "s-1", &key), "open");

        // The ledger takes the kind and refuses the title of a live entry: `--kind` is no fix.
        let out = t.call(&session("s-1"), &["promote", &key], "").await;
        assert_eq!(out.code, 0, "{out:?}");
        let twin = add_kind(&t, "ruling", "Use one lock").await;
        let out = t.call(&session("s-1"), &["promote", &twin], "").await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.contains("a live entry already has this title"),
            "{out:?}"
        );
        assert!(!out.stdout.contains("files it there"), "{out:?}");
        assert_eq!(status_of(&t, "s-1", &twin), "open");

        // A root ledger that declares neither kind.
        let u = T::new();
        collection_at(&u, ROOT_LEDGER, "note, question", "");
        u.commit_all();
        let key = add_kind(&u, "ruling", "Use one lock").await;
        let out = u.call(&session("s-1"), &["promote", &key], "").await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.contains(&format!(
                "\npromote {key} --to {ROOT_LEDGER} --kind note|question files it there as that kind\n"
            )),
            "{out:?}"
        );
        assert_eq!(status_of(&u, "s-1", &key), "open");
    }

    /// The extra readme lines of a collection that takes anchors on `bug`, as `quality/bugs` does.
    const ANCHORS_ON_BUG: &str = "anchored_kinds: [bug]\nshared_anchor_kinds: [bug]\n";

    /// A checkout with the collection `quality/bugs` (kinds `bug` and `residual`, `bug` takes anchors
    /// and a severity), `src/a.rs` and `src/b.rs`, every file committed.
    fn bugs_checkout() -> T {
        let t = T::new();
        let extra = format!(
            "{}{ANCHORS_ON_BUG}",
            SEVERITY.replace("    required: true\n", "")
        );
        collection_at(&t, "quality/bugs", "bug, residual", &extra);
        t.checkout.write("src/a.rs", "pub fn a() {}\n");
        t.checkout.write("src/b.rs", "pub fn b() {}\n");
        t.commit_all();
        t
    }

    /// The targets of the `anchors` of the entry text `text`, in the order written.
    fn anchors_of(text: &str) -> Vec<String> {
        let (fm, _) = frontmatter::parse(text).unwrap();
        let entry = crate::librarian::lifecycle::entry::parse_entry(&fm.unwrap()).unwrap();
        entry.anchors.iter().map(|a| a.target.to_string()).collect()
    }

    // mutation: read `--anchor` as a field of the destination, or keep only the last one.
    #[tokio::test]
    async fn promote_forwards_each_anchor_to_the_add_of_the_destination() {
        let t = bugs_checkout();
        let key = add_kind(&t, "residual", "A parser bug").await;
        let words = [
            "promote",
            &key,
            "--to",
            "quality/bugs",
            "--kind",
            "bug",
            "--severity",
            "med",
            "--anchor",
            "src/a.rs",
            "--anchor=src/b.rs",
            "--anchor",
            "src/a.rs",
        ];
        let out = t.call(&session("s-1"), &words, "").await;
        assert_eq!(out.code, 0, "{out:?}");
        let target_key = out.stdout.lines().next().unwrap().to_string();
        let target = filed(&t, "docs/boxes/quality/bugs", &target_key);
        assert_eq!(anchors_of(&target), ["src/a.rs", "src/b.rs"], "{target}");
        assert!(target.contains("severity: med"), "{target}");
        assert!(
            target.trim_end().ends_with(&format!(
                "**Promoted from:** scratch box of session s-1, entry {key}"
            )),
            "{target}"
        );
        assert_eq!(status_of(&t, "s-1", &key), "promoted");
    }

    // mutation: forward the anchors of the entry whatever the kind, or whether they can be hashed.
    #[tokio::test]
    async fn promote_carries_the_anchors_of_the_entry_that_the_destination_takes() {
        let t = bugs_checkout();
        let add = |title: &'static str| {
            [
                "add",
                "--kind",
                "residual",
                "--title",
                title,
                "--anchor",
                "src/a.rs",
                "--anchor",
                "src/later.rs",
            ]
        };
        let out = t.call(&session("s-1"), &add("A parser bug"), "").await;
        assert_eq!(out.code, 0, "{out:?}");
        let key = out.stdout.lines().next().unwrap().to_string();
        let words = [
            "promote",
            &key,
            "--to",
            "quality/bugs",
            "--kind",
            "bug",
            "--anchor",
            "src/b.rs",
            "--anchor",
            "src/a.rs",
        ];
        let out = t.call(&session("s-1"), &words, "").await;
        assert_eq!(out.code, 0, "{out:?}");
        let target_key = out.stdout.lines().next().unwrap().to_string();
        let target = filed(&t, "docs/boxes/quality/bugs", &target_key);
        assert_eq!(anchors_of(&target), ["src/a.rs", "src/b.rs"], "{target}");
        assert!(
            out.stdout.contains(
                "note: left an anchor of the source: anchor `src/later.rs`: the file does not exist"
            ),
            "{out:?}"
        );
        // A kind that takes no anchors is filed without them.
        let out = t.call(&session("s-1"), &add("Left over"), "").await;
        let key = out.stdout.lines().next().unwrap().to_string();
        let words = ["promote", &key, "--to", "quality/bugs"];
        let out = t.call(&session("s-1"), &words, "").await;
        assert_eq!(out.code, 0, "{out:?}");
        let target_key = out.stdout.lines().next().unwrap().to_string();
        let target = filed(&t, "docs/boxes/quality/bugs", &target_key);
        assert_eq!(anchors_of(&target), Vec::<String>::new(), "{target}");
    }

    // mutation: drop an `--anchor` that has no target or that the destination refuses, with a note.
    #[tokio::test]
    async fn a_promote_whose_anchor_is_refused_files_nothing_and_leaves_the_entry_open() {
        let t = bugs_checkout();
        let key = add_kind(&t, "residual", "A parser bug").await;
        let before = std::fs::read(t.entry_path("s-1", &key)).unwrap();
        for (words, reason) in [
            (&["--kind", "bug", "--anchor"][..], "`--anchor` needs a target"),
            (&["--anchor", "--kind", "bug"][..], "`--anchor` needs a target"),
            (&["--kind", "bug", "--anchor="][..], "`--anchor` needs a target"),
            (
                &["--kind", "bug", "--anchor", "src/none.rs"][..],
                "anchor `src/none.rs`: the file does not exist",
            ),
            (
                &["--anchor", "src/a.rs"][..],
                "`--anchor` is only for a kind this box anchors (`bug`), and this entry is of kind `residual`",
            ),
        ] {
            let mut call = vec!["promote", key.as_str(), "--to", "quality/bugs"];
            call.extend_from_slice(words);
            let out = t.call(&session("s-1"), &call, "").await;
            assert_eq!(out.code, 2, "{words:?}: {out:?}");
            assert!(
                out.stdout.starts_with(&format!("NOT DONE — {reason}")),
                "{words:?}: {out:?}"
            );
            assert_eq!(std::fs::read(t.entry_path("s-1", &key)).unwrap(), before);
            assert_eq!(status_of(&t, "s-1", &key), "open");
        }
        let bugs = t.checkout.path().join("docs/boxes/quality/bugs");
        assert_eq!(std::fs::read_dir(bugs).unwrap().count(), 1, "the readme");
    }

    // mutation: refuse the call for an anchor that only the scratch entry brings.
    #[tokio::test]
    async fn an_anchor_of_the_entry_that_a_live_decision_holds_is_left_and_names_the_holder() {
        for json in [false, true] {
            let t = T::new();
            collection_at(&t, "knowledge/adr", "decision", "");
            t.checkout.write("src/a.rs", "pub fn a() {}\n");
            t.commit_all();
            let mut keys = Vec::new();
            for title in ["Rely on a", "Name it a"] {
                let words = [
                    "add", "--kind", "ruling", "--title", title, "--anchor", "src/a.rs",
                ];
                let out = t.call(&session("s-1"), &words, "").await;
                assert_eq!(out.code, 0, "{out:?}");
                keys.push(out.stdout.lines().next().unwrap().to_string());
            }
            let words = |key| ["promote", key, "--to", "knowledge/adr"];
            let out = t.call(&session("s-1"), &words(&keys[0]), "").await;
            assert_eq!(out.code, 0, "{out:?}");
            let held = out.stdout.lines().next().unwrap().to_string();
            let target = filed(&t, "docs/boxes/knowledge/adr", &held);
            assert_eq!(anchors_of(&target), ["src/a.rs"], "{target}");
            let out = if json {
                t.call_json(&session("s-1"), &words(&keys[1])).await
            } else {
                t.call(&session("s-1"), &words(&keys[1]), "").await
            };
            assert_eq!(out.code, 0, "{out:?}");
            assert!(
                out.stdout.contains(&format!(
                    "left the anchor src/a.rs of the source: a live entry holds the same anchor: `{held}`"
                )),
                "{out:?}"
            );
            assert!(!out.stdout.contains("carried"), "{out:?}");
            assert_eq!(status_of(&t, "s-1", &keys[1]), "promoted");
        }
    }

    // mutation: carry the target of an `**Anchor:**` line as it is written there, and not its whole
    // name, which is what the holder has.
    #[tokio::test]
    async fn a_short_symbol_of_the_entry_is_compared_by_its_whole_name() {
        let t = T::new();
        collection_at(&t, "knowledge/adr", "decision", "");
        t.checkout.write("src/b.rs", "pub fn b() {}\n");
        t.checkout.write(
            "src/c.rs",
            "struct S;\nimpl S {\n    fn helper(&self) {}\n}\n",
        );
        t.commit_all();
        let mut out = Vec::new();
        for (title, targets) in [
            ("Rely on it", &["src/c.rs#helper"][..]),
            ("Name them", &["src/b.rs", "src/c.rs#helper"][..]),
        ] {
            let mut words = vec!["add", "--kind", "ruling", "--title", title];
            for target in targets {
                words.extend(["--anchor", target]);
            }
            let added = t.call(&session("s-1"), &words, "").await;
            let key = added.stdout.lines().next().unwrap().to_string();
            let words = ["promote", &key, "--to", "knowledge/adr"];
            out.push(t.call(&session("s-1"), &words, "").await);
        }
        assert_eq!(out[1].code, 0, "{out:?}");
        let key = out[1].stdout.lines().next().unwrap();
        let target = filed(&t, "docs/boxes/knowledge/adr", key);
        assert_eq!(anchors_of(&target), ["src/b.rs"], "{target}");
        assert!(
            out[1].stdout.contains("carried the anchor src/b.rs from"),
            "{out:?}"
        );
    }

    // mutation: read the anchors of the holders in this checkout only.
    #[test]
    fn the_anchors_of_a_holder_in_another_worktree_are_known() {
        use crate::librarian::kg::overlay::{
            upsert_decision, OverlayContext, OverlayLiveness, UpsertDecision,
        };
        let t = T::new();
        t.checkout.write("src/a.rs", "pub fn a() {}\n");
        t.commit_all();
        let wt = t.resident.path().join("wt");
        let made = std::process::Command::new("git")
            .current_dir(t.checkout.path())
            .args(["worktree", "add", "-q"])
            .arg(&wt)
            .status()
            .unwrap();
        assert!(made.success());
        let ctx = |id: &str| OverlayContext {
            resident_root: Some(t.resident.path().join("overlay")),
            session_id: Some(id.to_string()),
            liveness: std::sync::Arc::new(|_| OverlayLiveness::Live),
            now_unix: 10_000,
        };
        t.checkout.write(
            "docs/boxes/k/adr/held.md",
            "---\nkind: entry\nentry_kind: decision\ntitle: Held\nstatus: open\n---\nb\n",
        );
        let held = UpsertDecision {
            entry_key: "held",
            box_key: "k/adr",
            entry_kind: "decision",
            status: "open",
            title: "Held",
            anchors: &["src/a.rs".to_string()],
            conflicts_with: &[],
            distinct_from: &[],
        };
        upsert_decision(t.checkout.path(), &held, &ctx("s-1")).unwrap();
        let found = |key: &str| anchors_held_by(&wt, &[key.to_string()], &ctx("s-2"));
        assert_eq!(found("held"), ["src/a.rs"]);
        assert_eq!(found("other"), Vec::<String>::new());
    }

    // mutation: leave every anchor of the entry behind when a live decision holds one of them.
    #[tokio::test]
    async fn only_the_anchor_that_a_live_decision_holds_is_left() {
        for json in [false, true] {
            let t = T::new();
            collection_at(&t, "knowledge/adr", "decision", "");
            t.checkout.write("src/a.rs", "pub fn a() {}\n");
            t.checkout.write("src/b.rs", "pub fn b() {}\n");
            t.commit_all();
            let mut keys = Vec::new();
            for (title, targets) in [
                ("Rely on a", &["src/a.rs"][..]),
                ("Name them", &["src/b.rs", "src/a.rs"][..]),
            ] {
                let mut words = vec!["add", "--kind", "ruling", "--title", title];
                for target in targets {
                    words.extend(["--anchor", target]);
                }
                let out = t.call(&session("s-1"), &words, "").await;
                assert_eq!(out.code, 0, "{out:?}");
                keys.push(out.stdout.lines().next().unwrap().to_string());
            }
            let words = |key| ["promote", key, "--to", "knowledge/adr"];
            let out = t.call(&session("s-1"), &words(&keys[0]), "").await;
            assert_eq!(out.code, 0, "{out:?}");
            let held = out.stdout.lines().next().unwrap().to_string();
            let out = if json {
                t.call_json(&session("s-1"), &words(&keys[1])).await
            } else {
                t.call(&session("s-1"), &words(&keys[1]), "").await
            };
            assert_eq!(out.code, 0, "{out:?}");
            let key = target_key_of(&out.stdout, json).unwrap();
            let target = filed(&t, "docs/boxes/knowledge/adr", &key);
            assert_eq!(anchors_of(&target), ["src/b.rs"], "{target}");
            for said in [
                format!("left the anchor src/a.rs of the source: a live entry holds the same anchor: `{held}`"),
                "carried the anchor src/b.rs from the source".to_string(),
            ] {
                assert!(out.stdout.contains(&said), "{said}: {out:?}");
            }
        }
    }

    // mutation: read an entry that is filed without its anchors as one that is not filed: the scratch
    // entry stays open, and a second promote meets the title of the first.
    #[test]
    fn an_add_that_filed_the_entry_without_its_anchors_names_its_key() {
        let refusal = write::Refusal {
            reason: "the entry `2026-12-31-x` is filed, but its anchors are not written: locked"
                .to_string(),
            hint: Some("write them with: codescout box k reaffirm 2026-12-31-x".to_string()),
        };
        for json in [false, true] {
            let mut out = write::refused(json, &refusal);
            assert_eq!(
                filed_as(&mut out, "", "k", json),
                Some((
                    "2026-12-31-x".to_string(),
                    Some("the target entry 2026-12-31-x is filed in k and not committed".into())
                ))
            );
            assert_eq!(
                out.code, 1,
                "something is written, and something is left to do"
            );
            assert!(
                !out.stdout.contains("write them with"),
                "the note of the promotion names the command, with the targets: {out:?}"
            );
            let mut other = not_done(json, "the entry `x` is closed already");
            assert_eq!(filed_as(&mut other, "", "k", json), None);
            assert_eq!(other.code, 2);
        }
    }

    // mutation: keep the scratch entry open when its target is filed without its anchors, or answer
    // with the exit code of a refusal.
    #[tokio::test]
    async fn a_target_filed_without_its_anchors_closes_the_scratch_entry_and_exits_1() {
        for json in [false, true] {
            let t = bugs_checkout();
            let added = ["add", "--kind", "residual", "--title", "A parser bug"];
            let added = t.call(&session("s-1"), &added, "").await;
            let key = added.stdout.lines().next().unwrap().to_string();
            let dir = t.dir("s-1");
            let scratch = Scratch {
                dir: &dir,
                id: "s-1",
                own: true,
                json,
                today: today(),
            };
            let loaded = scratch.load().unwrap();
            let found = scratch.entry(&loaded, &key).unwrap();
            let finish = |reason: &str| {
                let refusal = write::Refusal {
                    reason: reason.to_string(),
                    hint: None,
                };
                let filed = write::refused(json, &refusal);
                scratch.finish_promotion(&loaded, &found, "k", t.checkout.path(), filed, "")
            };
            assert_eq!(finish("the title is empty").code, 2);
            assert_eq!(status_of(&t, "s-1", &key), "open");
            let out =
                finish("the entry `new-key` is filed, but its anchors are not written: locked");
            assert_eq!(out.code, 1, "{out:?}");
            assert_eq!(status_of(&t, "s-1", &key), "promoted");
            for said in [
                "is filed, but its anchors",
                "new-key is filed in k and not committed",
            ] {
                assert!(out.stdout.contains(said), "{said}: {out:?}");
            }
        }
    }

    // mutation: ask the first collection of a box, and not the one that declares the kind, whether the
    // kind takes anchors.
    #[tokio::test]
    async fn a_box_of_several_collections_takes_the_anchors_where_the_kind_goes() {
        let t = bugs_checkout();
        collection_at(&t, "quality/aaa", "note", "");
        t.commit_all();
        let words = [
            "add",
            "--kind",
            "residual",
            "--title",
            "A parser bug",
            "--anchor",
            "src/a.rs",
        ];
        let out = t.call(&session("s-1"), &words, "").await;
        let key = out.stdout.lines().next().unwrap().to_string();
        let words = ["promote", &key, "--to", "quality", "--kind", "bug"];
        let out = t.call(&session("s-1"), &words, "").await;
        assert_eq!(out.code, 0, "{out:?}");
        let target_key = out.stdout.lines().next().unwrap().to_string();
        let target = filed(&t, "docs/boxes/quality/bugs", &target_key);
        assert_eq!(anchors_of(&target), ["src/a.rs"], "{target}");
    }

    // mutation: refuse `--distinct-from`, the remedy that the refusal of a held anchor names.
    #[tokio::test]
    async fn a_ruling_whose_anchor_a_live_decision_holds_is_promoted_with_distinct_from() {
        let t = T::new();
        collection_at(&t, "knowledge/adr", "decision", "");
        t.checkout.write("src/a.rs", "pub fn a() {}\n");
        t.commit_all();
        let first = add_kind(&t, "ruling", "Rely on a").await;
        let second = add_kind(&t, "ruling", "Name it a").await;
        let words = |key: &str| {
            [
                "promote",
                key,
                "--to",
                "knowledge/adr",
                "--anchor",
                "src/a.rs",
            ]
            .map(str::to_string)
        };
        let call = |words: Vec<String>| {
            let t = &t;
            async move {
                let words: Vec<&str> = words.iter().map(String::as_str).collect();
                t.call(&session("s-1"), &words, "").await
            }
        };
        let out = call(words(&first).to_vec()).await;
        assert_eq!(out.code, 0, "{out:?}");
        let held = out.stdout.lines().next().unwrap().to_string();
        let out = call(words(&second).to_vec()).await;
        assert_eq!(out.code, 2, "{out:?}");
        let flag = format!("--distinct-from {held}");
        assert!(
            out.stdout.ends_with(&format!(
                "\nto file it beside that entry, repeat the `promote` with `{flag}`\n"
            )),
            "one remedy, which `scratch promote` takes: {out:?}"
        );
        assert_eq!(status_of(&t, "s-1", &second), "open");
        let mut again = words(&second).to_vec();
        again.extend(flag.split(' ').map(str::to_string));
        let out = call(again).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(status_of(&t, "s-1", &second), "promoted");
    }

    // mutation: hold back an explicit `promote` as the root view does: its agent reads the commit line.
    #[tokio::test]
    async fn an_explicit_promote_files_in_a_target_whose_readme_is_not_committed() {
        let t = T::new();
        t.commit_all();
        collection_at(&t, ROOT_LEDGER, "note, question", "commit: new-entries\n");
        let key = add_kind(&t, "question", "Keep X?").await;
        let out = t.call(&session("s-1"), &["promote", &key], "").await;
        assert_eq!(out.code, 0, "{out:?}");
        let target_key = out.stdout.lines().next().unwrap().to_string();
        filed(&t, &format!("docs/boxes/{ROOT_LEDGER}"), &target_key);
        assert_eq!(status_of(&t, "s-1", &key), "promoted");
    }

    // mutation: name the default target when the call gave a `--kind`: the kind stays when `--to` is
    // dropped, and the default target refuses it, or the kind of the entry has none.
    #[tokio::test]
    async fn the_hint_names_no_default_target_when_the_call_gave_a_kind() {
        let t = T::new();
        collection_at(&t, "runtime/residuals", "residual", "");
        collection_at(&t, ROOT_LEDGER, "note, decision, question", "");
        t.commit_all();
        for (kind, given) in [
            ("ruling", "ruling"),
            ("todo", "ruling"),
            ("note", "question"),
        ] {
            let key = add_kind(&t, kind, &format!("A {kind} as {given}")).await;
            let out = t
                .call(
                    &session("s-1"),
                    &[
                        "promote",
                        &key,
                        "--to",
                        "runtime/residuals",
                        "--kind",
                        given,
                    ],
                    "",
                )
                .await;
            assert_eq!(out.code, 2, "{out:?}");
            assert!(
                out.stdout.ends_with(&format!(
                    "\npromote {key} --to runtime/residuals --kind residual files it there as that kind\n"
                )),
                "{out:?}"
            );
            assert_eq!(status_of(&t, "s-1", &key), "open");
        }
    }

    // mutation: leave the word out, say it of a kind the agent wrote, or say it when one collection
    // of the box takes the kind.
    #[tokio::test]
    async fn a_mapped_kind_that_several_collections_of_the_box_declare_is_named_in_the_refusal() {
        let t = T::new();
        collection_at(&t, ROOT_LEDGER, "note, decision", "");
        collection_at(&t, "runtime/other", "note, decision", "");
        t.commit_all();
        let key = add_kind(&t, "ruling", "Use one lock").await;
        let out = t
            .call(&session("s-1"), &["promote", &key, "--to", "runtime"], "")
            .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.ends_with(&format!(
                "\n`ruling` is read as `decision` here: give --to <box>/<collection>; with no --to it goes to {ROOT_LEDGER} as decision\n"
            )),
            "{out:?}"
        );
        assert_eq!(status_of(&t, "s-1", &key), "open");

        let out = t
            .call(
                &session("s-1"),
                &["promote", &key, "--to", "runtime", "--kind", "decision"],
                "",
            )
            .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(!out.stdout.contains("is read as"), "{out:?}");
    }

    // mutation: map a ruling only where the target is the root ledger.
    #[tokio::test]
    async fn a_ruling_is_a_decision_in_any_target_that_declares_that_and_no_ruling() {
        let t = T::new();
        collection_at(&t, "quality/other", "note, decision", "");
        t.commit_all();
        let key = add_kind(&t, "ruling", "Use one lock").await;
        let out = t
            .call(
                &session("s-1"),
                &["promote", &key, "--to", "quality/other"],
                "",
            )
            .await;
        assert_eq!(out.code, 0, "{out:?}");
        let target_key = out.stdout.lines().next().unwrap().to_string();
        let target = filed(&t, "docs/boxes/quality/other", &target_key);
        assert!(target.contains("\nentry_kind: decision\n"), "{target}");
        assert_eq!(status_of(&t, "s-1", &key), "promoted");
    }

    // mutation: add `question` to `PROMOTE_KINDS`.
    #[tokio::test]
    async fn a_question_is_not_filed_as_a_decision() {
        let t = T::new();
        collection_at(&t, ROOT_LEDGER, "note, decision", "");
        t.commit_all();
        let key = add_kind(&t, "question", "Keep X?").await;
        let out = t.call(&session("s-1"), &["promote", &key], "").await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.ends_with(&format!(
                "\npromote {key} --to {ROOT_LEDGER} --kind note|decision files it there as that kind\n"
            )),
            "{out:?}"
        );
        assert_eq!(status_of(&t, "s-1", &key), "open");
    }

    // mutation: say a ruling is filed as a decision wherever no `ruling` is declared.
    #[test]
    fn the_usage_says_where_a_ruling_goes_as_a_decision() {
        assert!(
            USAGE.contains(
                "; a ruling goes as decision where the target declares that and no ruling; "
            ),
            "{USAGE}"
        );
    }

    // mutation: drop the hint, name a kind the target does not declare, or name the default
    // target when the call already aims at it.
    #[tokio::test]
    async fn a_kind_the_target_does_not_declare_is_refused_with_the_kind_flag_and_the_default() {
        let t = T::new();
        collection_at(&t, "runtime/residuals", "residual, limit", "");
        collection_at(&t, ROOT_LEDGER, "note, question", "");
        t.commit_all();
        let key = add_kind(&t, "question", "Keep X?").await;
        let before = std::fs::read(t.entry_path("s-1", &key)).unwrap();
        let out = t
            .call(
                &session("s-1"),
                &["promote", &key, "--to", "runtime/residuals"],
                "",
            )
            .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
        assert!(
            out.stdout.contains(&format!(
                "\npromote {key} --to runtime/residuals --kind residual|limit files it there as that kind; with no --to it goes to {ROOT_LEDGER}\n"
            )),
            "{out:?}"
        );
        assert_eq!(std::fs::read(t.entry_path("s-1", &key)).unwrap(), before);
        assert_eq!(status_of(&t, "s-1", &key), "open");

        // A kind with no default target: the hint names only the kind flag.
        let note = t.add("s-1", "A plain note").await;
        let out = t
            .call(
                &session("s-1"),
                &["promote", &note, "--to", "runtime/residuals"],
                "",
            )
            .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.contains(&format!(
                "\npromote {note} --to runtime/residuals --kind residual|limit files it there as that kind\n"
            )),
            "{out:?}"
        );

        // In JSON the hint is a key of the refusal.
        let out = t
            .call_json(
                &session("s-1"),
                &["promote", &key, "--to", "runtime/residuals"],
            )
            .await;
        assert_eq!(out.code, 2, "{out:?}");
        let v: Value = serde_json::from_str(out.stdout.trim()).unwrap();
        assert!(
            v["hint"]
                .as_str()
                .is_some_and(|h| h.contains("--kind residual|limit")),
            "{v}"
        );

        // A default target that does not take the kind is not named.
        let u = T::new();
        collection_at(&u, "runtime/residuals", "residual", "");
        collection_at(&u, ROOT_LEDGER, "note", "");
        u.commit_all();
        let key = add_kind(&u, "question", "Keep Y?").await;
        let out = u
            .call(
                &session("s-1"),
                &["promote", &key, "--to", "runtime/residuals"],
                "",
            )
            .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.contains("--kind residual files it there"),
            "{out:?}"
        );
        assert!(!out.stdout.contains("with no --to"), "{out:?}");
    }

    // mutation: read `--to=<addr>` as a field, so the default target takes the entry.
    #[tokio::test]
    async fn to_with_an_equals_sign_files_in_the_given_address_and_not_the_default() {
        let t = T::new();
        collection_at(&t, "quality/frictions", "friction", SEVERITY);
        collection_at(&t, "quality/other", "friction", SEVERITY);
        t.commit_all();
        let key = add_kind(&t, "friction", "A retry").await;
        let out = t
            .call(
                &session("s-1"),
                &["promote", &key, "--to=quality/other"],
                "",
            )
            .await;
        assert_eq!(out.code, 0, "{out:?}");
        let target_key = out.stdout.lines().next().unwrap().to_string();
        filed(&t, "docs/boxes/quality/other", &target_key);
        assert!(
            !t.checkout
                .path()
                .join(format!("docs/boxes/quality/frictions/{target_key}.md"))
                .exists(),
            "nothing in the default target"
        );
        assert_eq!(status_of(&t, "s-1", &key), "promoted");
    }

    // mutation: let `--to-file=<path>` through as a field, or file in the default target.
    #[tokio::test]
    async fn to_file_in_either_form_is_refused_and_the_entry_stays_open() {
        let t = T::new();
        collection_at(&t, "quality/frictions", "friction", SEVERITY);
        t.commit_all();
        let key = add_kind(&t, "friction", "A retry").await;
        let before = std::fs::read(t.entry_path("s-1", &key)).unwrap();
        for words in [
            &["--to-file=x.md"][..],
            &["--to-file", "x.md"][..],
            &["--to=quality/frictions", "--to-file=x.md"][..],
        ] {
            let mut call = vec!["promote", key.as_str()];
            call.extend_from_slice(words);
            let out = t.call(&session("s-1"), &call, "").await;
            assert_eq!(out.code, 2, "{words:?}: {out:?}");
            assert!(
                out.stdout.contains("promoted into a box of the checkout"),
                "{words:?}: {out:?}"
            );
            assert_eq!(std::fs::read(t.entry_path("s-1", &key)).unwrap(), before);
            assert_eq!(status_of(&t, "s-1", &key), "open");
        }
    }

    // mutation: forward a flag the destination does not declare, or drop it with a note.
    #[tokio::test]
    async fn a_flag_the_destination_does_not_declare_is_refused_and_the_entry_stays_open() {
        let t = T::new();
        collection_at(&t, "quality/frictions", "friction", SEVERITY);
        t.commit_all();
        let key = add_kind(&t, "friction", "A retry").await;
        let before = std::fs::read(t.entry_path("s-1", &key)).unwrap();
        for words in [
            &["--bogus", "v"][..],
            &["--bogus=v"][..],
            &["--status", "done"][..],
        ] {
            let mut call = vec!["promote", key.as_str()];
            call.extend_from_slice(words);
            let out = t.call(&session("s-1"), &call, "").await;
            assert_eq!(out.code, 2, "{words:?}: {out:?}");
            assert!(
                out.stdout.contains(
                    "is not a flag of `promote` or a field declared by the target collection"
                ),
                "{words:?}: {out:?}"
            );
            assert_eq!(std::fs::read(t.entry_path("s-1", &key)).unwrap(), before);
            assert_eq!(status_of(&t, "s-1", &key), "open");
        }
        let filed_entries =
            std::fs::read_dir(t.checkout.path().join("docs/boxes/quality/frictions"))
                .unwrap()
                .filter(|e| e.as_ref().unwrap().file_name() != "readme.md")
                .count();
        assert_eq!(filed_entries, 0, "nothing filed");
    }

    // mutation: forward `--text body -` or `--title X` to the destination's `add`.
    #[tokio::test]
    async fn the_text_and_title_flags_of_core_promote_do_not_break_a_scratch_promote() {
        let t = T::new();
        collection_at(&t, "quality/frictions", "friction", SEVERITY);
        t.commit_all();
        let key = add_kind(&t, "friction", "A retry").await;
        let out = t
            .call(
                &session("s-1"),
                &["promote", &key, "--text", "body", "-", "--title", "Other"],
                "ignored words\n",
            )
            .await;
        assert_eq!(out.code, 0, "{out:?}");
        let target_key = out.stdout.lines().next().unwrap().to_string();
        let target = filed(&t, "docs/boxes/quality/frictions", &target_key);
        assert!(target.contains("\ntitle: A retry\n"), "{target}");
        assert!(target.contains("What happened."), "{target}");
        assert!(!target.contains("ignored words"), "{target}");
        assert!(out.stdout.contains("ignored `--text body -`"), "{out:?}");
        assert!(out.stdout.contains("ignored `--title Other`"), "{out:?}");
        assert_eq!(status_of(&t, "s-1", &key), "promoted");
    }

    // mutation: send the default `med` to an enum that does not hold it.
    // mutation: send the default `med` to an enum that has no value it means.
    #[tokio::test]
    async fn the_default_severity_is_not_sent_when_the_declared_enum_lacks_it() {
        let t = T::new();
        collection_at(
            &t,
            "quality/frictions",
            "friction",
            "fields:\n  severity:\n    type: enum\n    values: [minor, major]\n",
        );
        t.commit_all();
        let key = add_kind(&t, "friction", "A retry").await;
        let out = t.call(&session("s-1"), &["promote", &key], "").await;
        assert_eq!(out.code, 0, "{out:?}");
        let target_key = out.stdout.lines().next().unwrap().to_string();
        let target = filed(&t, "docs/boxes/quality/frictions", &target_key);
        assert!(!target.contains("severity"), "{target}");
        assert_eq!(status_of(&t, "s-1", &key), "promoted");
    }

    // mutation: refuse the default for an enum that holds only a longer spelling of it (`medium`),
    // which `add` reads `med` as.
    #[tokio::test]
    async fn the_default_severity_is_sent_when_add_reads_it_as_a_declared_value() {
        let t = T::new();
        collection_at(
            &t,
            "quality/frictions",
            "friction",
            "fields:\n  severity:\n    type: enum\n    values: [low, medium, high]\n    required: true\n",
        );
        t.commit_all();
        let key = add_kind(&t, "friction", "A retry").await;
        let out = t.call(&session("s-1"), &["promote", &key], "").await;
        assert_eq!(out.code, 0, "{out:?}");
        let target_key = out.stdout.lines().next().unwrap().to_string();
        let target = filed(&t, "docs/boxes/quality/frictions", &target_key);
        assert!(target.contains("\nseverity: medium\n"), "{target}");
        assert_eq!(status_of(&t, "s-1", &key), "promoted");
    }

    // mutation: mark the entry promoted when `add` refuses the call for a required field.
    #[tokio::test]
    async fn a_required_enum_with_no_fitting_value_refuses_the_promote_and_the_entry_stays_open() {
        let t = T::new();
        collection_at(
            &t,
            "quality/frictions",
            "friction",
            "fields:\n  severity:\n    type: enum\n    values: [minor, major]\n    required: true\n",
        );
        t.commit_all();
        let key = add_kind(&t, "friction", "A retry").await;
        let before = std::fs::read(t.entry_path("s-1", &key)).unwrap();
        let out = t.call(&session("s-1"), &["promote", &key], "").await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
        assert!(out.stdout.contains("severity"), "{out:?}");
        assert_eq!(std::fs::read(t.entry_path("s-1", &key)).unwrap(), before);
        assert_eq!(status_of(&t, "s-1", &key), "open");
    }

    // mutation: read a bare `--to` as typed, with no role.
    #[tokio::test]
    async fn a_bare_to_that_names_a_role_goes_to_the_address_of_the_role() {
        let t = T::new();
        collection_at(&t, "quality/other", "residual", "");
        t.checkout.write(
            ".codescout/box/roles.toml",
            "[roles]\nleftovers = \"quality/other\"\n",
        );
        t.commit_all();
        let key = add_kind(&t, "residual", "Left over").await;
        let out = t
            .call(&session("s-1"), &["promote", &key, "--to", "leftovers"], "")
            .await;
        assert_eq!(out.code, 0, "{out:?}");
        let target_key = out.stdout.lines().next().unwrap().to_string();
        filed(&t, "docs/boxes/quality/other", &target_key);
        assert_eq!(status_of(&t, "s-1", &key), "promoted");
    }

    // mutation: let a role win over a live box of the same name.
    #[tokio::test]
    async fn a_bare_to_that_names_a_live_box_goes_to_that_box_and_not_to_its_role() {
        let t = T::new();
        collection_at(&t, "quality/other", "residual", "");
        collection_at(&t, "runtime/residuals", "residual", "");
        t.checkout.write(
            "docs/boxes/runtime/readme.md",
            "---\nkind: box\ntitle: Runtime\nsummary: s\n---\n\n# Runtime\n",
        );
        t.checkout.write(
            ".codescout/box/roles.toml",
            "[roles]\nruntime = \"quality/other\"\n",
        );
        t.commit_all();
        let key = add_kind(&t, "residual", "Left over").await;
        let out = t
            .call(&session("s-1"), &["promote", &key, "--to", "runtime"], "")
            .await;
        assert_eq!(out.code, 0, "{out:?}");
        let target_key = out.stdout.lines().next().unwrap().to_string();
        filed(&t, "docs/boxes/runtime/residuals", &target_key);
        assert_eq!(status_of(&t, "s-1", &key), "promoted");
    }

    // mutation: read exit 1 of the target's `add` as a refusal: the target entry is filed while the
    // source stays open and no line says so.
    #[cfg(unix)] // the hook is made executable with a unix mode
    #[tokio::test]
    async fn a_promote_whose_target_commit_fails_marks_the_source_and_says_the_target_is_filed() {
        use std::os::unix::fs::PermissionsExt as _;
        let t = T::new();
        t.checkout.write(
            "docs/boxes/k/k/readme.md",
            "---\ntitle: K\nlifetime: ledger\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\ncommit: new-entries\n---\nThe readme body.\n",
        );
        t.commit_all();
        // A pre-commit hook that refuses every commit: the target's commit step fails, exit 1.
        let hooks = tempfile::tempdir().unwrap();
        let hook = hooks.path().join("pre-commit");
        std::fs::write(&hook, "#!/bin/sh\necho no commits today\nexit 1\n").unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        for (name, value) in [
            ("core.hooksPath", hooks.path().to_str().unwrap()),
            ("user.name", "t"),
            ("user.email", "t@example.com"),
            ("commit.gpgsign", "false"),
        ] {
            t.git(&["config", name, value]);
        }
        let key = t.add("s-1", "A note").await;
        let out = t
            .call(&session("s-1"), &["promote", &key, "--to", "k"], "")
            .await;
        assert_eq!(out.code, 1, "{out:?}");
        let target_key = out.stdout.lines().next().unwrap().to_string();
        assert!(
            t.checkout
                .path()
                .join(format!("docs/boxes/k/k/{target_key}.md"))
                .is_file(),
            "the target entry is filed: {out:?}"
        );
        assert_eq!(status_of(&t, "s-1", &key), "promoted", "{out:?}");
        assert!(
            out.stdout
                .contains(&format!("scratch entry {key}: promoted\n")),
            "{out:?}"
        );
        let said = out
            .stdout
            .lines()
            .find(|l| l.starts_with(&format!("the target entry {target_key} is filed in k")))
            .unwrap_or_else(|| panic!("a line says the target is filed: {out:?}"));
        assert!(said.contains("no commits today"), "{said}");
        assert!(said.contains("; "), "a reason and a next step: {said}");
    }

    // mutation: the promotion commits by a path that asks no guard, or its answer does not say that
    // the target entry is not committed.
    #[tokio::test]
    async fn scratch_promotion_on_a_spent_branch_is_not_committed() {
        let t = T::new();
        t.checkout.write(
            "docs/boxes/k/k/readme.md",
            "---\ntitle: K\nlifetime: ledger\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\ncommit: new-entries\n---\nThe readme body.\n",
        );
        t.commit_all();
        crate::cli::boxes::guard::tests::spend(t.checkout.path());
        let head = t.git(&["rev-parse", "HEAD"]);
        let key = t.add("s-1", "A note").await;
        let out = t
            .call_json(&session("s-1"), &["promote", &key, "--to", "k"])
            .await;
        assert_eq!(out.code, 1, "{out:?}");
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        let said = v["target_not_committed"].as_str().unwrap_or_default();
        assert!(said.contains("work is spent: "), "{v}");
        let filed = v["path"].as_str().unwrap();
        assert!(t.checkout.path().join(filed).is_file(), "{v}");
        assert_eq!(t.git(&["rev-parse", "HEAD"]), head);
        assert!(t.git_status().contains(&format!("?? {filed}")), "{v}");
    }

    // mutation: print the working-tree next step when the commit already succeeded, or drop `--session`
    // from the close-by-hand line of another session's box.
    #[test]
    fn the_promote_lines_name_the_next_step_that_is_true() {
        let failed = not_committed_line("k1", "k", "no commits today");
        assert!(
            failed.contains("commit those left in the working tree"),
            "{failed}"
        );
        let stands = not_committed_line(
            "k1",
            "k",
            "commit step failed after the commit succeeded: r",
        );
        assert!(stands.contains("filed and committed in k"), "{stands}");
        assert!(!stands.contains("working tree"), "{stands}");
        assert!(not_committed_line("k1", "k", "").contains("(exit 1)"));
        // The drift guard refused: a commit by hand here is what it prevents.
        let spent = "not committed: work is spent: its 1 code commit(s) are all on dev";
        let refused = not_committed_line("k1", "k", spent);
        assert!(refused.contains(spent), "{refused}");
        assert!(!refused.contains("commit those"), "{refused}");
        let marked = not_marked_line("k1", "e1", "disk full", "scratch --session s-0");
        assert!(
            marked.ends_with(
                "close it by hand: codescout box scratch --session s-0 close e1 dropped"
            ),
            "{marked}"
        );
    }

    // mutation: take the key of any answer, a refusal that exits 1 included (the scratch entry would be
    // marked promoted while the target holds nothing).
    #[test]
    fn only_an_answer_that_filed_the_entry_names_a_target_key() {
        assert_eq!(
            target_key_of("2026-11-29-a\n", false).as_deref(),
            Some("2026-11-29-a")
        );
        assert_eq!(target_key_of("NOT DONE — no\nhint\n", false), None);
        assert_eq!(target_key_of("", false), None);
        let filed = r#"{"done":true,"box":"k","key":"2026-11-29-a"}"#;
        assert_eq!(target_key_of(filed, true).as_deref(), Some("2026-11-29-a"));
        let refused = r#"{"done":false,"not_done":"no","key":"2026-11-29-a"}"#;
        assert_eq!(target_key_of(refused, true), None);
        assert_eq!(target_key_of("not json", true), None);
    }

    // mutation: let `end` remove a box with an open entry, or keep one whose entries are all closed.
    #[tokio::test]
    async fn end_refuses_with_an_open_entry_and_removes_when_all_terminal() {
        let t = T::new();
        let open = t.add("s-1", "Still open").await;
        let done = t.add("s-1", "Finished").await;
        let out = t.call(&session("s-1"), &["close", &done, "done"], "").await;
        assert_eq!(out.code, 0, "{out:?}");
        let out = t.call(&session("s-1"), &["end"], "").await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
        assert_eq!(out.stdout.lines().count(), 1, "one line: {out:?}");
        assert!(out.stdout.contains(&open), "names the open entry: {out:?}");
        assert!(!out.stdout.contains(&done), "{out:?}");
        assert!(t.dir("s-1").is_dir());
        let out = t
            .call(
                &session("s-1"),
                &["close", &open, "dropped", "--text", "reason", "-"],
                "not needed\n",
            )
            .await;
        assert_eq!(out.code, 0, "{out:?}");
        let text = std::fs::read_to_string(t.entry_path("s-1", &open)).unwrap();
        assert!(text.contains("\nstatus: dropped\n"), "{text}");
        assert!(text.ends_with("## Closed\n\nnot needed\n"), "{text}");
        let out = t.call(&session("s-1"), &["end"], "").await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(!t.dir("s-1").exists(), "the box is removed");
    }

    // mutation: `close` reads `--text body -` as the field `body` and refuses, or drops the note.
    #[tokio::test]
    async fn scratch_close_reads_text_body_dash_as_the_reason() {
        let t = T::new();
        let key = t.add("s-1", "Open").await;
        let out = t
            .call(
                &session("s-1"),
                &["close", &key, "dropped", "--text", "body", "-"],
                "gone\n",
            )
            .await;
        assert_eq!(out.code, 0, "{out:?}");
        let text = std::fs::read_to_string(t.entry_path("s-1", &key)).unwrap();
        assert!(text.ends_with("## Closed\n\ngone\n"), "{text}");
        let notes: Vec<&str> = out
            .stdout
            .lines()
            .filter(|l| l.starts_with("note: "))
            .collect();
        assert_eq!(notes.len(), 1, "{out:?}");
        assert!(
            notes[0].contains("`--text body`") && notes[0].contains("`--text reason`"),
            "{out:?}"
        );
        // A lone `-` is the reason too, and a lone field name has no source.
        let other = t.add("s-1", "Other").await;
        let out = t
            .call(
                &session("s-1"),
                &["close", &other, "done", "--text", "-"],
                "ok\n",
            )
            .await;
        assert_eq!(out.code, 0, "{out:?}");
        let third = t.add("s-1", "Third").await;
        let before = std::fs::read(t.entry_path("s-1", &third)).unwrap();
        let out = t
            .call(
                &session("s-1"),
                &["close", &third, "done", "--text", "reason"],
                "x\n",
            )
            .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains("has no source"), "{out:?}");
        assert_eq!(std::fs::read(t.entry_path("s-1", &third)).unwrap(), before);
    }

    // mutation: `close` keeps its note out of the `--json` answer.
    #[tokio::test]
    async fn scratch_close_says_what_it_read_of_its_text_in_json() {
        let t = T::new();
        for args in [&["--text", "-"][..], &["--text", "body", "-"][..]] {
            let key = t.add("s-1", "Open").await;
            let mut words = vec!["close", key.as_str(), "dropped"];
            words.extend_from_slice(args);
            let out = t.call_json_stdin(&session("s-1"), &words, "gone\n").await;
            assert_eq!(out.code, 0, "{args:?}: {out:?}");
            let v: Value = serde_json::from_str(&out.stdout).unwrap();
            assert_eq!(v["done"], true, "{args:?}: {v}");
            assert_eq!(
                v["notes"].as_array().map(Vec::len),
                Some(1),
                "{args:?}: {v}"
            );
            let text = std::fs::read_to_string(t.entry_path("s-1", &key)).unwrap();
            assert!(text.ends_with("## Closed\n\ngone\n"), "{args:?}: {text}");
        }
    }

    // mutation: `add` ignores `--body` and files the entry with no text, or takes it with no note.
    #[tokio::test]
    async fn scratch_add_reads_body_as_text_body() {
        let t = T::new();
        // `-` is stdin, words are the text; the flag after either is still read.
        for (source, title) in [("-", "From stdin"), ("**Goal:** x", "Inline")] {
            let args = ["add", "--body", source, "--kind", "plan", "--title", title];
            let out = t
                .call_json_stdin(&session("s-1"), &args, "**Goal:** x\n")
                .await;
            assert_eq!(out.code, 0, "{out:?}");
            let v: Value = serde_json::from_str(&out.stdout).unwrap();
            let notes = v["notes"].to_string();
            assert!(notes.contains("read `--body` as `--text`"), "{v}");
            assert!(!notes.contains("ignored"), "{v}");
            let key = v["key"].as_str().unwrap();
            let text = std::fs::read_to_string(t.entry_path("s-1", key)).unwrap();
            assert!(text.contains(&format!("title: {title}\n")), "{text}");
            assert!(text.contains("entry_kind: plan\n"), "{text}");
            assert!(text.trim_end().ends_with("\n**Goal:** x"), "{text}");
        }
        let out = t
            .call(&session("s-1"), &["add", "--title", "Q", "--body"], "")
            .await;
        assert_eq!(out.code, 2, "{out:?}");
    }

    // mutation: a lone `--text` that is JSON, a path or a flag is read as the text.
    #[tokio::test]
    async fn scratch_refuses_a_lone_text_that_two_readings_fit_and_writes_nothing() {
        let t = T::new();
        let key = t.add("s-1", "Open").await;
        let before = std::fs::read(t.entry_path("s-1", &key)).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("why.md");
        std::fs::write(&file, "x").unwrap();
        let path = file.to_str().unwrap();
        for lone in ["{\"reason\":\"x\"}", "@in.json", path, "--encoded"] {
            let out = t
                .call(
                    &session("s-1"),
                    &["close", &key, "done", "--text", lone],
                    "x\n",
                )
                .await;
            assert_eq!(out.code, 2, "{lone}: {out:?}");
            assert!(out.stdout.starts_with("NOT DONE — "), "{lone}: {out:?}");
            assert_eq!(std::fs::read(t.entry_path("s-1", &key)).unwrap(), before);
            let out = t
                .call(
                    &session("s-1"),
                    &["add", "--title", "Never", "--text", lone],
                    "x\n",
                )
                .await;
            assert_eq!(out.code, 2, "{lone}: {out:?}");
        }
        assert_eq!(
            t.loaded("s-1").node().entries.len(),
            1,
            "no entry was added"
        );
    }

    // mutation: `add` refuses a lone literal after `--text`, or loses its note.
    #[tokio::test]
    async fn scratch_add_takes_a_lone_literal_body() {
        let t = T::new();
        // The first add of a session makes the box and says so: start from a box that exists.
        t.add("s-1", "Seed").await;
        let out = t
            .call(
                &session("s-1"),
                &["add", "--title", "Plain", "--text", "a body"],
                "",
            )
            .await;
        assert_eq!(out.code, 0, "{out:?}");
        let key = out.stdout.lines().next().unwrap().to_string();
        let text = std::fs::read_to_string(t.entry_path("s-1", &key)).unwrap();
        assert!(text.contains("a body"), "{text}");
        let notes: Vec<&str> = out
            .stdout
            .lines()
            .filter(|l| l.starts_with("note: "))
            .collect();
        assert_eq!(
            notes,
            ["note: read `--text <text>` as the body; next time `--text body -`"],
            "{out:?}"
        );
        // `--json`: the same note, as an item of `notes`.
        let out = t
            .call_json(
                &session("s-1"),
                &["add", "--title", "Json", "--text", "a body"],
            )
            .await;
        assert_eq!(out.code, 0, "{out:?}");
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(v["done"], true, "{v}");
        assert_eq!(
            v["notes"],
            json!(["read `--text <text>` as the body; next time `--text body -`"]),
            "{v}"
        );
    }

    // mutation: ignore `--session`, or read it for `add` too.
    #[tokio::test]
    async fn session_flag_reads_another_sessions_box() {
        let t = T::new();
        t.add("s-0", "Left by the dead session").await;
        let mine = t
            .call(&session("s-1"), &["list", "--session", "s-0"], "")
            .await;
        assert_eq!(mine.code, 0, "{mine:?}");
        assert!(mine.stdout.contains("Left by the dead session"), "{mine:?}");
        let own = t.call(&session("s-1"), &["list"], "").await;
        assert_eq!(own.code, 0, "{own:?}");
        assert!(!own.stdout.contains("Left by the dead session"), "{own:?}");
        // The flag before the verb, and no verb at all, read the same box.
        let bare = t.call(&session("s-1"), &["--session", "s-0"], "").await;
        assert!(bare.stdout.contains("Left by the dead session"), "{bare:?}");
        // `add` writes only this session's box.
        let out = t
            .call(
                &session("s-1"),
                &["add", "--title", "X", "--session", "s-0"],
                "",
            )
            .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert_eq!(t.loaded("s-0").node().entries.len(), 1);
    }

    // mutation: pick the verb before `--session` is taken out of the words (the verb becomes `list`).
    #[tokio::test]
    async fn a_session_flag_before_the_verb_runs_that_verb() {
        let t = T::new();
        let key = t.add("s-0", "Left open").await;
        let listed = t
            .call(&session("s-1"), &["--session", "s-0", "list"], "")
            .await;
        assert_eq!(listed.code, 0, "{listed:?}");
        assert!(listed.stdout.contains("Left open"), "{listed:?}");
        assert!(!listed.stdout.contains("note: "), "{listed:?}");
        let closed = t
            .call(
                &session("s-1"),
                &["--session=s-0", "close", &key, "done"],
                "",
            )
            .await;
        assert_eq!(closed.stdout, format!("{key} done\n"), "{closed:?}");
        assert_eq!(closed.code, 0, "{closed:?}");
        assert_eq!(status_of(&t, "s-0", &key), "done");
    }

    /// The words after `codescout box scratch` of the command `hint` names, run as `caller`; a
    /// placeholder `<entry>` is `entry` and `done|dropped` is `done`.
    async fn run_hint(t: &T, caller: &str, hint: &str, entry: &str) -> Outcome {
        let rest = hint
            .split_once("codescout box scratch ")
            .unwrap_or_else(|| panic!("no scratch command in {hint:?}"))
            .1;
        let words: Vec<String> = rest
            .split_whitespace()
            .map(|w| w.trim_matches(|c| c == '`' || c == '(' || c == ')'))
            .map(|w| match w {
                "<entry>" => entry.to_string(),
                "done|dropped" => "done".to_string(),
                w => w.to_string(),
            })
            .collect();
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        t.call(&session(caller), &words, "").await
    }

    // mutation: print a next step of another session's box without `--session <id>` (it would act on
    // the caller's own box), or let the root view's hint run as `list` with a note.
    #[tokio::test]
    async fn every_next_step_printed_for_another_sessions_box_runs_unchanged() {
        let t = T::new();
        t.add("s-1", "The callers own entry").await;
        let key = t.add("s-0", "Left by s-0").await;
        // The root view's line of the box.
        let line = scratch_text(&[ScratchLine {
            session: "s-0".into(),
            open: 1,
            action: ScratchAction::Listed { expires: today() },
        }]);
        let hint = line
            .split_once('(')
            .unwrap()
            .1
            .trim_end()
            .trim_end_matches(')');
        let out = run_hint(&t, "s-1", hint, &key).await;
        assert_eq!(out.code, 0, "{hint}: {out:?}");
        assert!(out.stdout.contains("Left by s-0"), "{hint}: {out:?}");
        assert!(!out.stdout.contains("note: "), "{hint}: {out:?}");
        // The refusal of `show` with no match points at `list --all` of the same box.
        let missed = t
            .call(
                &session("s-1"),
                &["--session", "s-0", "show", "nomatch"],
                "",
            )
            .await;
        assert_eq!(missed.code, 2, "{missed:?}");
        let out = run_hint(&t, "s-1", &missed.stdout, &key).await;
        assert_eq!(out.code, 0, "{missed:?}: {out:?}");
        assert!(out.stdout.contains("Left by s-0"), "{missed:?}: {out:?}");
        assert!(
            !out.stdout.contains("The callers own"),
            "{missed:?}: {out:?}"
        );
        // The refusal of `close` with no match, the same.
        let missed = t
            .call(
                &session("s-1"),
                &["--session", "s-0", "close", "nomatch", "done"],
                "",
            )
            .await;
        assert_eq!(missed.code, 2, "{missed:?}");
        let out = run_hint(&t, "s-1", &missed.stdout, &key).await;
        assert!(out.stdout.contains("Left by s-0"), "{missed:?}: {out:?}");
        // The refusal of `end` names the close of the open entry in the same box.
        let refused = t
            .call(&session("s-1"), &["end", "--session", "s-0"], "")
            .await;
        assert_eq!(refused.code, 2, "{refused:?}");
        let out = run_hint(&t, "s-1", &refused.stdout, &key).await;
        assert_eq!(out.code, 0, "{refused:?}: {out:?}");
        assert_eq!(status_of(&t, "s-0", &key), "done", "{refused:?}");
        assert_eq!(t.loaded("s-1").node().entries[0].meta.status, "open");
    }

    #[tokio::test]
    async fn a_session_flag_that_is_not_one_path_component_is_refused() {
        let t = T::new();
        for id in ["../x", ".hidden", "a/b", ""] {
            let out = t
                .call(&session("s-1"), &["list", "--session", id], "")
                .await;
            assert_eq!(out.code, 2, "{id:?}: {out:?}");
            assert!(out.stdout.starts_with("NOT DONE — "), "{id:?}: {out:?}");
            assert_eq!(out.stdout.lines().count(), 1, "{id:?}: {out:?}");
        }
    }

    #[tokio::test]
    async fn show_prints_an_entry_and_close_refuses_promoted() {
        let t = T::new();
        let out = t
            .call(
                &session("s-1"),
                &[
                    "add", "--kind", "question", "--title", "Why", "--text", "body", "-",
                ],
                "Because.\n",
            )
            .await;
        let key = out.stdout.lines().next().unwrap().to_string();
        let shown = t.call(&session("s-1"), &["show", &key, "--full"], "").await;
        assert_eq!(shown.code, 0, "{shown:?}");
        assert!(shown.stdout.contains("Because."), "{shown:?}");
        let before = std::fs::read(t.entry_path("s-1", &key)).unwrap();
        for words in [
            &["close", key.as_str(), "promoted"][..],
            &["close", key.as_str()][..],
            &["close", key.as_str(), "open"][..],
        ] {
            let out = t.call(&session("s-1"), words, "").await;
            assert_eq!(out.code, 2, "{words:?}: {out:?}");
            assert_eq!(out.stdout.lines().count(), 1, "{words:?}: {out:?}");
            assert_eq!(std::fs::read(t.entry_path("s-1", &key)).unwrap(), before);
        }
    }

    /// `show` prints the path of the entry, and the entry of a scratch box lives outside the checkout,
    /// in the resident folder of the session. A path relative to that folder (`docs/boxes/scratch/
    /// scratch/<key>.md`) names a file that is in no checkout, so the agent could not open it.
    /// docs/boxes/quality/frictions/2026-12-16-box-scratch-show-prints-path-docs-boxes-scratch-scratch-key.md
    #[tokio::test]
    async fn show_prints_the_path_of_the_file_it_shows() {
        let t = T::new();
        let out = t
            .call(
                &session("s-1"),
                &["add", "--kind", "question", "--title", "Why"],
                "",
            )
            .await;
        let key = out.stdout.lines().next().unwrap().to_string();
        let shown = t.call(&session("s-1"), &["show", &key], "").await;
        assert_eq!(shown.code, 0, "{shown:?}");
        let printed = shown
            .stdout
            .lines()
            .find_map(|line| line.strip_prefix("path: "))
            .unwrap_or_else(|| panic!("no `path:` line in {shown:?}"));
        assert!(
            Path::new(printed).is_file(),
            "the printed path must name the file that holds the entry: {printed}"
        );
        assert_eq!(Path::new(printed), t.entry_path("s-1", &key));
    }

    #[tokio::test]
    async fn a_box_that_lost_its_readme_is_refused_and_the_next_add_brings_it_back() {
        let t = T::new();
        let made = t
            .call(
                &session("s-1"),
                &["add", "--kind", "plan", "--title", "P"],
                "",
            )
            .await;
        let key = made.stdout.lines().next().unwrap().to_string();
        let folder = t.entry_path("s-1", &key).parent().unwrap().to_path_buf();
        std::fs::remove_file(folder.join("readme.md")).unwrap();

        for words in [
            &["list"][..],
            &["show", &key],
            &["close", &key, "done"],
            &["end"],
            &["handoff", "--to", "s-9"],
        ] {
            let out = t.call(&session("s-1"), words, "").await;
            assert_eq!(out.code, 2, "{words:?}: {out:?}");
            assert!(
                out.stdout.contains("1 entry file and no readme.md")
                    && out.stdout.contains("codescout box scratch add --title"),
                "{words:?}: {out:?}"
            );
        }
        let other = t
            .call_json(&session("s-2"), &["list", "--session", "s-1"])
            .await;
        assert_eq!(other.code, 2, "{other:?}");
        assert!(
            other.stdout.contains("no readme.md") && !other.stdout.contains("has no scratch box"),
            "{other:?}"
        );

        let added = t.call(&session("s-1"), &["add", "--title", "Q"], "").await;
        assert_eq!(added.code, 0, "{added:?}");
        let listed = t.call_json(&session("s-1"), &["list"]).await;
        let v: Value = serde_json::from_str(&listed.stdout).unwrap();
        assert_eq!(v["entries"].as_array().unwrap().len(), 2, "{v}");
    }

    /// A plain file in the place of the folder fails the listing for every user, root included.
    #[tokio::test]
    async fn a_box_whose_folder_cannot_be_read_is_refused() {
        let t = T::new();
        let folder = t.dir("s-1").join(COLLECTION_DIR);
        std::fs::create_dir_all(folder.parent().unwrap()).unwrap();
        std::fs::write(&folder, "x").unwrap();
        let out = t.call_json(&session("s-1"), &["list"]).await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains("cannot be read"), "{out:?}");
    }

    #[tokio::test]
    async fn a_verb_on_a_session_with_no_box_names_the_next_step() {
        let t = T::new();
        let own = t.call(&session("s-1"), &["list"], "").await;
        assert_eq!(own.code, 0, "{own:?}");
        assert!(
            own.stdout.contains("codescout box scratch add --title"),
            "{own:?}"
        );
        let out = t.call(&session("s-1"), &["end"], "").await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.contains("codescout box scratch add --title"),
            "{out:?}"
        );
        let other = t
            .call(&session("s-1"), &["list", "--session", "s-9"], "")
            .await;
        assert_eq!(other.code, 0, "{other:?}");
        assert!(
            other.stdout.contains("no scratch box for session s-9")
                && other.stdout.contains("(checked "),
            "{other:?}"
        );
        let other_json = t
            .call_json(&session("s-1"), &["list", "--session", "s-9"])
            .await;
        assert_eq!(other_json.code, 0, "{other_json:?}");
        let parsed: Value = serde_json::from_str(&other_json.stdout).unwrap();
        assert_eq!(parsed["shown"], json!(true), "{parsed}");
        assert_eq!(parsed["session"], json!("s-9"), "{parsed}");
        assert_eq!(parsed["entries"], json!([]), "{parsed}");
        assert!(
            parsed["note"]
                .as_str()
                .is_some_and(|n| n.contains("s-9") && n.contains("(checked ")),
            "{parsed}"
        );
        let other_show = t
            .call(&session("s-1"), &["show", "x", "--session", "s-9"], "")
            .await;
        assert_eq!(other_show.code, 2, "{other_show:?}");
        assert!(
            other_show
                .stdout
                .starts_with("NOT DONE — session s-9 has no scratch box"),
            "{other_show:?}"
        );
        let other_end = t
            .call(&session("s-1"), &["end", "--session", "s-9"], "")
            .await;
        assert_eq!(other_end.code, 2, "{other_end:?}");
        assert!(
            other_end
                .stdout
                .starts_with("NOT DONE — session s-9 has no scratch box"),
            "{other_end:?}"
        );
        let unknown = t.call(&session("s-1"), &["frobnicate"], "").await;
        assert_eq!(unknown.code, 2, "{unknown:?}");
        assert!(
            unknown
                .stdout
                .contains("add, list, show, edit, close, promote, handoff, end"),
            "{unknown:?}"
        );
    }

    #[tokio::test]
    async fn scratch_edit_replaces_text_body_title_and_refuses_bad_edits() {
        let t = T::new();
        let added = t
            .call(
                &session("s-1"),
                &["add", "--title", "My Plan", "--text", "body", "-"],
                "step 1: alpha\nstep 2: beta\nstep 3: alpha\n",
            )
            .await;
        assert_eq!(added.code, 0, "{added:?}");
        let key = added.stdout.lines().next().unwrap().to_string();
        let path = t.dir("s-1").join(COLLECTION_DIR).join(format!("{key}.md"));

        // Help lists `edit`.
        let help = t.call(&session("s-1"), &["--help"], "").await;
        assert_eq!(help.code, 0, "{help:?}");
        assert!(help.stdout.contains("edit <entry>"), "{help:?}");

        // Atomic multiple --old/--new pairs: second pair misses, file unchanged.
        let before = std::fs::read_to_string(&path).unwrap();
        let miss = t
            .call(
                &session("s-1"),
                &[
                    "edit", &key, "--old", "beta", "--new", "BETA", "--old", "missing", "--new",
                    "X",
                ],
                "",
            )
            .await;
        assert_eq!(miss.code, 2, "{miss:?}");
        assert!(miss.stdout.contains("pair 2 of 2"), "{miss:?}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), before);

        // Ambiguous --old is refused without writing.
        let dup = t
            .call(
                &session("s-1"),
                &["edit", &key, "--old", "alpha", "--new", "ALPHA"],
                "",
            )
            .await;
        assert_eq!(dup.code, 2, "{dup:?}");
        assert!(dup.stdout.contains("found 2 times"), "{dup:?}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), before);

        // Valid repeated --old/--new pairs apply in order.
        let ok = t
            .call(
                &session("s-1"),
                &[
                    "edit",
                    &key,
                    "--old",
                    "step 1: alpha",
                    "--new",
                    "step 1: done",
                    "--old",
                    "step 2: beta",
                    "--new",
                    "step 2: gamma",
                ],
                "",
            )
            .await;
        assert_eq!(ok.code, 0, "{ok:?}");
        let after_pairs = std::fs::read_to_string(&path).unwrap();
        assert!(
            after_pairs.contains("step 1: done\nstep 2: gamma\nstep 3: alpha\n"),
            "{after_pairs}"
        );

        // Mixing --text body with --old/--new is a genuine conflict and stays refused.
        let conflict = t
            .call(
                &session("s-1"),
                &[
                    "edit", &key, "--text", "body", "-", "--old", "done", "--new", "x",
                ],
                "whole replacement\n",
            )
            .await;
        assert_eq!(conflict.code, 2, "{conflict:?}");
        assert!(
            conflict
                .stdout
                .contains("cannot be combined with `--old` or `--new`"),
            "{conflict:?}"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), after_pairs);

        // --text body - replaces the full body and preserves frontmatter.
        let whole = t
            .call(
                &session("s-1"),
                &["edit", &key, "--text", "body", "-"],
                "fresh body\n",
            )
            .await;
        assert_eq!(whole.code, 0, "{whole:?}");
        let after_body = std::fs::read_to_string(&path).unwrap();
        assert!(after_body.ends_with("---\nfresh body\n"), "{after_body}");
        assert!(after_body.contains("title: My Plan"), "{after_body}");

        // Other field names and lone `--text -` are refused without overwriting the body.
        for (flag_args, expected) in [
            (
                vec!["edit", key.as_str(), "--text", "reason", "-"],
                "`reason` is not a field of `scratch edit`",
            ),
            (
                vec!["edit", key.as_str(), "--text", "text", "-"],
                "`text` is not a field of `scratch edit`",
            ),
            (
                vec!["edit", key.as_str(), "--text", "-"],
                "`--text` needs a field and a source",
            ),
        ] {
            let refused = t
                .call(&session("s-1"), &flag_args, "should not write\n")
                .await;
            assert_eq!(refused.code, 2, "{flag_args:?}: {refused:?}");
            assert!(
                refused.stdout.contains(expected),
                "{flag_args:?}: expected {expected:?} in {refused:?}"
            );
            assert_eq!(std::fs::read_to_string(&path).unwrap(), after_body);
        }

        // --title updates the title and keeps the key/filename.
        let titled = t
            .call(
                &session("s-1"),
                &["edit", &key, "--title", "Renamed Plan"],
                "",
            )
            .await;
        assert_eq!(titled.code, 0, "{titled:?}");
        assert!(path.is_file());
        let after_title = std::fs::read_to_string(&path).unwrap();
        assert!(after_title.contains("title: Renamed Plan"), "{after_title}");
        assert!(after_title.ends_with("---\nfresh body\n"), "{after_title}");

        // Editing a closed entry is refused without modifying the file.
        let closed = t.call(&session("s-1"), &["close", &key, "done"], "").await;
        assert_eq!(closed.code, 0, "{closed:?}");
        let after_close = std::fs::read_to_string(&path).unwrap();
        let refused_edit = t
            .call(
                &session("s-1"),
                &["edit", &key, "--text", "body", "-"],
                "should not write\n",
            )
            .await;
        assert_eq!(refused_edit.code, 2, "{refused_edit:?}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), after_close);
    }

    #[tokio::test]
    async fn scratch_edit_combines_title_anchors_relations_and_body_atomically() {
        let t = T::new();
        let added = t
            .call(
                &session("s-1"),
                &[
                    "add",
                    "--kind",
                    "plan",
                    "--title",
                    "Initial Plan",
                    "--text",
                    "body",
                    "-",
                ],
                "Goal: old goal\nDone when: old check\n",
            )
            .await;
        assert_eq!(added.code, 0, "{added:?}");
        let key = added.stdout.lines().next().unwrap().to_string();
        let path = t.dir("s-1").join(COLLECTION_DIR).join(format!("{key}.md"));

        // 1. Combined --title + --anchor + --text body - in one call.
        let combo1 = t
            .call(
                &session("s-1"),
                &[
                    "edit",
                    &key,
                    "--title",
                    "Updated Plan",
                    "--anchor",
                    "src/cli/boxes/scratch.rs#edit",
                    "--text",
                    "body",
                    "-",
                ],
                "Goal: combined update\nDone when: tests pass\n",
            )
            .await;
        assert_eq!(combo1.code, 0, "{combo1:?}");
        let after_combo1 = std::fs::read_to_string(&path).unwrap();
        assert!(
            after_combo1.contains("title: Updated Plan"),
            "{after_combo1}"
        );
        assert!(
            after_combo1.contains("edited:title codescout:s-1"),
            "{after_combo1}"
        );
        assert!(
            after_combo1.contains("Goal: combined update\nDone when: tests pass\n"),
            "{after_combo1}"
        );
        assert!(
            after_combo1.contains("**Anchor:** `src/cli/boxes/scratch.rs#edit`"),
            "{after_combo1}"
        );

        // 2. Combined --title + --old/--new in one call.
        let combo2 = t
            .call(
                &session("s-1"),
                &[
                    "edit",
                    &key,
                    "--title",
                    "Refined Plan",
                    "--old",
                    "tests pass",
                    "--new",
                    "all unit tests pass",
                ],
                "",
            )
            .await;
        assert_eq!(combo2.code, 0, "{combo2:?}");
        let after_combo2 = std::fs::read_to_string(&path).unwrap();
        assert!(
            after_combo2.contains("title: Refined Plan"),
            "{after_combo2}"
        );
        assert!(
            after_combo2.contains("Done when: all unit tests pass"),
            "{after_combo2}"
        );
        assert!(
            after_combo2.contains("**Anchor:** `src/cli/boxes/scratch.rs#edit`"),
            "{after_combo2}"
        );

        // 3. Combined --rel + --text body - in one call.
        let combo3 = t
            .call(
                &session("s-1"),
                &[
                    "edit",
                    &key,
                    "--rel",
                    "depends_on=2026-12-01-prereq",
                    "--anchor",
                    "src/cli/boxes/read.rs",
                    "--text",
                    "body",
                    "-",
                ],
                "Goal: track prerequisite\nDone when: merged\n",
            )
            .await;
        assert_eq!(combo3.code, 0, "{combo3:?}");
        assert!(
            combo3.stdout.contains(
                "note: `--text body` replaced the body and dropped previous links: anchor `src/cli/boxes/scratch.rs#edit`"
            ),
            "replacing body that carried an anchor must emit a note naming dropped links: {combo3:?}"
        );
        let after_combo3 = std::fs::read_to_string(&path).unwrap();
        assert!(
            after_combo3.contains("Goal: track prerequisite"),
            "{after_combo3}"
        );
        assert!(
            after_combo3.contains("**Depends on:** [[2026-12-01-prereq]]"),
            "{after_combo3}"
        );
        assert!(
            after_combo3.contains("**Anchor:** `src/cli/boxes/read.rs`"),
            "{after_combo3}"
        );

        // 4. Atomicity: missing --old combined with --title, --anchor, and --rel must refuse
        //    without partially applying any frontmatter or link change.
        let fail_old = t
            .call(
                &session("s-1"),
                &[
                    "edit",
                    &key,
                    "--title",
                    "Should Not Apply",
                    "--anchor",
                    "src/lib.rs",
                    "--rel",
                    "relates_to=2026-12-01-other",
                    "--old",
                    "text that does not exist",
                    "--new",
                    "replacement",
                ],
                "",
            )
            .await;
        assert_eq!(fail_old.code, 2, "{fail_old:?}");
        assert!(fail_old.stdout.contains("not found"), "{fail_old:?}");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            after_combo3,
            "failed --old must not partially write --title, --anchor, or --rel"
        );

        // 5. Atomicity: unknown --rel combined with --title and --text body must refuse cleanly.
        let fail_rel = t
            .call(
                &session("s-1"),
                &[
                    "edit",
                    &key,
                    "--title",
                    "Should Not Apply Either",
                    "--rel",
                    "not_a_real_rel=2026-12-01-other",
                    "--text",
                    "body",
                    "-",
                ],
                "should not overwrite\n",
            )
            .await;
        assert_eq!(fail_rel.code, 2, "{fail_rel:?}");
        assert!(fail_rel.stdout.contains("unknown relation"), "{fail_rel:?}");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            after_combo3,
            "failed --rel must not partially write --title or body"
        );
    }

    #[tokio::test]
    async fn scratch_edit_combined_unanchor_unrel_multi_pair_and_overlay_sync() {
        use crate::librarian::kg::overlay::{
            query_peer_activity_readonly, OverlayContext, OverlayLiveness, PeerActivityQuery,
        };
        use std::collections::BTreeSet;
        use std::sync::Arc;

        let t = T::new();
        let author = session("s-combo-plan");
        let added = t
            .call(
                &author,
                &[
                    "add",
                    "--kind",
                    "plan",
                    "--title",
                    "Alpha Plan",
                    "--anchor",
                    "src/old.rs#keep",
                    "--anchor",
                    "src/drop.rs",
                    "--rel",
                    "depends_on=2026-12-01-old-dep",
                    "--text",
                    "body",
                    "-",
                ],
                "Goal: part one\nDone when: part two\n",
            )
            .await;
        assert_eq!(added.code, 0, "{added:?}");
        let key = added.stdout.lines().next().unwrap().to_owned();
        let path = t
            .dir("s-combo-plan")
            .join(COLLECTION_DIR)
            .join(format!("{key}.md"));

        // Combined --title + --unanchor + --anchor + --unrel + --rel + two --old/--new pairs.
        let edited = t
            .call(
                &author,
                &[
                    "edit",
                    &key,
                    "--title",
                    "Beta Plan",
                    "--unanchor",
                    "src/drop.rs",
                    "--anchor",
                    "src/new.rs#run",
                    "--unrel",
                    "depends_on=2026-12-01-old-dep",
                    "--rel",
                    "implements=2026-12-02-adr-new",
                    "--old",
                    "part one",
                    "--new",
                    "step one",
                    "--old",
                    "part two",
                    "--new",
                    "step two",
                ],
                "",
            )
            .await;
        assert_eq!(edited.code, 0, "{edited:?}");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("title: Beta Plan"), "{text}");
        assert!(
            text.contains("Goal: step one\nDone when: step two"),
            "{text}"
        );
        assert!(text.contains("**Anchor:** `src/old.rs#keep`"), "{text}");
        assert!(text.contains("**Anchor:** `src/new.rs#run`"), "{text}");
        assert!(!text.contains("src/drop.rs"), "{text}");
        assert!(
            text.contains("**Implements:** [[2026-12-02-adr-new]]"),
            "{text}"
        );
        assert!(!text.contains("2026-12-01-old-dep"), "{text}");

        // Verify overlay.db synced the new title, new anchor, and dropped old anchor!
        let peer_ctx = OverlayContext::new(
            Some(t.resident.path().to_path_buf()),
            Some("s-peer-check".to_owned()),
            Arc::new(|_| OverlayLiveness::Live),
            Utc::now().timestamp(),
        );
        let new_hits = query_peer_activity_readonly(
            t.checkout.path(),
            &PeerActivityQuery {
                self_key: "other",
                anchors: &["src/new.rs#run".to_owned()],
                rel_targets: &BTreeSet::new(),
            },
            &peer_ctx,
        );
        assert_eq!(new_hits.len(), 1, "{new_hits:?}");
        assert_eq!(
            new_hits[0].title.as_deref(),
            Some("Beta Plan"),
            "{new_hits:?}"
        );

        let dropped_hits = query_peer_activity_readonly(
            t.checkout.path(),
            &PeerActivityQuery {
                self_key: "other",
                anchors: &["src/drop.rs".to_owned()],
                rel_targets: &BTreeSet::new(),
            },
            &peer_ctx,
        );
        assert!(dropped_hits.is_empty(), "{dropped_hits:?}");

        // Unmatched --unanchor and --unrel emit notes naming what matched nothing.
        let unmatched = t
            .call(
                &author,
                &[
                    "edit",
                    &key,
                    "--unanchor",
                    "src/does_not_exist.rs",
                    "--unrel",
                    "depends_on=2026-12-01-missing-rel",
                ],
                "",
            )
            .await;
        assert_eq!(unmatched.code, 0, "{unmatched:?}");
        assert!(
            unmatched.stdout.contains(
                "note: `--unanchor src/does_not_exist.rs` matched no anchor on the entry"
            ),
            "{unmatched:?}"
        );
        assert!(
            unmatched.stdout.contains(
                "note: `--unrel depends_on=2026-12-01-missing-rel` matched no relation on the entry"
            ),
            "{unmatched:?}"
        );

        // Atomicity on 2-pair --old/--new where pair 1 matches and pair 2 misses:
        // neither the file nor overlay.db may change.
        let before = std::fs::read_to_string(&path).unwrap();
        let failed = t
            .call(
                &author,
                &[
                    "edit",
                    &key,
                    "--title",
                    "Gamma Plan",
                    "--anchor",
                    "src/never.rs",
                    "--old",
                    "step one",
                    "--new",
                    "should not land",
                    "--old",
                    "missing second pair",
                    "--new",
                    "x",
                ],
                "",
            )
            .await;
        assert_eq!(failed.code, 2, "{failed:?}");
        assert!(failed.stdout.contains("pair 2 of 2"), "{failed:?}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
        let never_hits = query_peer_activity_readonly(
            t.checkout.path(),
            &PeerActivityQuery {
                self_key: "other",
                anchors: &["src/never.rs".to_owned()],
                rel_targets: &BTreeSet::new(),
            },
            &peer_ctx,
        );
        assert!(never_hits.is_empty(), "{never_hits:?}");
    }

    #[tokio::test]
    async fn scratch_edit_notes_preserve_relation_direction_tokens_and_old_body_unanchors() {
        let t = T::new();
        let author = session("s-rel-notes");
        let added = t
            .call(
                &author,
                &[
                    "add",
                    "--title",
                    "Direction And Token Notes",
                    "--anchor",
                    "src/kept.rs",
                    "--rel",
                    "blocks=2026-12-01-downstream",
                    "--rel",
                    "depends_on=2026-12-02-spec:T-1",
                    "--text",
                    "body",
                    "-",
                ],
                "Initial body.\n",
            )
            .await;
        assert_eq!(added.code, 0, "{added:?}");
        let key = added.stdout.lines().next().unwrap().to_owned();
        let path = t
            .dir("s-rel-notes")
            .join(COLLECTION_DIR)
            .join(format!("{key}.md"));

        // 1. `--unrel depends_on=2026-12-01-downstream` on a `**Blocks:**` entry removes nothing
        //    and emits a "matched no relation" note.
        let wrong_dir = t
            .call(
                &author,
                &["edit", &key, "--unrel", "depends_on=2026-12-01-downstream"],
                "",
            )
            .await;
        assert_eq!(wrong_dir.code, 0, "{wrong_dir:?}");
        assert!(
            wrong_dir.stdout.contains(
                "note: `--unrel depends_on=2026-12-01-downstream` matched no relation on the entry"
            ),
            "{wrong_dir:?}"
        );
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .contains("**Blocks:** [[2026-12-01-downstream]]"));

        // 2. `--unrel blocks=2026-12-01-downstream` removes the line and emits NO unmatched note.
        let right_dir = t
            .call(
                &author,
                &["edit", &key, "--unrel", "blocks=2026-12-01-downstream"],
                "",
            )
            .await;
        assert_eq!(right_dir.code, 0, "{right_dir:?}");
        assert!(
            !right_dir.stdout.contains("matched no relation"),
            "valid --unrel blocks=K must not emit unmatched note: {right_dir:?}"
        );
        assert!(!std::fs::read_to_string(&path)
            .unwrap()
            .contains("2026-12-01-downstream"));

        // 3. `--unrel depends_on=2026-12-02-spec:T-1` removes the tokenized relation and emits NO
        //    unmatched note.
        let tok_unrel = t
            .call(
                &author,
                &["edit", &key, "--unrel", "depends_on=2026-12-02-spec:T-1"],
                "",
            )
            .await;
        assert_eq!(tok_unrel.code, 0, "{tok_unrel:?}");
        assert!(
            !tok_unrel.stdout.contains("matched no relation"),
            "valid --unrel with :TOKEN must not emit unmatched note: {tok_unrel:?}"
        );
        assert!(!std::fs::read_to_string(&path)
            .unwrap()
            .contains("2026-12-02-spec:T-1"));

        // 4. Re-add `**Blocks:** [[2026-12-03-other]]`, then replace body with `--text body -`
        //    combined with `--unanchor src/kept.rs` (from old body):
        //    - note reports dropped `rel blocks=2026-12-03-other` (NEVER `depends_on=...`),
        //    - NO false "matched no anchor" note for `src/kept.rs`,
        //    - `src/kept.rs` is NOT listed as accidentally dropped since `--unanchor` removed it.
        let readded = t
            .call(
                &author,
                &["edit", &key, "--rel", "blocks=2026-12-03-other"],
                "",
            )
            .await;
        assert_eq!(readded.code, 0, "{readded:?}");
        let replaced = t
            .call(
                &author,
                &[
                    "edit",
                    &key,
                    "--unanchor",
                    "src/kept.rs",
                    "--text",
                    "body",
                    "-",
                ],
                "Fresh body without old links.\n",
            )
            .await;
        assert_eq!(replaced.code, 0, "{replaced:?}");
        assert!(
            replaced.stdout.contains(
                "note: `--text body` replaced the body and dropped previous links: rel blocks=2026-12-03-other"
            ),
            "dropped inverse relation must name `blocks=...`, not `depends_on=...`: {replaced:?}"
        );
        assert!(
            !replaced.stdout.contains("depends_on=2026-12-03-other"),
            "{replaced:?}"
        );
        assert!(
            !replaced.stdout.contains("matched no anchor"),
            "--unanchor for an anchor present in the old body must not emit unmatched note: {replaced:?}"
        );
        assert!(
            !replaced.stdout.contains("anchor `src/kept.rs`"),
            "explicitly unanchored link must not be listed as dropped: {replaced:?}"
        );
    }

    // mutation: list a scratch box with the hint `codescout box scratch check`, which is no verb.
    #[tokio::test]
    async fn list_names_a_file_that_does_not_parse_without_a_check_verb() {
        let t = T::new();
        t.add("s-1", "Good").await;
        std::fs::write(
            t.dir("s-1")
                .join(COLLECTION_DIR)
                .join("2026-11-29-broken.md"),
            "no frontmatter here\n",
        )
        .unwrap();
        let out = t.call(&session("s-1"), &["list"], "").await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(!out.stdout.contains("scratch check"), "{out:?}");
        let broken = t
            .dir("s-1")
            .join(COLLECTION_DIR)
            .join("2026-11-29-broken.md");
        assert!(
            out.stdout.contains(&format!(
                "1 files do not parse: {}; fix or remove them\n",
                broken.display()
            )),
            "{out:?}"
        );
    }

    /// Every entry file of the scratch box of `id` with its text: what a write could change.
    fn scratch_state(t: &T, id: &str) -> String {
        let dir = t.dir(id).join(COLLECTION_DIR);
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .collect();
        files.sort();
        files
            .iter()
            .map(|f| format!("{}\n{}", f.display(), std::fs::read_to_string(f).unwrap()))
            .collect()
    }

    impl T {
        /// `codescout box scratch <words>` as `run` takes it: `moved` (the verb-slot rules that
        /// need no session), the entry key of the session's box ([`entry_key_as_show_in`]), the
        /// run and the note `run` adds; with the input of the usage row `run` writes for it.
        async fn run(&self, session: &Session, words: &[&str], stdin: &str) -> (Outcome, Value) {
            let root = self.checkout.path();
            let args = BoxArgs {
                key: Some(SCRATCH.to_string()),
                verb: words.first().map(|w| w.to_string()),
                args: words.iter().skip(1).map(|w| w.to_string()).collect(),
                project: Some(root.to_path_buf()),
                json: false,
                help: false,
                root_form: false,
            };
            let (args, reading) = super::super::moved(args, root);
            let dir_of = |id: &str| resident::scratch_dir_under(root, self.resident.path(), id);
            let (args, reading) = match reading {
                None => entry_key_as_show_in(args, session, &dir_of),
                read => (args, read),
            };
            let (words, json) = words_of(&args);
            let rec = Recorder::none();
            let dir_in =
                |root: &Path, id: &str| resident::scratch_dir_under(root, self.resident.path(), id);
            let place = Place {
                root,
                cwd: root,
                dir_in: &dir_in,
                rec: &rec,
                today: today(),
            };
            let out = run_in(
                &words,
                args.help,
                json,
                session,
                &mut stdin.as_bytes(),
                &place,
            )
            .await;
            let row = super::super::usage_input(&args).expect("a usage row");
            let json = super::super::wants_json(&args);
            (super::super::with_reading(out, reading, json), row)
        }
    }

    /// The refusal `run` gives a word that is no verb of a scratch box, for `verb`.
    async fn no_scratch_verb(t: &T, s: &Session, verb: &str, rest: &[&str]) -> String {
        let words: Vec<&str> = std::iter::once("zzzq")
            .chain(rest.iter().copied())
            .collect();
        let (out, _) = t.run(s, &words, "").await;
        assert_eq!(out.code, 2, "{out:?}");
        out.stdout.replace("zzzq", verb)
    }

    /// A call left as it came: the refusal of a verb the box lacks, no note, nothing written in the
    /// box of `id`, and a row that names the word as typed.
    async fn scratch_left_alone(t: &T, s: &Session, id: &str, words: &[&str]) {
        let want = no_scratch_verb(t, s, words[0], &words[1..]).await;
        let before = scratch_state(t, id);
        let (out, row) = t.run(s, words, "").await;
        assert_eq!(out.code, 2, "{words:?}: {out:?}");
        assert_eq!(out.stdout, want, "{words:?}");
        assert!(out.stdout.contains(&format!("`{}`", words[0])), "{out:?}");
        assert!(!out.stdout.contains("note: "), "{out:?}");
        assert_eq!(scratch_state(t, id), before, "{words:?}: nothing written");
        assert_eq!(row["verb"], words[0], "{row}");
    }

    // mutation: `done` is not read as `close`, the status is not put after the entry, a closed or
    // missing entry is checked in the verb slot and not by `close`, the row keeps `done`, more
    // words after the entry are read, or the note is not added.
    #[tokio::test]
    async fn scratch_done_as_the_verb_closes_the_entry() {
        let t = T::new();
        let s = session("s-v");
        let a = t.add("s-v", "First").await;
        let b = t.add("s-v", "Second").await;
        let c = t.add("s-v", "Third").await;
        let d = t.add("s-v", "Fourth").await;
        let e = t.add("s-v", "Fifth").await;

        let (out, row) = t.run(&s, &["done", &a], "").await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout,
            format!("{a} done\nnote: read `done` as `close {a} done`\n")
        );
        assert_eq!(row["verb"], "close", "{row}");
        assert_eq!(row["args"], json!([a, "done"]), "{row}");
        assert_eq!(status_of(&t, "s-v", &a), "done");

        let (out, row) = t.run(&s, &["dropped", &b, "--json"], "").await;
        assert_eq!(out.code, 0, "{out:?}");
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(
            v,
            json!({"done": true, "key": b, "status": "dropped",
                   "notes": [format!("read `dropped` as `close {b} dropped`")]})
        );
        assert_eq!(row["verb"], "close", "{row}");
        assert_eq!(row["args"], json!([b, "dropped"]), "{row}");
        assert_eq!(status_of(&t, "s-v", &b), "dropped");

        let (out, row) = t
            .run(&s, &["done", &c, "--text", "reason", "-"], "shipped\n")
            .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            std::fs::read_to_string(t.entry_path("s-v", &c))
                .unwrap()
                .contains("shipped"),
            "the reason is written"
        );
        assert_eq!(
            row["args"],
            json!([c, "done", "--text", "reason", "-"]),
            "{row}"
        );

        // `close` refuses a closed entry and a missing one as it always does; nothing is written.
        for key in [a.as_str(), "2026-11-29-nowhere"] {
            let before = scratch_state(&t, "s-v");
            let (refused, _) = t.run(&s, &["close", key, "done"], "").await;
            assert_eq!(refused.code, 2, "{refused:?}");
            let (out, row) = t.run(&s, &["done", key], "").await;
            assert_eq!(out.code, 2, "{out:?}");
            assert_eq!(
                out.stdout,
                format!(
                    "{}note: read `done` as `close {key} done`\n",
                    refused.stdout
                )
            );
            assert_eq!(row["verb"], "close", "{row}");
            assert_eq!(scratch_state(&t, "s-v"), before, "{key}: nothing written");
        }
        // No entry where the entry belongs, or more words after it: the call stays the refusal of
        // a verb the box lacks. `close` would read a part of a key as that entry and drop the rest.
        // Scratch `close` reads words after the status as the reason, too.
        let part = &d[..d.len() - 2];
        for words in [
            &["done"][..],
            &["done", "--text", "reason", "-", "x"],
            &["done", part, "more", "words"],
            &["done", &d, "more"],
            &["done", "fourth", "--reason", "the", "parser"],
            &["done", part, "--json", "more", "words"],
            &["done", part, "--text", "reason", "-", "extra"],
            &["done", &d, r#"{"reason":"why"}"#],
        ] {
            scratch_left_alone(&t, &s, "s-v", words).await;
        }
        assert_eq!(status_of(&t, "s-v", &d), "open");

        // `--session <id>` after the entry is the box's own flag, taken out wherever it stands.
        let (out, row) = t.run(&s, &["done", &e, "--session", "s-v"], "").await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout
                .ends_with(&format!("note: read `done` as `close {e} done`\n")),
            "{out:?}"
        );
        assert_eq!(row["args"], json!([e, "done", "--session", "s-v"]), "{row}");
        assert_eq!(status_of(&t, "s-v", &e), "done");
    }

    // The scratch `close` reads `--text -` and a lone text as its reason in one way, so `done`
    // reads them too; a lone field name stays the refusal of `close`, and nothing is written.
    // mutation: `one_form` takes only `--text <field> <source>` on a scratch box.
    #[tokio::test]
    async fn scratch_done_with_a_one_argument_text_closes_with_its_reason() {
        let t = T::new();
        let s = session("s-w");
        let a = t.add("s-w", "First").await;
        let b = t.add("s-w", "Second").await;
        let c = t.add("s-w", "Third").await;

        let (out, row) = t.run(&s, &["done", &a, "--text", "-"], "shipped\n").await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout,
            format!(
                "{a} done\nnote: read `--text -` as `--text reason -`\nnote: read `done` as `close {a} done`\n"
            )
        );
        assert_eq!(row["verb"], "close", "{row}");
        assert_eq!(status_of(&t, "s-w", &a), "done");
        let text = std::fs::read_to_string(t.entry_path("s-w", &a)).unwrap();
        assert!(text.contains("shipped"), "{text}");

        let (out, _) = t
            .run(&s, &["done", &b, "--text", "shipped", "--json"], "")
            .await;
        assert_eq!(out.code, 0, "{out:?}");
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(
            v,
            json!({"done": true, "key": b, "status": "done", "notes": [
                "read `--text <text>` as the reason; next time `--text reason -`",
                format!("read `done` as `close {b} done`"),
            ]})
        );
        assert_eq!(status_of(&t, "s-w", &b), "done");
        let text = std::fs::read_to_string(t.entry_path("s-w", &b)).unwrap();
        assert!(text.contains("shipped"), "{text}");

        let before = scratch_state(&t, "s-w");
        let (refused, _) = t
            .run(&s, &["close", &c, "done", "--text", "body"], "")
            .await;
        assert_eq!(refused.code, 2, "{refused:?}");
        assert_eq!(
            refused.stdout,
            "NOT DONE — `--text body` has no source; give `--text reason -` and the text on stdin\n"
        );
        let (out, row) = t.run(&s, &["done", &c, "--text", "body"], "").await;
        assert_eq!(out.code, 2, "{out:?}");
        assert_eq!(
            out.stdout,
            format!("{}note: read `done` as `close {c} done`\n", refused.stdout)
        );
        assert_eq!(row["verb"], "close", "{row}");
        assert_eq!(scratch_state(&t, "s-w"), before, "nothing written");
        assert_eq!(status_of(&t, "s-w", &c), "open");
    }

    // mutation: a part of a key is taken for the key, a closed entry is left out, a read word or a
    // readme word is not read, the row keeps the typed word, or the `--json` notes are not added.
    #[tokio::test]
    async fn scratch_entry_key_as_the_verb_shows_it() {
        let t = T::new();
        let s = session("s-k");
        let a = t.add("s-k", "First").await;
        let b = t.add("s-k", "Second").await;
        let (closed, _) = t.run(&s, &["close", &b, "done"], "").await;
        assert_eq!(closed.code, 0, "{closed:?}");

        // A live entry and a closed one; a read word with its entry; a readme word, read as the
        // box's own view, `list`.
        let mut cases: Vec<(String, Vec<String>, String, Vec<String>)> = vec![
            (
                a.clone(),
                vec![],
                format!("read `{a}` as `show {a}`"),
                vec!["show".into(), a.clone()],
            ),
            (
                b.clone(),
                vec![],
                format!("read `{b}` as `show {b}`"),
                vec!["show".into(), b.clone()],
            ),
        ];
        for word in READ_WORDS {
            cases.push((
                word.to_string(),
                vec![a.clone()],
                format!("read `{word}` as `show`"),
                vec!["show".into(), a.clone()],
            ));
        }
        for word in README_WORDS {
            cases.push((
                word.to_string(),
                vec![],
                format!("read `{word}` as `codescout box scratch`"),
                vec!["list".into()],
            ));
        }
        for (verb, rest, said, core) in &cases {
            let typed: Vec<&str> = std::iter::once(verb.as_str())
                .chain(rest.iter().map(String::as_str))
                .collect();
            let core: Vec<&str> = core.iter().map(String::as_str).collect();
            let (want, _) = t.run(&s, &core, "").await;
            assert_eq!(want.code, 0, "{want:?}");
            let (out, row) = t.run(&s, &typed, "").await;
            assert_eq!(out.code, 0, "{verb}: {out:?}");
            assert_eq!(
                out.stdout,
                format!("{}note: {said}\n", want.stdout),
                "{verb}"
            );
            assert_eq!(row["verb"], core[0], "{row}");
            assert_eq!(row["args"], json!(core[1..]), "{row}");

            let with_json = |words: &[&str]| -> Vec<String> {
                words
                    .iter()
                    .map(|w| w.to_string())
                    .chain(["--json".to_string()])
                    .collect()
            };
            let core_json = with_json(&core);
            let core_json: Vec<&str> = core_json.iter().map(String::as_str).collect();
            let typed_json = with_json(&typed);
            let typed_json: Vec<&str> = typed_json.iter().map(String::as_str).collect();
            let (want, _) = t.run(&s, &core_json, "").await;
            let (out, _) = t.run(&s, &typed_json, "").await;
            assert_eq!(out.code, 0, "{verb}: {out:?}");
            let mut want: Value = serde_json::from_str(&want.stdout).unwrap();
            assert!(want.get("notes").is_none(), "{want}");
            want["notes"] = json!([said]);
            assert_eq!(serde_json::from_str::<Value>(&out.stdout).unwrap(), want);
        }

        // A part of a key, a read word with no entry: the refusal of a verb the box lacks.
        let part = &a[..a.len() - 2];
        for words in [&[part][..], &["read"], &["view", "--full"]] {
            scratch_left_alone(&t, &s, "s-k", words).await;
        }
    }

    #[tokio::test]
    async fn scratch_plan_anchors_and_relations_persist_sync_overlay_and_clear_on_close() {
        use crate::librarian::kg::overlay::{
            query_peer_activity_readonly, OverlayContext, OverlayLiveness, PeerActivityQuery,
        };
        use std::collections::BTreeSet;
        use std::sync::Arc;

        let t = T::new();
        let author = session("s-plan-author");
        let added = t
            .call(
                &author,
                &[
                    "add",
                    "--kind",
                    "plan",
                    "--title",
                    "Implement auth overlay",
                    "--anchor",
                    "src/uncommitted_future.rs#verify",
                    "--anchor",
                    "src/db.rs",
                    "--rel",
                    "waits_on=2026-12-01-adr-auth",
                    "--implements",
                    "2026-12-02-spec-kg",
                    "--text",
                    "body",
                    "-",
                ],
                "Goal: wire overlay\nDone when: tests green",
            )
            .await;
        assert_eq!(added.code, 0, "{added:?}");
        assert!(
            added
                .stdout
                .contains("note: understood `waits_on` as `depends_on`"),
            "{added:?}"
        );
        let plan_key = added.stdout.lines().next().unwrap().to_owned();

        // `show --json` and `list --full --json` expose `anchors` and relation lines in `body`.
        let shown: Value =
            serde_json::from_str(&t.call_json(&author, &["show", &plan_key]).await.stdout).unwrap();
        assert_eq!(
            shown["anchors"],
            json!(["src/uncommitted_future.rs#verify", "src/db.rs"]),
            "{shown}"
        );
        let shown_body = shown["body"].as_str().unwrap();
        assert!(shown_body.contains("**Depends on:** [[2026-12-01-adr-auth]]"));
        assert!(shown_body.contains("**Implements:** [[2026-12-02-spec-kg]]"));

        let listed: Value =
            serde_json::from_str(&t.call_json(&author, &["list", "--full"]).await.stdout).unwrap();
        assert_eq!(
            listed["entries"][0]["anchors"],
            json!(["src/uncommitted_future.rs#verify", "src/db.rs"]),
            "{listed}"
        );

        // Peer session sees the open plan in `overlay.db` immediately!
        let peer_ctx = OverlayContext::new(
            Some(t.resident.path().to_path_buf()),
            Some("s-peer-observer".to_owned()),
            Arc::new(|_| OverlayLiveness::Live),
            Utc::now().timestamp(),
        );
        let hits = query_peer_activity_readonly(
            t.checkout.path(),
            &PeerActivityQuery {
                self_key: "2026-12-02-spec-kg",
                anchors: &["src/uncommitted_future.rs#verify".to_owned()],
                rel_targets: &BTreeSet::new(),
            },
            &peer_ctx,
        );
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(hits[0].kind, "plan");
        assert_eq!(hits[0].key.as_deref(), Some(plan_key.as_str()));

        // `scratch edit` updates `--unanchor`, `--anchor`, `--unrel`, and `--rel`, syncing `overlay_plan`.
        let edited = t
            .call(
                &author,
                &[
                    "edit",
                    &plan_key,
                    "--unanchor",
                    "src/db.rs",
                    "--anchor",
                    "src/new_target.rs#run",
                    "--unrel",
                    "depends_on=2026-12-01-adr-auth",
                    "--rel",
                    "blocks=2026-12-03-follow-up",
                ],
                "",
            )
            .await;
        assert_eq!(edited.code, 0, "{edited:?}");

        let hits_after_edit = query_peer_activity_readonly(
            t.checkout.path(),
            &PeerActivityQuery {
                self_key: "other",
                anchors: &["src/new_target.rs#run".to_owned()],
                rel_targets: &BTreeSet::new(),
            },
            &peer_ctx,
        );
        assert_eq!(hits_after_edit.len(), 1, "{hits_after_edit:?}");
        let old_anchor_hits = query_peer_activity_readonly(
            t.checkout.path(),
            &PeerActivityQuery {
                self_key: "other",
                anchors: &["src/db.rs".to_owned()],
                rel_targets: &BTreeSet::new(),
            },
            &peer_ctx,
        );
        assert!(old_anchor_hits.is_empty(), "{old_anchor_hits:?}");

        // `handoff` leaves open `plan` entries in `author`'s box and keeps `overlay_plan` intact!
        let handed = t
            .call(&author, &["handoff", "--to", "s-handoff-dest"], "")
            .await;
        assert_eq!(handed.code, 0, "{handed:?}");
        assert_eq!(
            query_peer_activity_readonly(
                t.checkout.path(),
                &PeerActivityQuery {
                    self_key: "other",
                    anchors: &["src/new_target.rs#run".to_owned()],
                    rel_targets: &BTreeSet::new(),
                },
                &peer_ctx,
            )
            .len(),
            1
        );

        // `scratch close` deletes the plan from `overlay_plan` immediately!
        let closed = t.call(&author, &["close", &plan_key, "done"], "").await;
        assert_eq!(closed.code, 0, "{closed:?}");
        assert!(query_peer_activity_readonly(
            t.checkout.path(),
            &PeerActivityQuery {
                self_key: "other",
                anchors: &["src/new_target.rs#run".to_owned()],
                rel_targets: &BTreeSet::new(),
            },
            &peer_ctx,
        )
        .is_empty());
    }
}

#[cfg(test)]
mod expiry_tests {
    use super::*;
    use crate::cli::boxes::tests::Repo;

    const DAY: u64 = 86_400;

    /// A checkout, a resident root outside it, and the moment the sweep runs.
    struct E {
        checkout: Repo,
        resident: tempfile::TempDir,
        now: SystemTime,
    }

    fn dead(_: &str) -> Liveness {
        Liveness::Dead
    }

    impl E {
        fn new() -> E {
            E {
                checkout: Repo::new(),
                resident: tempfile::tempdir().unwrap(),
                now: SystemTime::now(),
            }
        }

        fn boxes(&self) -> PathBuf {
            resident::scratch_boxes_dir_under(self.checkout.path(), self.resident.path()).unwrap()
        }

        fn dir(&self, id: &str) -> PathBuf {
            self.boxes().join(id)
        }

        async fn call(&self, id: &str, words: &[&str]) -> Outcome {
            let words: Vec<String> = words.iter().map(|w| w.to_string()).collect();
            let dir_in =
                |root: &Path, id: &str| resident::scratch_dir_under(root, self.resident.path(), id);
            let rec = Recorder::none();
            let place = Place {
                root: self.checkout.path(),
                cwd: self.checkout.path(),
                dir_in: &dir_in,
                rec: &rec,
                today: Utc::now().date_naive(),
            };
            let session = Session::new(Some(id.to_string()), None);
            run_in(&words, false, false, &session, &mut "".as_bytes(), &place).await
        }

        /// An entry titled `title` in the box of `id`; its key.
        async fn add(&self, id: &str, title: &str) -> String {
            let out = self.call(id, &["add", "--title", title]).await;
            assert_eq!(out.code, 0, "{out:?}");
            out.stdout.lines().next().unwrap().to_string()
        }

        /// An entry of `kind` titled `title` in the box of `id`; its key.
        async fn add_kind(&self, id: &str, kind: &str, title: &str) -> String {
            let out = self
                .call(id, &["add", "--kind", kind, "--title", title])
                .await;
            assert_eq!(out.code, 0, "{out:?}");
            out.stdout.lines().next().unwrap().to_string()
        }

        async fn close(&self, id: &str, key: &str) {
            let out = self.call(id, &["close", key, "done"]).await;
            assert_eq!(out.code, 0, "{out:?}");
        }

        /// Every file of the box of `id` last changed `secs` before [`E::now`].
        fn age(&self, id: &str, secs: u64) {
            set_mtimes(&self.dir(id), self.now - Duration::from_secs(secs));
        }

        fn sweep(
            &self,
            own: Option<&str>,
            liveness: &dyn Fn(&str) -> Liveness,
        ) -> Vec<ScratchLine> {
            report_and_expire(&self.boxes(), own, liveness, self.now)
        }

        fn date_in(&self, secs_ahead: i64) -> NaiveDate {
            let at = if secs_ahead >= 0 {
                self.now + Duration::from_secs(secs_ahead as u64)
            } else {
                self.now - Duration::from_secs((-secs_ahead) as u64)
            };
            DateTime::<Utc>::from(at).date_naive()
        }
    }

    pub(super) fn set_mtimes(dir: &Path, at: SystemTime) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                set_mtimes(&path, at);
            } else {
                std::fs::File::options()
                    .write(true)
                    .open(&path)
                    .unwrap()
                    .set_modified(at)
                    .unwrap();
            }
        }
    }

    // mutation: drop the live check, or count `Live` as not live.
    #[tokio::test]
    async fn a_live_sessions_box_is_never_touched() {
        let e = E::new();
        e.add("s-1", "Open").await;
        e.age("s-1", 30 * DAY);
        let lines = e.sweep(None, &|_: &str| Liveness::Live { pid: 7 });
        assert!(lines.is_empty(), "{lines:?}");
        assert!(e.dir("s-1").is_dir());
    }

    // mutation: drop the `own` skip.
    #[tokio::test]
    async fn the_callers_own_box_is_never_listed_or_removed() {
        let e = E::new();
        e.add("s-1", "Open").await;
        e.age("s-1", 30 * DAY);
        let lines = e.sweep(Some("s-1"), &dead);
        assert!(lines.is_empty(), "{lines:?}");
        assert!(e.dir("s-1").is_dir());
        assert!(!e.boxes().join(EXPIRED_LOG).exists());
    }

    // mutation: ask the liveness of another id than the box's own (the caller's, or the first box's): a
    // live session's box would expire, or a dead one's be kept.
    #[tokio::test]
    async fn the_liveness_asked_is_that_of_the_boxs_own_session() {
        let e = E::new();
        e.add("s-1", "Live open").await;
        e.add("s-2", "Dead open").await;
        e.add("s-3", "The callers own").await;
        for id in ["s-1", "s-2", "s-3"] {
            e.age(id, 30 * DAY);
        }
        let liveness = |id: &str| match id {
            "s-1" => Liveness::Live { pid: 7 },
            "s-2" => Liveness::Dead,
            other => panic!("liveness asked of {other:?}, which no box of the sweep belongs to"),
        };
        let lines = e.sweep(Some("s-3"), &liveness);
        assert_eq!(
            lines,
            [ScratchLine {
                session: "s-2".into(),
                open: 1,
                action: ScratchAction::Expired { dropped: 1 },
            }]
        );
        assert!(e.dir("s-1").is_dir(), "the live session's box is kept");
        assert!(!e.dir("s-2").exists(), "the dead session's box expires");
        assert!(e.dir("s-3").is_dir(), "the caller's own box is kept");
    }

    // mutation: expire at 13 days, or compute the expiry from the readme alone.
    #[tokio::test]
    async fn a_dead_box_with_open_entries_13_days_old_is_listed_with_its_expiry() {
        let e = E::new();
        e.add("s-1", "One").await;
        e.add("s-1", "Two").await;
        e.age("s-1", 13 * DAY);
        let lines = e.sweep(None, &dead);
        assert_eq!(
            lines,
            [ScratchLine {
                session: "s-1".into(),
                open: 2,
                action: ScratchAction::Listed {
                    expires: e.date_in(DAY as i64)
                },
            }]
        );
        assert!(e.dir("s-1").is_dir());
    }

    // mutation: compare with `>` instead of `>=` (exactly 14 days must expire), or write no log line.
    #[tokio::test]
    async fn a_dead_box_with_open_entries_14_days_old_expires_and_logs_each_entry() {
        let e = E::new();
        let one = e.add("s-1", "One").await;
        let two = e.add("s-1", "Two").await;
        e.age("s-1", 14 * DAY);
        let lines = e.sweep(None, &dead);
        assert_eq!(
            lines,
            [ScratchLine {
                session: "s-1".into(),
                open: 2,
                action: ScratchAction::Expired { dropped: 2 },
            }]
        );
        assert!(!e.dir("s-1").exists(), "the folder is gone");
        let log = std::fs::read_to_string(e.boxes().join(EXPIRED_LOG)).unwrap();
        let mut got: Vec<&str> = log.lines().collect();
        got.sort_unstable();
        let today = e.date_in(0);
        let mut want = vec![
            format!("{today}\ts-1\t{one}\tnote\tOne"),
            format!("{today}\ts-1\t{two}\tnote\tTwo"),
        ];
        want.sort_unstable();
        assert_eq!(got, want);
        assert!(log.ends_with('\n'));
    }

    // mutation: count `Unknown` as live.
    #[tokio::test]
    async fn an_unknown_liveness_counts_as_not_live() {
        let e = E::new();
        e.add("s-1", "One").await;
        e.age("s-1", 14 * DAY);
        let lines = e.sweep(None, &|_: &str| Liveness::Unknown);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(lines[0].action, ScratchAction::Expired { dropped: 1 });
        assert!(!e.dir("s-1").exists());
    }

    // mutation: drop the one-hour guard; the terminal box would be removed.
    #[tokio::test]
    async fn a_box_changed_in_the_last_hour_is_kept() {
        let e = E::new();
        let key = e.add("s-1", "Done").await;
        e.close("s-1", &key).await;
        e.age("s-1", 3_599);
        e.add("s-2", "Open").await;
        e.age("s-2", 60);
        let mut lines = e.sweep(None, &dead);
        lines.sort_by(|a, b| a.session.cmp(&b.session));
        assert_eq!(
            lines,
            [ScratchLine {
                session: "s-2".into(),
                open: 1,
                action: ScratchAction::Listed {
                    expires: e.date_in((14 * DAY - 60) as i64)
                },
            }]
        );
        assert!(
            e.dir("s-1").is_dir(),
            "a terminal box changed 59 minutes ago"
        );
        assert!(e.dir("s-2").is_dir());
    }

    // mutation: take the age of one file (the readme) instead of the newest file of the box.
    #[tokio::test]
    async fn the_newest_file_anywhere_in_the_box_sets_its_age() {
        let e = E::new();
        e.add("s-1", "Old").await;
        let fresh = e.add("s-1", "Fresh").await;
        e.age("s-1", 30 * DAY);
        let entry = e
            .dir("s-1")
            .join(COLLECTION_DIR)
            .join(format!("{fresh}.md"));
        std::fs::File::options()
            .write(true)
            .open(&entry)
            .unwrap()
            .set_modified(e.now - Duration::from_secs(2 * DAY))
            .unwrap();
        let lines = e.sweep(None, &dead);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(
            lines[0].action,
            ScratchAction::Listed {
                expires: e.date_in((12 * DAY) as i64)
            }
        );
        assert!(e.dir("s-1").is_dir());
    }

    // mutation: remove a terminal box before TTL, or keep it past TTL, or keep an empty box.
    #[tokio::test]
    async fn a_dead_box_with_only_terminal_entries_is_kept_until_ttl_then_removed() {
        let e = E::new();
        let key = e.add("s-1", "Done").await;
        e.close("s-1", &key).await;
        e.age("s-1", 2 * 3_600);
        // Before 14 days: kept silently so closed entries and reasons stay auditable.
        assert_eq!(e.sweep(None, &dead), Vec::new());
        assert!(e.dir("s-1").is_dir());
        assert!(!e.boxes().join(EXPIRED_LOG).exists());

        // At 14 days: removed cleanly, still nothing written to expired.log.
        e.age("s-1", SCRATCH_TTL_DAYS * DAY);
        let lines = e.sweep(None, &dead);
        assert_eq!(
            lines,
            [ScratchLine {
                session: "s-1".into(),
                open: 0,
                action: ScratchAction::RemovedTerminal,
            }]
        );
        assert!(!e.dir("s-1").exists());
        assert!(
            !e.boxes().join(EXPIRED_LOG).exists(),
            "a terminal box drops nothing"
        );
    }

    #[tokio::test]
    async fn an_empty_dead_box_is_removed_after_the_fresh_guard() {
        let e = E::new();
        // Create and remove the entry so the box exists with zero entries.
        let dir = e.dir("s-empty").join(COLLECTION_DIR);
        std::fs::create_dir_all(&dir).unwrap();
        let readme = "---\ntitle: s-empty\nlifetime: scratch\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\n";
        std::fs::write(dir.join("readme.md"), readme).unwrap();
        e.age("s-empty", 2 * 3_600);
        let lines = e.sweep(None, &dead);
        assert_eq!(
            lines,
            [ScratchLine {
                session: "s-empty".into(),
                open: 0,
                action: ScratchAction::RemovedTerminal,
            }]
        );
        assert!(!e.dir("s-empty").exists());
    }

    // mutation: remove a dead session's plan-only box before its 14 days, or list it.
    #[tokio::test]
    async fn a_dead_sessions_plan_only_box_stays_until_14_days_and_has_no_line() {
        let e = E::new();
        e.add_kind("s-1", "plan", "P").await;
        for age in [2 * 3_600, 14 * DAY - 1] {
            e.age("s-1", age);
            let lines = e.sweep(None, &dead);
            assert!(lines.is_empty(), "{age}: {lines:?}");
            assert!(e.dir("s-1").is_dir(), "{age}");
        }
    }

    // mutation: count a plan in `open`, or drop a box with a plan and another open entry.
    #[tokio::test]
    async fn a_plan_does_not_count_next_to_another_open_entry() {
        let e = E::new();
        e.add_kind("s-1", "plan", "P").await;
        e.add_kind("s-1", "todo", "T").await;
        e.age("s-1", 2 * 3_600);
        let lines = e.sweep(None, &dead);
        assert_eq!(
            lines,
            [ScratchLine {
                session: "s-1".into(),
                open: 1,
                action: ScratchAction::Listed {
                    expires: e.date_in((14 * DAY - 2 * 3_600) as i64)
                },
            }]
        );
        assert!(e.dir("s-1").is_dir());
    }

    // mutation: leave the plan out of `expired.log`, or count it in `open`.
    #[tokio::test]
    async fn expiry_names_a_plan_with_the_other_open_entries() {
        let e = E::new();
        let plan = e.add_kind("s-1", "plan", "P").await;
        let todo = e.add_kind("s-1", "todo", "T").await;
        e.age("s-1", 15 * DAY);
        let lines = e.sweep(None, &dead);
        assert_eq!(
            lines,
            [ScratchLine {
                session: "s-1".into(),
                open: 1,
                action: ScratchAction::Expired { dropped: 2 },
            }]
        );
        assert!(!e.dir("s-1").exists());
        let log = std::fs::read_to_string(e.boxes().join(EXPIRED_LOG)).unwrap();
        let mut got: Vec<&str> = log.lines().collect();
        got.sort_unstable();
        let today = e.date_in(0);
        let mut want = vec![
            format!("{today}\ts-1\t{plan}\tplan\tP"),
            format!("{today}\ts-1\t{todo}\ttodo\tT"),
        ];
        want.sort_unstable();
        assert_eq!(got, want);
    }

    // mutation: remove a plan-only box of a session whose liveness is unknown (a Codex thread)
    // before its 14 days, or list it.
    #[tokio::test]
    async fn an_unknown_sessions_plan_only_box_stays_and_has_no_line() {
        let e = E::new();
        e.add_kind("s-1", "plan", "P").await;
        for age in [2 * 3_600, 14 * DAY - 1] {
            e.age("s-1", age);
            let lines = e.sweep(None, &|_: &str| Liveness::Unknown);
            assert!(lines.is_empty(), "{age}: {lines:?}");
            assert!(e.dir("s-1").is_dir(), "{age}");
        }
    }

    // mutation: keep an unknown session's plan-only box past 14 days, or write expired.log for it.
    #[tokio::test]
    async fn an_unknown_sessions_plan_only_box_15_days_old_is_removed_silently() {
        let e = E::new();
        e.add_kind("s-1", "plan", "P").await;
        e.age("s-1", 15 * DAY);
        let lines = e.sweep(None, &|_: &str| Liveness::Unknown);
        assert_eq!(
            lines,
            [ScratchLine {
                session: "s-1".into(),
                open: 0,
                action: ScratchAction::RemovedPlansOnly,
            }]
        );
        assert!(!e.dir("s-1").exists());
        assert!(!e.boxes().join(EXPIRED_LOG).exists());
    }

    // mutation: route a dead session's old plan-only box to the expiry log.
    #[tokio::test]
    async fn a_dead_sessions_plan_only_box_14_days_old_is_removed_silently() {
        let e = E::new();
        e.add_kind("s-1", "plan", "P").await;
        e.age("s-1", 14 * DAY);
        let lines = e.sweep(None, &dead);
        assert_eq!(
            lines,
            [ScratchLine {
                session: "s-1".into(),
                open: 0,
                action: ScratchAction::RemovedPlansOnly,
            }]
        );
        assert!(!e.dir("s-1").exists());
        assert!(!e.boxes().join(EXPIRED_LOG).exists());
    }

    // mutation: run the plan-only removal before the one-hour guard.
    #[tokio::test]
    async fn a_fresh_plan_only_box_is_left_alone() {
        let e = E::new();
        e.add_kind("s-1", "plan", "P").await;
        e.age("s-1", 600);
        let lines = e.sweep(None, &dead);
        assert!(lines.is_empty(), "{lines:?}");
        assert!(e.dir("s-1").is_dir());
    }

    // mutation: print a line for a removed plan-only box.
    #[tokio::test]
    async fn thirty_plan_only_boxes_print_no_line() {
        let e = E::new();
        for n in 1..=30 {
            let id = format!("s-{n:02}");
            e.add_kind(&id, "plan", "P").await;
            e.age(&id, 15 * DAY);
        }
        let lines = e.sweep(None, &dead);
        assert_eq!(lines.len(), 30, "{lines:?}");
        assert_eq!(scratch_text(&lines), "");
        for n in 1..=30 {
            assert!(!e.dir(&format!("s-{n:02}")).exists());
        }
    }

    // mutation: remove the folder when an append fails, or read `expired.log` as a box.
    #[tokio::test]
    async fn a_box_is_kept_when_expired_log_cannot_be_written() {
        let e = E::new();
        e.add("s-1", "One").await;
        e.age("s-1", 20 * DAY);
        std::fs::create_dir(e.boxes().join(EXPIRED_LOG)).unwrap();
        let lines = e.sweep(None, &dead);
        assert_eq!(lines.len(), 1, "expired.log is no box: {lines:?}");
        assert_eq!(lines[0].session, "s-1");
        assert!(
            matches!(&lines[0].action, ScratchAction::KeptCannotLog { why } if !why.is_empty()),
            "{lines:?}"
        );
        assert!(e.dir("s-1").is_dir(), "the folder is kept");
    }

    // mutation: count a box the loader refuses as empty (it would be removed), drop a box with a file
    // that does not parse, or keep such a box before its expiry instead of listing it.
    #[tokio::test]
    async fn a_box_that_cannot_be_read_is_kept_and_says_why() {
        let e = E::new();
        std::fs::create_dir_all(e.dir("s-1")).unwrap();
        std::fs::write(e.dir("s-1").join("stray.txt"), "x\n").unwrap();
        e.age("s-1", 20 * DAY);
        e.add("s-2", "Good").await;
        std::fs::write(
            e.dir("s-2")
                .join(COLLECTION_DIR)
                .join("2026-11-29-broken.md"),
            "no frontmatter here\n",
        )
        .unwrap();
        e.age("s-2", 20 * DAY);
        e.add("s-3", "Young").await;
        std::fs::write(
            e.dir("s-3")
                .join(COLLECTION_DIR)
                .join("2026-11-29-broken.md"),
            "no frontmatter here\n",
        )
        .unwrap();
        e.age("s-3", 2 * DAY);
        let mut lines = e.sweep(None, &dead);
        lines.sort_by(|a, b| a.session.cmp(&b.session));
        assert_eq!(lines.len(), 3, "{lines:?}");
        // Before its expiry a box with a file that does not parse is listed, that file counted open.
        assert_eq!(
            lines.pop().unwrap(),
            ScratchLine {
                session: "s-3".into(),
                open: 2,
                action: ScratchAction::Listed {
                    expires: e.date_in((12 * DAY) as i64)
                },
            }
        );
        for line in &lines {
            assert!(
                matches!(&line.action, ScratchAction::KeptUnreadable { why } if !why.is_empty()),
                "{line:?}"
            );
        }
        assert!(e.dir("s-1").is_dir());
        assert!(e.dir("s-2").is_dir());
        assert!(!e.boxes().join(EXPIRED_LOG).exists(), "nothing was dropped");
    }

    #[test]
    fn a_folder_that_is_no_session_id_is_not_a_box() {
        let e = E::new();
        std::fs::create_dir_all(e.boxes().join(".hidden")).unwrap();
        std::fs::write(e.boxes().join("a-file"), "x\n").unwrap();
        set_mtimes(&e.boxes(), e.now - Duration::from_secs(30 * DAY));
        assert!(e.sweep(None, &dead).is_empty());
        assert!(e.boxes().join(".hidden").is_dir());
    }

    #[test]
    fn a_missing_boxes_folder_reports_nothing() {
        let e = E::new();
        assert!(e.sweep(None, &dead).is_empty());
    }

    #[test]
    fn scratch_text_has_one_line_per_box() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 13).unwrap();
        let line = |session: &str, open, action| ScratchLine {
            session: session.into(),
            open,
            action,
        };
        let text = scratch_text(&[
            line(
                "abcdef0123456789",
                2,
                ScratchAction::Listed { expires: date },
            ),
            line("bbbbbbbb-1", 0, ScratchAction::RemovedTerminal),
            line("cccccccc-2", 3, ScratchAction::Expired { dropped: 3 }),
            line(
                "dddddddd-3",
                1,
                ScratchAction::KeptCannotLog {
                    why: "Is a directory".into(),
                },
            ),
            line(
                "eeeeeeee-4",
                1,
                ScratchAction::KeptUnreadable {
                    why: "no readme".into(),
                },
            ),
            line(
                "ffffffff-5",
                0,
                ScratchAction::KeptCannotRemove {
                    why: "Permission denied".into(),
                },
            ),
        ]);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 6, "{text}");
        // The removed and kept boxes first, then the listed ones.
        assert_eq!(
            lines[5],
            "scratch: abcdef01 2 open, expires 2026-12-13 (codescout box scratch --session abcdef0123456789 list)"
        );
        assert_eq!(
            lines[0],
            "scratch: removed bbbbbbbb (every entry was terminal)"
        );
        assert_eq!(
            lines[1],
            "scratch: removed cccccccc, dropped 3 open entries (named in boxes/expired.log)"
        );
        assert_eq!(
            lines[2],
            "scratch: kept dddddddd: cannot write expired.log (Is a directory)"
        );
        assert!(
            lines[3].starts_with("scratch: kept eeeeeeee: cannot read it (no readme); "),
            "{}",
            lines[3]
        );
        assert!(
            lines[4].starts_with("scratch: kept ffffffff: cannot remove it (Permission denied); "),
            "{}",
            lines[4]
        );
        assert!(text.ends_with('\n'));
        assert_eq!(scratch_text(&[]), "");
    }

    // mutation: show every listed box, show them in the sweep's order instead of the soonest
    // expiry first, or drop an action line with the listed ones.
    #[test]
    fn scratch_text_shows_the_three_soonest_expiries_and_counts_the_rest() {
        let day = |d| NaiveDate::from_ymd_opt(2026, 12, d).unwrap();
        let listed = |session: &str, d| ScratchLine {
            session: session.into(),
            open: 1,
            action: ScratchAction::Listed { expires: day(d) },
        };
        let gone = |session: &str| ScratchLine {
            session: session.into(),
            open: 0,
            action: ScratchAction::RemovedTerminal,
        };
        let text = scratch_text(&[
            listed("a-late", 20),
            gone("g-1"),
            listed("b-soon", 2),
            listed("c-mid", 9),
            listed("d-soonest", 1),
            gone("g-2"),
            listed("e-later", 25),
        ]);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines,
            [
                "scratch: removed g-1 (every entry was terminal)",
                "scratch: removed g-2 (every entry was terminal)",
                "scratch: d-soones 1 open, expires 2026-12-01 (codescout box scratch --session d-soonest list)",
                "scratch: b-soon 1 open, expires 2026-12-02 (codescout box scratch --session b-soon list)",
                "scratch: c-mid 1 open, expires 2026-12-09 (codescout box scratch --session c-mid list)",
                "scratch: 2 more boxes of other sessions with open entries (codescout box --json)",
            ],
            "{text}"
        );
        // Three or fewer: no count line.
        let three = scratch_text(&[listed("a", 3), listed("b", 2), listed("c", 1)]);
        assert_eq!(three.lines().count(), 3, "{three}");
        assert!(!three.contains("more boxes"), "{three}");
    }
}

#[cfg(test)]
mod promote_dead_tests {
    use super::*;
    use crate::cli::boxes::batch;
    use crate::cli::boxes::tests::Repo;

    /// The line of the step for a friction with no target.
    const NO_FRICTION_TARGET: &str = "no target for friction here: codescout box scratch --session <id> promote <entry> --to <box>/<collection>, or set [roles] frictions = \"<box>/<collection>\" in .codescout/box/roles.toml";

    /// Older than [`SCRATCH_FRESH_GUARD_SECS`]: the age every box of these tests has.
    const AGE: Duration = Duration::from_secs(2 * 3600);

    /// The budget of every test that does not test the budget: a loaded machine spends
    /// [`SCRATCH_PROMOTE_BUDGET`] (1500 ms) before the first add ends, and the step then leaves
    /// every entry open with `time budget spent`. The budget is tested by
    /// `a_spent_budget_leaves_the_entries_open`, which passes its own.
    // cap-class: NOT_A_CAP — a time bound that only lets a test step finish; no listing or result is shortened
    const TEST_BUDGET: Duration = Duration::from_secs(120);

    /// The `severity` field of the real `quality/frictions`: a required enum.
    const SEVERITY: &str =
        "fields:\n  severity:\n    type: enum\n    values: [low, med, high]\n    required: true\n";

    fn dead(_: &str) -> Liveness {
        Liveness::Dead
    }

    /// A checkout, a resident root outside it, and the moment the root view runs.
    struct P {
        checkout: Repo,
        resident: tempfile::TempDir,
        now: SystemTime,
    }

    impl P {
        fn new() -> P {
            P {
                checkout: Repo::new(),
                resident: tempfile::tempdir().unwrap(),
                now: SystemTime::now(),
            }
        }

        fn boxes(&self) -> PathBuf {
            resident::scratch_boxes_dir_under(self.checkout.path(), self.resident.path()).unwrap()
        }

        /// A ledger collection at `docs/boxes/<address>` that takes the entry kinds `kinds`, with
        /// the readme lines `extra`.
        fn collection(&self, address: &str, kinds: &str, extra: &str) {
            self.checkout.write(
                &format!("docs/boxes/{address}/readme.md"),
                &format!(
                    "---\ntitle: C\nlifetime: ledger\nentry_kinds: [{kinds}]\nstatuses: {{open: open, done: terminal}}\ninitial_status: open\n{extra}---\nThe readme body.\n"
                ),
            );
        }

        /// An opted-in checkout, every file committed, and its derived index built: the state of a
        /// checkout that has been written before (a cold index stops the promote step).
        fn commit_all(&self) {
            self.checkout
                .write(".gitignore", "/.codescout/derived.db*\n");
            // The identity of the commits the writes of a `new-entries` target make, unsigned.
            self.git(&["config", "user.name", "t"]);
            self.git(&["config", "user.email", "t@example.com"]);
            self.git(&["config", "commit.gpgsign", "false"]);
            self.git(&["add", "-A"]);
            self.git(&["commit", "-q", "-m", "fixture"]);
            crate::librarian::derived::reader::open_fresh(self.checkout.path()).unwrap();
        }

        fn git(&self, args: &[&str]) -> String {
            let mut cmd = std::process::Command::new("git");
            cmd.args(["-c", "commit.gpgsign=false"])
                .args(args)
                .current_dir(self.checkout.path());
            for var in crate::util::git_env::GIT_REDIRECTING_ENV {
                cmd.env_remove(var);
            }
            let out = cmd.output().unwrap();
            assert!(out.status.success(), "{out:?}");
            String::from_utf8(out.stdout).unwrap()
        }

        /// An entry of `kind` titled `title` in the box of `id`, then every file of that box [`AGE`]
        /// old; its key.
        async fn add(&self, id: &str, kind: &str, title: &str) -> String {
            let words = [
                "add", "--kind", kind, "--title", title, "--text", "body", "-",
            ];
            let out = self.call(id, &words, "What happened.\n").await;
            out.stdout.lines().next().unwrap().to_string()
        }

        /// The scratch call `words` of the session `id`, which must succeed, then every file of its
        /// box [`AGE`] old.
        async fn call(&self, id: &str, words: &[&str], stdin: &str) -> Outcome {
            let words: Vec<String> = words.iter().map(|w| w.to_string()).collect();
            let dir_in =
                |root: &Path, id: &str| resident::scratch_dir_under(root, self.resident.path(), id);
            let rec = Recorder::none();
            let place = Place {
                root: self.checkout.path(),
                cwd: self.checkout.path(),
                dir_in: &dir_in,
                rec: &rec,
                today: Utc::now().date_naive(),
            };
            let session = Session::new(Some(id.to_string()), None);
            let out = run_in(
                &words,
                false,
                false,
                &session,
                &mut stdin.as_bytes(),
                &place,
            )
            .await;
            assert_eq!(out.code, 0, "{out:?}");
            self.age(id);
            out
        }

        /// Every file of the box of `id` [`AGE`] old.
        fn age(&self, id: &str) {
            super::expiry_tests::set_mtimes(&self.boxes().join(id), self.now - AGE);
        }

        /// The step of the root view, as the caller `own` with the recorder `rec`: its text lines.
        async fn promote(
            &self,
            own: Option<&str>,
            liveness: &dyn Fn(&str) -> Liveness,
            rec: &Recorder,
        ) -> Vec<String> {
            let all = self.promote_within(own, liveness, rec, TEST_BUDGET).await;
            step_lines(self.checkout.path(), self.checkout.path(), &all, false)
        }

        /// The step of the root view within `budget`: what it did per box.
        async fn promote_within(
            &self,
            own: Option<&str>,
            liveness: &dyn Fn(&str) -> Liveness,
            rec: &Recorder,
            budget: Duration,
        ) -> Vec<Promoted> {
            promote_dead_in(
                self.checkout.path(),
                self.checkout.path(),
                &self.boxes(),
                own,
                liveness,
                rec,
                self.now,
                budget,
            )
            .await
        }

        /// The file names of the entries filed in the collection `docs/boxes/<address>`.
        fn filed_names(&self, address: &str) -> Vec<String> {
            let dir = self.checkout.path().join(format!("docs/boxes/{address}"));
            let Ok(read) = std::fs::read_dir(&dir) else {
                return Vec::new();
            };
            let mut names: Vec<String> = read
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .filter(|n| n != "readme.md")
                .collect();
            names.sort();
            names
        }

        fn entry_path(&self, id: &str, key: &str) -> PathBuf {
            self.boxes()
                .join(id)
                .join(COLLECTION_DIR)
                .join(format!("{key}.md"))
        }

        /// The status of the entry `key` in the box of `id`, as its file says it.
        fn status(&self, id: &str, key: &str) -> String {
            let loaded = load_collection_dir(&self.boxes().join(id), COLLECTION_DIR).unwrap();
            let node = loaded.node();
            let entry = node.entries.iter().find(|e| e.key.as_str() == key).unwrap();
            entry.meta.status.clone()
        }

        /// The texts of the entries filed in the collection `docs/boxes/<address>` (its readme left
        /// out).
        fn filed(&self, address: &str) -> Vec<String> {
            let dir = self.checkout.path().join(format!("docs/boxes/{address}"));
            let Ok(read) = std::fs::read_dir(&dir) else {
                return Vec::new();
            };
            read.map(|e| e.unwrap().path())
                .filter(|p| p.file_name().unwrap() != "readme.md")
                .map(|p| std::fs::read_to_string(p).unwrap())
                .collect()
        }
    }

    /// The entries a child handed off to a live Antigravity CLI parent stay in the parent's box,
    /// however old: only when no process holds the parent's presence lock are they promoted.
    // mutation: leave the presence locks out of the liveness answer.
    #[cfg(unix)]
    #[tokio::test]
    async fn the_entries_handed_off_to_a_live_agy_session_are_not_promoted() {
        use super::super::liveness::{liveness_with, lock_live_sessions_in};

        let p = P::new();
        p.collection("runtime/residuals", "residual", "commit: new-entries\n");
        p.commit_all();
        p.add("child-1", "residual", "Left over").await;
        let dir_in =
            |root: &Path, id: &str| resident::scratch_dir_under(root, p.resident.path(), id);
        let rec = Recorder::none();
        let place = Place {
            root: p.checkout.path(),
            cwd: p.checkout.path(),
            dir_in: &dir_in,
            rec: &rec,
            today: Utc::now().date_naive(),
        };
        let words: Vec<String> = ["handoff", "--to", "parent-1"].map(String::from).into();
        let child = Session::new(Some("child-1".to_string()), None);
        let out = run_in(&words, false, false, &child, &mut "".as_bytes(), &place).await;
        assert_eq!(out.code, 0, "{out:?}");
        p.age("child-1");
        p.age("parent-1");

        let fake = tempfile::tempdir().unwrap();
        let process = fake.path().join("41");
        std::fs::create_dir_all(process.join("fd")).unwrap();
        std::fs::write(process.join("cmdline"), "/usr/bin/agy\0").unwrap();
        std::os::unix::fs::symlink(
            fake.path().join("presence/parent-1.lock"),
            process.join("fd/7"),
        )
        .unwrap();
        let proc_root = fake.path().to_path_buf();
        let liveness = liveness_with(None, move || lock_live_sessions_in(&proc_root));
        assert!(p.promote(None, &*liveness, &rec).await.is_empty());
        assert!(p.filed("runtime/residuals").is_empty());

        // The same box once the process is gone.
        std::fs::remove_dir_all(&process).unwrap();
        let proc_root = fake.path().to_path_buf();
        let liveness = liveness_with(None, move || lock_live_sessions_in(&proc_root));
        assert_eq!(
            p.promote(None, &*liveness, &rec).await,
            ["scratch: parent-1: promoted 1, left open 0"]
        );
    }

    /// The open entries of a live Codex session stay in its box, however old; once no process holds
    /// the writer lock of its thread they are promoted.
    // mutation: answer `Unknown` for every Codex owner.
    #[cfg(unix)]
    #[tokio::test]
    async fn the_entries_of_a_live_codex_session_are_not_promoted() {
        use super::super::liveness::{liveness_with, lock_live_sessions_in};

        let p = P::new();
        p.collection("runtime/residuals", "residual", "commit: new-entries\n");
        p.commit_all();
        let key = p.add("_codex-thread-1", "residual", "Left over").await;

        let fake = tempfile::tempdir().unwrap();
        let process = fake.path().join("41");
        std::fs::create_dir_all(process.join("fd")).unwrap();
        std::fs::write(process.join("cmdline"), "/opt/codex/codex\0app-server\0").unwrap();
        std::os::unix::fs::symlink(
            fake.path().join("thread-writer-locks/thread-1.lock"),
            process.join("fd/7"),
        )
        .unwrap();
        let rec = Recorder::none();
        let proc_root = fake.path().to_path_buf();
        let liveness = liveness_with(None, move || lock_live_sessions_in(&proc_root));
        assert!(p.promote(None, &*liveness, &rec).await.is_empty());
        assert_eq!(p.status("_codex-thread-1", &key), "open");
        assert!(p.filed("runtime/residuals").is_empty());

        std::fs::remove_dir_all(&process).unwrap();
        let proc_root = fake.path().to_path_buf();
        let liveness = liveness_with(None, move || lock_live_sessions_in(&proc_root));
        p.promote(None, &*liveness, &rec).await;
        assert_eq!(p.status("_codex-thread-1", &key), "promoted");
    }

    // mutation: leave `question` out of the kinds the root view promotes, or aim it at a
    // collection other than the root ledger.
    #[tokio::test]
    async fn the_root_view_promotes_an_open_question_of_a_dead_session_to_the_root_ledger() {
        let p = P::new();
        p.collection(ROOT_LEDGER, "note, question", "commit: new-entries\n");
        p.commit_all();
        let question = p.add("gone-1", "question", "Keep X?").await;
        let rec = Recorder::new(Some("caller-1".to_string()), None);
        let lines = p.promote(Some("caller-1"), &dead, &rec).await;
        assert_eq!(lines, ["scratch: gone-1: promoted 1, left open 0"]);
        assert_eq!(p.status("gone-1", &question), "promoted");
        let filed = p.filed(ROOT_LEDGER);
        assert_eq!(filed.len(), 1, "{filed:?}");
        assert!(
            filed[0].contains("\nentry_kind: question\n"),
            "{}",
            filed[0]
        );
    }

    // mutation: leave `ruling` out of the kinds the root view promotes, file it under its own kind
    // (the ledger refuses it), or promote a ruling that is closed.
    #[tokio::test]
    async fn the_root_view_promotes_an_open_ruling_of_a_dead_session_as_a_decision() {
        let p = P::new();
        p.collection(ROOT_LEDGER, "note, decision", "commit: new-entries\n");
        p.commit_all();
        let open = p.add("gone-1", "ruling", "Use one lock").await;
        let closed = p.add("gone-1", "ruling", "Use two locks").await;
        p.call("gone-1", &["close", &closed, "dropped"], "").await;
        let rec = Recorder::new(Some("caller-1".to_string()), None);
        let lines = p.promote(Some("caller-1"), &dead, &rec).await;
        assert_eq!(lines, ["scratch: gone-1: promoted 1, left open 0"]);
        assert_eq!(p.status("gone-1", &open), "promoted");
        assert_eq!(p.status("gone-1", &closed), "dropped");
        let filed = p.filed(ROOT_LEDGER);
        assert_eq!(filed.len(), 1, "{filed:?}");
        let text = &filed[0];
        assert!(text.contains("\ntitle: Use one lock\n"), "{text}");
        assert!(text.contains("\nentry_kind: decision\n"), "{text}");
        assert!(text.contains("\nstatus: open\n"), "{text}");
        assert!(text.contains("What happened.\n"), "{text}");
    }

    // mutation: file every ruling as a `decision` on this path, whatever the ledger declares.
    #[tokio::test]
    async fn the_root_view_leaves_a_ruling_a_ruling_where_the_ledger_declares_that_kind() {
        let p = P::new();
        p.collection(
            ROOT_LEDGER,
            "note, decision, ruling",
            "commit: new-entries\n",
        );
        p.commit_all();
        let ruling = p.add("gone-1", "ruling", "Use one lock").await;
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(lines, ["scratch: gone-1: promoted 1, left open 0"]);
        assert_eq!(p.status("gone-1", &ruling), "promoted");
        let filed = p.filed(ROOT_LEDGER);
        assert_eq!(filed.len(), 1, "{filed:?}");
        assert!(filed[0].contains("\nentry_kind: ruling\n"), "{}", filed[0]);
    }

    /// The lines of a view with one box, `gone-1`, and `left` entries of it open because `files` are
    /// not in `HEAD`.
    fn not_in_git_lines(left: usize, files: &str) -> [String; 2] {
        [
            format!("scratch: gone-1: promoted 0, left open {left} (target not in git)"),
            format!(
                "scratch: target not in git; run: {}",
                commit_of("add", files)
            ),
        ]
    }

    /// The command that commits `files`, with `add` as the words after `git`.
    fn commit_of(add: &str, files: &str) -> String {
        format!("git {add} {files} && git commit -m \"docs: box files\" -- {files}")
    }

    /// Run the command that the view `lines` prints, as an agent does, at the root of `p`.
    fn run_printed(p: &P, lines: &[String]) {
        let command = lines
            .iter()
            .find_map(|l| l.split_once("; run: "))
            .unwrap_or_else(|| panic!("no command: {lines:?}"))
            .1;
        let mut sh = std::process::Command::new("sh");
        sh.args(["-c", command])
            .current_dir(p.checkout.path())
            .env("GIT_CONFIG_COUNT", "1")
            .env("GIT_CONFIG_KEY_0", "commit.gpgsign")
            .env("GIT_CONFIG_VALUE_0", "false");
        for var in crate::util::git_env::GIT_REDIRECTING_ENV {
            sh.env_remove(var);
        }
        let out = sh.output().unwrap();
        assert!(out.status.success(), "{command}: {out:?}");
    }

    /// The paths below `docs/boxes/<address>` that `HEAD` holds.
    fn in_head(p: &P, address: &str) -> Vec<String> {
        let dir = format!("docs/boxes/{address}");
        p.git(&["ls-tree", "-r", "--name-only", "HEAD", "--", &dir])
            .lines()
            .map(str::to_string)
            .collect()
    }

    // mutation: drop the check (the entry is filed outside git and its source is terminal), or check
    // some of the kinds only.
    #[tokio::test]
    async fn an_entry_waits_in_scratch_until_the_readme_of_its_target_is_committed() {
        for (kind, address, kinds, extra) in [
            ("question", ROOT_LEDGER, "note, question", ""),
            ("ruling", ROOT_LEDGER, "note, decision", ""),
            ("friction", "quality/frictions", "friction", SEVERITY),
            ("residual", "runtime/residuals", "residual", ""),
        ] {
            let p = P::new();
            p.commit_all();
            p.collection(address, kinds, &format!("commit: new-entries\n{extra}"));
            let key = p.add("gone-1", kind, "Left over").await;
            let before = std::fs::read(p.entry_path("gone-1", &key)).unwrap();
            let readme = format!("docs/boxes/{address}/readme.md");
            // The second view says the same and adds nothing.
            for _ in 0..2 {
                let lines = p.promote(Some("caller-1"), &dead, &Recorder::none()).await;
                assert_eq!(lines, not_in_git_lines(1, &readme), "{kind}");
                assert!(p.filed(address).is_empty(), "{kind}: nothing is filed");
                assert_eq!(
                    std::fs::read(p.entry_path("gone-1", &key)).unwrap(),
                    before,
                    "{kind}"
                );
            }
            p.git(&["add", &readme]);
            p.git(&["commit", "-q", "-m", "readme", "--", &readme]);
            let lines = p.promote(Some("caller-1"), &dead, &Recorder::none()).await;
            assert_eq!(
                lines,
                ["scratch: gone-1: promoted 1, left open 0"],
                "{kind}"
            );
            assert_eq!(p.status("gone-1", &key), "promoted", "{kind}");
            assert_eq!(p.filed(address).len(), 1, "{kind}");
            assert_eq!(in_head(&p, address).len(), 2, "{kind}: the readme and it");
        }
    }

    // mutation: look at the readme of the collection only, or name one readme when two are missing.
    #[tokio::test]
    async fn an_entry_waits_for_the_readme_of_the_box_too() {
        let p = P::new();
        let (own, of_box) = (
            "docs/boxes/runtime/residuals/readme.md",
            "docs/boxes/runtime/readme.md",
        );
        p.commit_all();
        p.collection("runtime/residuals", "residual", "commit: new-entries\n");
        p.checkout
            .write(of_box, "---\ntitle: Runtime\n---\nThe box.\n");
        let key = p.add("gone-1", "residual", "Left over").await;
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(lines, not_in_git_lines(1, &format!("{of_box} {own}")));
        p.git(&["add", own]);
        p.git(&["commit", "-q", "-m", "readme", "--", own]);
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(lines, not_in_git_lines(1, of_box));
        assert_eq!(p.status("gone-1", &key), "open");
        assert!(p.filed("runtime/residuals").is_empty());
    }

    // mutation: hold an entry back whose filing the verb does not commit, or let one through that a
    // batched target commits at once because the caller has no session.
    #[tokio::test]
    async fn only_a_target_whose_entries_are_committed_at_once_waits_for_its_readme() {
        let caller = || Recorder::new(Some("caller-1".to_string()), None);
        for (commit, rec, veto, promoted) in [
            ("", Recorder::none(), false, true),
            ("commit: batched\n", caller(), false, true),
            ("commit: batched\n", Recorder::none(), false, false),
            ("commit: new-entries\n", Recorder::none(), true, true),
        ] {
            let p = P::new();
            p.commit_all();
            if veto {
                p.git(&["config", "codescout.boxCommit", "false"]);
            }
            p.collection("runtime/residuals", "residual", commit);
            let key = p.add("gone-1", "residual", "Left over").await;
            p.promote(None, &dead, &rec).await;
            let status = if promoted { "promoted" } else { "open" };
            assert_eq!(p.status("gone-1", &key), status, "{commit:?} veto {veto}");
            assert_eq!(
                p.filed("runtime/residuals").len(),
                usize::from(promoted),
                "{commit:?} veto {veto}"
            );
        }
    }

    // mutation: put the command in the cause of the box (the first cause of a box and the first three
    // boxes are all a view shows), print it per box, or commit the files of one target only.
    #[tokio::test]
    async fn the_commit_command_is_shown_once_whatever_else_stays_open() {
        let p = P::new();
        p.commit_all();
        p.collection(ROOT_LEDGER, "question, decision", "commit: new-entries\n");
        p.collection("runtime/residuals", "residual", "commit: new-entries\n");
        // One box: a friction with no target comes before the ruling that waits. No other entry
        // waits for the ledger.
        let friction = p.add("a-1", "friction", "A no home").await;
        let ruling = p.add("a-1", "ruling", "Use one lock").await;
        let scratch = load_collection_dir(&p.boxes().join("a-1"), COLLECTION_DIR).unwrap();
        let order: Vec<String> = rows(&scratch)
            .iter()
            .map(|r| r.node.key.to_string())
            .collect();
        assert_eq!(order, [friction, ruling.clone()], "the friction is first");
        // Then two boxes more with no target. The boxes past the cap wait for another target.
        for id in ["b-2", "c-3"] {
            p.add(id, "friction", "No home").await;
        }
        p.add("d-4", "residual", "Left over").await;
        p.add("e-5", "residual", "Left too").await;
        let files = "docs/boxes/runtime/residuals/readme.md docs/boxes/runtime/runtime/readme.md";
        let command = format!(
            "scratch: target not in git; run: {}",
            commit_of("add", files)
        );
        let no_home = format!("scratch: {NO_FRICTION_TARGET}");
        let all = p
            .promote_within(None, &dead, &Recorder::none(), TEST_BUDGET)
            .await;
        let root = p.checkout.path();
        let lines = step_lines(root, root, &all, false);
        assert_eq!(
            lines,
            [
                "scratch: a-1: promoted 0, left open 2 (no target for kind friction: 1, target not in git: 1)",
                "scratch: b-2: promoted 0, left open 1 (no target for kind friction)",
                "scratch: c-3: promoted 0, left open 1 (no target for kind friction)",
                "scratch: 2 more boxes with entries left open (codescout box --json)",
                no_home.as_str(),
                command.as_str(),
            ]
        );
        let json = step_lines(root, root, &all, true);
        assert_eq!(json.len(), 7, "{json:?}");
        assert_eq!(
            json[3],
            "scratch: d-4: promoted 0, left open 1 (target not in git)"
        );
        assert_eq!(json[5..], [no_home.as_str(), command.as_str()]);
        run_printed(&p, &lines);
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert!(!lines.iter().any(|l| l.contains("not in git")), "{lines:?}");
        assert_eq!(p.status("a-1", &ruling), "promoted");
        assert_eq!(p.filed(ROOT_LEDGER).len(), 1);
        assert_eq!(p.filed("runtime/residuals").len(), 2);
    }

    // mutation: print a plain `git add` where git ignores the readme: it exits 1 and stages nothing.
    #[tokio::test]
    async fn the_commit_command_works_where_git_ignores_the_readme() {
        for ignored in ["docs/boxes/", "readme.md"] {
            let p = P::new();
            p.commit_all();
            p.checkout.write(
                ".gitignore",
                &format!("/.codescout/derived.db*\n{ignored}\n"),
            );
            p.git(&["commit", "-q", "-m", "ignore", "--", ".gitignore"]);
            p.collection("runtime/residuals", "residual", "commit: new-entries\n");
            let key = p.add("gone-1", "residual", "Left over").await;
            let lines = p.promote(None, &dead, &Recorder::none()).await;
            let readme = "docs/boxes/runtime/residuals/readme.md";
            assert_eq!(
                lines[1..],
                [format!(
                    "scratch: target not in git; run: {}",
                    commit_of("add -f", readme)
                )],
                "{ignored}"
            );
            run_printed(&p, &lines);
            let lines = p.promote(None, &dead, &Recorder::none()).await;
            assert_eq!(
                lines,
                ["scratch: gone-1: promoted 1, left open 0"],
                "{ignored}"
            );
            assert_eq!(p.status("gone-1", &key), "promoted", "{ignored}");
            assert_eq!(in_head(&p, "runtime/residuals").len(), 2, "{ignored}");
        }
    }

    // mutation: name the commit that the drift guard forbids on this branch.
    #[tokio::test]
    async fn a_spent_branch_is_the_cause_before_a_target_that_is_not_in_git() {
        let p = P::new();
        p.commit_all();
        crate::cli::boxes::guard::tests::spend(p.checkout.path());
        p.collection("runtime/residuals", "residual", "commit: new-entries\n");
        let key = p.add("gone-1", "residual", "Left over").await;
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(
            lines,
            ["scratch: gone-1: promoted 0, left open 1 (branch spent)"]
        );
        assert_eq!(p.status("gone-1", &key), "open");
        assert!(p.filed_names("runtime/residuals").is_empty());
    }

    // mutation: take a git that does not answer for one that holds the target (the entry is then
    // filed outside git).
    #[tokio::test]
    async fn a_git_that_does_not_answer_is_a_cause_and_not_a_pass() {
        let p = P::new();
        p.collection("runtime/residuals", "residual", "commit: new-entries\n");
        p.commit_all();
        let targets = target_collections(p.checkout.path(), "runtime/residuals").unwrap();
        // No process starts with a NUL byte in an argument.
        let gone = PathBuf::from("no\0git");
        let dir_in = |_: &Path, _: &str| -> Result<PathBuf, String> { unreachable!() };
        let rec = Recorder::none();
        let place = |root| Place {
            root,
            cwd: root,
            dir_in: &dir_in,
            rec: &rec,
            today: Utc::now().date_naive(),
        };
        assert_eq!(
            not_in_git(&place(&gone), &targets, "residual"),
            Err(NO_GIT_ANSWER)
        );
        assert_eq!(
            not_in_git(&place(p.checkout.path()), &targets, "residual"),
            Ok(Vec::new())
        );
    }

    // mutation: ask for the readme of every collection of a box, also of one that does not take the
    // kind.
    #[tokio::test]
    async fn a_box_target_waits_only_for_the_collection_that_takes_the_kind() {
        let p = P::new();
        p.checkout.write(
            "docs/boxes/residuals/readme.md",
            "---\nkind: box\ntitle: Residuals\n---\nThe box.\n",
        );
        p.collection("residuals/work", "residual", "commit: new-entries\n");
        p.commit_all();
        p.collection("residuals/other", "note", "commit: new-entries\n");
        let key = p.add("gone-1", "residual", "Left over").await;
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(lines, ["scratch: gone-1: promoted 1, left open 0"]);
        assert_eq!(p.status("gone-1", &key), "promoted");
        assert_eq!(in_head(&p, "residuals/work").len(), 2);
    }

    // mutation: keep the answer per target and not per target and kind: the ruling, which this
    // ledger does not take, then lets the question through.
    #[tokio::test]
    async fn the_answer_for_one_kind_is_not_the_answer_for_another() {
        let p = P::new();
        p.commit_all();
        p.collection(ROOT_LEDGER, "note, question", "commit: new-entries\n");
        p.add("a-1", "ruling", "Use one lock").await;
        let question = p.add("b-2", "question", "Keep it?").await;
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(
            lines[1],
            "scratch: b-2: promoted 0, left open 1 (target not in git)"
        );
        assert_eq!(p.status("b-2", &question), "open");
        assert!(p.filed(ROOT_LEDGER).is_empty());
    }

    // mutation: take a branch with no commit for one that holds every readme.
    #[tokio::test]
    async fn a_repository_with_no_commit_holds_no_target() {
        let p = P::new();
        p.git(&["config", "user.name", "t"]);
        p.git(&["config", "user.email", "t@example.com"]);
        p.collection("runtime/residuals", "residual", "commit: new-entries\n");
        let key = p.add("gone-1", "residual", "Left over").await;
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(
            lines,
            not_in_git_lines(1, "docs/boxes/runtime/residuals/readme.md")
        );
        assert_eq!(p.status("gone-1", &key), "open");
        run_printed(&p, &lines);
        // The target takes an entry only in a checkout that opted in to the derived index.
        p.commit_all();
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(lines, ["scratch: gone-1: promoted 1, left open 0"]);
        assert_eq!(p.status("gone-1", &key), "promoted");
    }

    // mutation: mark the source of an entry that a run filed and nobody committed.
    #[tokio::test]
    async fn an_entry_filed_before_and_not_committed_does_not_close_its_source() {
        let p = P::new();
        p.collection("runtime/residuals", "residual", "commit: new-entries\n");
        p.commit_all();
        let key = p.add("gone-1", "residual", "Left over").await;
        p.git(&["config", "codescout.boxCommit", "false"]);
        let name = file_residual(
            &p,
            "Left over",
            &format!(
                "What happened.\n\n**Promoted from:** scratch box of session gone-1, entry {key}\n"
            ),
        )
        .await;
        p.git(&["config", "--unset", "codescout.boxCommit"]);
        let filed = format!("docs/boxes/runtime/residuals/{name}");
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(lines, not_in_git_lines(1, &filed));
        assert_eq!(p.status("gone-1", &key), "open");
        p.git(&["add", &filed]);
        p.git(&["commit", "-q", "-m", "entry", "--", &filed]);
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(lines, ["scratch: gone-1: promoted 1, left open 0"]);
        assert_eq!(p.status("gone-1", &key), "promoted");
        assert_eq!(p.filed_names("runtime/residuals"), [name]);
    }

    // mutation: promote every open entry whatever its kind, skip the residual, leave the source open,
    // or count the promoted entries wrong.
    #[tokio::test]
    async fn the_root_view_promotes_the_friction_and_residual_of_a_dead_session() {
        let p = P::new();
        p.collection(
            "quality/frictions",
            "friction",
            &format!("commit: batched\n{SEVERITY}"),
        );
        p.collection("runtime/residuals", "residual", "commit: new-entries\n");
        p.commit_all();
        let friction = p.add("gone-1", "friction", "A retry").await;
        let residual = p.add("gone-1", "residual", "Left over").await;
        let note = p.add("gone-1", "note", "Just a note").await;
        let rec = Recorder::new(Some("caller-1".to_string()), None);
        let lines = p.promote(Some("caller-1"), &dead, &rec).await;
        assert_eq!(lines, ["scratch: gone-1: promoted 2, left open 0"]);
        assert_eq!(p.status("gone-1", &friction), "promoted");
        assert_eq!(p.status("gone-1", &residual), "promoted");
        assert_eq!(p.status("gone-1", &note), "open");

        let frictions = p.filed("quality/frictions");
        assert_eq!(frictions.len(), 1, "{frictions:?}");
        let text = &frictions[0];
        assert!(text.contains("\nentry_kind: friction\n"), "{text}");
        assert!(text.contains("\nseverity: med\n"), "{text}");
        assert!(text.contains("\ntitle: A retry\n"), "{text}");
        // The root view names itself and its caller in the provenance line.
        assert!(
            text.trim_end().ends_with(&format!(
                "**Promoted from:** scratch box of session gone-1, entry {friction} (moved by the root view of session caller-1)"
            )),
            "{text}"
        );
        let residuals = p.filed("runtime/residuals");
        assert_eq!(residuals.len(), 1, "{residuals:?}");
        assert!(
            residuals[0].contains("\nentry_kind: residual\n"),
            "{}",
            residuals[0]
        );
        assert!(
            residuals[0].contains(&format!("session gone-1, entry {residual}")),
            "{}",
            residuals[0]
        );

        // The batched target records its new entry under the caller's session, for its flush; the
        // `new-entries` target commits its new entry at once.
        let set = batch::read_records(p.checkout.path()).unwrap();
        let records = set
            .by_session
            .get("caller-1")
            .expect("a record of the caller");
        assert!(
            records
                .iter()
                .any(|r| r.path.starts_with("docs/boxes/quality/frictions/") && r.verb == "add"),
            "{records:?}"
        );
        assert!(
            !set.by_session.contains_key("gone-1"),
            "no record of the dead session"
        );
        let unstaged = p.git(&[
            "status",
            "--porcelain",
            "--untracked-files=all",
            "--",
            "docs/boxes/runtime/residuals",
        ]);
        assert_eq!(unstaged, "", "the residual is committed");
    }

    // mutation: drop the live check, count `Live` as not live, or drop the `own` skip.
    #[tokio::test]
    async fn a_live_session_and_the_callers_own_box_are_not_touched() {
        let p = P::new();
        p.collection("runtime/residuals", "residual", "");
        p.commit_all();
        let live = p.add("live-1", "residual", "Live work").await;
        let mine = p.add("mine-1", "residual", "My work").await;
        let gone = p.add("gone-1", "residual", "Gone work").await;
        let before_live = std::fs::read(p.entry_path("live-1", &live)).unwrap();
        let before_mine = std::fs::read(p.entry_path("mine-1", &mine)).unwrap();
        let liveness = |id: &str| {
            if id == "live-1" {
                Liveness::Live { pid: 7 }
            } else {
                Liveness::Dead
            }
        };
        let lines = p
            .promote(Some("mine-1"), &liveness, &Recorder::none())
            .await;
        // The dead box beside them is promoted: the step ran.
        assert_eq!(lines, ["scratch: gone-1: promoted 1, left open 0"]);
        assert_eq!(p.status("gone-1", &gone), "promoted");
        assert_eq!(
            std::fs::read(p.entry_path("live-1", &live)).unwrap(),
            before_live
        );
        assert_eq!(
            std::fs::read(p.entry_path("mine-1", &mine)).unwrap(),
            before_mine
        );
        let residuals = p.filed("runtime/residuals");
        assert_eq!(residuals.len(), 1, "{residuals:?}");
        assert!(
            residuals[0].contains("\ntitle: Gone work\n"),
            "{residuals:?}"
        );
    }

    // mutation: drop the fresh guard; a box written in the last hour is then promoted.
    #[tokio::test]
    async fn a_box_changed_in_the_last_hour_is_not_promoted() {
        let p = P::new();
        p.collection("runtime/residuals", "residual", "");
        p.commit_all();
        let key = p.add("gone-1", "residual", "Fresh work").await;
        super::expiry_tests::set_mtimes(
            &p.boxes().join("gone-1"),
            p.now - Duration::from_secs(SCRATCH_FRESH_GUARD_SECS - 60),
        );
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert!(lines.is_empty(), "{lines:?}");
        assert_eq!(p.status("gone-1", &key), "open");
        assert!(p.filed("runtime/residuals").is_empty());
    }

    // mutation: promote a box whatever repository made it. The scratch folder is keyed by the folder
    // name of the main checkout, so two repositories of one name share it; the second repository
    // here is given the folder of the first as such.
    #[tokio::test]
    async fn a_box_another_repository_made_is_promoted_only_by_its_own() {
        let x = P::new();
        x.collection(
            "quality/frictions",
            "friction",
            &format!("commit: batched\n{SEVERITY}"),
        );
        x.commit_all();
        let key = x.add("gone-1", "friction", "Private to x").await;
        let recorded = std::fs::read_to_string(x.boxes().join("gone-1").join(CHECKOUT_RECORD))
            .expect("the add that made the box recorded its repository");
        assert_eq!(
            recorded.trim_end(),
            resident::checkout_id(x.checkout.path()).unwrap()
        );
        let y = P::new();
        y.collection(
            "quality/frictions",
            "friction",
            &format!("commit: batched\n{SEVERITY}"),
        );
        y.commit_all();
        let rec = Recorder::new(Some("caller-1".to_string()), None);
        let seen_by_y = promote_dead_in(
            y.checkout.path(),
            y.checkout.path(),
            &x.boxes(),
            Some("caller-1"),
            &dead,
            &rec,
            x.now,
            TEST_BUDGET,
        )
        .await;
        assert!(seen_by_y.is_empty(), "{seen_by_y:?}");
        assert_eq!(x.status("gone-1", &key), "open");
        assert!(y.filed("quality/frictions").is_empty());
        // The repository that made it promotes it.
        let lines = x.promote(Some("caller-1"), &dead, &rec).await;
        assert_eq!(lines, ["scratch: gone-1: promoted 1, left open 0"]);
        assert_eq!(x.status("gone-1", &key), "promoted");
        assert_eq!(x.filed("quality/frictions").len(), 1);
        assert!(y.filed("quality/frictions").is_empty());
    }

    // mutation: promote a box that records no repository (an older binary made it).
    #[tokio::test]
    async fn a_box_with_no_repository_record_is_not_promoted() {
        let p = P::new();
        p.collection("runtime/residuals", "residual", "");
        p.commit_all();
        let key = p.add("gone-1", "residual", "Older binary").await;
        std::fs::remove_file(p.boxes().join("gone-1").join(CHECKOUT_RECORD)).unwrap();
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert!(lines.is_empty(), "{lines:?}");
        assert_eq!(p.status("gone-1", &key), "open");
        assert!(p.filed("runtime/residuals").is_empty());
    }

    // mutation: abort the sweep at the first refusal, or let the error of one box drop the line of
    // the next.
    #[tokio::test]
    async fn a_refusal_of_one_box_does_not_stop_the_others() {
        let p = P::new();
        // No `frictions` collection: the friction of `a-1` cannot be promoted.
        p.collection("runtime/residuals", "residual", "");
        p.commit_all();
        let friction = p.add("a-1", "friction", "No home").await;
        let residual = p.add("b-2", "residual", "Has a home").await;
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(
            lines,
            [
                "scratch: a-1: promoted 0, left open 1 (no target for kind friction)",
                "scratch: b-2: promoted 1, left open 0",
                &format!("scratch: {NO_FRICTION_TARGET}"),
            ]
        );
        assert_eq!(p.status("a-1", &friction), "open");
        assert_eq!(p.status("b-2", &residual), "promoted");
    }

    /// Run `add` of the checkout on `runtime/residuals` with the title `title` and the body `body`:
    /// an entry filed there before the step runs. Its file name.
    async fn file_residual(p: &P, title: &str, body: &str) -> String {
        let args: Vec<String> = [
            "--title", title, "--kind", "residual", "--text", "body", "-",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let mut reason = String::new();
        let out = write::add(
            p.checkout.path(),
            "runtime/residuals",
            &args,
            false,
            &mut body.as_bytes(),
            &mut reason,
            &Recorder::none(),
        )
        .await
        .unwrap();
        assert_eq!(out.code, 0, "{out:?}");
        let names = p.filed_names("runtime/residuals");
        assert_eq!(names.len(), 1, "{names:?}");
        names[0].clone()
    }

    // mutation: promote an entry that is not open, or file the entry again after a crash between the
    // target's add and the mark of the source.
    #[tokio::test]
    async fn a_second_run_does_not_file_a_second_entry() {
        let p = P::new();
        p.collection("runtime/residuals", "residual", "");
        p.commit_all();
        let key = p.add("gone-1", "residual", "Left over").await;
        let open_text = std::fs::read(p.entry_path("gone-1", &key)).unwrap();
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(lines, ["scratch: gone-1: promoted 1, left open 0"]);
        let names = p.filed_names("runtime/residuals");
        assert_eq!(names.len(), 1, "{names:?}");
        let target = p
            .checkout
            .path()
            .join("docs/boxes/runtime/residuals")
            .join(&names[0]);
        let filed = std::fs::read(&target).unwrap();
        // A caller with no session id is named so.
        assert!(
            String::from_utf8_lossy(&filed).contains(&format!(
                "**Promoted from:** scratch box of session gone-1, entry {key} (moved by the root view of a call with no session)\n"
            )),
            "{}",
            String::from_utf8_lossy(&filed)
        );
        // The second run, once the box is old again, finds nothing open.
        p.age("gone-1");
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert!(lines.is_empty(), "{lines:?}");
        // A run that died between the target's add and the mark of the source: the source is open
        // again, and the next run marks it, naming the entry already filed.
        std::fs::write(p.entry_path("gone-1", &key), &open_text).unwrap();
        p.age("gone-1");
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(lines, ["scratch: gone-1: promoted 1, left open 0"]);
        assert_eq!(p.filed_names("runtime/residuals"), names);
        assert_eq!(
            std::fs::read(&target).unwrap(),
            filed,
            "the target is not written"
        );
        assert_eq!(p.status("gone-1", &key), "promoted");
        let target_key = names[0].trim_end_matches(".md");
        let source = std::fs::read_to_string(p.entry_path("gone-1", &key)).unwrap();
        assert!(
            source.contains(&format!(
                "## Closed\n\n**Promoted to:** residuals, entry {target_key}\n"
            )),
            "{source}"
        );
    }

    // mutation: match the provenance line of another entry, or require the mover the root view
    // writes; an agent's own promote filed this one.
    #[tokio::test]
    async fn an_entry_filed_with_the_plain_provenance_line_marks_the_source() {
        let p = P::new();
        p.collection("runtime/residuals", "residual", "");
        p.commit_all();
        let key = p.add("gone-1", "residual", "Left over").await;
        let name = file_residual(
            &p,
            "Left over",
            &format!(
                "What happened.\n\n**Promoted from:** scratch box of session gone-1, entry {key}\n"
            ),
        )
        .await;
        let target = p
            .checkout
            .path()
            .join("docs/boxes/runtime/residuals")
            .join(&name);
        let filed = std::fs::read(&target).unwrap();
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(lines, ["scratch: gone-1: promoted 1, left open 0"]);
        assert_eq!(p.status("gone-1", &key), "promoted");
        assert_eq!(p.filed_names("runtime/residuals"), [name]);
        assert_eq!(std::fs::read(&target).unwrap(), filed);
    }

    // mutation: the root view that meets the twin its rival filed a moment ago says the target holds
    // a foreign entry with this title, and leaves the source open.
    #[tokio::test]
    async fn a_twin_with_this_entrys_provenance_is_the_entry_promoted_not_a_foreign_one() {
        let p = P::new();
        p.collection("runtime/residuals", "residual", "");
        p.commit_all();
        let key = p.add("gone-1", "residual", "Left over").await;
        let dir = p.boxes().join("gone-1");
        let scratch = Scratch {
            dir: &dir,
            id: "gone-1",
            own: false,
            json: false,
            today: Utc::now().date_naive(),
        };
        let loaded = scratch.load().unwrap();
        let found = scratch.entry(&loaded, &key).unwrap();
        // The refusal our add got, because the rival's entry was filed between our check and our add.
        let refused = Outcome {
            code: 2,
            stdout: "NOT DONE: a live entry already has this title\n".to_string(),
        };
        let root = p.checkout.path();
        let mut missing = Vec::new();
        let mut help = BTreeSet::new();
        assert_eq!(
            settled(
                root,
                &scratch,
                &loaded,
                &found,
                "runtime/residuals",
                &refused,
                &mut missing,
                &mut help,
            ),
            Err("runtime/residuals holds a live entry with this title".to_string()),
            "no twin of this entry yet"
        );
        file_residual(
            &p,
            "Left over",
            &format!(
                "What happened.\n\n**Promoted from:** scratch box of session gone-1, entry {key} (moved by the root view of session rival)\n"
            ),
        )
        .await;
        assert_eq!(
            settled(
                root,
                &scratch,
                &loaded,
                &found,
                "runtime/residuals",
                &refused,
                &mut missing,
                &mut help,
            ),
            Ok(())
        );
        assert!(missing.is_empty(), "{missing:?}");
        assert_eq!(p.status("gone-1", &key), "promoted");
        assert_eq!(p.filed_names("runtime/residuals").len(), 1);
    }

    // mutation: mark the scratch source promoted before the commit succeeds (a refusing pre-commit
    // hook then leaves the entry untracked outside git with a terminal source, and prints
    // `promoted 1, left open 0`).
    #[cfg(unix)]
    #[tokio::test]
    async fn a_refused_commit_leaves_the_scratch_source_open_until_git_holds_the_file() {
        use std::os::unix::fs::PermissionsExt;

        let p = P::new();
        p.collection("runtime/residuals", "residual", "commit: new-entries\n");
        p.commit_all();
        let hooks = tempfile::tempdir().unwrap();
        let pre_commit = hooks.path().join("pre-commit");
        std::fs::write(
            &pre_commit,
            "#!/bin/sh\necho \"private word\" >&2\nexit 1\n",
        )
        .unwrap();
        std::fs::set_permissions(&pre_commit, std::fs::Permissions::from_mode(0o755)).unwrap();
        p.git(&["config", "core.hooksPath", hooks.path().to_str().unwrap()]);
        p.git(&["config", "commit.gpgsign", "false"]);

        let key = p.add("gone-1", "residual", "Left over").await;
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(
            lines,
            ["scratch: gone-1: promoted 0, left open 1 (not committed: git commit refused: pre-commit hook)"]
        );
        assert_eq!(p.status("gone-1", &key), "open");
        let names = p.filed_names("runtime/residuals");
        assert_eq!(names.len(), 1, "{names:?}");
        assert_eq!(
            in_head(&p, "runtime/residuals"),
            ["docs/boxes/runtime/residuals/readme.md"],
            "the refused entry is not in HEAD"
        );

        // A second view while the hook still refuses finds the filed entry, files no duplicate,
        // keeps the scratch source open, and names the commit command.
        let filed = format!("docs/boxes/runtime/residuals/{}", names[0]);
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(lines, not_in_git_lines(1, &filed));
        assert_eq!(p.status("gone-1", &key), "open");
        assert_eq!(p.filed_names("runtime/residuals"), names);

        // Hook removed and the file committed: the next view closes the source and files no second entry.
        std::fs::remove_file(&pre_commit).unwrap();
        run_printed(&p, &lines);
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(lines, ["scratch: gone-1: promoted 1, left open 0"]);
        assert_eq!(p.status("gone-1", &key), "promoted");
        assert_eq!(p.filed_names("runtime/residuals"), names);
        assert_eq!(in_head(&p, "runtime/residuals").len(), 2);
    }

    // mutation: abort the whole step on a hook refusal of one entry (a clean sibling entry then
    // stays open), or skip the check for a batched target with no caller session.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_selective_hook_refuses_only_the_matching_entry_and_batched_without_session_waits() {
        use std::os::unix::fs::PermissionsExt;

        let p = P::new();
        p.collection("runtime/residuals", "residual", "commit: new-entries\n");
        p.collection(
            "quality/frictions",
            "friction",
            &format!("commit: batched\n{SEVERITY}"),
        );
        p.commit_all();
        let hooks = tempfile::tempdir().unwrap();
        let pre_commit = hooks.path().join("pre-commit");
        std::fs::write(
            &pre_commit,
            "#!/bin/sh\nif git diff --cached | grep -q 'PRIVATE_WORD'; then echo 'private' >&2; exit 1; fi\n",
        )
        .unwrap();
        std::fs::set_permissions(&pre_commit, std::fs::Permissions::from_mode(0o755)).unwrap();
        p.git(&["config", "core.hooksPath", hooks.path().to_str().unwrap()]);
        p.git(&["config", "commit.gpgsign", "false"]);

        let blocked = p.add("gone-1", "residual", "PRIVATE_WORD residual").await;
        let clean = p.add("gone-1", "residual", "Clean residual").await;
        let batched_blocked = p.add("gone-2", "friction", "PRIVATE_WORD friction").await;

        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(
            lines,
            [
                "scratch: gone-1: promoted 1, left open 1 (not committed: git commit refused: pre-commit hook)",
                "scratch: gone-2: promoted 0, left open 1 (not committed: git commit refused: pre-commit hook)",
            ]
        );
        assert_eq!(p.status("gone-1", &blocked), "open");
        assert_eq!(p.status("gone-1", &clean), "promoted");
        assert_eq!(p.status("gone-2", &batched_blocked), "open");
        assert_eq!(
            in_head(&p, "runtime/residuals").len(),
            2,
            "readme + clean entry"
        );
        assert_eq!(
            in_head(&p, "quality/frictions").len(),
            1,
            "readme only: batched with no session commits at once and was refused"
        );
    }

    // mutation: treat `CommitOutcome::CommitStands` (exit 1 even though HEAD holds the file) as
    // uncommitted; the source then stays open despite the entry already being in HEAD.
    #[cfg(unix)]
    #[tokio::test]
    async fn commit_stands_marks_the_source_promoted_when_head_holds_the_file() {
        use std::os::unix::fs::PermissionsExt;

        let p = P::new();
        p.collection("runtime/residuals", "residual", "commit: new-entries\n");
        p.commit_all();
        let hooks = tempfile::tempdir().unwrap();
        let commit_msg = hooks.path().join("commit-msg");
        // Stripping the box run trailer after commit-tree yields CommitOutcome::CommitStands
        // (exit 1) while HEAD holds the new entry.
        std::fs::write(
            &commit_msg,
            "#!/bin/sh\ngrep -v '^Codescout-Box-Run:' \"$1\" > \"$1.tmp\" && mv \"$1.tmp\" \"$1\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&commit_msg, std::fs::Permissions::from_mode(0o755)).unwrap();
        p.git(&["config", "core.hooksPath", hooks.path().to_str().unwrap()]);
        p.git(&["config", "commit.gpgsign", "false"]);

        let key = p.add("gone-1", "residual", "Stands in head").await;
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(lines, ["scratch: gone-1: promoted 1, left open 0"]);
        assert_eq!(p.status("gone-1", &key), "promoted");
        assert_eq!(in_head(&p, "runtime/residuals").len(), 2);
    }

    // mutation: mark the source on a rival's twin without checking that git holds it.
    #[tokio::test]
    async fn a_rival_twin_that_is_not_committed_does_not_close_the_source() {
        let p = P::new();
        p.collection("runtime/residuals", "residual", "commit: new-entries\n");
        p.commit_all();
        let key = p.add("gone-1", "residual", "Left over").await;
        p.git(&["config", "codescout.boxCommit", "false"]);
        let name = file_residual(
            &p,
            "Left over",
            &format!(
                "What happened.\n\n**Promoted from:** scratch box of session gone-1, entry {key} (moved by the root view of session rival)\n"
            ),
        )
        .await;
        p.git(&["config", "--unset", "codescout.boxCommit"]);
        let dir = p.boxes().join("gone-1");
        let scratch = Scratch {
            dir: &dir,
            id: "gone-1",
            own: false,
            json: false,
            today: Utc::now().date_naive(),
        };
        let loaded = scratch.load().unwrap();
        let found = scratch.entry(&loaded, &key).unwrap();
        let refused = Outcome {
            code: 2,
            stdout: "NOT DONE: a live entry already has this title\n".to_string(),
        };
        let root = p.checkout.path();
        let mut missing = Vec::new();
        let mut help = BTreeSet::new();
        assert_eq!(
            settled(
                root,
                &scratch,
                &loaded,
                &found,
                "runtime/residuals",
                &refused,
                &mut missing,
                &mut help,
            ),
            Err(NOT_IN_GIT.to_string())
        );
        let filed = format!("docs/boxes/runtime/residuals/{name}");
        assert_eq!(missing, [filed.as_str()]);
        assert_eq!(p.status("gone-1", &key), "open");

        p.git(&["add", &filed]);
        p.git(&["commit", "-q", "-m", "twin", "--", &filed]);
        missing.clear();
        assert_eq!(
            settled(
                root,
                &scratch,
                &loaded,
                &found,
                "runtime/residuals",
                &refused,
                &mut missing,
                &mut help,
            ),
            Ok(())
        );
        assert!(missing.is_empty(), "{missing:?}");
        assert_eq!(p.status("gone-1", &key), "promoted");
    }

    // mutation: mark the source when the drift guard starts refusing after `ask_branch`, or keep
    // `branch_asked: true` so the next entry is filed onto the spent branch too.
    #[tokio::test]
    async fn a_drift_guard_refusal_after_branch_check_leaves_source_open_and_halts_next_entry() {
        let p = P::new();
        p.collection("runtime/residuals", "residual", "commit: new-entries\n");
        p.commit_all();
        crate::cli::boxes::guard::tests::spend(p.checkout.path());
        let first = p.add("gone-1", "residual", "First residual").await;
        let second = p.add("gone-1", "residual", "Second residual").await;

        let boxes_dir = p.boxes();
        let rec = Recorder::none();
        let dir_in = |_: &Path, id: &str| Ok(boxes_dir.join(id));
        let place = Place {
            root: p.checkout.path(),
            cwd: p.checkout.path(),
            dir_in: &dir_in,
            rec: &rec,
            today: DateTime::<Utc>::from(p.now).date_naive(),
        };
        let scratch = Scratch {
            dir: &boxes_dir.join("gone-1"),
            id: "gone-1",
            own: false,
            json: false,
            today: place.today,
        };
        let loaded = scratch.load().unwrap();
        let lock_root = crate::cli::write_lock::lock_root_for(p.checkout.path(), p.checkout.path());
        let checkout = resident::checkout_id(p.checkout.path()).ok();
        let mut step = PromoteStep {
            place: &place,
            deadline: Instant::now() + TEST_BUDGET,
            lock_root,
            mover: Mover::RootView { caller: None },
            halt: None,
            // Simulate a branch that became spent after `ask_branch` already returned Ok.
            branch_asked: true,
            waits: BTreeMap::new(),
            missing: Vec::new(),
            help: BTreeSet::new(),
            checkout,
        };
        let first_err = step
            .promote_one(&scratch, &loaded, &first)
            .await
            .unwrap_err();
        assert!(
            first_err.starts_with("not committed: work is spent:"),
            "{first_err}"
        );
        assert!(
            step.missing.is_empty(),
            "no commit command on a spent branch: {:?}",
            step.missing
        );
        assert!(!step.branch_asked, "must re-check branch before next entry");
        assert_eq!(p.status("gone-1", &first), "open");

        let second_err = step
            .promote_one(&scratch, &loaded, &second)
            .await
            .unwrap_err();
        assert_eq!(second_err, "branch spent");
        assert_eq!(p.status("gone-1", &second), "open");
        assert_eq!(
            p.filed_names("runtime/residuals").len(),
            1,
            "second entry was not filed onto the spent branch"
        );
    }

    // mutation: check `commits_at_once` instead of `entry_unsettled` on `filed_before`; a second
    // view with a caller session then closes the scratch source of a batched entry that an earlier
    // sessionless view failed to commit and never recorded in `.jsonl`.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_batched_target_refused_without_session_stays_open_when_a_session_later_views_it() {
        use std::os::unix::fs::PermissionsExt;

        let p = P::new();
        p.collection(
            "quality/frictions",
            "friction",
            &format!("commit: batched\n{SEVERITY}"),
        );
        p.commit_all();
        let hooks = tempfile::tempdir().unwrap();
        let pre_commit = hooks.path().join("pre-commit");
        std::fs::write(&pre_commit, "#!/bin/sh\necho 'blocked' >&2\nexit 1\n").unwrap();
        std::fs::set_permissions(&pre_commit, std::fs::Permissions::from_mode(0o755)).unwrap();
        p.git(&["config", "core.hooksPath", hooks.path().to_str().unwrap()]);
        p.git(&["config", "commit.gpgsign", "false"]);

        let key = p.add("gone-1", "friction", "A retry").await;
        // Attempt 1: no caller session -> commits at once -> pre-commit hook refuses; no batch record.
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(
            lines,
            ["scratch: gone-1: promoted 0, left open 1 (not committed: git commit refused: pre-commit hook)"]
        );
        assert_eq!(p.status("gone-1", &key), "open");
        let names = p.filed_names("quality/frictions");
        assert_eq!(names.len(), 1, "{names:?}");
        let filed = format!("docs/boxes/quality/frictions/{}", names[0]);

        // Attempt 2: caller WITH a session -> neither HEAD nor a batch record holds the file, so
        // the source MUST remain open and report the uncommitted file.
        let caller = Recorder::new(Some("caller-1".to_string()), None);
        let lines = p.promote(Some("caller-1"), &dead, &caller).await;
        assert_eq!(lines, not_in_git_lines(1, &filed));
        assert_eq!(p.status("gone-1", &key), "open");
        assert_eq!(p.filed_names("quality/frictions"), names);

        // Attempt 3: hook removed and file committed -> next view closes the source.
        std::fs::remove_file(&pre_commit).unwrap();
        run_printed(&p, &lines);
        let lines = p.promote(Some("caller-1"), &dead, &caller).await;
        assert_eq!(lines, ["scratch: gone-1: promoted 1, left open 0"]);
        assert_eq!(p.status("gone-1", &key), "promoted");
        assert_eq!(p.filed_names("quality/frictions"), names);
        assert_eq!(in_head(&p, "quality/frictions").len(), 2);
    }

    // mutation: mark a batched entry promoted on `filed.code == 0` when `Step::NotRecorded` wrote
    // no `.jsonl` record, or close the source on a second view after a drift-guard refusal.
    #[tokio::test]
    async fn a_batched_target_whose_record_failed_stays_open_across_views() {
        // Part A: `Step::NotRecorded` (code 0, no `.jsonl` record written).
        let p = P::new();
        p.collection(
            "quality/frictions",
            "friction",
            &format!("commit: batched\n{SEVERITY}"),
        );
        p.commit_all();
        // Blocking `caller-1.jsonl` with a directory makes `batch::record_writes` fail while
        // `write::add` exits 0 (`Step::NotRecorded`).
        std::fs::create_dir_all(
            p.checkout
                .path()
                .join(batch::BATCH_DIR)
                .join("caller-1.jsonl"),
        )
        .unwrap();
        let key = p.add("gone-1", "friction", "Unrecorded retry").await;
        let caller = Recorder::new(Some("caller-1".to_string()), None);
        let lines = p.promote(Some("caller-1"), &dead, &caller).await;
        let names = p.filed_names("quality/frictions");
        assert_eq!(names.len(), 1, "{names:?}");
        let filed = format!("docs/boxes/quality/frictions/{}", names[0]);
        assert_eq!(lines, not_in_git_lines(1, &filed));
        assert_eq!(p.status("gone-1", &key), "open");

        // Second view: still neither in HEAD nor covered by a batch record -> stays open.
        let lines = p.promote(Some("caller-1"), &dead, &caller).await;
        assert_eq!(lines, not_in_git_lines(1, &filed));
        assert_eq!(p.status("gone-1", &key), "open");
        assert_eq!(p.filed_names("quality/frictions"), names);

        // Once committed in git, the next view closes the source.
        run_printed(&p, &lines);
        let lines = p.promote(Some("caller-1"), &dead, &caller).await;
        assert_eq!(lines, ["scratch: gone-1: promoted 1, left open 0"]);
        assert_eq!(p.status("gone-1", &key), "promoted");

        // Part B: `BranchGuard` refusal on a batched target with a session (attempt 1 returns
        // code 1 with no batch record; attempt 2 on the spent branch stays open with `branch spent`
        // and no commit command).
        let p2 = P::new();
        p2.collection(
            "quality/frictions",
            "friction",
            &format!("commit: batched\n{SEVERITY}"),
        );
        p2.commit_all();
        crate::cli::boxes::guard::tests::spend(p2.checkout.path());
        let key2 = p2.add("gone-1", "friction", "Spent batched retry").await;
        let boxes_dir = p2.boxes();
        let caller2 = Recorder::new(Some("caller-1".to_string()), None);
        let dir_in = |_: &Path, id: &str| Ok(boxes_dir.join(id));
        let place = Place {
            root: p2.checkout.path(),
            cwd: p2.checkout.path(),
            dir_in: &dir_in,
            rec: &caller2,
            today: DateTime::<Utc>::from(p2.now).date_naive(),
        };
        let scratch = Scratch {
            dir: &boxes_dir.join("gone-1"),
            id: "gone-1",
            own: false,
            json: false,
            today: place.today,
        };
        let loaded = scratch.load().unwrap();
        let lock_root =
            crate::cli::write_lock::lock_root_for(p2.checkout.path(), p2.checkout.path());
        let checkout = resident::checkout_id(p2.checkout.path()).ok();
        let mut step = PromoteStep {
            place: &place,
            deadline: Instant::now() + TEST_BUDGET,
            lock_root,
            mover: Mover::RootView {
                caller: Some("caller-1"),
            },
            halt: None,
            branch_asked: true,
            waits: BTreeMap::new(),
            missing: Vec::new(),
            help: BTreeSet::new(),
            checkout,
        };
        let err = step
            .promote_one(&scratch, &loaded, &key2)
            .await
            .unwrap_err();
        assert!(err.starts_with("not committed: work is spent:"), "{err}");
        assert!(step.missing.is_empty(), "{:?}", step.missing);
        assert!(!step.branch_asked);
        assert_eq!(p2.status("gone-1", &key2), "open");

        let lines = p2.promote(Some("caller-1"), &dead, &caller2).await;
        assert_eq!(
            lines,
            ["scratch: gone-1: promoted 0, left open 1 (branch spent)"]
        );
        assert_eq!(p2.status("gone-1", &key2), "open");
    }

    // mutation: drop the `entry_kinds` filter from `landed` in `uncommitted_after_add`; a sibling
    // collection of another kind holding a same-key file then masks the real `new-entries` target.
    #[test]
    fn landed_ignores_a_same_key_file_in_a_sibling_collection_of_another_kind() {
        let p = P::new();
        p.checkout.write(
            "docs/boxes/residuals/readme.md",
            "---\nkind: box\ntitle: Residuals\n---\nThe box.\n",
        );
        // `other` sorts before `work`, declares only `note`, and has `CommitMode::Never`.
        p.collection("residuals/other", "note", "");
        p.collection("residuals/work", "residual", "commit: new-entries\n");
        p.commit_all();
        let stem = "2026-12-27-left-over";
        p.checkout
            .write(&format!("docs/boxes/residuals/other/{stem}.md"), "note\n");
        p.checkout.write(
            &format!("docs/boxes/residuals/work/{stem}.md"),
            "residual\n",
        );

        let targets = target_collections(p.checkout.path(), "residuals").unwrap();
        assert_eq!(targets[0].node().dir, "docs/boxes/residuals/other");
        assert_eq!(targets[1].node().dir, "docs/boxes/residuals/work");
        let rec = Recorder::none();
        let dir_in = |_: &Path, _: &str| -> Result<PathBuf, String> { unreachable!() };
        let place = Place {
            root: p.checkout.path(),
            cwd: p.checkout.path(),
            dir_in: &dir_in,
            rec: &rec,
            today: Utc::now().date_naive(),
        };
        let mut step = PromoteStep {
            place: &place,
            deadline: Instant::now() + TEST_BUDGET,
            lock_root: p.checkout.path().to_path_buf(),
            mover: Mover::RootView { caller: None },
            halt: None,
            branch_asked: true,
            waits: BTreeMap::new(),
            missing: Vec::new(),
            help: BTreeSet::new(),
            checkout: None,
        };
        assert_eq!(
            step.uncommitted_after_add(&targets, "residual", stem, 0, ""),
            Some(NOT_IN_GIT.to_string())
        );
        assert_eq!(
            step.missing,
            [format!("docs/boxes/residuals/work/{stem}.md")]
        );
    }

    // mutation: print the whole session id in the line of the promote step.
    #[tokio::test]
    async fn the_promote_line_names_the_session_by_its_first_eight_characters() {
        let p = P::new();
        p.collection("runtime/residuals", "residual", "");
        p.commit_all();
        p.add(
            "0a1b2c3d-1111-2222-3333-444455556666",
            "residual",
            "Left over",
        )
        .await;
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(lines, ["scratch: 0a1b2c3d: promoted 1, left open 0"]);
    }

    // mutation: mark the source on any duplicate title, without the provenance line of this entry.
    #[tokio::test]
    async fn a_duplicate_title_without_this_entrys_provenance_leaves_the_source_open() {
        let p = P::new();
        p.collection("runtime/residuals", "residual", "");
        p.commit_all();
        let key = p.add("gone-1", "residual", "Left over").await;
        let source = std::fs::read(p.entry_path("gone-1", &key)).unwrap();
        // The same title, filed by hand; and one that names another entry of the session.
        let name = file_residual(
            &p,
            "Left over",
            "Another body.\n\n**Promoted from:** scratch box of session gone-1, entry 2026-01-01-other\n",
        )
        .await;
        let target = p
            .checkout
            .path()
            .join("docs/boxes/runtime/residuals")
            .join(&name);
        let filed = std::fs::read(&target).unwrap();
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(
            lines,
            ["scratch: gone-1: promoted 0, left open 1 (residuals holds a live entry with this title)"]
        );
        assert_eq!(std::fs::read(p.entry_path("gone-1", &key)).unwrap(), source);
        assert_eq!(p.filed_names("runtime/residuals"), [name]);
        assert_eq!(std::fs::read(&target).unwrap(), filed);
    }

    // mutation: skip the probe; the add then builds the index on a thread that the budget cannot
    // cancel, and the root view outlasts the hook's 3000 ms.
    #[tokio::test]
    async fn a_cold_derived_index_leaves_the_entries_open_and_builds_nothing() {
        let p = P::new();
        p.collection("runtime/residuals", "residual", "");
        p.commit_all();
        let key = p.add("gone-1", "residual", "Left over").await;
        let codescout = p.checkout.path().join(".codescout");
        for file in std::fs::read_dir(&codescout).unwrap() {
            let file = file.unwrap().path();
            if file
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("derived.db")
            {
                std::fs::remove_file(file).unwrap();
            }
        }
        let started = Instant::now();
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(
            lines,
            ["scratch: gone-1: promoted 0, left open 1 (index cold)"]
        );
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "the step returns at once"
        );
        assert_eq!(p.status("gone-1", &key), "open");
        assert!(p.filed("runtime/residuals").is_empty());
        assert!(
            !crate::librarian::derived::schema::derived_catalog_in(p.checkout.path()).exists(),
            "nothing built the index"
        );
    }

    // mutation: wait on the write lock, or drop the probe; the step then blocks for the holder's
    // time or files under it.
    #[tokio::test]
    async fn a_held_write_lock_leaves_the_entries_open_and_the_step_returns_at_once() {
        let p = P::new();
        p.collection("runtime/residuals", "residual", "");
        p.commit_all();
        let first = p.add("a-1", "residual", "First").await;
        let second = p.add("b-2", "residual", "Second").await;
        let before = std::fs::read(p.entry_path("a-1", &first)).unwrap();
        let held = crate::cli::write_lock::take_at(
            p.checkout.path(),
            Duration::from_secs(1),
            "codescout:other add",
        )
        .await
        .unwrap();
        let started = Instant::now();
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        let took = started.elapsed();
        drop(held);
        assert!(took < Duration::from_millis(500), "{took:?}");
        assert_eq!(
            lines,
            [
                "scratch: a-1: promoted 0, left open 1 (write lock busy)",
                "scratch: b-2: promoted 0, left open 1 (write lock busy)",
            ]
        );
        assert_eq!(std::fs::read(p.entry_path("a-1", &first)).unwrap(), before);
        assert_eq!(p.status("b-2", &second), "open");
        assert!(p.filed_names("runtime/residuals").is_empty());
    }

    // mutation: the step files first and the commit step refuses, so the entry is closed in scratch
    // and its new file stays in a checkout nobody merges.
    #[tokio::test]
    async fn a_spent_branch_leaves_the_entries_open() {
        let p = P::new();
        p.collection("runtime/residuals", "residual", "commit: new-entries\n");
        p.commit_all();
        crate::cli::boxes::guard::tests::spend(p.checkout.path());
        let first = p.add("a-1", "residual", "First").await;
        let second = p.add("b-2", "residual", "Second").await;
        let left = |cause: &str| {
            ["a-1", "b-2"].map(|s| format!("scratch: {s}: promoted 0, left open 1 ({cause})"))
        };
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(lines, left("branch spent"));
        let roles = crate::cli::boxes::roles::ROLES_FILE;
        p.checkout.write(roles, "[branch\n");
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(lines, left("target branch unknown"));
        assert_eq!(p.status("a-1", &first), "open");
        assert_eq!(p.status("b-2", &second), "open");
        assert!(p.filed_names("runtime/residuals").is_empty());
        // On the target the next root view files both.
        std::fs::remove_file(p.checkout.path().join(roles)).unwrap();
        crate::cli::boxes::commit::Git::new(p.checkout.path())
            .run(&["checkout", "-q", "dev"], None)
            .unwrap();
        p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(p.status("a-1", &first), "promoted");
        assert_eq!(p.filed_names("runtime/residuals").len(), 2);
    }

    // mutation: drop the budget check; a spent budget then still files.
    #[tokio::test]
    async fn a_spent_budget_leaves_the_entries_open() {
        let p = P::new();
        p.collection("runtime/residuals", "residual", "");
        p.commit_all();
        let key = p.add("gone-1", "residual", "Left over").await;
        let before = std::fs::read(p.entry_path("gone-1", &key)).unwrap();
        let all = p
            .promote_within(None, &dead, &Recorder::none(), Duration::ZERO)
            .await;
        assert_eq!(
            promote_lines(&all, false),
            ["scratch: gone-1: promoted 0, left open 1 (time budget spent)"]
        );
        assert_eq!(std::fs::read(p.entry_path("gone-1", &key)).unwrap(), before);
        assert!(p.filed_names("runtime/residuals").is_empty());
    }

    // mutation: re-wrap `promote_entry` in `tokio::time::timeout(remaining, ...)` so an in-flight
    // filing is dropped mid-write when a short budget expires during the first entry.
    #[tokio::test]
    async fn an_in_flight_promotion_finishes_atomically_then_stops_before_the_next_entry() {
        let p = P::new();
        p.collection("runtime/residuals", "residual", "commit: new-entries\n");
        p.commit_all();
        let first = p.add("gone-1", "residual", "First residual").await;
        let second = p.add("gone-1", "residual", "Second residual").await;

        let boxes_dir = p.boxes();
        let rec = Recorder::none();
        let dir_in = |_: &Path, id: &str| Ok(boxes_dir.join(id));
        let place = Place {
            root: p.checkout.path(),
            cwd: p.checkout.path(),
            dir_in: &dir_in,
            rec: &rec,
            today: DateTime::<Utc>::from(p.now).date_naive(),
        };
        let scratch = Scratch {
            dir: &boxes_dir.join("gone-1"),
            id: "gone-1",
            own: false,
            json: false,
            today: place.today,
        };
        let loaded = scratch.load().unwrap();
        let lock_root = crate::cli::write_lock::lock_root_for(p.checkout.path(), p.checkout.path());
        let checkout = resident::checkout_id(p.checkout.path()).ok();
        // `branch_asked: true` skips the git branch check and `lock_root`/`checkout` are resolved
        // before `deadline` is sampled, so no subprocess runs before the entry-start budget check;
        // the short deadline is guaranteed non-zero at entry 1 start and expired after its commit.
        let mut step = PromoteStep {
            place: &place,
            deadline: Instant::now() + Duration::from_millis(50),
            lock_root,
            mover: Mover::RootView { caller: None },
            halt: None,
            branch_asked: true,
            waits: BTreeMap::new(),
            missing: Vec::new(),
            help: BTreeSet::new(),
            checkout,
        };
        let first_res = step.promote_one(&scratch, &loaded, &first).await;
        let second_res = step.promote_one(&scratch, &loaded, &second).await;
        assert_eq!(
            first_res,
            Ok(()),
            "started promotion must finish atomically"
        );
        assert_eq!(second_res, Err(BUDGET_SPENT.to_string()));
        assert_eq!(p.status("gone-1", &first), "promoted");
        assert_eq!(p.status("gone-1", &second), "open");
        assert_eq!(p.filed_names("runtime/residuals").len(), 1);
        assert_eq!(
            p.git(&["status", "--porcelain", "--", "docs/boxes"]).trim(),
            "",
            "promoted entry must be committed cleanly with no untracked orphan left behind"
        );
    }

    // mutation: name the session by the first eight characters of the owner id (`_codex-0`), which
    // every Codex session shares.
    #[test]
    fn the_lines_name_a_codex_session_by_its_thread() {
        let session = "_codex-01a2b3c4-0390-7111-a6b7-16a94c3e1111".to_string();
        let step = Promoted {
            session: session.clone(),
            promoted: 1,
            left: 0,
            causes: Vec::new(),
            help: BTreeSet::new(),
            missing: Vec::new(),
        };
        assert_eq!(
            promote_lines(&[step], false),
            ["scratch: codex:01a2b3c4: promoted 1, left open 0"]
        );
        let line = |action| {
            scratch_text(&[ScratchLine {
                session: session.clone(),
                open: 1,
                action,
            }])
        };
        let expires = NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
        assert_eq!(
            line(ScratchAction::Listed { expires }),
            format!("scratch: codex:01a2b3c4 1 open, expires 2026-12-27 (codescout box scratch --session {session} list)\n")
        );
        assert_eq!(
            line(ScratchAction::RemovedTerminal),
            "scratch: removed codex:01a2b3c4 (every entry was terminal)\n"
        );
    }

    // mutation: keep only the first cause of a box, count each cause once, drop the reason of the
    // refusal, or print it for each box.
    #[tokio::test]
    async fn each_cause_is_counted_and_a_refusal_gives_its_reason_once() {
        let p = P::new();
        p.collection("runtime/residuals", "residual", "");
        p.commit_all();
        // The checkout does not opt in to the derived index: the target refuses each entry.
        p.checkout.write(".gitignore", "/target/\n");
        p.git(&["commit", "-q", "-m", "opt out", "--", ".gitignore"]);
        p.add("a-1", "friction", "A no home").await;
        for title in ["B left", "C left"] {
            p.add("a-1", "residual", title).await;
        }
        p.add("b-2", "residual", "D left").await;
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(
            lines[..3],
            [
                "scratch: a-1: promoted 0, left open 3 (no target for kind friction: 1, residuals refused it: 2)",
                "scratch: b-2: promoted 0, left open 1 (residuals refused it)",
                &format!("scratch: {NO_FRICTION_TARGET}"),
            ]
        );
        assert_eq!(lines.len(), 4, "{lines:?}");
        assert!(
            lines[3].starts_with(
                "scratch: residuals refused it: this checkout has not opted in to the derived index"
            ) && lines[3].contains("`/.codescout/derived.db*`"),
            "{lines:?}"
        );
        assert!(!lines[3].contains('\n'), "{lines:?}");
        assert!(p.filed("runtime/residuals").is_empty());
    }

    // mutation: ask for the missing target of a fixed kind in place of the kind of the entry.
    #[tokio::test]
    async fn a_question_with_no_root_ledger_names_the_missing_ledger() {
        let p = P::new();
        p.commit_all();
        p.add("gone-1", "question", "Keep X?").await;
        assert_eq!(
            p.promote(None, &dead, &Recorder::none()).await,
            [
                "scratch: gone-1: promoted 0, left open 1 (no target for kind question)",
                "scratch: no target for question here: runtime/runtime is missing; make it with: codescout box new runtime --title Runtime, or codescout box scratch --session <id> promote <entry> --to <box>/<collection>",
            ]
        );
    }

    // mutation: keep the first line of a refusal only (its hint holds the fix), one reason per
    // target, no cap of the reasons, or no count of the ones left out.
    #[tokio::test]
    async fn each_reason_of_a_refusal_is_shown_with_its_hint() {
        let p = P::new();
        p.collection(
            "runtime/residuals",
            "residual",
            "fields:\n  source:\n    type: scalar\n    required: true\n",
        );
        p.collection(ROOT_LEDGER, "note", "");
        p.commit_all();
        p.add("a-1", "residual", "Left over").await;
        p.add("a-1", "question", "Keep X?").await;
        p.add("a-1", "ruling", "Use one lock").await;
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(lines.len(), 4, "{lines:?}");
        assert!(
            lines[1].starts_with("scratch: residuals refused it: ")
                && lines[1].contains("`--source <value>`"),
            "{lines:?}"
        );
        for (line, kind) in lines[2..].iter().zip(["question", "ruling"]) {
            assert!(
                line.starts_with("scratch: runtime/runtime refused it: ") && line.contains(kind),
                "{lines:?}"
            );
        }

        p.add("b-2", "friction", "No home").await;
        let all = p
            .promote_within(None, &dead, &Recorder::none(), TEST_BUDGET)
            .await;
        let root = p.checkout.path();
        let lines = step_lines(root, root, &all, false);
        assert_eq!(lines.len(), 6, "{lines:?}");
        assert_eq!(lines[2], format!("scratch: {NO_FRICTION_TARGET}"));
        assert_eq!(
            lines[5],
            "scratch: 1 more reasons (codescout box scratch --session <id> promote <entry> gives the one of an entry)"
        );
        let json = step_lines(root, root, &all, true);
        assert_eq!(json[2..5], lines[2..5]);
        assert!(json[5].contains("ruling"), "{json:?}");
        assert_eq!(json.len(), 6, "{json:?}");
    }

    // mutation: drop the cap of the lines of boxes left open, cap the JSON too, or cap the boxes
    // whose entries were all promoted.
    #[tokio::test]
    async fn the_lines_of_boxes_left_open_are_capped_and_counted() {
        let p = P::new();
        p.collection("runtime/residuals", "residual", "");
        p.commit_all();
        for n in 1..=5 {
            p.add(&format!("f-{n}"), "friction", "No home").await;
        }
        p.add("r-1", "residual", "Has a home").await;
        let all = p
            .promote_within(None, &dead, &Recorder::none(), TEST_BUDGET)
            .await;
        assert_eq!(
            promote_lines(&all, false),
            [
                "scratch: f-1: promoted 0, left open 1 (no target for kind friction)",
                "scratch: f-2: promoted 0, left open 1 (no target for kind friction)",
                "scratch: f-3: promoted 0, left open 1 (no target for kind friction)",
                "scratch: r-1: promoted 1, left open 0",
                "scratch: 2 more boxes with entries left open (codescout box --json)",
            ]
        );
        let json = promote_lines(&all, true);
        assert_eq!(json.len(), 6, "{json:?}");
        assert_eq!(
            json[4],
            "scratch: f-5: promoted 0, left open 1 (no target for kind friction)"
        );
    }

    // mutation: remove the box or write the log from the promote step; `sweep_one` then finds no
    // box to list.
    #[tokio::test]
    async fn a_dead_friction_with_no_frictions_collection_is_then_listed_by_the_sweep() {
        let p = P::new();
        p.commit_all();
        let key = p.add("gone-1", "friction", "No home").await;
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(
            lines,
            [
                "scratch: gone-1: promoted 0, left open 1 (no target for kind friction)",
                &format!("scratch: {NO_FRICTION_TARGET}"),
            ]
        );
        assert_eq!(p.status("gone-1", &key), "open");
        let swept = report_and_expire(&p.boxes(), None, &dead, p.now);
        assert_eq!(swept.len(), 1, "{swept:?}");
        assert_eq!(swept[0].open, 1);
        assert!(
            matches!(swept[0].action, ScratchAction::Listed { .. }),
            "{swept:?}"
        );
        assert!(!p.boxes().join(EXPIRED_LOG).exists());
    }

    // mutation: count or skip a plan in the promote step, or let the sweep list a box whose only
    // open entry is a plan after the step promoted the rest.
    #[tokio::test]
    async fn a_plan_next_to_a_dead_friction_does_not_stop_its_promotion() {
        let p = P::new();
        p.collection(
            "quality/frictions",
            "friction",
            &format!("commit: batched\n{SEVERITY}"),
        );
        p.commit_all();
        let plan = p.add("gone-1", "plan", "Plan of this session").await;
        let friction = p.add("gone-1", "friction", "A retry").await;
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(lines, ["scratch: gone-1: promoted 1, left open 0"]);
        assert_eq!(p.status("gone-1", &friction), "promoted");
        assert_eq!(p.status("gone-1", &plan), "open");
        assert_eq!(p.filed("quality/frictions").len(), 1);
        // The mark of the friction changed a file of the box: the same view leaves it alone (the
        // one-hour guard), and a view an hour later finds a plan and terminal entries only: the box
        // stays, unlisted, for its 14 days.
        let same_view = report_and_expire(&p.boxes(), None, &dead, p.now);
        assert!(same_view.is_empty(), "{same_view:?}");
        p.age("gone-1");
        let later = report_and_expire(&p.boxes(), None, &dead, p.now);
        assert!(later.is_empty(), "{later:?}");
        assert!(p.boxes().join("gone-1").is_dir());
    }

    #[test]
    fn unanchor_matches_hand_edited_non_normalized_anchor_targets() {
        let body = "Plan body.\n\n**Anchor:** `./src/db.rs`\n**Anchor:** `src/auth.rs#verify`\n";
        let empty_rels = crate::librarian::kg::hydrate::PreparedRelationEdits::default();
        let updated =
            apply_scratch_anchors_and_relations(body, &[], &["src/db.rs".to_owned()], &empty_rels)
                .unwrap();
        assert!(!updated.contains("src/db.rs"), "{updated}");
        assert!(
            updated.contains("**Anchor:** `src/auth.rs#verify`"),
            "{updated}"
        );
    }

    // mutation: count a box with no friction or residual open as a line.
    #[tokio::test]
    async fn a_box_with_only_other_kinds_open_gives_no_line() {
        let p = P::new();
        p.collection("runtime/residuals", "residual", "");
        p.commit_all();
        let note = p.add("gone-1", "note", "A note").await;
        let todo = p.add("gone-1", "todo", "A todo").await;
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert!(lines.is_empty(), "{lines:?}");
        assert_eq!(p.status("gone-1", &note), "open");
        assert_eq!(p.status("gone-1", &todo), "open");
    }

    // mutation: leave `**Promoted from:**` in the last child during `file_split`, or fail to
    // commit/record the index and all split children when promoting into an `entry_cap` target.
    #[tokio::test]
    async fn a_split_promotion_into_a_capped_target_puts_provenance_on_the_index_and_settles() {
        let split_body = format!(
            "Intro.\n\n## Alpha part\n\n{}\n\n## Beta part\n\n{}\n",
            "alpha ".repeat(35),
            "beta ".repeat(35)
        );

        // Part A: `commit: new-entries` with `entry_cap: 350`.
        let p = P::new();
        p.collection(
            "runtime/residuals",
            "residual",
            "commit: new-entries\nentry_cap: 350\n",
        );
        p.commit_all();
        let out = p
            .call(
                "gone-1",
                &[
                    "add",
                    "--kind",
                    "residual",
                    "--title",
                    "Big residual",
                    "--text",
                    "body",
                    "-",
                ],
                &split_body,
            )
            .await;
        let key = out.stdout.lines().next().unwrap().to_string();

        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(lines, ["scratch: gone-1: promoted 1, left open 0"]);
        assert_eq!(p.status("gone-1", &key), "promoted");
        let names = p.filed_names("runtime/residuals");
        assert_eq!(names.len(), 3, "index + 2 children: {names:?}");
        assert_eq!(
            in_head(&p, "runtime/residuals").len(),
            4,
            "readme + index + 2 children must all be in HEAD"
        );
        let dir = p.checkout.path().join("docs/boxes/runtime/residuals");
        let index_name = names.iter().find(|n| n.contains("big-residual")).unwrap();
        let index_text = std::fs::read_to_string(dir.join(index_name)).unwrap();
        assert!(
            carries_promoted_from(&index_text, "gone-1", &key),
            "parent index entry must carry Promoted from: {index_text}"
        );
        for child_name in names.iter().filter(|n| *n != index_name) {
            let child_text = std::fs::read_to_string(dir.join(child_name)).unwrap();
            assert!(
                !child_text.contains("**Promoted from:**"),
                "child entry must not carry Promoted from: {child_text}"
            );
            assert!(child_text.contains("**Part of:**"), "{child_text}");
        }

        // Part B: `commit: batched` with `entry_cap: 350` and a caller session (batch records).
        let p2 = P::new();
        p2.collection(
            "quality/frictions",
            "friction",
            &format!("commit: batched\nentry_cap: 350\n{SEVERITY}"),
        );
        p2.commit_all();
        let out2 = p2
            .call(
                "gone-1",
                &[
                    "add",
                    "--kind",
                    "friction",
                    "--title",
                    "Big friction",
                    "--text",
                    "body",
                    "-",
                ],
                &split_body,
            )
            .await;
        let key2 = out2.stdout.lines().next().unwrap().to_string();
        let caller = Recorder::new(Some("caller-1".to_string()), None);
        let lines2 = p2.promote(Some("caller-1"), &dead, &caller).await;
        assert_eq!(lines2, ["scratch: gone-1: promoted 1, left open 0"]);
        assert_eq!(p2.status("gone-1", &key2), "promoted");
        let names2 = p2.filed_names("quality/frictions");
        assert_eq!(names2.len(), 3, "index + 2 children: {names2:?}");
        for name in &names2 {
            let rel = format!("docs/boxes/quality/frictions/{name}");
            assert!(
                covered_by_batch_record(p2.checkout.path(), &rel),
                "every split file must have an eligible batch record: {rel}"
            );
        }
    }

    // mutation: check only the index entry in `entry_unsettled` (leaving split children unchecked),
    // or bury `**Promoted from:**` in the last child so `filed_before` misses the index entry.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_refused_split_promotion_stays_open_until_index_and_all_children_are_committed() {
        use std::os::unix::fs::PermissionsExt;

        let split_body = format!(
            "Intro.\n\n## First part\n\n{}\n\n## Second part\n\n{}\n",
            "first ".repeat(35),
            "second ".repeat(35)
        );
        let p = P::new();
        p.collection(
            "runtime/residuals",
            "residual",
            "commit: new-entries\nentry_cap: 350\n",
        );
        p.commit_all();
        let hooks = tempfile::tempdir().unwrap();
        let pre_commit = hooks.path().join("pre-commit");
        std::fs::write(&pre_commit, "#!/bin/sh\necho 'blocked' >&2\nexit 1\n").unwrap();
        std::fs::set_permissions(&pre_commit, std::fs::Permissions::from_mode(0o755)).unwrap();
        p.git(&["config", "core.hooksPath", hooks.path().to_str().unwrap()]);
        p.git(&["config", "commit.gpgsign", "false"]);

        let out = p
            .call(
                "gone-1",
                &[
                    "add",
                    "--kind",
                    "residual",
                    "--title",
                    "Split residual",
                    "--text",
                    "body",
                    "-",
                ],
                &split_body,
            )
            .await;
        let key = out.stdout.lines().next().unwrap().to_string();

        // Attempt 1: files index + 2 children; pre-commit hook refuses; source stays open.
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(
            lines,
            ["scratch: gone-1: promoted 0, left open 1 (not committed: git commit refused: pre-commit hook)"]
        );
        assert_eq!(p.status("gone-1", &key), "open");
        let names = p.filed_names("runtime/residuals");
        assert_eq!(names.len(), 3, "{names:?}");
        let all_rels: Vec<String> = names
            .iter()
            .map(|n| format!("docs/boxes/runtime/residuals/{n}"))
            .collect();

        // Attempt 2: `filed_before` recognizes the split index entry, files no duplicate, and
        // lists ALL 3 split files in the commit command.
        let lines2 = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(lines2, not_in_git_lines(1, &all_rels.join(" ")));
        assert_eq!(p.status("gone-1", &key), "open");
        assert_eq!(p.filed_names("runtime/residuals"), names);

        // Remove the hook and commit ONLY the parent index entry (leaving both children untracked).
        std::fs::remove_file(&pre_commit).unwrap();
        let index_rel = all_rels
            .iter()
            .find(|r| r.contains("split-residual"))
            .unwrap()
            .clone();
        let child_rels: Vec<String> = all_rels
            .iter()
            .filter(|r| **r != index_rel)
            .cloned()
            .collect();
        assert_eq!(child_rels.len(), 2);
        p.git(&["add", "--", &index_rel]);
        p.git(&["commit", "-q", "-m", "commit index only", "--", &index_rel]);

        // Attempt 3: index is in HEAD, but children are still untracked -> MUST stay unsettled!
        let lines3 = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(lines3, not_in_git_lines(1, &child_rels.join(" ")));
        assert_eq!(p.status("gone-1", &key), "open");
        assert_eq!(p.filed_names("runtime/residuals"), names);

        // Commit only the first child -> second child is still untracked -> MUST stay unsettled!
        p.git(&["add", "--", &child_rels[0]]);
        p.git(&[
            "commit",
            "-q",
            "-m",
            "commit first child only",
            "--",
            &child_rels[0],
        ]);
        let lines4 = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(lines4, not_in_git_lines(1, &child_rels[1]));
        assert_eq!(p.status("gone-1", &key), "open");

        // Commit the remaining child via the printed command -> next view settles and closes source.
        run_printed(&p, &lines4);
        let lines5 = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(lines5, ["scratch: gone-1: promoted 1, left open 0"]);
        assert_eq!(p.status("gone-1", &key), "promoted");
        assert_eq!(p.filed_names("runtime/residuals"), names);
        assert_eq!(in_head(&p, "runtime/residuals").len(), 4);
    }

    // mutation: check only `last.post == work` in `covered_by_batch_record` instead of
    // `batch::judge(...) == Verdict::Eligible` (uncommitted readmes on batched targets are checked
    // separately by `flush`), or ignore an unrecorded edit on a target entry (or split child) after
    // a recorded batched write.
    #[tokio::test]
    async fn covered_by_batch_record_rejects_unrecorded_edits_broken_chains_and_holds() {
        let p = P::new();
        p.collection(
            "quality/frictions",
            "friction",
            &format!("commit: batched\n{SEVERITY}"),
        );
        p.commit_all();
        let key = p.add("gone-1", "friction", "Recorded retry").await;

        // File into the batched target with a caller session (writes `.jsonl` record), leaving the
        // scratch source open to test subsequent `filed_before` + `entry_unsettled` behavior.
        let caller = Recorder::new(Some("caller-1".to_string()), None);
        let dir_in = |_: &Path, id: &str| Ok(p.boxes().join(id));
        let place = Place {
            root: p.checkout.path(),
            cwd: p.checkout.path(),
            dir_in: &dir_in,
            rec: &caller,
            today: DateTime::<Utc>::from(p.now).date_naive(),
        };
        let scratch = Scratch {
            dir: &p.boxes().join("gone-1"),
            id: "gone-1",
            own: false,
            json: false,
            today: place.today,
        };
        let loaded = scratch.load().unwrap();
        let found = scratch.entry(&loaded, &key).unwrap();
        let (filed, _) = scratch
            .file_in_target(
                &found,
                "quality/frictions",
                "friction",
                &[],
                &place,
                Mover::RootView {
                    caller: Some("caller-1"),
                },
            )
            .await
            .unwrap();
        assert_eq!(filed.code, 0, "{filed:?}");
        let names = p.filed_names("quality/frictions");
        assert_eq!(names.len(), 1, "{names:?}");
        let rel = format!("docs/boxes/quality/frictions/{}", names[0]);
        assert!(
            covered_by_batch_record(p.checkout.path(), &rel),
            "freshly recorded batched entry must be covered"
        );

        // 1. Unrecorded edit after the recorded batched entry -> `covered_by_batch_record` is
        //    false, and the root view treats the entry as unsettled (does NOT close scratch).
        let target_path = p.checkout.path().join(&rel);
        let original = std::fs::read_to_string(&target_path).unwrap();
        std::fs::write(&target_path, format!("{original}\nUnrecorded edit.\n")).unwrap();
        assert!(
            !covered_by_batch_record(p.checkout.path(), &rel),
            "unrecorded edit must make covered_by_batch_record return false"
        );
        let lines = p.promote(Some("caller-1"), &dead, &caller).await;
        assert_eq!(lines, not_in_git_lines(1, &rel));
        assert_eq!(p.status("gone-1", &key), "open");

        // Restore original bytes -> eligible again.
        std::fs::write(&target_path, &original).unwrap();
        assert!(covered_by_batch_record(p.checkout.path(), &rel));

        // 2. Publish hold on the recording session -> `batch::judge` returns Stuck -> NOT covered.
        let head = p.git(&["rev-parse", "HEAD"]).trim().to_string();
        p.git(&["update-ref", "refs/holds/caller-1", &head]);
        assert!(
            !covered_by_batch_record(p.checkout.path(), &rel),
            "held session must make covered_by_batch_record return false"
        );
        p.git(&["update-ref", "-d", "refs/holds/caller-1"]);
        assert!(covered_by_batch_record(p.checkout.path(), &rel));

        // 3. Broken chain (`rec2.pre != rec1.post`, even though `work == rec2.post`) -> NOT covered.
        let edited_blob = {
            std::fs::write(&target_path, format!("{original}\nSecond edit.\n")).unwrap();
            batch::blob_read(p.checkout.path(), &rel).unwrap()
        };
        let gap_rec = batch::BatchRecord {
            box_key: "quality/frictions".into(),
            path: rel.clone(),
            verb: "edit".into(),
            pre: batch::Blob::Id("0000000000000000000000000000000000000001".into()),
            post: edited_blob,
            session: "caller-1".into(),
            pid: None,
            at: batch::record_time(SystemTime::now() + Duration::from_secs(60)),
        };
        batch::record_write(p.checkout.path(), &gap_rec).unwrap();
        assert!(
            !covered_by_batch_record(p.checkout.path(), &rel),
            "broken chain must make covered_by_batch_record return false even when work == last.post"
        );
        let lines_gap = p.promote(Some("caller-1"), &dead, &caller).await;
        assert_eq!(lines_gap, not_in_git_lines(1, &rel));
        assert_eq!(p.status("gone-1", &key), "open");

        // Once committed by hand, the root view settles and closes the scratch entry.
        run_printed(&p, &lines_gap);
        let lines_done = p.promote(Some("caller-1"), &dead, &caller).await;
        assert_eq!(lines_done, ["scratch: gone-1: promoted 1, left open 0"]);
        assert_eq!(p.status("gone-1", &key), "promoted");
    }

    // mutation: check only the index entry's batch record and ignore an unrecorded edit on a split
    // child entry in a batched target.
    #[tokio::test]
    async fn an_unrecorded_edit_on_a_batched_split_child_keeps_the_source_unsettled() {
        let split_body = format!(
            "Intro.\n\n## Alpha child\n\n{}\n\n## Beta child\n\n{}\n",
            "alpha ".repeat(35),
            "beta ".repeat(35)
        );
        let p = P::new();
        p.collection(
            "quality/frictions",
            "friction",
            &format!("commit: batched\nentry_cap: 350\n{SEVERITY}"),
        );
        p.commit_all();
        let out = p
            .call(
                "gone-1",
                &[
                    "add",
                    "--kind",
                    "friction",
                    "--title",
                    "Split batched",
                    "--text",
                    "body",
                    "-",
                ],
                &split_body,
            )
            .await;
        let key = out.stdout.lines().next().unwrap().to_string();

        // File into the batched target without closing scratch, then tamper with one split child.
        let caller = Recorder::new(Some("caller-1".to_string()), None);
        let dir_in = |_: &Path, id: &str| Ok(p.boxes().join(id));
        let place = Place {
            root: p.checkout.path(),
            cwd: p.checkout.path(),
            dir_in: &dir_in,
            rec: &caller,
            today: DateTime::<Utc>::from(p.now).date_naive(),
        };
        let scratch = Scratch {
            dir: &p.boxes().join("gone-1"),
            id: "gone-1",
            own: false,
            json: false,
            today: place.today,
        };
        let loaded = scratch.load().unwrap();
        let found = scratch.entry(&loaded, &key).unwrap();
        let (filed, _) = scratch
            .file_in_target(
                &found,
                "quality/frictions",
                "friction",
                &[],
                &place,
                Mover::RootView {
                    caller: Some("caller-1"),
                },
            )
            .await
            .unwrap();
        assert_eq!(filed.code, 0, "{filed:?}");

        let names = p.filed_names("quality/frictions");
        assert_eq!(names.len(), 3, "{names:?}");
        let child_name = names
            .iter()
            .find(|n| n.contains("beta-child"))
            .unwrap()
            .clone();
        let child_rel = format!("docs/boxes/quality/frictions/{child_name}");
        let child_path = p.checkout.path().join(&child_rel);
        let child_orig = std::fs::read_to_string(&child_path).unwrap();
        std::fs::write(&child_path, format!("{child_orig}\nUnrecorded edit.\n")).unwrap();

        // Root view must leave the scratch entry open and name ONLY the edited child as unsettled
        // (index and the other child are still covered by eligible batch records).
        let lines = p.promote(Some("caller-1"), &dead, &caller).await;
        assert_eq!(lines, not_in_git_lines(1, &child_rel));
        assert_eq!(p.status("gone-1", &key), "open");

        // Committing the edited child settles the whole split entry (index + other child are
        // eligible in the batch records, and the edited child is now in HEAD).
        run_printed(&p, &lines);
        let lines2 = p.promote(Some("caller-1"), &dead, &caller).await;
        assert_eq!(lines2, ["scratch: gone-1: promoted 1, left open 0"]);
        assert_eq!(p.status("gone-1", &key), "promoted");
    }

    // mutation: require `**Part of:**` on every split child in a capped collection so an
    // interrupted split (child exists on disk without back-link) is silently skipped and settles
    // prematurely; or silently skip a deleted/missing split child instead of keeping the source
    // open with `split child missing` and no broken `git add` command.
    #[tokio::test]
    async fn an_interrupted_or_missing_split_child_never_settles_prematurely() {
        let p = P::new();
        p.collection(
            "runtime/residuals",
            "residual",
            "commit: new-entries\nentry_cap: 350\n",
        );
        p.commit_all();
        let key = p.add("gone-1", "residual", "Interrupted split").await;

        let dir = "docs/boxes/runtime/residuals";
        let index_rel = format!("{dir}/2026-12-27-interrupted-split.md");
        let child_a_rel = format!("{dir}/2026-12-27-part-a.md");
        let child_b_rel = format!("{dir}/2026-12-27-part-b.md");

        // Simulate a split interrupted after writing the index (with `## Parts` and
        // `**Promoted from:**`) and before rewriting the children with `**Part of:**`: child A
        // exists on disk without `**Part of:**`, child B also exists without `**Part of:**`.
        p.checkout.write(
            &child_a_rel,
            "---\nkind: entry\ntitle: Part A\nentry_kind: residual\nstatus: open\ncreated: 2026-12-27\nstatus_since: 2026-12-27\n---\nBody A.\n",
        );
        p.checkout.write(
            &child_b_rel,
            "---\nkind: entry\ntitle: Part B\nentry_kind: residual\nstatus: open\ncreated: 2026-12-27\nstatus_since: 2026-12-27\n---\nBody B.\n",
        );
        p.checkout.write(
            &index_rel,
            &format!(
                "---\nkind: entry\ntitle: Interrupted split\nentry_kind: residual\nstatus: open\ncreated: 2026-12-27\nstatus_since: 2026-12-27\n---\nIntro.\n\n## Parts\n\n- [[2026-12-27-part-a]] Part A\n- [[2026-12-27-part-b]] Part B\n\n{}\n",
                promoted_from("gone-1", &key)
            ),
        );
        // Commit ONLY the index entry to HEAD; both unlinked children remain untracked.
        p.git(&["add", "--", &index_rel]);
        p.git(&["commit", "-q", "-m", "index only", "--", &index_rel]);

        // Case 1: unlinked children exist on disk -> MUST NOT be skipped; commit command names both.
        let lines = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(
            lines,
            not_in_git_lines(1, &format!("{child_a_rel} {child_b_rel}"))
        );
        assert_eq!(p.status("gone-1", &key), "open");

        // Case 2: child B is deleted from disk -> MUST stay open with `split child missing` naming
        // child B, and MUST NOT emit a broken `git add` command for the nonexistent path.
        std::fs::remove_file(p.checkout.path().join(&child_b_rel)).unwrap();
        let lines_missing = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(
            lines_missing,
            [
                "scratch: gone-1: promoted 0, left open 1 (split child missing)",
                &format!("scratch: split child missing: {child_b_rel}"),
            ]
        );
        assert!(
            !lines_missing.iter().any(|l| l.contains("git add")),
            "must not emit a broken git add command: {lines_missing:?}"
        );
        assert_eq!(p.status("gone-1", &key), "open");

        // Restore child B and commit both children -> now the entry settles cleanly.
        p.checkout.write(
            &child_b_rel,
            "---\nkind: entry\ntitle: Part B\nentry_kind: residual\nstatus: open\ncreated: 2026-12-27\nstatus_since: 2026-12-27\n---\nBody B.\n",
        );
        p.git(&["add", "--", &child_a_rel, &child_b_rel]);
        p.git(&[
            "commit",
            "-q",
            "-m",
            "commit children",
            "--",
            &child_a_rel,
            &child_b_rel,
        ]);
        let lines_done = p.promote(None, &dead, &Recorder::none()).await;
        assert_eq!(lines_done, ["scratch: gone-1: promoted 1, left open 0"]);
        assert_eq!(p.status("gone-1", &key), "promoted");
    }
}
