//! The read verbs of a box: `list`, `show` and `find`, and what they share: the rows of a box with
//! their liveness ([`rows`]), the resolution of an entry from a key or title fragment
//! ([`resolve`]) and the one-line clip of a title. They read the folder of the collection through
//! `load_collection_lenient` and the entry files in it, so they need no catalog, no server and no
//! Python. An entry file that cannot be read does not close the box: it is named, with its reason.

use std::path::Path;

use anyhow::{Context, Result};
use serde_json::json;

use super::core::CORE;
use super::not_done;
use crate::cli::hot_view::Outcome;
use crate::librarian::frontmatter;
use crate::librarian::lifecycle::collection::{load_collection_lenient, LoadedCollection, Unread};
use crate::librarian::lifecycle::schema::StatusClass;
use crate::librarian::lifecycle::tree::EntryNode;
use crate::memory::intent::boxes::{entry_section_heading, normalise};
use crate::tools::file_summary::{extract_markdown_section, parse_all_headings, HeadingQuery};

/// The longest title a `list` line shows, in characters, the `…` that marks a cut included.
const TITLE_CLIP: usize = 100;
/// The most entries a refusal to choose lists.
const TIE_LIST: usize = 8;
/// The most headings a `show` line lists, a miss and a missing `Now` section alike.
const HEADING_LIST: usize = 40;
/// The longest matching line a `find` hit shows, in characters, the `…` that marks a cut included.
const MATCH_CLIP: usize = 120;
/// The longest path an unread-file line shows, in characters, the `…` that marks a cut included.
pub(crate) const UNREAD_PATH_CLIP: usize = 200;

/// One entry of a box and whether it is live.
pub struct Row<'a> {
    pub node: &'a EntryNode,
    /// Not archived, and its status class is not `terminal`.
    pub live: bool,
}

/// The entries of the collection folder, live and archived, newest `created` first and the key as
/// the tie-break. An entry file that does not parse is not here: `CollectionNode::unparsed`
/// names it.
pub fn rows(loaded: &LoadedCollection) -> Vec<Row<'_>> {
    let node = loaded.node();
    let mut rows: Vec<Row<'_>> = node
        .entries
        .iter()
        .map(|entry| Row {
            node: entry,
            live: !entry.archived
                && node.schema.statuses.get(&entry.meta.status) != Some(&StatusClass::Terminal),
        })
        .collect();
    rows.sort_by(|a, b| {
        b.node
            .meta
            .created
            .cmp(&a.node.meta.created)
            .then_with(|| a.node.key.cmp(&b.node.key))
    });
    rows
}

/// The usage line of the core verb `verb`, from the table that the card and `help` are built on.
fn usage(verb: &str) -> &'static str {
    CORE.iter().find(|v| v.name == verb).map_or("", |v| v.usage)
}
/// `args` without any `--json`, and whether the caller asked for JSON: `json`, or a `--json` found
/// among `args`. The parser takes every token after the first value of a verb as a value, so
/// `find x --json`, `list --all --json` and `show <entry> --full --json` bring the flag here.
pub(super) fn without_json(args: &[String], json: bool) -> (Vec<String>, bool) {
    let rest: Vec<String> = args.iter().filter(|a| *a != "--json").cloned().collect();
    let json = json || rest.len() != args.len();
    (rest, json)
}

/// `text` on one line (every control character, newline and tab included, and the Unicode line and
/// paragraph separators U+2028 and U+2029, which line-based readers split on, become a space) and
/// cut to [`TITLE_CLIP`] characters with `…`.
pub(crate) fn clipped(text: &str) -> String {
    clipped_to(text, TITLE_CLIP)
}

/// `text` on one line, as [`clipped`], and cut to `max` characters with `…`.
pub(crate) fn clipped_to(text: &str, max: usize) -> String {
    let flat: String = text
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') {
                ' '
            } else {
                c
            }
        })
        .collect();
    if flat.chars().count() <= max {
        return flat;
    }
    let mut cut: String = flat.chars().take(max - 1).collect();
    cut.push('…');
    cut
}
/// The files of `node().unparsed` that `loaded.unread` does not name: an unread file is in both
/// lists, and the read verbs say it once, with its reason, as unread.
pub(crate) fn unparsed_only(loaded: &LoadedCollection) -> Vec<&String> {
    loaded
        .node()
        .unparsed
        .iter()
        .filter(|path| !loaded.unread.iter().any(|u| &u.rel_path == *path))
        .collect()
}

/// The `unread` array of a `--json` answer: `{path, reason}` per file.
pub(crate) fn unread_json(unread: &[Unread]) -> Vec<serde_json::Value> {
    unread
        .iter()
        .map(|u| json!({"path": u.rel_path, "reason": u.reason}))
        .collect()
}

/// `<path>: <reason>` of an unread file, on one line.
fn unread_line(file: &Unread) -> String {
    format!(
        "{}: {}",
        clipped_to(&file.rel_path, UNREAD_PATH_CLIP),
        clipped(&file.reason)
    )
}

/// The unread file that `wanted` names: the file name without `.md` (the entry's key) equal to it
/// in lowercase when `whole` is set, holding it otherwise. The first in path order.
fn unread_named<'a>(unread: &'a [Unread], wanted: &str, whole: bool) -> Option<&'a Unread> {
    let fragment = wanted.trim().to_lowercase();
    if fragment.is_empty() {
        return None;
    }
    unread.iter().find(|u| {
        let name = u.rel_path.rsplit('/').next().unwrap_or(&u.rel_path);
        let stem = name.strip_suffix(".md").unwrap_or(name).to_lowercase();
        if whole {
            stem == fragment
        } else {
            stem.contains(&fragment)
        }
    })
}

/// The refusal for `wanted` naming the entry file `file`, which the box cannot read.
fn unread_refusal(wanted: &str, file: &Unread) -> String {
    format!(
        "{wanted:?} names the entry file {}, which cannot be read ({}); the other entries of the box can be shown",
        clipped_to(&file.rel_path, UNREAD_PATH_CLIP),
        clipped(&file.reason)
    )
}

/// The entry that `wanted` names. The first of four rules with a match decides: the key equal to
/// it; the key holding it; the normalised title equal to it normalised; the normalised title
/// holding it normalised. Under the deciding rule one live match wins over archived and terminal
/// ones, and two matches of the same liveness are a refusal that lists up to [`TIE_LIST`] of them.
/// Every refusal is one line; `key` is the box's key, which the refusals that point at `list --all`
/// print.
pub fn resolve<'a>(rows: &'a [Row<'a>], wanted: &str, key: &str) -> Result<&'a Row<'a>, String> {
    if wanted.trim().is_empty() {
        return Err(format!(
            "name an entry: a key, or a fragment of a key or a title; the box has {} entries, \
             list them with `codescout box {key} list --all`",
            rows.len()
        ));
    }
    match matching_pool(rows, wanted) {
        Some(pool) => match pool.as_slice() {
            [one] => Ok(one),
            many => Err(tie(wanted, many)),
        },
        None => Err(format!(
            "no entry matches {wanted:?} among the {} searched (live, terminal and archived); \
             list them with `codescout box {key} list --all`",
            rows.len()
        )),
    }
}

/// The entries that the deciding rule of [`resolve`] matches for `wanted`, live ones only when
/// there is one: `None` when no rule matches (or `wanted` is empty). One entry is the answer, more
/// are a tie.
fn matching_pool<'a>(rows: &'a [Row<'a>], wanted: &str) -> Option<Vec<&'a Row<'a>>> {
    // A key is lowercase letters, digits and dashes, so a fragment of one is read in lowercase.
    let fragment = wanted.trim().to_lowercase();
    let title = normalise(wanted);
    if fragment.is_empty() {
        return None;
    }
    let fits = |rule: usize, row: &Row<'_>| -> bool {
        let entry_key = row.node.key.as_str();
        match rule {
            0 => entry_key == fragment,
            1 => entry_key.contains(&fragment),
            // A text with no letter or digit normalises to nothing, which every title holds.
            2 => !title.is_empty() && normalise(&row.node.meta.title) == title,
            _ => !title.is_empty() && normalise(&row.node.meta.title).contains(&title),
        }
    };
    for rule in 0..4 {
        let hits: Vec<&'a Row<'a>> = rows.iter().filter(|row| fits(rule, row)).collect();
        if hits.is_empty() {
            continue;
        }
        let live: Vec<&'a Row<'a>> = hits.iter().copied().filter(|row| row.live).collect();
        return Some(if live.is_empty() { hits } else { live });
    }
    None
}

/// The refusal for `wanted` fitting `many` entries equally well.
fn tie(wanted: &str, many: &[&Row<'_>]) -> String {
    let shown: Vec<String> = many
        .iter()
        .take(TIE_LIST)
        .map(|row| format!("{}  {}", row.node.key, clipped(&row.node.meta.title)))
        .collect();
    let more = match many.len().saturating_sub(TIE_LIST) {
        0 => String::new(),
        n => format!("; and {n} more"),
    };
    format!(
        "{wanted:?} fits {} entries equally well: {}{more}; name one by its whole key",
        many.len(),
        shown.join("; ")
    )
}

/// What `list` was asked for.
struct ListArgs {
    status: Option<String>,
    all: bool,
}

/// The arguments after `list`, or the reason one is refused.
fn list_args(args: &[String]) -> Result<ListArgs, String> {
    let mut out = ListArgs {
        status: None,
        all: false,
    };
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--all" => out.all = true,
            "--status" => match rest.next() {
                Some(word) => out.status = Some(word.clone()),
                None => {
                    return Err(format!(
                        "`--status` needs a status word; usage: {}",
                        usage("list")
                    ))
                }
            },
            other => match other.strip_prefix("--status=") {
                Some(word) => out.status = Some(word.to_string()),
                None => {
                    return Err(format!(
                        "`list` takes no argument {other:?}; usage: {}",
                        usage("list")
                    ))
                }
            },
        }
    }
    Ok(out)
}

/// `list`: the live entries of the box `key`, one line each, newest first, then a footer that
/// counts what is not shown and names the flag that shows it. `--status S` keeps one status (a
/// terminal one is shown when asked for by name; archived entries still need `--all`). An entry
/// file that does not parse is counted in the footer, which names `check`; an entry file that
/// cannot be read is counted and named there with its reason (and in `unread` of `--json`).
pub fn list(root: &Path, key: &str, args: &[String], json: bool) -> Result<Outcome> {
    let (args, json) = without_json(args, json);
    let opts = match list_args(&args) {
        Ok(opts) => opts,
        Err(why) => return Ok(not_done(json, &why)),
    };
    let loaded = load_collection_lenient(root, key)?;
    let node = loaded.node();
    if let Some(word) = &opts.status {
        if !node.schema.statuses.contains_key(word) {
            let declared: Vec<&str> = node.schema.statuses.keys().map(String::as_str).collect();
            return Ok(not_done(
                json,
                &format!(
                    "{word:?} is not a status of `{key}`; its statuses are {}",
                    declared.join(", ")
                ),
            ));
        }
    }
    let all = rows(&loaded);
    // What the box shows unless asked for more: live entries; by status, every entry not archived.
    let searched = |row: &Row<'_>| {
        opts.all
            || if opts.status.is_some() {
                !row.node.archived
            } else {
                row.live
            }
    };
    // The status asked for, when there is one: the rows of other statuses are not what `--all`
    // would add, so they are counted in neither hidden number.
    let of_status = |row: &Row<'_>| {
        opts.status
            .as_deref()
            .is_none_or(|word| row.node.meta.status == word)
    };
    let shown: Vec<&Row<'_>> = all
        .iter()
        .filter(|row| searched(row))
        .filter(|row| of_status(row))
        .collect();
    let live = all.iter().filter(|row| row.live).count();
    // A row that is not live and not archived is terminal.
    let hidden_terminal = all
        .iter()
        .filter(|row| of_status(row) && !searched(row) && !row.node.archived)
        .count();
    let hidden_archived = all
        .iter()
        .filter(|row| of_status(row) && !searched(row) && row.node.archived)
        .count();

    let stdout = if json {
        let entries: Vec<_> = shown
            .iter()
            .map(|row| {
                json!({
                    "key": row.node.key.as_str(),
                    "status": row.node.meta.status,
                    "title": row.node.meta.title,
                    "kind": row.node.meta.entry_kind,
                    "path": row.node.rel_path,
                    "archived": row.node.archived,
                })
            })
            .collect();
        let value = json!({
            "shown": true,
            "key": key,
            "entries": entries,
            "hidden": {"terminal": hidden_terminal, "archived": hidden_archived},
            "unparsed": unparsed_only(&loaded),
            "unread": unread_json(&loaded.unread),
        });
        format!("{value}\n")
    } else {
        let mut text = String::new();
        for row in &shown {
            text.push_str(&format!(
                "{}  {}  {}\n",
                row.node.key,
                row.node.meta.status,
                clipped(&row.node.meta.title)
            ));
        }
        if let (true, Some(word)) = (shown.is_empty(), &opts.status) {
            let searched_count = all.iter().filter(|row| searched(row)).count();
            text.push_str(&format!(
                "no entry has the status {word} among the {searched_count} entries searched"
            ));
            if hidden_archived > 0 {
                text.push_str(&format!(
                    "; --all searches the {hidden_archived} archived ones too"
                ));
            }
            text.push('\n');
        }
        let tail = if opts.all {
            "all shown".to_string()
        } else {
            format!(
                "{hidden_terminal} terminal and {hidden_archived} archived are not shown (--all)"
            )
        };
        text.push_str(&format!("{live} live of {} entries; {tail}\n", all.len()));
        let unparsed = unparsed_only(&loaded);
        if !unparsed.is_empty() {
            text.push_str(&format!(
                "{} files do not parse: codescout box {key} check\n",
                unparsed.len()
            ));
        }
        if !loaded.unread.is_empty() {
            let files = if loaded.unread.len() == 1 {
                "file"
            } else {
                "files"
            };
            text.push_str(&format!("{} {files} not read:\n", loaded.unread.len()));
            for file in &loaded.unread {
                text.push_str(&format!("  {}\n", unread_line(file)));
            }
        }
        text
    };
    Ok(Outcome { code: 0, stdout })
}
/// `show`: the entry of the box `key` that `args` names.
pub fn show(root: &Path, key: &str, args: &[String], json: bool) -> Result<Outcome> {
    let (args, json) = without_json(args, json);
    let opts = match show_args(&args) {
        Ok(opts) => opts,
        Err(why) => return Ok(not_done(json, &why)),
    };
    let loaded = load_collection_lenient(root, key)?;
    let all = rows(&loaded);
    // An entry file that was not read has no row. A name that is its whole key is refused as such
    // before any fragment of another entry's key is tried.
    if let Some(file) = unread_named(&loaded.unread, &opts.entry, true) {
        return Ok(not_done(json, &unread_refusal(&opts.entry, file)));
    }
    let row = match resolve(&all, &opts.entry, key) {
        Ok(row) => row,
        Err(why) => {
            // A fragment that fits no entry at all but fits an unread file is that file's. A tie
            // between entries stays a tie: the unread file does not hide it.
            if matching_pool(&all, &opts.entry).is_none() {
                if let Some(file) = unread_named(&loaded.unread, &opts.entry, false) {
                    return Ok(not_done(json, &unread_refusal(&opts.entry, file)));
                }
            }
            return Ok(not_done(json, &why));
        }
    };
    let node = row.node;
    let file = std::fs::read_to_string(root.join(&node.rel_path))
        .with_context(|| format!("cannot read the entry file {}", node.rel_path))?;
    let (_, body) = frontmatter::parse(&file)
        .with_context(|| format!("the frontmatter of {} does not parse", node.rel_path))?;
    let headings: Vec<String> = parse_all_headings(body)
        .into_iter()
        .map(|h| h.text.trim().to_string())
        .collect();

    // What is shown: the label of the section (`None` for the whole body or no section), its text,
    // and the line that says why there is no text.
    let (section, text, note) = if opts.full {
        (None, body.to_string(), None)
    } else if let Some(wanted) = &opts.section {
        match extract_markdown_section(body, HeadingQuery::new(wanted, Some(1))) {
            Ok(found) => (
                Some(found.heading_text.trim().to_string()),
                found.content.trim_end().to_string(),
                None,
            ),
            Err(_) => {
                return Ok(not_done(
                    json,
                    &format!(
                        "no section {wanted:?} in {}; its headings: {}",
                        node.key,
                        heading_list(&headings)
                    ),
                ))
            }
        }
    } else {
        // The heading the entry has for its Now section, as `entry_section` finds it, is asked of
        // the reader by its raw text and its number among the headings of that text: the reader's
        // exact tier takes it whatever its case or formatting. An entry with no such heading is
        // not asked at all, because the bare name `Now` would reach a heading that merely starts
        // with it (`## Nowhere`).
        let found = entry_section_heading(body, "Now").and_then(|now| {
            let occurrence = parse_all_headings(body)
                .iter()
                .filter(|h| h.text == now.text && h.line <= now.line)
                .count();
            extract_markdown_section(body, HeadingQuery::new(&now.text, Some(occurrence))).ok()
        });
        match found {
            // The section without its heading line, which the label says.
            Some(found) => (
                Some("Now".to_string()),
                found
                    .content
                    .split_once('\n')
                    .map_or("", |(_, rest)| rest)
                    .trim_matches('\n')
                    .trim_end()
                    .to_string(),
                None,
            ),
            None => (
                None,
                String::new(),
                Some(format!(
                    "no Now section; sections: {}  (--section <heading> or --full)",
                    heading_list(&headings)
                )),
            ),
        }
    };

    let status = &node.meta.status;
    let since = node.meta.status_since;
    let kind = &node.meta.entry_kind;
    let stdout = if json {
        let value = json!({
            "shown": true,
            "key": node.key.as_str(),
            "status": status,
            "status_since": since.to_string(),
            "kind": kind,
            "title": node.meta.title,
            "path": node.rel_path,
            "archived": node.archived,
            "section": section,
            "text": text,
            "sections": headings,
        });
        format!("{value}\n")
    } else {
        let archived = if node.archived { "  archived" } else { "" };
        let mut out = format!(
            "{}  [{status} since {since}]  {kind}{archived}\n{}\npath: {}\n\n",
            node.key,
            clipped(&node.meta.title),
            node.rel_path
        );
        match note {
            Some(note) => out.push_str(&note),
            None => out.push_str(text.trim_matches('\n')),
        }
        if !out.ends_with('\n') {
            out.push('\n');
        }
        out
    };
    Ok(Outcome { code: 0, stdout })
}

/// What `show` was asked for.
struct ShowArgs {
    entry: String,
    full: bool,
    section: Option<String>,
}

/// The arguments after `show`, or the reason one is refused. The heading after `--section` is taken
/// as it stands; any other word that begins with `--` is a flag, and a word that does not is the
/// entry.
fn show_args(args: &[String]) -> Result<ShowArgs, String> {
    let usage = usage("show");
    let mut entry: Option<String> = None;
    let mut full = false;
    let mut section: Option<String> = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--full" => full = true,
            "--section" => match rest.next() {
                Some(heading) => section = Some(heading.clone()),
                None => return Err(format!("`--section` needs a heading; usage: {usage}")),
            },
            other => {
                if let Some(heading) = other.strip_prefix("--section=") {
                    section = Some(heading.to_string());
                } else if other.starts_with("--") {
                    return Err(format!("`show` takes no flag {other:?}; usage: {usage}"));
                } else if entry.is_some() {
                    return Err(format!(
                        "`show` takes one entry, and {other:?} is a second; usage: {usage}"
                    ));
                } else {
                    entry = Some(other.to_string());
                }
            }
        }
    }
    if full && section.is_some() {
        return Err(format!(
            "`--full` prints the whole entry and `--section` one section; pass one; usage: {usage}"
        ));
    }
    match entry {
        Some(entry) => Ok(ShowArgs {
            entry,
            full,
            section,
        }),
        None => Err(format!("name an entry to show; usage: {usage}")),
    }
}

/// `headings` on one line, the first [`HEADING_LIST`] of them; `none` for an entry without one.
fn heading_list(headings: &[String]) -> String {
    if headings.is_empty() {
        return "none".to_string();
    }
    let shown: Vec<String> = headings
        .iter()
        .take(HEADING_LIST)
        .map(|h| clipped(h))
        .collect();
    match headings.len().saturating_sub(HEADING_LIST) {
        0 => shown.join(", "),
        more => format!("{}, and {more} more", shown.join(", ")),
    }
}
/// What `find` was asked for.
struct FindArgs {
    text: String,
    all: bool,
}

/// The arguments after `find`: `--all` is the flag, and every other argument is the text, joined
/// with one space. Text that is empty or only white space is refused.
fn find_args(args: &[String]) -> Result<FindArgs, String> {
    let all = args.iter().any(|a| a == "--all");
    let text = args
        .iter()
        .filter(|a| *a != "--all")
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(" ");
    if text.trim().is_empty() {
        return Err(format!(
            "`find` needs a text to look for; usage: {}",
            usage("find")
        ));
    }
    Ok(FindArgs { text, all })
}

/// The first line of `body` that holds `needle` (already lowercase, compared with the line in
/// lowercase), with its 1-based number in `file`, of which `body` is the end: the lines of the
/// frontmatter count. The line is trimmed.
fn first_matching_line(file: &str, body: &str, needle: &str) -> Option<(usize, String)> {
    let before = file[..file.len() - body.len()].matches('\n').count();
    body.lines()
        .enumerate()
        .find(|(_, line)| line.to_lowercase().contains(needle))
        .map(|(i, line)| (before + i + 1, line.trim().to_string()))
}

/// `find` over the loaded box `key`: the entries searched, as [`find`] says, in the order of
/// [`rows`]. An entry file that cannot be read, is not UTF-8 or has no frontmatter that parses has
/// no body hit, and is counted in the scope line: so is an entry file that the load could not read
/// (`loaded.unread`), which is also named, with its reason, on a line of its own. An unread file
/// is counted as not read whatever its liveness: an archived or terminal one is counted without
/// `--all`, because its liveness is unknown.
fn find_in(
    root: &Path,
    key: &str,
    loaded: &LoadedCollection,
    opts: &FindArgs,
    json: bool,
) -> Outcome {
    let all = rows(loaded);
    // A literal, case-insensitive substring: both sides in lowercase, no pattern built.
    let needle = opts.text.to_lowercase();
    let (searched, left_out): (Vec<&Row<'_>>, Vec<&Row<'_>>) =
        all.iter().partition(|row| opts.all || row.live);
    // A row that is left out and not archived is terminal.
    let not_terminal = left_out.iter().filter(|row| !row.node.archived).count();
    let not_archived = left_out.len() - not_terminal;

    // The files that the lenient load did not read are not searched; they count as not read with
    // the files that cannot be read now.
    let mut not_read = loaded.unread.len();
    // The row, and the line of the body that holds the text (`None`: the title does).
    let mut hits: Vec<(&Row<'_>, Option<(usize, String)>)> = Vec::new();
    for row in &searched {
        let line = match std::fs::read_to_string(root.join(&row.node.rel_path)) {
            Ok(file) => match frontmatter::parse(&file) {
                Ok((_, body)) => first_matching_line(&file, body, &needle),
                Err(_) => {
                    not_read += 1;
                    None
                }
            },
            Err(_) => {
                not_read += 1;
                None
            }
        };
        if line.is_some() || row.node.meta.title.to_lowercase().contains(&needle) {
            hits.push((row, line));
        }
    }

    let stdout = if json {
        let hits: Vec<_> = hits
            .iter()
            .map(|(row, line)| {
                json!({
                    "key": row.node.key.as_str(),
                    "status": row.node.meta.status,
                    "title": row.node.meta.title,
                    "path": row.node.rel_path,
                    "line": line.as_ref().map(|(n, _)| n),
                    "match": line.as_ref().map_or(row.node.meta.title.as_str(), |(_, text)| text.as_str()),
                })
            })
            .collect();
        let value = json!({
            "shown": true,
            "key": key,
            "text": opts.text,
            "hits": hits,
            "searched": searched.len(),
            "not_searched": {"terminal": not_terminal, "archived": not_archived},
            "not_read": not_read,
            "unparsed": unparsed_only(loaded),
            "unread": unread_json(&loaded.unread),
        });
        format!("{value}\n")
    } else {
        let mut text = String::new();
        for (row, line) in &hits {
            text.push_str(&format!(
                "{}  {}  {}\n",
                row.node.key,
                row.node.meta.status,
                clipped(&row.node.meta.title)
            ));
            if let Some((n, line)) = line {
                text.push_str(&format!("  L{n}: {}\n", clipped_to(line, MATCH_CLIP)));
            }
        }
        for file in &loaded.unread {
            text.push_str(&format!("not read: {}\n", unread_line(file)));
        }
        // The scope: what was searched, what was left out and the flag that adds it.
        let mut scope = vec!["title and body".to_string()];
        if not_read > 0 {
            let files = if not_read == 1 { "file" } else { "files" };
            scope.push(format!("{not_read} {files} not read"));
        }
        match unparsed_only(loaded).len() {
            0 => {}
            1 => scope.push(format!("1 file does not parse: codescout box {key} check")),
            n => scope.push(format!("{n} files do not parse: codescout box {key} check")),
        }
        let which = if opts.all {
            scope.push("live, terminal and archived searched".to_string());
            "entries"
        } else {
            scope.push(format!(
                "{not_terminal} terminal and {not_archived} archived not searched: --all"
            ));
            "live entries"
        };
        text.push_str(&format!(
            "{} of {} {which} of {key} hold \"{}\" ({})\n",
            hits.len(),
            searched.len(),
            clipped(&opts.text),
            scope.join("; ")
        ));
        text
    };
    Outcome { code: 0, stdout }
}

/// `find`: the entries of the box `key` whose title or body holds the text, as a literal,
/// case-insensitive substring. One line per entry (`<key>  <status>  <title>`), then
/// `  L<n>: <the first matching line>` when the match is in the body (`n` counts the lines of the
/// entry file). The last line is always the scope: how many of how many entries were searched, what
/// was left out and the flag that adds it. No hit is exit 0.
pub fn find(root: &Path, key: &str, args: &[String], json: bool) -> Result<Outcome> {
    let (args, json) = without_json(args, json);
    let opts = match find_args(&args) {
        Ok(opts) => opts,
        Err(why) => return Ok(not_done(json, &why)),
    };
    let loaded = load_collection_lenient(root, key)?;
    Ok(find_in(root, key, &loaded, &opts, json))
}

#[cfg(test)]
mod tests {
    use super::super::tests::{call, parse, Repo};
    use super::*;
    use crate::librarian::lifecycle::collection::load_collection;

    /// A ledger `k` with four entries: two live (`new`, `old`), one terminal (`done`) and one
    /// archived (`gone`).
    fn box_of_four() -> Repo {
        let r = Repo::new();
        r.ledger("k");
        r.entry_with(
            "k",
            "2026-11-01-old",
            "Old one",
            "open",
            "2026-11-01",
            false,
        );
        r.entry_with(
            "k",
            "2026-11-05-new",
            "New one",
            "open",
            "2026-11-05",
            false,
        );
        r.entry_with(
            "k",
            "2026-11-03-done",
            "Done one",
            "fixed",
            "2026-11-03",
            false,
        );
        r.entry_with(
            "k",
            "2026-10-01-gone",
            "Gone one",
            "open",
            "2026-10-01",
            true,
        );
        r
    }

    fn list_of(r: &Repo, rest: &[&str]) -> Outcome {
        call(r, Some("k"), Some("list"), rest, false, false)
    }

    /// The key `resolve` takes for `wanted` in the box `k`, or its refusal.
    fn resolved(r: &Repo, wanted: &str) -> Result<String, String> {
        let loaded = load_collection(r.path(), "k").unwrap();
        let rows = rows(&loaded);
        resolve(&rows, wanted, "k").map(|row| row.node.key.as_str().to_string())
    }

    #[test]
    fn list_shows_live_entries_newest_first_and_counts_the_rest() {
        let r = box_of_four();
        let out = list_of(&r, &[]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout,
            "2026-11-05-new  open  New one\n\
             2026-11-01-old  open  Old one\n\
             2 live of 4 entries; 1 terminal and 1 archived are not shown (--all)\n"
        );
    }

    #[test]
    fn rows_run_newest_created_first_and_key_breaks_a_tie() {
        let r = Repo::new();
        r.ledger("k");
        r.entry_with("k", "b-same", "B", "open", "2026-11-05", false);
        r.entry_with("k", "a-same", "A", "open", "2026-11-05", false);
        r.entry_with("k", "z-newer", "Z", "open", "2026-11-06", false);
        let loaded = load_collection(r.path(), "k").unwrap();
        let keys: Vec<&str> = rows(&loaded)
            .iter()
            .map(|row| row.node.key.as_str())
            .collect();
        assert_eq!(keys, ["z-newer", "a-same", "b-same"]);
    }

    #[test]
    fn list_all_shows_terminal_and_archived() {
        let r = box_of_four();
        let out = list_of(&r, &["--all"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout,
            "2026-11-05-new  open  New one\n\
             2026-11-03-done  fixed  Done one\n\
             2026-11-01-old  open  Old one\n\
             2026-10-01-gone  open  Gone one\n\
             2 live of 4 entries; all shown\n"
        );
    }

    #[test]
    fn list_status_filters_and_an_undeclared_status_lists_the_declared_ones() {
        let r = box_of_four();
        // A status asked for by name is shown, even a terminal one; an archived entry needs --all.
        let out = list_of(&r, &["--status", "fixed"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout,
            "2026-11-03-done  fixed  Done one\n\
             2 live of 4 entries; 0 terminal and 0 archived are not shown (--all)\n"
        );
        let out = list_of(&r, &["--status", "open"]);
        assert!(out
            .stdout
            .starts_with("2026-11-05-new  open  New one\n2026-11-01-old"));
        assert!(!out.stdout.contains("gone"), "{out:?}");
        let out = list_of(&r, &["--status", "open", "--all"]);
        assert!(out.stdout.contains("2026-10-01-gone"), "{out:?}");
        assert!(!out.stdout.contains("done"), "{out:?}");

        let out = list_of(&r, &["--status", "bogus"]);
        assert_eq!(out.code, 2, "{out:?}");
        assert_eq!(
            out.stdout,
            "NOT DONE — \"bogus\" is not a status of `k`; its statuses are fixed, open\n"
        );
        let out = list_of(&r, &["--status"]);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
        let out = list_of(&r, &["--nonsense"]);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains("--nonsense"), "{out:?}");
    }

    #[test]
    fn a_status_with_no_entry_names_what_was_searched() {
        let r = Repo::new();
        r.ledger("k");
        r.entry_with("k", "2026-11-01-a", "A", "open", "2026-11-01", false);
        let out = list_of(&r, &["--status", "fixed"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout
                .starts_with("no entry has the status fixed among the 1 entries searched"),
            "{out:?}"
        );
    }
    /// Under `--status S` the footer and `hidden` count only what `--all` would add: the archived
    /// entries of status `S`.
    #[test]
    fn a_status_footer_counts_only_the_archived_entries_of_that_status() {
        let r = box_of_four();
        r.entry_with(
            "k",
            "2026-09-01-old-fixed",
            "Old fixed",
            "fixed",
            "2026-09-01",
            true,
        );

        let out = list_of(&r, &["--status", "fixed"]);
        assert_eq!(
            out.stdout,
            "2026-11-03-done  fixed  Done one\n\
             2 live of 5 entries; 0 terminal and 1 archived are not shown (--all)\n"
        );
        let out = call(
            &r,
            Some("k"),
            Some("list"),
            &["--status", "fixed"],
            false,
            true,
        );
        assert_eq!(
            parse(&out)["hidden"],
            serde_json::json!({"terminal": 0, "archived": 1})
        );
        // The count is what `--all` adds: one more row.
        let out = list_of(&r, &["--status", "fixed", "--all"]);
        assert_eq!(
            out.stdout
                .lines()
                .filter(|l| l.contains("  fixed  "))
                .count(),
            2
        );

        // `gone` is the one archived entry with status `open`.
        let out = list_of(&r, &["--status", "open"]);
        assert!(
            out.stdout.ends_with(
                "2 live of 5 entries; 0 terminal and 1 archived are not shown (--all)\n"
            ),
            "{out:?}"
        );
    }

    #[test]
    fn resolve_tries_the_normalised_title_equal_before_the_title_holding_it() {
        let r = Repo::new();
        r.ledger("k");
        // No key holds `cache`; one title is `cache`, another only holds it.
        r.entry_with(
            "k",
            "2026-11-01-aaa",
            "Cache policy",
            "open",
            "2026-11-01",
            false,
        );
        r.entry_with("k", "2026-11-02-bbb", "Cache", "open", "2026-11-02", false);
        assert_eq!(resolved(&r, "cache").unwrap(), "2026-11-02-bbb");
    }

    #[test]
    fn an_unparsed_file_is_counted_in_the_footer_and_names_check() {
        let r = box_of_four();
        // No `title` and no `created`: the file is no entry.
        r.write(
            "docs/trackers/ledgers/k/2026-11-06-bad.md",
            "---\nentry_kind: f\nstatus: open\n---\n",
        );
        let out = list_of(&r, &[]);
        assert_eq!(out.code, 0, "{out:?}");
        let last = out.stdout.lines().last().unwrap();
        assert_eq!(
            last, "1 files do not parse: codescout box k check",
            "{out:?}"
        );
        assert!(!out.stdout.contains("2026-11-06-bad"), "{out:?}");
        assert!(
            out.stdout.contains("2 live of 4 entries;"),
            "an unparsed file is not an entry: {out:?}"
        );

        let out = call(&r, Some("k"), Some("list"), &[], false, true);
        let v = parse(&out);
        assert_eq!(
            v["unparsed"],
            serde_json::json!(["docs/trackers/ledgers/k/2026-11-06-bad.md"])
        );
    }

    #[test]
    fn a_title_with_a_newline_a_pipe_and_300_characters_is_one_clipped_line_and_whole_in_json() {
        let r = Repo::new();
        r.ledger("k");
        let title = format!("first line\nsecond | line\tthird {}", "x".repeat(300));
        r.entry_with("k", "2026-11-05-t", &title, "open", "2026-11-05", false);

        let out = list_of(&r, &[]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout.lines().count(),
            2,
            "one row and the footer: {out:?}"
        );
        let row = out.stdout.lines().next().unwrap();
        let shown = row.strip_prefix("2026-11-05-t  open  ").unwrap();
        assert_eq!(shown.chars().count(), 100, "{shown:?}");
        assert!(shown.ends_with('…'), "{shown:?}");
        assert!(
            shown.starts_with("first line second | line third xxx"),
            "newline and tab become spaces: {shown:?}"
        );

        let out = call(&r, Some("k"), Some("list"), &[], false, true);
        let v = parse(&out);
        assert_eq!(v["entries"][0]["title"], title.as_str());
    }

    #[test]
    fn list_json_is_one_object_with_the_shape() {
        let r = box_of_four();
        let out = call(&r, Some("k"), Some("list"), &[], false, true);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.ends_with("}\n") && out.stdout.matches('\n').count() == 1);
        let v = parse(&out);
        assert_eq!(v["shown"], true);
        assert_eq!(v["key"], "k");
        assert_eq!(v["entries"].as_array().unwrap().len(), 2);
        assert_eq!(
            v["entries"][0],
            serde_json::json!({
                "key": "2026-11-05-new",
                "status": "open",
                "title": "New one",
                "kind": "f",
                "path": "docs/trackers/ledgers/k/2026-11-05-new.md",
                "archived": false,
            })
        );
        assert_eq!(
            v["hidden"],
            serde_json::json!({"terminal": 1, "archived": 1})
        );
        assert_eq!(v["unparsed"], serde_json::json!([]));
        assert_eq!(v["unread"], serde_json::json!([]));

        let out = call(&r, Some("k"), Some("list"), &["--all"], false, true);
        let v = parse(&out);
        assert_eq!(v["entries"].as_array().unwrap().len(), 4);
        assert_eq!(v["entries"][3]["archived"], true);
        assert_eq!(
            v["hidden"],
            serde_json::json!({"terminal": 0, "archived": 0})
        );

        let out = call(
            &r,
            Some("k"),
            Some("list"),
            &["--status", "bogus"],
            false,
            true,
        );
        assert_eq!(out.code, 2);
        let v = parse(&out);
        assert_eq!(v["done"], false);
        assert!(v["not_done"].as_str().unwrap().contains("bogus"));
    }

    #[test]
    fn an_empty_box_lists_nothing_and_says_so() {
        let r = Repo::new();
        r.ledger("k");
        let out = list_of(&r, &[]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout,
            "0 live of 0 entries; 0 terminal and 0 archived are not shown (--all)\n"
        );
    }

    #[test]
    fn list_of_an_unknown_box_is_not_shown() {
        let r = Repo::new();
        let out = call(&r, Some("nope"), Some("list"), &[], false, false);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT SHOWN — "), "{out:?}");
    }

    #[test]
    fn resolve_takes_the_live_entry_over_an_archived_one() {
        let r = Repo::new();
        r.ledger("k");
        r.entry_with(
            "k",
            "2026-11-05-cache-policy",
            "Cache policy",
            "open",
            "2026-11-05",
            false,
        );
        r.entry_with(
            "k",
            "2026-10-01-cache-old",
            "Old cache",
            "open",
            "2026-10-01",
            true,
        );
        r.entry_with(
            "k",
            "2026-10-02-cache-done",
            "Done cache",
            "fixed",
            "2026-10-02",
            false,
        );
        // The fragment fits three keys; one is live, two are not.
        assert_eq!(resolved(&r, "cache").unwrap(), "2026-11-05-cache-policy");
        // Only an archived entry fits: it is taken.
        assert_eq!(resolved(&r, "cache-old").unwrap(), "2026-10-01-cache-old");
    }

    #[test]
    fn resolve_refuses_two_live_matches_and_lists_both() {
        let r = Repo::new();
        r.ledger("k");
        r.entry_with(
            "k",
            "2026-11-05-cache-a",
            "Cache a",
            "open",
            "2026-11-05",
            false,
        );
        r.entry_with(
            "k",
            "2026-11-04-cache-b",
            "Cache b",
            "open",
            "2026-11-04",
            false,
        );
        r.entry_with(
            "k",
            "2026-10-01-cache-old",
            "Old cache",
            "open",
            "2026-10-01",
            true,
        );
        let err = resolved(&r, "cache").unwrap_err();
        assert!(!err.contains('\n'), "one line: {err:?}");
        assert!(err.contains("2026-11-05-cache-a  Cache a"), "{err}");
        assert!(err.contains("2026-11-04-cache-b  Cache b"), "{err}");
        assert!(
            !err.contains("cache-old"),
            "the archived one is not a tie: {err}"
        );
        // Two archived matches and no live one tie as well.
        let r = Repo::new();
        r.ledger("k");
        r.entry_with("k", "2026-10-01-x-a", "Xa", "open", "2026-10-01", true);
        r.entry_with("k", "2026-10-02-x-b", "Xb", "open", "2026-10-02", true);
        assert!(resolved(&r, "x-").is_err());
    }

    #[test]
    fn a_tie_lists_at_most_eight() {
        let r = Repo::new();
        r.ledger("k");
        for i in 1..=10 {
            let day = format!("2026-11-{i:02}");
            r.entry_with("k", &format!("{day}-tie-{i}"), "T", "open", &day, false);
        }
        let err = resolved(&r, "tie").unwrap_err();
        assert_eq!(err.matches("  T").count(), 8, "{err}");
        assert!(err.contains("10 entries"), "{err}");
    }

    #[test]
    fn resolve_tries_the_key_before_the_title() {
        let r = Repo::new();
        r.ledger("k");
        r.entry_with("k", "2026-11-01-alpha", "beta", "open", "2026-11-01", false);
        r.entry_with("k", "2026-11-02-beta", "Alpha", "open", "2026-11-02", false);
        // `beta` fits the key of one entry and the title of the other: the key decides.
        assert_eq!(resolved(&r, "beta").unwrap(), "2026-11-02-beta");
        // An equal key beats a key that merely holds the fragment.
        r.entry_with("k", "a", "One", "open", "2026-11-03", false);
        r.entry_with("k", "ab", "Two", "open", "2026-11-04", false);
        assert_eq!(resolved(&r, "a").unwrap(), "a");
    }

    #[test]
    fn resolve_matches_a_title_by_its_normalised_form() {
        let r = Repo::new();
        r.ledger("k");
        r.entry_with(
            "k",
            "2026-11-01-aaa",
            "Cache policy!",
            "open",
            "2026-11-01",
            false,
        );
        r.entry_with(
            "k",
            "2026-11-02-bbb",
            "Other thing",
            "open",
            "2026-11-02",
            false,
        );
        assert_eq!(resolved(&r, "  cache   POLICY").unwrap(), "2026-11-01-aaa");
        assert_eq!(resolved(&r, "policy").unwrap(), "2026-11-01-aaa");
    }

    #[test]
    fn resolve_refuses_an_empty_or_punctuation_only_fragment() {
        let r = box_of_four();
        for wanted in ["", "   ", "!!!"] {
            let err = resolved(&r, wanted).unwrap_err();
            assert!(!err.contains('\n'), "{wanted:?}: {err:?}");
            assert!(
                err.contains("codescout box k list --all"),
                "{wanted:?}: {err}"
            );
        }
    }

    #[test]
    fn resolve_with_no_match_says_how_many_entries_were_searched() {
        let r = box_of_four();
        let err = resolved(&r, "zzz").unwrap_err();
        assert!(err.contains("among the 4 searched"), "{err}");
        assert!(err.contains("codescout box k list --all"), "{err}");
    }
    #[test]
    fn the_refusals_that_point_at_list_print_the_boxs_own_key() {
        let r = box_of_four();
        let loaded = load_collection(r.path(), "k").unwrap();
        let rows = rows(&loaded);
        // The key is the caller's: a refusal never prints the placeholder `<key>`.
        for wanted in ["zzz", ""] {
            let err = resolve(&rows, wanted, "frictions").err().unwrap();
            assert!(
                err.contains("codescout box frictions list --all"),
                "{wanted:?}: {err}"
            );
            assert!(!err.contains("<key>"), "{wanted:?}: {err}");
        }
    }
    /// An entry of the box `k` with this `title` and body (the text after the frontmatter), status
    /// `open` since 2026-11-05, kind `f`.
    fn entry_with_body(r: &Repo, name: &str, title: &str, archived: bool, body: &str) {
        let sub = if archived { "archive/" } else { "" };
        r.write(
            &format!("docs/trackers/ledgers/k/{sub}{name}.md"),
            &format!(
                "---\nentry_kind: f\ntitle: {title}\nstatus: open\nstatus_since: 2026-11-05\n\
                 created: 2026-11-05\n---\n{body}"
            ),
        );
    }

    fn show_of(r: &Repo, rest: &[&str]) -> Outcome {
        call(r, Some("k"), Some("show"), rest, false, false)
    }

    const SHOW_USAGE: &str = "codescout box <key> show <entry> [--full] [--section H]";

    /// The head `show` prints for the entry `2026-11-05-new` of `entry_with_body`.
    const NEW_HEAD: &str = "2026-11-05-new  [open since 2026-11-05]  f\nNew one\n\
                            path: docs/trackers/ledgers/k/2026-11-05-new.md\n\n";

    #[test]
    fn show_prints_the_status_line_and_the_now_section() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(
            &r,
            "2026-11-05-new",
            "New one",
            false,
            "## Goal\n\ng\n\n## Now\n\nnow text\nmore\n\n### Detail\n\nd\n\n## Notes\n\nn\n",
        );
        let out = show_of(&r, &["new"]);
        assert_eq!(out.code, 0, "{out:?}");
        // The Now section runs to the next heading of its level or above: its `###` child is in it.
        assert_eq!(
            out.stdout,
            format!("{NEW_HEAD}now text\nmore\n\n### Detail\n\nd\n")
        );
    }

    #[test]
    fn show_without_a_now_section_lists_the_sections() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(
            &r,
            "2026-11-05-new",
            "New one",
            false,
            "## Goal\n\ng\n\n## Notes\n\nn\n",
        );
        let out = show_of(&r, &["new"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout,
            format!(
                "{NEW_HEAD}no Now section; sections: ## Goal, ## Notes  \
                 (--section <heading> or --full)\n"
            )
        );
    }

    #[test]
    fn show_does_not_take_a_heading_that_merely_starts_with_now() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(
            &r,
            "2026-11-05-new",
            "New one",
            false,
            "## Nowhere\n\nelsewhere\n\n## Known issues\n\nk\n",
        );
        let out = show_of(&r, &["new"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout
                .contains("no Now section; sections: ## Nowhere, ## Known issues"),
            "{out:?}"
        );
        assert!(!out.stdout.contains("elsewhere"), "{out:?}");
    }

    #[test]
    fn show_full_prints_the_whole_body() {
        let r = Repo::new();
        r.ledger("k");
        let body = "## Goal\n\ng\n\n## Now\n\nnow text\n\n## Notes\n\nn\n";
        entry_with_body(&r, "2026-11-05-new", "New one", false, body);
        let out = show_of(&r, &["new", "--full"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(out.stdout, format!("{NEW_HEAD}{body}"));
        // The flag may come first.
        assert_eq!(show_of(&r, &["--full", "new"]).stdout, out.stdout);
    }

    #[test]
    fn show_section_prints_one_section_and_a_miss_lists_the_headings() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(
            &r,
            "2026-11-05-new",
            "New one",
            false,
            "## Goal\n\ng\n\n## Now\n\nnow text\n\n## Notes\n\nn\n",
        );
        let out = show_of(&r, &["new", "--section", "## Notes"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(out.stdout, format!("{NEW_HEAD}## Notes\n\nn\n"));
        assert_eq!(
            show_of(&r, &["new", "--section=## Notes"]).stdout,
            out.stdout
        );

        let miss = show_of(&r, &["new", "--section", "## Nope"]);
        assert_eq!(miss.code, 2, "{miss:?}");
        assert_eq!(
            miss.stdout,
            "NOT DONE — no section \"## Nope\" in 2026-11-05-new; its headings: \
             ## Goal, ## Now, ## Notes\n"
        );
    }

    #[test]
    fn show_finds_a_now_section_at_level_three() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(
            &r,
            "2026-11-05-new",
            "New one",
            false,
            "## Goal\n\ng\n\n### Now\n\nthree\n",
        );
        let out = show_of(&r, &["new"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(out.stdout, format!("{NEW_HEAD}three\n"));
    }
    #[test]
    fn show_takes_the_now_heading_the_entry_has_not_the_first_that_starts_with_now() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(
            &r,
            "2026-11-05-new",
            "New one",
            false,
            "## Nowhere\n\nelsewhere\n\n## now\n\nreal\n",
        );
        let out = show_of(&r, &["new"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(out.stdout, format!("{NEW_HEAD}real\n"));
    }

    #[test]
    fn show_of_a_now_heading_in_capitals_takes_the_top_level_section_over_its_child() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(
            &r,
            "2026-11-05-new",
            "New one",
            false,
            "## NOW\n\ntop\n\n### Now\n\nchild\n\n## Notes\n\nn\n",
        );
        let out = show_of(&r, &["new"]);
        assert_eq!(out.code, 0, "{out:?}");
        // The top-level section runs to `## Notes`: its `### Now` child is part of it.
        assert_eq!(out.stdout, format!("{NEW_HEAD}top\n\n### Now\n\nchild\n"));
    }

    #[test]
    fn show_of_an_archived_entry_works_and_says_archived() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(
            &r,
            "2026-11-05-new",
            "New one",
            true,
            "## Now\n\nold news\n",
        );
        let out = show_of(&r, &["new"]);
        assert_eq!(out.code, 0, "{out:?}");
        let first = out.stdout.lines().next().unwrap();
        assert_eq!(
            first,
            "2026-11-05-new  [open since 2026-11-05]  f  archived"
        );
        assert!(out
            .stdout
            .contains("path: docs/trackers/ledgers/k/archive/2026-11-05-new.md"));
        assert!(out.stdout.ends_with("old news\n"), "{out:?}");
    }

    #[test]
    fn show_without_an_entry_is_not_done_with_the_usage() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(&r, "2026-11-05-new", "New one", false, "## Now\n\nx\n");
        for rest in [&[][..], &["--full"][..]] {
            let out = show_of(&r, rest);
            assert_eq!(out.code, 2, "{rest:?}: {out:?}");
            assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
            assert!(out.stdout.contains(SHOW_USAGE), "{out:?}");
            assert_eq!(out.stdout.lines().count(), 1, "{out:?}");
        }
    }

    #[test]
    fn show_refuses_full_with_section_a_bad_flag_and_a_second_entry() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(&r, "2026-11-05-new", "New one", false, "## Now\n\nx\n");
        for rest in [
            &["new", "--full", "--section", "## Now"][..],
            &["new", "--bogus"][..],
            &["new", "other"][..],
            &["new", "--section"][..],
        ] {
            let out = show_of(&r, rest);
            assert_eq!(out.code, 2, "{rest:?}: {out:?}");
            assert!(out.stdout.starts_with("NOT DONE — "), "{rest:?}: {out:?}");
            assert!(out.stdout.contains(SHOW_USAGE), "{rest:?}: {out:?}");
            assert_eq!(out.stdout.lines().count(), 1, "{rest:?}: {out:?}");
        }
    }

    #[test]
    fn show_of_no_match_names_the_box_key_and_a_tie_lists_both() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(&r, "2026-11-05-cache-a", "Cache a", false, "## Now\n\nx\n");
        entry_with_body(&r, "2026-11-04-cache-b", "Cache b", false, "## Now\n\ny\n");
        let none = show_of(&r, &["zzz"]);
        assert_eq!(none.code, 2, "{none:?}");
        assert!(
            none.stdout.contains("codescout box k list --all"),
            "{none:?}"
        );
        let tie = show_of(&r, &["cache"]);
        assert_eq!(tie.code, 2, "{tie:?}");
        assert!(tie.stdout.contains("2026-11-05-cache-a"), "{tie:?}");
        assert!(tie.stdout.contains("2026-11-04-cache-b"), "{tie:?}");
    }

    #[test]
    fn show_json_is_one_object_with_the_shape() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(
            &r,
            "2026-11-05-new",
            "New one",
            false,
            "## Goal\n\ng\n\n## Now\n\nnow text\n\n## Notes\n\nn\n",
        );
        let json_of = |rest: &[&str]| {
            let out = call(&r, Some("k"), Some("show"), rest, false, true);
            assert_eq!(out.code, 0, "{out:?}");
            assert!(out.stdout.ends_with('\n') && !out.stdout.trim_end().contains('\n'));
            parse(&out)
        };
        let now = json_of(&["new"]);
        let headings = serde_json::json!(["## Goal", "## Now", "## Notes"]);
        assert_eq!(
            now,
            serde_json::json!({
                "shown": true,
                "key": "2026-11-05-new",
                "status": "open",
                "status_since": "2026-11-05",
                "kind": "f",
                "title": "New one",
                "path": "docs/trackers/ledgers/k/2026-11-05-new.md",
                "archived": false,
                "section": "Now",
                "text": "now text",
                "sections": headings,
            })
        );
        let full = json_of(&["new", "--full"]);
        assert_eq!(full["section"], serde_json::Value::Null);
        assert_eq!(
            full["text"],
            "## Goal\n\ng\n\n## Now\n\nnow text\n\n## Notes\n\nn\n"
        );
        let one = json_of(&["new", "--section", "notes"]);
        assert_eq!(one["section"], "## Notes");
        assert_eq!(one["text"], "## Notes\n\nn");
        // No Now section: `section` is null, and the headings are still listed.
        entry_with_body(&r, "2026-11-06-bare", "Bare", false, "## Goal\n\ng\n");
        let bare = json_of(&["bare"]);
        assert_eq!(bare["section"], serde_json::Value::Null);
        assert_eq!(bare["sections"], serde_json::json!(["## Goal"]));
        // A refusal is the `done:false` shape.
        let refused = call(&r, Some("k"), Some("show"), &[], false, true);
        assert_eq!(refused.code, 2);
        assert_eq!(parse(&refused)["done"], false);
    }

    #[test]
    fn show_json_has_the_archived_key_that_list_json_has() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(&r, "2026-11-05-new", "New one", false, "## Now\n\nx\n");
        entry_with_body(&r, "2026-11-04-old", "Old one", true, "## Now\n\ny\n");
        for (name, archived) in [("new", false), ("old", true)] {
            let shown = parse(&call(&r, Some("k"), Some("show"), &[name], false, true));
            assert_eq!(shown["archived"], archived, "{name}: {shown}");
        }
        // The same name and type as the entries of `list --json` (both entries are created on the
        // same day, so the key orders them).
        let listed = parse(&call(&r, Some("k"), Some("list"), &["--all"], false, true));
        let flags: Vec<(&str, bool)> = listed["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| (e["key"].as_str().unwrap(), e["archived"].as_bool().unwrap()))
            .collect();
        assert_eq!(flags, [("2026-11-04-old", true), ("2026-11-05-new", false)]);
    }

    #[test]
    fn clipped_cuts_between_characters_and_keeps_the_ellipsis_rule_at_the_boundary() {
        // 2-, 3- and 4-byte characters: the cut counts characters, so it never lands inside one.
        for unit in ["é", "日", "𝔘"] {
            let exact = unit.repeat(TITLE_CLIP);
            assert_eq!(clipped(&exact), exact, "{unit}: exactly the clip is whole");
            let one_over = unit.repeat(TITLE_CLIP + 1);
            let cut = clipped(&one_over);
            assert_eq!(cut.chars().count(), TITLE_CLIP, "{unit}");
            assert_eq!(
                cut,
                format!("{}…", unit.repeat(TITLE_CLIP - 1)),
                "{unit}: one over the clip loses one more character for the ellipsis"
            );
        }
        // The cut counts characters (`char`s), not graphemes. With `max = 4` it keeps three
        // characters, `a`, `e` and the combining mark, so it falls after the mark and splits no
        // grapheme; with `max = 3` it keeps two, `a` and `e`, and drops the mark that belongs to
        // the `e`.
        let text = "ae\u{301}ae\u{301}ae\u{301}";
        assert_eq!(clipped_to(text, 4), "ae\u{301}…");
        assert_eq!(clipped_to(text, 3), "ae…");
    }

    #[test]
    fn clipped_puts_the_unicode_line_and_paragraph_separators_on_one_line() {
        assert_eq!(clipped("a\u{2028}b\u{2029}c\u{85}d\ne"), "a b c d e");
        assert_eq!(clipped_to("ab\u{2028}cd", 4), "ab …");
    }

    #[test]
    fn a_terminal_status_shows_its_entries_and_hides_only_the_archived_ones() {
        // `--status fixed` is a terminal status: its entries are searched without `--all`, so none
        // is hidden as terminal, and only the archived one is left for `--all`.
        let r = Repo::new();
        r.ledger("k");
        r.entry_with("k", "2026-11-01-a", "A", "open", "2026-11-01", false);
        r.entry_with("k", "2026-09-01-gone", "Gone", "fixed", "2026-09-01", true);
        let out = list_of(&r, &["--status", "fixed"]);
        assert_eq!(
            out.stdout,
            "no entry has the status fixed among the 1 entries searched; \
             --all searches the 1 archived ones too\n\
             1 live of 2 entries; 0 terminal and 1 archived are not shown (--all)\n"
        );
        r.entry_with("k", "2026-11-02-done", "Done", "fixed", "2026-11-02", false);
        let out = list_of(&r, &["--status", "fixed"]);
        assert!(
            out.stdout.starts_with("2026-11-02-done  fixed  Done\n"),
            "{out:?}"
        );
        let json = parse(&call(
            &r,
            Some("k"),
            Some("list"),
            &["--status", "fixed"],
            false,
            true,
        ));
        assert_eq!(
            json["hidden"],
            serde_json::json!({"terminal": 0, "archived": 1})
        );
    }

    #[test]
    fn show_clips_the_title_line_and_the_json_title_is_whole() {
        let r = Repo::new();
        r.ledger("k");
        let long = "x".repeat(300);
        entry_with_body(&r, "2026-11-05-new", &long, false, "## Now\n\nx\n");
        let out = show_of(&r, &["new"]);
        let title = out.stdout.lines().nth(1).unwrap();
        assert_eq!(title.chars().count(), TITLE_CLIP, "{title}");
        assert!(title.ends_with('…'));
        let json = parse(&call(&r, Some("k"), Some("show"), &["new"], false, true));
        assert_eq!(json["title"], long.as_str());
    }
    fn find_of(r: &Repo, rest: &[&str]) -> Outcome {
        call(r, Some("k"), Some("find"), rest, false, false)
    }

    #[test]
    fn find_matches_title_and_body_without_case() {
        let r = Repo::new();
        r.ledger("k");
        // A title hit (created last, so first), a body hit on the second line of the body (line 9
        // of the file: the frontmatter takes 7), and a miss.
        r.entry_with(
            "k",
            "2026-11-05-a",
            "Parser Crash",
            "open",
            "2026-11-06",
            false,
        );
        entry_with_body(
            &r,
            "2026-11-04-b",
            "Other",
            false,
            "line one\nThe PARSER failed here\nlast\n",
        );
        entry_with_body(&r, "2026-11-03-c", "Third", false, "unrelated\n");
        let out = find_of(&r, &["parser"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout,
            "2026-11-05-a  open  Parser Crash\n\
             2026-11-04-b  open  Other\n  L9: The PARSER failed here\n\
             2 of 3 live entries of k hold \"parser\" (title and body; 0 terminal and 0 archived \
             not searched: --all)\n"
        );
        // Several arguments are one text.
        let out = find_of(&r, &["failed", "here"]);
        assert!(out.stdout.contains("2026-11-04-b"), "{out:?}");
        assert!(out.stdout.contains("hold \"failed here\""), "{out:?}");
    }

    #[test]
    fn find_takes_regex_characters_literally() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(&r, "2026-11-05-lit", "Literal", false, "call a.b( now\n");
        entry_with_body(&r, "2026-11-04-dot", "Dot", false, "call axb( now\n");
        entry_with_body(&r, "2026-11-03-par", "Par", false, "a.b without paren\n");
        let out = find_of(&r, &["a.b("]);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.contains("2026-11-05-lit"), "{out:?}");
        assert!(!out.stdout.contains("2026-11-04-dot"), "{out:?}");
        assert!(!out.stdout.contains("2026-11-03-par"), "{out:?}");
        assert!(out.stdout.contains("1 of 3 live entries"), "{out:?}");
    }

    #[test]
    fn find_with_no_hit_is_exit_0_and_names_what_it_searched() {
        let r = box_of_four();
        let out = find_of(&r, &["zzz"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout,
            "0 of 2 live entries of k hold \"zzz\" (title and body; 1 terminal and 1 archived \
             not searched: --all)\n"
        );
    }

    #[test]
    fn find_all_reaches_an_archived_entry() {
        let r = box_of_four();
        let out = find_of(&r, &["gone"]);
        assert!(!out.stdout.contains("2026-10-01-gone"), "{out:?}");
        let out = find_of(&r, &["gone", "--all"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout.starts_with("2026-10-01-gone  open  Gone one\n"),
            "{out:?}"
        );
        let last = out.stdout.lines().last().unwrap();
        assert!(
            last.starts_with("1 of 4 entries of k hold \"gone\""),
            "{last}"
        );
        assert!(!last.contains("not searched"), "{last}");
        // A terminal entry is reached by `--all` too.
        let out = find_of(&r, &["--all", "done"]);
        assert!(
            out.stdout.contains("2026-11-03-done  fixed  Done one"),
            "{out:?}"
        );
    }

    #[test]
    fn find_with_an_empty_text_is_not_done() {
        let r = box_of_four();
        for rest in [&[][..], &["  "][..], &["--all"][..]] {
            let out = find_of(&r, rest);
            assert_eq!(out.code, 2, "{rest:?}: {out:?}");
            assert!(out.stdout.starts_with("NOT DONE — "), "{rest:?}: {out:?}");
            assert!(
                out.stdout.contains("codescout box <key> find <text>"),
                "{rest:?}: {out:?}"
            );
        }
        let out = call(&r, Some("k"), Some("find"), &[], false, true);
        assert_eq!(out.code, 2);
        assert_eq!(parse(&out)["done"], false);
    }

    #[test]
    fn find_reads_an_entry_whose_body_is_not_utf8_as_no_match_and_counts_it() {
        // The lenient loader refuses no box for an entry file that is not UTF-8, so a file that
        // `find_in` cannot read is one that changed after the box was loaded. The file is changed
        // here between the two.
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(&r, "2026-11-05-bad", "Bad", false, "needle\n");
        entry_with_body(&r, "2026-11-04-ok", "Ok", false, "needle\n");
        let loaded = load_collection_lenient(r.path(), "k").unwrap();
        let bytes = b"---\nentry_kind: f\ntitle: Bad\nstatus: open\nstatus_since: 2026-11-05\n\
                      created: 2026-11-05\n---\nneedle \xff\xfe\n"
            .to_vec();
        std::fs::write(
            r.path().join("docs/trackers/ledgers/k/2026-11-05-bad.md"),
            bytes,
        )
        .unwrap();
        let opts = FindArgs {
            text: "needle".to_string(),
            all: false,
        };
        let out = find_in(r.path(), "k", &loaded, &opts, false);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(!out.stdout.contains("2026-11-05-bad"), "{out:?}");
        assert!(out.stdout.contains("2026-11-04-ok"), "{out:?}");
        let last = out.stdout.lines().last().unwrap();
        assert!(last.contains("1 of 2 live entries"), "{last}");
        assert!(last.contains("1 file not read"), "{last}");
        assert!(!last.contains("1 files not read"), "{last}");
    }

    /// The path of the file that `write_bad_entry` writes.
    const BAD_ENTRY: &str = "docs/trackers/ledgers/k/2026-11-05-bad.md";

    /// An entry file of the box `k` that is not UTF-8: a whole frontmatter, then bytes that are
    /// no text.
    fn write_bad_entry(r: &Repo) {
        std::fs::write(
            r.path().join(BAD_ENTRY),
            b"---\nentry_kind: f\ntitle: Bad\nstatus: open\nstatus_since: 2026-11-05\n\
              created: 2026-11-05\n---\nneedle \xff\xfe\n",
        )
        .unwrap();
    }

    #[test]
    fn find_on_a_box_that_holds_a_file_that_is_not_utf8_reads_the_rest_and_names_the_file() {
        // The lenient loader reads the box without the file, so the file is counted in `not read`
        // with the files that changed after the load, and named with its reason.
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(&r, "2026-11-04-ok", "Ok", false, "a needle\n");
        write_bad_entry(&r);
        let out = find_of(&r, &["needle"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.contains("2026-11-04-ok"), "{out:?}");
        assert!(!out.stdout.contains("  Bad\n"), "{out:?}");
        let last = out.stdout.lines().last().unwrap();
        assert!(last.contains("1 of 1 live entries"), "{last}");
        assert!(last.contains("1 file not read"), "{last}");
        assert!(!last.contains("1 files not read"), "{last}");
        assert!(!last.contains("do not parse"), "said once: {last}");
        let named = out
            .stdout
            .lines()
            .find(|l| l.contains(BAD_ENTRY))
            .unwrap_or_else(|| panic!("the file is named: {out:?}"));
        assert!(
            named.starts_with(&format!("not read: {BAD_ENTRY}: ")),
            "{named}"
        );
        assert!(
            named.len() > BAD_ENTRY.len() + 12,
            "a reason follows: {named}"
        );

        let json = parse(&call(&r, Some("k"), Some("find"), &["needle"], false, true));
        assert_eq!(json["not_read"], 1);
        assert_eq!(json["unparsed"], serde_json::json!([]));
        assert_eq!(json["unread"].as_array().unwrap().len(), 1, "{json}");
        assert_eq!(json["unread"][0]["path"], BAD_ENTRY);
        assert!(!json["unread"][0]["reason"].as_str().unwrap().is_empty());
        assert_eq!(json["hits"].as_array().unwrap().len(), 1, "{json}");
    }

    #[test]
    fn find_counts_an_unread_file_and_a_file_that_changed_after_the_load_together() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(&r, "2026-11-03-changed", "Changed", false, "needle\n");
        entry_with_body(&r, "2026-11-04-ok", "Ok", false, "needle\n");
        write_bad_entry(&r);
        let loaded =
            crate::librarian::lifecycle::collection::load_collection_lenient(r.path(), "k")
                .unwrap();
        std::fs::write(
            r.path()
                .join("docs/trackers/ledgers/k/2026-11-03-changed.md"),
            b"---\nentry_kind: f\ntitle: Changed\nstatus: open\nstatus_since: 2026-11-05\n\
              created: 2026-11-03\n---\nneedle \xff\n",
        )
        .unwrap();
        let opts = FindArgs {
            text: "needle".to_string(),
            all: false,
        };
        let out = find_in(r.path(), "k", &loaded, &opts, false);
        let last = out.stdout.lines().last().unwrap();
        assert!(last.contains("2 files not read"), "{last}");
        assert!(out.stdout.contains(BAD_ENTRY), "{out:?}");
    }

    #[test]
    fn list_of_a_box_that_holds_a_file_that_is_not_utf8_lists_the_rest_and_names_the_file() {
        let r = box_of_four();
        write_bad_entry(&r);
        let out = list_of(&r, &[]);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout.starts_with("2026-11-05-new  open  New one\n"),
            "{out:?}"
        );
        assert!(out.stdout.contains("2 live of 4 entries;"), "{out:?}");
        let tail: Vec<&str> = out.stdout.lines().rev().take(2).collect();
        assert!(tail[1].starts_with("1 file not read"), "{out:?}");
        assert!(
            tail[0].starts_with(&format!("  {BAD_ENTRY}: ")) && tail[0].len() > BAD_ENTRY.len() + 8,
            "{out:?}"
        );
        assert!(!out.stdout.contains("do not parse"), "said once: {out:?}");
        assert_eq!(
            out.stdout.matches(BAD_ENTRY).count(),
            1,
            "said once: {out:?}"
        );

        let v = parse(&call(&r, Some("k"), Some("list"), &[], false, true));
        assert_eq!(v["unparsed"], serde_json::json!([]));
        assert_eq!(v["unread"].as_array().unwrap().len(), 1, "{v}");
        assert_eq!(v["unread"][0]["path"], BAD_ENTRY);
        assert!(!v["unread"][0]["reason"].as_str().unwrap().is_empty());
        assert_eq!(v["entries"].as_array().unwrap().len(), 2, "{v}");
    }

    #[test]
    fn list_says_files_not_read_in_the_plural_and_keeps_the_files_that_do_not_parse() {
        let r = box_of_four();
        write_bad_entry(&r);
        std::fs::write(
            r.path().join("docs/trackers/ledgers/k/2026-11-06-bad2.md"),
            b"---\nentry_kind: f\ntitle: Bad2\nstatus: open\nstatus_since: 2026-11-05\n\
              created: 2026-11-06\n---\n\xff\n",
        )
        .unwrap();
        r.write(
            "docs/trackers/ledgers/k/2026-11-07-nofields.md",
            "---\nentry_kind: f\nstatus: open\n---\n",
        );
        let out = list_of(&r, &[]);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.contains("2 files not read"), "{out:?}");
        assert!(
            out.stdout
                .contains("1 files do not parse: codescout box k check"),
            "{out:?}"
        );
        assert!(out.stdout.contains("2026-11-06-bad2.md"), "{out:?}");
        assert!(!out.stdout.contains("2026-11-07-nofields"), "{out:?}");
    }

    #[test]
    fn show_of_a_box_that_holds_a_file_that_is_not_utf8_shows_the_rest_and_refuses_the_file() {
        let r = box_of_four();
        write_bad_entry(&r);
        let ok = call(&r, Some("k"), Some("show"), &["new"], false, false);
        assert_eq!(ok.code, 0, "{ok:?}");
        assert!(
            ok.stdout.starts_with("2026-11-05-new  [open since"),
            "{ok:?}"
        );

        for wanted in ["2026-11-05-bad", "bad"] {
            let out = show_of(&r, &[wanted]);
            assert_eq!(out.code, 2, "{wanted}: {out:?}");
            assert!(out.stdout.starts_with("NOT DONE — "), "{wanted}: {out:?}");
            assert!(out.stdout.contains(BAD_ENTRY), "{wanted}: {out:?}");
            assert!(out.stdout.contains("cannot be read"), "{wanted}: {out:?}");
            assert!(
                !out.stdout.contains("no entry matches"),
                "{wanted}: {out:?}"
            );
            assert_eq!(out.stdout.lines().count(), 1, "{wanted}: {out:?}");
        }
        let json = parse(&call(&r, Some("k"), Some("show"), &["bad"], false, true));
        assert_eq!(json["done"], false);
        assert!(json["not_done"].as_str().unwrap().contains(BAD_ENTRY));

        // A text that no entry and no unread file fits is still `no entry matches`.
        let none = show_of(&r, &["zzz"]);
        assert!(none.stdout.contains("no entry matches"), "{none:?}");
    }

    #[test]
    fn show_of_a_tie_between_entries_keeps_the_tie_when_an_unread_file_fits_too() {
        // `2026-11` fits `old`, `new` and the unread `bad` by key; the two live entries tie, and
        // the refusal lists them: the unread file does not hide the ambiguity.
        let r = box_of_four();
        write_bad_entry(&r);
        let out = show_of(&r, &["2026-11"]);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains("equally well"), "{out:?}");
        assert!(out.stdout.contains("2026-11-05-new"), "{out:?}");
        assert!(out.stdout.contains("2026-11-01-old"), "{out:?}");
        assert!(!out.stdout.contains(BAD_ENTRY), "{out:?}");
        assert!(!out.stdout.contains("cannot be read"), "{out:?}");
    }

    #[test]
    fn list_without_status_counts_terminal_and_archived_entries_apart() {
        // Two terminal entries and one archived: the two hidden numbers differ, so a swap shows.
        let r = Repo::new();
        r.ledger("k");
        r.entry_with("k", "2026-11-05-live", "Live", "open", "2026-11-05", false);
        r.entry_with("k", "2026-11-04-d1", "D1", "fixed", "2026-11-04", false);
        r.entry_with("k", "2026-11-03-d2", "D2", "fixed", "2026-11-03", false);
        r.entry_with("k", "2026-10-01-gone", "Gone", "open", "2026-10-01", true);
        let out = list_of(&r, &[]);
        assert_eq!(
            out.stdout,
            "2026-11-05-live  open  Live\n\
             1 live of 4 entries; 2 terminal and 1 archived are not shown (--all)\n"
        );
        let v = parse(&call(&r, Some("k"), Some("list"), &[], false, true));
        assert_eq!(
            v["hidden"],
            serde_json::json!({"terminal": 2, "archived": 1})
        );
    }

    #[test]
    fn find_json_is_one_object_with_the_shape() {
        let r = box_of_four();
        entry_with_body(
            &r,
            "2026-11-06-body",
            "Body hit",
            false,
            "x\nthe NEEDLE is here\n",
        );
        r.entry_with(
            "k",
            "2026-11-07-title",
            "A needle title",
            "open",
            "2026-11-07",
            false,
        );
        let out = call(&r, Some("k"), Some("find"), &["needle"], false, true);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.ends_with("}\n") && out.stdout.matches('\n').count() == 1);
        assert_eq!(
            parse(&out),
            serde_json::json!({
                "shown": true,
                "key": "k",
                "text": "needle",
                "hits": [
                    {"key": "2026-11-07-title", "status": "open", "title": "A needle title",
                     "path": "docs/trackers/ledgers/k/2026-11-07-title.md",
                     "line": null, "match": "A needle title"},
                    {"key": "2026-11-06-body", "status": "open", "title": "Body hit",
                     "path": "docs/trackers/ledgers/k/2026-11-06-body.md",
                     "line": 9, "match": "the NEEDLE is here"},
                ],
                "searched": 4,
                "not_searched": {"terminal": 1, "archived": 1},
                "not_read": 0,
                "unparsed": [],
                "unread": [],
            })
        );
    }

    /// `--json` after the first argument of a verb reaches the verb as an argument (the parser takes
    /// every token after the first value as a value), so each read verb honours it there.
    #[test]
    fn a_json_flag_after_the_arguments_of_a_read_verb_is_honoured() {
        let r = box_of_four();
        let find = call(
            &r,
            Some("k"),
            Some("find"),
            &["one", "--json"],
            false,
            false,
        );
        assert_eq!(find.code, 0, "{find:?}");
        let v = parse(&find);
        assert_eq!(v["shown"], true, "{find:?}");
        assert_eq!(v["text"], "one", "{find:?}");
        assert_eq!(v["hits"].as_array().unwrap().len(), 2, "{find:?}");

        let list = call(
            &r,
            Some("k"),
            Some("list"),
            &["--all", "--json"],
            false,
            false,
        );
        assert_eq!(list.code, 0, "{list:?}");
        let v = parse(&list);
        assert_eq!(v["shown"], true, "{list:?}");
        assert_eq!(v["entries"].as_array().unwrap().len(), 4, "{list:?}");

        let show = call(
            &r,
            Some("k"),
            Some("show"),
            &["new", "--full", "--json"],
            false,
            false,
        );
        assert_eq!(show.code, 0, "{show:?}");
        let v = parse(&show);
        assert_eq!(v["shown"], true, "{show:?}");
        assert_eq!(v["key"], "2026-11-05-new", "{show:?}");

        // A refusal keeps the shape that was asked for.
        let refused = call(
            &r,
            Some("k"),
            Some("find"),
            &["--all", "--json"],
            false,
            false,
        );
        assert_eq!(refused.code, 2, "{refused:?}");
        assert_eq!(parse(&refused)["done"], false, "{refused:?}");
    }

    #[test]
    fn without_json_takes_every_json_flag_out_and_keeps_the_rest_in_order() {
        let args: Vec<String> = ["a", "--json", "b", "--json"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(
            without_json(&args, false),
            (vec!["a".into(), "b".into()], true)
        );
        assert_eq!(without_json(&args[..1], false), (vec!["a".into()], false));
        assert_eq!(without_json(&args[..1], true), (vec!["a".into()], true));
    }

    #[test]
    fn find_clips_a_long_matching_line_to_120_and_names_an_unparsed_file() {
        let r = Repo::new();
        r.ledger("k");
        let line = format!("needle {}", "y".repeat(300));
        entry_with_body(&r, "2026-11-05-long", "Long", false, &format!("{line}\n"));
        r.write(
            "docs/trackers/ledgers/k/2026-11-06-bad.md",
            "---\nentry_kind: f\nstatus: open\n---\nneedle\n",
        );
        let out = find_of(&r, &["needle"]);
        let shown = out.stdout.lines().nth(1).unwrap();
        let shown = shown.strip_prefix("  L8: ").unwrap();
        assert_eq!(shown.chars().count(), 120, "{shown:?}");
        assert!(shown.ends_with('…'), "{shown:?}");
        let last = out.stdout.lines().last().unwrap();
        assert!(
            last.contains("1 file does not parse: codescout box k check"),
            "{last}"
        );
        let json = parse(&call(&r, Some("k"), Some("find"), &["needle"], false, true));
        assert_eq!(json["hits"][0]["match"], line.as_str());
    }
}
