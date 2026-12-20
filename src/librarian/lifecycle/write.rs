//! Pure write functions for lifecycle entries: no file, catalog or clock access. This module holds
//! the shared problem type and `entry_template`, which reads the template section of a collection
//! readme.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use serde_json::Value;

use super::anchor::{Anchor, KEY_ANCHORS};
use super::entry::{
    missing_required_entry_fields, parse_entry, validate_entry, EntryMeta, EntryProblem, RESERVED,
};
use super::log::{actor_token, LogEvent, LogItem, KEY_LOG};
use super::naming::{entry_rel_path, entry_stem, slug, StemError, RESERVED_STEM};
use super::schema::{CollectionSchema, StatusClass, TABLE_COLUMNS};
use crate::librarian::identity::key::Key;
use crate::markdown::frontmatter::{self, Frontmatter, RESERVED_KEYS};
use crate::util::markdown_fence::FenceState;

/// Why a write function refused to produce a document. Every text has the shape
/// `<what is wrong>; <remedy>`: one `; `, then an imperative clause the caller can act on.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WriteProblem {
    #[error("entry_kind {0:?} is not declared in the collection readme; use one of the entry_kinds the readme declares")]
    KindUndeclared(String),
    #[error("status {0:?} is not declared in the collection readme; use one of the statuses the readme declares")]
    StatusUndeclared(String),
    #[error("status {status:?} is not a status of kind {kind:?}; use one of its statuses: {}", allowed.join(", "))]
    StatusNotOfKind {
        status: String,
        kind: String,
        /// The statuses of the kind's type, sorted.
        allowed: Vec<String>,
    },
    #[error("title {0:?} is not a one-line title with a slug; give a one-line title with at least one letter or digit from a-z, A-Z or 0-9")]
    Title(String),
    #[error("the fixed stem {0:?} is not a valid file stem; pass a stem of lowercase letters and digits joined by single hyphens, and not readme")]
    FixedStem(String),
    #[error("no entry stem can be built: {0}")]
    Stem(StemError),
    #[error("frontmatter is not valid YAML: {0}; fix the YAML between the leading --- lines")]
    BadYaml(String),
    #[error("the document has no frontmatter; give it a frontmatter block between two --- lines at the top")]
    NoFrontmatter,
    #[error("field {0:?} is not a writable field of this collection; remove it, or declare it under fields in the collection readme")]
    FieldUndeclared(String),
    #[error("{}", field_reserved_text(.0))]
    FieldReserved(String),
    #[error("field {0:?} is required by the collection readme and cannot be removed; give it another value instead")]
    FieldKept(String),
    #[error("{}", revisit_not_needed_text(.status, *.misnamed, .takers))]
    RevisitNotNeeded {
        status: String,
        /// The class of `status` when its name is a class that takes a revisit (`blocked`,
        /// `deferred`) and the readme gives it another one; `None` otherwise.
        misnamed: Option<&'static str>,
        /// The statuses of the collection that take a `revisit_by`, in name order.
        takers: Vec<String>,
    },
    #[error("revisit_by {0} is before today; pass a revisit_by of today or later")]
    RevisitPast(NaiveDate),
    #[error("{field} {date} is before created {created}; pass a {field} of {created} or later")]
    DateOrder {
        field: &'static str,
        date: NaiveDate,
        created: NaiveDate,
    },
    #[error("{field} {date} is after today; pass a {field} of today or earlier")]
    DateInFuture {
        field: &'static str,
        date: NaiveDate,
    },
    #[error("{}", closed_mismatch_text(*.terminal))]
    ClosedMismatch { terminal: bool },
    #[error("{}", status_not_loggable_text(.0))]
    StatusNotLoggable(String),
    #[error("{}", stored_status_not_loggable_text(.0))]
    StoredStatusNotLoggable(String),
    #[error("the update changes nothing; pass at least one of status, revisit_by, revisit_when, title, tags, valid or fields")]
    EmptyUpdate,
    #[error("entry_kind is fixed: an update cannot change it; remove entry_kind from the update")]
    KindFixed,
    #[error("entry_kind {0:?} is not declared in the collection readme and an update cannot change it; declare it in the collection readme, or fix the file by hand")]
    KindNotRepairable(String),
    #[error("the result is not a valid entry: {}; fix each problem named", problems_text(.0))]
    Invalid(Vec<EntryProblem>),
}

/// The text of `RevisitNotNeeded`: the statuses that do take a date, so the next call is the right
/// one, or the reason none does (the readme declares no `blocked` or `deferred` status). A status
/// named like a class it does not have (`blocked: open`) is told its class, or the reason reads as
/// a contradiction.
fn revisit_not_needed_text(status: &str, misnamed: Option<&str>, takers: &[String]) -> String {
    let head = format!("status {status:?} takes no revisit_by date or revisit_when event");
    match (misnamed, takers.is_empty()) {
        (Some(class), true) => format!("{head}: this collection gives it the class {class}, and only the classes blocked and deferred take one; remove it, or give {status} the class blocked or deferred in the collection readme"),
        (Some(class), false) => format!("{head}: this collection gives it the class {class}, and only the classes blocked and deferred take one; remove it, or give the entry a status that takes one: {}", takers.join(", ")),
        (None, true) => format!("{head}; remove it, because no status of this collection is blocked or deferred, the classes that take one"),
        (None, false) => format!("{head}; remove it, or give the entry a status that takes one: {}", takers.join(", ")),
    }
}

/// `RevisitNotNeeded` for `status`, with the statuses of `schema` that take a `revisit_by`.
fn revisit_not_needed(schema: &CollectionSchema, status: &str) -> WriteProblem {
    let class = schema.statuses.get(status).copied();
    let misnamed = StatusClass::parse(status)
        .filter(|named| named.needs_revisit() && Some(*named) != class)
        .and(class)
        .map(StatusClass::word);
    WriteProblem::RevisitNotNeeded {
        status: status.to_string(),
        misnamed,
        takers: schema
            .statuses
            .iter()
            .filter(|(_, class)| class.needs_revisit())
            .map(|(name, _)| name.clone())
            .collect(),
    }
}

/// The text of `FieldReserved`. It names no tool: a reserved name is refused on the create path
/// and on the field-edit path alike, and the same words are true on both. The reserved set is
/// read from the two lists `is_reserved_name` reads, and the table columns `is_table_column` reads.
fn field_reserved_text(name: &str) -> String {
    let mut names: Vec<&str> = RESERVED_KEYS
        .iter()
        .chain(RESERVED.iter())
        .copied()
        .collect();
    // The table columns are reserved for a SET too (`is_table_column`), so the text names them.
    for column in TABLE_COLUMNS {
        if !names.contains(column) {
            names.push(column);
        }
    }
    let reserved = names.join(", ");
    format!(
        "field {name:?} is a reserved name and cannot be set as a field (reserved: {reserved}); use another name for a field, because status, revisit_by, revisit_when, title, tags, valid are written by the write path and the other reserved names are kept by it"
    )
}

/// The text of `StatusNotLoggable`: the rule is the log grammar's own (`log::CARRYABLE_RULE`).
fn status_not_loggable_text(status: &str) -> String {
    format!(
        "status {status:?} cannot be written to the entry log; use a status the log can carry ({})",
        super::log::CARRYABLE_RULE
    )
}

/// The text of `StoredStatusNotLoggable`.
fn stored_status_not_loggable_text(status: &str) -> String {
    format!(
        "the entry's own status {status:?} cannot be written to the entry log; edit the entry file by hand to a status the log can carry ({}), then update it",
        super::log::CARRYABLE_RULE
    )
}

fn closed_mismatch_text(terminal: bool) -> &'static str {
    if terminal {
        "the status is terminal and no closed date is given; give a closed date"
    } else {
        "the status is not terminal and a closed date is given; remove the closed date"
    }
}

const TEMPLATE_HEADING: &str = "## Entry template";

/// The body of the `## Entry template` section of a collection readme, trimmed: the lines after
/// that exact heading up to the next line starting `## ` outside a code fence. `None` when the
/// heading is absent or the section is empty. A heading-like line inside a fence neither starts
/// nor ends the section.
pub fn entry_template(readme_body: &str) -> Option<String> {
    let section = split_sections(readme_body)
        .sections
        .into_iter()
        .find(|s| s.heading_line == TEMPLATE_HEADING)?;
    let text = section.text.strip_prefix(TEMPLATE_HEADING)?.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// One `## ` section of a readme body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    /// The heading line as written, `## Statuses`.
    pub heading_line: String,
    /// The text after `## `, trimmed: `Statuses`.
    pub heading: String,
    /// The section from its heading line to just before the next one, trailing blank lines removed.
    pub text: String,
}

/// A readme body cut at its `## ` lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sections {
    /// The text before the first section, trailing blank lines removed: the `# Title` line and the
    /// introduction.
    pub intro: String,
    pub sections: Vec<Section>,
}

/// Cut `readme_body` at each line that starts `## ` outside a code fence. A `###` line belongs to the
/// section above it; a heading-like line inside a fence neither starts nor ends a section. Lines
/// end at `\n` or `\r\n`.
pub fn split_sections(readme_body: &str) -> Sections {
    let mut fence = FenceState::new();
    let mut intro: Vec<&str> = Vec::new();
    let mut sections: Vec<Vec<&str>> = Vec::new();
    for line in readme_body.lines() {
        let is_delim = fence.feed(line.trim_start());
        let fenced = is_delim || fence.in_fence();
        if !fenced && line.starts_with("## ") {
            sections.push(vec![line]);
        } else if let Some(lines) = sections.last_mut() {
            lines.push(line);
        } else {
            intro.push(line);
        }
    }
    Sections {
        intro: intro.join("\n").trim_end().to_string(),
        sections: sections
            .into_iter()
            .map(|lines| Section {
                heading_line: lines[0].to_string(),
                heading: lines[0]["## ".len()..].trim().to_string(),
                text: lines.join("\n").trim_end().to_string(),
            })
            .collect(),
    }
}

/// The messages of `problems`, ` | `-separated: a `; ` here would add a second separator to the
/// `<what is wrong>; <remedy>` shape of the text that holds them.
fn problems_text(problems: &[EntryProblem]) -> String {
    problems
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(" | ")
}

/// What `new_entry` is asked to create.
pub struct NewEntry<'a> {
    pub entry_kind: &'a str,
    pub title: &'a str,
    /// `None` takes the initial status of the kind ([`CollectionSchema::initial_for`]).
    pub status: Option<&'a str>,
    pub tags: Vec<String>,
    /// The text after `**Valid:**`, e.g. `dated 2026-11-14`.
    pub valid: Option<&'a str>,
    pub revisit_by: Option<NaiveDate>,
    /// The event a blocked or deferred entry waits on (`revisit_when`).
    pub revisit_when: Option<&'a str>,
    pub fields: BTreeMap<String, Value>,
    /// `None` takes the collection template, else an empty body.
    pub body: Option<&'a str>,
}

/// A rendered new entry: where it goes, its key and its text.
#[derive(Debug, Clone, PartialEq)]
pub struct EntryFile {
    pub rel_path: String,
    pub key: Key,
    pub text: String,
}

fn iso(date: NaiveDate) -> Value {
    Value::String(date.format("%Y-%m-%d").to_string())
}

/// A name no field may take: a typed frontmatter key or one `parse_entry` reads itself.
pub(crate) fn is_reserved_name(name: &str) -> bool {
    RESERVED_KEYS.contains(&name) || RESERVED.contains(&name)
}
/// A name a declared field may not take because it is a column of the entry table (`key`,
/// `class`, `archived`, `fields`, and the columns `is_reserved_name` already lists). A schema that
/// declares one is refused, so the remedy "declare it under fields" cannot work for it. Unlike
/// `is_reserved_name` this is asked only when a field is being SET: a stray key of such a name that
/// a person put in by hand may still be deleted, which is the repair route.
fn is_table_column(name: &str) -> bool {
    TABLE_COLUMNS.contains(&name)
}

/// The re-read every `Ok` text passes: it parses, reads as an entry and validates clean.
pub(crate) fn reread(
    schema: &CollectionSchema,
    text: &str,
) -> Result<EntryMeta, Vec<WriteProblem>> {
    let meta = read_entry(text)?;
    let problems = validate_entry(schema, &meta);
    if problems.is_empty() {
        Ok(meta)
    } else {
        Err(vec![WriteProblem::Invalid(problems)])
    }
}

/// Parse a document as an entry, without checking it against a schema: the first half of
/// `reread`, and what an edit starts from. A document with no frontmatter is `NoFrontmatter`,
/// which must be known before any normalising rewrite (that inserts a frontmatter).
pub(crate) fn read_entry(text: &str) -> Result<EntryMeta, Vec<WriteProblem>> {
    entry_of(&parse_front(text)?)
}

/// The frontmatter of `text`; a document with no frontmatter is `NoFrontmatter`.
fn parse_front(text: &str) -> Result<Frontmatter, Vec<WriteProblem>> {
    match frontmatter::parse(text) {
        Ok((Some(fm), _)) => Ok(fm),
        Ok((None, _)) => Err(vec![WriteProblem::NoFrontmatter]),
        Err(e) => Err(vec![WriteProblem::BadYaml(e.to_string())]),
    }
}

/// [`read_entry`] of a document as if it held no `anchors`, for the one writer that replaces the
/// list: a list that does not read must not stop its own repair, while every other defect of the
/// entry still does.
pub(crate) fn read_entry_ignoring_anchors(text: &str) -> Result<EntryMeta, Vec<WriteProblem>> {
    let mut fm = parse_front(text)?;
    fm.extra.remove(KEY_ANCHORS);
    entry_of(&fm)
}

/// `parse_entry` with its errors as write problems.
fn entry_of(fm: &Frontmatter) -> Result<EntryMeta, Vec<WriteProblem>> {
    parse_entry(fm)
        .map_err(|errors| vec![WriteProblem::Invalid(vec![EntryProblem::Unparsed(errors)])])
}

/// Rewrite the frontmatter of `doc` with `edit`, normalising as `rewrite_frontmatter_normalizing`
/// does. `edit` returns the refusals it found; they come back as the `Err`, and the rewritten
/// text is dropped. The re-read is the caller's.
fn edit_doc(
    doc: &str,
    edit: impl FnOnce(&mut Frontmatter) -> Result<(), Vec<WriteProblem>>,
) -> Result<String, Vec<WriteProblem>> {
    let mut refused = None;
    let text = frontmatter::rewrite_frontmatter_normalizing(doc, |fm| {
        refused = edit(fm).err();
    })
    .map_err(|e| vec![WriteProblem::BadYaml(e.to_string())])?;
    match refused {
        Some(problems) => Err(problems),
        None => Ok(text),
    }
}

/// Set the date key `key` to `date`, or remove it when `None`.
pub(crate) fn set_date(fm: &mut Frontmatter, key: &str, date: Option<NaiveDate>) {
    match date {
        Some(date) => {
            fm.extra.insert(key.to_string(), iso(date));
        }
        None => {
            fm.extra.remove(key);
        }
    }
}

/// Move an entry document to `new_status`. Refusals return before any edit. `status_since` is
/// always `today`. `closed` is present iff the target is terminal: kept when the entry is itself
/// terminal and has one, else `today`. A blocked or deferred target takes the call's `revisit_by`
/// over the stored one; an open or terminal target drops the stored one and refuses a passed one.
/// A blocked or deferred target whose date (passed or stored) is before `today` is refused with
/// `RevisitPast`; `today` itself is allowed. A log item is appended (see `apply_status`).
/// The result is re-read.
pub fn change_status(
    doc: &str,
    schema: &CollectionSchema,
    new_status: &str,
    revisit_by: Option<NaiveDate>,
    today: NaiveDate,
    actor: &str,
) -> Result<String, Vec<WriteProblem>> {
    read_entry(doc)?;
    let text = edit_doc(doc, |fm| {
        apply_status(fm, schema, new_status, revisit_by, None, today, actor)
    })?;
    reread(schema, &text)?;
    Ok(text)
}

/// `StatusNotOfKind` when the type that holds `kind` does not hold `status`.
fn not_of_kind(schema: &CollectionSchema, kind: &str, status: &str) -> Option<WriteProblem> {
    let allowed = schema.kind_excludes(kind, status)?;
    Some(WriteProblem::StatusNotOfKind {
        status: status.to_string(),
        kind: kind.to_string(),
        allowed,
    })
}

/// The status step of `change_status` on a frontmatter, without the re-read: every refusal comes
/// before any edit. The frontmatter must parse as an entry. Appends one log item, dated `today`:
/// `Confirmed` when `new_status` is the entry's status, else `Changed`; an item equal to the last
/// one is not appended again. `revisit_when` (or the stored one) stands in for a date on a status
/// that needs a revisit; leaving such a status removes both keys.
fn apply_status(
    fm: &mut Frontmatter,
    schema: &CollectionSchema,
    new_status: &str,
    revisit_by: Option<NaiveDate>,
    revisit_when: Option<&str>,
    today: NaiveDate,
    actor: &str,
) -> Result<(), Vec<WriteProblem>> {
    let meta = entry_of(fm)?;
    let Some(class) = schema.statuses.get(new_status).copied() else {
        return Err(vec![WriteProblem::StatusUndeclared(new_status.to_string())]);
    };
    if let Some(problem) = not_of_kind(schema, &meta.entry_kind, new_status) {
        return Err(vec![problem]);
    }
    let event = if meta.status == new_status {
        LogEvent::Confirmed {
            status: new_status.to_string(),
        }
    } else {
        LogEvent::Changed {
            from: meta.status.clone(),
            to: new_status.to_string(),
        }
    };
    let item = LogItem {
        date: today,
        event,
        actor: actor_token(actor),
    };
    let Some(line) = item.render() else {
        // The actor is a token and the date is today's, so a status is what the grammar refuses:
        // the new one when it alone does not render, else the stored one.
        let new_alone = LogItem {
            event: LogEvent::Confirmed {
                status: new_status.to_string(),
            },
            ..item
        };
        let problem = if new_alone.render().is_some() {
            WriteProblem::StoredStatusNotLoggable(meta.status.clone())
        } else {
            WriteProblem::StatusNotLoggable(new_status.to_string())
        };
        return Err(vec![problem]);
    };
    if !class.needs_revisit() && (revisit_by.is_some() || revisit_when.is_some()) {
        return Err(vec![revisit_not_needed(schema, new_status)]);
    }
    let when = class
        .needs_revisit()
        .then(|| revisit_when.map(str::trim).or(meta.revisit_when.as_deref()))
        .flatten();
    // An event given without a date replaces the stored date, which would decide over it.
    let stored_by = if revisit_when.is_some() {
        None
    } else {
        meta.revisit_by
    };
    let revisit = if class.needs_revisit() {
        match revisit_by.or(stored_by) {
            Some(date) if date < today => {
                return Err(vec![WriteProblem::RevisitPast(date)]);
            }
            Some(date) => Some(date),
            None if when.is_some() => None,
            None => {
                return Err(vec![WriteProblem::Invalid(vec![
                    EntryProblem::RevisitMissing {
                        status: new_status.to_string(),
                    },
                ])])
            }
        }
    } else {
        None
    };
    let was_terminal = schema.statuses.get(&meta.status) == Some(&StatusClass::Terminal);
    let closed = (class == StatusClass::Terminal).then_some(match meta.closed {
        Some(date) if was_terminal => date,
        _ => today,
    });
    fm.status = Some(new_status.to_string());
    set_date(fm, "status_since", Some(today));
    set_date(fm, "closed", closed);
    set_date(fm, "revisit_by", revisit);
    set_text(fm, "revisit_when", when.map(str::to_string));
    append_log(fm, line);
    Ok(())
}

/// Set `key` to `text`, or remove it for `None`.
fn set_text(fm: &mut Frontmatter, key: &str, text: Option<String>) {
    match text {
        Some(text) => {
            fm.extra.insert(key.to_string(), Value::String(text));
        }
        None => {
            fm.extra.remove(key);
        }
    }
}

/// Append `line` to the `log` list of `fm`, creating the list when absent or null. A line equal
/// to the last one is not appended. The caller has read the frontmatter as an entry, so an
/// existing `log` is a list of strings or null.
fn append_log(fm: &mut Frontmatter, line: String) {
    let slot = fm
        .extra
        .entry(KEY_LOG.to_string())
        .or_insert_with(|| Value::Array(Vec::new()));
    if slot.is_null() {
        *slot = Value::Array(Vec::new());
    }
    if let Value::Array(items) = slot {
        if items.last().and_then(Value::as_str) != Some(line.as_str()) {
            items.push(Value::String(line));
        }
    }
}

/// Append one `Edited` item for each of `fields`, dated `today`, in the name of `actor`. An item
/// is not appended when it equals the last one (see `append_log`), and a field name the grammar
/// cannot carry (one that holds whitespace) gets none: the edit stands without its item.
fn log_edits(fm: &mut Frontmatter, fields: Vec<String>, today: NaiveDate, actor: &str) {
    for field in fields {
        let item = LogItem {
            date: today,
            event: LogEvent::Edited { field },
            actor: actor_token(actor),
        };
        if let Some(line) = item.render() {
            append_log(fm, line);
        }
    }
}

/// Write the `anchors` list of `doc`, in the order given; an empty slice removes the key. This is
/// the only writer of the key for a box entry: the `doc` door and `fields` refuse it as a reserved
/// name. The result is not re-read against a schema (the caller re-reads it with the rest of its
/// edit); a document with no frontmatter is `NoFrontmatter`. The list the document holds is
/// replaced whatever it holds, so a list that does not read is repaired here
/// ([`read_entry_ignoring_anchors`]); any other defect of the entry refuses the write.
pub fn set_anchors(doc: &str, anchors: &[Anchor]) -> Result<String, Vec<WriteProblem>> {
    read_entry_ignoring_anchors(doc)?;
    write_anchors_key(doc, anchors)
}

/// [`set_anchors`] for a document that is not a box entry (a spec or a plan): the key is written
/// with no entry check, and a document with no frontmatter gains a block that holds only
/// `anchors:`, its body byte-identical. An empty list on a document with no frontmatter returns
/// the text unchanged.
pub fn set_document_anchors(doc: &str, anchors: &[Anchor]) -> Result<String, Vec<WriteProblem>> {
    // "Has frontmatter" is `parse`'s answer, so a CRLF block is edited and not buried under a new
    // one. A block that does not parse falls through to the edit, which refuses it as `BadYaml`.
    if frontmatter::parse(doc).map_or(true, |(fm, _)| fm.is_some()) {
        return write_anchors_key(doc, anchors);
    }
    if anchors.is_empty() {
        return Ok(doc.to_string());
    }
    // No frontmatter: serialize the block alone, then put the untouched document under it.
    let block = write_anchors_key("", anchors)?;
    Ok(format!("{block}\n{doc}"))
}

/// The one place the `anchors` key is written: replace the list, or remove the key when empty.
fn write_anchors_key(doc: &str, anchors: &[Anchor]) -> Result<String, Vec<WriteProblem>> {
    // A line splice leaves every other byte of the frontmatter alone; the normalizing writer
    // below re-serializes it, so it runs only when the splice declines or the YAML is bad.
    if frontmatter::parse(doc).is_ok() {
        let items: Vec<String> = anchors.iter().map(Anchor::render).collect();
        if let Some(text) = frontmatter::splice_list_key(doc, KEY_ANCHORS, &items) {
            return Ok(text);
        }
    }
    edit_doc(doc, |fm| {
        if anchors.is_empty() {
            fm.extra.remove(KEY_ANCHORS);
        } else {
            fm.extra.insert(
                KEY_ANCHORS.to_string(),
                Value::Array(anchors.iter().map(|a| Value::String(a.render())).collect()),
            );
        }
        Ok(())
    })
}

/// Re-date the revisit of an entry without a status write: the entry's own status must need one,
/// and `date` must not be before `today`. `status_since` and `closed` stay.
fn apply_revisit(
    fm: &mut Frontmatter,
    schema: &CollectionSchema,
    date: NaiveDate,
    today: NaiveDate,
) -> Result<(), Vec<WriteProblem>> {
    let meta = entry_of(fm)?;
    let Some(class) = schema.statuses.get(&meta.status).copied() else {
        return Err(vec![WriteProblem::StatusUndeclared(meta.status)]);
    };
    if !class.needs_revisit() {
        return Err(vec![revisit_not_needed(schema, &meta.status)]);
    }
    if date < today {
        return Err(vec![WriteProblem::RevisitPast(date)]);
    }
    set_date(fm, "revisit_by", Some(date));
    Ok(())
}

/// Name the event an entry waits on without a status write: the entry's own status must need a
/// revisit. Unless `keep_date`, the stored `revisit_by` is removed, as it would decide over the
/// event. The one-line rule is the re-read's (`EntryError::BadRevisitWhen`).
fn apply_revisit_when(
    fm: &mut Frontmatter,
    schema: &CollectionSchema,
    phrase: &str,
    keep_date: bool,
) -> Result<(), Vec<WriteProblem>> {
    let meta = entry_of(fm)?;
    let Some(class) = schema.statuses.get(&meta.status).copied() else {
        return Err(vec![WriteProblem::StatusUndeclared(meta.status)]);
    };
    if !class.needs_revisit() {
        return Err(vec![revisit_not_needed(schema, &meta.status)]);
    }
    if !keep_date {
        set_date(fm, "revisit_by", None);
    }
    set_text(fm, "revisit_when", Some(phrase.trim().to_string()));
    Ok(())
}
/// Set or delete declared fields of an entry document. `Some(v)` sets a field; `None` and
/// `Some(Value::Null)` delete it. Every refusal is collected before any edit: a reserved name
/// (set or deleted) is `FieldReserved`, a table column being set is too, and an undeclared name being set is `FieldUndeclared`. An undeclared,
/// non-reserved key the document already carries may be deleted, so a stray key can be repaired;
/// one it does not carry is refused too, so a typo is not a silent no-op (a declared key that is
/// absent still deletes, as a no-op).
/// A wrong type or any other defect is caught by the re-read, which every `Ok` passes, an empty
/// edit included (a valid document then comes back unchanged).
pub fn change_fields(
    doc: &str,
    schema: &CollectionSchema,
    edits: &BTreeMap<String, Option<Value>>,
) -> Result<String, Vec<WriteProblem>> {
    read_entry(doc)?;
    if edits.is_empty() {
        reread(schema, doc)?;
        return Ok(doc.to_string());
    }
    let text = edit_doc(doc, |fm| apply_fields(fm, schema, edits))?;
    reread(schema, &text)?;
    Ok(text)
}

/// The field step of `change_fields` on a frontmatter, without the re-read: every refusal is
/// collected before any edit.
fn apply_fields(
    fm: &mut Frontmatter,
    schema: &CollectionSchema,
    edits: &BTreeMap<String, Option<Value>>,
) -> Result<(), Vec<WriteProblem>> {
    let kind = fm.extra.get("entry_kind").and_then(Value::as_str);
    let required = schema.required_for(kind.unwrap_or_default());
    let problems: Vec<WriteProblem> = edits
        .iter()
        .filter_map(|(name, edit)| {
            if is_reserved_name(name) {
                return Some(WriteProblem::FieldReserved(name.clone()));
            }
            let deleting = matches!(edit, None | Some(Value::Null));
            if !deleting && is_table_column(name) {
                return Some(WriteProblem::FieldReserved(name.clone()));
            }
            let held = fm.extra.get(name).is_some_and(|value| !value.is_null());
            if deleting && held && required.contains(name) {
                return Some(WriteProblem::FieldKept(name.clone()));
            }
            let known = if deleting {
                schema.fields.contains_key(name) || fm.extra.contains_key(name)
            } else {
                schema.fields.contains_key(name)
            };
            (!known).then(|| WriteProblem::FieldUndeclared(name.clone()))
        })
        .collect();
    if !problems.is_empty() {
        return Err(problems);
    }
    for (name, edit) in edits {
        match edit {
            Some(value) if !value.is_null() => {
                fm.extra.insert(name.clone(), value.clone());
            }
            _ => {
                fm.extra.remove(name);
            }
        }
    }
    Ok(())
}

/// What `update_entry` is asked to change. A `None` part is left alone.
#[derive(Debug, Clone, Default)]
pub struct UpdateSpec<'a> {
    pub status: Option<&'a str>,
    pub revisit_by: Option<NaiveDate>,
    /// The event the entry waits on; alone it is set without a status write, as `revisit_by` is.
    pub revisit_when: Option<&'a str>,
    pub title: Option<&'a str>,
    pub tags: Option<Vec<String>>,
    /// `Some(None)` removes `valid`.
    pub valid: Option<Option<&'a str>>,
    /// As the edits of `change_fields`.
    pub fields: BTreeMap<String, Option<Value>>,
}

/// Apply every part of `spec` to an entry document and validate the final text once, so a defect
/// one part repairs (an undeclared status next to a stray key) does not block the other.
/// A `status` is a `change_status` (with `revisit_by`); a `revisit_by` alone re-dates the entry's
/// own revisit, keeps `status_since`, and is refused unless its status needs one. `title` must be
/// one line with a slug. `tags` are trimmed, emptied and de-duplicated. `valid: Some(None)`
/// removes `valid`. `fields` are `change_fields` edits. The refusals of every part are returned
/// together.
/// `entry_kind` is fixed: setting it is `KindFixed`, and a document whose own kind the schema
/// does not declare is `KindNotRepairable`, which names that kind. A document that does not parse as an entry is `Invalid`; neither is
/// repairable here. An empty spec is `EmptyUpdate`. When the update writes the status, a log item
/// is appended as `change_status` does, in the name of `actor`. Each of these that ends with
/// another value appends one `Edited` item, in the name of `actor` and in this order: a
/// `revisit_by` given without a status, a `revisit_when` given without a status, each field of
/// `fields` (a deleted field counts), the
/// `title`, the `valid`. `tags` append none, and a value set to what it was appends none.
pub fn update_entry(
    doc: &str,
    schema: &CollectionSchema,
    spec: &UpdateSpec<'_>,
    today: NaiveDate,
    actor: &str,
) -> Result<String, Vec<WriteProblem>> {
    if spec.status.is_none()
        && spec.revisit_by.is_none()
        && spec.revisit_when.is_none()
        && spec.title.is_none()
        && spec.tags.is_none()
        && spec.valid.is_none()
        && spec.fields.is_empty()
    {
        return Err(vec![WriteProblem::EmptyUpdate]);
    }
    let meta = read_entry(doc)?;
    if !schema.entry_kinds.contains(&meta.entry_kind) {
        return Err(vec![WriteProblem::KindNotRepairable(meta.entry_kind)]);
    }
    let text = edit_doc(doc, |fm| {
        let mut problems = Vec::new();
        let mut collect = |step: Result<(), Vec<WriteProblem>>| {
            if let Err(found) = step {
                for problem in found {
                    // A date and an event refused for the same status give one refusal.
                    if !problems.contains(&problem) {
                        problems.push(problem);
                    }
                }
            }
        };
        let mut edited: Vec<String> = Vec::new();
        match (spec.status, spec.revisit_by) {
            (Some(status), revisit_by) => collect(apply_status(
                fm,
                schema,
                status,
                revisit_by,
                spec.revisit_when,
                today,
                actor,
            )),
            (None, by) => {
                let was_by = fm.extra.get("revisit_by").cloned();
                let was_when = fm.extra.get("revisit_when").cloned();
                if let Some(date) = by {
                    collect(apply_revisit(fm, schema, date, today));
                }
                if let Some(phrase) = spec.revisit_when {
                    collect(apply_revisit_when(fm, schema, phrase, by.is_some()));
                }
                if fm.extra.get("revisit_by") != was_by.as_ref() {
                    edited.push("revisit_by".to_string());
                }
                if fm.extra.get("revisit_when") != was_when.as_ref() {
                    edited.push("revisit_when".to_string());
                }
            }
        }
        let mut edits = spec.fields.clone();
        if edits.remove("entry_kind").is_some() {
            collect(Err(vec![WriteProblem::KindFixed]));
        }
        let was: Vec<(String, Option<Value>)> = edits
            .keys()
            .map(|name| (name.clone(), fm.extra.get(name).cloned()))
            .collect();
        collect(apply_fields(fm, schema, &edits));
        edited.extend(
            was.into_iter()
                .filter(|(name, was)| fm.extra.get(name) != was.as_ref())
                .map(|(name, _)| name),
        );
        if let Some(title) = spec.title {
            if slug(title).is_some() && !title.contains(['\n', '\r']) {
                if fm.title.as_deref() != Some(title) {
                    edited.push("title".to_string());
                }
                fm.title = Some(title.to_string());
            } else {
                collect(Err(vec![WriteProblem::Title(title.to_string())]));
            }
        }
        if let Some(tags) = &spec.tags {
            let mut kept: Vec<String> = Vec::new();
            for tag in tags.iter().map(|t| t.trim()).filter(|t| !t.is_empty()) {
                if !kept.iter().any(|k| k == tag) {
                    kept.push(tag.to_string());
                }
            }
            fm.tags = kept;
        }
        match spec.valid {
            Some(Some(valid)) => {
                let was = fm
                    .extra
                    .insert("valid".to_string(), Value::String(valid.to_string()));
                if was != Some(Value::String(valid.to_string())) {
                    edited.push("valid".to_string());
                }
            }
            Some(None) => {
                edited.extend(fm.extra.remove("valid").map(|_| "valid".to_string()));
            }
            None => {}
        }
        if problems.is_empty() {
            log_edits(fm, edited, today, actor);
            Ok(())
        } else {
            Err(problems)
        }
    })?;
    reread(schema, &text)?;
    Ok(text)
}

/// The three dates an entry file carries. The caller owns them: `new_entry` gives all three the
/// value of today, a migration gives the dates the old entry had.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntryDates {
    pub created: NaiveDate,
    pub status_since: NaiveDate,
    pub closed: Option<NaiveDate>,
}

/// How `render_entry` differs from `new_entry`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderRules {
    /// Refuse a `revisit_by` before `now`. A migration of old entries turns this off.
    pub refuse_past_revisit: bool,
    /// The file stem to use in place of the dated or slug stem built from the title.
    pub fixed_stem: Option<String>,
    /// The actor of the creation item. `None` writes no `log` (the tracker migration).
    pub created_by: Option<String>,
}

/// The key of a fixed stem: the key rules `key_of` applies to a file name, and the reserved stem
/// is refused.
fn fixed_key(stem: &str) -> Option<Key> {
    Key::parse(stem)
        .ok()
        .filter(|key| key.as_str() != RESERVED_STEM)
}

/// Render a new entry file with the dates the caller gives. Every problem the pre-checks find is
/// returned together; the text is rendered and re-read only when they found none.
pub fn render_entry(
    schema: &CollectionSchema,
    collection_dir: &str,
    template: Option<&str>,
    input: &NewEntry<'_>,
    dates: &EntryDates,
    now: NaiveDate,
    rules: &RenderRules,
) -> Result<EntryFile, Vec<WriteProblem>> {
    let mut problems = Vec::new();
    if !schema.entry_kinds.iter().any(|k| k == input.entry_kind) {
        problems.push(WriteProblem::KindUndeclared(input.entry_kind.to_string()));
    }
    let status = input
        .status
        .unwrap_or_else(|| schema.initial_for(input.entry_kind));
    let class = schema.statuses.get(status).copied();
    if class.is_some() {
        problems.extend(not_of_kind(schema, input.entry_kind, status));
    }
    match class {
        None => problems.push(WriteProblem::StatusUndeclared(status.to_string())),
        Some(c)
            if !c.needs_revisit()
                && (input.revisit_by.is_some() || input.revisit_when.is_some()) =>
        {
            problems.push(revisit_not_needed(schema, status));
        }
        Some(_) => {
            let past = input
                .revisit_by
                .filter(|date| rules.refuse_past_revisit && *date < now);
            if let Some(date) = past {
                problems.push(WriteProblem::RevisitPast(date));
            }
        }
    }
    if let Some(class) = class {
        let terminal = class == StatusClass::Terminal;
        if terminal != dates.closed.is_some() {
            problems.push(WriteProblem::ClosedMismatch { terminal });
        }
    }
    let dated = [
        ("created", Some(dates.created)),
        ("status_since", Some(dates.status_since)),
        ("closed", dates.closed),
    ];
    for (field, date) in dated {
        let Some(date) = date else { continue };
        if field != "created" && date < dates.created {
            problems.push(WriteProblem::DateOrder {
                field,
                date,
                created: dates.created,
            });
        }
        if date > now {
            problems.push(WriteProblem::DateInFuture { field, date });
        }
    }
    let one_line = !input.title.contains(['\n', '\r']);
    let title_slug = slug(input.title).filter(|_| one_line);
    let stem = match (&rules.fixed_stem, &title_slug) {
        // A fixed stem needs no slug: the title is only the document title.
        (Some(fixed), _) => {
            if input.title.trim().is_empty() || !one_line {
                problems.push(WriteProblem::Title(input.title.to_string()));
            }
            match fixed_key(fixed) {
                Some(key) => Some(Ok(key)),
                None => {
                    problems.push(WriteProblem::FixedStem(fixed.clone()));
                    None
                }
            }
        }
        (None, None) => {
            problems.push(WriteProblem::Title(input.title.to_string()));
            None
        }
        (None, Some(s)) => Some(entry_stem(schema.key_style, dates.created, s)),
    };
    let key = match stem {
        None => None,
        Some(Ok(key)) => Some(key),
        Some(Err(e)) => {
            problems.push(WriteProblem::Stem(e));
            None
        }
    };
    for name in input.fields.keys() {
        if is_reserved_name(name) || is_table_column(name) {
            problems.push(WriteProblem::FieldReserved(name.clone()));
        } else if !schema.fields.contains_key(name) {
            problems.push(WriteProblem::FieldUndeclared(name.clone()));
        }
    }
    let created_line = match &rules.created_by {
        Some(actor) => {
            let item = LogItem {
                date: dates.created,
                event: LogEvent::Created {
                    status: status.to_string(),
                },
                actor: actor_token(actor),
            };
            let line = item.render();
            if line.is_none() {
                problems.push(WriteProblem::StatusNotLoggable(status.to_string()));
            }
            line
        }
        None => None,
    };
    let (Some(key), Some(_), true) = (key, class, problems.is_empty()) else {
        return Err(problems);
    };

    // A null field is an absent one, as in `change_fields`.
    let mut extra: BTreeMap<String, Value> = input
        .fields
        .iter()
        .filter(|(_, v)| !v.is_null())
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    extra.insert("entry_kind".into(), Value::String(input.entry_kind.into()));
    extra.insert("status_since".into(), iso(dates.status_since));
    extra.insert("created".into(), iso(dates.created));
    if let Some(closed) = dates.closed {
        extra.insert("closed".into(), iso(closed));
    }
    if let Some(date) = input.revisit_by {
        extra.insert("revisit_by".into(), iso(date));
    }
    if let Some(phrase) = input.revisit_when {
        extra.insert("revisit_when".into(), Value::String(phrase.trim().into()));
    }
    if let Some(valid) = input.valid {
        extra.insert("valid".into(), Value::String(valid.into()));
    }
    if let Some(line) = created_line {
        extra.insert(KEY_LOG.into(), Value::Array(vec![Value::String(line)]));
    }
    let fm = Frontmatter {
        kind: Some("entry".into()),
        status: Some(status.into()),
        title: Some(input.title.into()),
        tags: input.tags.clone(),
        extra,
        ..Frontmatter::default()
    };
    // A blank body is no body: the template stands in for it, as for `None`.
    let body = input
        .body
        .filter(|body| !body.trim().is_empty())
        .or(template)
        .unwrap_or("");
    let text = frontmatter::write(&fm, &frontmatter::render_body(body));
    reread(schema, &text)?;
    Ok(EntryFile {
        rel_path: entry_rel_path(collection_dir, &key),
        key,
        text,
    })
}

/// Render a new entry file, dated today, optionally with an explicit `fixed_stem` (instead of
/// deriving the stem from `title`). See [`render_entry`]. A field required of the entry's kind
/// ([`CollectionSchema::required_for`]) must be set (and not null) here.
pub fn new_entry_with_stem(
    schema: &CollectionSchema,
    collection_dir: &str,
    template: Option<&str>,
    input: &NewEntry<'_>,
    today: NaiveDate,
    actor: &str,
    fixed_stem: Option<String>,
) -> Result<EntryFile, Vec<WriteProblem>> {
    let missing = missing_required_entry_fields(schema, input.entry_kind, &input.fields);
    if !missing.is_empty() {
        return Err(vec![WriteProblem::Invalid(missing)]);
    }
    let terminal = schema
        .statuses
        .get(
            input
                .status
                .unwrap_or_else(|| schema.initial_for(input.entry_kind)),
        )
        .is_some_and(|class| *class == StatusClass::Terminal);
    render_entry(
        schema,
        collection_dir,
        template,
        input,
        &EntryDates {
            created: today,
            status_since: today,
            closed: terminal.then_some(today),
        },
        today,
        &RenderRules {
            refuse_past_revisit: true,
            fixed_stem,
            created_by: Some(actor.to_string()),
        },
    )
}

/// Render a new entry file, dated today. See [`render_entry`]. A field required of the entry's kind
/// ([`CollectionSchema::required_for`]) must be set (and not null) here. A later write does not ask an entry that
/// lacks it, and does not remove it from an entry that holds it ([`WriteProblem::FieldKept`]).
pub fn new_entry(
    schema: &CollectionSchema,
    collection_dir: &str,
    template: Option<&str>,
    input: &NewEntry<'_>,
    today: NaiveDate,
    actor: &str,
) -> Result<EntryFile, Vec<WriteProblem>> {
    new_entry_with_stem(schema, collection_dir, template, input, today, actor, None)
}

#[cfg(test)]
mod tests;
