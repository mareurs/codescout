//! The hot view of a collection: the live entries that want attention now.
//!
//! An entry is hot when it is `open` (its status class) or when it is `blocked` or `deferred` and
//! its `revisit_by` date has passed (`entry::revisit_due`). The view ranks the hot entries, caps
//! them at the collection's `hot_cap`, flags the stale ones (an `open` entry idle for longer than
//! `stale_after`) and the suspect decisions, and renders the result.
//!
//! Pure: it reads an already-loaded collection, a date and the suspect decisions the caller judged,
//! and reads no file.

use std::collections::BTreeMap;
use std::fmt;
use std::fmt::Write as _;

use chrono::NaiveDate;
use serde::Serialize;

use super::address::CollectionPath;
use super::collection::LoadedCollection;
use super::entry::revisit_due;
use super::ranking::{
    hint, rank_key_with_unblocks, rank_values_with_unblocks, EntryTimes, RankKey,
};
use super::schema::{CollectionSchema, FieldType, Ranking, StatusClass, VIRTUAL_RANK_UNBLOCKS};
use super::table::{self, cell, EntryRow};
use crate::librarian::identity::key::Key;

/// True when `schema.ranking.rank` references the virtual [`VIRTUAL_RANK_UNBLOCKS`] term (and does
/// not shadow it with a declared frontmatter field of the same name).
pub fn schema_ranks_by_unblocks(schema: &CollectionSchema) -> bool {
    schema
        .ranking
        .rank
        .iter()
        .any(|t| !schema.fields.contains_key(&t.name) && t.name == VIRTUAL_RANK_UNBLOCKS)
}

/// The scope of the view, in the header line of [`render_markdown`] and as the `scope` of the JSON
/// the `hot-view` command prints: what the view covers and what it did not check.
pub const SCOPE: &str = "this collection, and the entries it cites in other folders for suspect flags; revisit and stale flags; no doctor check ran";

/// Why an entry is hot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HotReason {
    /// Its status class is `open`.
    Open,
    /// It is `blocked` or `deferred` and its revisit date (`row.revisit_by`: written, or the
    /// backstop of `revisit_when`) is before today.
    RevisitDue,
    /// It is a decision in force that has gone suspect and its status is not live (a `done`
    /// decision): the thing it rested on changed after it was carried out. `HotEntry::suspect`
    /// holds the reason.
    Suspect,
}

/// One hot entry, with the flags the view adds to its row.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct HotEntry {
    /// The entry's table row.
    pub row: EntryRow,
    /// Why the entry is hot.
    pub reason: HotReason,
    /// An `open` entry idle for longer than the collection's `stale_after`.
    pub stale: bool,
    /// Days from `status_since` to today; negative when `status_since` is after today.
    pub idle_days: i64,
    /// The first reason a decision in force is suspect (what it rested on changed); `None` for an
    /// entry that is not a suspect decision. Left out of the JSON when `None`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suspect: Option<String>,
    /// The values of the readme's `rank` fields the entry has, in `rank` order. Left out of the
    /// JSON when empty.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rank: Vec<String>,
    /// The readme's hint for the entry's status. Left out of the JSON when `None`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

/// The hot view of one collection.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct HotView {
    /// The path of the collection below its box (its name, for a collection of the box itself).
    #[serde(serialize_with = "super::table::path_as_str")]
    pub collection: CollectionPath,
    /// Repo-relative folder of the collection.
    pub dir: String,
    /// At most `cap` entries, in rank order.
    pub entries: Vec<HotEntry>,
    /// Hot entries before the cap.
    pub hot: usize,
    /// `hot - entries.len()`.
    pub hidden: usize,
    /// Hidden entries that are revisit due, stale or suspect.
    pub hidden_flagged: usize,
    /// Live (not archived) entries of the collection, hot or not. An entry file the tree could not
    /// parse is not an entry of the tree, so it is counted in neither `live` nor `unclassified`
    /// (the CLI reports `problems` for it).
    pub live: usize,
    /// Live entries the view cannot judge: an undeclared status, or neither `revisit_by` nor
    /// `revisit_when` on a blocked or deferred entry.
    pub unclassified: usize,
    /// The collection's `hot_cap`; `None` means no cap.
    pub cap: Option<u32>,
    /// The collection's `stale_after` in days; `None` means no stale flag.
    pub stale_after_days: Option<u32>,
}

/// An ended collection has no hot view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EndedCollection {
    /// Repo-relative folder of the ended collection.
    pub dir: String,
}

impl fmt::Display for EndedCollection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the collection at {} has ended; an ended collection has no hot view",
            self.dir
        )
    }
}

impl std::error::Error for EndedCollection {}

/// The hot view of `loaded` as of `today`.
///
/// `suspect` holds, by entry key, the first reason of each judged entry in force of this collection
/// that has gone suspect (the caller judges them; this function reads no file). A suspect entry
/// whose status is live keeps its reason and carries the flag; one whose status is not live (a
/// `done` entry, or a `blocked` one not yet due) is hot for being suspect. An entry that its box
/// does not judge, or that is not suspect, is not in the map and is ranked as before.
///
/// Rank: revisit-due entries first, then the other entries; in each part the readme's `rank` and
/// `sink` key first (see `ranking`), then flagged `open` entries (stale or suspect) and suspect
/// decisions that are not live before the other `open` ones, then `status_since` descending, then
/// key ascending. `hot_cap` keeps the first `hot_cap` of that order.
pub fn hot_view(
    loaded: &LoadedCollection,
    today: NaiveDate,
    suspect: &BTreeMap<Key, String>,
) -> Result<HotView, EndedCollection> {
    hot_view_with_unblocks(loaded, today, suspect, &BTreeMap::new())
}

/// [`hot_view`] supplying precomputed transitive downstream `unblocks` counts per entry key when
/// `loaded`'s schema ranks by virtual `unblocks` / `-unblocks`.
pub fn hot_view_with_unblocks(
    loaded: &LoadedCollection,
    today: NaiveDate,
    suspect: &BTreeMap<Key, String>,
    unblocks: &BTreeMap<Key, usize>,
) -> Result<HotView, EndedCollection> {
    let node = loaded.node();
    if node.ended {
        return Err(EndedCollection {
            dir: loaded.dir.clone(),
        });
    }
    let cap = node.schema.hot_cap;
    let stale_after_days = node.schema.stale_after_days;
    let rows = table::rows(&loaded.tree, &loaded.address, false)
        .expect("a LoadedCollection is only built from a tree that holds its collection");
    let live = rows.len();
    let ranking = &node.schema.ranking;
    let fields = &node.schema.fields;
    let unblocks_of = |key: &Key| -> usize { unblocks.get(key).copied().unwrap_or(0) };

    let mut unclassified = 0;
    // (rank group, entry): group 0 revisit due, 1 stale or suspect, 2 other open.
    let mut hot: Vec<(u8, HotEntry)> = Vec::new();
    for row in rows {
        let Some(class) = row.class else {
            unclassified += 1;
            continue;
        };
        let idle_days = (today - row.status_since).num_days();
        let flag = suspect.get(&row.key).cloned();
        let unb = unblocks_of(&row.key);
        match class {
            StatusClass::Open => {
                let stale = stale_after_days.is_some_and(|n| idle_days > i64::from(n));
                let group = if stale || flag.is_some() { 1 } else { 2 };
                hot.push((
                    group,
                    HotEntry {
                        rank: rank_values_with_unblocks(
                            ranking,
                            fields,
                            &EntryTimes::of_row(&row),
                            &row.fields,
                            unb,
                        ),
                        hint: hint(ranking, &row.status).map(str::to_string),
                        row,
                        reason: HotReason::Open,
                        stale,
                        idle_days,
                        suspect: flag,
                    },
                ));
            }
            StatusClass::Blocked | StatusClass::Deferred => {
                if revisit_due(class, row.revisit_by, today).is_some() {
                    hot.push((
                        0,
                        HotEntry {
                            rank: rank_values_with_unblocks(
                                ranking,
                                fields,
                                &EntryTimes::of_row(&row),
                                &row.fields,
                                unb,
                            ),
                            hint: hint(ranking, &row.status).map(str::to_string),
                            row,
                            reason: HotReason::RevisitDue,
                            stale: false,
                            idle_days,
                            suspect: flag,
                        },
                    ));
                } else {
                    // An entry that a flag judged is listed below with its reason: it is not unjudged.
                    // An event wait whose backstop overflows has no date, but names its event.
                    if row.revisit_by.is_none() && row.revisit_when.is_none() && flag.is_none() {
                        unclassified += 1;
                    }
                    if let Some(why) = flag {
                        hot.push((1, suspect_entry(ranking, fields, row, why, idle_days, unb)));
                    }
                }
            }
            StatusClass::Terminal => {
                if let Some(why) = flag {
                    hot.push((1, suspect_entry(ranking, fields, row, why, idle_days, unb)));
                }
            }
        }
    }
    // Ascending: revisit due first, then the readme's rank key, then flagged before plain open,
    // then `status_since` descending, then key. An empty `Ranking` gives every entry the same key.
    let mut keyed: Vec<(u8, RankKey, HotEntry)> = hot
        .into_iter()
        .map(|(g, e)| {
            let unb = unblocks_of(&e.row.key);
            let k = rank_key_with_unblocks(
                ranking,
                fields,
                &e.row.status,
                &EntryTimes::of_row(&e.row),
                &e.row.fields,
                unb,
            );
            (g, k, e)
        })
        .collect();
    keyed.sort_by(|(ga, ka, a), (gb, kb, b)| {
        (*ga != 0)
            .cmp(&(*gb != 0))
            .then_with(|| ka.cmp(kb))
            .then_with(|| ga.cmp(gb))
            .then_with(|| b.row.status_since.cmp(&a.row.status_since))
            .then_with(|| a.row.key.cmp(&b.row.key))
    });
    let mut entries: Vec<HotEntry> = keyed.into_iter().map(|(_, _, e)| e).collect();
    let hot_count = entries.len();
    let keep = cap.map_or(usize::MAX, |n| usize::try_from(n).unwrap_or(usize::MAX));
    let hidden_entries = entries.split_off(keep.min(hot_count));
    let hidden_flagged = hidden_entries
        .iter()
        .filter(|e| e.stale || e.reason == HotReason::RevisitDue || e.suspect.is_some())
        .count();
    Ok(HotView {
        collection: loaded.address.collection.clone(),
        dir: loaded.dir.clone(),
        entries,
        hot: hot_count,
        hidden: hidden_entries.len(),
        hidden_flagged,
        live,
        unclassified,
        cap,
        stale_after_days,
    })
}

/// A decision in force that is suspect and whose status is not live: hot for that alone.
fn suspect_entry(
    ranking: &Ranking,
    fields: &BTreeMap<String, FieldType>,
    row: EntryRow,
    why: String,
    idle_days: i64,
    unblocks: usize,
) -> HotEntry {
    HotEntry {
        rank: rank_values_with_unblocks(
            ranking,
            fields,
            &EntryTimes::of_row(&row),
            &row.fields,
            unblocks,
        ),
        hint: hint(ranking, &row.status).map(str::to_string),
        row,
        reason: HotReason::Suspect,
        stale: false,
        idle_days,
        suspect: Some(why),
    }
}

/// The view as the markdown the `hot-view` command prints: a one-line header, one line per shown
/// entry and, when their counts are above zero, a line for the hidden and one for the
/// unclassified entries. Every line ends with a newline.
pub fn render_markdown(view: &HotView) -> String {
    let mut out = String::new();
    // `write!` to a `String` cannot fail.
    let _ = writeln!(
        out,
        "hot view: {} ({}): {} of {} hot, {} live. Scope: {SCOPE}.",
        view.collection,
        view.dir,
        view.entries.len(),
        view.hot,
        view.live
    );
    for e in &view.entries {
        let _ = write!(out, "- [[{}]] {}: ", e.row.key, cell(&e.row.title));
        match e.reason {
            HotReason::Open => {
                let _ = write!(out, "{} since {}", e.row.status, e.row.status_since);
                if e.stale {
                    let _ = write!(out, ", STALE {}d", e.idle_days);
                }
            }
            HotReason::RevisitDue => {
                let due = e.row.revisit_by.map(|d| d.to_string()).unwrap_or_default();
                match &e.row.revisit_when {
                    Some(when) => {
                        let _ = write!(
                            out,
                            "{}, revisit when: {} (due {due})",
                            e.row.status,
                            cell(when)
                        );
                    }
                    None => {
                        let _ = write!(out, "{}, revisit was due {due}", e.row.status);
                    }
                }
            }
            HotReason::Suspect => {
                let _ = write!(out, "{} since {}", e.row.status, e.row.status_since);
            }
        }
        if !e.rank.is_empty() {
            let _ = write!(out, " · {}", e.rank.join(" "));
        }
        if let Some(h) = &e.hint {
            let _ = write!(out, " — {h}");
        }
        if let Some(why) = &e.suspect {
            // One line: a reason can carry the text of an error. `[[key]]` stays as written, so the
            // reader can follow the citation.
            let why = why.split_whitespace().collect::<Vec<_>>().join(" ");
            let _ = write!(out, ", SUSPECT: {why}");
        }
        out.push('\n');
    }
    if view.hidden > 0 {
        let cap = view.cap.map(|c| c.to_string()).unwrap_or_default();
        let _ = writeln!(
            out,
            "({} more hot entries hidden by hot_cap {cap}, {} of them flagged)",
            view.hidden, view.hidden_flagged
        );
    }
    if view.unclassified > 0 {
        let _ = writeln!(
            out,
            "({} live entries cannot be judged: an undeclared status, or neither revisit_by nor revisit_when on a blocked or deferred entry)",
            view.unclassified
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;

    use chrono::NaiveDate;

    use super::*;
    use crate::librarian::lifecycle::collection::{load_collection_dir, LoadedCollection};
    use crate::librarian::lifecycle::testkit::d;

    const DIR: &str = "docs/boxes/l/l";

    fn today() -> NaiveDate {
        d("2026-11-11")
    }

    /// A ledger readme declaring `{open: open, waiting: blocked, later: deferred, fixed: terminal}`;
    /// `extra` is more frontmatter lines (`hot_cap`, `stale_after`).
    fn readme(extra: &str) -> String {
        format!("---\ntitle: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {{open: open, waiting: blocked, later: deferred, fixed: terminal}}\ninitial_status: open\n{extra}---\n")
    }

    /// An entry of kind `f` whose `created` and `status_since` are set independently: the shared
    /// helpers write both equal, and with such a fixture `table::rows` already returns the ranked
    /// order, so a wrong sort would pass. `extra` is more frontmatter lines.
    fn entry(status: &str, created: &str, status_since: &str, extra: &str) -> String {
        format!("---\nentry_kind: f\ntitle: t\nstatus: {status}\nstatus_since: {status_since}\ncreated: {created}\n{extra}---\n")
    }

    /// The collection at `dir`, loaded from a temp directory holding `readme_text` and the entries
    /// (`(path under dir without .md, text)`), as `collection/tests.rs` does.
    fn loaded_at(dir: &str, readme_text: &str, entries: &[(&str, String)]) -> LoadedCollection {
        let t = tempfile::tempdir().unwrap();
        let write = |rel: String, text: &str| {
            let path = t.path().join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        write(format!("{dir}/readme.md"), readme_text);
        for (stem, text) in entries {
            write(format!("{dir}/{stem}.md"), text);
        }
        load_collection_dir(t.path(), dir).unwrap()
    }

    fn loaded(readme_text: &str, entries: &[(&str, String)]) -> LoadedCollection {
        loaded_at(DIR, readme_text, entries)
    }

    fn view(readme_text: &str, entries: &[(&str, String)]) -> HotView {
        view_with(readme_text, entries, &[])
    }

    /// The view when the entries named in `suspect` (key, first reason) are suspect decisions.
    fn view_with(
        readme_text: &str,
        entries: &[(&str, String)],
        suspect: &[(&str, &str)],
    ) -> HotView {
        let suspect: BTreeMap<Key, String> = suspect
            .iter()
            .map(|(k, why)| (Key::parse(k).unwrap(), (*why).to_string()))
            .collect();
        hot_view(&loaded(readme_text, entries), today(), &suspect).unwrap()
    }

    fn keys(v: &HotView) -> Vec<String> {
        v.entries.iter().map(|e| e.row.key.to_string()).collect()
    }

    // mutation: count the entry as unclassified before looking at its flag, and the view says it
    // cannot judge an entry that it lists with a reason.
    #[test]
    fn a_suspect_entry_with_no_revisit_by_is_listed_and_not_counted_as_unjudged() {
        let v = view_with(
            &readme(""),
            &[
                (
                    "a-flagged",
                    entry("waiting", "2026-09-01", "2026-09-01", ""),
                ),
                ("b-plain", entry("waiting", "2026-09-01", "2026-09-01", "")),
            ],
            &[("a-flagged", "anchor src/a.rs changed")],
        );
        assert_eq!(keys(&v), ["a-flagged"]);
        assert_eq!(v.unclassified, 1, "only the entry that no flag judged");
    }

    #[test]
    fn open_and_due_entries_are_hot_and_the_rest_are_not() {
        let v = view(
            &readme(""),
            &[
                ("a-open", entry("open", "2026-10-20", "2026-10-20", "")),
                (
                    "b-due",
                    entry(
                        "waiting",
                        "2026-09-01",
                        "2026-09-01",
                        "revisit_by: 2026-11-01\n",
                    ),
                ),
                (
                    "c-wait",
                    entry(
                        "waiting",
                        "2026-09-01",
                        "2026-09-01",
                        "revisit_by: 2026-12-01\n",
                    ),
                ),
                (
                    "d-later-due",
                    entry(
                        "later",
                        "2026-09-15",
                        "2026-09-15",
                        "revisit_by: 2026-11-05\n",
                    ),
                ),
                (
                    "e-fixed",
                    entry("fixed", "2026-10-01", "2026-10-30", "closed: 2026-10-30\n"),
                ),
            ],
        );
        assert_eq!(keys(&v), ["d-later-due", "b-due", "a-open"]);
        let reasons: Vec<HotReason> = v.entries.iter().map(|e| e.reason).collect();
        assert_eq!(
            reasons,
            [
                HotReason::RevisitDue,
                HotReason::RevisitDue,
                HotReason::Open
            ]
        );
        assert_eq!(v.entries[0].row.revisit_by, Some(d("2026-11-05")));
        assert_eq!((v.hot, v.hidden, v.hidden_flagged), (3, 0, 0));
        assert_eq!((v.live, v.unclassified), (5, 0));
        assert_eq!(v.cap, None);
    }

    #[test]
    fn a_blocked_entry_due_today_is_not_hot() {
        let v = view(
            &readme(""),
            &[(
                "due-today",
                entry(
                    "waiting",
                    "2026-09-01",
                    "2026-09-01",
                    "revisit_by: 2026-11-11\n",
                ),
            )],
        );
        assert!(v.entries.is_empty());
        assert_eq!((v.hot, v.live, v.unclassified), (0, 1, 0));
    }

    #[test]
    fn order_follows_status_since_not_created_and_ties_break_by_key() {
        // `table::rows` sorts by `created` and gives `n`, `m`, `p`: a sort by `created`, and a sort
        // with no key tiebreak, both fail here.
        let v = view(
            &readme(""),
            &[
                ("p", entry("open", "2026-10-01", "2026-10-25", "")),
                ("m", entry("open", "2026-10-05", "2026-10-20", "")),
                ("n", entry("open", "2026-10-06", "2026-10-20", "")),
            ],
        );
        assert_eq!(keys(&v), ["p", "m", "n"]);
    }

    #[test]
    fn no_hot_cap_shows_every_hot_entry() {
        let entries: Vec<(String, String)> = (0..30)
            .map(|i| {
                (
                    format!("open-{i:02}"),
                    entry("open", "2026-10-01", "2026-10-01", ""),
                )
            })
            .collect();
        let refs: Vec<(&str, String)> = entries
            .iter()
            .map(|(k, t)| (k.as_str(), t.clone()))
            .collect();
        let v = view(&readme(""), &refs);
        assert_eq!(v.cap, None);
        assert_eq!(v.entries.len(), 30);
        assert_eq!((v.hot, v.hidden), (30, 0));
    }

    fn capped_fixture() -> Vec<(&'static str, String)> {
        vec![
            ("old-stale", entry("open", "2026-09-01", "2026-09-01", "")),
            (
                "old-due",
                entry(
                    "waiting",
                    "2026-09-10",
                    "2026-09-10",
                    "revisit_by: 2026-11-01\n",
                ),
            ),
            ("new-a", entry("open", "2026-11-09", "2026-11-09", "")),
            ("new-b", entry("open", "2026-11-10", "2026-11-10", "")),
        ]
    }

    #[test]
    fn a_cap_keeps_the_flagged_entries_and_counts_the_flagged_it_hides() {
        let two = view(&readme("stale_after: 30d\nhot_cap: 2\n"), &capped_fixture());
        assert_eq!(keys(&two), ["old-due", "old-stale"]);
        assert_eq!((two.hot, two.hidden, two.hidden_flagged), (4, 2, 0));
        assert_eq!(two.cap, Some(2));

        let one = view(&readme("stale_after: 30d\nhot_cap: 1\n"), &capped_fixture());
        assert_eq!(keys(&one), ["old-due"]);
        assert_eq!((one.hot, one.hidden, one.hidden_flagged), (4, 3, 1));
    }

    #[test]
    fn a_hidden_revisit_due_entry_counts_as_flagged() {
        // Two due entries and one fresh open entry under `hot_cap: 1`: the due entry with the later
        // `status_since` is shown; the older due entry and the open one are hidden. No stale entry
        // is hidden (the open one is idle 1 day against 30), so only the due half of the
        // `hidden_flagged` rule can make the count 1.
        let v = view(
            &readme("stale_after: 30d\nhot_cap: 1\n"),
            &[
                (
                    "due-newer",
                    entry(
                        "waiting",
                        "2026-09-01",
                        "2026-09-20",
                        "revisit_by: 2026-11-01\n",
                    ),
                ),
                (
                    "due-older",
                    entry(
                        "waiting",
                        "2026-09-01",
                        "2026-09-10",
                        "revisit_by: 2026-11-02\n",
                    ),
                ),
                ("fresh", entry("open", "2026-11-10", "2026-11-10", "")),
            ],
        );
        assert_eq!(keys(&v), ["due-newer"]);
        assert_eq!((v.hot, v.hidden, v.hidden_flagged), (3, 2, 1));
        assert!(v.entries.iter().all(|e| !e.stale));
    }

    #[test]
    fn stale_flags_only_an_open_entry_past_stale_after() {
        let entries = [
            ("edge-open", entry("open", "2026-10-12", "2026-10-12", "")),
            ("over-open", entry("open", "2026-10-11", "2026-10-11", "")),
            (
                "old-due",
                entry(
                    "waiting",
                    "2026-10-01",
                    "2026-10-01",
                    "revisit_by: 2026-11-01\n",
                ),
            ),
        ];
        let v = view(&readme("stale_after: 30d\n"), &entries);
        let by_key = |key: &str| {
            v.entries
                .iter()
                .find(|e| e.row.key.to_string() == key)
                .unwrap()
        };
        assert_eq!(by_key("edge-open").idle_days, 30);
        assert!(!by_key("edge-open").stale, "idle 30 is not past 30");
        assert_eq!(by_key("over-open").idle_days, 31);
        assert!(by_key("over-open").stale);
        assert_eq!(by_key("old-due").idle_days, 41);
        assert!(!by_key("old-due").stale, "only an open entry is stale");
        assert_eq!(v.stale_after_days, Some(30));
        // Stale ranks before the other open entries.
        assert_eq!(keys(&v), ["old-due", "over-open", "edge-open"]);

        let plain = view(&readme(""), &entries);
        assert!(plain.entries.iter().all(|e| !e.stale));
        assert_eq!(plain.stale_after_days, None);
    }

    #[test]
    fn a_huge_stale_after_does_not_panic_and_flags_nothing() {
        let v = view(
            &readme("stale_after: 4294967295d\n"),
            &[("old", entry("open", "2026-01-01", "2026-01-01", ""))],
        );
        assert_eq!(v.stale_after_days, Some(u32::MAX));
        assert_eq!(v.entries.len(), 1);
        assert!(!v.entries[0].stale);
    }

    #[test]
    fn a_status_since_after_today_is_not_stale_and_has_negative_idle_days() {
        // `5d` and an idle of -9: a stale test on the absolute value would flag it.
        let v = view(
            &readme("stale_after: 5d\n"),
            &[("future", entry("open", "2026-11-01", "2026-11-20", ""))],
        );
        assert_eq!(v.entries[0].idle_days, -9);
        assert!(!v.entries[0].stale);
    }

    #[test]
    fn an_archived_entry_is_neither_hot_nor_live() {
        let v = view(
            &readme(""),
            &[
                ("a-open", entry("open", "2026-10-20", "2026-10-20", "")),
                (
                    "gone-open",
                    entry("open", "2026-09-01", "2026-09-01", "archived: 2026-09-02\n"),
                ),
            ],
        );
        assert_eq!(keys(&v), ["a-open"]);
        assert_eq!((v.hot, v.live), (1, 1));
    }

    #[test]
    fn an_ended_collection_has_no_hot_view() {
        let dir = "docs/boxes/b/old";
        let ended = readme("exit_when: it ships\nended: 2026-10-30\n")
            .replace("lifetime: ledger", "lifetime: stream");
        let l = loaded_at(
            dir,
            &ended,
            &[("a-open", entry("open", "2026-10-20", "2026-10-20", ""))],
        );
        let err = hot_view(&l, today(), &BTreeMap::new()).unwrap_err();
        assert_eq!(err, EndedCollection { dir: dir.into() });
        assert_eq!(
            err.to_string(),
            "the collection at docs/boxes/b/old has ended; an ended collection has no hot view"
        );
    }

    #[test]
    fn a_live_entry_with_an_undeclared_status_is_unclassified_and_not_hot() {
        let v = view(
            &readme(""),
            &[("odd", entry("mystery", "2026-10-01", "2026-10-01", ""))],
        );
        assert!(v.entries.is_empty());
        assert_eq!((v.hot, v.live, v.unclassified), (0, 1, 1));
    }

    #[test]
    fn a_blocked_entry_without_revisit_by_is_unclassified_and_not_hot() {
        let v = view(
            &readme(""),
            &[
                ("stuck", entry("waiting", "2026-10-01", "2026-10-01", "")),
                ("parked", entry("later", "2026-10-01", "2026-10-01", "")),
            ],
        );
        assert!(v.entries.is_empty());
        assert_eq!((v.hot, v.live, v.unclassified), (0, 2, 2));
    }

    #[test]
    fn render_markdown_follows_the_contract() {
        let v = view(
            &readme("stale_after: 30d\nhot_cap: 2\n"),
            &[
                ("old-stale", entry("open", "2026-09-01", "2026-09-01", "")),
                (
                    "due",
                    entry(
                        "waiting",
                        "2026-09-10",
                        "2026-09-10",
                        "revisit_by: 2026-11-01\n",
                    ),
                ),
                ("new", entry("open", "2026-11-10", "2026-11-10", "")),
                ("odd", entry("mystery", "2026-10-01", "2026-10-01", "")),
            ],
        );
        let expected = "\
hot view: l (docs/boxes/l/l): 2 of 3 hot, 4 live. Scope: this collection, and the entries it cites in other folders for suspect flags; revisit and stale flags; no doctor check ran.
- [[due]] t: waiting, revisit was due 2026-11-01
- [[old-stale]] t: open since 2026-09-01, STALE 71d
(1 more hot entries hidden by hot_cap 2, 0 of them flagged)
(1 live entries cannot be judged: an undeclared status, or neither revisit_by nor revisit_when on a blocked or deferred entry)
";
        assert_eq!(render_markdown(&v), expected);

        // Nothing hidden, nothing unclassified: the header and the entry lines only.
        let plain = view(
            &readme(""),
            &[("new", entry("open", "2026-11-10", "2026-11-10", ""))],
        );
        assert_eq!(
            render_markdown(&plain),
            "\
hot view: l (docs/boxes/l/l): 1 of 1 hot, 1 live. Scope: this collection, and the entries it cites in other folders for suspect flags; revisit and stale flags; no doctor check ran.
- [[new]] t: open since 2026-11-10
"
        );
    }

    /// An open entry prints the name of its own status: `marked` is a status of the `open` role in
    /// a sheet collection, and "open since" would tell the reader that the sheet still needs marks.
    #[test]
    fn an_open_entry_prints_the_name_of_its_own_status() {
        let v = view(
            &readme("stale_after: 30d\n").replace("open: open,", "open: open, marked: open,"),
            &[
                ("old", entry("marked", "2026-09-01", "2026-09-01", "")),
                ("sheet", entry("marked", "2026-11-01", "2026-11-05", "")),
            ],
        );
        assert!(v.entries.iter().all(|e| e.reason == HotReason::Open));
        let md = render_markdown(&v);
        assert!(
            md.contains("- [[old]] t: marked since 2026-09-01, STALE 71d\n"),
            "{md}"
        );
        assert!(
            md.contains("- [[sheet]] t: marked since 2026-11-05\n"),
            "{md}"
        );
        assert!(!md.contains("open since"), "{md}");
    }

    #[test]
    fn a_title_with_a_pipe_and_a_newline_stays_on_one_line() {
        let text = "---\nentry_kind: f\ntitle: \"a | b\\nc\"\nstatus: open\nstatus_since: 2026-11-10\ncreated: 2026-11-10\n---\n";
        let v = view(&readme(""), &[("x", text.to_string())]);
        assert_eq!(v.entries[0].row.title, "a | b\nc");
        let md = render_markdown(&v);
        let line = md.lines().nth(1).unwrap();
        assert_eq!(line, "- [[x]] a \\| b c: open since 2026-11-10");
        assert_eq!(md.lines().count(), 2, "{md}");
    }

    #[test]
    fn the_view_serialises_with_the_reason_in_snake_case_and_the_collection_as_text() {
        let v = view(
            &readme(""),
            &[(
                "due",
                entry(
                    "waiting",
                    "2026-09-10",
                    "2026-09-10",
                    "revisit_by: 2026-11-01\n",
                ),
            )],
        );
        let json = serde_json::to_value(&v).unwrap();
        assert_eq!(json["collection"], "l");
        assert_eq!(json["dir"], DIR);
        assert_eq!(json["entries"][0]["reason"], "revisit_due");
        assert_eq!(json["entries"][0]["row"]["revisit_by"], "2026-11-01");
        assert_eq!(json["entries"][0]["stale"], false);
        assert_eq!(json["cap"], serde_json::Value::Null);
    }
    #[test]
    fn a_suspect_open_decision_is_flagged_and_a_suspect_done_decision_becomes_hot() {
        let anchor = "anchor src/lib.rs#alpha changed";
        let rests = "rests on [[x]], which closed 2026-11-10";
        let entries = [
            ("a-open", entry("open", "2026-10-20", "2026-10-20", "")),
            (
                "b-done",
                entry("fixed", "2026-10-01", "2026-10-30", "closed: 2026-10-30\n"),
            ),
            (
                "c-done",
                entry("fixed", "2026-10-01", "2026-10-30", "closed: 2026-10-30\n"),
            ),
            ("d-open", entry("open", "2026-10-21", "2026-10-21", "")),
        ];
        let v = view_with(
            &readme(""),
            &entries,
            &[("a-open", anchor), ("b-done", rests)],
        );
        // `c-done` is not suspect and is terminal: not hot. `d-open` is not suspect: as before.
        assert_eq!(keys(&v), ["b-done", "a-open", "d-open"]);
        let by_key = |key: &str| {
            v.entries
                .iter()
                .find(|e| e.row.key.to_string() == key)
                .unwrap()
        };
        // A live suspect decision keeps its reason and is only flagged.
        assert_eq!(by_key("a-open").reason, HotReason::Open);
        assert_eq!(by_key("a-open").suspect.as_deref(), Some(anchor));
        // A suspect decision whose status is not live is hot for that.
        assert_eq!(by_key("b-done").reason, HotReason::Suspect);
        assert_eq!(by_key("b-done").suspect.as_deref(), Some(rests));
        assert_eq!(by_key("d-open").suspect, None);
        assert_eq!((v.hot, v.hidden, v.live), (3, 0, 4));

        let md = render_markdown(&v);
        assert!(
            md.contains(
                "- [[a-open]] t: open since 2026-10-20, SUSPECT: anchor src/lib.rs#alpha changed\n"
            ),
            "{md}"
        );
        assert!(
            md.contains("- [[b-done]] t: fixed since 2026-10-30, SUSPECT: rests on [[x]], which closed 2026-11-10\n"),
            "{md}"
        );
        assert!(
            md.contains("- [[d-open]] t: open since 2026-10-21\n"),
            "{md}"
        );

        // JSON: the reason is `suspect`; an entry that is not suspect has no `suspect` key.
        let json = serde_json::to_value(&v).unwrap();
        assert_eq!(json["entries"][0]["reason"], "suspect");
        assert_eq!(json["entries"][0]["suspect"], rests);
        assert_eq!(json["entries"][1]["suspect"], anchor);
        assert!(json["entries"][2].get("suspect").is_none(), "{json}");
    }

    #[test]
    fn a_suspect_deferred_entry_that_is_not_due_is_hot_for_that_alone() {
        // A law at `in-force` is `deferred`: it is not hot until its revisit date, but a stale
        // anchor makes it hot with the reason.
        let anchor = "anchor src/lib.rs#alpha changed";
        let entries = [
            ("a-later", entry("later", "2026-10-01", "2026-10-30", "")),
            ("b-later", entry("later", "2026-10-01", "2026-10-30", "")),
        ];
        let v = view_with(&readme(""), &entries, &[("a-later", anchor)]);
        assert_eq!(keys(&v), ["a-later"]);
        assert_eq!(v.entries[0].reason, HotReason::Suspect);
        assert_eq!(v.entries[0].suspect.as_deref(), Some(anchor));
    }

    #[test]
    fn the_hot_view_keeps_a_suspect_entry_under_the_cap() {
        let entries = [
            ("new-a", entry("open", "2026-11-09", "2026-11-09", "")),
            ("new-b", entry("open", "2026-11-10", "2026-11-10", "")),
            ("old-s", entry("open", "2026-10-01", "2026-10-01", "")),
            (
                "gone-s",
                entry("fixed", "2026-09-01", "2026-09-05", "closed: 2026-09-05\n"),
            ),
        ];
        // No suspect: the newest open entry is the one the cap keeps.
        let plain = view(&readme("hot_cap: 1\n"), &entries);
        assert_eq!(keys(&plain), ["new-b"]);
        assert_eq!(plain.hidden_flagged, 0);

        // `old-s` is not stale (no `stale_after`) and is the oldest open entry; flagged, it is kept.
        let one = view_with(&readme("hot_cap: 1\n"), &entries, &[("old-s", "why")]);
        assert_eq!(keys(&one), ["old-s"]);
        assert_eq!((one.hot, one.hidden, one.hidden_flagged), (3, 2, 0));

        // A suspect decision that is not live is kept the same way, and a hidden suspect entry
        // counts as flagged, as a hidden stale one does.
        let two = view_with(
            &readme("hot_cap: 1\n"),
            &entries,
            &[("old-s", "why"), ("gone-s", "why")],
        );
        assert_eq!((two.hot, two.hidden, two.hidden_flagged), (4, 3, 1));
        assert_eq!(two.entries.len(), 1);
        assert!(two.entries[0].suspect.is_some());
    }

    #[test]
    fn a_suspect_flag_never_changes_a_view_without_one() {
        let entries = capped_fixture();
        let none = view(&readme("stale_after: 30d\nhot_cap: 2\n"), &entries);
        let ignored = view_with(
            &readme("stale_after: 30d\nhot_cap: 2\n"),
            &entries,
            &[("no-such-entry", "why")],
        );
        assert_eq!(none, ignored);
        assert!(!render_markdown(&none).contains("SUSPECT"));
    }

    /// A readme with `rank: [severity]`, `sink: [zombie]` and a hint for `landed`; `extra` is more
    /// frontmatter lines.
    fn ranked_readme(extra: &str) -> String {
        format!("---\ntitle: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {{open: open, landed: open, zombie: open, waiting: blocked, fixed: terminal}}\ninitial_status: open\nfields:\n  severity: {{type: enum, values: [high, medium, low]}}\nrank: [severity]\nsink: [zombie]\nhints: {{landed: verify}}\n{extra}---\n")
    }

    #[test]
    fn a_cap_keeps_high_entries_over_newer_unrated_ones() {
        let entries = [
            (
                "a-high",
                entry("open", "2026-10-01", "2026-10-01", "severity: high\n"),
            ),
            (
                "b-medium",
                entry("open", "2026-10-02", "2026-10-02", "severity: medium\n"),
            ),
            ("c-new", entry("open", "2026-11-10", "2026-11-10", "")),
            ("d-new", entry("open", "2026-11-10", "2026-11-10", "")),
        ];
        let v = view(&ranked_readme("hot_cap: 2\n"), &entries);
        assert_eq!(keys(&v), ["a-high", "b-medium"]);
        assert_eq!(v.hidden, 2);
    }

    #[test]
    fn the_hot_view_orders_by_a_time_term_and_keeps_revisit_due_first() {
        let rank = |terms: &str| readme(&format!("rank: [{terms}]\n"));
        let entries = [
            ("a", entry("open", "2026-01-01", "2026-10-30", "")),
            ("b", entry("open", "2026-03-01", "2026-10-01", "")),
            (
                "c",
                entry(
                    "waiting",
                    "2026-05-01",
                    "2026-09-01",
                    "revisit_by: 2026-11-01\n",
                ),
            ),
            ("d", entry("open", "2026-02-01", "2026-10-20", "")),
            (
                "e",
                entry(
                    "waiting",
                    "2026-04-01",
                    "2026-09-02",
                    "revisit_by: 2026-11-05\n",
                ),
            ),
        ];
        // No term: the revisit-due group, then `status_since` newest first.
        assert_eq!(
            keys(&view(&readme(""), &entries)),
            ["e", "c", "a", "d", "b"]
        );
        // `-created` reorders inside each group; the due group stays first.
        assert_eq!(
            keys(&view(&rank("-created"), &entries)),
            ["c", "e", "b", "d", "a"]
        );
        // `-revisit_by`: the later due date first; entries with none are missing, last in the
        // open group and ordered by the tie-break.
        assert_eq!(
            keys(&view(&rank("-revisit_by"), &entries)),
            ["e", "c", "a", "d", "b"]
        );
        assert_eq!(
            keys(&view(&rank("revisit_by"), &entries)),
            ["c", "e", "a", "d", "b"]
        );
        // Ascending created would put a, d, b first; the due group still leads.
        assert_eq!(
            keys(&view(&rank("created"), &entries)),
            ["e", "c", "a", "d", "b"]
        );
    }

    /// Breaks if an entry that names only its event never falls due (no backstop), falls due on
    /// the wrong day, is counted as unjudged, or its line drops the phrase.
    #[test]
    fn an_entry_waiting_on_an_event_falls_due_after_stale_after() {
        let when = "revisit_when: a Windows host exists\n";
        let v = view(
            &readme("stale_after: 30d\n"),
            &[
                // 2026-10-11 + 30 days = 2026-11-10, before today (2026-11-11): due.
                ("a-due", entry("waiting", "2026-10-11", "2026-10-11", when)),
                // 2026-10-12 + 30 days = today: not yet due.
                (
                    "b-not-yet",
                    entry("waiting", "2026-10-12", "2026-10-12", when),
                ),
            ],
        );
        assert_eq!(keys(&v), ["a-due"]);
        assert_eq!(v.entries[0].reason, HotReason::RevisitDue);
        assert_eq!(v.entries[0].row.revisit_by, Some(d("2026-11-10")));
        assert_eq!(
            v.entries[0].row.revisit_when.as_deref(),
            Some("a Windows host exists")
        );
        assert_eq!(v.unclassified, 0);
        let text = render_markdown(&v);
        assert!(
            text.contains("waiting, revisit when: a Windows host exists (due 2026-11-10)"),
            "{text}"
        );
        // No stale_after: the backstop is 90 days, so the same entry is not due yet.
        let v = view(
            &readme(""),
            &[("a", entry("waiting", "2026-10-11", "2026-10-11", when))],
        );
        assert!(v.entries.is_empty());
        assert_eq!(v.unclassified, 0);
    }

    /// Breaks if an event wait whose backstop overflows the calendar is listed as due, or counted
    /// as unclassified: it names its event, so the footer's "neither key" would be false.
    #[test]
    fn an_event_wait_whose_backstop_overflows_is_neither_due_nor_unclassified() {
        let v = view(
            &readme("stale_after: 4294967295d\n"),
            &[(
                "a",
                entry(
                    "waiting",
                    "2020-01-01",
                    "2020-01-01",
                    "revisit_when: a Windows host exists\n",
                ),
            )],
        );
        assert!(keys(&v).is_empty(), "{:?}", keys(&v));
        assert_eq!(v.unclassified, 0);
    }

    /// Breaks if the backstop overrides a written date.
    #[test]
    fn with_both_keys_the_written_date_decides() {
        let v = view(
            &readme("stale_after: 30d\n"),
            &[(
                "a",
                entry(
                    "waiting",
                    "2026-11-01",
                    "2026-11-01",
                    "revisit_by: 2026-11-05\nrevisit_when: x\n",
                ),
            )],
        );
        assert_eq!(keys(&v), ["a"]);
        let text = render_markdown(&v);
        assert!(
            text.contains("waiting, revisit when: x (due 2026-11-05)"),
            "{text}"
        );
    }

    /// Breaks if ranking by `revisit_by` ignores the backstop date of an event wait.
    #[test]
    fn rank_by_revisit_by_orders_an_event_wait_by_its_backstop() {
        let entries = [
            (
                "a-written",
                entry(
                    "waiting",
                    "2026-09-01",
                    "2026-09-01",
                    "revisit_by: 2026-11-08\n",
                ),
            ),
            // 2026-10-06 + 30 days = 2026-11-05.
            (
                "b-event",
                entry("waiting", "2026-10-06", "2026-10-06", "revisit_when: y\n"),
            ),
        ];
        let v = view(&readme("stale_after: 30d\nrank: [revisit_by]\n"), &entries);
        assert_eq!(keys(&v), ["b-event", "a-written"]);
    }

    #[test]
    fn a_high_zombie_ranks_below_a_low_open() {
        let entries = [
            (
                "a-zombie",
                entry("zombie", "2026-11-10", "2026-11-10", "severity: high\n"),
            ),
            (
                "b-open",
                entry("open", "2026-11-01", "2026-11-01", "severity: low\n"),
            ),
        ];
        let v = view(&ranked_readme(""), &entries);
        assert_eq!(keys(&v), ["b-open", "a-zombie"]);
    }

    #[test]
    fn severity_ranks_above_the_stale_flag() {
        let entries = [
            (
                "a-stale",
                entry("open", "2026-08-01", "2026-08-01", "severity: low\n"),
            ),
            (
                "b-fresh",
                entry("open", "2026-11-10", "2026-11-10", "severity: high\n"),
            ),
        ];
        let v = view(&ranked_readme("stale_after: 30d\n"), &entries);
        assert!(v.entries[1].stale);
        assert_eq!(keys(&v), ["b-fresh", "a-stale"]);
    }

    #[test]
    fn a_revisit_due_entry_stays_first() {
        let entries = [
            (
                "a-high",
                entry("open", "2026-11-10", "2026-11-10", "severity: high\n"),
            ),
            (
                "b-due",
                entry(
                    "waiting",
                    "2026-10-01",
                    "2026-10-01",
                    "revisit_by: 2026-11-01\n",
                ),
            ),
        ];
        let v = view(&ranked_readme(""), &entries);
        assert_eq!(keys(&v), ["b-due", "a-high"]);
    }

    #[test]
    fn a_landed_entry_is_hot_and_its_line_ends_with_the_hint() {
        let entries = [(
            "k",
            entry("landed", "2026-11-25", "2026-11-25", "severity: high\n"),
        )];
        let v = view(&ranked_readme(""), &entries);
        assert_eq!(v.entries[0].rank, ["high"]);
        assert_eq!(v.entries[0].hint.as_deref(), Some("verify"));
        assert!(
            render_markdown(&v).contains("· high — verify"),
            "{}",
            render_markdown(&v)
        );
    }

    #[test]
    fn a_view_without_ranking_has_no_rank_or_hint_in_its_json() {
        let entries = [(
            "k",
            entry("open", "2026-11-10", "2026-11-10", "severity: high\n"),
        )];
        let v = view(&readme(""), &entries);
        let json = serde_json::to_string(&v).unwrap();
        assert!(
            !json.contains("\"rank\"") && !json.contains("\"hint\""),
            "{json}"
        );
        assert!(!render_markdown(&v).contains('·'));
    }

    #[test]
    fn hot_view_with_unblocks_orders_and_displays_virtual_unblocks_rank_term() {
        let rm = "---\ntitle: T\nlifetime: ledger\nentry_kinds: [task]\n\
                  statuses: {open: open, done: terminal}\ninitial_status: open\n\
                  rank: [-unblocks]\n---\nBody.\n";
        let entries = [
            ("low-fanout", entry("open", "2026-11-25", "2026-11-25", "")),
            ("high-fanout", entry("open", "2026-11-20", "2026-11-20", "")),
        ];
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("docs/boxes/b/c")).unwrap();
        std::fs::write(root.join("docs/boxes/b/c/readme.md"), rm).unwrap();
        for (name, text) in &entries {
            std::fs::write(root.join(format!("docs/boxes/b/c/{name}.md")), text).unwrap();
        }
        let loaded = crate::librarian::lifecycle::collection::load_collection(root, "b/c").unwrap();
        assert!(schema_ranks_by_unblocks(loaded.schema()));
        let unblocks = BTreeMap::from([(Key::parse("high-fanout").unwrap(), 4usize)]);
        let v = hot_view_with_unblocks(
            &loaded,
            NaiveDate::from_ymd_opt(2026, 11, 26).unwrap(),
            &BTreeMap::new(),
            &unblocks,
        )
        .unwrap();
        assert_eq!(keys(&v), ["high-fanout", "low-fanout"]);
        assert_eq!(v.entries[0].rank, ["unblocks:4"]);
        assert_eq!(v.entries[1].rank, ["unblocks:0"]);
    }
}
