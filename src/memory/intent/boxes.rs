//! The box route: the box verbs (`add`, `edit`, `now`, `close`, `list`, query) applied to the
//! entries of a box through the `doc` tool.
//!
//! A box is a lifecycle collection: a folder whose `readme.md` declares `entry_kinds`, `fields`,
//! `statuses` and `initial_status`. Every write here goes through `doc`, the one write door of the
//! collection, so each guard `doc` has applies unchanged; a `kind`, field or status the readme does
//! not declare is refused by `doc`, and the refusal passes through with the declared values added
//! to its message ([`naming_the_declared`]). One check is this module's own: `close` takes only a
//! status the readme declares terminal, which `doc(update)` does not check. This module opens no
//! file. It never touches a `LibToolContext`: it takes the registered `doc` tool and the caller's
//! [`ToolContext`].
//!
//! The write lock is the caller's: the server takes the cross-process lock for the `memory` call, and
//! the nested `doc` call takes no second one.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;
use serde_json::{json, Value};

use crate::librarian::tools::derived_read::reference_of;
use crate::memory::intent::in_scope;
use crate::memory::intent::text::replace_section;
use crate::tools::file_summary::{parse_all_headings, strip_inline_formatting, HeadingInfo};
use crate::tools::{RecoverableError, Tool, ToolContext};

/// Files a new entry of `kind` titled `subject` in the box `box_key`, with `content` as its body and
/// `fields` as its declared fields. Refuses when a live entry of the box has the same normalised
/// title, naming that entry's path; otherwise calls `doc(create)`, which checks the kind, the fields
/// and the key against the readme and refuses what it does not declare.
///
/// The answer says the entry is not committed: an entry made through MCP is written to the working
/// tree only, and is committed with git like any other file. The box's own `add` verb
/// (`codescout box <key> add`) commits only the files its run creates, so it cannot commit this
/// one; it files a new entry.
pub(crate) async fn box_add(
    doc: &dyn Tool,
    ctx: &ToolContext,
    box_key: &str,
    kind: &str,
    subject: &str,
    content: &str,
    fields: Option<&Value>,
) -> Result<Value> {
    let bx = open_box(doc, ctx, box_key).await?;
    let wanted = normalise(subject);
    if let Some(existing) = live_entries(doc, ctx, &bx, None)
        .await?
        .0
        .into_iter()
        .find(|e| normalise(&e.title) == wanted)
    {
        return Err(refuse(
            format!(
                "box `{box_key}` already has a live entry with this title: {} (`{}`)",
                existing.path, existing.title
            ),
            format!(
                "do not file it again; change it with memory(action=\"edit\"), \
                 memory(action=\"now\") or memory(action=\"close\", box=\"{box_key}\", \
                 subject=\"{}\")",
                existing.title
            ),
        ));
    }
    let mut input = json!({
        "action": "create",
        "collection": box_key,
        "kind": kind,
        "title": subject,
        "body": content,
    });
    if let Some(fields) = fields {
        input["extra"] = fields.clone();
    }
    let created = doc
        .call(input, ctx)
        .await
        .map_err(|e| naming_the_declared(&bx, e))?;
    // `created` names the file by `abs_path` when it has one, else by `rel_path`, and the document
    // by `id` when it has one, else by `key`: the derived path drops the first of each where a key
    // can address the document (E4c-2).
    let path = created["abs_path"]
        .as_str()
        .or(created["rel_path"].as_str())
        .unwrap_or_default();
    Ok(json!({
        "box": box_key,
        "entry": {
            "title": subject,
            "path": path,
            "id": reference_of(&created),
            "key": created["key"],
        },
        "committed": false,
        "hint": format!(
            "the entry file {path} is in the working tree and is not committed; commit it with \
             git like any other file, by this repository's commit rule"
        ),
    }))
}

/// What a box is: its key, its folder and what its readme declares: the entry kinds, the field
/// names, and the status words with their class (`open`, `blocked`, `deferred`, `terminal`).
///
/// The folder is known in the coordinates `doc` names the readme in: `rel_dir`, repository-relative
/// with no trailing separator, from the readme's `rel_path` (the derived path gives one), and
/// `abs_dir`, absolute, from its `abs_path` (the old catalog gives only that one; the derived path
/// gives no `abs_path`, E4c2-R3). `dir` is the one
/// shown: the absolute folder when there is one, else the repository-relative one. The entries are
/// looked up and told apart by the repository-relative folder when there is one, else by the
/// absolute one, as the `find` items of the same path carry them.
struct BoxInfo {
    key: String,
    dir: String,
    rel_dir: Option<String>,
    abs_dir: Option<String>,
    entry_kinds: Vec<String>,
    fields: Vec<String>,
    statuses: BTreeMap<String, String>,
}

impl BoxInfo {
    /// The prefix a `doc(find)` `rel_path` filter takes to reach the files of the folder: the
    /// repository-relative folder when `doc(get)` named the readme by `rel_path` (the derived
    /// path compares the filter with the repository-relative path, so an absolute prefix matches no
    /// row there, I7), else the absolute one (the old catalog compares it with the absolute path).
    /// A readme at the repository root has no folder to name: its prefix is empty.
    fn find_prefix(&self) -> String {
        let folder = self
            .rel_dir
            .as_deref()
            .or(self.abs_dir.as_deref())
            .unwrap_or(&self.dir);
        if folder.is_empty() {
            String::new()
        } else {
            format!("{folder}/")
        }
    }

    /// Whether the `doc(find)` item is a file directly in the box folder that is not the readme,
    /// the index or the statistics. The item's `rel_path` is compared with the repository-relative
    /// folder, else its `abs_path` with the absolute one; an item that gives no path in the
    /// coordinates the folder is known in is not an entry.
    fn holds_entry(&self, item: &Value) -> bool {
        let (path, folder) = match (
            item["rel_path"].as_str(),
            self.rel_dir.as_deref(),
            item["abs_path"].as_str(),
            self.abs_dir.as_deref(),
        ) {
            (Some(path), Some(folder), _, _) | (_, _, Some(path), Some(folder)) => (path, folder),
            _ => return false,
        };
        let path = Path::new(path);
        path.parent() == Some(Path::new(folder))
            && path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| !NOT_ENTRIES.contains(&n))
    }
}

/// One live entry of a box, as `doc(find)` lists it. `id` is what names the entry in the next
/// `doc` call ([`reference_of`]): the item's `id` when it has one, else its `key`. `path` is what
/// shows where the file is: the item's `abs_path` when it has one, else its `rel_path`.
#[derive(Debug)]
struct Entry {
    id: String,
    title: String,
    status: String,
    path: String,
}

/// The files of a box folder that are not entries.
const NOT_ENTRIES: [&str; 3] = ["readme.md", "index.md", "statistics.md"];

/// How many rows one `doc(find)` page asks for (the tool's own cap is 500).
const PAGE: usize = 200;

/// How many chunk hits of one artifact a `doc(find, semantic=…)` page can hold: `doc(find)` keeps
/// the best two chunks per artifact (the `2` passed to `semantic_find` in
/// `src/librarian/tools/find.rs`). A box query sizes its page by it, so that entries counted once
/// can still fill `limit`.
const HITS_PER_ARTIFACT: usize = 2;

/// A refusal of the caller's input: `RecoverableError`, so the agent gets the hint and retries.
fn refuse(message: impl Into<String>, hint: impl Into<String>) -> anyhow::Error {
    RecoverableError::with_hint(message, hint).into()
}

/// A title as the duplicate check compares it: lowercase, punctuation removed, whitespace
/// collapsed (the rule of `.codescout/scripts/residuals/add.py:normalise`). The read verbs of a
/// box (`cli::boxes::read`) name an entry by a title with the same rule.
pub(crate) fn normalise(title: &str) -> String {
    title
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '_' || c.is_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The absolute folder `rel` (repository-relative, forward slashes, possibly empty) under `root`,
/// as a string with no trailing separator.
fn join_folder(root: &Path, rel: &str) -> String {
    let root = root.to_string_lossy();
    if rel.is_empty() {
        root.into_owned()
    } else {
        format!("{}/{rel}", root.trim_end_matches('/'))
    }
}

/// Reads the readme of the box `key` through `doc(get)`: the box folder is the readme's parent, and
/// the entry kinds, fields and status words (with their classes) are the readme's.
///
/// The folder is taken from the readme's `rel_path` (repository-relative) and from its `abs_path`,
/// each when `doc(get)` names it (see [`BoxInfo`]); an answer with neither names no folder.
async fn open_box(doc: &dyn Tool, ctx: &ToolContext, key: &str) -> Result<BoxInfo> {
    let got = doc.call(json!({ "action": "get", "id": key }), ctx).await?;
    let kind = got["kind"].as_str().unwrap_or_default();
    if kind != "collection" {
        return Err(refuse(
            format!("`{key}` names a document of kind `{kind}`, not a box"),
            "pass the key of a box (a collection readme), such as `residuals`",
        ));
    }
    let folder_of = |readme: &str| -> Result<String> {
        Ok(Path::new(readme)
            .parent()
            .and_then(Path::to_str)
            .ok_or_else(|| anyhow::anyhow!("the readme of box `{key}` ({readme}) has no folder"))?
            .to_string())
    };
    let rel_dir = got["rel_path"].as_str().map(folder_of).transpose()?;
    let abs_dir = got["abs_path"].as_str().map(folder_of).transpose()?;
    let dir = abs_dir.clone().or_else(|| rel_dir.clone()).ok_or_else(|| {
        anyhow::anyhow!("doc(get) answered for box `{key}` without an abs_path or a rel_path")
    })?;
    // A semantic `find` answered from the old catalog carries `abs_path` and no `rel_path`: that is
    // every semantic `find` of a context without a derived vector store, and every one at scope
    // `umbrella` or `all`. On an opted-in checkout with a derived vector store, a semantic `find`
    // at scope `project` or `repo` reads the derived index (E5a-R6) and its items carry `rel_path`
    // and no `abs_path`. When the readme is named by `rel_path` only (the derived path drops
    // `abs_path`, E4c-2), the absolute folder old-catalog items are compared with is the
    // repository root's `rel_dir`. `dir`, the folder shown, stays as the readme named it.
    let abs_dir = match (abs_dir, rel_dir.as_deref()) {
        (None, Some(rel)) => match ctx.agent.project_root().await {
            Some(root) => {
                let git_root =
                    crate::librarian::current_project::lookup_git_root(&root).unwrap_or(root);
                Some(join_folder(&git_root, rel))
            }
            None => None,
        },
        (abs, _) => abs,
    };
    let declared = &got["extra"];
    let entry_kinds = declared["entry_kinds"]
        .as_array()
        .map(|kinds| {
            kinds
                .iter()
                .filter_map(|k| k.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let fields = declared["fields"]
        .as_object()
        .map(|fields| fields.keys().cloned().collect())
        .unwrap_or_default();
    let statuses = declared["statuses"]
        .as_object()
        .map(|words| {
            words
                .iter()
                .filter_map(|(word, class)| Some((word.clone(), class.as_str()?.to_string())))
                .collect()
        })
        .unwrap_or_default();
    Ok(BoxInfo {
        key: key.to_string(),
        dir,
        rel_dir,
        abs_dir,
        entry_kinds,
        fields,
        statuses,
    })
}

/// Adds what the box declares to a refusal of `doc(create)` that names a kind, a status or a field
/// the readme does not declare without saying which ones it does. The refusal passes through; only
/// its message gets the list appended, so the agent can correct the call at once.
fn naming_the_declared(bx: &BoxInfo, mut e: anyhow::Error) -> anyhow::Error {
    let Some(refusal) = e.downcast_mut::<RecoverableError>() else {
        return e;
    };
    let mut declared = Vec::new();
    if refusal.message.contains("entry_kind \"") {
        declared.push(format!("entry_kinds: {}", bx.entry_kinds.join(", ")));
    }
    if refusal.message.contains("status \"") {
        let words: Vec<&str> = bx.statuses.keys().map(String::as_str).collect();
        declared.push(format!("statuses: {}", words.join(", ")));
    }
    if refusal.message.contains("is not a writable field") {
        declared.push(format!("fields: {}", bx.fields.join(", ")));
    }
    if !declared.is_empty() {
        refusal.message = format!(
            "{} (box `{}` declares {})",
            refusal.message,
            bx.key,
            declared.join("; ")
        );
    }
    e
}

/// The live entries of the box, as `doc(find)` returns them by default (archived rows are hidden):
/// the rows directly in the box folder, without the readme, index or statistics, each entry once.
/// Without `semantic`, every live entry, page by page. With `semantic`, one page of the best
/// matches, in rank order: room for `limit` entries plus one, so the caller can tell that more
/// match, and the flag is true when `doc` filled the page, so rows past it were not seen (rows that
/// are not entries, such as files in a nested folder, can use up its room).
async fn live_entries(
    doc: &dyn Tool,
    ctx: &ToolContext,
    bx: &BoxInfo,
    semantic: Option<(&str, usize)>,
) -> Result<(Vec<Entry>, bool)> {
    let prefix = bx.find_prefix();
    let mut entries = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut offset = 0;
    loop {
        let mut input = json!({
            "action": "find",
            "filter": { "rel_path": { "contains": prefix } },
            "offset": offset,
        });
        // How many rows this page can hold: what is asked, within `doc(find)`'s own cap.
        let room = match semantic {
            // A semantic page holds chunk hits, up to `HITS_PER_ARTIFACT` of one artifact, and not
            // every artifact is an entry (the readme can be one). So ask for room for `limit`
            // entries plus one (to see whether more match) plus the files that are not entries,
            // each at its most hits: then a page that is not full has shown every entry it ranks.
            Some((query, limit)) => {
                let asked = rows_asked(limit);
                input["semantic"] = json!(query);
                input["limit"] = json!(asked);
                asked.min(crate::librarian::tools::find::MAX_LIMIT)
            }
            None => {
                input["limit"] = json!(PAGE);
                PAGE
            }
        };
        let page = doc.call(input, ctx).await?;
        let items = page["items"].as_array().ok_or_else(|| {
            anyhow::anyhow!("doc(find) answered for box `{}` without items", bx.key)
        })?;
        for item in items {
            let (Some(id), Some(path)) = (
                reference_of(item),
                item["abs_path"].as_str().or(item["rel_path"].as_str()),
            ) else {
                continue;
            };
            // A semantic page can hold two chunk hits of one artifact; the first is the better
            // ranked, and the entry is listed once, at that rank.
            if !seen.insert(id.clone()) {
                continue;
            }
            if bx.holds_entry(item) {
                entries.push(Entry {
                    id,
                    title: item["title"].as_str().unwrap_or_default().to_string(),
                    status: item["status"].as_str().unwrap_or_default().to_string(),
                    path: path.to_string(),
                });
            }
        }
        offset += items.len();
        if semantic.is_some() {
            return Ok((entries, items.len() >= room));
        }
        if items.len() < PAGE {
            return Ok((entries, false));
        }
    }
}

/// Replaces `old_string` by `new_string` in the body of the live entry titled `subject`. `old_string`
/// must occur exactly once in the entry's body (its frontmatter is not touched).
pub(crate) async fn box_edit(
    doc: &dyn Tool,
    ctx: &ToolContext,
    box_key: &str,
    subject: &str,
    old_string: &str,
    new_string: &str,
) -> Result<Value> {
    let bx = open_box(doc, ctx, box_key).await?;
    let entry = find_entry(doc, ctx, &bx, subject).await?;
    rewrite(doc, ctx, &bx, &entry, None, |body| {
        edit_in_entry(body, old_string, new_string)
    })
    .await?;
    Ok(written(&bx, &entry))
}

/// The entry's body with `old_string` replaced once. The section functions of [`super::text`] edit
/// inside one named section; a box edit names an entry, so its scope is the entry's whole body.
fn edit_in_entry(body: &str, old_string: &str, new_string: &str) -> Result<String> {
    if old_string.is_empty() {
        return Err(refuse(
            "`old_string` is empty",
            "pass the text to replace, copied from the entry",
        ));
    }
    match body.matches(old_string).count() {
        0 => Err(refuse(
            "`old_string` was not found in the entry",
            "read the entry and copy the text to replace exactly, whitespace included",
        )),
        1 => Ok(body.replacen(old_string, new_string, 1)),
        n => Err(refuse(
            format!("`old_string` was found {n} times in the entry"),
            "add the text around it until it occurs once",
        )),
    }
}

/// Replaces the `## Now` section of the live entry titled `subject`, of any entry kind, or adds the
/// section when the entry has none. A `Now` at another level than the entry's sections is the one
/// replaced ([`entry_section`]).
pub(crate) async fn box_now(
    doc: &dyn Tool,
    ctx: &ToolContext,
    box_key: &str,
    subject: &str,
    content: &str,
) -> Result<Value> {
    let bx = open_box(doc, ctx, box_key).await?;
    let entry = find_entry(doc, ctx, &bx, subject).await?;
    rewrite(doc, ctx, &bx, &entry, None, |body| {
        Ok(replace_section(body, &entry_section(body, "Now"), content)?.content)
    })
    .await?;
    Ok(written(&bx, &entry))
}

/// The subject that names the entry section `name` (`Now`, `Closed`) where the entry has it. The
/// verb fixes the name, so the caller cannot spell its level: when headings of that name exist at
/// levels from `##` down, the name spelled at the shallowest of them (`### Now`); when none does,
/// the bare name, so the section is created at the entry's section level.
pub(crate) fn entry_section(body: &str, name: &str) -> String {
    entry_section_heading(body, name).map_or_else(
        || name.to_string(),
        |heading| format!("{} {name}", "#".repeat(heading.level)),
    )
}

/// The heading of `body` that [`entry_section`] spells for `name`, as the entry has it: the first,
/// in document order, of the shallowest headings from `##` down whose text is `name` once case and
/// inline formatting are set aside. `None` when the entry has no such heading.
pub(crate) fn entry_section_heading(body: &str, name: &str) -> Option<HeadingInfo> {
    let wanted = name.to_lowercase();
    let mut found: Option<HeadingInfo> = None;
    for heading in parse_all_headings(body) {
        let named = heading.level >= 2
            && strip_inline_formatting(heading.text.trim_start_matches('#')).to_lowercase()
                == wanted;
        if named
            && found
                .as_ref()
                .is_none_or(|first| heading.level < first.level)
        {
            found = Some(heading);
        }
    }
    found
}

/// Closes the live entry titled `subject`: writes `content` as its `## Closed` section (replacing
/// one that is there, at the level the entry has it: [`entry_section`]) and sets `status` in the
/// same `doc(update)`. `status` must be a terminal
/// status the box's readme declares. `doc(update)` accepts a declared non-terminal status (`open`),
/// so this check is ours.
pub(crate) async fn box_close(
    doc: &dyn Tool,
    ctx: &ToolContext,
    box_key: &str,
    subject: &str,
    status: &str,
    content: &str,
) -> Result<Value> {
    let bx = open_box(doc, ctx, box_key).await?;
    let terminal: Vec<&str> = bx
        .statuses
        .iter()
        .filter(|(_, class)| class.as_str() == "terminal")
        .map(|(word, _)| word.as_str())
        .collect();
    if !terminal.contains(&status) {
        let message = match bx.statuses.get(status) {
            Some(class) => {
                format!("`{status}` is a `{class}` status of box `{box_key}`, not a terminal one")
            }
            None => format!("`{status}` is not a status that box `{box_key}` declares"),
        };
        let hint = if terminal.is_empty() {
            format!("box `{box_key}` declares no terminal status, so it cannot close an entry")
        } else {
            format!("close with a terminal status: {}", terminal.join(", "))
        };
        return Err(refuse(message, hint));
    }
    let entry = find_entry(doc, ctx, &bx, subject).await?;
    rewrite(doc, ctx, &bx, &entry, Some(status), |body| {
        Ok(replace_section(body, &entry_section(body, "Closed"), content)?.content)
    })
    .await?;
    let mut answer = written(&bx, &entry);
    answer["status"] = json!(status);
    Ok(answer)
}

/// Lists the live entries of the box: title, status, path and id of each.
pub(crate) async fn box_list(doc: &dyn Tool, ctx: &ToolContext, box_key: &str) -> Result<Value> {
    let bx = open_box(doc, ctx, box_key).await?;
    let (entries, _) = live_entries(doc, ctx, &bx, None).await?;
    Ok(listing(
        &bx,
        &entries,
        format!(
            "box `{}` has no live entry in {} (archived entries are not listed)",
            bx.key, bx.dir
        ),
    ))
}

/// The answer of a listing or a query: the box, its folder, the entries. An empty answer carries
/// `note`, which names the scope that was examined, so a zero is not read as an absence elsewhere.
fn listing(bx: &BoxInfo, entries: &[Entry], empty_note: String) -> Value {
    let mut answer = json!({
        "box": bx.key,
        "dir": bx.dir,
        "count": entries.len(),
        "entries": entries
            .iter()
            .map(|e| json!({ "title": e.title, "status": e.status, "path": e.path, "id": e.id }))
            .collect::<Vec<_>>(),
    });
    if entries.is_empty() {
        answer["note"] = json!(empty_note);
    }
    answer
}

/// Searches the box by meaning: `doc(find, semantic=query)` restricted to the box folder, at most
/// `limit` live entries. Entries of other boxes are never returned. `has_more` says whether more
/// entries may match than `limit` let through: one entry past `limit` came back, or `doc` filled
/// its page, so rows past it were not seen. `more_hint` then says what to do: a larger `limit`
/// below the top one, a narrower `query` at the top (see [`more_hint`]).
pub(crate) async fn box_query(
    doc: &dyn Tool,
    ctx: &ToolContext,
    box_key: &str,
    query: &str,
    limit: usize,
) -> Result<Value> {
    let bx = open_box(doc, ctx, box_key).await?;
    let (mut entries, page_full) = live_entries(doc, ctx, &bx, Some((query, limit))).await?;
    let has_more = entries.len() > limit || page_full;
    entries.truncate(limit);
    let mut answer = listing(
        &bx,
        &entries,
        format!(
            "no live entry of box `{}` (folder {}) came back for `{query}`; \
             entries of other boxes are not searched",
            bx.key, bx.dir
        ),
    );
    answer["query"] = json!(query);
    answer["has_more"] = json!(has_more);
    if has_more {
        answer["more_hint"] = json!(more_hint(&bx.key, limit));
    }
    Ok(answer)
}
/// The largest `limit` whose page of `doc(find)` rows has room for that many entries at their most
/// hits: past it, the rows a box query asks of `doc(find)` exceed `doc(find)`'s own cap, so
/// `doc(find)` returns the same capped page. A larger `limit` can still show more entries of that
/// page (the query truncates after the dedupe), but no row past it.
fn largest_useful_limit() -> usize {
    (crate::librarian::tools::find::MAX_LIMIT / HITS_PER_ARTIFACT)
        .saturating_sub(1 + NOT_ENTRIES.len())
}

/// What to do when more entries of box `key` may match than `limit` let through. Below the top it
/// names a larger `limit`, never one past the top; at the top it says the page is capped and names
/// `query`.
fn more_hint(key: &str, limit: usize) -> String {
    let top = largest_useful_limit();
    if limit < top {
        format!(
            "more entries of box `{key}` may match than the {limit} shown; pass limit={} or refine \
             `query`",
            limit.saturating_mul(2).min(top)
        )
    } else {
        format!(
            "more entries of box `{key}` may match than the {limit} shown; past limit={top} the \
             page `doc(find)` returns is capped, so a larger limit reaches no row past that page; \
             refine `query`"
        )
    }
}

/// How many rows a semantic page asks of `doc(find)` to show `limit` entries and see one more:
/// every entry and every file that is not an entry may take `HITS_PER_ARTIFACT` rows.
fn rows_asked(limit: usize) -> usize {
    limit
        .saturating_add(1 + NOT_ENTRIES.len())
        .saturating_mul(HITS_PER_ARTIFACT)
}

/// The one live entry whose normalised title equals the normalised `subject`. No match is refused
/// with the nearest live titles and the box; two are refused naming both paths.
async fn find_entry(
    doc: &dyn Tool,
    ctx: &ToolContext,
    bx: &BoxInfo,
    subject: &str,
) -> Result<Entry> {
    let wanted = normalise(subject);
    let (mut hits, others): (Vec<Entry>, Vec<Entry>) = live_entries(doc, ctx, bx, None)
        .await?
        .0
        .into_iter()
        .partition(|e| normalise(&e.title) == wanted);
    match hits.len() {
        1 => Ok(hits.remove(0)),
        0 => {
            let near = nearest_titles(&others, &wanted);
            let seen = if near.is_empty() {
                format!("the box has no live entry in {}", bx.dir)
            } else {
                format!("nearest live titles: {}", near.join(" | "))
            };
            Err(refuse(
                format!(
                    "box `{}` has no live entry titled `{subject}`; {seen}",
                    bx.key
                ),
                format!(
                    "use a title as memory(action=\"list\", box=\"{}\") shows it, or create the \
                     entry with memory(action=\"add\", box=\"{}\", kind=…, subject=\"{subject}\", \
                     content=…)",
                    bx.key, bx.key
                ),
            ))
        }
        n => Err(refuse(
            format!(
                "box `{}` has {n} live entries titled `{subject}`: {}",
                bx.key,
                hits.iter()
                    .map(|e| e.path.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            "retitle or close all but one of them, so that the title names one entry",
        )),
    }
}

/// Up to five titles of `entries`, those sharing the most words with `wanted` (normalised) first.
fn nearest_titles(entries: &[Entry], wanted: &str) -> Vec<String> {
    let words: Vec<&str> = wanted.split(' ').collect();
    let mut scored: Vec<(usize, &str)> = entries
        .iter()
        .map(|e| {
            let title = normalise(&e.title);
            let shared = title.split(' ').filter(|w| words.contains(w)).count();
            (shared, e.title.as_str())
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(b.1)));
    scored
        .into_iter()
        .take(5)
        .map(|(_, title)| title.to_string())
        .collect()
}

/// Reads the entry's body, applies `change` to it and writes the result back with `status` when
/// one is given. A refusal of `change` names the entry and the box.
async fn rewrite(
    doc: &dyn Tool,
    ctx: &ToolContext,
    bx: &BoxInfo,
    entry: &Entry,
    status: Option<&str>,
    change: impl FnOnce(&str) -> Result<String>,
) -> Result<()> {
    let got = doc
        .call(
            json!({ "action": "get", "id": entry.id, "full": true }),
            ctx,
        )
        .await?;
    // A body `doc(get)` cut short must never be written back: the rest of it would be lost.
    if got.get("overflow").is_some_and(|o| !o.is_null()) {
        return Err(refuse(
            format!(
                "the entry {} is longer than `doc` returns in one read, so it cannot be \
                 rewritten here",
                entry.path
            ),
            format!(
                "change one section of it with doc(action=\"update\", id=\"{}\", \
                 patch={{body_edits:[{{heading:\"Now\", action:\"edit\", old_string:\"…\", \
                 new_string:\"…\"}}]}}) (any heading of the entry), or split the entry",
                entry.id
            ),
        ));
    }
    let Some(body) = got["body"].as_str() else {
        return Err(anyhow::anyhow!(
            "doc(get) returned no body for {}: {}",
            entry.path,
            got["body_error"]
        ));
    };
    let scope = format!("entry `{}` of box `{}`", entry.path, bx.key);
    let new_body = change(body).map_err(|e| in_scope(&scope, e))?;
    let mut patch = json!({ "body": new_body });
    if let Some(status) = status {
        patch["status"] = json!(status);
    }
    // `force` lifts the whole-body shrink guard of `doc(update)`. The guard is there for a caller
    // that overwrites a body it did not read; this body was read a moment ago and `change` touched
    // one section of it, so a smaller section can only shrink the entry by what the caller
    // replaced. The topic route writes without that guard for the same reason.
    doc.call(
        json!({ "action": "update", "id": entry.id, "patch": patch, "force": true }),
        ctx,
    )
    .await?;
    Ok(())
}

/// The answer of a verb that changed an entry: not committed, as every box write through MCP.
fn written(bx: &BoxInfo, entry: &Entry) -> Value {
    json!({
        "box": bx.key,
        "entry": { "title": entry.title, "path": entry.path, "id": entry.id },
        "committed": false,
        "hint": "the change is in the working tree and is not committed",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use serde_json::json;
    use tempfile::TempDir;

    use crate::librarian::adapter::adapters_for;
    use crate::librarian::artifact_store::test_support::InMemoryArtifactStore;
    use crate::librarian::artifact_store::ArtifactVectorStore;
    use crate::librarian::catalog::{chunk, Catalog};
    use crate::librarian::embedding::EmbeddingService;
    use crate::librarian::tools::TestToolContextBuilder;
    use crate::librarian::workspace::Root;

    const VECTOR: [f32; 4] = [1.0, 0.0, 0.0, 0.0];

    /// One vector for every text, so which entries a query returns is a property of the filter,
    /// not of an embedding model.
    struct UnitEmbedder;

    #[async_trait::async_trait]
    impl codescout_embed::Embedder for UnitEmbedder {
        fn dimensions(&self) -> usize {
            VECTOR.len()
        }
        async fn embed(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>> {
            Ok(texts.iter().map(|_| VECTOR.to_vec()).collect())
        }
    }

    /// A git checkout in a tempdir, the real `doc` tool (the registered adapter) over a catalog
    /// that has the checkout as its one root and a vector store, and the core context a `memory`
    /// call hands down. The boxes are made through `doc` itself.
    struct Fixture {
        _tmp: TempDir,
        root: PathBuf,
        doc: Arc<dyn Tool>,
        ctx: ToolContext,
        lib: Arc<crate::librarian::tools::ToolContext>,
        store: Arc<InMemoryArtifactStore>,
    }

    /// Mirrors `core_ctx_for_guard` in `src/librarian/adapter.rs`: the adapter reads the active
    /// project from the core context's agent.
    async fn core_ctx(root: &Path) -> ToolContext {
        ToolContext {
            agent: crate::agent::Agent::new(Some(root.to_path_buf()))
                .await
                .unwrap(),
            lsp: crate::lsp::LspManager::new_arc(),
            output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
            progress: None,
            peer: None,
            section_coverage: Arc::new(std::sync::Mutex::new(
                crate::tools::section_coverage::SectionCoverage::new(),
            )),
            guide_hints_emitted: Arc::new(parking_lot::Mutex::new(
                crate::tools::guide_ledger::GuideLedger::mid_session(),
            )),
            workspace_override: None,
        }
    }

    async fn fixture() -> Fixture {
        let tmp = TempDir::new().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap().join("proj");
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        git2::Repository::init(&root).unwrap();
        assemble(tmp, root, false).await
    }

    /// [`fixture`] over a checkout that has opted in to the derived read: `doc` reads its derived
    /// index, so `find` and `get` answer with `key` and `rel_path` beside `id` and `abs_path`.
    async fn derived_fixture() -> Fixture {
        let (tmp, root) = crate::librarian::derived::testkit::opted_in(&[]);
        assemble(tmp, root, true).await
    }

    async fn assemble(tmp: TempDir, root: PathBuf, derived: bool) -> Fixture {
        let store = Arc::new(InMemoryArtifactStore::default());
        let mut builder = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_root(Root {
                name: "r".into(),
                path: root.clone(),
            })
            .with_embedding(Arc::new(EmbeddingService::new(Arc::new(UnitEmbedder))))
            .with_artifact_store(store.clone());
        if derived {
            builder = builder.with_derived_reads();
        }
        let lib = Arc::new(builder.build());
        let doc = adapters_for(lib.clone())
            .into_iter()
            .find(|t| t.name() == "doc")
            .expect("the `doc` tool must be registered");
        let ctx = core_ctx(&root).await;
        Fixture {
            _tmp: tmp,
            root,
            doc,
            ctx,
            lib,
            store,
        }
    }

    /// `doc` as the derived path answers once a key can address every document (E4c-2): the same
    /// tool, with `id` and `abs_path` taken out of every object it returns (the head of a `get`,
    /// the result of a `create`, each item of a `find`). The consumer under test then has only
    /// `key` and `rel_path` to go by.
    struct WithoutIds(Arc<dyn Tool>);

    impl WithoutIds {
        fn strip(value: &mut Value) {
            if let Some(obj) = value.as_object_mut() {
                obj.remove("id");
                obj.remove("abs_path");
            }
        }
    }

    #[async_trait::async_trait]
    impl Tool for WithoutIds {
        fn name(&self) -> &str {
            self.0.name()
        }
        fn description(&self) -> &str {
            self.0.description()
        }
        fn input_schema(&self) -> Value {
            self.0.input_schema()
        }
        async fn call(&self, input: Value, ctx: &ToolContext) -> Result<Value> {
            let mut answer = self.0.call(input, ctx).await?;
            Self::strip(&mut answer);
            if let Some(items) = answer["items"].as_array_mut() {
                items.iter_mut().for_each(Self::strip);
            }
            Ok(answer)
        }
    }

    /// The `doc` of `fx` that answers with no `id` and no `abs_path`.
    fn keyed_only(fx: &Fixture) -> Arc<dyn Tool> {
        Arc::new(WithoutIds(fx.doc.clone()))
    }

    /// The directory of the box `key`, as the catalog spells it.
    fn box_dir(fx: &Fixture, key: &str) -> String {
        format!("{}/docs/trackers/ledgers/{key}", fx.root.display())
    }

    /// A box `key`: one entry kind (`finding`), a terminal pair (`done`, `dropped`), a blocked
    /// word (`parked`) and the initial `open`.
    async fn make_box(fx: &Fixture, key: &str) {
        fx.doc
            .call(
                json!({
                    "action": "create",
                    "kind": "collection",
                    "rel_path": format!("docs/trackers/ledgers/{key}/readme.md"),
                    "title": format!("Box {key}"),
                    "extra": {
                        "entry_kinds": ["finding"],
                        "statuses": {
                            "open": "open", "parked": "blocked",
                            "done": "terminal", "dropped": "terminal"
                        },
                        "initial_status": "open"
                    },
                    "body": "A box.\n"
                }),
                &fx.ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("making box {key}: {e:#}"));
    }

    /// Adds a `finding` entry through the box route and returns the answer.
    async fn add(fx: &Fixture, key: &str, title: &str, body: &str) -> Value {
        box_add(&*fx.doc, &fx.ctx, key, "finding", title, body, None)
            .await
            .unwrap_or_else(|e| panic!("adding {title}: {e:#}"))
    }

    fn path_of(answer: &Value) -> String {
        answer["entry"]["path"]
            .as_str()
            .unwrap_or_else(|| panic!("the answer names no entry path: {answer}"))
            .to_string()
    }

    fn read(path: &str) -> String {
        std::fs::read_to_string(path).unwrap()
    }

    fn err_text(result: Result<Value>) -> String {
        format!("{:#}", result.unwrap_err())
    }

    /// The files directly in the box folder, sorted.
    fn files_in(fx: &Fixture, key: &str) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(box_dir(fx, key))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// Chunks and embeds every catalog row, as a reindex with an embedder does, so `doc(find,
    /// semantic=…)` has something to hit.
    async fn embed_all(fx: &Fixture) {
        let rows: Vec<(String, String)> = {
            let cat = fx.lib.catalog.lock();
            let mut stmt = cat
                .conn
                .prepare("SELECT id, abs_path FROM artifact")
                .unwrap();
            let rows = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .map(|r| r.unwrap())
                .collect();
            rows
        };
        for (id, abs_path) in rows {
            let text = read(&abs_path);
            let chunks = {
                let cat = fx.lib.catalog.lock();
                let built = chunk::build_chunks(&id, &text, 2048, 0);
                chunk::replace_chunks(&cat, &id, &built).unwrap()
            };
            for c in chunks {
                fx.store
                    .upsert(
                        &fx.root.to_string_lossy(),
                        &c.chunk_id,
                        &c.artifact_id,
                        &VECTOR,
                    )
                    .await
                    .unwrap();
            }
        }
    }

    fn titles(answer: &Value) -> Vec<String> {
        let mut t: Vec<String> = answer["entries"]
            .as_array()
            .unwrap_or_else(|| panic!("the answer has no entries: {answer}"))
            .iter()
            .map(|e| e["title"].as_str().unwrap().to_string())
            .collect();
        t.sort();
        t
    }

    /// The file's text up to and including the closing `---` of its frontmatter.
    fn head(text: &str) -> &str {
        let end = text[4..].find("\n---\n").expect("a frontmatter block") + 4 + 5;
        &text[..end]
    }

    const SECTIONS: &str = "## Goal\n\nship it\n\n## Now\n\nold state\n\n## Notes\n\nkeep me\n";

    #[tokio::test]
    async fn box_add_creates_an_entry_and_says_it_is_not_committed() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;

        let answer = add(&fx, "notes", "Cache policy", SECTIONS).await;

        assert_eq!(answer["committed"], json!(false), "{answer}");
        let path = path_of(&answer);
        let hint = answer["hint"].as_str().unwrap();
        assert!(
            hint.contains(&path) && hint.contains("commit it with git"),
            "the answer names the uncommitted file and a commit route that works: {answer}"
        );
        assert!(
            !hint.contains("codescout box"),
            "the box's own `add` files a new entry and cannot commit this one: {answer}"
        );
        let text = read(&path);
        assert!(text.contains(SECTIONS), "the body is the entry's: {text}");
        let (fm, _) = crate::librarian::frontmatter::parse(&text).unwrap();
        assert_eq!(
            fm.unwrap().extra.get("entry_kind"),
            Some(&json!("finding")),
            "{text}"
        );
        // Not committed means exactly this: a new file in the working tree, nothing staged.
        let repo = git2::Repository::open(&fx.root).unwrap();
        let rel = path
            .strip_prefix(&format!("{}/", fx.root.display()))
            .unwrap();
        assert_eq!(
            repo.status_file(Path::new(rel)).unwrap(),
            git2::Status::WT_NEW,
            "the entry is untracked"
        );
    }

    #[tokio::test]
    async fn box_add_refuses_a_live_entry_with_the_same_normalised_title() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        let first = add(&fx, "notes", "Cache policy!", "first\n").await;
        let before = files_in(&fx, "notes");

        let err = err_text(
            box_add(
                &*fx.doc,
                &fx.ctx,
                "notes",
                "finding",
                "  cache   POLICY",
                "second\n",
                None,
            )
            .await,
        );

        assert!(
            err.contains(&path_of(&first)),
            "the refusal names the existing entry's path: {err}"
        );
        assert_eq!(
            files_in(&fx, "notes"),
            before,
            "no second file was written: {before:?}"
        );
        assert_eq!(before.len(), 2, "the readme and the one entry: {before:?}");
    }

    #[tokio::test]
    async fn box_add_with_an_undeclared_kind_lists_the_allowed_kinds() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;

        let err =
            err_text(box_add(&*fx.doc, &fx.ctx, "notes", "bogus", "Title", "body\n", None).await);

        assert!(
            err.contains("bogus") && err.contains("finding"),
            "the refusal of `doc` passes through and names the allowed kind: {err}"
        );
        assert_eq!(files_in(&fx, "notes"), ["readme.md"]);
    }

    #[tokio::test]
    async fn box_now_replaces_only_the_now_section() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        let path = path_of(&add(&fx, "notes", "Cache policy", SECTIONS).await);
        let before = read(&path);

        let answer = box_now(&*fx.doc, &fx.ctx, "notes", "cache policy", "fresh state")
            .await
            .unwrap();

        let after = read(&path);
        assert_eq!(
            after,
            before.replace("old state", "fresh state"),
            "only the Now section's text changed, byte for byte, frontmatter included"
        );
        assert_eq!(answer["entry"]["path"], json!(path), "{answer}");
        assert_eq!(answer["committed"], json!(false), "{answer}");
    }

    #[tokio::test]
    async fn box_now_adds_a_now_section_when_missing() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        let path = path_of(&add(&fx, "notes", "Cache policy", "## Goal\n\nship it\n").await);
        let before = read(&path);

        box_now(&*fx.doc, &fx.ctx, "notes", "Cache policy", "fresh state")
            .await
            .unwrap();

        let after = read(&path);
        assert_eq!(head(&after), head(&before), "the frontmatter is untouched");
        assert!(
            after.contains("## Goal\n\nship it\n"),
            "the other section is untouched: {after}"
        );
        assert!(
            after.contains("## Now\n\nfresh state"),
            "the Now section was added: {after}"
        );
    }

    #[test]
    fn entry_section_spells_the_shallowest_level_the_entry_has_the_name_at() {
        assert_eq!(
            entry_section("## Goal\n\ng\n\n### Now\n\ns\n", "Now"),
            "### Now"
        );
        assert_eq!(
            entry_section("## Now\n\na\n\n### Now\n\nb\n", "Now"),
            "## Now"
        );
        assert_eq!(
            entry_section("## Goal\n\ng\n\n#### **now**\n", "Now"),
            "#### Now"
        );
        // Absent, or only the title: the bare name, created at the entry's level.
        assert_eq!(entry_section("## Goal\n\ng\n", "Now"), "Now");
        assert_eq!(entry_section("# Now\n\ng\n", "Now"), "Now");
    }
    /// `entry_section` and `locate` (behind `replace_section`) must agree on names: whatever
    /// heading `entry_section` spells for, `replace_section` replaces that one section instead of
    /// adding a second. Covers case, extra whitespace and inline formatting.
    #[test]
    fn entry_section_names_the_section_replace_section_finds() {
        for heading in [
            "### Now",
            "### now",
            "### NOW",
            "###   Now  ",
            "### **Now**",
            "### `Now`",
            "### _now_",
        ] {
            let body = format!("## Goal\n\ng\n\n{heading}\n\nold state\n\n## Notes\n\nn\n");
            let subject = entry_section(&body, "Now");
            assert_eq!(subject, "### Now", "{heading:?}");
            let content = replace_section(&body, &subject, "fresh")
                .unwrap_or_else(|e| panic!("{heading:?}: {e:#}"))
                .content;
            assert_eq!(
                content,
                format!("## Goal\n\ng\n\n{heading}\n\nfresh\n\n## Notes\n\nn\n"),
                "{heading:?}: the section was replaced in place, not added"
            );
        }
    }

    #[tokio::test]
    async fn box_now_on_a_missing_entry_names_add() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        add(&fx, "notes", "Cache policy", SECTIONS).await;
        add(&fx, "notes", "Retry budget", SECTIONS).await;

        let err = err_text(box_now(&*fx.doc, &fx.ctx, "notes", "Cache polcy", "x").await);

        assert!(err.contains("`notes`"), "the refusal names the box: {err}");
        assert!(
            err.contains("Cache policy") && err.contains("Retry budget"),
            "the refusal lists the nearest live titles: {err}"
        );
        assert!(err.contains("add"), "the refusal names `add`: {err}");
    }

    #[tokio::test]
    async fn box_close_with_a_non_terminal_status_is_refused() {
        // Probed 2026-11-19 against `doc(update)` alone: it refuses an undeclared status (`bogus`)
        // without listing the words, refuses a blocked one (`parked`) only for its missing
        // `revisit_by`, and ACCEPTS a declared non-terminal one (`open`). So the check that a close
        // takes a terminal status, and the list of them, is `box_close`'s own, made from the
        // readme's `statuses`.
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        let path = path_of(&add(&fx, "notes", "Cache policy", SECTIONS).await);
        let before = read(&path);

        for status in ["open", "parked", "bogus"] {
            let err = err_text(
                box_close(&*fx.doc, &fx.ctx, "notes", "Cache policy", status, "why").await,
            );
            assert!(
                err.contains(status),
                "the refusal names the status it refuses: {err}"
            );
            assert!(
                err.contains("done") && err.contains("dropped"),
                "the refusal lists the terminal statuses: {err}"
            );
        }
        assert_eq!(read(&path), before, "a refused close writes nothing");
    }

    #[tokio::test]
    async fn box_close_writes_the_closed_section_and_the_status() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        let path = path_of(&add(&fx, "notes", "Cache policy", SECTIONS).await);
        let before = read(&path);

        let answer = box_close(
            &*fx.doc,
            &fx.ctx,
            "notes",
            "Cache policy",
            "done",
            "shipped in 1.2",
        )
        .await
        .unwrap();

        let after = read(&path);
        let (fm, body) = crate::librarian::frontmatter::parse(&after).unwrap();
        assert_eq!(fm.unwrap().status.as_deref(), Some("done"), "{after}");
        let (_, old_body) = crate::librarian::frontmatter::parse(&before).unwrap();
        assert!(
            body.starts_with(old_body.trim_end()),
            "the sections the entry had are untouched: {after}"
        );
        assert!(
            body.contains("## Closed\n\nshipped in 1.2"),
            "the reason is in a Closed section: {after}"
        );
        assert_eq!(answer["status"], json!("done"), "{answer}");

        // Closing again replaces the section, it does not stack a second one.
        box_close(
            &*fx.doc,
            &fx.ctx,
            "notes",
            "Cache policy",
            "dropped",
            "no longer",
        )
        .await
        .unwrap_or_else(|e| panic!("a second close: {e:#}"));
        let again = read(&path);
        assert_eq!(again.matches("## Closed").count(), 1, "{again}");
        assert!(again.contains("no longer") && !again.contains("shipped in 1.2"));
    }

    #[tokio::test]
    async fn box_query_returns_entries_of_that_box_only() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        make_box(&fx, "other").await;
        add(&fx, "notes", "Alpha one", "alpha\n").await;
        add(&fx, "notes", "Beta two", "beta\n").await;
        add(&fx, "other", "Alpha elsewhere", "alpha\n").await;
        embed_all(&fx).await;
        // The precondition: with no box filter the other box's entry is a hit, so its absence
        // below is the filter's doing.
        let unfiltered = fx
            .doc
            .call(json!({"action": "find", "semantic": "alpha"}), &fx.ctx)
            .await
            .unwrap();
        assert!(
            unfiltered.to_string().contains("Alpha elsewhere"),
            "precondition: {unfiltered}"
        );

        let answer = box_query(&*fx.doc, &fx.ctx, "notes", "alpha", 10)
            .await
            .unwrap();

        assert_eq!(titles(&answer), ["Alpha one", "Beta two"], "{answer}");
        assert_eq!(answer["box"], json!("notes"), "{answer}");
    }

    #[tokio::test]
    async fn box_edit_with_two_live_entries_of_that_title_names_both_paths() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        let a = add(&fx, "notes", "Cache policy", "one\n").await;
        let b = add(&fx, "notes", "Cache policy draft", "two\n").await;
        // `box_add` refuses a second live entry of one title, so the second is retitled through
        // `doc`, which has no such rule.
        fx.doc
            .call(
                json!({"action": "update", "id": b["entry"]["id"], "patch": {"title": "cache policy"}}),
                &fx.ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("retitling: {e:#}"));

        let err =
            err_text(box_edit(&*fx.doc, &fx.ctx, "notes", "Cache policy", "one", "uno").await);

        assert!(
            err.contains(&path_of(&a)) && err.contains(&path_of(&b)),
            "the refusal names both paths: {err}"
        );
        assert_eq!(
            read(&path_of(&a)).matches("uno").count(),
            0,
            "nothing was written"
        );
    }

    #[tokio::test]
    async fn box_query_with_no_hit_names_the_box_key_and_its_directory() {
        let fx = fixture().await;
        make_box(&fx, "quiet").await;
        make_box(&fx, "other").await;
        add(&fx, "other", "Alpha elsewhere", "alpha\n").await;
        embed_all(&fx).await;

        let answer = box_query(&*fx.doc, &fx.ctx, "quiet", "alpha", 10)
            .await
            .unwrap();

        assert_eq!(answer["count"], json!(0), "{answer}");
        let text = answer.to_string();
        assert!(text.contains("`quiet`"), "the zero names the box: {text}");
        assert!(
            text.contains(&box_dir(&fx, "quiet")),
            "the zero names the box's directory: {text}"
        );
        assert!(
            !text.contains("Alpha elsewhere"),
            "another box's entry is not an answer: {text}"
        );
    }
    /// The default `limit` of `memory(action="read", box=…, query=…)` (5, `DEFAULT_BOX_QUERY_LIMIT` in
    /// `src/tools/memory/intent.rs`) bites: six matching entries, read through the real tool with no
    /// `limit`, come back as five with `has_more` and a hint naming a larger `limit`. With room for all
    /// six the marker is false, so it is not a constant.
    #[tokio::test]
    async fn a_box_query_past_its_default_limit_says_more_entries_match() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        for i in 0..6 {
            add(&fx, "notes", &format!("Alpha {i}"), "alpha\n").await;
        }
        embed_all(&fx).await;
        fx.ctx.agent.set_box_doc(fx.doc.clone());

        let capped = crate::tools::memory::Memory
            .call(
                json!({ "action": "read", "box": "notes", "query": "alpha" }),
                &fx.ctx,
            )
            .await
            .unwrap();
        assert_eq!(
            capped["count"],
            json!(5),
            "the default limit is 5: {capped}"
        );
        assert_eq!(
            capped["has_more"],
            json!(true),
            "the cap says it bit: {capped}"
        );
        assert!(
            capped["more_hint"]
                .as_str()
                .is_some_and(|h| h.contains("limit=10")),
            "the hint names a larger limit: {capped}"
        );

        let whole = crate::tools::memory::Memory
            .call(
                json!({ "action": "read", "box": "notes", "query": "alpha", "limit": 10 }),
                &fx.ctx,
            )
            .await
            .unwrap();
        assert_eq!(whole["count"], json!(6), "{whole}");
        assert_eq!(
            whole["has_more"],
            json!(false),
            "nothing was held back: {whole}"
        );
        assert!(whole.get("more_hint").is_none(), "{whole}");
    }
    /// A body with two sections, so the default chunking splits the entry into two chunks and
    /// `doc(find, semantic=…)` can return the entry twice (it keeps up to two hits per artifact).
    const TWO_SECTIONS: &str = "## Part one\n\nalpha first\n\n## Part two\n\nalpha second\n";

    /// Three two-chunk entries, embedded, with the precondition checked: the raw semantic page holds
    /// some entry twice. Without it the dedupe tests below would pass on a page that never repeats.
    async fn three_two_chunk_entries(fx: &Fixture) -> Vec<String> {
        make_box(fx, "notes").await;
        let mut paths = Vec::new();
        for i in 0..3 {
            paths.push(path_of(
                &add(fx, "notes", &format!("Alpha {i}"), TWO_SECTIONS).await,
            ));
        }
        embed_all(fx).await;
        let raw = fx
            .doc
            .call(
                json!({
                    "action": "find", "semantic": "alpha", "limit": 50,
                    "filter": { "rel_path": { "contains": format!("{}/", box_dir(fx, "notes")) } }
                }),
                &fx.ctx,
            )
            .await
            .unwrap();
        let ids: Vec<&str> = raw["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|i| i["id"].as_str())
            .collect();
        let distinct: std::collections::HashSet<&str> = ids.iter().copied().collect();
        assert!(
            ids.len() > distinct.len(),
            "precondition: some artifact comes back as two chunk hits: {raw}"
        );
        paths
    }

    /// Every returned entry is a distinct artifact, and `count` counts entries, not chunk hits.
    #[tokio::test]
    async fn box_query_returns_each_entry_once_when_its_chunks_hit_twice() {
        let fx = fixture().await;
        let paths = three_two_chunk_entries(&fx).await;

        let answer = box_query(&*fx.doc, &fx.ctx, "notes", "alpha", 5)
            .await
            .unwrap();

        let mut got: Vec<&str> = answer["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["path"].as_str().unwrap())
            .collect();
        got.sort_unstable();
        let mut want: Vec<&str> = paths.iter().map(String::as_str).collect();
        want.sort_unstable();
        assert_eq!(got, want, "each entry once: {answer}");
        assert_eq!(answer["count"], json!(3), "{answer}");
        assert_eq!(answer["has_more"], json!(false), "{answer}");
    }

    /// `has_more` counts distinct entries: a `limit` equal to the number of entries holds them all,
    /// although their chunk hits outnumber it.
    #[tokio::test]
    async fn box_query_has_no_more_when_limit_equals_the_distinct_entries() {
        let fx = fixture().await;
        three_two_chunk_entries(&fx).await;

        let answer = box_query(&*fx.doc, &fx.ctx, "notes", "alpha", 3)
            .await
            .unwrap();

        assert_eq!(answer["count"], json!(3), "{answer}");
        assert_eq!(
            answer["has_more"],
            json!(false),
            "nothing was held back: {answer}"
        );
        assert!(answer.get("more_hint").is_none(), "{answer}");
    }

    /// The second half of the marker: rows of the box folder that are not entries (here, readmes of
    /// nested folders) fill the page `doc` returns, so entries past it are unseen. `has_more` is then
    /// true however few entries made the page.
    #[tokio::test]
    async fn box_query_says_more_may_match_when_rows_that_are_not_entries_fill_the_page() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        add(&fx, "notes", "Alpha entry", "alpha\n").await;
        // Files in a nested folder of the box are rows of the box folder that are not entries.
        // `doc(create)` refuses to make one, so they are written on disk and indexed as a reindex
        // would index them.
        for i in 0..12 {
            let dir = fx.root.join(format!("docs/trackers/ledgers/notes/sub{i}"));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join("page.md"),
                format!("# Nested {i}\n\nalpha nested\n"),
            )
            .unwrap();
        }
        {
            let cat = fx.lib.catalog.lock();
            crate::librarian::indexer::index_repo_sync(
                &cat,
                &crate::librarian::classify::default_rules().unwrap(),
                &fx.root,
                &globset::GlobSet::empty(),
                false,
                false,
                false,
            )
            .unwrap();
        }
        embed_all(&fx).await;
        let raw = fx
            .doc
            .call(
                json!({
                    "action": "find", "semantic": "alpha", "limit": 50,
                    "filter": { "rel_path": { "contains": format!("{}/", box_dir(&fx, "notes")) } }
                }),
                &fx.ctx,
            )
            .await
            .unwrap();
        let nested = raw["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|i| {
                i["abs_path"]
                    .as_str()
                    .is_some_and(|p| p.ends_with("page.md"))
            })
            .count();
        assert!(
            nested >= 12,
            "precondition: the nested files are rows of the box folder: {raw}"
        );

        let answer = box_query(&*fx.doc, &fx.ctx, "notes", "alpha", 1)
            .await
            .unwrap();

        assert!(answer["count"].as_u64().unwrap() <= 1, "{answer}");
        assert_eq!(
            answer["has_more"],
            json!(true),
            "a full page of rows that are not entries hides what is past it: {answer}"
        );
    }

    /// The hint never advises a `limit` that `doc(find)`'s own cap would cut. At the top it says
    /// the page is capped and names `query`; it never claims a larger limit returns no more (the
    /// box query truncates after the dedupe, so a larger limit can show more of the same page).
    #[test]
    fn more_hint_never_advises_a_limit_past_what_doc_find_can_return() {
        let top = largest_useful_limit();
        assert!(top > 5, "{top}");
        assert!(more_hint("b", 5).contains("limit=10"));
        let near = more_hint("b", top - 1);
        assert!(near.contains(&format!("pass limit={top}")), "{near}");
        for limit in [top, top + 1, 10_000] {
            let h = more_hint("b", limit);
            assert!(!h.contains("pass limit="), "{limit}: {h}");
            assert!(h.contains("refine `query`"), "{limit}: {h}");
            assert!(
                h.contains(&format!(
                    "past limit={top} the page `doc(find)` returns is capped"
                )),
                "{limit}: {h}"
            );
            assert!(!h.contains("returns no more"), "{limit}: {h}");
        }
    }

    /// An entry longer than one `doc(get)` read is never rewritten from a cut body; the refusal
    /// names the `doc` section edit that works on it, and that call, run as the hint spells it,
    /// changes the section.
    #[tokio::test]
    async fn a_box_write_on_an_entry_longer_than_one_read_names_the_doc_section_edit() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        let mut body = String::from("## Now\n\nold state\n\n## Log\n\n");
        for n in 0..600 {
            body.push_str(&format!("line {n}\n"));
        }
        let answer = add(&fx, "notes", "Long entry", &body).await;
        let path = path_of(&answer);
        let id = answer["entry"]["id"].as_str().unwrap().to_string();
        let before = read(&path);

        let err = err_text(box_now(&*fx.doc, &fx.ctx, "notes", "Long entry", "new state").await);
        assert!(
            err.contains(&format!("doc(action=\"update\", id=\"{id}\""))
                && err.contains("body_edits"),
            "the hint names the `doc` section edit of this entry: {err}"
        );
        assert!(!err.contains("edit_file"), "{err}");
        assert_eq!(read(&path), before, "nothing was written");

        fx.doc
            .call(
                json!({
                    "action": "update", "id": id,
                    "patch": { "body_edits": [{
                        "heading": "Now", "action": "edit",
                        "old_string": "old state", "new_string": "new state"
                    }] }
                }),
                &fx.ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("the named remedy: {e:#}"));
        let after = read(&path);
        assert!(after.contains("## Now\n\nnew state"), "{after}");
        assert!(after.contains("line 599"), "the rest of the entry is kept");
    }

    #[tokio::test]
    async fn box_edit_replaces_one_occurrence_in_the_entry_and_refuses_an_ambiguous_one() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        let path = path_of(&add(&fx, "notes", "Cache policy", SECTIONS).await);
        let before = read(&path);

        box_edit(
            &*fx.doc,
            &fx.ctx,
            "notes",
            "Cache policy",
            "keep me",
            "kept",
        )
        .await
        .unwrap();

        assert_eq!(
            read(&path),
            before.replace("keep me", "kept"),
            "only the named text changed, frontmatter included"
        );

        // `s` occurs several times in the body: refused, scope named, nothing written.
        let after = read(&path);
        let err = err_text(box_edit(&*fx.doc, &fx.ctx, "notes", "Cache policy", "s", "z").await);
        assert!(
            err.contains("times") && err.contains(&path) && err.contains("`notes`"),
            "the refusal counts the occurrences and names the entry and the box: {err}"
        );
        let err = err_text(
            box_edit(
                &*fx.doc,
                &fx.ctx,
                "notes",
                "Cache policy",
                "absent text",
                "z",
            )
            .await,
        );
        assert!(err.contains("not found"), "{err}");
        assert_eq!(read(&path), after, "a refused edit writes nothing");
    }

    #[tokio::test]
    async fn box_list_lists_the_live_entries_of_that_box_only() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        make_box(&fx, "other").await;
        add(&fx, "notes", "Alpha one", "alpha\n").await;
        add(&fx, "notes", "Beta two", "beta\n").await;
        add(&fx, "other", "Alpha elsewhere", "alpha\n").await;

        let answer = box_list(&*fx.doc, &fx.ctx, "notes").await.unwrap();

        assert_eq!(titles(&answer), ["Alpha one", "Beta two"], "{answer}");
        assert_eq!(answer["dir"], json!(box_dir(&fx, "notes")), "{answer}");
        assert_eq!(answer["entries"][0]["status"], json!("open"), "{answer}");
    }

    /// The folder of the entry the answer names, read as a path under the checkout: on the derived
    /// path with no `abs_path` the answer's `path` is the repository-relative one.
    fn on_disk(fx: &Fixture, path: &str) -> PathBuf {
        fx.root.join(path)
    }

    /// E4c-2: a `create` that names the new entry by `key` and `rel_path` only. The answer's
    /// `entry.id` is the key (what `memory` hands to the next `doc` call), its `path` the
    /// repository-relative one, and the file is there.
    #[tokio::test]
    async fn box_add_on_the_derived_path_names_the_entry_by_key() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        let doc = keyed_only(&fx);

        let answer = box_add(
            &*doc,
            &fx.ctx,
            "notes",
            "finding",
            "Cache policy",
            SECTIONS,
            None,
        )
        .await
        .unwrap_or_else(|e| panic!("adding to a box with a doc that names no id: {e:#}"));

        let key = answer["entry"]["key"]
            .as_str()
            .unwrap_or_else(|| panic!("the entry has a key: {answer}"));
        assert_eq!(
            answer["entry"]["id"],
            json!(key),
            "with no `id` in the create result the entry is named by its key: {answer}"
        );
        let path = path_of(&answer);
        assert!(
            path.starts_with("docs/trackers/ledgers/notes/") && !path.starts_with('/'),
            "the path is the repository-relative one: {answer}"
        );
        assert!(
            on_disk(&fx, &path).is_file(),
            "the entry file is at {path}: {answer}"
        );
        assert!(
            answer["hint"].as_str().unwrap().contains(&path),
            "the hint names the file: {answer}"
        );
    }

    /// E4c-2: `edit` over a `find` whose items carry `key` and `rel_path` and no `id`. The entry
    /// is found, read and written back through its key.
    #[tokio::test]
    async fn box_edit_reaches_an_entry_when_the_find_item_has_no_id() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        let doc = keyed_only(&fx);
        let added = box_add(
            &*doc,
            &fx.ctx,
            "notes",
            "finding",
            "Cache policy",
            SECTIONS,
            None,
        )
        .await
        .unwrap();
        let path = on_disk(&fx, &path_of(&added));
        let before = read(path.to_str().unwrap());

        let answer = box_edit(&*doc, &fx.ctx, "notes", "cache policy", "keep me", "kept")
            .await
            .unwrap_or_else(|e| panic!("editing an entry listed with no id: {e:#}"));

        assert_eq!(
            read(path.to_str().unwrap()),
            before.replace("keep me", "kept"),
            "only the named text changed: {answer}"
        );
        assert_eq!(
            answer["entry"]["id"], added["entry"]["id"],
            "the entry keeps the name it was added under: {answer}"
        );
        let listed = box_list(&*doc, &fx.ctx, "notes").await.unwrap();
        assert_eq!(titles(&listed), ["Cache policy"], "{listed}");
        assert_eq!(listed["entries"][0]["id"], added["entry"]["id"], "{listed}");
    }

    /// I7: on the derived path a `rel_path` filter value is compared with the repository-relative
    /// path, so a box folder written as an absolute prefix matched no row and a box looked empty.
    /// Here `doc` answers as the derived path does (E4c2-R3: a uniquely keyed entry has no `id` and
    /// no `abs_path`), and the entries of the box are found; the files of a nested folder and the
    /// readme are not entries.
    #[tokio::test]
    async fn live_entries_find_the_entries_of_a_box_by_a_repository_relative_prefix() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        make_box(&fx, "other").await;
        add(&fx, "notes", "Alpha one", "alpha\n").await;
        add(&fx, "notes", "Beta two", "beta\n").await;
        add(&fx, "other", "Alpha elsewhere", "alpha\n").await;
        let nested = fx.root.join("docs/trackers/ledgers/notes/sub");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(nested.join("page.md"), "# Nested\n\nnot an entry\n").unwrap();
        let bx = open_box(&*fx.doc, &fx.ctx, "notes").await.unwrap();

        let (entries, page_full) = live_entries(&*fx.doc, &fx.ctx, &bx, None).await.unwrap();

        let mut titles: Vec<&str> = entries.iter().map(|e| e.title.as_str()).collect();
        titles.sort();
        assert_eq!(titles, ["Alpha one", "Beta two"], "{entries:?}");
        assert!(!page_full);
        assert!(
            entries
                .iter()
                .all(|e| on_disk(&fx, &e.path).starts_with(box_dir(&fx, "notes"))),
            "each entry's path, read under the checkout, is in the box: {:?}",
            entries.iter().map(|e| &e.path).collect::<Vec<_>>()
        );
    }

    /// `add` on the derived path finds the live entry of the same title (the duplicate check reads
    /// `live_entries`), so a derived box refuses a second entry as the old catalog's does.
    #[tokio::test]
    async fn box_add_on_the_derived_path_refuses_a_live_entry_with_the_same_title() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        let first = add(&fx, "notes", "Cache policy", "first\n").await;

        let err = err_text(
            box_add(
                &*fx.doc,
                &fx.ctx,
                "notes",
                "finding",
                "cache policy!",
                "second\n",
                None,
            )
            .await,
        );

        // The refusal names the entry by the path the derived listing gives (repository-relative,
        // E4c2-R3), whichever form `create` answered with.
        let first_rel = path_of(&first)
            .trim_start_matches(&format!("{}/", fx.root.display()))
            .to_owned();
        assert!(err.contains(&first_rel), "{err}");
        assert_eq!(
            files_in(&fx, "notes").len(),
            2,
            "no second entry was written"
        );
    }

    /// `doc` as the derived path answers, whose `get` head carries no `abs_path` (E4c2-R3), with a
    /// semantic `find` answering from the old catalog (this fixture's context has no derived
    /// vector store, so its semantic items carry `abs_path` and no `rel_path`, E5a-R6): the same
    /// tool, with `abs_path` taken out of the result of a `get` only.
    struct GetWithoutAbsPath(Arc<dyn Tool>);

    #[async_trait::async_trait]
    impl Tool for GetWithoutAbsPath {
        fn name(&self) -> &str {
            self.0.name()
        }
        fn description(&self) -> &str {
            self.0.description()
        }
        fn input_schema(&self) -> Value {
            self.0.input_schema()
        }
        async fn call(&self, input: Value, ctx: &ToolContext) -> Result<Value> {
            let is_get = input["action"] == json!("get");
            let mut answer = self.0.call(input, ctx).await?;
            if is_get {
                if let Some(obj) = answer.as_object_mut() {
                    obj.remove("abs_path");
                }
            }
            Ok(answer)
        }
    }

    /// E4c-2: a box query on the derived path. This fixture's context has no derived vector store,
    /// so a semantic `find` is answered from the old catalog, whose items carry `abs_path` and no
    /// `rel_path` (with a derived store it would read the derived index at scope `project`,
    /// E5a-R6), while the readme's `get` head on the derived path carries `rel_path` and no
    /// `abs_path` (E4c2-R3). The entries are still found.
    // mutation: `open_box` leaves `abs_dir` empty when the readme has no `abs_path`.
    #[tokio::test]
    async fn box_query_on_the_derived_path_finds_its_entries() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        make_box(&fx, "other").await;
        add(&fx, "notes", "Alpha one", "alpha\n").await;
        add(&fx, "notes", "Beta two", "beta\n").await;
        add(&fx, "other", "Alpha elsewhere", "alpha\n").await;
        embed_all(&fx).await;
        let doc: Arc<dyn Tool> = Arc::new(GetWithoutAbsPath(fx.doc.clone()));
        let readme = doc
            .call(json!({"action": "get", "id": "notes"}), &fx.ctx)
            .await
            .unwrap();
        assert!(
            readme.get("abs_path").is_none() && readme["rel_path"].is_string(),
            "precondition: the readme is named by rel_path only: {readme}"
        );
        let semantic = doc
            .call(json!({"action": "find", "semantic": "alpha"}), &fx.ctx)
            .await
            .unwrap();
        assert!(
            semantic["items"][0]["abs_path"].is_string()
                && semantic["items"][0].get("rel_path").is_none(),
            "precondition: a semantic item has abs_path and no rel_path: {semantic}"
        );

        let answer = box_query(&*doc, &fx.ctx, "notes", "alpha", 10)
            .await
            .unwrap();

        assert_eq!(titles(&answer), ["Alpha one", "Beta two"], "{answer}");
        assert!(
            answer["entries"][0]["path"]
                .as_str()
                .is_some_and(|p| p.starts_with(&format!("{}/", box_dir(&fx, "notes")))),
            "the entry's shown path is the item's abs_path: {answer}"
        );
    }
}
