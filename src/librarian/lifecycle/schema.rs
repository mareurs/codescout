//! The schema a collection declares in its `readme.md` frontmatter.
//!
//! Pure: `parse_schema` reads an already-parsed `Frontmatter` and reports every problem it
//! finds, so an author fixes the whole schema in one pass. The typed `title` comes from the
//! frontmatter's own field; every other schema key lives in `Frontmatter::extra`. A readme that
//! names an entry type (`type`) or several (`types`) takes the type keys from them: see
//! [`super::types`].

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use chrono::NaiveDate;

use super::types::expand_types;
use crate::markdown::frontmatter::Frontmatter;

/// How a collection ages, as its readme says in `lifetime`: a ledger lives on, a stream must end,
/// a scratch box belongs to one session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lifetime {
    Ledger,
    Stream,
    Scratch,
}

impl Lifetime {
    /// The word the readme spells: `ledger`, `stream` or `scratch`.
    pub fn name(self) -> &'static str {
        match self {
            Lifetime::Ledger => "ledger",
            Lifetime::Stream => "stream",
            Lifetime::Scratch => "scratch",
        }
    }

    /// The lifetime a readme word names; `None` for any other word.
    pub fn from_name(s: &str) -> Option<Lifetime> {
        match s {
            "ledger" => Some(Lifetime::Ledger),
            "stream" => Some(Lifetime::Stream),
            "scratch" => Some(Lifetime::Scratch),
            _ => None,
        }
    }

    /// True when a collection of this lifetime must name its exit condition.
    pub fn requires_exit(self) -> bool {
        matches!(self, Lifetime::Stream)
    }
}

/// What a status word means for the lifecycle checks. Exactly four classes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum StatusClass {
    Open,
    Blocked,
    Deferred,
    Terminal,
}

impl StatusClass {
    /// The class named by a schema word, if it is one of the four.
    pub fn parse(s: &str) -> Option<StatusClass> {
        match s {
            "open" => Some(StatusClass::Open),
            "blocked" => Some(StatusClass::Blocked),
            "deferred" => Some(StatusClass::Deferred),
            "terminal" => Some(StatusClass::Terminal),
            _ => None,
        }
    }

    /// The schema word of the class: the inverse of [`StatusClass::parse`].
    pub fn word(self) -> &'static str {
        match self {
            StatusClass::Open => "open",
            StatusClass::Blocked => "blocked",
            StatusClass::Deferred => "deferred",
            StatusClass::Terminal => "terminal",
        }
    }

    /// `blocked` and `deferred` entries must carry a `revisit_by` date or a `revisit_when` event.
    pub fn needs_revisit(self) -> bool {
        matches!(self, StatusClass::Blocked | StatusClass::Deferred)
    }
}

/// How new entries in a collection are keyed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeyStyle {
    /// Date-prefixed filename stem (the default).
    Dated,
    /// A bare name.
    Name,
}

/// What the readme key `commit` says about committing a box's entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CommitMode {
    /// The key is absent: codescout commits nothing for the box.
    #[default]
    Never,
    /// `commit: new-entries`: a write that creates an entry is committed.
    NewEntries,
    /// `commit: batched`: `codescout box flush` commits the box's entries.
    Batched,
}

/// The type of one declared entry field.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldType {
    Scalar,
    Enum(Vec<String>),
    List,
    /// A JSON number.
    Number,
    /// A calendar date, `YYYY-MM-DD`.
    Date,
    /// A key of an entry in another collection: `to` names it, `status`
    /// (when set) limits the target's statuses, `many` makes the value a list.
    Ref {
        to: String,
        status: Option<Vec<String>>,
        many: bool,
    },
}

impl std::fmt::Display for FieldType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FieldType::Scalar => f.write_str("scalar"),
            FieldType::Enum(values) => {
                f.write_str("one of ")?;
                for (i, value) in values.iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{value:?}")?;
                }
                Ok(())
            }
            FieldType::List => f.write_str("list of scalars"),
            FieldType::Number => f.write_str("number"),
            FieldType::Date => f.write_str("date (YYYY-MM-DD)"),
            FieldType::Ref { to, status, many } => {
                if *many {
                    write!(f, "list of refs to {to}")?;
                } else {
                    write!(f, "ref to {to}")?;
                }
                if let Some(s) = status {
                    write!(f, " in {}", s.join(", "))?;
                }
                Ok(())
            }
        }
    }
}

/// The time fields every entry carries, which `rank` may name beside declared fields.
pub const RANK_TIME_FIELDS: [&str; 4] = ["created", "status_since", "revisit_by", "closed"];

/// Virtual KG rank term counting transitive downstream live work items unblocked by an entry.
pub const VIRTUAL_RANK_UNBLOCKS: &str = "unblocks";

/// One `rank` term: a field name, reversed when `descending` (written `-name`): newest, largest, or
/// an enum's declared order backwards.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RankTerm {
    pub name: String,
    pub descending: bool,
}

/// The readme keys `rank`, `sink` and `hints`: how a listing orders and annotates entries.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ranking {
    /// Rank terms, in order of importance.
    pub rank: Vec<RankTerm>,
    /// Declared statuses a listing sorts last.
    pub sink: Vec<String>,
    /// Declared status -> one short phrase.
    pub hints: BTreeMap<String, String>,
}

impl Ranking {
    /// True when the readme sets neither `rank` nor `sink`.
    pub fn is_empty(&self) -> bool {
        self.rank.is_empty() && self.sink.is_empty()
    }
}

/// A collection's parsed schema.
#[derive(Clone, Debug, PartialEq)]
pub struct CollectionSchema {
    pub title: String,
    /// What the readme key `lifetime` says: a ledger lives on, a stream must end.
    pub lifetime: Lifetime,
    /// The day the stream ended (`ended`); `None` while it runs. Only a stream may have one.
    pub ended: Option<NaiveDate>,
    pub entry_kinds: Vec<String>,
    pub statuses: BTreeMap<String, StatusClass>,
    pub initial_status: String,
    pub key_style: KeyStyle,
    pub fields: BTreeMap<String, FieldType>,
    /// The declared fields that carry `required: true`, of every kind together. What one entry must
    /// set is [`CollectionSchema::required_for`] its kind.
    pub required_fields: BTreeSet<String>,
    pub owner: Option<String>,
    pub exit_when: Option<String>,
    pub writer: Option<String>,
    pub review_every_days: Option<u32>,
    /// The most entries the hot view lists, when the collection sets one.
    pub hot_cap: Option<u32>,
    /// The number of days after which an open entry is stale in the hot view: it is stale when MORE
    /// than this many days have passed since its `status_since` (not since `created`). `None`
    /// means no stale flag.
    pub stale_after_days: Option<u32>,
    /// What the readme key `commit` says about committing the box's entries.
    pub commit: CommitMode,
    /// The name of the template the box was made from; `None` when the readme has no `template` key.
    pub template_name: Option<String>,
    /// The version of that template the box was made from; `None` when the readme has no
    /// `template_version` key.
    pub template_version: Option<u32>,
    /// The fewest open entries that share a topic before the root `check` reports the topic as a
    /// box candidate; `None` when the readme sets none.
    pub candidate_min: Option<u32>,
    /// The most bytes the body of one entry may hold, when the collection sets one. `None` means no
    /// cap.
    pub entry_cap: Option<u32>,
    /// The entry kinds that hold anchors. Empty means the default: `decision` only (see
    /// [`CollectionSchema::holds_anchors`]).
    pub anchored_kinds: Vec<String>,
    /// The entry kinds the box lists as its memories. Empty means the default: `memory` only (see
    /// [`CollectionSchema::memories`]).
    pub memory_kinds: Vec<String>,
    /// The entry kinds that may be filed beside a live entry that holds an overlapping anchor: the
    /// add prints the others as `related` and does not refuse. Empty means none (every kind
    /// refuses an overlapping anchor).
    pub shared_anchor_kinds: Vec<String>,
    /// The entry kinds the box judges by their anchors (`check`, the hot view, the open view and
    /// `decisions`). Empty means the default: `decision` only (see [`CollectionSchema::judged`]).
    pub judged_kinds: Vec<String>,
    /// The kind of an `add` that names none, from the readme key `default_kind`; one of `entry_kinds`.
    /// `None` when the key is absent (see [`CollectionSchema::default_kind`]).
    pub default_kind: Option<String>,
    /// What the readme says about the order of a listing: `rank`, `sink` and `hints`.
    pub ranking: Ranking,
    /// The files an entry of a kind must own, keyed by entry kind; empty when the readme has no
    /// `files` key.
    pub files: BTreeMap<String, FileContract>,
    /// The tags an entry of the collection may carry (`entry_tags`). Empty means a tag is free
    /// text; a collection that lists some refuses `add` and `edit --tag` with any other tag.
    pub entry_tags: Vec<String>,
    /// The entry types the readme names (`type` or `types`), in its order; empty for a readme that
    /// declares its type keys itself.
    pub types: Vec<String>,
    /// Entry kind to the status words of the type that holds it; empty when `types` is.
    pub kind_statuses: BTreeMap<String, BTreeSet<String>>,
    /// Entry kind to the initial status of the type that holds it; empty when `types` is.
    pub kind_initial: BTreeMap<String, String>,
    /// Entry kind to the required fields of the type that holds it; empty when `types` is.
    pub kind_required: BTreeMap<String, BTreeSet<String>>,
    /// Natural verb to the status it sets; empty when `types` is.
    pub verbs: BTreeMap<String, String>,
    /// Alias word to the declared status it names (`status_aliases`); empty when the readme has
    /// none. No alias equals a declared status or a natural verb (see
    /// [`CollectionSchema::status_named`]).
    pub status_aliases: BTreeMap<String, String>,
    /// Closed-world relation shapes declared under `relations:`; empty when the readme declares none.
    pub relations: BTreeMap<String, crate::librarian::kg::shapes::RelationShape>,
}

/// The `files` contract of one entry kind: which files an entry folder must hold.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileContract {
    /// The statuses the contract binds; empty means every status.
    pub statuses: Vec<String>,
    /// File names the entry folder must hold (flat names).
    pub required: Vec<String>,
    /// Subset of `required` whose content hash is kept in a hidden file.
    pub hidden: Vec<String>,
    /// File name -> JSON Schema path relative to the collection folder.
    pub schema: BTreeMap<String, String>,
}

impl CollectionSchema {
    /// The declared status `word` names, and whether it was an alias: a declared status names
    /// itself (`false`), an alias names its target (`true`); `None` when it names none. The match
    /// is exact.
    pub fn status_named<'a>(&'a self, word: &'a str) -> Option<(&'a str, bool)> {
        if let Some((declared, _)) = self.statuses.get_key_value(word) {
            return Some((declared.as_str(), false));
        }
        self.status_aliases
            .get(word)
            .map(|target| (target.as_str(), true))
    }

    /// The template the readme names, with the entry types the box holds: what decides which
    /// sections of the template the box inherits. `None` when the readme names no template.
    pub fn template_with_types(&self) -> Option<(&str, &[String])> {
        self.template_name
            .as_deref()
            .map(|name| (name, self.types.as_slice()))
    }

    /// The kind of an entry that names none: the readme's `default_kind` when it sets one, else the
    /// first of `entry_kinds` when the readme names one type, else the only entry kind when there is
    /// one, else `None`.
    pub fn default_kind(&self) -> Option<&str> {
        if let Some(kind) = self.default_kind.as_deref() {
            return Some(kind);
        }
        match (self.types.len(), self.entry_kinds.as_slice()) {
            (1, [first, ..]) => Some(first),
            (_, [only]) => Some(only),
            _ => None,
        }
    }

    /// The statuses of the type that holds `kind`, sorted, when `status` is not one of them; `None`
    /// when it is one, or when no type holds the kind.
    pub fn kind_excludes(&self, kind: &str, status: &str) -> Option<Vec<String>> {
        self.kind_statuses
            .get(kind)
            .filter(|statuses| !statuses.contains(status))
            .map(|statuses| statuses.iter().cloned().collect())
    }

    /// The status a new entry of `kind` takes: that of the type that holds the kind, else
    /// `initial_status`.
    pub fn initial_for(&self, kind: &str) -> &str {
        self.kind_initial.get(kind).unwrap_or(&self.initial_status)
    }

    /// The fields an entry of `kind` must set: those the type that holds the kind requires, else
    /// `required_fields`.
    pub fn required_for(&self, kind: &str) -> &BTreeSet<String> {
        self.kind_required
            .get(kind)
            .unwrap_or(&self.required_fields)
    }

    /// The kinds whose entries may hold anchors: `anchored_kinds` when the readme lists any, else
    /// `decision` alone, which is what every box held before the key existed.
    pub fn anchored(&self) -> Vec<&str> {
        if self.anchored_kinds.is_empty() {
            vec!["decision"]
        } else {
            self.anchored_kinds.iter().map(String::as_str).collect()
        }
    }

    /// The kinds the box judges by their anchors: `decision` alone when the readme sets no
    /// `judged_kinds`, else those of the list that [`CollectionSchema::anchored`] also lists, in the
    /// order of the list (a kind with no anchors cannot be stale).
    pub fn judged(&self) -> Vec<&str> {
        if self.judged_kinds.is_empty() {
            return vec!["decision"];
        }
        let anchored = self.anchored();
        self.judged_kinds
            .iter()
            .map(String::as_str)
            .filter(|k| anchored.contains(k))
            .collect()
    }

    /// The kinds whose entries `supersede` replaces: those the box judges and `decision`, else every
    /// kind it declares when it declares none of them (the `rule` of a constitution).
    pub fn superseded_kinds(&self) -> Vec<&str> {
        let mut kinds = self.judged();
        if !kinds.contains(&"decision") {
            kinds.push("decision");
        }
        kinds.retain(|k| self.entry_kinds.iter().any(|e| e == k));
        if kinds.is_empty() {
            kinds = self.entry_kinds.iter().map(String::as_str).collect();
        }
        kinds
    }

    /// The kinds of `judged_kinds` that `anchored_kinds` does not list: the box cannot judge them.
    pub fn unjudgeable(&self) -> Vec<&str> {
        let anchored = self.anchored();
        self.judged_kinds
            .iter()
            .map(String::as_str)
            .filter(|k| !anchored.contains(k))
            .collect()
    }

    /// The kinds the box lists as its memories: `memory_kinds` when the readme lists any, else
    /// `memory` alone.
    pub fn memories(&self) -> Vec<&str> {
        if self.memory_kinds.is_empty() {
            vec!["memory"]
        } else {
            self.memory_kinds.iter().map(String::as_str).collect()
        }
    }

    /// Whether an entry of `kind` may hold anchors ([`CollectionSchema::anchored`]).
    pub fn holds_anchors(&self, kind: &str) -> bool {
        self.anchored().contains(&kind)
    }

    /// The one line that tells a writer what the readme limits, or `None` when it sets none of
    /// `entry_cap`, `anchored_kinds` and `shared_anchor_kinds`: a box that sets none says nothing
    /// new, so its view does not grow. The kinds and the first status are printed elsewhere.
    pub fn write_contract(&self) -> Option<String> {
        let mut parts = Vec::new();
        if let Some(cap) = self.entry_cap {
            parts.push(format!("entry_cap {cap} B"));
        }
        if !self.anchored_kinds.is_empty() {
            parts.push(format!("anchors on {}", self.anchored_kinds.join(", ")));
        }
        if !self.shared_anchor_kinds.is_empty() {
            parts.push(format!(
                "shares anchors: {}",
                self.shared_anchor_kinds.join(", ")
            ));
        }
        if !self.entry_tags.is_empty() {
            parts.push(format!("tags: {}", self.entry_tags.join(", ")));
        }
        (!parts.is_empty()).then(|| format!("write: {}", parts.join("; ")))
    }
}

/// One problem in a collection schema.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SchemaError {
    #[error("`title` is missing or empty")]
    MissingTitle,
    #[error("required key `{0}` is missing")]
    MissingKey(&'static str),
    #[error("`{key}` is malformed: {detail}")]
    Malformed { key: &'static str, detail: String },
    #[error("status word {word:?} has class {class:?}, which is not one of open, blocked, deferred, terminal")]
    UnknownClass { word: String, class: String },
    #[error("no status word has class `terminal`")]
    NoTerminalStatus,
    #[error("`initial_status` {0:?} is not of class `open`")]
    InitialNotOpen(String),
    #[error("`initial_status` {0:?} is not a declared status")]
    InitialUndeclared(String),
    #[error("`exit_when` is required for a stream")]
    ExitRequired,
    #[error("`exit_when` is not allowed on a ledger")]
    ExitRefused,
    #[error("`exit_when` is not allowed on a scratch box: it ends with its session")]
    ExitRefusedOnScratch,
    #[error("`ended` is allowed only on a stream")]
    EndedOnLedger,
    #[error("field name {name:?} is reserved (a table column or a frontmatter key no write can set); give the field another name")]
    FieldNameReserved { name: String },
    /// A name this build has no type for: a typo, or a type a newer release defines.
    #[error("this codescout ({}) does not know type {name:?}, only {}; update codescout if a newer one defines it, else use one of those", env!("CARGO_PKG_VERSION"), .known.join(", "))]
    UnknownType { name: String, known: Vec<String> },
    #[error("`{key}` belongs to the type, and the readme names {}; delete `{key}`", .types.join(", "))]
    TypeKeyBesideType { key: String, types: Vec<String> },
    #[error("`type` and `types` are both set; keep one of them")]
    TypeAndTypes,
    /// `type` or `types` on a readme whose lifetime is not `ledger`; `lifetime` is its name.
    #[error("`type` or `types` is set on a {lifetime}, and a type belongs to a ledger; delete it, the {lifetime} holds entries of any type")]
    TypeOnNonLedger { lifetime: String },
    /// Two named types define `name` differently; `what` is `kind`, `status`, `field`, `hint` or `verb`.
    #[error("the types {} clash on the {what} {name:?}; take one of them out of `types`", .types.join(", "))]
    TypeConflict {
        what: String,
        name: String,
        types: Vec<String>,
    },
}
/// The keys that [`super::table::EntryRow`] always serialises, in row order. A declared field may
/// not take one of these names (`table_columns_match_the_serialised_row` keeps the list honest).
/// `revisit_by` is the date the revisit falls due: the written one, else the backstop of a
/// `revisit_when` event (`entry::revisit_date`). The row serialises `revisit_when` only when the
/// entry names an event, so the list leaves it out; it is reserved (`entry::RESERVED`), so no
/// declared field takes it either.
pub const TABLE_COLUMNS: &[&str] = &[
    "key",
    "entry_kind",
    "title",
    "status",
    "status_since",
    "class",
    "created",
    "closed",
    "revisit_by",
    "archived",
    "fields",
];

/// Whether `name` is taken: a table column, an `entry::RESERVED` key, or a
/// `frontmatter::RESERVED_KEYS` key. A field declared under such a name could never be set by
/// any write, so the schema is refused instead.
fn is_reserved_field_name(name: &str) -> bool {
    TABLE_COLUMNS.contains(&name)
        || super::entry::RESERVED.contains(&name)
        || crate::markdown::frontmatter::RESERVED_KEYS.contains(&name)
}

/// The frontmatter keys of a collection readme that [`parse_schema`] reads, besides `title`.
/// The readme renderer writes the same names, so a key is spelled once.
pub const KEY_LIFETIME: &str = "lifetime";
/// The readme key that names the entry type of the collection.
pub const KEY_TYPE: &str = "type";
/// The readme key that names the entry types of a collection that holds several.
pub const KEY_TYPES: &str = "types";
pub const KEY_ENDED: &str = "ended";
pub const KEY_ENTRY_KINDS: &str = "entry_kinds";
pub const KEY_STATUSES: &str = "statuses";
pub const KEY_INITIAL_STATUS: &str = "initial_status";
pub const KEY_KEY_STYLE: &str = "key_style";
pub const KEY_FIELDS: &str = "fields";
pub const KEY_OWNER: &str = "owner";
pub const KEY_EXIT_WHEN: &str = "exit_when";
pub const KEY_WRITER: &str = "writer";
pub const KEY_REVIEW_EVERY: &str = "review_every";
/// The readme key that sets the most entries the hot view lists.
// cap-class: NOT_A_CAP — the name of a collection readme key, not a bound; the per-collection cap value is applied by the hot view, which reports how many entries it hid (`hidden`, `hidden_flagged`), so a capped result is never presented as complete
pub const KEY_HOT_CAP: &str = "hot_cap";
pub const KEY_STALE_AFTER: &str = "stale_after";
/// The readme key that asks for entries to be committed; its values are `new-entries` and `batched`.
pub const KEY_COMMIT: &str = "commit";
/// The readme key that names the template a box was made from.
pub const KEY_TEMPLATE: &str = "template";
/// The readme key that records the version of the template the box was made from.
pub const KEY_TEMPLATE_VERSION: &str = "template_version";
/// The readme key that sets how many open entries a topic needs to be reported as a box candidate.
pub const KEY_CANDIDATE_MIN: &str = "candidate_min";
/// The readme key that sets the most bytes the body of one entry may hold.
// cap-class: NOT_A_CAP — the name of a collection readme key, not a bound; the per-collection cap value is applied by the write verbs, which refuse a body past it and say so, so an entry is never cut
pub const KEY_ENTRY_CAP: &str = "entry_cap";
/// The readme key that lists the entry kinds that hold anchors; absent, only `decision` does.
pub const KEY_ANCHORED_KINDS: &str = "anchored_kinds";
/// The readme key that lists the entry kinds the box lists as its memories; absent, only `memory` is.
pub const KEY_MEMORY_KINDS: &str = "memory_kinds";
/// The readme key that lists the entry kinds that may share an anchor with a live entry; absent, none.
pub const KEY_SHARED_ANCHOR_KINDS: &str = "shared_anchor_kinds";
/// The readme key that lists the anchored entry kinds the box judges by their anchors; absent, only
/// `decision` is judged.
pub const KEY_JUDGED_KINDS: &str = "judged_kinds";
/// The readme key that lists the fields a listing ranks by, most important first; a leading `-`
/// reverses the order (newest, largest, or an enum's declared order backwards). An enum, number or date field, or `created`, `status_since`,
/// `revisit_by`, `closed`.
pub const KEY_RANK: &str = "rank";
/// The readme key that lists the statuses a listing sorts last.
pub const KEY_SINK: &str = "sink";
/// The readme key that maps a status to one short phrase a listing prints for it.
pub const KEY_HINTS: &str = "hints";
/// The readme key that maps an entry kind to the files an entry of that kind must own.
pub const KEY_FILES: &str = "files";
/// The readme key that lists the tags an entry may carry; absent, a tag is free text.
pub const KEY_ENTRY_TAGS: &str = "entry_tags";
/// The readme key that maps an alias word to a declared status; absent, no alias.
pub const KEY_STATUS_ALIASES: &str = "status_aliases";
/// The readme key that names the entry kind of an `add` that gives none; absent, a box of several
/// kinds asks for one.
pub const KEY_DEFAULT_KIND: &str = "default_kind";
/// The readme key that maps a relation name to its closed-world [`crate::librarian::kg::shapes::RelationShape`].
pub const KEY_RELATIONS: &str = "relations";

/// The words `codescout box` reads as `show` when one stands in the verb slot. They live here, not
/// in the CLI, so that `status_aliases` can refuse them without the schema depending on the CLI.
pub const READ_WORDS: [&str; 4] = ["read", "get", "view", "cat"];

/// The words `codescout box` reads as the view of a collection, `codescout box <key>`, when one
/// stands in the verb slot alone. Here for the reason [`READ_WORDS`] is.
pub const README_WORDS: [&str; 2] = ["readme", "--readme"];

/// Every schema key, in the order a readme lists them.
pub const SCHEMA_KEYS: [&str; 32] = [
    KEY_LIFETIME,
    KEY_TYPE,
    KEY_TYPES,
    KEY_ENTRY_KINDS,
    KEY_STATUSES,
    KEY_INITIAL_STATUS,
    KEY_KEY_STYLE,
    KEY_FIELDS,
    KEY_OWNER,
    KEY_EXIT_WHEN,
    KEY_ENDED,
    KEY_WRITER,
    KEY_REVIEW_EVERY,
    KEY_HOT_CAP,
    KEY_STALE_AFTER,
    KEY_COMMIT,
    KEY_TEMPLATE,
    KEY_TEMPLATE_VERSION,
    KEY_CANDIDATE_MIN,
    KEY_ENTRY_CAP,
    KEY_ANCHORED_KINDS,
    KEY_MEMORY_KINDS,
    KEY_SHARED_ANCHOR_KINDS,
    KEY_JUDGED_KINDS,
    KEY_RANK,
    KEY_SINK,
    KEY_HINTS,
    KEY_FILES,
    KEY_ENTRY_TAGS,
    KEY_STATUS_ALIASES,
    KEY_DEFAULT_KIND,
    KEY_RELATIONS,
];

fn malformed(key: &'static str, detail: impl Into<String>) -> SchemaError {
    SchemaError::Malformed {
        key,
        detail: detail.into(),
    }
}

/// The value under `key`; a YAML null counts as absent.
pub(super) fn present<'a>(fm: &'a Frontmatter, key: &str) -> Option<&'a Value> {
    fm.extra.get(key).filter(|v| !v.is_null())
}

/// A non-empty string value, or an error pushed and `None`.
pub(super) fn string_of(
    v: &Value,
    key: &'static str,
    errs: &mut Vec<SchemaError>,
) -> Option<String> {
    match v.as_str().map(str::trim) {
        Some(s) if !s.is_empty() => Some(s.to_string()),
        Some(_) => {
            errs.push(malformed(key, "must not be empty"));
            None
        }
        None => {
            errs.push(malformed(key, "must be a string"));
            None
        }
    }
}

fn optional_string(
    fm: &Frontmatter,
    key: &'static str,
    errs: &mut Vec<SchemaError>,
) -> Option<String> {
    present(fm, key).and_then(|v| string_of(v, key, errs))
}

/// A non-empty list of non-empty strings, or an error pushed and `None`.
pub(super) fn string_list(
    v: &Value,
    key: &'static str,
    what: &str,
    errs: &mut Vec<SchemaError>,
) -> Option<Vec<String>> {
    let Some(items) = v.as_array() else {
        errs.push(malformed(key, format!("{what} must be a list of strings")));
        return None;
    };
    let words: Option<Vec<String>> = items
        .iter()
        .map(|i| {
            i.as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
        })
        .collect();
    match words {
        Some(w) if !w.is_empty() => Some(w),
        Some(_) => {
            errs.push(malformed(key, format!("{what} must not be empty")));
            None
        }
        None => {
            errs.push(malformed(
                key,
                format!("{what} must hold non-empty strings only"),
            ));
            None
        }
    }
}

/// The declared statuses: every declared word (even one with an unknown class) and the
/// words whose class is known. `None` when the key is missing or not a mapping.
fn parse_statuses(
    fm: &Frontmatter,
    errs: &mut Vec<SchemaError>,
) -> Option<(Vec<String>, BTreeMap<String, StatusClass>)> {
    let Some(v) = present(fm, KEY_STATUSES) else {
        errs.push(SchemaError::MissingKey(KEY_STATUSES));
        return None;
    };
    let Some(map) = v.as_object() else {
        errs.push(malformed(
            KEY_STATUSES,
            "must be a mapping of word to class",
        ));
        return None;
    };
    let mut declared = Vec::new();
    let mut known = BTreeMap::new();
    for (word, class) in map {
        declared.push(word.clone());
        if !super::log::carryable(word) {
            errs.push(malformed(
                KEY_STATUSES,
                format!(
                    "status word {word:?} cannot be a status: {}",
                    super::log::CARRYABLE_RULE
                ),
            ));
        }
        match class.as_str() {
            Some(c) => match StatusClass::parse(c) {
                Some(sc) => {
                    known.insert(word.clone(), sc);
                }
                None => errs.push(SchemaError::UnknownClass {
                    word: word.clone(),
                    class: c.to_string(),
                }),
            },
            None => errs.push(malformed(
                KEY_STATUSES,
                format!("the class of {word:?} must be a string"),
            )),
        }
    }
    if !known.values().any(|c| *c == StatusClass::Terminal) {
        errs.push(SchemaError::NoTerminalStatus);
    }
    Some((declared, known))
}

/// The declared fields whose spec says `required: true`. `required` is a boolean; a spec of a field
/// that was refused already is not read again.
fn parse_required_fields(
    fm: &Frontmatter,
    declared: &BTreeMap<String, FieldType>,
    errs: &mut Vec<SchemaError>,
) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let Some(map) = present(fm, KEY_FIELDS).and_then(Value::as_object) else {
        return out;
    };
    for (name, spec) in map.iter().filter(|(n, _)| declared.contains_key(*n)) {
        match spec.get("required") {
            None | Some(Value::Null) => {}
            Some(Value::Bool(true)) => {
                out.insert(name.clone());
            }
            Some(Value::Bool(false)) => {}
            Some(_) => errs.push(malformed(
                KEY_FIELDS,
                format!("`required` of {name:?} must be true or false"),
            )),
        }
    }
    out
}

fn parse_fields(fm: &Frontmatter, errs: &mut Vec<SchemaError>) -> BTreeMap<String, FieldType> {
    let mut out = BTreeMap::new();
    let Some(v) = present(fm, KEY_FIELDS) else {
        return out;
    };
    let Some(map) = v.as_object() else {
        errs.push(malformed(
            KEY_FIELDS,
            "must be a mapping of field name to type",
        ));
        return out;
    };
    for (name, spec) in map {
        if is_reserved_field_name(name) {
            errs.push(SchemaError::FieldNameReserved { name: name.clone() });
            continue;
        }
        match spec.get("type").and_then(Value::as_str) {
            Some("scalar") => {
                out.insert(name.clone(), FieldType::Scalar);
            }
            Some("list") => {
                out.insert(name.clone(), FieldType::List);
            }
            Some("number") => {
                out.insert(name.clone(), FieldType::Number);
            }
            Some("date") => {
                out.insert(name.clone(), FieldType::Date);
            }
            Some("enum") => match spec.get("values") {
                None => errs.push(malformed(
                    KEY_FIELDS,
                    format!("enum field {name:?} needs `values`"),
                )),
                Some(vals) => {
                    let what = format!("`values` of {name:?}");
                    if let Some(w) = string_list(vals, KEY_FIELDS, &what, errs) {
                        out.insert(name.clone(), FieldType::Enum(w));
                    }
                }
            },
            Some("ref") => {
                let before = errs.len();
                let to = match spec.get("to").and_then(Value::as_str).map(str::trim) {
                    Some(t) if !t.is_empty() => Some(t.to_string()),
                    _ => {
                        errs.push(malformed(
                            KEY_FIELDS,
                            format!("ref field {name:?} needs `to`, a collection name"),
                        ));
                        None
                    }
                };
                let status = match spec.get("status") {
                    None => None,
                    Some(s) => {
                        let what = format!("`status` of {name:?}");
                        string_list(s, KEY_FIELDS, &what, errs)
                    }
                };
                let many = match spec.get("many") {
                    None => false,
                    Some(m) => m.as_bool().unwrap_or_else(|| {
                        errs.push(malformed(
                            KEY_FIELDS,
                            format!("`many` of {name:?} must be true or false"),
                        ));
                        false
                    }),
                };
                if let (Some(to), true) = (to, errs.len() == before) {
                    out.insert(name.clone(), FieldType::Ref { to, status, many });
                }
            }
            Some(other) => errs.push(malformed(
                KEY_FIELDS,
                format!("field {name:?} has unknown type {other:?} (scalar, enum, list, number, date or ref)"),
            )),
            None => errs.push(malformed(
                KEY_FIELDS,
                format!("field {name:?} needs a `type` (scalar, enum, list, number, date or ref)"),
            )),
        }
    }
    out
}

/// `"<n>d"` with `n` a positive whole number, under `key`.
fn parse_days(fm: &Frontmatter, key: &'static str, errs: &mut Vec<SchemaError>) -> Option<u32> {
    let raw = present(fm, key)?;
    let days = raw
        .as_str()
        .and_then(|s| s.strip_suffix('d'))
        .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|n| n.parse::<u32>().ok())
        .filter(|n| *n > 0);
    if days.is_none() {
        errs.push(malformed(
            key,
            "must be `<n>d` with n a positive whole number, for example `30d`",
        ));
    }
    days
}

/// The `ended` day: absent is `None`; a value that is no `YYYY-MM-DD` date is malformed.
fn parse_ended(fm: &Frontmatter, errs: &mut Vec<SchemaError>) -> Option<NaiveDate> {
    let raw = present(fm, KEY_ENDED)?;
    let date = raw
        .as_str()
        .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
    if date.is_none() {
        errs.push(malformed(KEY_ENDED, "must be a date, `YYYY-MM-DD`"));
    }
    date
}

/// A JSON number that is a whole number from 1 to `u32::MAX`.
fn parse_hot_cap(fm: &Frontmatter, errs: &mut Vec<SchemaError>) -> Option<u32> {
    parse_count(fm, KEY_HOT_CAP, errs)
}

/// The entry kinds a collection lists under the kind-list key `key` (`anchored_kinds`,
/// `memory_kinds`, `shared_anchor_kinds`): absent is empty (each key's default is applied by its reader, see
/// [`CollectionSchema::holds_anchors`] and [`CollectionSchema::memories`]); a value that is not a
/// non-empty list of strings is malformed, and so is a kind that `entry_kinds` does not declare
/// (`declared` is `None` when `entry_kinds` itself is malformed, which is reported on its own).
fn parse_kind_list(
    fm: &Frontmatter,
    key: &'static str,
    declared: Option<&[String]>,
    errs: &mut Vec<SchemaError>,
) -> Vec<String> {
    let Some(v) = present(fm, key) else {
        return Vec::new();
    };
    let Some(kinds) = string_list(v, key, &format!("`{key}`"), errs) else {
        return Vec::new();
    };
    if let Some(declared) = declared {
        let unknown: Vec<&str> = kinds
            .iter()
            .filter(|k| !declared.contains(k))
            .map(String::as_str)
            .collect();
        if !unknown.is_empty() {
            errs.push(malformed(
                key,
                format!(
                    "{} not among the declared entry kinds ({})",
                    unknown.join(", "),
                    declared.join(", ")
                ),
            ));
        }
    }
    kinds
}

/// The kind of a kind-less `add` from the readme key `default_kind`: absent is `None`; a value that is
/// not a string, or a kind that `entry_kinds` does not declare, is malformed (`declared` is `None` when
/// `entry_kinds` itself is malformed, which is reported on its own).
fn parse_default_kind(
    fm: &Frontmatter,
    declared: Option<&[String]>,
    errs: &mut Vec<SchemaError>,
) -> Option<String> {
    let kind = optional_string(fm, KEY_DEFAULT_KIND, errs)?;
    match declared {
        Some(declared) if !declared.contains(&kind) => {
            errs.push(malformed(
                KEY_DEFAULT_KIND,
                format!(
                    "{kind} is not among the declared entry kinds ({})",
                    declared.join(", ")
                ),
            ));
            None
        }
        _ => Some(kind),
    }
}

/// A name an entry folder may own: flat, so no `/`, no `\` (sha256sum escapes such names), no
/// `..` and not empty.
fn flat_name(name: &str) -> bool {
    !name.is_empty() && name != "." && !name.contains(['/', '\\']) && !name.contains("..")
}

/// A path relative to the collection folder: not absolute, no `..` part, not empty.
fn relative_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with(['/', '\\'])
        && !path.split(['/', '\\']).any(|p| p == "..")
}

/// A schema path: a file below the collection's `scripts/` ([`relative_path`]), where `check` reads
/// a schema; any other non-markdown file of the collection folder is a finding of `check`.
fn schema_path(path: &str) -> bool {
    relative_path(path)
        && path
            .strip_prefix("scripts/")
            .is_some_and(|rest| !rest.is_empty() && !rest.ends_with(['/', '\\']))
}

/// A list of file names under `what`; each name must be flat. Pushes an error and returns `None`
/// when the value is no list or a name is not flat.
fn file_names(v: &Value, what: &str, errs: &mut Vec<SchemaError>) -> Option<Vec<String>> {
    let Some(items) = v.as_array() else {
        errs.push(malformed(
            KEY_FILES,
            format!("{what} must be a list of file names"),
        ));
        return None;
    };
    let mut out = Vec::new();
    let mut ok = true;
    for item in items {
        match item.as_str().map(str::trim) {
            Some(n) if flat_name(n) => out.push(n.to_string()),
            _ => {
                ok = false;
                errs.push(malformed(
                    KEY_FILES,
                    format!(
                        "{what} holds {item}, which is not a file name (flat: not empty, no `/`, no `\\`, no `..`)"
                    ),
                ));
            }
        }
    }
    ok.then_some(out)
}

/// The `files` contract: a map from a declared entry kind to the files an entry of that kind owns.
/// Absent is empty. `declared_kinds` and `declared_statuses` are `None` when `entry_kinds` or
/// `statuses` is itself malformed, which is reported on its own.
fn parse_files(
    fm: &Frontmatter,
    declared_kinds: Option<&[String]>,
    declared_statuses: Option<&[String]>,
    errs: &mut Vec<SchemaError>,
) -> BTreeMap<String, FileContract> {
    let mut out = BTreeMap::new();
    let Some(v) = present(fm, KEY_FILES) else {
        return out;
    };
    let Some(map) = v.as_object() else {
        errs.push(malformed(
            KEY_FILES,
            "`files` must map an entry kind to its contract",
        ));
        return out;
    };
    for (kind, body) in map {
        if declared_kinds.is_some_and(|d| !d.contains(kind)) {
            errs.push(malformed(
                KEY_FILES,
                format!("{kind} is not among the declared entry kinds"),
            ));
        }
        let Some(body) = body.as_object() else {
            errs.push(malformed(
                KEY_FILES,
                format!("the contract of {kind} must be a map with `required`"),
            ));
            continue;
        };
        let mut contract = FileContract::default();
        if let Some(sv) = body.get("statuses").filter(|v| !v.is_null()) {
            if let Some(names) = string_list(sv, KEY_FILES, &format!("{kind} `statuses`"), errs) {
                if let Some(declared) = declared_statuses {
                    for s in names.iter().filter(|s| !declared.contains(s)) {
                        errs.push(malformed(
                            KEY_FILES,
                            format!("{kind}: status {s} is not among the declared statuses"),
                        ));
                    }
                }
                contract.statuses = names;
            }
        }
        match body.get("required").filter(|v| !v.is_null()) {
            None => errs.push(malformed(
                KEY_FILES,
                format!("{kind} needs `required`, a non-empty list of file names"),
            )),
            Some(rv) => {
                if let Some(names) = file_names(rv, &format!("{kind} `required`"), errs) {
                    if names.is_empty() {
                        errs.push(malformed(
                            KEY_FILES,
                            format!("{kind} `required` must not be empty"),
                        ));
                    }
                    contract.required = names;
                }
            }
        }
        if let Some(hv) = body.get("hidden").filter(|v| !v.is_null()) {
            if let Some(names) = file_names(hv, &format!("{kind} `hidden`"), errs) {
                for n in names.iter().filter(|n| !contract.required.contains(n)) {
                    errs.push(malformed(
                        KEY_FILES,
                        format!("{kind}: hidden file {n} is not in `required`"),
                    ));
                }
                contract.hidden = names;
            }
        }
        if let Some(sv) = body.get("schema").filter(|v| !v.is_null()) {
            match sv.as_object() {
                None => errs.push(malformed(
                    KEY_FILES,
                    format!("{kind} `schema` must map a file name to a schema path"),
                )),
                Some(m) => {
                    for (name, path) in m {
                        if !contract.required.contains(name) {
                            errs.push(malformed(
                                KEY_FILES,
                                format!("{kind}: schema file {name} is not in `required`"),
                            ));
                        }
                        match path.as_str().map(str::trim).filter(|p| schema_path(p)) {
                            Some(p) => {
                                contract.schema.insert(name.clone(), p.to_string());
                            }
                            None => errs.push(malformed(
                                KEY_FILES,
                                format!(
                                    "{kind}: schema path of {name} must be a file under `scripts/` of the collection folder (relative, no `..`)"
                                ),
                            )),
                        }
                    }
                }
            }
        }
        out.insert(kind.clone(), contract);
    }
    out
}

/// `rank`, `sink` and `hints`: absent is empty. `rank` names declared enum, number or date fields
/// or time fields, each with an optional `-`; `sink` and the
/// keys of `hints` name declared statuses (`declared` is `None` when `statuses` is itself
/// malformed, which is reported on its own), and a hint is a non-empty one-line string.
fn parse_ranking(
    fm: &Frontmatter,
    fields: &BTreeMap<String, FieldType>,
    declared: Option<&[String]>,
    errs: &mut Vec<SchemaError>,
) -> Ranking {
    let mut ranking = Ranking::default();
    if let Some(v) = present(fm, KEY_RANK) {
        if let Some(names) = string_list(v, KEY_RANK, "`rank`", errs) {
            let mut terms: Vec<RankTerm> = Vec::new();
            for written in &names {
                let (name, descending) = match written.strip_prefix('-') {
                    Some(rest) => (rest, true),
                    None => (written.as_str(), false),
                };
                if terms.iter().any(|t| t.name == name) {
                    errs.push(malformed(KEY_RANK, format!("{name} is listed twice")));
                    continue;
                }
                match fields.get(name) {
                    Some(FieldType::Enum(_) | FieldType::Number | FieldType::Date) => {}
                    Some(_) => errs.push(malformed(
                        KEY_RANK,
                        format!("{name} is not an enum, number or date field"),
                    )),
                    None if RANK_TIME_FIELDS.contains(&name) || name == VIRTUAL_RANK_UNBLOCKS => {}
                    None => errs.push(malformed(
                        KEY_RANK,
                        format!("{written} is not a declared field or a time field"),
                    )),
                }
                terms.push(RankTerm {
                    name: name.to_string(),
                    descending,
                });
            }
            ranking.rank = terms;
        }
    }
    if let Some(v) = present(fm, KEY_SINK) {
        if let Some(names) = string_list(v, KEY_SINK, "`sink`", errs) {
            if let Some(declared) = declared {
                for name in names.iter().filter(|n| !declared.contains(n)) {
                    errs.push(malformed(
                        KEY_SINK,
                        format!("{name} is not among the declared statuses"),
                    ));
                }
            }
            ranking.sink = names;
        }
    }
    if let Some(v) = present(fm, KEY_HINTS) {
        let Some(map) = v.as_object() else {
            errs.push(malformed(
                KEY_HINTS,
                "`hints` must map a status to a phrase",
            ));
            return ranking;
        };
        for (status, phrase) in map {
            if declared.is_some_and(|d| !d.contains(status)) {
                errs.push(malformed(
                    KEY_HINTS,
                    format!("{status} is not among the declared statuses"),
                ));
            }
            match phrase.as_str().map(str::trim) {
                Some(p) if !p.is_empty() && !p.contains('\n') => {
                    ranking.hints.insert(status.clone(), p.to_string());
                }
                _ => errs.push(malformed(
                    KEY_HINTS,
                    format!("the hint for {status} must be a non-empty one-line string"),
                )),
            }
        }
    }
    ranking
}

/// `status_aliases`: a map of an alias word to a declared status; absent is empty. An alias that
/// points at no declared status, equals a declared status or equals a natural verb of the
/// collection's types (`verbs`) is malformed, and so is one the log could not carry as a status
/// (empty, padded, an arrow or a newline) and one `codescout box` reads as another verb first
/// ([`READ_WORDS`], [`README_WORDS`]). `declared` is `None` when `statuses` is itself
/// malformed, which is reported on its own.
fn parse_status_aliases(
    fm: &Frontmatter,
    declared: Option<&[String]>,
    verbs: &BTreeMap<String, String>,
    errs: &mut Vec<SchemaError>,
) -> BTreeMap<String, String> {
    let mut aliases = BTreeMap::new();
    let Some(v) = present(fm, KEY_STATUS_ALIASES) else {
        return aliases;
    };
    let Some(map) = v.as_object() else {
        errs.push(malformed(
            KEY_STATUS_ALIASES,
            "`status_aliases` must map an alias word to a declared status",
        ));
        return aliases;
    };
    for (alias, target) in map {
        let Some(target) = target.as_str() else {
            errs.push(malformed(
                KEY_STATUS_ALIASES,
                format!("`status_aliases` must map an alias word to a declared status: {alias} does not map to a string"),
            ));
            continue;
        };
        let mut refused = false;
        if !super::log::carryable(alias) {
            errs.push(malformed(
                KEY_STATUS_ALIASES,
                format!(
                    "alias {alias:?} cannot be an alias: {}",
                    super::log::CARRYABLE_RULE
                ),
            ));
            refused = true;
        }
        for (words, what) in [(&READ_WORDS[..], "read"), (&README_WORDS[..], "readme")] {
            if words.contains(&alias.as_str()) {
                errs.push(malformed(
                    KEY_STATUS_ALIASES,
                    format!(
                        "{alias} is a {what} word of `codescout box`, so it cannot be an alias"
                    ),
                ));
                refused = true;
            }
        }
        if declared.is_some_and(|d| d.iter().any(|s| s == alias)) {
            errs.push(malformed(
                KEY_STATUS_ALIASES,
                format!("{alias} is a declared status, so it cannot be an alias"),
            ));
            refused = true;
        }
        if verbs.contains_key(alias) {
            errs.push(malformed(
                KEY_STATUS_ALIASES,
                format!(
                    "{alias} is a natural verb of the collection's types, so it cannot be an alias"
                ),
            ));
            refused = true;
        }
        if declared.is_some_and(|d| !d.iter().any(|s| s == target)) {
            errs.push(malformed(
                KEY_STATUS_ALIASES,
                format!("{alias} points at {target}, which is not among the declared statuses"),
            ));
            refused = true;
        }
        if !refused {
            aliases.insert(alias.clone(), target.to_string());
        }
    }
    aliases
}

/// A JSON number that is a whole number from 1 to `u32::MAX`.
fn parse_candidate_min(fm: &Frontmatter, errs: &mut Vec<SchemaError>) -> Option<u32> {
    parse_count(fm, KEY_CANDIDATE_MIN, errs)
}

/// The shared reading of the two count keys: absent is `None`, anything but a whole number from
/// 1 to `u32::MAX` is malformed and names `key`.
fn parse_count(fm: &Frontmatter, key: &'static str, errs: &mut Vec<SchemaError>) -> Option<u32> {
    let raw = present(fm, key)?;
    let n = raw
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| *n > 0);
    if n.is_none() {
        errs.push(malformed(
            key,
            "must be a whole number from 1 to 4294967295, for example `5`",
        ));
    }
    n
}

/// The string `new-entries` or `batched`, or the key absent.
fn parse_commit(fm: &Frontmatter, errs: &mut Vec<SchemaError>) -> CommitMode {
    let Some(raw) = present(fm, KEY_COMMIT) else {
        return CommitMode::Never;
    };
    match raw.as_str() {
        Some("new-entries") => return CommitMode::NewEntries,
        Some("batched") => return CommitMode::Batched,
        _ => {}
    }
    errs.push(malformed(
        KEY_COMMIT,
        "must be `new-entries` or `batched`, or absent",
    ));
    CommitMode::Never
}
/// The name of the template a box was made from: a string that `Key::parse` accepts.
fn parse_template_key(fm: &Frontmatter, errs: &mut Vec<SchemaError>) -> Option<String> {
    let raw = present(fm, KEY_TEMPLATE)?;
    match raw
        .as_str()
        .filter(|s| crate::librarian::identity::key::Key::parse(s).is_ok())
    {
        Some(name) => Some(name.to_string()),
        None => {
            errs.push(malformed(
                KEY_TEMPLATE,
                "must be the name of a template: lowercase letters and digits with single hyphens between runs",
            ));
            None
        }
    }
}

/// Parse a collection's schema from its `readme.md` frontmatter, collecting every error.
pub fn parse_schema(fm: &Frontmatter) -> Result<CollectionSchema, Vec<SchemaError>> {
    // The type keys of a named type are read as if the readme declared them.
    let (expanded, facts) = expand_types(fm)?;
    let fm = &expanded;
    let facts = facts.unwrap_or_default();
    let mut errs = Vec::new();

    let lifetime = match present(fm, KEY_LIFETIME) {
        None => {
            errs.push(SchemaError::MissingKey(KEY_LIFETIME));
            None
        }
        Some(v) => match v.as_str().and_then(Lifetime::from_name) {
            Some(l) => Some(l),
            None => {
                errs.push(malformed(
                    KEY_LIFETIME,
                    "must be `ledger`, `stream` or `scratch`",
                ));
                None
            }
        },
    };

    // A type is the lifecycle of a ledger; a stream or a scratch box holds entries of any type under
    // its own.
    if let Some(lifetime) = lifetime.filter(|l| *l != Lifetime::Ledger && !facts.names.is_empty()) {
        errs.push(SchemaError::TypeOnNonLedger {
            lifetime: lifetime.name().to_string(),
        });
    }

    let title = match fm.title.as_deref().map(str::trim) {
        Some(t) if !t.is_empty() => Some(t.to_string()),
        _ => {
            errs.push(SchemaError::MissingTitle);
            None
        }
    };

    let entry_kinds = match present(fm, KEY_ENTRY_KINDS) {
        None => {
            errs.push(SchemaError::MissingKey(KEY_ENTRY_KINDS));
            None
        }
        Some(v) => string_list(v, KEY_ENTRY_KINDS, "`entry_kinds`", &mut errs),
    };

    let statuses = parse_statuses(fm, &mut errs);

    let initial_status = match present(fm, KEY_INITIAL_STATUS) {
        None => {
            errs.push(SchemaError::MissingKey(KEY_INITIAL_STATUS));
            None
        }
        Some(v) => string_of(v, KEY_INITIAL_STATUS, &mut errs),
    };
    if let (Some(init), Some((declared, known))) = (&initial_status, &statuses) {
        if !declared.contains(init) {
            errs.push(SchemaError::InitialUndeclared(init.clone()));
        } else if known.get(init).is_some_and(|c| *c != StatusClass::Open) {
            errs.push(SchemaError::InitialNotOpen(init.clone()));
        }
    }

    let key_style = match present(fm, KEY_KEY_STYLE) {
        None => KeyStyle::Dated,
        Some(v) => match v.as_str() {
            Some("dated") => KeyStyle::Dated,
            Some("name") => KeyStyle::Name,
            _ => {
                errs.push(malformed(KEY_KEY_STYLE, "must be `dated` or `name`"));
                KeyStyle::Dated
            }
        },
    };

    let fields = parse_fields(fm, &mut errs);
    let required_fields = parse_required_fields(fm, &fields, &mut errs);
    let owner = optional_string(fm, KEY_OWNER, &mut errs);
    let exit_when = optional_string(fm, KEY_EXIT_WHEN, &mut errs);
    let ended = parse_ended(fm, &mut errs);
    let writer = optional_string(fm, KEY_WRITER, &mut errs);
    let review_every_days = parse_days(fm, KEY_REVIEW_EVERY, &mut errs);
    let entry_tags = present(fm, KEY_ENTRY_TAGS)
        .and_then(|v| string_list(v, KEY_ENTRY_TAGS, "`entry_tags`", &mut errs))
        .unwrap_or_default();
    let hot_cap = parse_hot_cap(fm, &mut errs);
    let stale_after_days = parse_days(fm, KEY_STALE_AFTER, &mut errs);
    let commit = parse_commit(fm, &mut errs);
    let template_name = parse_template_key(fm, &mut errs);
    let template_version = parse_count(fm, KEY_TEMPLATE_VERSION, &mut errs);
    let candidate_min = parse_candidate_min(fm, &mut errs);
    let entry_cap = parse_count(fm, KEY_ENTRY_CAP, &mut errs);
    let anchored_kinds = parse_kind_list(fm, KEY_ANCHORED_KINDS, entry_kinds.as_deref(), &mut errs);
    let memory_kinds = parse_kind_list(fm, KEY_MEMORY_KINDS, entry_kinds.as_deref(), &mut errs);
    let shared_anchor_kinds = parse_kind_list(
        fm,
        KEY_SHARED_ANCHOR_KINDS,
        entry_kinds.as_deref(),
        &mut errs,
    );
    let judged_kinds = parse_kind_list(fm, KEY_JUDGED_KINDS, entry_kinds.as_deref(), &mut errs);
    let default_kind = parse_default_kind(fm, entry_kinds.as_deref(), &mut errs);
    let ranking = parse_ranking(
        fm,
        &fields,
        statuses.as_ref().map(|(declared, _)| declared.as_slice()),
        &mut errs,
    );
    let files = parse_files(
        fm,
        entry_kinds.as_deref(),
        statuses.as_ref().map(|(declared, _)| declared.as_slice()),
        &mut errs,
    );

    let status_aliases = parse_status_aliases(
        fm,
        statuses.as_ref().map(|(declared, _)| declared.as_slice()),
        &facts.verbs,
        &mut errs,
    );
    let relations = match present(fm, KEY_RELATIONS) {
        None => BTreeMap::new(),
        Some(v) => match crate::librarian::kg::shapes::parse_relation_shapes(
            v,
            statuses.as_ref().map(|(declared, _)| declared.as_slice()),
        ) {
            Ok(shapes) => shapes,
            Err(details) => {
                for detail in details {
                    errs.push(malformed(KEY_RELATIONS, detail));
                }
                BTreeMap::new()
            }
        },
    };

    // A malformed `exit_when` still counts as declared; it is reported as malformed above.
    let exit_declared = present(fm, KEY_EXIT_WHEN).is_some();
    if let Some(lifetime) = lifetime {
        if lifetime.requires_exit() && !exit_declared {
            errs.push(SchemaError::ExitRequired);
        } else if !lifetime.requires_exit() && exit_declared {
            errs.push(if lifetime == Lifetime::Scratch {
                SchemaError::ExitRefusedOnScratch
            } else {
                SchemaError::ExitRefused
            });
        }
        if !lifetime.requires_exit() && present(fm, KEY_ENDED).is_some() {
            errs.push(SchemaError::EndedOnLedger);
        }
    }

    match (lifetime, title, entry_kinds, statuses, initial_status) {
        (
            Some(lifetime),
            Some(title),
            Some(entry_kinds),
            Some((_, statuses)),
            Some(initial_status),
        ) if errs.is_empty() => Ok(CollectionSchema {
            title,
            lifetime,
            ended,
            entry_kinds,
            statuses,
            initial_status,
            key_style,
            fields,
            required_fields,
            owner,
            exit_when,
            writer,
            review_every_days,
            hot_cap,
            stale_after_days,
            commit,
            template_name,
            template_version,
            candidate_min,
            entry_cap,
            anchored_kinds,
            memory_kinds,
            shared_anchor_kinds,
            judged_kinds,
            default_kind,
            ranking,
            files,
            entry_tags,
            types: facts.names,
            kind_statuses: facts.kind_statuses,
            kind_initial: facts.kind_initial,
            kind_required: facts.kind_required,
            verbs: facts.verbs,
            status_aliases,
            relations,
        }),
        _ => Err(errs),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::lifecycle::testkit::fm;

    const LEDGER: &str = "title: Frictions\nlifetime: ledger\nentry_kinds: [friction]\nstatuses: {open: open, parked: deferred, fixed: terminal}\ninitial_status: open\nkey_style: dated\nfields:\n  severity: {type: enum, values: [low, med, high]}\n  covers: {type: list}\nreview_every: 30d\n";

    #[test]
    fn a_full_ledger_schema_parses() {
        let s = parse_schema(&fm(LEDGER)).unwrap();
        assert_eq!(s.statuses.get("parked"), Some(&StatusClass::Deferred));
        assert_eq!(s.initial_status, "open");
        assert_eq!(s.key_style, KeyStyle::Dated);
        assert_eq!(
            s.fields.get("severity"),
            Some(&FieldType::Enum(vec![
                "low".into(),
                "med".into(),
                "high".into()
            ]))
        );
        assert_eq!(s.fields.get("covers"), Some(&FieldType::List));
        assert_eq!(s.review_every_days, Some(30));
    }

    fn ref_yaml(field: &str) -> String {
        format!("title: Frictions\nlifetime: ledger\nentry_kinds: [friction]\nstatuses: {{open: open, fixed: terminal}}\ninitial_status: open\nfields:\n  case_set: {field}\n")
    }

    #[test]
    fn a_ref_field_parses_with_to_status_and_many() {
        let s = parse_schema(&fm(&ref_yaml(
            "{type: ref, to: live-cases, status: [labelled], many: true}",
        )))
        .unwrap();
        assert_eq!(
            s.fields.get("case_set"),
            Some(&FieldType::Ref {
                to: "live-cases".into(),
                status: Some(vec!["labelled".into()]),
                many: true
            })
        );
        let s = parse_schema(&fm(&ref_yaml("{type: ref, to: live-cases}"))).unwrap();
        let ty = s.fields.get("case_set").unwrap();
        assert_eq!(
            ty,
            &FieldType::Ref {
                to: "live-cases".into(),
                status: None,
                many: false
            }
        );
        assert_eq!(ty.to_string(), "ref to live-cases");
        let s = parse_schema(&fm(&ref_yaml(
            "{type: ref, to: live-cases, status: [a, b]}",
        )))
        .unwrap();
        assert_eq!(
            s.fields.get("case_set").unwrap().to_string(),
            "ref to live-cases in a, b"
        );
        let s = parse_schema(&fm(&ref_yaml(
            "{type: ref, to: live-cases, status: [a, b], many: true}",
        )))
        .unwrap();
        assert_eq!(
            s.fields.get("case_set").unwrap().to_string(),
            "list of refs to live-cases in a, b"
        );
        let s = parse_schema(&fm(&ref_yaml("{type: ref, to: live-cases, many: true}"))).unwrap();
        assert_eq!(
            s.fields.get("case_set").unwrap().to_string(),
            "list of refs to live-cases"
        );
    }

    #[test]
    fn a_ref_field_needs_to_and_refuses_an_empty_status_a_non_list_status_and_a_non_boolean_many() {
        for bad in [
            "{type: ref}",
            "{type: ref, to: ''}",
            "{type: ref, to: [x]}",
            "{type: ref, to: c, status: []}",
            "{type: ref, to: c, status: open}",
            "{type: ref, to: c, many: yes-please}",
            "{type: ref, to: c, many: 1}",
        ] {
            let errs = parse_schema(&fm(&ref_yaml(bad))).unwrap_err();
            assert_eq!(errs.len(), 1, "{bad}: {errs:?}");
            assert!(errs[0].to_string().contains("case_set"), "{bad}: {errs:?}");
        }
    }

    #[test]
    fn number_and_date_fields_parse_and_display() {
        let yaml = |a: &str, b: &str| {
            format!("title: Frictions\nlifetime: ledger\nentry_kinds: [friction]\nstatuses: {{open: open, fixed: terminal}}\ninitial_status: open\nfields:\n  cost: {a}\n  due: {b}\n")
        };
        let s = parse_schema(&fm(&yaml("{type: number}", "{type: date}"))).unwrap();
        assert_eq!(s.fields.get("cost"), Some(&FieldType::Number));
        assert_eq!(s.fields.get("due"), Some(&FieldType::Date));
        assert_eq!(FieldType::Number.to_string(), "number");
        assert_eq!(FieldType::Date.to_string(), "date (YYYY-MM-DD)");
        let errs = parse_schema(&fm(&yaml("{type: bogus}", "{type: date}"))).unwrap_err();
        let msg = errs[0].to_string();
        assert!(msg.contains("number") && msg.contains("date"), "{msg}");
        let errs = parse_schema(&fm(&yaml("{}", "{type: date}"))).unwrap_err();
        let msg = errs[0].to_string();
        assert!(msg.contains("number") && msg.contains("date"), "{msg}");
    }

    #[test]
    fn a_status_class_word_parses_back_to_its_class() {
        for class in [
            StatusClass::Open,
            StatusClass::Blocked,
            StatusClass::Deferred,
            StatusClass::Terminal,
        ] {
            assert_eq!(StatusClass::parse(class.word()), Some(class));
        }
        assert_eq!(StatusClass::Terminal.word(), "terminal");
    }

    #[test]
    fn hot_view_keys_parse() {
        let text = format!("{LEDGER}hot_cap: 5\nstale_after: 45d\n");
        let s = parse_schema(&fm(&text)).unwrap();
        assert_eq!(s.hot_cap, Some(5));
        assert_eq!(s.stale_after_days, Some(45));
    }
    #[test]
    fn hot_cap_accepts_both_ends_of_its_range() {
        for (raw, want) in [("1", 1), ("4294967295", u32::MAX)] {
            let text = format!("{LEDGER}hot_cap: {raw}\n");
            let s = parse_schema(&fm(&text)).unwrap_or_else(|e| panic!("{raw} is accepted: {e:?}"));
            assert_eq!(s.hot_cap, Some(want), "{raw}");
        }
    }

    #[test]
    fn absent_hot_view_keys_are_none() {
        let s = parse_schema(&fm(LEDGER)).unwrap();
        assert_eq!(s.hot_cap, None);
        assert_eq!(s.stale_after_days, None);
    }

    #[test]
    fn commit_is_absent_by_default() {
        let s = parse_schema(&fm(LEDGER)).unwrap();
        assert_eq!(s.commit, CommitMode::Never);
    }

    #[test]
    fn commit_new_entries_is_read() {
        let text = format!("{LEDGER}commit: new-entries\n");
        let s = parse_schema(&fm(&text)).unwrap();
        assert_eq!(s.commit, CommitMode::NewEntries);
    }

    #[test]
    fn commit_batched_is_read() {
        let text = format!("{LEDGER}commit: batched\n");
        let s = parse_schema(&fm(&text)).unwrap();
        assert_eq!(s.commit, CommitMode::Batched);
    }

    #[test]
    fn commit_takes_only_new_entries_or_batched() {
        for bad in [
            "true",
            "yes",
            "all",
            "5",
            "New-Entries",
            "[new-entries]",
            "Batched",
            "batch",
            "[batched]",
        ] {
            let text = format!("{LEDGER}commit: {bad}\n");
            let errs = parse_schema(&fm(&text)).unwrap_err();
            assert!(
                errs.iter().any(|e| matches!(
                    e,
                    SchemaError::Malformed { key: "commit", detail }
                        if detail.contains("new-entries") && detail.contains("batched")
                )),
                "{bad}: {errs:?}"
            );
        }
    }

    const CASES: &str = "title: Cases\nlifetime: ledger\nentry_kinds: [case]\nstatuses: {new: open, labelled: deferred, gone: terminal}\ninitial_status: new\n";

    fn cases(files: &str) -> Result<CollectionSchema, Vec<SchemaError>> {
        parse_schema(&fm(&format!("{CASES}{files}")))
    }

    fn files_error(files: &str, cause: &str) {
        let errs = cases(files).unwrap_err();
        assert!(
            errs.iter().any(|e| matches!(e,
                SchemaError::Malformed { key: "files", detail } if detail.contains(cause))),
            "{files:?} should be refused naming {cause:?}: {errs:?}"
        );
    }

    #[test]
    fn schema_keys_hold_files_and_collection_readme_keeps_it() {
        assert_eq!(SCHEMA_KEYS.len(), 32);
        assert_eq!(SCHEMA_KEYS[27], "files");
        assert_eq!(KEY_FILES, "files");
        assert_eq!(SCHEMA_KEYS[29], "status_aliases");
        assert_eq!(KEY_STATUS_ALIASES, "status_aliases");
        assert_eq!(SCHEMA_KEYS[31], "relations");
        assert_eq!(KEY_RELATIONS, "relations");
    }

    /// The `status_aliases` refusals of a readme: the `detail` of each `Malformed` under that key.
    fn alias_refusals(extra: &str) -> Vec<String> {
        let errs = parse_schema(&fm(&format!("{LEDGER}{extra}"))).expect_err(extra);
        errs.into_iter()
            .filter_map(|e| match e {
                SchemaError::Malformed {
                    key: "status_aliases",
                    detail,
                } => Some(detail),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn status_aliases_are_read_and_named() {
        let s = parse_schema(&fm(&format!(
            "{LEDGER}status_aliases: {{done: fixed, shelved: parked}}\n"
        )))
        .unwrap();
        assert_eq!(s.status_aliases["done"], "fixed");
        assert_eq!(s.status_aliases["shelved"], "parked");
        assert_eq!(s.status_named("done"), Some(("fixed", true)));
        assert_eq!(s.status_named("shelved"), Some(("parked", true)));
        assert_eq!(s.status_named("fixed"), Some(("fixed", false)));
        assert_eq!(s.status_named("x"), None);
        // Aliases are compared exactly, like the statuses.
        assert_eq!(s.status_named("Done"), None);
        assert_eq!(s.status_named("FIXED"), None);
    }

    #[test]
    fn an_absent_or_empty_status_aliases_map_is_no_alias() {
        let absent = parse_schema(&fm(LEDGER)).unwrap();
        let empty = parse_schema(&fm(&format!("{LEDGER}status_aliases: {{}}\n"))).unwrap();
        assert!(absent.status_aliases.is_empty());
        assert_eq!(empty, absent);
        assert_eq!(empty.status_named("done"), None);
        assert_eq!(empty.status_named("open"), Some(("open", false)));
    }

    #[test]
    fn an_alias_to_an_undeclared_status_is_refused() {
        let found = alias_refusals("status_aliases: {done: finished}\n");
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains("done") && found[0].contains("finished"),
            "{found:?}"
        );
        assert!(
            found[0].contains("not among the declared statuses"),
            "{found:?}"
        );
    }

    #[test]
    fn an_alias_that_shadows_a_declared_status_is_refused() {
        let found = alias_refusals("status_aliases: {parked: fixed}\n");
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains("parked") && found[0].contains("declared status"),
            "{found:?}"
        );
    }

    #[test]
    fn an_alias_that_shadows_a_natural_verb_is_refused() {
        // A `task` collection: `block` is a natural verb of the type, setting `blocked`.
        let task = |aliases: &str| {
            parse_schema(&fm(&format!(
                "title: R\nlifetime: ledger\ntype: task\nstatus_aliases: {aliases}\n"
            )))
        };
        let errs = task("{block: done}").unwrap_err();
        let details: Vec<String> = errs
            .into_iter()
            .filter_map(|e| match e {
                SchemaError::Malformed {
                    key: "status_aliases",
                    detail,
                } => Some(detail),
                _ => None,
            })
            .collect();
        assert_eq!(details.len(), 1, "{details:?}");
        assert!(
            details[0].contains("block") && details[0].contains("natural verb"),
            "{details:?}"
        );
        // `done` is both a natural verb and a declared status of the type: still refused.
        assert!(task("{done: dropped}").is_err());
        // An alias that is neither is read.
        let s = task("{finished: done}").unwrap();
        assert_eq!(s.status_named("finished"), Some(("done", true)));
        assert_eq!(s.status_named("done"), Some(("done", false)));
    }

    // An alias the log could not carry as a status, or one `codescout box` reads as another verb
    // before it looks for a status (`box l read X` is `show X`), is refused; others still read.
    // mutation: drop one check, or let the refused alias into the map.
    #[test]
    fn an_alias_that_is_no_status_word_or_is_a_read_or_readme_word_is_refused() {
        let carry = "a status word is not empty, has no `->`, no leading or trailing whitespace and no newline";
        for (alias, detail) in [
            ("\"\"", format!("alias \"\" cannot be an alias: {carry}")),
            (
                "\" done\"",
                format!("alias \" done\" cannot be an alias: {carry}"),
            ),
            (
                "\"done \"",
                format!("alias \"done \" cannot be an alias: {carry}"),
            ),
            (
                "\"a->b\"",
                format!("alias \"a->b\" cannot be an alias: {carry}"),
            ),
            (
                "read",
                "read is a read word of `codescout box`, so it cannot be an alias".to_string(),
            ),
            (
                "cat",
                "cat is a read word of `codescout box`, so it cannot be an alias".to_string(),
            ),
            (
                "readme",
                "readme is a readme word of `codescout box`, so it cannot be an alias".to_string(),
            ),
            (
                "\"--readme\"",
                "--readme is a readme word of `codescout box`, so it cannot be an alias"
                    .to_string(),
            ),
        ] {
            let found = alias_refusals(&format!(
                "status_aliases: {{{alias}: fixed, done: fixed}}\n"
            ));
            assert_eq!(found, [detail], "{alias}");
        }
        for word in READ_WORDS.iter().chain(README_WORDS.iter()) {
            let found = alias_refusals(&format!("status_aliases: {{\"{word}\": fixed}}\n"));
            assert_eq!(found.len(), 1, "{word}: {found:?}");
        }
        // Other words still read, beside each other.
        let s = parse_schema(&fm(&format!(
            "{LEDGER}status_aliases: {{done: fixed, shelved: parked, read-later: parked}}\n"
        )))
        .unwrap();
        assert_eq!(s.status_named("done"), Some(("fixed", true)));
        assert_eq!(s.status_named("shelved"), Some(("parked", true)));
        assert_eq!(s.status_named("read-later"), Some(("parked", true)));
        assert_eq!(s.status_named(""), None);
    }

    #[test]
    fn status_aliases_must_be_a_map_of_strings() {
        for bad in ["[done, fixed]", "done", "{done: [fixed]}", "{done: 3}"] {
            let found = alias_refusals(&format!("status_aliases: {bad}\n"));
            assert_eq!(found.len(), 1, "{bad}: {found:?}");
            assert!(found[0].contains("must map"), "{bad}: {found:?}");
        }
    }

    #[test]
    fn every_refusal_of_status_aliases_is_reported_together() {
        let found = alias_refusals("status_aliases: {a: nope, parked: fixed, ok: fixed}\n");
        assert_eq!(found.len(), 2, "{found:?}");
    }

    #[test]
    fn collection_readme_keeps_status_aliases() {
        use crate::librarian::lifecycle::collection::collection_readme;
        let extra = |v: serde_json::Value| -> BTreeMap<String, Value> {
            v.as_object().unwrap().clone().into_iter().collect()
        };
        let extra = extra(serde_json::json!({
            "lifetime": "ledger",
            "entry_kinds": ["friction"],
            "statuses": {"open": "open", "fixed": "terminal"},
            "initial_status": "open",
            "status_aliases": {"done": "fixed", "closed": "fixed"}
        }));
        let text = collection_readme("Frictions", &extra, "").unwrap();
        assert!(text.contains("status_aliases:"), "{text}");
        let (reread, _) = crate::markdown::frontmatter::parse(&text).unwrap();
        let reread = reread.unwrap();
        let schema = parse_schema(&reread).unwrap();
        assert_eq!(schema.status_aliases["done"], "fixed", "{text}");
        assert_eq!(schema.status_aliases["closed"], "fixed", "{text}");
        assert_eq!(schema.status_named("closed"), Some(("fixed", true)));
        // A second round trip is stable.
        let again = collection_readme("Frictions", &reread.extra, "").unwrap();
        assert_eq!(again, text);
        // A bad alias is refused by the same call.
        let mut bad = extra.clone();
        bad.insert("status_aliases".into(), serde_json::json!({"done": "nope"}));
        let errs = collection_readme("Frictions", &bad, "").unwrap_err();
        assert!(errs.iter().any(|e| matches!(
            e,
            SchemaError::Malformed {
                key: "status_aliases",
                ..
            }
        )));
    }

    #[test]
    fn files_contract_parses() {
        let s = cases("files:\n  case:\n    statuses: [labelled]\n    required: [html_texts.json, expected.json]\n    hidden: [html_texts.json, expected.json]\n    schema:\n      expected.json: scripts/expected.schema.json\n").unwrap();
        let c = &s.files["case"];
        assert_eq!(c.statuses, ["labelled"]);
        assert_eq!(c.required, ["html_texts.json", "expected.json"]);
        assert_eq!(c.hidden, ["html_texts.json", "expected.json"]);
        assert_eq!(
            c.schema.get("expected.json").map(String::as_str),
            Some("scripts/expected.schema.json")
        );
        assert_eq!(s.files.len(), 1);
    }

    #[test]
    fn entry_tags_are_read_and_absent_is_empty() {
        assert_eq!(
            laws("entry_tags: [retrieval, readiness]\n")
                .unwrap()
                .entry_tags,
            ["retrieval", "readiness"]
        );
        assert!(laws("").unwrap().entry_tags.is_empty());
        for bad in ["retrieval", "[]", "[1]", "['']"] {
            let errs = laws(&format!("entry_tags: {bad}\n")).unwrap_err();
            assert!(
                errs.iter().any(|e| matches!(
                    e,
                    SchemaError::Malformed {
                        key: "entry_tags",
                        ..
                    }
                )),
                "{bad}: {errs:?}"
            );
        }
    }

    #[test]
    fn files_absent_is_empty_map() {
        assert!(cases("").unwrap().files.is_empty());
        let s = cases("files:\n  case:\n    required: [a.json]\n").unwrap();
        assert!(s.files["case"].statuses.is_empty());
        assert!(s.files["case"].hidden.is_empty());
        assert!(s.files["case"].schema.is_empty());
    }

    #[test]
    fn files_refuses_a_kind_that_entry_kinds_does_not_declare() {
        files_error("files:\n  other:\n    required: [a.json]\n", "other");
    }

    #[test]
    fn files_refuses_an_undeclared_status() {
        files_error(
            "files:\n  case:\n    statuses: [nope]\n    required: [a.json]\n",
            "nope",
        );
    }

    #[test]
    fn files_refuses_a_name_that_is_not_flat() {
        for name in ["a/b.json", "..", "\"\"", "a\\\\b.json", "x..y/z"] {
            files_error(
                &format!("files:\n  case:\n    required: [{name}]\n"),
                "file name",
            );
        }
    }

    #[test]
    fn files_refuses_hidden_or_schema_names_outside_required() {
        files_error(
            "files:\n  case:\n    required: [a.json]\n    hidden: [b.json]\n",
            "b.json",
        );
        files_error(
            "files:\n  case:\n    required: [a.json]\n    schema:\n      b.json: scripts/b.json\n",
            "b.json",
        );
    }

    #[test]
    fn files_refuses_a_schema_path_that_is_absolute_or_climbs_or_not_under_scripts() {
        for path in [
            "/etc/s.json",
            "../s.json",
            "a/../s.json",
            "scripts/../s.json",
            "expected.schema.json",
            "s/b.json",
            "scripts/",
        ] {
            files_error(
                &format!(
                    "files:\n  case:\n    required: [a.json]\n    schema:\n      a.json: {path}\n"
                ),
                "must be a file under `scripts/`",
            );
        }
    }

    #[test]
    fn files_refuses_required_missing_or_empty() {
        files_error("files:\n  case:\n    statuses: [labelled]\n", "required");
        files_error("files:\n  case:\n    required: []\n", "required");
    }

    #[test]
    fn schema_keys_has_thirty_one_keys_and_the_write_keys_come_last() {
        assert_eq!(SCHEMA_KEYS.len(), 32);
        assert_eq!(SCHEMA_KEYS[30], "default_kind");
        assert_eq!(SCHEMA_KEYS.last(), Some(&"relations"));
        assert_eq!(SCHEMA_KEYS[0], "lifetime");
        assert_eq!(SCHEMA_KEYS[1], "type");
        assert_eq!(SCHEMA_KEYS[2], "types");
        assert_eq!(SCHEMA_KEYS[10], "ended");
        assert_eq!(SCHEMA_KEYS[15], "commit");
        assert_eq!(SCHEMA_KEYS[16], "template");
        assert_eq!(SCHEMA_KEYS[17], "template_version");
        assert_eq!(SCHEMA_KEYS[18], "candidate_min");
        assert_eq!(SCHEMA_KEYS[19], "entry_cap");
        assert_eq!(SCHEMA_KEYS[20], "anchored_kinds");
        assert_eq!(SCHEMA_KEYS[21], "memory_kinds");
        assert_eq!(SCHEMA_KEYS[22], "shared_anchor_kinds");
        assert_eq!(SCHEMA_KEYS[23], "judged_kinds");
        assert_eq!(SCHEMA_KEYS[24], "rank");
        assert_eq!(SCHEMA_KEYS[25], "sink");
        assert_eq!(SCHEMA_KEYS[26], "hints");
    }

    fn err_text(extra: &str) -> String {
        let text = format!("{LEDGER}{extra}");
        let errs = parse_schema(&fm(&text)).expect_err(extra);
        errs.iter()
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join("; ")
    }

    #[test]
    fn rank_sink_and_hints_parse() {
        let text = format!("{LEDGER}rank: [severity]\nsink: [parked]\nhints: {{open: look}}\n");
        let s = parse_schema(&fm(&text)).unwrap();
        let names: Vec<&str> = s.ranking.rank.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["severity"]);
        assert!(!s.ranking.rank[0].descending);
        assert_eq!(s.ranking.sink, ["parked"]);
        assert_eq!(s.ranking.hints["open"], "look");
        assert!(!s.ranking.is_empty());
    }

    const RANKED: &str = "title: Frictions\nlifetime: ledger\nentry_kinds: [friction]\nstatuses: {open: open, parked: deferred, fixed: terminal}\ninitial_status: open\nkey_style: dated\nfields:\n  severity: {type: enum, values: [low, med, high]}\n  covers: {type: list}\n  note: {type: scalar}\n  size: {type: number}\n  due: {type: date}\n  link: {type: ref, to: other}\nreview_every: 30d\n";

    #[test]
    fn rank_accepts_enum_number_date_and_time_fields_with_an_optional_minus() {
        let text = format!(
            "{RANKED}rank: [-severity, size, -due, created, -status_since, revisit_by, -closed]\n"
        );
        let s = parse_schema(&fm(&text)).unwrap();
        let got: Vec<(&str, bool)> = s
            .ranking
            .rank
            .iter()
            .map(|t| (t.name.as_str(), t.descending))
            .collect();
        assert_eq!(
            got,
            [
                ("severity", true),
                ("size", false),
                ("due", true),
                ("created", false),
                ("status_since", true),
                ("revisit_by", false),
                ("closed", true),
            ]
        );
    }

    #[test]
    fn rank_refuses_a_scalar_list_or_ref_field_an_undeclared_name_a_repeat_and_a_bare_minus() {
        for (rank, name) in [
            ("[note]", "note"),
            ("[-covers]", "covers"),
            ("[link]", "link"),
            ("[nope]", "nope"),
            ("[-nope]", "nope"),
            ("[severity, severity]", "severity"),
            ("[severity, -severity]", "severity"),
            ("[-created, created]", "created"),
            ("[-]", "-"),
            ("[--created]", "--created"),
        ] {
            let text = format!("{RANKED}rank: {rank}\n");
            let errs = parse_schema(&fm(&text)).expect_err(rank);
            assert_eq!(errs.len(), 1, "{rank}: {errs:?}");
            let t = errs[0].to_string();
            assert!(t.contains("rank") && t.contains(name), "{rank}: {t}");
        }
    }

    #[test]
    fn no_ranking_keys_give_an_empty_ranking() {
        let s = parse_schema(&fm(LEDGER)).unwrap();
        assert_eq!(s.ranking, Ranking::default());
        assert!(s.ranking.is_empty());
    }

    #[test]
    fn rank_on_a_non_enum_field_is_malformed() {
        let t = err_text("rank: [covers]\n");
        assert!(t.contains("`rank`") && t.contains("covers"), "{t}");
    }

    #[test]
    fn rank_on_an_undeclared_field_is_malformed() {
        let t = err_text("rank: [nope]\n");
        assert!(t.contains("nope"), "{t}");
    }

    #[test]
    fn sink_or_hint_on_an_undeclared_status_is_malformed() {
        let t = err_text("sink: [bogus]\n");
        assert!(t.contains("`sink`") && t.contains("bogus"), "{t}");
        let t = err_text("hints: {bogus: x}\n");
        assert!(t.contains("`hints`") && t.contains("bogus"), "{t}");
    }

    #[test]
    fn an_empty_hint_is_malformed() {
        let t = err_text("hints: {open: \"\"}\n");
        assert!(t.contains("`hints`"), "{t}");
    }

    #[test]
    fn schema_keys_contains_the_ranking_keys() {
        for k in [KEY_RANK, KEY_SINK, KEY_HINTS] {
            assert!(SCHEMA_KEYS.contains(&k), "{k}");
        }
    }

    /// A box of two kinds, the shape of the `laws` box: a new entry is `new` (open), a confirmed one
    /// `in-force` (deferred).
    const LAWS: &str = "title: Laws\nlifetime: ledger\nentry_kinds: [law, gotcha]\nstatuses: {new: open, in-force: deferred, gone: terminal}\ninitial_status: new\nkey_style: name\n";

    fn laws(extra: &str) -> Result<CollectionSchema, Vec<SchemaError>> {
        parse_schema(&fm(&format!("{LAWS}{extra}")))
    }

    #[test]
    fn template_version_is_a_positive_integer() {
        assert_eq!(
            laws("template_version: 2\n").unwrap().template_version,
            Some(2)
        );
        assert_eq!(laws("").unwrap().template_version, None);
        for bad in ["0", "-1", "\"two\""] {
            let errs = laws(&format!("template_version: {bad}\n")).unwrap_err();
            assert!(
                errs.iter().any(|e| matches!(
                    e,
                    SchemaError::Malformed {
                        key: "template_version",
                        ..
                    }
                )),
                "{bad}: {errs:?}"
            );
        }
    }

    #[test]
    fn entry_cap_parses_as_bytes_and_absent_is_none() {
        assert_eq!(laws("entry_cap: 8192\n").unwrap().entry_cap, Some(8192));
        assert_eq!(laws("").unwrap().entry_cap, None);
    }

    #[test]
    fn a_bad_entry_cap_is_malformed_naming_the_key() {
        for bad in ["0", "\"8KB\"", "2.5", "-1", "true", "5000000000"] {
            let errs = laws(&format!("entry_cap: {bad}\n")).unwrap_err();
            assert!(
                errs.iter().any(|e| matches!(
                    e,
                    SchemaError::Malformed {
                        key: "entry_cap",
                        ..
                    }
                )),
                "{bad}: {errs:?}"
            );
        }
    }

    #[test]
    fn anchored_kinds_are_read_and_absent_is_empty() {
        let s = laws("anchored_kinds: [law, gotcha]\n").unwrap();
        assert_eq!(s.anchored_kinds, ["law", "gotcha"]);
        assert!(laws("").unwrap().anchored_kinds.is_empty());
    }

    #[test]
    fn an_anchored_kind_the_box_does_not_declare_is_malformed_naming_it_and_the_declared_kinds() {
        let errs = laws("anchored_kinds: [rule]\n").unwrap_err();
        let detail = errs
            .iter()
            .find_map(|e| match e {
                SchemaError::Malformed {
                    key: "anchored_kinds",
                    detail,
                } => Some(detail.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("a malformed anchored_kinds: {errs:?}"));
        assert!(
            detail.contains("rule") && detail.contains("law") && detail.contains("gotcha"),
            "{detail}"
        );
    }

    #[test]
    fn anchored_kinds_that_is_not_a_list_of_strings_is_malformed() {
        for bad in ["law", "[]", "[1]", "[\"\"]"] {
            let errs = laws(&format!("anchored_kinds: {bad}\n")).unwrap_err();
            assert!(
                errs.iter().any(|e| matches!(
                    e,
                    SchemaError::Malformed {
                        key: "anchored_kinds",
                        ..
                    }
                )),
                "{bad}: {errs:?}"
            );
        }
    }

    #[test]
    fn shared_anchor_kinds_are_read_and_absent_is_empty() {
        let s = laws("shared_anchor_kinds: [law, gotcha]\n").unwrap();
        assert_eq!(s.shared_anchor_kinds, ["law", "gotcha"]);
        assert!(laws("").unwrap().shared_anchor_kinds.is_empty());
    }

    #[test]
    fn a_shared_anchor_kind_the_box_does_not_declare_is_malformed_naming_it_and_the_declared_kinds()
    {
        let errs = laws("shared_anchor_kinds: [rule]\n").unwrap_err();
        let detail = errs
            .iter()
            .find_map(|e| match e {
                SchemaError::Malformed {
                    key: "shared_anchor_kinds",
                    detail,
                } => Some(detail.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("a malformed shared_anchor_kinds: {errs:?}"));
        assert!(
            detail.contains("rule") && detail.contains("law") && detail.contains("gotcha"),
            "{detail}"
        );
    }

    #[test]
    fn shared_anchor_kinds_that_is_not_a_list_of_strings_is_malformed() {
        for bad in ["law", "[]", "[1]", "[\"\"]"] {
            let errs = laws(&format!("shared_anchor_kinds: {bad}\n")).unwrap_err();
            assert!(
                errs.iter().any(|e| matches!(
                    e,
                    SchemaError::Malformed {
                        key: "shared_anchor_kinds",
                        ..
                    }
                )),
                "{bad}: {errs:?}"
            );
        }
    }

    #[test]
    fn memory_kinds_are_read_and_absent_is_empty() {
        let s = laws("memory_kinds: [law, gotcha]\n").unwrap();
        assert_eq!(s.memory_kinds, ["law", "gotcha"]);
        assert!(laws("").unwrap().memory_kinds.is_empty());
    }

    #[test]
    fn a_memory_kind_the_box_does_not_declare_is_malformed_naming_it_and_the_declared_kinds() {
        let errs = laws("memory_kinds: [rule]\n").unwrap_err();
        let detail = errs
            .iter()
            .find_map(|e| match e {
                SchemaError::Malformed {
                    key: "memory_kinds",
                    detail,
                } => Some(detail.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("a malformed memory_kinds: {errs:?}"));
        assert!(
            detail.contains("rule") && detail.contains("law") && detail.contains("gotcha"),
            "{detail}"
        );
    }

    #[test]
    fn memory_kinds_that_is_not_a_list_of_strings_is_malformed() {
        for bad in ["law", "[]", "[1]", "[\"\"]"] {
            let errs = laws(&format!("memory_kinds: {bad}\n")).unwrap_err();
            assert!(
                errs.iter().any(|e| matches!(
                    e,
                    SchemaError::Malformed {
                        key: "memory_kinds",
                        ..
                    }
                )),
                "{bad}: {errs:?}"
            );
        }
    }

    #[test]
    fn memories_defaults_to_memory() {
        assert_eq!(laws("").unwrap().memories(), ["memory"]);
        assert_eq!(
            laws("memory_kinds: [law, gotcha]\n").unwrap().memories(),
            ["law", "gotcha"]
        );
    }

    #[test]
    fn a_box_anchors_decisions_unless_its_readme_names_other_kinds() {
        let plain = parse_schema(&fm("title: D\nlifetime: ledger\nentry_kinds: [decision, finding]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n")).unwrap();
        assert!(plain.holds_anchors("decision"));
        assert!(!plain.holds_anchors("finding"));

        let named = laws("anchored_kinds: [law]\n").unwrap();
        assert!(named.holds_anchors("law"));
        assert!(!named.holds_anchors("gotcha"));
        assert!(
            !named.holds_anchors("decision"),
            "the list replaces the default"
        );
    }

    #[test]
    fn anchored_lists_the_kinds_a_box_anchors_and_names_decision_when_the_readme_sets_none() {
        let plain = parse_schema(&fm("title: D\nlifetime: ledger\nentry_kinds: [decision, finding]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n")).unwrap();
        assert_eq!(plain.anchored(), ["decision"]);

        let named = laws("anchored_kinds: [law, gotcha]\n").unwrap();
        assert_eq!(named.anchored(), ["law", "gotcha"]);
    }

    #[test]
    fn judged_kinds_are_read_and_absent_is_empty() {
        let s = laws("judged_kinds: [law]\n").unwrap();
        assert_eq!(s.judged_kinds, ["law"]);
        assert!(laws("").unwrap().judged_kinds.is_empty());
    }

    #[test]
    fn judged_defaults_to_decision_and_keeps_only_the_anchored_kinds() {
        let plain = parse_schema(&fm("title: D\nlifetime: ledger\nentry_kinds: [decision, finding]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n")).unwrap();
        assert_eq!(plain.judged(), ["decision"]);

        let s = laws("anchored_kinds: [law]\njudged_kinds: [law, gotcha]\n").unwrap();
        assert_eq!(s.judged(), ["law"]);
        assert_eq!(s.unjudgeable(), ["gotcha"]);

        let errs = laws("judged_kinds: [rule]\n").unwrap_err();
        let detail = errs
            .iter()
            .find_map(|e| match e {
                SchemaError::Malformed {
                    key: "judged_kinds",
                    detail,
                } => Some(detail.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("a malformed judged_kinds: {errs:?}"));
        assert!(
            detail.contains("rule") && detail.contains("law") && detail.contains("gotcha"),
            "{detail}"
        );
        assert!(laws("judged_kinds: law\n").is_err(), "not a list");
    }

    // mutation: `write_contract` leaves out the tags.
    #[test]
    fn the_write_contract_lists_the_declared_tags() {
        let line = laws("entry_tags: [retrieval, readiness]\n")
            .unwrap()
            .write_contract();
        assert_eq!(line.as_deref(), Some("write: tags: retrieval, readiness"));
    }

    #[test]
    fn the_write_contract_is_absent_for_a_box_that_sets_neither_key() {
        assert_eq!(laws("").unwrap().write_contract(), None);
        let s = parse_schema(&fm(LEDGER)).unwrap();
        assert_eq!(s.write_contract(), None);
    }

    #[test]
    fn the_write_contract_names_only_what_the_readme_sets() {
        assert_eq!(
            laws("entry_cap: 8192\nanchored_kinds: [law, gotcha]\n")
                .unwrap()
                .write_contract()
                .as_deref(),
            Some("write: entry_cap 8192 B; anchors on law, gotcha")
        );
        assert_eq!(
            laws("entry_cap: 4096\n")
                .unwrap()
                .write_contract()
                .as_deref(),
            Some("write: entry_cap 4096 B")
        );
        assert_eq!(
            laws("anchored_kinds: [law]\n")
                .unwrap()
                .write_contract()
                .as_deref(),
            Some("write: anchors on law")
        );
        assert_eq!(
            laws("anchored_kinds: [law, gotcha]\nshared_anchor_kinds: [gotcha]\n")
                .unwrap()
                .write_contract()
                .as_deref(),
            Some("write: anchors on law, gotcha; shares anchors: gotcha")
        );
    }

    #[test]
    fn template_is_read_as_a_name_and_absent_is_none() {
        let text = format!("{LEDGER}template: worklog\n");
        let s = parse_schema(&fm(&text)).unwrap();
        assert_eq!(s.template_name.as_deref(), Some("worklog"));
        let s = parse_schema(&fm(LEDGER)).unwrap();
        assert_eq!(s.template_name, None);
    }

    #[test]
    fn a_template_value_that_is_no_name_is_malformed() {
        for bad in ["\"Work Log\"", "\"a/b\"", "\"\"", "5", "[worklog]"] {
            let text = format!("{LEDGER}template: {bad}\n");
            let errs = parse_schema(&fm(&text)).unwrap_err();
            assert!(
                errs.iter().any(|e| matches!(
                    e,
                    SchemaError::Malformed { key: "template", detail } if detail.contains("name of a template")
                )),
                "{bad}: {errs:?}"
            );
        }
    }

    #[test]
    fn a_bad_hot_cap_is_malformed_naming_the_key() {
        for bad in ["0", "\"5\"", "2.5", "-1", "true", "5000000000"] {
            let text = format!("{LEDGER}hot_cap: {bad}\n");
            let errs = parse_schema(&fm(&text)).unwrap_err();
            assert!(
                errs.iter()
                    .any(|e| matches!(e, SchemaError::Malformed { key: "hot_cap", .. })),
                "{bad}: {errs:?}"
            );
        }
    }

    #[test]
    fn candidate_min_parses_and_refuses_bad_values() {
        let text = format!("{LEDGER}candidate_min: 3\n");
        let s = parse_schema(&fm(&text)).unwrap();
        assert_eq!(s.candidate_min, Some(3));
        let s = parse_schema(&fm(LEDGER)).unwrap();
        assert_eq!(s.candidate_min, None);
        for bad in ["0", "-1", "\"five\""] {
            let text = format!("{LEDGER}candidate_min: {bad}\n");
            let errs = parse_schema(&fm(&text)).unwrap_err();
            assert!(
                errs.iter().any(|e| matches!(
                    e,
                    SchemaError::Malformed {
                        key: "candidate_min",
                        ..
                    }
                )),
                "{bad}: {errs:?}"
            );
        }
    }

    #[test]
    fn a_bad_stale_after_is_malformed_naming_the_key() {
        for bad in ["45", "\"45\"", "\"0d\"", "\"d\""] {
            let text = format!("{LEDGER}stale_after: {bad}\n");
            let errs = parse_schema(&fm(&text)).unwrap_err();
            assert!(
                errs.iter().any(|e| matches!(
                    e,
                    SchemaError::Malformed {
                        key: "stale_after",
                        ..
                    }
                )),
                "{bad}: {errs:?}"
            );
        }
    }

    #[test]
    fn lifetime_is_required_and_read_from_the_readme() {
        let body = "title: S\nentry_kinds: [friction]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n";
        let errs = parse_schema(&fm(body)).unwrap_err();
        assert!(
            errs.contains(&SchemaError::MissingKey("lifetime")),
            "{errs:?}"
        );

        let ledger = format!("{body}lifetime: ledger\n");
        let s = parse_schema(&fm(&ledger)).unwrap();
        assert_eq!(s.lifetime, Lifetime::Ledger);
        let with_exit = format!("{ledger}exit_when: the design ships\n");
        assert!(parse_schema(&fm(&with_exit))
            .unwrap_err()
            .contains(&SchemaError::ExitRefused));

        let stream = format!("{body}lifetime: stream\n");
        assert!(parse_schema(&fm(&stream))
            .unwrap_err()
            .contains(&SchemaError::ExitRequired));
        let stream_ok = format!("{stream}exit_when: the design ships\n");
        let s = parse_schema(&fm(&stream_ok)).unwrap();
        assert_eq!(s.lifetime, Lifetime::Stream);

        let errs = parse_schema(&fm(&format!("{body}lifetime: temp\n"))).unwrap_err();
        assert!(errs.iter().any(|e| e
            .to_string()
            .contains("must be `ledger`, `stream` or `scratch`")));
        assert!(
            errs.iter().any(|e| matches!(
                e,
                SchemaError::Malformed {
                    key: "lifetime",
                    ..
                }
            )),
            "{errs:?}"
        );
    }

    #[test]
    fn scratch_is_a_lifetime_spelled_scratch() {
        assert_eq!(Lifetime::from_name("scratch"), Some(Lifetime::Scratch));
        assert_eq!(Lifetime::Scratch.name(), "scratch");
    }

    #[test]
    fn a_scratch_readme_needs_no_exit_when_and_refuses_one() {
        let body = "title: S\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nlifetime: scratch\n";
        let s = parse_schema(&fm(body)).unwrap();
        assert_eq!(s.lifetime, Lifetime::Scratch);
        let with_exit = format!("{body}exit_when: the session ends\n");
        let errs = parse_schema(&fm(&with_exit)).unwrap_err();
        assert!(
            errs.contains(&SchemaError::ExitRefusedOnScratch),
            "{errs:?}"
        );
        assert!(
            SchemaError::ExitRefusedOnScratch
                .to_string()
                .contains("exit_when"),
            "message names exit_when"
        );
        let with_ended = format!("{body}ended: 2026-12-01\n");
        assert!(parse_schema(&fm(&with_ended)).is_err());
    }

    #[test]
    fn ended_is_a_date_on_a_stream_only() {
        let stream = "title: S\nlifetime: stream\nexit_when: it ships\nentry_kinds: [f]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n";
        let s = parse_schema(&fm(&format!("{stream}ended: 2026-12-01\n"))).unwrap();
        assert_eq!(
            s.ended,
            Some(chrono::NaiveDate::from_ymd_opt(2026, 12, 1).unwrap())
        );
        assert_eq!(parse_schema(&fm(stream)).unwrap().ended, None);

        let ledger = "title: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n";
        let errs = parse_schema(&fm(&format!("{ledger}ended: 2026-12-01\n"))).unwrap_err();
        assert!(errs.contains(&SchemaError::EndedOnLedger), "{errs:?}");

        for bad in ["soon", "2026-13-01", "20261201"] {
            let errs = parse_schema(&fm(&format!("{stream}ended: {bad}\n"))).unwrap_err();
            assert!(
                errs.iter()
                    .any(|e| matches!(e, SchemaError::Malformed { key: "ended", .. })),
                "{bad}: {errs:?}"
            );
        }
    }

    #[test]
    fn every_error_is_reported_with_the_offending_word() {
        let bad = "entry_kinds: []\nstatuses: {open: open, later: someday}\ninitial_status: shipped\nreview_every: monthly\n";
        let errs = parse_schema(&fm(bad)).unwrap_err();
        assert!(errs.contains(&SchemaError::MissingTitle));
        assert!(errs.contains(&SchemaError::UnknownClass {
            word: "later".into(),
            class: "someday".into()
        }));
        assert!(errs.contains(&SchemaError::NoTerminalStatus));
        assert!(errs.contains(&SchemaError::InitialUndeclared("shipped".into())));
        assert!(errs.iter().any(|e| matches!(
            e,
            SchemaError::Malformed {
                key: "review_every",
                ..
            }
        )));
        assert!(errs.iter().any(|e| matches!(
            e,
            SchemaError::Malformed {
                key: "entry_kinds",
                ..
            }
        )));
    }

    #[test]
    fn a_readme_without_the_key_is_missing_key() {
        let base = "title: T\nlifetime: ledger\nentry_kinds: [k]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n";
        assert!(parse_schema(&fm(base)).is_ok());
        for key in ["entry_kinds", "statuses", "initial_status"] {
            let without: String = base
                .lines()
                .filter(|l| !l.starts_with(&format!("{key}:")))
                .map(|l| format!("{l}\n"))
                .collect();
            let errs = parse_schema(&fm(&without)).unwrap_err();
            assert!(
                errs.iter()
                    .any(|e| matches!(e, SchemaError::MissingKey(k) if *k == key)),
                "{key}: {errs:?}"
            );
        }
    }

    #[test]
    fn the_initial_status_must_be_open_class() {
        let y = "title: T\nlifetime: ledger\nentry_kinds: [k]\nstatuses: {open: open, done: terminal}\ninitial_status: done\n";
        assert!(parse_schema(&fm(y))
            .unwrap_err()
            .contains(&SchemaError::InitialNotOpen("done".into())));
    }
    #[test]
    fn a_status_word_the_entry_log_cannot_carry_is_refused_with_the_rule() {
        let base = "title: T\nlifetime: ledger\nentry_kinds: [k]\ninitial_status: open\n";
        for word in ["a -> b", "a->b", "->", " x", "x ", "x\t", "a\nb", ""] {
            let key = serde_json::to_string(word).unwrap();
            let readme = format!("{base}statuses: {{open: open, done: terminal, {key}: open}}\n");
            let errs = parse_schema(&fm(&readme)).unwrap_err();
            let named = errs.iter().any(|e| {
                matches!(e, SchemaError::Malformed { key: "statuses", detail }
                    if detail.contains(super::super::log::CARRYABLE_RULE) && detail.contains(&format!("{word:?}")))
            });
            assert!(named, "{word:?}: {errs:?}");
        }
        // The same words are the ones the log grammar refuses: one predicate.
        for word in ["a -> b", "a\nb", " x"] {
            assert!(!super::super::log::carryable(word), "{word:?}");
        }
        // A normal word still parses.
        let ok = format!("{base}statuses: {{open: open, in progress: open, done: terminal}}\n");
        assert!(parse_schema(&fm(&ok)).is_ok());
    }

    #[test]
    fn a_declared_field_named_like_a_reserved_name_is_refused() {
        let base = "title: T\nlifetime: ledger\nentry_kinds: [k]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n";
        // One name from each of the three sets: a table column, `entry::RESERVED`, a frontmatter key.
        for name in ["archived", "created", "owners"] {
            let readme = format!("{base}fields:\n  {name}: {{type: scalar}}\n");
            let errs = parse_schema(&fm(&readme)).unwrap_err();
            assert!(
                errs.contains(&SchemaError::FieldNameReserved { name: name.into() }),
                "{name}: {errs:?}"
            );
        }
        // An unreserved name still parses.
        let ok = format!("{base}fields:\n  owner: {{type: scalar}}\n");
        assert!(parse_schema(&fm(&ok)).is_ok());
    }

    #[test]
    fn a_reserved_field_name_error_reads_as_problem_semicolon_remedy() {
        let text = SchemaError::FieldNameReserved {
            name: "status".into(),
        }
        .to_string();
        assert_eq!(text.matches("; ").count(), 1, "{text}");
        assert!(text.contains("\"status\""), "{text}");
        let remedy = text.split("; ").nth(1).unwrap();
        assert!(remedy.starts_with("give "), "{text}");
    }

    #[test]
    fn every_name_in_the_three_reserved_sets_is_refused() {
        let base = "title: T\nlifetime: ledger\nentry_kinds: [k]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n";
        let all = TABLE_COLUMNS
            .iter()
            .chain(crate::librarian::lifecycle::entry::RESERVED.iter())
            .chain(crate::markdown::frontmatter::RESERVED_KEYS.iter());
        for name in all {
            let readme = format!("{base}fields:\n  {name}: {{type: list}}\n");
            let errs = parse_schema(&fm(&readme)).unwrap_err();
            assert!(
                errs.contains(&SchemaError::FieldNameReserved {
                    name: (*name).into()
                }),
                "{name}: {errs:?}"
            );
        }
    }

    #[test]
    fn a_readme_that_names_a_type_parses_to_the_types_schema() {
        let s = parse_schema(&fm(
            "title: Bugs\nlifetime: ledger\ntype: bug\ncommit: new-entries\n",
        ))
        .unwrap();
        assert_eq!(s.types, ["bug"]);
        assert_eq!(s.entry_kinds, ["bug", "friction"]);
        assert_eq!(s.initial_status, "open");
        assert!(s.required_fields.contains("severity"));
        assert_eq!(s.verbs.get("fix").map(String::as_str), Some("fixed"));
        assert_eq!(s.kind_statuses["bug"].len(), 9);
        assert_eq!(s.commit, CommitMode::NewEntries);
    }

    #[test]
    fn a_ledger_of_two_types_keeps_each_kinds_statuses_and_initial() {
        let s = parse_schema(&fm("title: R\nlifetime: ledger\ntypes: [task, decision]\n")).unwrap();
        assert_eq!(s.types, ["task", "decision"]);
        assert_eq!(s.entry_kinds, ["task", "residual", "todo", "decision"]);
        assert_eq!(s.initial_status, "open");
        assert_eq!(s.initial_for("decision"), "accepted");
        assert_eq!(s.initial_for("residual"), "open");
        assert!(!s.kind_statuses["task"].contains("accepted"));
        assert!(s.kind_statuses["decision"].contains("accepted"));
        assert!(s.statuses.contains_key("blocked") && s.statuses.contains_key("accepted"));
        assert_eq!(s.judged_kinds, ["decision"]);
    }

    fn schema_of(types_line: &str) -> CollectionSchema {
        parse_schema(&fm(&format!("title: R\nlifetime: ledger\n{types_line}\n"))).unwrap()
    }

    #[test]
    fn a_collection_of_two_types_still_asks_for_the_kind() {
        assert_eq!(schema_of("types: [task, decision]").default_kind(), None);
    }

    #[test]
    fn a_collection_of_one_type_defaults_to_its_first_kind() {
        assert_eq!(schema_of("type: task").default_kind(), Some("task"));
        assert_eq!(schema_of("types: [law]").default_kind(), Some("law"));
    }

    #[test]
    fn a_readme_without_a_type_defaults_only_to_its_only_kind() {
        let legacy = |kinds: &str| {
            schema_of(&format!(
                "entry_kinds: {kinds}\nstatuses: {{open: open, done: terminal}}\ninitial_status: open"
            ))
        };
        assert_eq!(legacy("[finding]").default_kind(), Some("finding"));
        assert_eq!(legacy("[finding, question]").default_kind(), None);
    }

    #[test]
    fn a_readme_default_kind_stands_in_for_a_kind_less_add() {
        let two = |extra: &str| {
            schema_of(&format!(
                "entry_kinds: [decision, proposal]\nstatuses: {{open: open, done: terminal}}\ninitial_status: open\n{extra}"
            ))
        };
        assert_eq!(
            two("default_kind: decision").default_kind(),
            Some("decision")
        );
        assert_eq!(
            two("default_kind: proposal").default_kind(),
            Some("proposal")
        );
        assert_eq!(two("").default_kind(), None, "no key, no default");
    }

    #[test]
    fn a_default_kind_the_readme_does_not_declare_is_malformed() {
        let errs = parse_schema(&fm(
            "title: R\nlifetime: ledger\nentry_kinds: [decision, proposal]\nstatuses: {open: open, done: terminal}\ninitial_status: open\ndefault_kind: note\n",
        ))
        .unwrap_err();
        let text = errs
            .iter()
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join("; ");
        assert!(
            text.contains("default_kind") && text.contains("note") && text.contains("decision"),
            "names the key, the kind and the declared kinds: {text}"
        );
    }

    #[test]
    fn a_type_named_twice_is_that_type_once() {
        let twice = schema_of("types: [bug, bug]");
        assert_eq!(twice, schema_of("types: [bug]"));
        assert_eq!(twice.types, ["bug"]);
    }

    #[test]
    fn a_type_key_beside_a_type_is_refused_naming_both() {
        let errs = parse_schema(&fm(
            "title: B\nlifetime: ledger\ntype: bug\nstatuses: {open: open}\n",
        ))
        .unwrap_err();
        assert!(errs.contains(&SchemaError::TypeKeyBesideType {
            key: "statuses".into(),
            types: vec!["bug".into()]
        }));
    }

    #[test]
    fn an_unknown_type_is_refused_with_the_known_names() {
        let errs = parse_schema(&fm("title: B\nlifetime: ledger\ntype: bugs\n")).unwrap_err();
        assert!(errs.contains(&SchemaError::UnknownType {
            name: "bugs".into(),
            known: vec![
                "bug".into(),
                "decision".into(),
                "law".into(),
                "memory".into(),
                "task".into(),
            ],
        }));
    }

    // mutation: `parse_schema` reads the type of a stream or a scratch readme as its lifecycle.
    #[test]
    fn a_type_on_a_stream_or_a_scratch_readme_is_refused_naming_the_lifetime() {
        for (lifetime, extra) in [("stream", "exit_when: done\n"), ("scratch", "")] {
            for line in ["type: bug", "types: [bug, task]"] {
                let errs = parse_schema(&fm(&format!(
                    "title: S\nlifetime: {lifetime}\n{extra}{line}\n"
                )))
                .unwrap_err();
                assert_eq!(
                    errs,
                    [SchemaError::TypeOnNonLedger {
                        lifetime: lifetime.into()
                    }],
                    "{lifetime} {line}"
                );
            }
        }
        let text = SchemaError::TypeOnNonLedger {
            lifetime: "stream".into(),
        }
        .to_string();
        assert_eq!(text.matches("; ").count(), 1, "{text}");
        assert!(text.contains("stream") && text.contains("ledger"), "{text}");
        // A ledger holds the type.
        assert!(parse_schema(&fm("title: L\nlifetime: ledger\ntype: bug\n")).is_ok());
    }

    #[test]
    fn type_and_types_together_are_refused() {
        let errs = parse_schema(&fm(
            "title: B\nlifetime: ledger\ntype: bug\ntypes: [task]\n",
        ))
        .unwrap_err();
        assert!(errs.contains(&SchemaError::TypeAndTypes));
    }

    #[test]
    fn a_type_value_of_the_wrong_shape_is_malformed_naming_the_key() {
        for (line, key) in [
            ("type: [bug]", KEY_TYPE),
            ("types: bug", KEY_TYPES),
            ("types: []", KEY_TYPES),
        ] {
            let errs =
                parse_schema(&fm(&format!("title: B\nlifetime: ledger\n{line}\n"))).unwrap_err();
            assert!(
                matches!(&errs[..], [SchemaError::Malformed { key: k, .. }] if *k == key),
                "{line}: {errs:?}"
            );
        }
    }

    #[test]
    fn a_type_error_reads_as_problem_semicolon_remedy() {
        let bug = || vec!["bug".to_string()];
        assert_eq!(
            SchemaError::UnknownType {
                name: "bugs".into(),
                known: vec!["bug".into(), "task".into()],
            }
            .to_string(),
            format!(
                "this codescout ({}) does not know type \"bugs\", only bug, task; update codescout \
                 if a newer one defines it, else use one of those",
                env!("CARGO_PKG_VERSION")
            )
        );
        assert_eq!(
            SchemaError::TypeKeyBesideType {
                key: "statuses".into(),
                types: bug(),
            }
            .to_string(),
            "`statuses` belongs to the type, and the readme names bug; delete `statuses`"
        );
        assert_eq!(
            SchemaError::TypeAndTypes.to_string(),
            "`type` and `types` are both set; keep one of them"
        );
        assert_eq!(
            SchemaError::TypeConflict {
                what: "verb".into(),
                name: "drop".into(),
                types: vec!["a".into(), "b".into()],
            }
            .to_string(),
            "the types a, b clash on the verb \"drop\"; take one of them out of `types`"
        );
    }

    #[test]
    fn a_required_field_belongs_to_the_kinds_of_its_type() {
        let s = parse_schema(&fm("title: R\nlifetime: ledger\ntypes: [bug, task]\n")).unwrap();
        for kind in ["bug", "friction"] {
            assert!(s.required_for(kind).contains("severity"), "{kind}");
        }
        for kind in ["task", "residual", "todo"] {
            assert!(s.required_for(kind).is_empty(), "{kind}");
            assert!(s.kind_required.contains_key(kind), "{kind}");
        }
        // The union stays, for a view of the whole collection.
        assert!(s.required_fields.contains("severity"));
    }

    #[test]
    fn a_legacy_readme_requires_its_fields_of_every_kind() {
        let s = parse_schema(&fm(&LEDGER.replace("high]}", "high], required: true}"))).unwrap();
        assert!(s.kind_required.is_empty());
        assert!(s.required_for("friction").contains("severity"));
    }

    #[test]
    fn a_legacy_readme_has_no_types_and_empty_per_kind_facts() {
        for text in [
            LEDGER.to_string(),
            format!("{LEDGER}type: null\ntypes: null\n"),
        ] {
            let s = parse_schema(&fm(&text)).unwrap();
            assert!(
                s.types.is_empty()
                    && s.kind_statuses.is_empty()
                    && s.kind_initial.is_empty()
                    && s.kind_required.is_empty()
                    && s.verbs.is_empty()
            );
            assert_eq!(s.initial_for("friction"), "open");
        }
    }

    #[test]
    fn every_built_in_template_that_names_no_type_parses_as_it_did() {
        // constitution, runtime, scratch, worklog: unchanged readmes, unchanged schemas.
        let untyped: Vec<_> = crate::cli::boxes::templates::builtin()
            .into_iter()
            .filter(|t| !t.extra.contains_key(KEY_TYPE) && !t.extra.contains_key(KEY_TYPES))
            .collect();
        assert!(!untyped.is_empty());
        for t in untyped {
            // `extra` of a template holds its `lifetime`.
            let s = parse_schema(&Frontmatter {
                title: Some("T".into()),
                extra: t.extra.clone(),
                ..Frontmatter::default()
            })
            .unwrap();
            assert!(
                s.types.is_empty()
                    && s.kind_statuses.is_empty()
                    && s.kind_initial.is_empty()
                    && s.kind_required.is_empty()
                    && s.verbs.is_empty(),
                "{}",
                t.name
            );
        }
    }

    #[test]
    fn relations_shapes_parse_and_malformed_shapes_report_under_relations_key() {
        let s = parse_schema(&fm(&format!(
            "{LEDGER}relations:\n  provides:\n    to_types: [feature]\n    to_status: [open]\n    min: 1\n    when_status: [open]\n"
        )))
        .unwrap();
        assert_eq!(s.relations.len(), 1);
        assert_eq!(s.relations["provides"].min, 1);
        assert_eq!(s.relations["provides"].to_types, ["feature"]);

        // Malformed shape key is wrapped in `SchemaError::Malformed { key: "relations", .. }`.
        let errs = parse_schema(&fm(&format!(
            "{LEDGER}relations:\n  provides:\n    bogus_key: [x]\n"
        )))
        .unwrap_err();
        assert!(
            errs.iter().any(|e| matches!(
                e,
                SchemaError::Malformed { key: "relations", detail }
                    if detail.contains("bogus_key")
            )),
            "{errs:?}"
        );
    }
}
