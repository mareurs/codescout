//! The move of an old tracker layout `docs/trackers/<lifecycle>/<key>/` to
//! `docs/boxes/<box>/<key>/`: a pure planner, and the citation rewriter it uses.
//!
//! [`plan_relayout`] reads no file, runs no git and reads no clock: the caller lists the old
//! folders, the text files and the boxes, and passes the date. `codescout box migrate` applies a
//! plan in this order: `moves`, `readmes`, `box_readmes`, `verb_dirs`, `rewrites`. Every path in
//! `readmes` and `rewrites` is the path after the moves. Nothing is applied while `problems` holds
//! a line.
//!
//! `verb_dirs` is applied in two phases: every existing `from` folder is first moved to a
//! temporary name, then each temporary name to its `to`. The state pairs nest when a box has the
//! key of one of its collections (`state/runtime` → `state/runtime/runtime` beside
//! `state/residuals` → `state/runtime/residuals`), so a move in list order would carry a sibling
//! along. The verb pairs land in the `scripts/` folder of the new collection folder
//! (`.codescout/box/scripts/residuals` → `docs/boxes/runtime/residuals/scripts`).
//!
//! A path rewrite fires after any character that does not continue a name, so
//! `abc123:docs/trackers/...` and `../other-repo/docs/trackers/...` are rewritten too; the dry run
//! of `codescout box migrate` says so.
//!
//! Frontmatter is never rewritten (BL-34: a frontmatter edit is a byte-preserving splice, never a
//! parse and re-emit): a citation found there is listed in `by_hand`. A relative link in a body
//! that the move breaks is rewritten to the place its target lands. The `lifetime:` and `archived:`
//! lines are spliced in, every other byte kept.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use chrono::NaiveDate;
use regex::Regex;
use serde::{Deserialize, Serialize};

use super::entry::KEY_ARCHIVED;
use super::layout::{BOXES_DIR, FILES_DIR, HIDDEN_DIR, SCRIPTS_FOLDER};
use super::schema::{Lifetime, KEY_LIFETIME};
use crate::librarian::identity::key::{is_folder_index, key_of, Key, KeyError};
use crate::markdown::frontmatter::{self, Frontmatter};

#[cfg(test)]
mod tests;

/// The `skip` of a mapping that names none: recorded evidence, whose text is never rewritten.
pub const DEFAULT_SKIP: [&str; 2] = [".codescout/audit/", "docs/research/data/"];

/// The folders that hold the verbs and the state of a collection in the old layout: `<root>/<key>`.
/// The verbs move to `docs/boxes/<box>/<key>/scripts/`, the state to `<state>/<box>/<key>`. The
/// same folders as the box CLI's `OLD_SCRIPTS_DIR` and `STATE_DIR` (`cli::boxes::names`, which the
/// library layer does not import).
pub(crate) const VERB_ROOTS: [&str; 2] = [".codescout/box/scripts", ".codescout/box/state"];

/// Which box each old collection goes to, and the path prefixes whose files are never read.
/// A collection the mapping does not name becomes a box of one with its own key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mapping {
    #[serde(default)]
    pub boxes: BTreeMap<String, Vec<String>>,
    #[serde(default = "default_skip")]
    pub skip: Vec<String>,
}

fn default_skip() -> Vec<String> {
    DEFAULT_SKIP.iter().map(|s| s.to_string()).collect()
}

impl Default for Mapping {
    fn default() -> Self {
        Mapping {
            boxes: BTreeMap::new(),
            skip: default_skip(),
        }
    }
}

/// Read a mapping from its JSON text. It is refused with every problem at once: text that is not
/// the mapping's JSON, a box or collection name that is not a plain name, a box with no collection,
/// a collection listed more than once, an empty skip prefix. Reserved names are the planner's to
/// refuse, because it sees every box name, the boxes of one included.
pub fn parse_mapping(text: &str) -> Result<Mapping, Vec<String>> {
    let mapping: Mapping = serde_json::from_str(text).map_err(|e| {
        vec![format!(
            "the mapping is not {{\"boxes\": {{\"<box>\": [\"<collection>\", ...]}}, \"skip\": [\"<path prefix>\", ...]}}: {e}"
        )]
    })?;
    let mut problems = Vec::new();
    let mut holders: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (box_key, collections) in &mapping.boxes {
        problems.extend(name_problem("box", box_key));
        if collections.is_empty() {
            problems.push(format!(
                "the box {box_key:?} lists no collection; give it one or drop it"
            ));
        }
        for c in collections {
            problems.extend(name_problem("collection", c));
            holders.entry(c).or_default().push(box_key);
        }
    }
    for (c, boxes) in holders {
        if boxes.len() > 1 {
            problems.push(format!(
                "the collection {c:?} is listed {} times (under {}); list it once, in one box",
                boxes.len(),
                boxes.join(", ")
            ));
        }
    }
    if mapping.skip.iter().any(|s| s.trim().is_empty()) {
        problems.push("skip holds an empty prefix; drop it".to_string());
    }
    if problems.is_empty() {
        Ok(mapping)
    } else {
        Err(problems)
    }
}

/// Why `name` is no box or collection name (`what`); `None` for a plain name.
fn name_problem(what: &str, name: &str) -> Option<String> {
    match Key::parse(name) {
        Ok(_) => None,
        Err(KeyError::HexShaped { .. }) => Some(format!(
            "the {what} name {name:?} is 16 hex characters, the shape of a repo id; use another name"
        )),
        Err(_) => Some(format!(
            "the {what} name {name:?} is not a plain name: lowercase letters and digits with single '-' between runs"
        )),
    }
}

/// One folder `docs/trackers/<lifecycle>/<key>/` of the old layout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OldCollection {
    /// The folder name.
    pub key: String,
    /// The lifetime the old lifecycle folder stands for.
    pub lifetime: Lifetime,
    /// The folder, repo-relative, with no trailing `/`.
    pub dir: String,
    /// Every file of the folder, repo-relative, the readme among them when there is one.
    pub files: Vec<String>,
    /// The readme's text; `None` for a folder that a late branch left without one.
    pub readme: Option<String>,
}

/// What the planner reads.
pub struct RelayoutInput<'a> {
    pub mapping: &'a Mapping,
    pub old: Vec<OldCollection>,
    /// Every tracked text file, repo-relative path to text. The files under a `skip` prefix are
    /// listed in the plan's `skipped` and never read.
    pub text_files: &'a BTreeMap<String, String>,
    /// The boxes that already have a readme under `docs/boxes/`.
    pub existing_boxes: BTreeSet<String>,
    /// The words no box or collection may be named: the box CLI's reserved words, its core verbs
    /// and its root verbs.
    pub reserved: BTreeSet<String>,
    /// The address `<box>/<collection>` of the root ledger, whose verbs are the root verbs at the
    /// top of the scripts folder: its scripts folder never moves (its state folder does).
    pub root_ledger: Option<String>,
    /// `(old folder, new folder)` of each collection an earlier run moved:
    /// `docs/trackers/<lifecycle>/<key>` to `docs/boxes/<box>/<key>`. Their old paths are rewritten
    /// as those of the collections that move now, so a later run folds in a citation that a late
    /// branch brought. A pair whose old folder is in `old` is left out: that folder moves now.
    pub moved: Vec<(String, String)>,
    /// The date an archived entry's `archived:` line takes.
    pub today: NaiveDate,
}

/// One text file whose text changes, at its path after the moves.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Rewrite {
    pub path: String,
    pub text: String,
    /// The citations rewritten in it.
    pub count: usize,
}

/// Everything a relayout does, every list sorted.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct RelayoutPlan {
    /// `(from, to)` of every file that moves.
    pub moves: Vec<(String, String)>,
    /// `(path, text)` of every collection readme that changes, at its new path.
    pub readmes: Vec<(String, String)>,
    /// `(path, text)` of every box readme to write.
    pub box_readmes: Vec<(String, String)>,
    /// `(from, to)` of the verb and state folders of every collection that moves with its readme
    /// (the root ledger's scripts folder excepted). A folder that does not exist has nothing to
    /// move. Applied in two phases (module docs): a `to` may lie inside another pair's `from`.
    pub verb_dirs: Vec<(String, String)>,
    /// Every other text file whose citations change.
    pub rewrites: Vec<Rewrite>,
    /// `(path[:line], reason)` of what a hand must change, at the path after the moves.
    pub by_hand: Vec<(String, String)>,
    /// The skip prefixes that held at least one text file.
    pub skipped: Vec<String>,
    /// `(old key, new key)` of every collection whose readme key changes, in this run or an
    /// earlier one (not a key that is a box key or the key of a document): `[[old]]` citations become
    /// `[[new]]`.
    pub keys: Vec<(String, String)>,
    /// Why the plan must not be applied; empty when it may.
    pub problems: Vec<String>,
}

impl RelayoutPlan {
    /// True when nothing is left to do. `skipped` says only what was not read, and `keys` only
    /// how citations change: their work is in `rewrites`.
    pub fn is_empty(&self) -> bool {
        self.nothing_to_write() && self.by_hand.is_empty()
    }

    /// True when the plan moves and writes nothing. A by-hand item is for a hand: it gives an
    /// `--apply` nothing to do, so it does not count here.
    pub fn nothing_to_write(&self) -> bool {
        self.moves.is_empty()
            && self.readmes.is_empty()
            && self.box_readmes.is_empty()
            && self.verb_dirs.is_empty()
            && self.rewrites.is_empty()
            && self.problems.is_empty()
    }
}

/// An old collection that moves, and where.
struct Moving<'a> {
    old: &'a OldCollection,
    box_key: &'a str,
    new_dir: String,
}

/// Plan the move of every old collection into `docs/boxes/<box>/<key>/`. See the module docs.
pub fn plan_relayout(input: &RelayoutInput) -> RelayoutPlan {
    let mut plan = RelayoutPlan::default();
    let text_files = input.text_files;
    let box_of: BTreeMap<&str, &str> = input
        .mapping
        .boxes
        .iter()
        .flat_map(|(b, cs)| cs.iter().map(move |c| (c.as_str(), b.as_str())))
        .collect();

    // A key names one collection: two folders of one key are reported, and neither moves.
    let mut by_key: BTreeMap<&str, Vec<&OldCollection>> = BTreeMap::new();
    for old in &input.old {
        by_key.entry(old.key.as_str()).or_default().push(old);
    }
    let mut moving: Vec<Moving> = Vec::new();
    for (&key, olds) in &by_key {
        let old: &OldCollection = match olds.as_slice() {
            [old] => old,
            _ => {
                let dirs: Vec<&str> = olds.iter().map(|o| o.dir.as_str()).collect();
                plan.problems.push(format!(
                    "the collection {key} has {} folders ({}); a key names one collection: rename all but one",
                    olds.len(),
                    dirs.join(", ")
                ));
                continue;
            }
        };
        if old.readme.is_none() && old.files.is_empty() {
            continue;
        }
        let box_key = box_of.get(key).copied().unwrap_or(key);
        if let Some(problem) = refused_name(old, box_key, &input.reserved) {
            plan.problems.push(problem);
            continue;
        }
        let new_dir = format!("{BOXES_DIR}/{box_key}/{key}");
        if old.readme.is_none() && !has_readme(text_files, &new_dir) {
            plan.problems.push(format!(
                "{} holds entries and no readme, and {new_dir} has no readme either; put {key} in the box that holds it in the mapping",
                old.dir
            ));
            continue;
        }
        moving.push(Moving {
            old,
            box_key,
            new_dir,
        });
    }

    // The mapping names only collections that exist, here or already moved.
    for (box_key, collections) in &input.mapping.boxes {
        for c in collections {
            if !by_key.contains_key(c.as_str())
                && !has_readme(text_files, &format!("{BOXES_DIR}/{box_key}/{c}"))
            {
                plan.problems.push(match box_holding(text_files, c, box_key) {
                    Some(other) => format!(
                        "the mapping puts {c} in {box_key}, and {c} is already in box {other}: migrate does not move a collection between boxes; run git mv {BOXES_DIR}/{other}/{c} {BOXES_DIR}/{box_key}/{c} (and its folders under .codescout/box/scripts and .codescout/box/state, if it has any), then run it again"
                    ),
                    None => format!(
                        "the mapping puts {c} in {box_key}, and no collection {c} exists in docs/trackers or in {BOXES_DIR}/{box_key}"
                    ),
                });
            }
        }
    }

    // Every box key after the move: a `[[key]]` of a collection that becomes a box key resolves to
    // the box readme, so it is not rewritten.
    let box_keys: BTreeSet<&str> = input
        .existing_boxes
        .iter()
        .map(String::as_str)
        .chain(moving.iter().map(|m| m.box_key))
        .collect();

    // The files: where each goes, and which are archived entries.
    let mut moved_to: BTreeMap<String, String> = BTreeMap::new();
    let mut archived: BTreeSet<String> = BTreeSet::new();
    let mut readme_paths: BTreeMap<String, String> = BTreeMap::new();
    for m in &moving {
        let prefix = format!("{}/", m.old.dir);
        let mut readme_file = None;
        for file in &m.old.files {
            let Some(rel) = file.strip_prefix(&prefix) else {
                plan.problems
                    .push(format!("{file} is not in its folder {}", m.old.dir));
                continue;
            };
            let to = match rel.split_once('/') {
                None => {
                    if is_folder_index(rel) {
                        readme_file = Some((file.clone(), rel.to_string()));
                    }
                    format!("{}/{rel}", m.new_dir)
                }
                Some(("archive", name))
                    if !name.contains('/')
                        && name.to_ascii_lowercase().ends_with(".md")
                        && !is_folder_index(name) =>
                {
                    archived.insert(file.clone());
                    format!("{}/{name}", m.new_dir)
                }
                // The entry files (`files/<entry>/`, `.hidden/<entry>/`) and the `scripts/` folder
                // keep their place below the collection: the new layout holds these folders too.
                Some((top, _))
                    if top == FILES_DIR || top == HIDDEN_DIR || top == SCRIPTS_FOLDER =>
                {
                    format!("{}/{rel}", m.new_dir)
                }
                Some(_) => {
                    plan.problems.push(format!(
                        "{file} sits in a folder below its collection, and a box collection holds no folder but {FILES_DIR}/, {HIDDEN_DIR}/ and {SCRIPTS_FOLDER}/; move it by hand first"
                    ));
                    continue;
                }
            };
            moved_to.insert(file.clone(), to);
        }
        if m.old.readme.is_some() {
            let (from, name) = readme_file
                .unwrap_or_else(|| (format!("{}/readme.md", m.old.dir), "readme.md".into()));
            let to = format!("{}/{name}", m.new_dir);
            moved_to.insert(from.clone(), to.clone());
            readme_paths.insert(from, to);
        }
    }
    let mut destinations: BTreeMap<&str, &str> = BTreeMap::new();
    for (from, to) in &moved_to {
        if text_files.contains_key(to) {
            plan.problems
                .push(format!("{to} exists; {from} cannot move there"));
        }
        if let Some(other) = destinations.insert(to, from) {
            plan.problems
                .push(format!("{other} and {from} would both move to {to}"));
        }
    }
    plan.moves = moved_to
        .iter()
        .map(|(a, b)| (a.clone(), b.clone()))
        .collect();

    // Keys, paths and verb folders.
    let with_readme: Vec<&Moving> = moving.iter().filter(|m| m.old.readme.is_some()).collect();
    let mut readme_keys: BTreeMap<String, String> = BTreeMap::new();
    for m in &with_readme {
        let key = &m.old.key;
        let new_key = format!("{}-{key}", m.box_key);
        let address = format!("{}/{key}", m.box_key);
        if box_keys.contains(new_key.as_str()) {
            plan.problems.push(format!(
                "the readme of {address} takes the key {new_key}, which is a box key; rename one"
            ));
        }
        if let Some(other) = readme_keys.insert(new_key.clone(), address.clone()) {
            plan.problems.push(format!(
                "the readmes of {other} and {address} would both take the key {new_key}; rename one"
            ));
        }
        if !box_keys.contains(key.as_str()) {
            plan.keys.push((key.clone(), new_key));
        }
        // The root ledger's verbs are the root verbs at the top of the old scripts folder: no
        // scripts folder is planned for it (`codescout box migrate` moves those files to
        // `docs/boxes/scripts/`). Its state folder nests like any other. Every other collection's
        // verbs land in the `scripts/` folder of its new collection folder.
        let is_root_ledger = input.root_ledger.as_deref() == Some(address.as_str());
        if !is_root_ledger {
            plan.verb_dirs.push((
                format!("{}/{key}", VERB_ROOTS[0]),
                format!("{}/{SCRIPTS_FOLDER}", m.new_dir),
            ));
        }
        plan.verb_dirs.push((
            format!("{}/{key}", VERB_ROOTS[1]),
            format!("{}/{}/{key}", VERB_ROOTS[1], m.box_key),
        ));
    }
    // The old keys of the collections whose readme an earlier run moved: a late folder that moves
    // now without a readme, and each collection an earlier run moved. A `[[key]]` a late branch
    // brought is rewritten as the first run rewrote it, unless the key is a box key or the key of a
    // document of the repository, where it resolves.
    let held: BTreeSet<String> = text_files
        .keys()
        .filter_map(|p| key_of(p).ok())
        .map(|k| k.as_str().to_string())
        .collect();
    let earlier = moving
        .iter()
        .filter(|m| m.old.readme.is_none())
        .map(|m| (m.old.key.as_str(), m.box_key))
        .chain(
            input
                .moved
                .iter()
                .filter(|(old, _)| !input.old.iter().any(|o| o.dir == *old))
                .filter_map(|(_, new)| {
                    let (box_key, key) = new
                        .strip_prefix(&format!("{BOXES_DIR}/"))?
                        .split_once('/')?;
                    Some((key, box_key))
                }),
        );
    for (key, box_key) in earlier {
        if box_keys.contains(key) || held.contains(key) || plan.keys.iter().any(|(k, _)| k == key) {
            continue;
        }
        plan.keys
            .push((key.to_string(), format!("{box_key}-{key}")));
    }
    let mut paths: Vec<(String, String)> = moving
        .iter()
        .map(|m| (m.old.dir.clone(), m.new_dir.clone()))
        .collect();
    paths.extend(plan.verb_dirs.iter().cloned());
    paths.extend(
        input
            .moved
            .iter()
            .filter(|(old, _)| !input.old.iter().any(|o| o.dir == *old))
            .cloned(),
    );
    // An archived entry lands in its collection folder, not in an `archive/` below it: a citation
    // of `<old>/archive/x.md` becomes `<new>/x.md`, for each collection folder pair (the verb pairs
    // have no archive).
    let archives: Vec<(String, String)> = paths
        .iter()
        .filter(|(old, _)| old.starts_with(&format!("{}/", super::layout::TRACKERS_DIR)))
        .map(|(old, new)| (format!("{old}/archive"), new.clone()))
        .collect();
    paths.extend(archives);
    // The longest old folder first, so `map_path` (first match) agrees with the rewriter (longest).
    paths.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.cmp(b)));
    let rewriter = Rewriter::new(&paths, &plan.keys);
    let new_path_of = |path: &str| -> String {
        if let Some(to) = moved_to.get(path) {
            return to.clone();
        }
        map_path(path, &plan.verb_dirs).unwrap_or_else(|| path.to_string())
    };

    // The collection readmes: citations, then the `lifetime:` line.
    let mut by_hand: Vec<(String, String)> = Vec::new();
    for m in &with_readme {
        let Some(text) = m.old.readme.as_deref() else {
            continue;
        };
        let (from, to) = readme_paths
            .iter()
            .find(|(from, _)| {
                from.strip_prefix(&format!("{}/", m.old.dir))
                    .is_some_and(|rel| !rel.contains('/'))
            })
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .unwrap_or_default();
        // The line the run adds goes in BEFORE the citations are read, so a by-hand line names a line
        // of the file the run leaves: the operator opens the moved file. The rewriter leaves the
        // frontmatter alone, so the text it returns is the same either way.
        let mut src = text.to_string();
        let lifetime = m.old.lifetime.name();
        match front(&src) {
            None => by_hand.push((
                to.to_string(),
                format!("no frontmatter; add {KEY_LIFETIME}: {lifetime}"),
            )),
            Some(f) => match top_value(&src, &f, KEY_LIFETIME) {
                Some((_, value)) => {
                    let value = value.trim_matches(['\'', '"']);
                    if value != lifetime {
                        by_hand.push((
                            to.to_string(),
                            format!(
                                "{KEY_LIFETIME} is {value}, and its folder {} says {lifetime}",
                                m.old.dir
                            ),
                        ));
                    }
                }
                None => {
                    let line = format!("{KEY_LIFETIME}: {lifetime}");
                    let has_title = top_value(&src, &f, "title").is_some();
                    src = insert_line(&src, &f, Some("title"), &line);
                    if !has_title {
                        by_hand.push((
                            to.to_string(),
                            format!("no title line, so {line} went last in the frontmatter; add a title"),
                        ));
                    }
                }
            },
        }
        let (out, _) = rewrite_text(&rewriter, &paths, from, to, &src, &mut by_hand);
        if out != text {
            plan.readmes.push((to.to_string(), out));
        }
    }

    // The box readmes: one for each new box that receives a collection with its readme.
    let mut first_of_box: BTreeMap<&str, &Moving> = BTreeMap::new();
    let position = |m: &Moving| -> usize {
        input
            .mapping
            .boxes
            .get(m.box_key)
            .and_then(|cs| cs.iter().position(|c| *c == m.old.key))
            .unwrap_or(usize::MAX)
    };
    for &m in &with_readme {
        if input.existing_boxes.contains(m.box_key) {
            continue;
        }
        let first = first_of_box.entry(m.box_key).or_insert(m);
        if position(m) < position(first) {
            *first = m;
        }
    }
    for (box_key, first) in first_of_box {
        let summary = first.old.readme.as_deref().and_then(summary_of);
        plan.box_readmes.push((
            format!("{BOXES_DIR}/{box_key}/readme.md"),
            box_readme(box_key, summary),
        ));
    }

    // Every other text file.
    let mut skipped: BTreeSet<&str> = BTreeSet::new();
    for (path, text) in text_files {
        if let Some(prefix) = input
            .mapping
            .skip
            .iter()
            .find(|p| !p.is_empty() && path.starts_with(p.as_str()))
        {
            skipped.insert(prefix);
            continue;
        }
        if readme_paths.contains_key(path) {
            continue;
        }
        let to = new_path_of(path);
        // As for a readme: the `archived:` line goes in first, so a by-hand line is a line of the
        // file the run leaves.
        let mut src = text.to_string();
        if archived.contains(path) {
            match front(&src) {
                Some(f) if top_value(&src, &f, KEY_ARCHIVED).is_none() => {
                    let line = format!("{KEY_ARCHIVED}: {}", input.today.format("%Y-%m-%d"));
                    src = insert_line(&src, &f, None, &line);
                }
                Some(_) => {}
                None => by_hand.push((
                    to.clone(),
                    format!(
                        "no frontmatter; add {KEY_ARCHIVED}: {}",
                        input.today.format("%Y-%m-%d")
                    ),
                )),
            }
        }
        let (out, count) = rewrite_text(&rewriter, &paths, path, &to, &src, &mut by_hand);
        if out != *text {
            plan.rewrites.push(Rewrite {
                path: to,
                text: out,
                count,
            });
        }
    }
    for path in &archived {
        if !text_files.contains_key(path) {
            by_hand.push((
                new_path_of(path),
                format!(
                    "an archived entry: add {KEY_ARCHIVED}: {}",
                    input.today.format("%Y-%m-%d")
                ),
            ));
        }
    }

    by_hand.sort();
    by_hand.dedup();
    plan.by_hand = by_hand;
    plan.skipped = skipped.into_iter().map(str::to_string).collect();
    plan.readmes.sort();
    plan.box_readmes.sort();
    plan.verb_dirs.sort();
    plan.rewrites.sort_by(|a, b| a.path.cmp(&b.path));
    plan.keys.sort();
    plan.problems.sort();
    plan.problems.dedup();
    plan
}

/// Why the box or the collection name of `old` cannot be used; `None` when both can. A name that
/// is no plain name or is reserved is refused, and the remedy names the folder or the mapping.
fn refused_name(old: &OldCollection, box_key: &str, reserved: &BTreeSet<String>) -> Option<String> {
    let key = old.key.as_str();
    if let Some(p) = name_problem("collection", key) {
        return Some(format!("{}: {p}; rename the folder", old.dir));
    }
    if reserved.contains(key) {
        return Some(format!(
            "{}: the collection name {key:?} is reserved; rename the folder",
            old.dir
        ));
    }
    if box_key != key {
        if let Some(p) = name_problem("box", box_key) {
            return Some(format!("{}: {p}", old.dir));
        }
        if reserved.contains(box_key) {
            return Some(format!(
                "{}: the box name {box_key:?} is reserved; put {key} in another box in the mapping",
                old.dir
            ));
        }
    }
    None
}

/// The first box other than `except` that already holds the collection `key`: a folder
/// `docs/boxes/<box>/<key>` with a readme. `None` when no box does.
fn box_holding(text_files: &BTreeMap<String, String>, key: &str, except: &str) -> Option<String> {
    let prefix = format!("{BOXES_DIR}/");
    text_files
        .keys()
        .filter_map(|path| path.strip_prefix(&prefix))
        .filter_map(|rest| rest.split_once('/'))
        .map(|(box_key, _)| box_key)
        .filter(|box_key| *box_key != except)
        .find(|box_key| has_readme(text_files, &format!("{BOXES_DIR}/{box_key}/{key}")))
        .map(str::to_string)
}

/// True when `text_files` holds a readme directly in `dir`.
fn has_readme(text_files: &BTreeMap<String, String>, dir: &str) -> bool {
    let prefix = format!("{dir}/");
    text_files
        .range(prefix.clone()..)
        .take_while(|(p, _)| p.starts_with(&prefix))
        .any(|(p, _)| {
            let rel = &p[prefix.len()..];
            !rel.contains('/') && is_folder_index(rel)
        })
}

/// `path` with the first matching `(old, new)` folder prefix replaced; `None` when none matches.
fn map_path(path: &str, pairs: &[(String, String)]) -> Option<String> {
    pairs.iter().find_map(|(old, new)| {
        if path == old {
            Some(new.clone())
        } else {
            path.strip_prefix(old.as_str())
                .filter(|rest| rest.starts_with('/'))
                .map(|rest| format!("{new}{rest}"))
        }
    })
}

/// The summary of a collection readme: its `summary:` value, trimmed; `None` when there is none.
fn summary_of(readme: &str) -> Option<String> {
    match frontmatter::parse(readme) {
        Ok((Some(fm), _)) => match fm.extra.get("summary") {
            Some(serde_json::Value::String(s)) if !s.trim().is_empty() => {
                Some(s.trim().to_string())
            }
            _ => None,
        },
        _ => None,
    }
}

/// The text of the box readme of `box_key`: `kind: box`, the key with its first letter
/// upper-cased as the title, and `summary` when there is one.
pub(crate) fn box_readme(box_key: &str, summary: Option<String>) -> String {
    let mut chars = box_key.chars();
    let title: String = chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default();
    let mut fm = Frontmatter {
        kind: Some("box".to_string()),
        title: Some(title.clone()),
        ..Frontmatter::default()
    };
    if let Some(s) = summary {
        fm.extra
            .insert("summary".to_string(), serde_json::Value::String(s));
    }
    frontmatter::write(&fm, &format!("\n# {title}\n"))
}

/// Rewrite the citations of `text`, the file at `from` that will sit at `to`: the body only. A
/// citation in the frontmatter goes to `by_hand` as `to:line`. A relative link that the move
/// breaks, because its file or its target moves, is rewritten to the place its target lands, from
/// the place the file lands. Returns the new text and the count of citations rewritten.
fn rewrite_text(
    rewriter: &Rewriter,
    paths: &[(String, String)],
    from: &str,
    to: &str,
    text: &str,
    by_hand: &mut Vec<(String, String)>,
) -> (String, usize) {
    let body_start = front(text).map_or(0, |f| f.body);
    let (head, body) = text.split_at(body_start);
    for (i, line) in head.split_inclusive('\n').enumerate() {
        if rewriter.rewrite(line).1 > 0 {
            by_hand.push((format!("{to}:{}", i + 1), "in frontmatter".to_string()));
        }
    }
    // The fixes are applied from the end of the body, so each offset stays where `link_targets` put it.
    let mut fixed = body.to_string();
    let mut links = 0;
    for (offset, target) in link_targets(body).into_iter().rev() {
        if let Some(new_target) = fixed_relative_link(rewriter, paths, from, to, target) {
            fixed.replace_range(offset..offset + target.len(), &new_target);
            links += 1;
        }
    }
    let (new_body, count) = rewriter.rewrite(&fixed);
    (format!("{head}{new_body}"), count + links)
}

/// The text of the file at `from` that now sits at `to`, with each relative link that the move breaks
/// pointed at the place its target is, from the place the file landed: the repair `box mv`, promote
/// and repoint make when a file moves ([`rewrite_text`] with nothing else moving). A `#fragment` stays,
/// a URL, an anchor and an absolute path are left alone, and so is the frontmatter. Returns the new
/// text and the count of links rewritten; a move within one folder rewrites none.
pub(crate) fn rewrite_relative_links(text: &str, from: &str, to: &str) -> (String, usize) {
    rewrite_text(
        &Rewriter::new(&[], &[]),
        &[],
        from,
        to,
        text,
        &mut Vec::new(),
    )
}

/// What [`rewrite_moved_path`] did to one file.
pub(crate) struct MovedPathRewrite {
    /// The text with the body rewritten and every frontmatter byte kept.
    pub text: String,
    /// The citations and relative links rewritten in the body.
    pub count: usize,
    /// The 1-based lines of the frontmatter that name the old path (left as they are).
    pub frontmatter_lines: Vec<usize>,
}

/// The text of `file`, a document other than the moved one, with each citation of the old path
/// `old` and each relative link to it pointed at `new`: a path citation (`docs/a/x.md`) and a
/// relative link (`../a/x.md`, from the folder of `file`) both. A `#fragment` stays; a URL, an
/// anchor and an absolute path are left alone, and so is the frontmatter, whose lines that name
/// `old` are listed.
pub(crate) fn rewrite_moved_path(text: &str, file: &str, old: &str, new: &str) -> MovedPathRewrite {
    let paths = [(old.to_string(), new.to_string())];
    let mut by_hand = Vec::new();
    let (text, count) = rewrite_text(
        &Rewriter::new(&paths, &[]),
        &paths,
        file,
        file,
        text,
        &mut by_hand,
    );
    let frontmatter_lines = by_hand
        .iter()
        .filter_map(|(at, _)| at.rsplit_once(':')?.1.parse().ok())
        .collect();
    MovedPathRewrite {
        text,
        count,
        frontmatter_lines,
    }
}

/// The target of every inline link `](target)` and every reference definition `[id]: target` of
/// `body`, with its byte offset.
fn link_targets(body: &str) -> Vec<(usize, &str)> {
    static INLINE: OnceLock<Regex> = OnceLock::new();
    static DEFINITION: OnceLock<Regex> = OnceLock::new();
    let inline = INLINE.get_or_init(|| Regex::new(r"\]\(\s*<?([^)\s>]+)").expect("valid regex"));
    let definition = DEFINITION.get_or_init(|| {
        Regex::new(r"(?m)^ {0,3}\[[^\]\n]+\]:[ \t]*<?([^\s>]+)").expect("valid regex")
    });
    let mut out: Vec<(usize, &str)> = inline
        .captures_iter(body)
        .chain(definition.captures_iter(body))
        .filter_map(|c| c.get(1))
        .map(|m| (m.start(), m.as_str()))
        .collect();
    out.sort();
    out
}

/// The new text of the relative link `target` in the file at `from`, which moves to `to`, when the
/// move breaks it: the link points somewhere else after the move than the place its old target
/// moves to. The new text is the path from the folder of `to` to that place, with a `#fragment`
/// or `?query` and a trailing `/` kept. `None` when the link holds. A target the rewriter changes
/// is a repository path, not a relative link; a URL, an anchor and an absolute path are left alone.
fn fixed_relative_link(
    rewriter: &Rewriter,
    paths: &[(String, String)],
    from: &str,
    to: &str,
    target: &str,
) -> Option<String> {
    if target.starts_with(['#', '/']) || target.contains("://") || target.starts_with("mailto:") {
        return None;
    }
    let base = target.split(['#', '?']).next().unwrap_or_default();
    if base.is_empty() || rewriter.rewrite(base).1 > 0 {
        return None;
    }
    let (Some(old_target), Some(new_target)) =
        (resolve(parent(from), base), resolve(parent(to), base))
    else {
        return None;
    };
    let expected = map_path(&old_target, paths).unwrap_or(old_target);
    if expected == new_target {
        return None;
    }
    let mut fixed = relative_to(parent(to), &expected);
    if base.ends_with('/') && !fixed.ends_with('/') {
        fixed.push('/');
    }
    fixed.push_str(&target[base.len()..]);
    Some(fixed)
}

/// The path from the folder `dir` to `path`, both repo-relative: `..` for each folder of `dir` that
/// `path` is not below, then the rest of `path`; `.` when they are the same folder.
fn relative_to(dir: &str, path: &str) -> String {
    let dir: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect();
    let path: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let shared = dir.iter().zip(&path).take_while(|(a, b)| a == b).count();
    let mut parts: Vec<&str> = vec![".."; dir.len() - shared];
    parts.extend(&path[shared..]);
    if parts.is_empty() {
        ".".to_string()
    } else {
        parts.join("/")
    }
}

/// The folder of a repo-relative path; `""` at the root.
fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// `target` read from the folder `dir`, with `.` and `..` resolved; `None` when it climbs above
/// the repository root.
fn resolve(dir: &str, target: &str) -> Option<String> {
    let mut parts: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect();
    for seg in target.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            name => parts.push(name),
        }
    }
    Some(parts.join("/"))
}

/// Rewrite old paths and old collection keys in `text`, in one pass.
///
/// - A path `old` (a folder, no trailing `/`) becomes `new` where it stands as a whole folder: the
///   character before is not a name character (`[A-Za-z0-9_-]`, any Unicode letter or digit too),
///   and the character after is none (the end), `/`, whitespace, a quote, `)`, `` ` ``, `]`, `:`,
///   `#` or other punctuation that is not `-` or `_`. A `.` counts only when no letter or digit
///   follows it: `bugs.` ends a sentence, `bugs.md` is another name. A path that already reads as
///   the `new` form of any pair is left whole, so a second pass changes nothing even where a `new`
///   starts with an `old` (`scripts/runtime/residuals` is not read as `scripts/runtime` + more).
///   Paths match everywhere, fenced blocks included.
/// - A key `old` becomes `new` only right after `[[`, as the whole token: followed by `]]`, `#`,
///   `:` or `|`.
///
/// Returns the new text and the count of rewritten citations.
pub fn rewrite_citations(
    text: &str,
    paths: &[(String, String)],
    keys: &[(String, String)],
) -> (String, usize) {
    Rewriter::new(paths, keys).rewrite(text)
}

/// What [`rewrite_body`] found in one text.
pub(crate) struct BodyRewrite {
    /// The text with its body rewritten and every frontmatter byte kept.
    pub text: String,
    /// The citations rewritten in the body.
    pub count: usize,
    /// The 1-based lines of the frontmatter that name an old path or key (left as they are).
    pub frontmatter_lines: Vec<usize>,
}

/// [`rewrite_citations`] on the body of `text` only: a frontmatter is never rewritten (a splice
/// keeps its bytes), and the lines of it that name an old path or key are listed.
pub(crate) fn rewrite_body(
    text: &str,
    paths: &[(String, String)],
    keys: &[(String, String)],
) -> BodyRewrite {
    let rewriter = Rewriter::new(paths, keys);
    let body_start = front(text).map_or(0, |f| f.body);
    let (head, body) = text.split_at(body_start);
    let frontmatter_lines = head
        .split_inclusive('\n')
        .enumerate()
        .filter(|(_, line)| rewriter.rewrite(line).1 > 0)
        .map(|(i, _)| i + 1)
        .collect();
    let (new_body, count) = rewriter.rewrite(body);
    BodyRewrite {
        text: format!("{head}{new_body}"),
        count,
        frontmatter_lines,
    }
}

/// The compiled form of [`rewrite_citations`]: build once, rewrite many texts.
struct Rewriter {
    /// `(old, new)`, the longest `old` first, so of two that start at one place the longer wins.
    paths: Vec<(String, String)>,
    keys: Vec<(String, String)>,
    /// Finds the next place a path or a `[[` starts; the neighbours are checked by hand, since the
    /// `regex` crate has no look-around.
    starts: Option<Regex>,
}

/// What [`Rewriter::hit`] finds at a place.
enum Hit<'r> {
    /// Replace `len` bytes after the first `lead` bytes with `new`.
    Replace {
        lead: usize,
        len: usize,
        new: &'r str,
    },
    /// A path already in its new form, `len` bytes long: leave it.
    Leave(usize),
}

impl Rewriter {
    fn new(paths: &[(String, String)], keys: &[(String, String)]) -> Rewriter {
        let longest_first = |list: &[(String, String)]| {
            let mut list: Vec<(String, String)> = list
                .iter()
                .filter(|(old, _)| !old.is_empty())
                .cloned()
                .collect();
            list.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.0.cmp(&b.0)));
            list
        };
        let paths = longest_first(paths);
        let keys = longest_first(keys);
        let mut alternatives: Vec<String> =
            paths.iter().map(|(old, _)| regex::escape(old)).collect();
        if !keys.is_empty() {
            alternatives.push(regex::escape("[["));
        }
        let starts = (!alternatives.is_empty())
            .then(|| Regex::new(&alternatives.join("|")).expect("escaped alternatives"));
        Rewriter {
            paths,
            keys,
            starts,
        }
    }

    fn rewrite(&self, text: &str) -> (String, usize) {
        let Some(starts) = &self.starts else {
            return (text.to_string(), 0);
        };
        let mut out = String::with_capacity(text.len());
        let mut copied = 0;
        let mut count = 0;
        let mut pos = 0;
        while let Some(m) = starts.find_at(text, pos) {
            let at = m.start();
            match self.hit(text, at) {
                Some(Hit::Replace { lead, len, new }) => {
                    // `lead` bytes (the `[[` of a key) stay as they are.
                    out.push_str(&text[copied..at + lead]);
                    out.push_str(new);
                    count += 1;
                    pos = at + lead + len;
                    copied = pos;
                }
                // A path in its new form: step over all of it.
                Some(Hit::Leave(len)) => pos = at + len,
                // Try the next character: another, shorter path may start inside this match.
                None => pos = at + text[at..].chars().next().map_or(1, char::len_utf8),
            }
        }
        out.push_str(&text[copied..]);
        (out, count)
    }

    /// What starts at `at`: a citation to replace, a path already in the new form of any pair (left
    /// whole, so a pair whose `old` is a prefix of it cannot nest it again), or nothing.
    fn hit(&self, text: &str, at: usize) -> Option<Hit<'_>> {
        let rest = &text[at..];
        if let Some(inner) = rest.strip_prefix("[[") {
            return self.keys.iter().find_map(|(old, new)| {
                let after = inner.strip_prefix(old.as_str())?;
                (after.starts_with("]]") || after.starts_with(['#', ':', '|'])).then_some(
                    Hit::Replace {
                        lead: 2,
                        len: old.len(),
                        new: new.as_str(),
                    },
                )
            });
        }
        if text[..at].chars().next_back().is_some_and(is_name_char) {
            return None;
        }
        let already_new = self
            .paths
            .iter()
            .map(|(_, new)| new)
            .filter(|new| rest.starts_with(new.as_str()) && ends_a_folder(&rest[new.len()..]))
            .map(|new| new.len())
            .max();
        if let Some(len) = already_new {
            return Some(Hit::Leave(len));
        }
        self.paths.iter().find_map(|(old, new)| {
            (rest.starts_with(old.as_str()) && ends_a_folder(&rest[old.len()..])).then_some(
                Hit::Replace {
                    lead: 0,
                    len: old.len(),
                    new: new.as_str(),
                },
            )
        })
    }
}

/// A character that continues a name: a letter, a digit, `_` or `-`.
fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '-'
}

/// True when `after`, the text right after a path, starts with no character that would continue
/// the folder name. A `.` continues it when a letter or digit follows (`bugs.md`).
fn ends_a_folder(after: &str) -> bool {
    let mut chars = after.chars();
    match chars.next() {
        None => true,
        Some('.') => !chars.next().is_some_and(char::is_alphanumeric),
        Some(c) => !is_name_char(c),
    }
}

/// The frontmatter block of a text: the byte range of each line between the delimiters (line end
/// included), where the closing delimiter starts and where the body starts.
struct Front {
    lines: Vec<(usize, usize)>,
    close: usize,
    body: usize,
    eol: &'static str,
}

/// The frontmatter of `text`, read the way `frontmatter::parse` reads it; `None` when the text
/// has no closed frontmatter.
fn front(text: &str) -> Option<Front> {
    let (open, eol) = if text.starts_with("---\r\n") {
        (5, "\r\n")
    } else if text.starts_with("---\n") {
        (4, "\n")
    } else {
        return None;
    };
    let mut lines = Vec::new();
    let mut idx = open;
    for line in text[open..].split_inclusive('\n') {
        if line.trim_end_matches(['\r', '\n']) == "---" {
            return Some(Front {
                lines,
                close: idx,
                body: idx + line.len(),
                eol,
            });
        }
        lines.push((idx, idx + line.len()));
        idx += line.len();
    }
    None
}

/// The line index and the value of the top-level `key:` line of the frontmatter `f` of `text`.
fn top_value<'t>(text: &'t str, f: &Front, key: &str) -> Option<(usize, &'t str)> {
    f.lines.iter().enumerate().find_map(|(i, &(start, end))| {
        let line = text[start..end].trim_end_matches(['\r', '\n']);
        line.strip_prefix(key)
            .and_then(|rest| rest.strip_prefix(':'))
            .map(|value| (i, value.trim()))
    })
}

/// `text` with `line` spliced into its frontmatter `f`, every other byte kept: after the top-level
/// `after:` line and the lines that continue its value (indented ones, and blank ones an indented
/// line follows), or before the closing delimiter
/// when there is no such line. The new line ends the way the frontmatter's lines end.
fn insert_line(text: &str, f: &Front, after: Option<&str>, line: &str) -> String {
    let at = match after.and_then(|key| top_value(text, f, key)) {
        Some((i, _)) => {
            let indented = |j: usize| {
                f.lines
                    .get(j)
                    .is_some_and(|&(start, _)| text[start..].starts_with([' ', '\t']))
            };
            let blank = |j: usize| {
                f.lines.get(j).is_some_and(|&(start, end)| {
                    text[start..end].trim_end_matches(['\r', '\n']).is_empty()
                })
            };
            // The lines that continue the value: indented ones, and blank ones an indented line
            // follows (a blank line inside a block scalar).
            let mut last = i;
            loop {
                if indented(last + 1) {
                    last += 1;
                    continue;
                }
                let mut k = last + 1;
                while blank(k) {
                    k += 1;
                }
                if k > last + 1 && indented(k) {
                    last = k;
                    continue;
                }
                break;
            }
            f.lines[last].1
        }
        None => f.close,
    };
    format!("{}{line}{}{}", &text[..at], f.eol, &text[at..])
}

/// `text` with the top-level frontmatter line `line` spliced in before the closing delimiter,
/// every other byte kept; `None` when the text has no closed frontmatter.
pub(crate) fn append_frontmatter_line(text: &str, line: &str) -> Option<String> {
    let f = front(text)?;
    Some(insert_line(text, &f, None, line))
}
