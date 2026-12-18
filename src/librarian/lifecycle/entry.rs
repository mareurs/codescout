//! Entry metadata: the frontmatter every tracker entry carries, and its checks against the
//! collection schema.
//!
//! Pure: `parse_entry` reads an already-parsed `Frontmatter` and reports every problem it
//! finds (for `log`, only the first bad item); `validate_entry` checks the result against a `CollectionSchema`. Only frontmatter
//! dates and statuses are read, never a git date. A YAML null counts as an absent key, the
//! same rule `schema.rs` uses.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use serde_json::Value;

use super::anchor::{Anchor, KEY_ANCHORS};
use super::log::{LogItem, KEY_LOG};
use super::schema::{CollectionSchema, FieldType, StatusClass};
use crate::librarian::statements::{parse_validity, Validity};
use crate::markdown::frontmatter::Frontmatter;

/// The frontmatter key that marks an entry archived: `archived: <YYYY-MM-DD>`.
pub const KEY_ARCHIVED: &str = "archived";

/// Frontmatter keys the lifecycle reads itself (`archived` is read by the tree); every other
/// `extra` key is a declared-field candidate and lands in `EntryMeta::fields`.
pub(crate) const RESERVED: [&str; 10] = [
    "entry_kind",
    "status_since",
    "created",
    "closed",
    "revisit_by",
    "revisit_when",
    "valid",
    KEY_ARCHIVED,
    KEY_LOG,
    KEY_ANCHORS,
];

/// An ISO `YYYY-MM-DD` date: the shape AND a real calendar day. `chrono`'s `%Y-%m-%d` alone
/// accepts `2026-8-20`, so the shape gate is not optional (same rule as `parse_validity`).
pub fn parse_date(s: &str) -> Option<NaiveDate> {
    let b = s.as_bytes();
    let shaped = b.len() == 10
        && b.iter().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                *c == b'-'
            } else {
                c.is_ascii_digit()
            }
        });
    if !shaped {
        return None;
    }
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

/// One entry's parsed frontmatter.
#[derive(Clone, Debug, PartialEq)]
pub struct EntryMeta {
    pub entry_kind: String,
    pub title: String,
    pub status: String,
    pub status_since: NaiveDate,
    pub created: NaiveDate,
    pub closed: Option<NaiveDate>,
    pub revisit_by: Option<NaiveDate>,
    /// The event a blocked or deferred entry waits on, one trimmed line; with no `revisit_by`, the
    /// entry falls due on the backstop date of [`revisit_date`].
    pub revisit_when: Option<String>,
    pub valid: Option<Validity>,
    pub tags: Vec<String>,
    /// The entry's `log` items, oldest first; empty when the key is absent or null.
    pub log: Vec<LogItem>,
    /// The entry's `anchors`, in the order written; empty when the key is absent or null. Only
    /// the lifecycle write path writes the key (`write::set_anchors`).
    pub anchors: Vec<Anchor>,
    /// Every `extra` key that is not one of the reserved entry keys, declared in the schema or
    /// not. A null value is kept as `Value::Null`; `validate_entry` skips null values.
    pub fields: BTreeMap<String, Value>,
}

/// Why a frontmatter block is not an entry.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryError {
    #[error("required field `{0}` is missing")]
    Missing(&'static str),
    #[error("field `{field}` is not an ISO date: {value:?}")]
    BadDate { field: &'static str, value: String },
    #[error("`valid` is not a validity: {0:?}")]
    BadValidity(String),
    /// `revisit_when` is not one non-empty line of text.
    #[error("`revisit_when` must be one non-empty line, the event the entry waits on: {0:?}")]
    BadRevisitWhen(String),
    #[error("{0}")]
    BadLog(String),
    /// An item of `anchors` does not read as an anchor: the number is its 1-based position.
    #[error("`anchors` item {0} does not read as an anchor (`<target> sha256:<64 hex digits>`)")]
    BadAnchor(usize),
    /// `anchors` is not a list at all.
    #[error("`anchors` is not a list of anchor items")]
    AnchorsNotAList,
}

/// The value under `key`; a YAML null counts as absent.
fn present<'a>(fm: &'a Frontmatter, key: &str) -> Option<&'a Value> {
    fm.extra.get(key).filter(|v| !v.is_null())
}

/// The string form of a scalar value: a string as written, a number or bool as printed.
/// `None` for a list or a map.
fn scalar_text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

/// A date key: `Ok(None)` when absent, an error when present but not a real ISO date.
fn date_field(fm: &Frontmatter, field: &'static str) -> Result<Option<NaiveDate>, EntryError> {
    let Some(v) = present(fm, field) else {
        return Ok(None);
    };
    let text = scalar_text(v).unwrap_or_else(|| v.to_string());
    parse_date(&text)
        .map(Some)
        .ok_or(EntryError::BadDate { field, value: text })
}

/// Parse an entry's frontmatter, collecting every error so an author fixes it in one pass.
pub fn parse_entry(fm: &Frontmatter) -> Result<EntryMeta, Vec<EntryError>> {
    let mut errs = Vec::new();

    let entry_kind = match present(fm, "entry_kind").and_then(Value::as_str) {
        Some(s) if !s.trim().is_empty() => Some(s.to_string()),
        _ => {
            errs.push(EntryError::Missing("entry_kind"));
            None
        }
    };
    let title = fm.title.clone().filter(|s| !s.trim().is_empty());
    if title.is_none() {
        errs.push(EntryError::Missing("title"));
    }
    let status = fm.status.clone().filter(|s| !s.trim().is_empty());
    if status.is_none() {
        errs.push(EntryError::Missing("status"));
    }

    let mut required_date = |field: &'static str| match date_field(fm, field) {
        Ok(Some(date)) => Some(date),
        Ok(None) => {
            errs.push(EntryError::Missing(field));
            None
        }
        Err(e) => {
            errs.push(e);
            None
        }
    };
    let status_since = required_date("status_since");
    let created = required_date("created");

    let mut optional_date = |field: &'static str| match date_field(fm, field) {
        Ok(date) => date,
        Err(e) => {
            errs.push(e);
            None
        }
    };
    let closed = optional_date("closed");
    let revisit_by = optional_date("revisit_by");
    let revisit_when = match present(fm, "revisit_when") {
        None => None,
        Some(Value::String(s)) if !s.trim().is_empty() && !s.contains(['\n', '\r']) => {
            Some(s.trim().to_string())
        }
        Some(v) => {
            errs.push(EntryError::BadRevisitWhen(
                scalar_text(v).unwrap_or_else(|| v.to_string()),
            ));
            None
        }
    };

    let valid = match present(fm, "valid") {
        None => None,
        Some(v) => {
            let text = scalar_text(v).unwrap_or_else(|| v.to_string());
            match parse_validity(&format!("**Valid:** {text}")) {
                Ok(Some(validity)) => Some(validity),
                // A declared value that names no class (an empty string reads as no declaration).
                Ok(None) => {
                    errs.push(EntryError::BadValidity(format!(
                        "`**Valid:** {text}` declares no class"
                    )));
                    None
                }
                Err(e) => {
                    errs.push(EntryError::BadValidity(e.message));
                    None
                }
            }
        }
    };

    let log = match present(fm, KEY_LOG) {
        None => Vec::new(),
        Some(Value::Array(items)) => {
            let mut parsed = Vec::with_capacity(items.len());
            let mut ok = true;
            for (i, item) in items.iter().enumerate() {
                match item.as_str() {
                    None => {
                        errs.push(EntryError::BadLog(
                            "`log` is not a list of text items".to_string(),
                        ));
                        ok = false;
                        break;
                    }
                    Some(text) => match LogItem::parse(text) {
                        Some(li) => parsed.push(li),
                        None => {
                            errs.push(EntryError::BadLog(format!(
                                "`log` item {} does not read as a log item: {text}",
                                i + 1
                            )));
                            ok = false;
                            break;
                        }
                    },
                }
            }
            if ok {
                parsed
            } else {
                Vec::new()
            }
        }
        Some(_) => {
            errs.push(EntryError::BadLog(
                "`log` is not a list of text items".to_string(),
            ));
            Vec::new()
        }
    };

    let anchors = match present(fm, KEY_ANCHORS) {
        None => Vec::new(),
        Some(Value::Array(items)) => {
            let parsed: Result<Vec<Anchor>, usize> = items
                .iter()
                .enumerate()
                .map(|(i, item)| item.as_str().and_then(Anchor::parse).ok_or(i + 1))
                .collect();
            parsed.unwrap_or_else(|first_bad| {
                errs.push(EntryError::BadAnchor(first_bad));
                Vec::new()
            })
        }
        Some(_) => {
            errs.push(EntryError::AnchorsNotAList);
            Vec::new()
        }
    };

    match (entry_kind, title, status, status_since, created) {
        (Some(entry_kind), Some(title), Some(status), Some(status_since), Some(created))
            if errs.is_empty() =>
        {
            Ok(EntryMeta {
                entry_kind,
                title,
                status,
                status_since,
                created,
                closed,
                revisit_by,
                revisit_when,
                valid,
                tags: fm.tags.clone(),
                log,
                anchors,
                fields: fm
                    .extra
                    .iter()
                    .filter(|(k, _)| !RESERVED.contains(&k.as_str()))
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect(),
            })
        }
        _ => Err(errs),
    }
}

/// A way an otherwise well-formed entry breaks its collection's schema.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryProblem {
    #[error("entry_kind {0:?} is not declared in the collection readme")]
    KindUndeclared(String),
    #[error("tag {tag:?} is not declared in the collection readme (the tags are: {})", declared.join(", "))]
    TagUndeclared { tag: String, declared: Vec<String> },
    #[error("status {0:?} is not declared in the collection readme")]
    StatusUndeclared(String),
    /// The readme declares the status, but not for the type that holds the entry's kind.
    #[error("status {status:?} is not a status of kind {kind:?}; use one of its statuses: {}", allowed.join(", "))]
    StatusNotOfKind {
        status: String,
        kind: String,
        /// The statuses of the kind's type, sorted.
        allowed: Vec<String>,
    },
    #[error("status {status:?} needs a revisit_by date or a revisit_when event")]
    RevisitMissing { status: String },
    #[error("status {status:?} is terminal but the entry has no closed date")]
    ClosedMissing { status: String },
    #[error("status {status:?} is not terminal but the entry has a closed date")]
    ClosedOnNonTerminal { status: String },
    /// The entry carries `archived:` but its status is not terminal: archiving is for finished
    /// work.
    #[error("archived entry has status {status:?}, which is not terminal")]
    NonTerminalArchived { status: String },
    #[error("field {0:?} is not declared in the collection readme")]
    FieldUndeclared(String),
    #[error("field {field:?} does not fit its declared type ({expected})")]
    FieldType { field: String, expected: FieldType },
    /// The readme declares the field `required: true` and a new entry has none. Raised at add only:
    /// an entry written before the readme asked for the field stays valid without it.
    #[error(
        "field {field:?} is required by the collection readme and the entry has none ({expected})"
    )]
    FieldRequired { field: String, expected: FieldType },
    /// The entry's frontmatter does not parse as an entry, so there is no meta to check
    /// against the schema: every parse error, as `parse_entry` reported them.
    #[error("frontmatter is not an entry: {}", joined(.0))]
    Unparsed(Vec<EntryError>),
}

/// The messages of `errors`, ` | `-separated: a `; ` here would add a second separator to the
/// `<what is wrong>; <remedy>` text of a `WriteProblem` that holds them.
fn joined(errors: &[EntryError]) -> String {
    errors
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(" | ")
}

/// The class the schema gives this entry's status word, if it declares one.
pub fn class_of(schema: &CollectionSchema, meta: &EntryMeta) -> Option<StatusClass> {
    schema.statuses.get(&meta.status).copied()
}

/// The date an entry whose class `needs_revisit()` ([`StatusClass::needs_revisit`] is the single
/// source of which classes) is overdue to be revisited, if it is: `revisit_by` strictly before
/// `today`. A date of today is not yet overdue; an entry of any other class is never due, and
/// neither is one with no `revisit_by`.
pub fn revisit_due(
    class: StatusClass,
    revisit_by: Option<NaiveDate>,
    today: NaiveDate,
) -> Option<NaiveDate> {
    if !class.needs_revisit() {
        return None;
    }
    revisit_by.filter(|by| *by < today)
}

/// Days after `status_since` that an entry waiting on an event (`revisit_when`, no `revisit_by`)
/// falls due when its collection declares no `stale_after`.
pub const REVISIT_WHEN_BACKSTOP_DAYS: u32 = 90;

/// The one revisit date of an entry: `revisit_by` when written; else, for an entry that names the
/// event it waits on, `status_since` plus the collection's `stale_after` days (or
/// [`REVISIT_WHEN_BACKSTOP_DAYS`]); else none. A date past the calendar's end is none: never due.
pub fn revisit_date(
    revisit_by: Option<NaiveDate>,
    revisit_when: Option<&str>,
    status_since: NaiveDate,
    stale_after_days: Option<u32>,
) -> Option<NaiveDate> {
    if revisit_by.is_some() {
        return revisit_by;
    }
    revisit_when?;
    let days = stale_after_days.unwrap_or(REVISIT_WHEN_BACKSTOP_DAYS);
    status_since.checked_add_days(chrono::Days::new(days.into()))
}

/// Whether `v` has the shape `ty` declares.
fn fits(ty: &FieldType, v: &Value) -> bool {
    let is_scalar = |v: &Value| matches!(v, Value::String(_) | Value::Number(_) | Value::Bool(_));
    match ty {
        FieldType::Scalar => is_scalar(v),
        FieldType::Enum(values) => v.as_str().is_some_and(|s| values.iter().any(|x| x == s)),
        FieldType::List => v.as_array().is_some_and(|a| a.iter().all(is_scalar)),
        FieldType::Number => v.is_number(),
        FieldType::Date => v.as_str().is_some_and(|s| parse_date(s).is_some()),
        FieldType::Ref { many: false, .. } => v.is_string(),
        FieldType::Ref { many: true, .. } => {
            v.as_array().is_some_and(|a| a.iter().all(Value::is_string))
        }
    }
}

/// Check the declared types of non-null fields.
pub(crate) fn validate_entry_fields(
    schema: &CollectionSchema,
    fields: &BTreeMap<String, Value>,
) -> Vec<EntryProblem> {
    let mut probs = Vec::new();
    for (name, value) in fields.iter().filter(|(_, v)| !v.is_null()) {
        match schema.fields.get(name) {
            None => probs.push(EntryProblem::FieldUndeclared(name.clone())),
            Some(ty) if !fits(ty, value) => probs.push(EntryProblem::FieldType {
                field: name.clone(),
                expected: ty.clone(),
            }),
            Some(_) => {}
        }
    }
    probs
}

/// The fields required of `kind` ([`CollectionSchema::required_for`]) that are missing from the
/// input for a new entry.
pub(crate) fn missing_required_entry_fields(
    schema: &CollectionSchema,
    kind: &str,
    fields: &BTreeMap<String, Value>,
) -> Vec<EntryProblem> {
    schema
        .required_for(kind)
        .iter()
        .filter(|name| fields.get(*name).is_none_or(Value::is_null))
        .filter_map(|name| {
            Some(EntryProblem::FieldRequired {
                field: name.clone(),
                expected: schema.fields.get(name)?.clone(),
            })
        })
        .collect()
}

/// Check an entry against its collection's schema. A status the schema gives no class
/// reports `StatusUndeclared` and no class-rule problems. A declared status that the type of the
/// entry's kind does not hold reports `StatusNotOfKind`.
pub fn validate_entry(schema: &CollectionSchema, meta: &EntryMeta) -> Vec<EntryProblem> {
    let mut probs = Vec::new();

    if !schema.entry_kinds.contains(&meta.entry_kind) {
        probs.push(EntryProblem::KindUndeclared(meta.entry_kind.clone()));
    }

    match class_of(schema, meta) {
        None => probs.push(EntryProblem::StatusUndeclared(meta.status.clone())),
        Some(class) => {
            let status = || meta.status.clone();
            if let Some(allowed) = schema.kind_excludes(&meta.entry_kind, &meta.status) {
                probs.push(EntryProblem::StatusNotOfKind {
                    status: status(),
                    kind: meta.entry_kind.clone(),
                    allowed,
                });
            }
            if class.needs_revisit() && meta.revisit_by.is_none() && meta.revisit_when.is_none() {
                probs.push(EntryProblem::RevisitMissing { status: status() });
            }
            match (class == StatusClass::Terminal, meta.closed.is_some()) {
                (true, false) => probs.push(EntryProblem::ClosedMissing { status: status() }),
                (false, true) => probs.push(EntryProblem::ClosedOnNonTerminal { status: status() }),
                _ => {}
            }
        }
    }

    if !schema.entry_tags.is_empty() {
        for tag in meta.tags.iter().filter(|t| !schema.entry_tags.contains(t)) {
            probs.push(EntryProblem::TagUndeclared {
                tag: tag.clone(),
                declared: schema.entry_tags.clone(),
            });
        }
    }

    probs.extend(validate_entry_fields(schema, &meta.fields));
    probs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::lifecycle::schema::parse_schema;
    use crate::librarian::lifecycle::testkit::{d, fm};

    fn schema() -> CollectionSchema {
        let y = "title: F\nlifetime: ledger\nentry_kinds: [friction]\nstatuses: {open: open, waiting: blocked, fixed: terminal}\ninitial_status: open\nfields:\n  severity: {type: enum, values: [low, high]}\n";
        parse_schema(&fm(y)).unwrap()
    }
    const BASE: &str =
        "entry_kind: friction\ntitle: T\nstatus_since: 2026-11-11\ncreated: 2026-11-10\n";

    #[test]
    fn quoted_and_unquoted_dates_parse_the_same_and_impossible_dates_are_errors() {
        let a = parse_entry(&fm(&format!("{BASE}status: open\n"))).unwrap();
        let b = parse_entry(&fm("entry_kind: friction\ntitle: T\nstatus: open\nstatus_since: '2026-11-11'\ncreated: \"2026-11-10\"\n")).unwrap();
        assert_eq!((a.created, a.status_since), (b.created, b.status_since));
        let bad = parse_entry(&fm("entry_kind: friction\ntitle: T\nstatus: open\nstatus_since: 2026-02-30\ncreated: 2026-11-10\n")).unwrap_err();
        assert!(bad.contains(&EntryError::BadDate {
            field: "status_since",
            value: "2026-02-30".into()
        }));
    }

    #[test]
    fn missing_required_fields_are_all_reported() {
        let errs = parse_entry(&fm("title: T\n")).unwrap_err();
        for f in ["entry_kind", "status", "status_since", "created"] {
            assert!(errs.contains(&EntryError::Missing(f)), "{f}");
        }
    }

    #[test]
    fn class_rules_and_a_hand_reopened_entry() {
        let s = schema();
        let waiting = parse_entry(&fm(&format!("{BASE}status: waiting\n"))).unwrap();
        assert!(
            validate_entry(&s, &waiting).contains(&EntryProblem::RevisitMissing {
                status: "waiting".into()
            })
        );
        let fixed = parse_entry(&fm(&format!("{BASE}status: fixed\n"))).unwrap();
        assert!(
            validate_entry(&s, &fixed).contains(&EntryProblem::ClosedMissing {
                status: "fixed".into()
            })
        );
        let reopened =
            parse_entry(&fm(&format!("{BASE}status: open\nclosed: 2026-11-11\n"))).unwrap();
        assert_eq!(
            validate_entry(&s, &reopened),
            vec![EntryProblem::ClosedOnNonTerminal {
                status: "open".into()
            }]
        );
        assert_eq!(class_of(&s, &reopened), Some(StatusClass::Open));
    }

    #[test]
    fn revisit_due_is_strictly_before_today_and_only_for_blocked_and_deferred() {
        let today = d("2026-11-11");
        let due = |class, by: Option<&str>| revisit_due(class, by.map(d), today);
        assert_eq!(
            due(StatusClass::Blocked, Some("2026-11-10")),
            Some(d("2026-11-10"))
        );
        // The boundary: a revisit date of today is not yet overdue.
        assert_eq!(due(StatusClass::Blocked, Some("2026-11-11")), None);
        assert_eq!(
            due(StatusClass::Deferred, Some("2026-11-01")),
            Some(d("2026-11-01"))
        );
        assert_eq!(due(StatusClass::Open, Some("2026-11-01")), None);
        assert_eq!(due(StatusClass::Terminal, Some("2026-11-01")), None);
        assert_eq!(due(StatusClass::Blocked, None), None);
        // A deferred entry is subject to the same strict boundary.
        assert_eq!(due(StatusClass::Deferred, Some("2026-11-11")), None);
    }

    /// Breaks if the backstop is dropped (an event wait never falls due), if the written date stops
    /// winning over the phrase, or if a huge `stale_after` overflows into a panic.
    #[test]
    fn revisit_date_takes_the_written_date_then_the_backstop() {
        let since = d("2026-11-01");
        assert_eq!(
            revisit_date(Some(d("2026-12-01")), Some("x"), since, Some(30)),
            Some(d("2026-12-01"))
        );
        assert_eq!(
            revisit_date(Some(d("2026-11-20")), None, since, Some(30)),
            Some(d("2026-11-20"))
        );
        assert_eq!(
            revisit_date(None, Some("x"), since, Some(30)),
            Some(d("2026-12-01"))
        );
        assert_eq!(
            revisit_date(None, Some("x"), since, None),
            Some(d("2027-01-30"))
        );
        assert_eq!(revisit_date(None, None, since, Some(30)), None);
        assert_eq!(revisit_date(None, Some("x"), since, Some(u32::MAX)), None);
    }

    /// Breaks if a blocked entry still needs a date when it names the event it waits on, or if
    /// the phrase leaks into the declared-field candidates.
    #[test]
    fn a_blocked_entry_with_only_revisit_when_is_valid() {
        let s = schema();
        let waiting = parse_entry(&fm(&format!(
            "{BASE}status: waiting\nrevisit_when: the operator rules on X\n"
        )))
        .unwrap();
        assert_eq!(validate_entry(&s, &waiting), vec![]);
        assert_eq!(
            waiting.revisit_when.as_deref(),
            Some("the operator rules on X")
        );
        assert!(!waiting.fields.contains_key("revisit_when"));
    }

    #[test]
    fn a_blocked_entry_with_neither_key_is_revisit_missing() {
        let s = schema();
        let waiting = parse_entry(&fm(&format!("{BASE}status: waiting\n"))).unwrap();
        let probs = validate_entry(&s, &waiting);
        assert_eq!(
            probs,
            vec![EntryProblem::RevisitMissing {
                status: "waiting".into()
            }]
        );
        let text = probs[0].to_string();
        assert!(
            text.contains("revisit_by") && text.contains("revisit_when"),
            "{text}"
        );
    }

    /// Breaks if a blank or multi-line phrase is accepted as a wait that names nothing.
    #[test]
    fn a_blank_or_multiline_revisit_when_is_malformed() {
        for bad in ["'  '", "\"a\\nb\"", "[a, b]"] {
            let errs = parse_entry(&fm(&format!(
                "{BASE}status: waiting\nrevisit_when: {bad}\n"
            )))
            .unwrap_err();
            assert!(
                errs.iter()
                    .any(|e| matches!(e, EntryError::BadRevisitWhen(_))),
                "{bad}: {errs:?}"
            );
        }
    }

    #[test]
    fn a_deferred_entry_without_revisit_by_is_revisit_missing() {
        let y = "title: F\nlifetime: ledger\nentry_kinds: [friction]\nstatuses: {open: open, parked: deferred, fixed: terminal}\ninitial_status: open\n";
        let s = parse_schema(&fm(y)).unwrap();
        let parked = parse_entry(&fm(&format!("{BASE}status: parked\n"))).unwrap();
        assert_eq!(class_of(&s, &parked), Some(StatusClass::Deferred));
        assert_eq!(
            validate_entry(&s, &parked),
            vec![EntryProblem::RevisitMissing {
                status: "parked".into()
            }]
        );
        let dated = parse_entry(&fm(&format!(
            "{BASE}status: parked\nrevisit_by: 2026-12-01\n"
        )))
        .unwrap();
        assert_eq!(validate_entry(&s, &dated), vec![]);
    }

    #[test]
    fn undeclared_words_and_typed_fields() {
        let s = schema();
        let e = parse_entry(&fm("entry_kind: win\ntitle: T\nstatus: shipped\nstatus_since: 2026-11-11\ncreated: 2026-11-10\nseverity: medium\nowner_hint: x\n")).unwrap();
        let probs = validate_entry(&s, &e);
        assert!(probs.contains(&EntryProblem::KindUndeclared("win".into())));
        assert!(probs.contains(&EntryProblem::StatusUndeclared("shipped".into())));
        assert!(probs
            .iter()
            .any(|p| matches!(p, EntryProblem::FieldType { field, .. } if field == "severity")));
        assert!(probs.contains(&EntryProblem::FieldUndeclared("owner_hint".into())));
    }

    // --- additions beyond the brief ---

    #[test]
    fn parse_date_checks_shape_and_calendar() {
        assert_eq!(parse_date("2026-11-11"), Some(d("2026-11-11")));
        assert_eq!(parse_date("2026-02-30"), None);
        // chrono alone accepts these; the shape gate must refuse them.
        assert_eq!(parse_date("2026-8-20"), None);
        assert_eq!(parse_date("26-08-20"), None);
        assert_eq!(parse_date("2026-11-11 "), None);
        assert_eq!(parse_date(""), None);
    }

    #[test]
    fn a_bad_date_names_its_field_for_every_date_key() {
        let errs = parse_entry(&fm(&format!(
            "{BASE}status: open\ncreated: 2026-13-01\nrevisit_by: soon\nclosed: 2026-02-30\n"
        )))
        .unwrap_err();
        assert!(errs.contains(&EntryError::BadDate {
            field: "created",
            value: "2026-13-01".into()
        }));
        assert!(errs.contains(&EntryError::BadDate {
            field: "revisit_by",
            value: "soon".into()
        }));
        assert!(errs.contains(&EntryError::BadDate {
            field: "closed",
            value: "2026-02-30".into()
        }));
    }

    #[test]
    fn optional_dates_and_a_null_key_read_as_absent() {
        let e = parse_entry(&fm(&format!(
            "{BASE}status: open\nclosed:\nrevisit_by: 2026-12-01\n"
        )))
        .unwrap();
        assert_eq!(e.closed, None);
        assert_eq!(e.revisit_by, Some(d("2026-12-01")));
        // A null `closed` is absent, so an open entry carrying it is clean.
        assert!(validate_entry(&schema(), &e).is_empty());
    }

    #[test]
    fn a_null_required_key_is_missing() {
        let errs = parse_entry(&fm(
            "entry_kind: friction\ntitle: T\nstatus: open\nstatus_since:\ncreated: 2026-11-10\n",
        ))
        .unwrap_err();
        assert_eq!(errs, vec![EntryError::Missing("status_since")]);
    }

    #[test]
    fn valid_is_read_through_parse_validity_and_kept_out_of_fields() {
        let e = parse_entry(&fm(&format!(
            "{BASE}status: open\nvalid: dated 2026-11-11\nseverity: low\ntags: [a, b]\n"
        )))
        .unwrap();
        assert_eq!(e.valid, Some(Validity::Dated("2026-11-11".into())));
        assert_eq!(e.tags, vec!["a".to_string(), "b".to_string()]);
        assert_eq!(e.fields.keys().collect::<Vec<_>>(), vec!["severity"]);
        let inv = parse_entry(&fm(&format!("{BASE}status: open\nvalid: invariant\n"))).unwrap();
        assert_eq!(inv.valid, Some(Validity::Invariant));
        let bad = parse_entry(&fm(&format!(
            "{BASE}status: open\nvalid: dated 2026-02-30\n"
        )))
        .unwrap_err();
        assert!(matches!(bad.as_slice(), [EntryError::BadValidity(_)]));
        let unknown =
            parse_entry(&fm(&format!("{BASE}status: open\nvalid: forever\n"))).unwrap_err();
        assert!(matches!(unknown.as_slice(), [EntryError::BadValidity(_)]));
    }

    #[test]
    fn a_status_with_no_class_gives_no_class_rule_problems() {
        let e = parse_entry(&fm(&format!("{BASE}status: shipped\nclosed: 2026-11-11\n"))).unwrap();
        assert_eq!(class_of(&schema(), &e), None);
        assert_eq!(
            validate_entry(&schema(), &e),
            vec![EntryProblem::StatusUndeclared("shipped".into())]
        );
    }

    #[test]
    fn a_hand_reopened_blocked_entry_is_not_terminal() {
        let e = parse_entry(&fm(&format!(
            "{BASE}status: waiting\nrevisit_by: 2026-12-01\nclosed: 2026-11-11\n"
        )))
        .unwrap();
        assert_eq!(
            validate_entry(&schema(), &e),
            vec![EntryProblem::ClosedOnNonTerminal {
                status: "waiting".into()
            }]
        );
    }

    #[test]
    fn an_entry_without_log_has_an_empty_log() {
        let e = parse_entry(&fm(&format!("{BASE}status: open\n"))).unwrap();
        assert!(e.log.is_empty());
        let null = parse_entry(&fm(&format!("{BASE}status: open\nlog:\n"))).unwrap();
        assert!(null.log.is_empty());
    }

    #[test]
    fn log_items_are_parsed_in_order_and_kept_out_of_fields() {
        let e = parse_entry(&fm(&format!(
            "{BASE}status: open\nlog:\n- 2026-11-10 open created codescout:a\n- 2026-11-11 open -> fixed codescout:b\n"
        )))
        .unwrap();
        assert_eq!(e.log.len(), 2);
        assert_eq!(e.log[0].status_after(), Some("open"));
        assert_eq!(e.log[1].status_after(), Some("fixed"));
        assert!(!e.fields.contains_key("log"));
        assert!(validate_entry(&schema(), &e)
            .iter()
            .all(|p| !matches!(p, EntryProblem::FieldUndeclared(_))));
    }

    #[test]
    fn a_log_that_is_not_a_list_of_items_is_an_error_that_names_log() {
        for bad in [
            "log: text\n",
            "log: {a: 1}\n",
            "log:\n- 7\n",
            "log:\n- 2026-11-10 open created codescout:a\n- not an item\n",
        ] {
            let errs = parse_entry(&fm(&format!("{BASE}status: open\n{bad}"))).unwrap_err();
            assert!(
                errs.iter()
                    .any(|e| matches!(e, EntryError::BadLog(_)) && e.to_string().contains("log")),
                "{bad:?}: {errs:?}"
            );
        }
    }

    #[test]
    fn a_bad_log_item_is_numbered_from_one() {
        let errs = parse_entry(&fm(&format!(
            "{BASE}status: open\nlog:\n- 2026-11-10 open created codescout:a\n- not an item\n"
        )))
        .unwrap_err();
        assert_eq!(
            errs,
            vec![EntryError::BadLog(
                "`log` item 2 does not read as a log item: not an item".into()
            )]
        );
    }
    #[test]
    fn an_entry_without_anchors_has_an_empty_list() {
        let e = parse_entry(&fm(&format!("{BASE}status: open\n"))).unwrap();
        assert!(e.anchors.is_empty());
        let null = parse_entry(&fm(&format!("{BASE}status: open\nanchors:\n"))).unwrap();
        assert!(null.anchors.is_empty());
    }

    #[test]
    fn anchors_are_parsed_in_order_and_kept_out_of_fields() {
        let h = "a".repeat(64);
        let e = parse_entry(&fm(&format!(
            "{BASE}status: open\nanchors:\n- 'src/a.rs#f sha256:{h}'\n- 'scripts/g.sh sha256:{h}'\n"
        )))
        .unwrap();
        assert_eq!(e.anchors.len(), 2);
        assert_eq!(e.anchors[0].target.path(), "src/a.rs");
        assert_eq!(e.anchors[1].target.path(), "scripts/g.sh");
        assert!(!e.fields.contains_key("anchors"));
        assert!(validate_entry(&schema(), &e)
            .iter()
            .all(|p| !matches!(p, EntryProblem::FieldUndeclared(_))));
    }

    #[test]
    fn a_bad_anchor_item_is_numbered_from_one() {
        let errs = parse_entry(&fm(&format!(
            "{BASE}status: open\nanchors:\n- 'src/a.rs sha256:{}'\n- 'nonsense'\n",
            "a".repeat(64)
        )))
        .unwrap_err();
        assert!(
            errs.iter().any(|e| matches!(e, EntryError::BadAnchor(2))),
            "{errs:?}"
        );
    }

    #[test]
    fn an_anchors_value_that_is_not_a_list_of_anchor_texts_is_an_error_that_names_anchors() {
        for (bad, not_a_list) in [
            ("anchors: text\n", true),
            ("anchors: {a: 1}\n", true),
            ("anchors:\n- 7\n", false),
        ] {
            let errs = parse_entry(&fm(&format!("{BASE}status: open\n{bad}"))).unwrap_err();
            assert!(
                errs.iter().any(|e| (if not_a_list {
                    matches!(e, EntryError::AnchorsNotAList)
                } else {
                    matches!(e, EntryError::BadAnchor(1))
                }) && e.to_string().contains("anchors")),
                "{bad:?}: {errs:?}"
            );
        }
    }

    #[test]
    fn a_clean_entry_in_each_class_has_no_problems() {
        let s = schema();
        for tail in [
            "status: open\n",
            "status: waiting\nrevisit_by: 2026-12-01\n",
            "status: fixed\nclosed: 2026-11-11\n",
        ] {
            let e = parse_entry(&fm(&format!("{BASE}{tail}"))).unwrap();
            assert_eq!(validate_entry(&s, &e), vec![], "{tail}");
        }
    }

    fn typed_schema() -> CollectionSchema {
        let y = "title: F\nlifetime: ledger\nentry_kinds: [friction]\nstatuses: {open: open, fixed: terminal}\ninitial_status: open\nfields:\n  severity: {type: enum, values: [low, high]}\n  refs: {type: list}\n  count: {type: scalar}\n";
        parse_schema(&fm(y)).unwrap()
    }

    fn problems(extra: &str) -> Vec<EntryProblem> {
        let e = parse_entry(&fm(&format!("{BASE}status: open\n{extra}"))).unwrap();
        validate_entry(&typed_schema(), &e)
    }

    #[test]
    fn a_single_string_sent_to_a_many_ref_field_says_it_wants_a_list_of_refs() {
        let y = "title: F\nlifetime: ledger\nentry_kinds: [friction]\nstatuses: {open: open, fixed: terminal}\ninitial_status: open\nfields:\n  cases: {type: ref, to: cases, many: true}\n";
        let schema = parse_schema(&fm(y)).unwrap();
        let e = parse_entry(&fm(&format!("{BASE}status: open\ncases: a\n"))).unwrap();
        let probs = validate_entry(&schema, &e);
        assert_eq!(probs.len(), 1, "{probs:?}");
        assert!(
            probs[0].to_string().contains("list of refs to cases"),
            "{}",
            probs[0]
        );
    }

    #[test]
    fn field_types_accept_their_shapes_and_refuse_the_rest() {
        assert_eq!(
            problems("severity: high\nrefs: [a, 2, true]\ncount: 3\n"),
            vec![]
        );
        assert_eq!(problems("count: x\n"), vec![]);
        assert_eq!(problems("count: true\n"), vec![]);
        // enum wants one of its string values
        assert!(
            matches!(problems("severity: [low]\n").as_slice(), [EntryProblem::FieldType { field, expected: FieldType::Enum(_) }] if field == "severity")
        );
        assert!(matches!(
            problems("severity: 1\n").as_slice(),
            [EntryProblem::FieldType { .. }]
        ));
        // list wants an array of scalars
        assert!(matches!(
            problems("refs: a\n").as_slice(),
            [EntryProblem::FieldType {
                expected: FieldType::List,
                ..
            }]
        ));
        assert!(matches!(
            problems("refs: [[a]]\n").as_slice(),
            [EntryProblem::FieldType {
                expected: FieldType::List,
                ..
            }]
        ));
        assert!(matches!(
            problems("refs: [{a: 1}]\n").as_slice(),
            [EntryProblem::FieldType {
                expected: FieldType::List,
                ..
            }]
        ));
        // scalar refuses a list and a map
        assert!(matches!(
            problems("count: [1]\n").as_slice(),
            [EntryProblem::FieldType {
                expected: FieldType::Scalar,
                ..
            }]
        ));
        assert!(matches!(
            problems("count: {a: 1}\n").as_slice(),
            [EntryProblem::FieldType {
                expected: FieldType::Scalar,
                ..
            }]
        ));
    }

    #[test]
    fn a_ref_value_is_a_string_and_a_many_ref_a_list_of_strings() {
        let one = FieldType::Ref {
            to: "c".into(),
            status: None,
            many: false,
        };
        let many = FieldType::Ref {
            to: "c".into(),
            status: None,
            many: true,
        };
        assert!(fits(&one, &serde_json::json!("k")));
        assert!(!fits(&one, &serde_json::json!(3)));
        assert!(!fits(&one, &serde_json::json!(["k"])));
        assert!(fits(&many, &serde_json::json!(["a", "b"])));
        assert!(fits(&many, &serde_json::json!([])));
        assert!(!fits(&many, &serde_json::json!("k")));
        assert!(!fits(&many, &serde_json::json!(["a", 2])));
    }

    #[test]
    fn a_number_fits_only_a_json_number() {
        let n = FieldType::Number;
        for ok in [
            serde_json::json!(12),
            serde_json::json!(-3),
            serde_json::json!(0),
            serde_json::json!(0.5),
        ] {
            assert!(fits(&n, &ok), "{ok}");
        }
        for bad in [
            serde_json::json!("12"),
            serde_json::json!(true),
            serde_json::json!([1]),
        ] {
            assert!(!fits(&n, &bad), "{bad}");
        }
        let y = "title: F\nlifetime: ledger\nentry_kinds: [friction]\nstatuses: {open: open, fixed: terminal}\ninitial_status: open\nfields:\n  n: {type: number}\n  d: {type: date}\n";
        let schema = parse_schema(&fm(y)).unwrap();
        let run = |extra: &str| {
            let e = parse_entry(&fm(&format!("{BASE}status: open\n{extra}"))).unwrap();
            validate_entry(&schema, &e)
        };
        assert_eq!(run("n:\nd:\n"), vec![]);
        assert_eq!(run("n: 12\nd: 2026-11-28\n"), vec![]);
        assert_eq!(
            run("n: '12'\nd: 2026-02-30\n"),
            vec![
                EntryProblem::FieldType {
                    field: "d".into(),
                    expected: FieldType::Date
                },
                EntryProblem::FieldType {
                    field: "n".into(),
                    expected: FieldType::Number
                },
            ]
        );
    }

    #[test]
    fn a_date_fits_only_a_real_calendar_date() {
        let d = FieldType::Date;
        assert!(fits(&d, &serde_json::json!("2026-11-28")));
        for bad in [
            serde_json::json!("2026-02-30"),
            serde_json::json!("2026-11-28T10:00:00Z"),
            serde_json::json!("28.11.2026"),
            serde_json::json!("2026-1-5"),
            serde_json::json!("last week"),
            serde_json::json!(20261128),
            serde_json::json!(""),
        ] {
            assert!(!fits(&d, &bad), "{bad}");
        }
    }

    #[test]
    fn a_null_field_value_is_absent() {
        assert_eq!(problems("severity:\nghost:\n"), vec![]);
    }

    fn mixed_schema() -> CollectionSchema {
        parse_schema(&fm("title: R\nlifetime: ledger\ntypes: [bug, task]\n")).unwrap()
    }

    fn meta(kind: &str, status: &str) -> EntryMeta {
        parse_entry(&fm(&format!(
            "entry_kind: {kind}\ntitle: T\nstatus: {status}\nstatus_since: 2026-11-11\ncreated: 2026-11-10\nclosed: 2026-11-11\n"
        )))
        .unwrap()
    }

    #[test]
    fn validate_entry_reports_a_status_outside_the_kinds_type() {
        let probs = validate_entry(&mixed_schema(), &meta("task", "fixed"));
        assert!(probs
            .iter()
            .any(|p| matches!(p, EntryProblem::StatusNotOfKind { kind, .. } if kind == "task")));
        // The same status is a status of a bug.
        assert_eq!(
            validate_entry(&mixed_schema(), &meta("bug", "fixed")),
            vec![]
        );
    }
}
