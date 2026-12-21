//! The mapping file: the TOML the agent drafts and the user approves, which tells
//! `apply` how to turn the sources into one box collection.
//!
//! Spec: `docs/superpowers/specs/2026-11-15-tracker-migration-design.md`
//! § The mapping file.
//!
//! [`parse_mapping`] reads the text (the CLI reads the file through the read door)
//! and refuses unknown keys on every table. [`mapping_problems`] checks that the
//! mapping settles everything the inventory reported; `apply` refuses while it
//! returns anything. Each message names the item and the key that settles it.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use serde::{Deserialize, Deserializer};

use super::inventory::{Inventory, SourceInventory};
use crate::librarian::identity::key::Key;

/// The values of `sources[].kind`.
const SOURCE_KINDS: [&str; 4] = ["file", "sections", "whole", "files"];

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mapping {
    pub sources: Vec<SourceSpec>,
    pub target: Target,
    #[serde(default)]
    pub schema: Option<toml::Table>,
    #[serde(default)]
    pub hot_view_none: Option<String>,
    #[serde(default)]
    pub readme_body: Option<String>,
    pub entry_kind: EntryKindRule,
    pub status_source: StatusSource,
    #[serde(default)]
    pub status_map: BTreeMap<String, String>,
    #[serde(default)]
    pub status_none: Option<String>,
    #[serde(default)]
    pub columns: BTreeMap<String, String>,
    #[serde(default)]
    pub row_title_column: Option<String>,
    #[serde(default)]
    pub index_table: Option<IndexTableSpec>,
    #[serde(default)]
    pub records_extra: Vec<ExtraRecordSpec>,
    #[serde(default)]
    pub possibles_inside: Vec<PossibleSpec>,
    #[serde(default)]
    pub overrides: BTreeMap<String, Override>,
    #[serde(default)]
    pub sections: Vec<SectionSpec>,
    #[serde(default)]
    pub code_mentions: BTreeMap<String, MentionClass>,
    #[serde(default)]
    pub sidecar: Option<SidecarSpec>,
    #[serde(default)]
    pub shorten: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceSpec {
    pub path: String,
    /// `file`, `sections`, `whole` or `files`.
    pub kind: String,
    /// The heading level of a `sections` source.
    #[serde(default)]
    pub level: Option<usize>,
    /// File names or paths to skip when expanding a `files` source (e.g. `["README.md", "index.md"]`).
    #[serde(default)]
    pub exclude: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    /// The box the collection goes into: `docs/boxes/<box>/`.
    pub r#box: String,
    /// The collection name in the box; `None` is the stem of the first source.
    #[serde(default)]
    pub collection: Option<String>,
    /// `ledger` or `stream`: the `lifetime:` of the collection readme.
    pub lifetime: String,
    /// A stream that has ended: the readme gets `ended: <today>`.
    #[serde(default)]
    pub ended: bool,
    #[serde(default)]
    pub existing: bool,
    /// Default frontmatter field values applied to every migrated entry (overridden by row
    /// `columns` and per-record `overrides.<name>.fields`).
    #[serde(default)]
    pub fields: BTreeMap<String, toml::Value>,
}

/// One kind for every entry (`entry_kind = "finding"`), or a kind per token prefix
/// (`[entry_kind]` with `F = "friction"`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum EntryKindRule {
    One(String),
    ByPrefix(BTreeMap<String, String>),
}

/// A possible record the user names a record.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtraRecordSpec {
    pub source: String,
    /// The heading line.
    pub line: u32,
    /// The token text of the heading (`R-56b`).
    pub token: String,
}

/// A possible record that stays inside its enclosing record.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PossibleSpec {
    pub source: String,
    pub line: u32,
}

/// Where a non-record section goes, keyed by its source and first line.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SectionSpec {
    pub source: String,
    pub start: u32,
    /// `readme` or `drop`.
    pub to: String,
    /// The user confirms that a possible record in this section is not a record.
    #[serde(default)]
    pub confirm: bool,
}

/// `index_table = <line>`, or `index_table = { source = "<path>", start = <line> }`: the
/// section whose index table gives the row of a token that has rows in several tables.
///
/// The bare line names the section that starts there in every source. It settles the tables of
/// one source. When two sources each have a table at that line, it names both, and the planner
/// refuses (plan P-R8: no silent winner); the table form names one of them.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum IndexTableSpec {
    Line(u32),
    At(IndexTableAt),
}

/// The table form of [`IndexTableSpec`].
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IndexTableAt {
    pub source: String,
    /// The first line of the section that holds the table.
    pub start: u32,
}

impl IndexTableSpec {
    /// Does it name the table in the section at `start` of `source`? The bare line names that
    /// line in every source; the table form names one source.
    pub fn names(&self, source: &str, start: u32) -> bool {
        match self {
            IndexTableSpec::Line(line) => *line == start,
            IndexTableSpec::At(at) => at.source == source && at.start == start,
        }
    }
}

/// As the mapping writes it: `3`, or `{ source = "docs/trackers/x.md", start = 3 }`.
impl std::fmt::Display for IndexTableSpec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IndexTableSpec::Line(line) => write!(f, "{line}"),
            IndexTableSpec::At(at) => {
                write!(f, "{{ source = \"{}\", start = {} }}", at.source, at.start)
            }
        }
    }
}

/// `status_source = "body_label"`, `{ index_column = "<header>" }` or
/// `{ constant = "<status>" }`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatusSource {
    BodyLabel,
    IndexColumn(String),
    Constant(String),
}

/// Values for one record. A date is a TOML date (`2026-08-01`) or a quoted one.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Override {
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default, deserialize_with = "opt_date")]
    pub created: Option<NaiveDate>,
    #[serde(default, deserialize_with = "opt_date")]
    pub closed: Option<NaiveDate>,
    #[serde(default, deserialize_with = "opt_date")]
    pub revisit_by: Option<NaiveDate>,
    #[serde(default)]
    pub slug: Option<String>,
    /// Per-record frontmatter field values (win over `target.fields` and row `columns`).
    #[serde(default)]
    pub fields: BTreeMap<String, toml::Value>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MentionClass {
    Reader,
    Comment,
    Fixture,
}

/// `sidecar = "retire"` or `sidecar = { keep = "<reason>" }`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SidecarSpec {
    Retire,
    Keep(String),
}

/// A TOML date, or a string in `YYYY-MM-DD` form.
fn opt_date<'de, D: Deserializer<'de>>(d: D) -> Result<Option<NaiveDate>, D::Error> {
    use serde::de::Error;
    let text = match toml::Value::deserialize(d)? {
        toml::Value::String(s) => s,
        toml::Value::Datetime(dt) if dt.time.is_none() && dt.offset.is_none() => dt.to_string(),
        other => other.to_string(),
    };
    NaiveDate::parse_from_str(&text, "%Y-%m-%d")
        .map(Some)
        .map_err(|_| D::Error::custom(format!("\"{text}\" is not a date (YYYY-MM-DD)")))
}

/// Read a mapping from its TOML text. A `[target]` key of the old layout is refused with the
/// keys that take its place; any other TOML or shape error is one message; the value checks
/// (source kinds, levels, the target, section targets) all come back together.
pub fn parse_mapping(text: &str) -> Result<Mapping, Vec<String>> {
    if let Some(old) = old_target_keys(text) {
        return Err(old);
    }
    let m: Mapping =
        toml::from_str(text).map_err(|e| vec![format!("the mapping file has an error: {e}")])?;
    let mut problems = Vec::new();
    if m.sources.is_empty() {
        problems.push("sources is empty".to_string());
    }
    for s in &m.sources {
        if !SOURCE_KINDS.contains(&s.kind.as_str()) {
            problems.push(format!(
                "source {} has kind \"{}\". Use file, sections, whole or files.",
                s.path, s.kind
            ));
        } else if s.kind == "sections" && s.level.is_none() {
            problems.push(format!(
                "source {} has kind \"sections\" but no level",
                s.path
            ));
        } else if s.kind != "sections" && s.level.is_some() {
            problems.push(format!(
                "source {} has a level, but only kind \"sections\" takes one",
                s.path
            ));
        }
        if !s.exclude.is_empty() && s.kind != "files" {
            problems.push(format!(
                "source {} has exclude, but only kind \"files\" takes it",
                s.path
            ));
        }
    }
    target_problems(&m, &mut problems);
    for s in &m.sections {
        if s.to != "readme" && s.to != "drop" {
            problems.push(format!(
                "the sections entry at line {} of {} has to = \"{}\". Use readme or drop.",
                s.start, s.source, s.to
            ));
        }
    }
    if problems.is_empty() {
        Ok(m)
    } else {
        Err(problems)
    }
}

/// The rule a plain name follows, as the refusals of a box or collection name state it.
const PLAIN_NAME_RULE: &str =
    "Use lowercase letters and digits, with one hyphen between runs, and not 16 hex digits.";

/// The value checks of `[target]`, and the schema keys that `[target]` sets.
fn target_problems(m: &Mapping, problems: &mut Vec<String>) {
    let t = &m.target;
    // With no source there is no stem to name the collection: `sources is empty` says so already.
    let stemless = m.sources.is_empty() && t.collection.is_none();
    if let (Err(found), false) = (target_names(m, &m.old_key()), stemless) {
        problems.extend(found);
    }
    match t.lifetime.as_str() {
        "ledger" if t.ended => problems.push(
            "target.ended is true, and target.lifetime is ledger: only a stream ends. Set \
             target.lifetime = \"stream\", or remove target.ended."
                .to_string(),
        ),
        "ledger" | "stream" => {}
        other => problems.push(format!(
            "target.lifetime \"{other}\" is not a lifetime a migration targets; use ledger or stream"
        )),
    }
    if t.ended && t.existing {
        problems.push(
            "target.ended is true, and target.existing is true: apply does not write the readme \
             of an existing collection. End it with codescout box <box>/<collection> end."
                .to_string(),
        );
    }
    for (key, set_by) in [("lifetime", "target.lifetime"), ("ended", "target.ended")] {
        if m.schema.as_ref().is_some_and(|s| s.contains_key(key)) {
            problems.push(format!(
                "schema.{key} is set by {set_by}. Remove it from schema."
            ));
        }
    }
}

/// The box and the collection of the target as plain names: `target.box`, and `target.collection`
/// or else `old_key`, the stem of the first source. They become folder names, so a path or a
/// non-key would write outside `docs/boxes/<box>/<collection>`: each one that is no plain name is
/// one problem line. `parse_mapping` and `plan::target_address` both read the names here.
pub(crate) fn target_names(m: &Mapping, old_key: &str) -> Result<(Key, Key), Vec<String>> {
    let t = &m.target;
    let mut problems = Vec::new();
    let box_key = Key::parse(&t.r#box).map_err(|_| {
        problems.push(format!(
            "target.box \"{}\" is not a plain name. {PLAIN_NAME_RULE}",
            t.r#box
        ))
    });
    let collection = match &t.collection {
        Some(name) => Key::parse(name).map_err(|_| {
            problems.push(format!(
                "target.collection \"{name}\" is not a plain name. {PLAIN_NAME_RULE}"
            ))
        }),
        None => Key::parse(old_key).map_err(|_| {
            let first = m
                .sources
                .first()
                .map_or("the first source", |s| s.path.as_str());
            problems.push(format!(
                "the collection takes the stem of {first}, \"{old_key}\", which is not a plain \
                 name. Set target.collection."
            ))
        }),
    };
    match (box_key, collection) {
        (Ok(b), Ok(c)) => Ok((b, c)),
        _ => Err(problems),
    }
}

/// The refusals of the `[target]` keys of the old layout, each with the keys that take its
/// place; `None` when the text has none of them (or does not parse, which `toml::from_str`
/// then reports).
fn old_target_keys(text: &str) -> Option<Vec<String>> {
    const OLD: [(&str, &str); 3] = [
        (
            "lifecycle",
            "target.lifecycle is not a key of the mapping: set target.box (the box under \
             docs/boxes/) and target.lifetime (ledger or stream); target.collection names the \
             collection when it is not the stem of the first source.",
        ),
        (
            "key",
            "target.key is not a key of the mapping: set target.collection (the collection name \
             in the box).",
        ),
        (
            "archived",
            "target.archived is not a key of the mapping: set target.ended = true (a stream that \
             has ended).",
        ),
    ];
    let table: toml::Table = toml::from_str(text).ok()?;
    let target = table.get("target")?.as_table()?;
    let found: Vec<String> = OLD
        .iter()
        .filter(|(key, _)| target.contains_key(*key))
        .map(|(_, line)| (*line).to_string())
        .collect();
    (!found.is_empty()).then_some(found)
}

/// The lowercase stem of the last component of `path` (`docs/trackers/x.md` gives `x`, the folder
/// `docs/trackers/ic` gives `ic`): the old key of a source, and the collection name a mapping
/// with no `target.collection` takes from its first source.
pub fn source_stem(path: &str) -> String {
    let name = path
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("");
    let stem = if name.to_ascii_lowercase().ends_with(".md") {
        &name[..name.len() - 3]
    } else {
        name
    };
    stem.to_ascii_lowercase()
}

impl Mapping {
    /// The key the sources had: the stem of the first source.
    pub fn old_key(&self) -> String {
        self.sources
            .first()
            .map(|s| source_stem(&s.path))
            .unwrap_or_default()
    }
}

/// What the mapping leaves unsettled for this inventory. Empty means `apply` may plan.
///
/// The inventory is the split **without** `records_extra`, so a section that starts
/// at a `records_extra` heading needs no `sections` entry (it becomes a record).
/// "Inside a record" is decided by the possible's line against the records' line
/// ranges, because `Possible.enclosing` is `None` both in a section and in a record
/// with no token.
pub fn mapping_problems(m: &Mapping, inv: &Inventory) -> Vec<String> {
    let mut out = Vec::new();

    for src in &inv.sources {
        if kind_of(m, &src.path).is_none() {
            out.push(format!("inventory source {} is not in sources", src.path));
        }
    }

    match (&m.schema, m.target.existing) {
        (Some(_), true) => out.push("schema must be absent when target.existing is true".into()),
        (None, false) => out.push("schema must be present when target.existing is false".into()),
        _ => {}
    }
    if !m.target.existing && m.hot_view_none.is_none() {
        for key in ["hot_cap", "stale_after"] {
            if !m.schema.as_ref().is_some_and(|s| s.contains_key(key)) {
                out.push(format!("schema has no {key} and hot_view_none is not set"));
            }
        }
    }

    // A constant status source gives every record the same status: raw values are
    // not read, so they need no mapping.
    let reads_status = !matches!(m.status_source, StatusSource::Constant(_));
    if reads_status {
        let mut values: BTreeMap<&str, usize> = BTreeMap::new();
        for src in &inv.sources {
            for (value, n) in &src.status_values {
                *values.entry(value.as_str()).or_default() += n;
            }
        }
        for (value, n) in values {
            if !m.status_map.contains_key(value) {
                out.push(format!(
                    "status value \"{value}\" ({}) is not in status_map",
                    records(n)
                ));
            }
        }
    }

    if let EntryKindRule::ByPrefix(kinds) = &m.entry_kind {
        let mut prefixes: BTreeMap<&str, usize> = BTreeMap::new();
        let mut tokenless: Vec<(&str, usize)> = Vec::new();
        for src in &inv.sources {
            let extra = m
                .records_extra
                .iter()
                .filter(|e| e.source == src.path)
                .map(|e| e.token.as_str());
            let tokens = src
                .records
                .iter()
                .filter_map(|r| r.token.as_deref())
                .chain(src.row_only.iter().map(String::as_str))
                .chain(extra);
            for token in tokens {
                let prefix = token.split('-').next().unwrap_or(token);
                *prefixes.entry(prefix).or_default() += 1;
            }
            let none = src.records.iter().filter(|r| r.token.is_none()).count();
            if none > 0 {
                tokenless.push((src.path.as_str(), none));
            }
        }
        for (prefix, n) in prefixes {
            if !kinds.contains_key(prefix) {
                out.push(format!(
                    "token prefix \"{prefix}\" ({}) is not in entry_kind",
                    records(n)
                ));
            }
        }
        for (path, n) in tokenless {
            out.push(format!(
                "entry_kind by prefix cannot class the {} with no token in {path}",
                records(n)
            ));
        }
    }

    // The table form of index_table names one source and one section: both must be there.
    if let Some(spec @ IndexTableSpec::At(at)) = &m.index_table {
        match inv.sources.iter().find(|s| s.path == at.source) {
            None => out.push(format!(
                "index_table names {}, which is not an inventory source",
                at.source
            )),
            Some(src) => {
                if !src
                    .tables
                    .iter()
                    .any(|t| spec.names(&src.path, t.section_start))
                {
                    out.push(format!(
                        "index_table {spec} is not the first line of a section with an index table in {}",
                        src.path
                    ));
                }
            }
        }
    }

    for src in &inv.sources {
        source_problems(m, src, reads_status, &mut out);
    }

    for e in &m.records_extra {
        if !inv.sources.iter().any(|s| s.path == e.source) {
            out.push(format!(
                "records_extra names {}, which is not an inventory source",
                e.source
            ));
        }
    }

    let mut code_files: Vec<&str> = inv.mentions.code.iter().map(|h| h.file.as_str()).collect();
    code_files.sort_unstable();
    code_files.dedup();
    for file in code_files {
        if !m.code_mentions.contains_key(file) {
            out.push(format!("code mention {file} has no class in code_mentions"));
        }
    }

    if let (Some(sidecar), None) = (&inv.sidecar, &m.sidecar) {
        out.push(format!("sidecar {} has no sidecar entry", sidecar.path));
    }
    out
}

/// The problems of one source: status gaps, index rows, `records_extra` entries,
/// possible records and sections.
fn source_problems(m: &Mapping, src: &SourceInventory, reads_status: bool, out: &mut Vec<String>) {
    let path = src.path.as_str();
    // A record with `overrides.<name>.status` has its status (`status_of` in plan.rs reads the override
    // first), so only the others need `status_none`.
    let unset: Vec<&str> = src
        .no_status
        .iter()
        .map(String::as_str)
        .filter(|name| !m.overrides.get(*name).is_some_and(|o| o.status.is_some()))
        .collect();
    if reads_status && !unset.is_empty() && m.status_none.is_none() {
        out.push(format!(
            "records with no status in {path} need status_none, or overrides.<name>.status for each: {}",
            unset.join(", ")
        ));
    }

    if !src.row_only.is_empty() {
        match &m.row_title_column {
            None => out.push(format!(
                "index rows with no record heading in {path} need row_title_column: {}",
                src.row_only.join(", ")
            )),
            Some(column) => {
                let wanted = column.trim().to_lowercase();
                if !src.tables.iter().any(|t| t.header.contains(&wanted)) {
                    out.push(format!(
                        "row_title_column \"{column}\" is not a header of an index table in {path}"
                    ));
                }
            }
        }
    }

    if !src.duplicate_rows.is_empty() {
        let need = || {
            format!(
                "tokens with rows in two index tables of {path} need index_table: {}",
                src.duplicate_rows.join(", ")
            )
        };
        match &m.index_table {
            None => out.push(need()),
            // The table form names one source; `mapping_problems` checks the table it names.
            Some(IndexTableSpec::At(at)) if at.source != path => out.push(need()),
            Some(IndexTableSpec::At(_)) => {}
            Some(spec @ IndexTableSpec::Line(_)) => {
                if !src.tables.iter().any(|t| spec.names(path, t.section_start)) {
                    out.push(format!(
                        "index_table {spec} is not the first line of a section with an index table in {path}"
                    ));
                }
            }
        }
    }

    // The splitter ignores an `extra` it cannot use, so this is the only guard.
    let whole = kind_of(m, path) == Some("whole");
    let extras: Vec<&ExtraRecordSpec> = m
        .records_extra
        .iter()
        .filter(|e| e.source == path)
        .collect();
    for e in &extras {
        let line = e.line;
        if whole {
            out.push(format!(
                "records_extra line {line} of {path} has no effect: a whole source has one record"
            ));
        } else if src.records.iter().any(|r| r.heading_line == line) {
            out.push(format!(
                "records_extra line {line} of {path} is already a record heading"
            ));
        } else if src.repeats.iter().any(|r| r.nested && r.other_line == line) {
            out.push(format!(
                "records_extra line {line} of {path} repeats the token of the record that holds it"
            ));
        } else {
            match src.possibles.iter().find(|p| p.line == line) {
                None => out.push(format!(
                    "records_extra line {line} of {path} is not a heading that starts with a token"
                )),
                Some(p) if p.token != e.token => out.push(format!(
                    "records_extra token \"{}\" differs from the heading token \"{}\" at line {line} of {path}",
                    e.token, p.token
                )),
                Some(_) => {}
            }
        }
    }
    let in_extra = |line: u32| extras.iter().any(|e| e.line == line);
    let section_spec = |start: u32| {
        m.sections
            .iter()
            .find(|s| s.source == path && s.start == start)
    };

    for p in &src.possibles {
        let (line, token) = (p.line, p.token.as_str());
        let kept_inside = m
            .possibles_inside
            .iter()
            .any(|s| s.source == path && s.line == line);
        if in_extra(line) && kept_inside {
            out.push(format!(
                "possible record {token} at line {line} of {path} is in records_extra and in possibles_inside. Keep one."
            ));
            continue;
        }
        let enclosing = src
            .records
            .iter()
            .find(|r| (r.first..=r.last).contains(&line));
        match enclosing {
            // records_extra has no effect on a whole source (it is refused above), so
            // only possibles_inside settles a possible inside a whole record.
            Some(_) if whole => {
                if !kept_inside {
                    out.push(format!(
                        "possible record {token} at line {line} of {path} is inside the whole record of {path}. Add it to possibles_inside."
                    ));
                }
            }
            Some(r) => {
                if !in_extra(line) && !kept_inside {
                    let name = match &r.token {
                        Some(t) => format!("record {t}"),
                        None => format!("the record at line {}", r.heading_line),
                    };
                    out.push(format!(
                        "possible record {token} at line {line} of {path} is inside {name}. Add it to records_extra or possibles_inside."
                    ));
                }
            }
            None => {
                let confirmed = src
                    .sections
                    .iter()
                    .find(|s| (s.start..=s.last).contains(&line))
                    .and_then(|s| section_spec(s.start))
                    .is_some_and(|spec| spec.confirm);
                if !in_extra(line) && !confirmed {
                    out.push(format!(
                        "possible record {token} at line {line} of {path} is in a section. Add it to records_extra, or to sections with confirm = true."
                    ));
                }
            }
        }
    }

    for s in &src.sections {
        if !in_extra(s.start) && section_spec(s.start).is_none() {
            out.push(missing_section_message(path, s.start, &s.first_line));
        }
    }
}

/// The problem text for a section that has no `sections` entry. [`mapping_problems`] and the
/// planner use the same words.
pub(crate) fn missing_section_message(path: &str, start: u32, first_line: &str) -> String {
    format!("section at line {start} of {path} (\"{first_line}\") has no sections entry")
}

/// The kind of an inventory source: its own `sources` entry, or `whole` for a file
/// directly inside a `files` folder. `None` when no entry names it.
fn kind_of<'a>(m: &'a Mapping, path: &str) -> Option<&'a str> {
    m.sources.iter().find_map(|s| {
        if s.path == path {
            return Some(s.kind.as_str());
        }
        let folder = s.path.trim_end_matches('/');
        let in_folder = path
            .strip_prefix(folder)
            .and_then(|rest| rest.strip_prefix('/'))
            .is_some_and(|name| !name.is_empty() && !name.contains('/'));
        (s.kind == "files" && in_folder).then_some("whole")
    })
}

/// "1 record" or "N records".
fn records(n: usize) -> String {
    if n == 1 {
        "1 record".to_string()
    } else {
        format!("{n} records")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::tracker_migration::inventory::{
        CodeHit, Mentions, RecordRow, SectionRow, SidecarInfo, SourceInventory, TableRow,
    };
    use crate::librarian::tracker_migration::records::{Possible, Repeat};

    const X: &str = "docs/trackers/x.md";

    /// A mapping that settles everything [`base_inventory`] reports.
    const BASE: &str = r#"
readme_body = "Findings of x."
entry_kind = "finding"
status_source = "body_label"
sidecar = "retire"

[[sources]]
path = "docs/trackers/x.md"
kind = "file"

[target]
box = "quality"
lifetime = "ledger"

[schema]
hot_cap = 10
stale_after = 30

[status_map]
open = "open"
mitigated = "fixed"

[[records_extra]]
source = "docs/trackers/x.md"
line = 41
token = "R-56b"

[[possibles_inside]]
source = "docs/trackers/x.md"
line = 20

[[sections]]
source = "docs/trackers/x.md"
start = 3
to = "readme"

[[sections]]
source = "docs/trackers/x.md"
start = 31
to = "drop"

[[sections]]
source = "docs/trackers/x.md"
start = 51
to = "drop"
confirm = true

[code_mentions]
"scripts/x.json" = "fixture"
"#;

    fn record(token: Option<&str>, heading: u32, last: u32, status: Option<&str>) -> RecordRow {
        RecordRow {
            token: token.map(String::from),
            heading_line: heading,
            level: 2,
            title: "T".into(),
            first: heading,
            last,
            raw_status: status.map(String::from),
            status_origin: status.map(|_| "body".to_string()),
            stated_dates: vec![],
        }
    }

    fn section(start: u32, last: u32, first_line: &str) -> SectionRow {
        SectionRow {
            start,
            last,
            first_line: first_line.into(),
        }
    }

    fn possible(line: u32, token: &str, enclosing: Option<&str>) -> Possible {
        Possible {
            line,
            token: token.into(),
            enclosing: enclosing.map(String::from),
        }
    }

    /// Records F-1 (5..14) and F-2 (15..30); sections at 3, 31, 41, 51; possibles
    /// F-2a inside F-2 (line 20), R-56b (41) and T-9 (51) each starting a section.
    fn source_x() -> SourceInventory {
        SourceInventory {
            path: X.into(),
            line_count: 60,
            records: vec![
                record(Some("F-1"), 5, 14, Some("open")),
                record(Some("F-2"), 15, 30, Some("mitigated")),
            ],
            sections: vec![
                section(3, 4, "# X"),
                section(31, 40, "## Template"),
                section(41, 50, "## R-56b — Hit: x"),
                section(51, 60, "## T-9 — not a record"),
            ],
            possibles: vec![
                possible(20, "F-2a", Some("F-2")),
                possible(41, "R-56b", None),
                possible(51, "T-9", None),
            ],
            repeats: vec![],
            tables: vec![TableRow {
                section_start: 3,
                header: vec!["id".into(), "status".into(), "title".into()],
                rows: 2,
            }],
            status_values: BTreeMap::from([("mitigated".to_string(), 32), ("open".to_string(), 3)]),
            no_status: vec![],
            row_only: vec![],
            no_row: vec![],
            duplicate_rows: vec![],
            disagreements: vec![],
            dropped_frontmatter: vec![],
        }
    }

    fn base_inventory() -> Inventory {
        Inventory {
            sources: vec![source_x()],
            mentions: Mentions {
                citations: vec![],
                paths: vec![],
                ids: vec![],
                code: vec![CodeHit {
                    file: "scripts/x.json".into(),
                    line: 3,
                    origin: "grep".into(),
                }],
            },
            sidecar: Some(SidecarInfo {
                path: "docs/augmentations/docs-trackers-x.yaml".into(),
                prompt: Some("Track x.".into()),
            }),
        }
    }

    fn base_mapping() -> Mapping {
        parse_mapping(BASE).expect("BASE parses")
    }

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn parse_err(text: &str) -> Vec<String> {
        parse_mapping(text).expect_err("the mapping is refused")
    }

    // ── parse ──────────────────────────────────────────────────────────────

    /// Every key once. Breaks on a renamed field, a lost `default`, the enum forms
    /// (`rename_all`, untagged `entry_kind`) and either date form.
    #[test]
    fn a_full_mapping_parses() {
        let text = r#"
hot_view_none = "a finished stream"
readme_body = "Body."
status_none = "open"
row_title_column = "Title"
index_table = 7
status_source = { index_column = "Status" }
sidecar = { keep = "a hook reads it" }

[[sources]]
path = "docs/trackers/x.md"
kind = "file"

[[sources]]
path = "docs/trackers/x-archive.md"
kind = "sections"
level = 2

[[sources]]
path = "docs/trackers/ic"
kind = "files"

[target]
box = "quality"
collection = "x"
lifetime = "stream"
ended = true

[entry_kind]
F = "friction"
W = "win"

[status_map]
open = "open"

[columns]
title = "title_alias"
opened = "created"

[[records_extra]]
source = "docs/trackers/x.md"
line = 41
token = "R-56b"

[[possibles_inside]]
source = "docs/trackers/x.md"
line = 20

[overrides.F-1]
status = "fixed"
created = 2026-08-01
closed = "2026-09-01"
revisit_by = 2026-12-01
slug = "first"

[[sections]]
source = "docs/trackers/x.md"
start = 31
to = "drop"
confirm = true

[code_mentions]
"scripts/a.json" = "reader"
"scripts/b.rs" = "comment"
"tests/c.yaml" = "fixture"

[shorten]
F-2 = "A short body."
"#;
        let expected = Mapping {
            sources: vec![
                SourceSpec {
                    path: X.into(),
                    kind: "file".into(),
                    level: None,
                    exclude: Vec::new(),
                },
                SourceSpec {
                    path: "docs/trackers/x-archive.md".into(),
                    kind: "sections".into(),
                    level: Some(2),
                    exclude: Vec::new(),
                },
                SourceSpec {
                    path: "docs/trackers/ic".into(),
                    kind: "files".into(),
                    level: None,
                    exclude: Vec::new(),
                },
            ],
            target: Target {
                r#box: "quality".into(),
                collection: Some("x".into()),
                lifetime: "stream".into(),
                ended: true,
                existing: false,
                fields: BTreeMap::new(),
            },
            schema: None,
            hot_view_none: Some("a finished stream".into()),
            readme_body: Some("Body.".into()),
            entry_kind: EntryKindRule::ByPrefix(BTreeMap::from([
                ("F".to_string(), "friction".to_string()),
                ("W".to_string(), "win".to_string()),
            ])),
            status_source: StatusSource::IndexColumn("Status".into()),
            status_map: BTreeMap::from([("open".to_string(), "open".to_string())]),
            status_none: Some("open".into()),
            columns: BTreeMap::from([
                ("opened".to_string(), "created".to_string()),
                ("title".to_string(), "title_alias".to_string()),
            ]),
            row_title_column: Some("Title".into()),
            index_table: Some(IndexTableSpec::Line(7)),
            records_extra: vec![ExtraRecordSpec {
                source: X.into(),
                line: 41,
                token: "R-56b".into(),
            }],
            possibles_inside: vec![PossibleSpec {
                source: X.into(),
                line: 20,
            }],
            overrides: BTreeMap::from([(
                "F-1".to_string(),
                Override {
                    status: Some("fixed".into()),
                    created: Some(d("2026-08-01")),
                    closed: Some(d("2026-09-01")),
                    revisit_by: Some(d("2026-12-01")),
                    slug: Some("first".into()),
                    fields: BTreeMap::new(),
                },
            )]),
            sections: vec![SectionSpec {
                source: X.into(),
                start: 31,
                to: "drop".into(),
                confirm: true,
            }],
            code_mentions: BTreeMap::from([
                ("scripts/a.json".to_string(), MentionClass::Reader),
                ("scripts/b.rs".to_string(), MentionClass::Comment),
                ("tests/c.yaml".to_string(), MentionClass::Fixture),
            ]),
            sidecar: Some(SidecarSpec::Keep("a hook reads it".into())),
            shorten: BTreeMap::from([("F-2".to_string(), "A short body.".to_string())]),
        };
        assert_eq!(parse_mapping(text), Ok(expected));
    }

    /// The minimal forms: a string `entry_kind`, unit `status_source` and `sidecar`,
    /// and every optional key absent. Breaks when a `#[serde(default)]` is dropped.
    #[test]
    fn the_base_mapping_parses_with_defaults() {
        let m = base_mapping();
        assert_eq!(m.entry_kind, EntryKindRule::One("finding".into()));
        assert_eq!(m.status_source, StatusSource::BodyLabel);
        assert_eq!(m.sidecar, Some(SidecarSpec::Retire));
        assert_eq!(
            m.target,
            Target {
                r#box: "quality".into(),
                collection: None,
                lifetime: "ledger".into(),
                ended: false,
                existing: false,
                fields: BTreeMap::new(),
            }
        );
        assert!(m.overrides.is_empty() && m.shorten.is_empty() && m.columns.is_empty());
        assert_eq!(m.index_table, None);
        assert!(!m.sections[0].confirm);
        let constant = BASE.replace(
            r#"status_source = "body_label""#,
            r#"status_source = { constant = "open" }"#,
        );
        assert_eq!(
            parse_mapping(&constant).unwrap().status_source,
            StatusSource::Constant("open".into())
        );
    }

    /// Breaks when `deny_unknown_fields` is removed from `Mapping`, `Target`,
    /// `SectionSpec` or `Override` (each case is one of them).
    #[test]
    fn an_unknown_key_is_refused() {
        let cases = [
            (
                BASE.replace("readme_body =", "colour = \"red\"\nreadme_body ="),
                "colour",
            ),
            (
                BASE.replace(
                    r#"lifetime = "ledger""#,
                    "lifetime = \"ledger\"\nend = true",
                ),
                "end",
            ),
            (BASE.replace("confirm = true", "confrim = true"), "confrim"),
            (
                format!("{BASE}\n[overrides.F-1]\nstauts = \"fixed\"\n"),
                "stauts",
            ),
            (
                BASE.replace("line = 20", "line = 20\nnote = \"stays\""),
                "note",
            ),
        ];
        for (text, key) in cases {
            let err = parse_err(&text);
            assert_eq!(err.len(), 1, "{err:?}");
            assert!(
                err[0].contains(&format!("unknown field `{key}`")),
                "{key}: {err:?}"
            );
        }
    }

    #[test]
    fn target_and_override_fields_parse_while_unknown_keys_stay_refused() {
        let text = BASE.replace(
            "lifetime = \"ledger\"",
            "lifetime = \"ledger\"\nfields = { severity = \"low\" }",
        ) + "\n[overrides.F-1]\nfields = { severity = \"high\" }\n";
        let m = parse_mapping(&text).expect("target.fields and overrides.*.fields should parse");
        assert_eq!(
            m.target.fields.get("severity"),
            Some(&toml::Value::String("low".into()))
        );
        assert_eq!(
            m.overrides["F-1"].fields.get("severity"),
            Some(&toml::Value::String("high".into()))
        );
        let bad = format!("{BASE}\n[overrides.F-1]\nfieldz = {{ severity = \"med\" }}\n");
        assert!(parse_err(&bad)[0].contains("unknown field `fieldz`"));
    }

    /// Breaks when `opt_date` accepts any string or drops the time check.
    #[test]
    fn a_bad_date_is_refused() {
        let text = format!("{BASE}\n[overrides.F-1]\ncreated = \"Aug 1\"\n");
        let err = parse_err(&text);
        assert!(
            err[0].contains(r#""Aug 1" is not a date (YYYY-MM-DD)"#),
            "{err:?}"
        );
        let text = format!("{BASE}\n[overrides.F-1]\ncreated = 2026-08-01T10:00:00\n");
        let err = parse_err(&text);
        assert!(err[0].contains("is not a date (YYYY-MM-DD)"), "{err:?}");
    }

    /// Breaks when one of the value checks in `parse_mapping` is removed; all
    /// problems come back together.
    #[test]
    fn bad_values_are_refused_together() {
        let text = BASE
            .replace(r#"kind = "file""#, "kind = \"dir\"\n\n[[sources]]\npath = \"docs/trackers/y.md\"\nkind = \"sections\"\n\n[[sources]]\npath = \"docs/trackers/z.md\"\nkind = \"file\"\nlevel = 2")
            .replace(r#"lifetime = "ledger""#, r#"lifetime = "ledgers""#)
            .replace(r#"to = "readme""#, r#"to = "keep""#);
        assert_eq!(
            parse_err(&text),
            vec![
                r#"source docs/trackers/x.md has kind "dir". Use file, sections, whole or files."#
                    .to_string(),
                r#"source docs/trackers/y.md has kind "sections" but no level"#.to_string(),
                r#"source docs/trackers/z.md has a level, but only kind "sections" takes one"#
                    .to_string(),
                r#"target.lifetime "ledgers" is not a lifetime a migration targets; use ledger or stream"#
                    .to_string(),
                r#"the sections entry at line 3 of docs/trackers/x.md has to = "keep". Use readme or drop."#
                    .to_string(),
            ]
        );
        let none = BASE.replace(
            "[[sources]]\npath = \"docs/trackers/x.md\"\nkind = \"file\"\n",
            "",
        );
        let none = format!("sources = []\n{none}");
        assert_eq!(parse_err(&none), vec!["sources is empty".to_string()]);
    }

    /// A mapping of the old layout (`lifecycle`, `key`, `archived` under `[target]`) is refused
    /// with one line per old key, and the line names the keys that take its place. Breaks if an old
    /// key parses, or if a line leaves out `box`, `lifetime`, `collection` or `ended`.
    #[test]
    fn the_old_lifecycle_field_is_refused_with_the_new_fields_named() {
        let old = BASE.replace(
            "box = \"quality\"\nlifetime = \"ledger\"\n",
            "lifecycle = \"ledgers\"\n",
        );
        assert_ne!(old, BASE);
        let err = parse_err(&old);
        assert_eq!(err.len(), 1, "{err:?}");
        for named in [
            "target.lifecycle",
            "target.box",
            "target.lifetime",
            "target.collection",
        ] {
            assert!(err[0].contains(named), "{named}: {err:?}");
        }
        let older = old.replace(
            "lifecycle = \"ledgers\"\n",
            "lifecycle = \"ledgers\"\nkey = \"y\"\narchived = true\n",
        );
        let err = parse_err(&older);
        assert_eq!(err.len(), 3, "{err:?}");
        assert!(
            err[1].contains("target.key") && err[1].contains("target.collection"),
            "{err:?}"
        );
        assert!(
            err[2].contains("target.archived") && err[2].contains("target.ended"),
            "{err:?}"
        );
    }

    /// `target.lifetime` is `ledger` or `stream`, and only a new stream ends. Breaks if another value
    /// parses (the folder name `ledgers`, `temp` or `scratch`), or if `ended` is taken on a ledger or
    /// on an existing collection.
    #[test]
    fn the_lifetime_is_ledger_or_stream_and_only_a_stream_ends() {
        for bad in ["ledgers", "temp", "scratch"] {
            let text = BASE.replace("lifetime = \"ledger\"", &format!("lifetime = \"{bad}\""));
            assert_eq!(
                parse_err(&text),
                vec![format!(
                    "target.lifetime \"{bad}\" is not a lifetime a migration targets; use ledger or stream"
                )]
            );
        }
        let ended_ledger = BASE.replace(
            "lifetime = \"ledger\"",
            "lifetime = \"ledger\"\nended = true",
        );
        assert_eq!(
            parse_err(&ended_ledger),
            vec!["target.ended is true, and target.lifetime is ledger: only a stream ends. Set target.lifetime = \"stream\", or remove target.ended.".to_string()]
        );
        let ended_stream = BASE.replace(
            "lifetime = \"ledger\"",
            "lifetime = \"stream\"\nended = true",
        );
        let m = parse_mapping(&ended_stream).expect("an ended stream parses");
        assert!(m.target.ended);
        let existing = ended_stream.replace("ended = true", "ended = true\nexisting = true");
        assert_eq!(
            parse_err(&existing),
            vec!["target.ended is true, and target.existing is true: apply does not write the readme of an existing collection. End it with codescout box <box>/<collection> end.".to_string()]
        );
    }

    /// `schema.lifetime` and `schema.ended` would be a second place for what `target` says: each is
    /// refused with the target key to set. Breaks if either is taken.
    #[test]
    fn the_schema_does_not_set_the_lifetime_or_ended() {
        let text = BASE.replace(
            "hot_cap = 10",
            "hot_cap = 10\nlifetime = \"stream\"\nended = 2026-11-01",
        );
        assert_eq!(
            parse_err(&text),
            vec![
                "schema.lifetime is set by target.lifetime. Remove it from schema.".to_string(),
                "schema.ended is set by target.ended. Remove it from schema.".to_string(),
            ]
        );
    }

    /// `target.box` and `target.collection` become folder names (`docs/boxes/<box>/<collection>`),
    /// and a collection that `target.collection` does not name takes the stem of the first source:
    /// each must be a plain name. Breaks if one of the three is not checked, or is checked with a
    /// looser rule than `Key::parse`.
    #[test]
    fn the_box_and_the_collection_are_plain_names() {
        let with_collection = |value: &str| {
            BASE.replace(
                "lifetime = \"ledger\"\n",
                &format!("lifetime = \"ledger\"\ncollection = \"{value}\"\n"),
            )
        };
        let rule = "Use lowercase letters and digits, with one hyphen between runs, and not 16 hex digits.";
        for value in ["../../notes", "a/b", "Upper", ""] {
            assert_eq!(
                parse_err(&with_collection(value)),
                vec![format!(
                    "target.collection \"{value}\" is not a plain name. {rule}"
                )],
                "{value}"
            );
            let text = BASE.replace("box = \"quality\"", &format!("box = \"{value}\""));
            assert_eq!(
                parse_err(&text),
                vec![format!(
                    "target.box \"{value}\" is not a plain name. {rule}"
                )],
                "{value}"
            );
        }
        let m = parse_mapping(&with_collection("good-key")).expect("good-key parses");
        assert_eq!(m.target.collection.as_deref(), Some("good-key"));
        let stem = BASE.replace(
            "path = \"docs/trackers/x.md\"",
            "path = \"docs/trackers/X_log.md\"",
        );
        assert_eq!(
            parse_err(&stem),
            vec!["the collection takes the stem of docs/trackers/X_log.md, \"x_log\", which is not a plain name. Set target.collection.".to_string()]
        );
        let named = stem.replace(
            "lifetime = \"ledger\"\n",
            "lifetime = \"ledger\"\ncollection = \"x-log\"\n",
        );
        assert!(parse_mapping(&named).is_ok());
    }

    // ── mapping_problems ──────────────────────────────────────────────────

    /// The baseline every refusal test changes in one place. Breaks when any check
    /// refuses a settled item (the exempt section at 41, the confirmed possible at
    /// 51, the possible at 20 kept inside F-2).
    #[test]
    fn a_complete_mapping_has_no_problems() {
        assert_eq!(
            mapping_problems(&base_mapping(), &base_inventory()),
            Vec::<String>::new()
        );
    }

    /// Breaks when the status_map check is removed or stops summing counts over
    /// sources (32 here = 30 in x.md + 2 in y.md).
    #[test]
    fn a_status_value_missing_from_status_map_is_refused() {
        let mut m = base_mapping();
        m.status_map.remove("mitigated");
        m.sources.push(SourceSpec {
            path: "docs/trackers/y.md".into(),
            kind: "file".into(),
            level: None,
            exclude: Vec::new(),
        });
        let mut inv = base_inventory();
        inv.sources[0].status_values.insert("mitigated".into(), 30);
        let mut y = source_x();
        y.path = "docs/trackers/y.md".into();
        y.records.clear();
        y.sections.clear();
        y.possibles.clear();
        y.tables.clear();
        y.status_values = BTreeMap::from([("mitigated".to_string(), 2)]);
        inv.sources.push(y);
        assert_eq!(
            mapping_problems(&m, &inv),
            vec![r#"status value "mitigated" (32 records) is not in status_map"#.to_string()]
        );
        // One record reads "1 record".
        inv.sources.pop();
        inv.sources[0].status_values.insert("mitigated".into(), 1);
        m.sources.pop();
        assert_eq!(
            mapping_problems(&m, &inv),
            vec![r#"status value "mitigated" (1 record) is not in status_map"#.to_string()]
        );
    }

    /// Breaks when a constant status source still demands status_map or status_none.
    #[test]
    fn a_constant_status_source_needs_no_status_map() {
        let mut m = base_mapping();
        m.status_map.clear();
        m.status_source = StatusSource::Constant("open".into());
        let mut inv = base_inventory();
        inv.sources[0].no_status = vec!["F-3".into()];
        assert_eq!(mapping_problems(&m, &inv), Vec::<String>::new());
    }

    /// Breaks when the no_status check is removed or ignores status_none.
    #[test]
    fn records_with_no_status_need_status_none() {
        let m = base_mapping();
        let mut inv = base_inventory();
        inv.sources[0].no_status = vec!["F-3".into(), "F-4".into()];
        assert_eq!(
            mapping_problems(&m, &inv),
            vec![
                "records with no status in docs/trackers/x.md need status_none, or \
                 overrides.<name>.status for each: F-3, F-4"
                    .to_string()
            ]
        );
        let mut m = m;
        m.status_none = Some("open".into());
        assert_eq!(mapping_problems(&m, &inv), Vec::<String>::new());
    }

    /// Breaks when the no_status check ignores `overrides.<name>.status`: `status_of` gives the override
    /// first, so a record that has one is not left with no status (bug 2026-12-18-trackers-apply-refuses).
    #[test]
    fn an_override_status_satisfies_a_record_with_no_status() {
        let mut m = base_mapping();
        let mut inv = base_inventory();
        inv.sources[0].no_status = vec!["F-3".into(), "F-4".into()];
        // The way a mapping file gives them: an override with a status, and one with only a slug.
        let set = |toml: &str| toml::from_str::<Override>(toml).unwrap();
        m.overrides.insert("F-3".into(), set("status = \"open\""));
        m.overrides.insert("F-4".into(), set("slug = \"x\""));
        assert_eq!(
            mapping_problems(&m, &inv),
            vec![
                "records with no status in docs/trackers/x.md need status_none, or \
                 overrides.<name>.status for each: F-4"
                    .to_string()
            ]
        );
        // Every record has one: no status_none is needed.
        m.overrides.insert("F-4".into(), set("status = \"closed\""));
        assert_eq!(mapping_problems(&m, &inv), Vec::<String>::new());
    }

    /// Breaks when the row_only check is removed, or when row_title_column is not
    /// matched against the table headers (lowercased).
    #[test]
    fn row_only_records_need_row_title_column() {
        let mut m = base_mapping();
        let mut inv = base_inventory();
        inv.sources[0].row_only = vec!["F-7".into()];
        assert_eq!(
            mapping_problems(&m, &inv),
            vec![
                "index rows with no record heading in docs/trackers/x.md need row_title_column: F-7"
                    .to_string()
            ]
        );
        m.row_title_column = Some("Name".into());
        assert_eq!(
            mapping_problems(&m, &inv),
            vec![
                r#"row_title_column "Name" is not a header of an index table in docs/trackers/x.md"#
                    .to_string()
            ]
        );
        m.row_title_column = Some("Title".into());
        assert_eq!(mapping_problems(&m, &inv), Vec::<String>::new());
    }

    /// Breaks when the duplicate_rows check is removed, or index_table is accepted
    /// without naming a table's section.
    #[test]
    fn a_token_in_two_index_tables_needs_index_table() {
        let mut m = base_mapping();
        let mut inv = base_inventory();
        inv.sources[0].duplicate_rows = vec!["F-1".into()];
        inv.sources[0].tables.push(TableRow {
            section_start: 31,
            header: vec!["id".into()],
            rows: 1,
        });
        assert_eq!(
            mapping_problems(&m, &inv),
            vec![
                "tokens with rows in two index tables of docs/trackers/x.md need index_table: F-1"
                    .to_string()
            ]
        );
        m.index_table = Some(IndexTableSpec::Line(41));
        assert_eq!(
            mapping_problems(&m, &inv),
            vec![
                "index_table 41 is not the first line of a section with an index table in docs/trackers/x.md"
                    .to_string()
            ]
        );
        m.index_table = Some(IndexTableSpec::Line(31));
        assert_eq!(mapping_problems(&m, &inv), Vec::<String>::new());
    }

    /// Final review I1: `index_table` is a bare line or a source and a line. Breaks if either
    /// form stops parsing, if an unknown key in the table form is accepted, if the table form
    /// settles the duplicates of a source it does not name, or if it may name a source or a
    /// line that holds no index table.
    #[test]
    fn index_table_takes_a_line_or_a_source_and_a_line() {
        let m = parse_mapping(&format!("index_table = 31\n{BASE}")).unwrap();
        assert_eq!(m.index_table, Some(IndexTableSpec::Line(31)));
        let at = |source: &str, start: u32| {
            IndexTableSpec::At(IndexTableAt {
                source: source.into(),
                start,
            })
        };
        let m = parse_mapping(&format!(
            "index_table = {{ source = \"{X}\", start = 31 }}\n{BASE}"
        ))
        .unwrap();
        assert_eq!(m.index_table, Some(at(X, 31)));
        let text = format!("index_table = {{ source = \"{X}\", start = 31, line = 2 }}\n{BASE}");
        assert_eq!(parse_err(&text).len(), 1);

        let mut m = base_mapping();
        let mut inv = base_inventory();
        inv.sources[0].duplicate_rows = vec!["F-1".into()];
        inv.sources[0].tables.push(TableRow {
            section_start: 31,
            header: vec!["id".into()],
            rows: 1,
        });
        m.index_table = Some(at(X, 31));
        assert_eq!(mapping_problems(&m, &inv), Vec::<String>::new());

        m.index_table = Some(at("docs/trackers/y.md", 31));
        assert_eq!(
            mapping_problems(&m, &inv),
            vec![
                "index_table names docs/trackers/y.md, which is not an inventory source"
                    .to_string(),
                "tokens with rows in two index tables of docs/trackers/x.md need index_table: F-1"
                    .to_string(),
            ]
        );

        m.index_table = Some(at(X, 41));
        assert_eq!(
            mapping_problems(&m, &inv),
            vec![format!(
                "index_table {{ source = \"{X}\", start = 41 }} is not the first line of a section with an index table in {X}"
            )]
        );
    }

    /// Breaks when a possible in a section is settled by a sections entry without
    /// `confirm = true`, or when the check is removed.
    #[test]
    fn a_possible_record_in_a_section_needs_records_extra_or_a_confirmed_section() {
        let mut m = base_mapping();
        m.sections[2].confirm = false;
        let inv = base_inventory();
        let want = vec![
            "possible record T-9 at line 51 of docs/trackers/x.md is in a section. Add it to records_extra, or to sections with confirm = true."
                .to_string(),
        ];
        assert_eq!(mapping_problems(&m, &inv), want);
        // Without any sections entry the section is unsettled too.
        m.sections.remove(2);
        assert_eq!(
            mapping_problems(&m, &inv),
            vec![
                want[0].clone(),
                r###"section at line 51 of docs/trackers/x.md ("## T-9 — not a record") has no sections entry"###
                    .to_string(),
            ]
        );
        // records_extra settles both the possible and its section.
        m.records_extra.push(ExtraRecordSpec {
            source: X.into(),
            line: 51,
            token: "T-9".into(),
        });
        assert_eq!(mapping_problems(&m, &inv), Vec::<String>::new());
    }

    /// Breaks when the possibles_inside check is removed, or when "inside a record"
    /// is read from `Possible.enclosing` instead of the record's lines.
    #[test]
    fn a_possible_record_inside_a_record_needs_records_extra_or_possibles_inside() {
        let mut m = base_mapping();
        m.possibles_inside.clear();
        let inv = base_inventory();
        assert_eq!(
            mapping_problems(&m, &inv),
            vec![
                "possible record F-2a at line 20 of docs/trackers/x.md is inside record F-2. Add it to records_extra or possibles_inside."
                    .to_string()
            ]
        );
        // A sections source: the record has no token and `enclosing` is None.
        let mut m = base_mapping();
        m.possibles_inside.clear();
        m.sources[0].kind = "sections".into();
        m.sources[0].level = Some(2);
        let mut inv = base_inventory();
        inv.sources[0].records[1].token = None;
        inv.sources[0].possibles[0].enclosing = None;
        assert_eq!(
            mapping_problems(&m, &inv),
            vec![
                "possible record F-2a at line 20 of docs/trackers/x.md is inside the record at line 15. Add it to records_extra or possibles_inside."
                    .to_string()
            ]
        );
    }

    /// Breaks when one possible may sit in both lists.
    #[test]
    fn a_possible_in_records_extra_and_possibles_inside_is_refused() {
        let mut m = base_mapping();
        m.records_extra.push(ExtraRecordSpec {
            source: X.into(),
            line: 20,
            token: "F-2a".into(),
        });
        assert_eq!(
            mapping_problems(&m, &base_inventory()),
            vec![
                "possible record F-2a at line 20 of docs/trackers/x.md is in records_extra and in possibles_inside. Keep one."
                    .to_string()
            ]
        );
    }

    /// Breaks when the sections check is removed or keyed by anything but source
    /// and start.
    #[test]
    fn a_non_record_section_needs_a_sections_entry() {
        let mut m = base_mapping();
        m.sections.remove(1);
        let inv = base_inventory();
        assert_eq!(
            mapping_problems(&m, &inv),
            vec![
                r###"section at line 31 of docs/trackers/x.md ("## Template") has no sections entry"###
                    .to_string()
            ]
        );
        // An entry for another source does not settle it.
        m.sections.push(SectionSpec {
            source: "docs/trackers/y.md".into(),
            start: 31,
            to: "drop".into(),
            confirm: false,
        });
        assert_eq!(mapping_problems(&m, &inv).len(), 1);
    }

    /// Breaks when the records_extra checks are removed: the splitter ignores a bad
    /// `extra` silently, so these refusals are the only guard.
    #[test]
    fn records_extra_must_name_a_possible_heading_with_its_token() {
        let inv = base_inventory();
        let extra = |source: &str, line: u32, token: &str| {
            let mut m = base_mapping();
            m.records_extra.push(ExtraRecordSpec {
                source: source.into(),
                line,
                token: token.into(),
            });
            mapping_problems(&m, &inv)
        };
        assert_eq!(
            extra(X, 8, "F-9"),
            vec!["records_extra line 8 of docs/trackers/x.md is not a heading that starts with a token".to_string()]
        );
        assert_eq!(
            extra(X, 15, "F-2"),
            vec![
                "records_extra line 15 of docs/trackers/x.md is already a record heading"
                    .to_string()
            ]
        );
        let mut m = base_mapping();
        m.records_extra[0].token = "R-56".into();
        assert_eq!(
            mapping_problems(&m, &inv),
            vec![r#"records_extra token "R-56" differs from the heading token "R-56b" at line 41 of docs/trackers/x.md"#.to_string()]
        );
        assert_eq!(
            extra("docs/trackers/q.md", 3, "Q-1"),
            vec![
                "records_extra names docs/trackers/q.md, which is not an inventory source"
                    .to_string()
            ]
        );
        // A nested repeat of the enclosing record's token.
        let mut inv2 = base_inventory();
        inv2.sources[0].repeats.push(Repeat {
            token: "F-1".into(),
            first_line: 5,
            other_line: 9,
            nested: true,
        });
        let mut m = base_mapping();
        m.records_extra.push(ExtraRecordSpec {
            source: X.into(),
            line: 9,
            token: "F-1".into(),
        });
        assert_eq!(
            mapping_problems(&m, &inv2),
            vec!["records_extra line 9 of docs/trackers/x.md repeats the token of the record that holds it".to_string()]
        );
    }

    /// A `files` folder makes each file a whole source. Breaks when the folder
    /// prefix is not matched (the source is "not in sources") or when records_extra
    /// on a whole source is accepted (the splitter ignores it).
    #[test]
    fn a_files_source_is_whole_and_takes_no_records_extra() {
        let file = "docs/trackers/ic/ic-1.md";
        let mut m = base_mapping();
        m.sources[0] = SourceSpec {
            path: "docs/trackers/ic".into(),
            kind: "files".into(),
            level: None,
            exclude: Vec::new(),
        };
        for s in &mut m.sections {
            s.source = file.into();
        }
        m.records_extra.clear();
        m.possibles_inside[0].source = file.into();
        m.sections.push(SectionSpec {
            source: file.into(),
            start: 41,
            to: "drop".into(),
            confirm: true,
        });
        let mut inv = base_inventory();
        inv.sources[0].path = file.into();
        assert_eq!(mapping_problems(&m, &inv), Vec::<String>::new());
        m.records_extra.push(ExtraRecordSpec {
            source: file.into(),
            line: 41,
            token: "R-56b".into(),
        });
        assert_eq!(
            mapping_problems(&m, &inv),
            vec!["records_extra line 41 of docs/trackers/ic/ic-1.md has no effect: a whole source has one record".to_string()]
        );
    }

    /// A `files` cluster file, split by the real splitter: its own `## IC-10 — x`
    /// heading needs nothing, and its later `### IC-11 — y` is settled only by
    /// possibles_inside (records_extra has no effect on a whole source). Breaks when
    /// the splitter reports the record's own heading (an IC-10 message appears) or
    /// when the whole-record message names records_extra.
    #[test]
    fn a_files_source_needs_possibles_inside_only_for_its_later_possibles() {
        use crate::librarian::tracker_migration::records::{split_source, SourceKind};
        let path = "docs/trackers/issue-clusters/IC-10.md";
        let text = "---\n\
title: c\n\
---\n\
## IC-10 — x\n\
body\n\
### IC-11 — y\n\
more\n";
        let split = split_source(text, &SourceKind::Whole, &[]);
        let src = SourceInventory {
            path: path.into(),
            line_count: split.line_count,
            records: split
                .records
                .iter()
                .map(|r| RecordRow {
                    token: r.token.clone(),
                    heading_line: r.heading_line,
                    level: r.level,
                    title: r.title.clone(),
                    first: *r.lines.start(),
                    last: *r.lines.end(),
                    raw_status: Some("open".into()),
                    status_origin: Some("body".into()),
                    stated_dates: vec![],
                })
                .collect(),
            sections: split
                .sections
                .iter()
                .map(|s| section(s.start, *s.lines.end(), &s.first_line))
                .collect(),
            possibles: split.possibles.clone(),
            repeats: split.repeats.clone(),
            tables: vec![],
            status_values: BTreeMap::from([("open".to_string(), 1)]),
            no_status: vec![],
            row_only: vec![],
            no_row: vec![],
            duplicate_rows: vec![],
            disagreements: vec![],
            dropped_frontmatter: vec![],
        };
        let inv = Inventory {
            sources: vec![src],
            mentions: Mentions {
                citations: vec![],
                paths: vec![],
                ids: vec![],
                code: vec![],
            },
            sidecar: None,
        };
        let mut m = base_mapping();
        m.sources = vec![SourceSpec {
            path: "docs/trackers/issue-clusters".into(),
            kind: "files".into(),
            level: None,
            exclude: Vec::new(),
        }];
        m.records_extra.clear();
        m.possibles_inside.clear();
        m.sections.clear();
        m.code_mentions.clear();
        m.sidecar = None;
        assert_eq!(
            mapping_problems(&m, &inv),
            vec![
                "possible record IC-11 at line 6 of docs/trackers/issue-clusters/IC-10.md is inside the whole record of docs/trackers/issue-clusters/IC-10.md. Add it to possibles_inside."
                    .to_string()
            ]
        );
        // records_extra does not settle it: it is refused, and the possible stays open.
        m.records_extra.push(ExtraRecordSpec {
            source: path.into(),
            line: 6,
            token: "IC-11".into(),
        });
        assert_eq!(
            mapping_problems(&m, &inv),
            vec![
                "records_extra line 6 of docs/trackers/issue-clusters/IC-10.md has no effect: a whole source has one record"
                    .to_string(),
                "possible record IC-11 at line 6 of docs/trackers/issue-clusters/IC-10.md is inside the whole record of docs/trackers/issue-clusters/IC-10.md. Add it to possibles_inside."
                    .to_string(),
            ]
        );
        m.records_extra.clear();
        m.possibles_inside.push(PossibleSpec {
            source: path.into(),
            line: 6,
        });
        assert_eq!(mapping_problems(&m, &inv), Vec::<String>::new());
    }

    /// Breaks when the inventory is checked against a mapping whose sources do not
    /// include it.
    #[test]
    fn an_inventory_source_missing_from_sources_is_refused() {
        let mut m = base_mapping();
        m.sources[0].path = "docs/trackers/other.md".into();
        let problems = mapping_problems(&m, &base_inventory());
        assert_eq!(
            problems[0],
            "inventory source docs/trackers/x.md is not in sources"
        );
    }

    /// Breaks when the code_mentions check is removed; one message per file.
    #[test]
    fn a_code_mention_needs_a_class() {
        let mut m = base_mapping();
        m.code_mentions.clear();
        let mut inv = base_inventory();
        inv.mentions.code.push(CodeHit {
            file: "scripts/x.json".into(),
            line: 9,
            origin: "code_refs".into(),
        });
        assert_eq!(
            mapping_problems(&m, &inv),
            vec!["code mention scripts/x.json has no class in code_mentions".to_string()]
        );
    }

    /// Breaks when the sidecar check is removed.
    #[test]
    fn a_sidecar_needs_a_sidecar_entry() {
        let mut m = base_mapping();
        m.sidecar = None;
        assert_eq!(
            mapping_problems(&m, &base_inventory()),
            vec![
                "sidecar docs/augmentations/docs-trackers-x.yaml has no sidecar entry".to_string()
            ]
        );
        let mut inv = base_inventory();
        inv.sidecar = None;
        assert_eq!(mapping_problems(&m, &inv), Vec::<String>::new());
    }

    /// Breaks when either direction of the schema/existing rule is removed.
    #[test]
    fn schema_follows_target_existing() {
        let mut m = base_mapping();
        m.target.existing = true;
        assert_eq!(
            mapping_problems(&m, &base_inventory()),
            vec!["schema must be absent when target.existing is true".to_string()]
        );
        m.schema = None;
        assert_eq!(
            mapping_problems(&m, &base_inventory()),
            Vec::<String>::new()
        );
        m.target.existing = false;
        m.hot_view_none = Some("a closed stream".into());
        assert_eq!(
            mapping_problems(&m, &base_inventory()),
            vec!["schema must be present when target.existing is false".to_string()]
        );
    }

    /// M5. Breaks when the check accepts one of the two keys alone, or ignores
    /// hot_view_none.
    #[test]
    fn a_new_collection_needs_hot_cap_and_stale_after_or_hot_view_none() {
        let mut m = base_mapping();
        m.schema.as_mut().unwrap().remove("stale_after");
        assert_eq!(
            mapping_problems(&m, &base_inventory()),
            vec!["schema has no stale_after and hot_view_none is not set".to_string()]
        );
        m.schema.as_mut().unwrap().remove("hot_cap");
        assert_eq!(
            mapping_problems(&m, &base_inventory()),
            vec![
                "schema has no hot_cap and hot_view_none is not set".to_string(),
                "schema has no stale_after and hot_view_none is not set".to_string(),
            ]
        );
        m.hot_view_none = Some("a closed stream".into());
        assert_eq!(
            mapping_problems(&m, &base_inventory()),
            Vec::<String>::new()
        );
    }

    /// Breaks when a by-prefix entry_kind is not checked against the record tokens
    /// (records, records_extra and row-only tokens), or token-less records pass.
    #[test]
    fn entry_kind_by_prefix_must_cover_every_token() {
        let mut m = base_mapping();
        m.entry_kind =
            EntryKindRule::ByPrefix(BTreeMap::from([("F".to_string(), "finding".to_string())]));
        m.status_none = Some("open".into());
        m.row_title_column = Some("title".into());
        let mut inv = base_inventory();
        inv.sources[0].row_only = vec!["W-1".into()];
        assert_eq!(
            mapping_problems(&m, &inv),
            vec![
                r#"token prefix "R" (1 record) is not in entry_kind"#.to_string(),
                r#"token prefix "W" (1 record) is not in entry_kind"#.to_string(),
            ]
        );
        inv.sources[0].records[0].token = None;
        inv.sources[0].row_only.clear();
        m.records_extra.clear();
        m.sections.push(SectionSpec {
            source: X.into(),
            start: 41,
            to: "drop".into(),
            confirm: true,
        });
        assert_eq!(
            mapping_problems(&m, &inv),
            vec![
                "entry_kind by prefix cannot class the 1 record with no token in docs/trackers/x.md"
                    .to_string()
            ]
        );
    }

    #[test]
    fn files_source_accepts_exclude_and_other_kinds_refuse_it() {
        let files_toml = r#"
entry_kind = "note"
status_source = "body_label"
[[sources]]
path = "docs/trackers/clusters"
kind = "files"
exclude = ["README.md", "index.md"]
[target]
box = "quality"
lifetime = "ledger"
"#;
        let m = parse_mapping(files_toml).expect("files source accepts exclude");
        assert_eq!(m.sources[0].exclude, vec!["README.md", "index.md"]);

        let file_toml = files_toml.replace("kind = \"files\"", "kind = \"file\"");
        let errs = parse_mapping(&file_toml).unwrap_err();
        assert!(
            errs.iter()
                .any(|e| e.contains("only kind \"files\" takes it")),
            "{errs:?}"
        );
    }
}
