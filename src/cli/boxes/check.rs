//! `codescout box <key> check`: what is wrong in the box's collection folder, then the box's own
//! `check.py`.
//!
//! The report comes first and the box's script second: its output follows the findings on the
//! same stdout and stderr. A check never commits, so it goes through [`run_verb`], not
//! `run_and_commit`.
//!
//! Exit codes: `0` nothing found and `check.py` (if any) exited `0`; `1` findings exist; the
//! `check.py` code when it is not `0`; `2` not shown (no such box) or not done (`check.py` could
//! not start). A `check.py` that exits 1 or 2 cannot be told apart from "findings" or from a
//! refusal. The scope is the whole collection folder, `archive/` included: an archived entry whose
//! log disagrees with its status is reported. Beyond the folder, the check reads the documents of
//! other repositories that the live entries cite (`[[repo/key]]`, `[[repo/key:TOKEN]]`), read-only:
//! it writes nothing there. An entry file that cannot be read does not stop the
//! check: the rest of the box is checked, and each unread file is a finding (exit 1). A readme body
//! above 2,000 bytes is a finding too. So is a box keyed `help`, `new`, `decisions`, `timeline` or
//! `scratch`, but only `findings()` and `check_box()` show it: the binary answers `codescout box
//! <that key>` before it looks up a box, so no command line reaches `check` of a box with such a key.
//! With
//! `--json`, the script's stdout goes to stderr so stdout stays one JSON document.

use anyhow::{anyhow, Result};
use serde_json::json;
use std::io::Write;
use std::path::{Path, PathBuf};

use super::batch::BATCH_DIR;
use super::files::file_report;
use super::judge::judge_box;
use super::names::{box_shadowed, box_verbs, script, shadowed, target_name, verbs};
use super::new::RESERVED_KEYS;
use super::read::{clipped, clipped_to, flattened, unread_json, UNREAD_PATH_CLIP};
use super::readme::{self, README_BODY_BUDGET, README_NOTE_AT};
use super::run_verb::{run_verb_with, NotDone};
use super::script_index;
use super::{not_done, Outcome};
use crate::cli::hot_view::one_line;
use crate::cli::tee::Sink;
use crate::librarian::derived::foreign::{judge, resolve_repo, Resolved, Verdict};
use crate::librarian::identity::grammar::{self, Reference};
use crate::librarian::identity::key::Key;
use crate::librarian::identity::repo_name::{self, RepoName};
use crate::librarian::kg::repo_graph::RepoGraph;
use crate::librarian::lifecycle::address::Address;
use crate::librarian::lifecycle::box_folder::{collection_addresses, has_readme};
use crate::librarian::lifecycle::collection::{
    load_collection_lenient, resolve, LoadedCollection, Unread,
};
use crate::librarian::lifecycle::entry::class_of;
use crate::librarian::lifecycle::layout::{BOXES_DIR, RESERVED_SEGMENTS, SCRIPTS_FOLDER};
use crate::librarian::lifecycle::log::log_disagreement;
use crate::librarian::lifecycle::refs::{evaluate, schema_problems, RefProblem, Targets};
use crate::librarian::lifecycle::relations::relation_labels;
use crate::librarian::lifecycle::schema::{CollectionSchema, FieldType, StatusClass};
use crate::librarian::lifecycle::timeline::load::hash_in_worktree;
use crate::librarian::lifecycle::timeline::{anchor_reasons, Reason};
use crate::librarian::lifecycle::write::{split_sections, Sections};
use crate::librarian::text::link_text::RELATIONS_HEADING;
use crate::librarian::tools::create_lifecycle::collection_above;
use crate::librarian::workspace::{self, WorkspaceConfig};
use crate::librarian::LibrarianEnv;
use crate::markdown::frontmatter;

/// The status `promote` writes, and the label of the line that names where the entry went.
const PROMOTED: &str = "promoted";
const PROMOTED_TO: &str = "Promoted to";

/// What the check found in the collection folder and among the box's scripts, and in the decisions
/// of the box (judged against the working tree and the documents they cite).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Findings {
    /// The collection checked.
    pub address: Address,
    /// The first line of the report: the box and what the check covers.
    pub scope: String,
    /// Tree problems: a file the lifecycle tree could not place, parse or validate. A box with
    /// judged entries whose documents could not be listed or read also has one line here, saying
    /// that its entries were not judged.
    pub problems: Vec<String>,
    /// `<entry path>: <complaint>` for each entry (archived ones included) whose log ends at another status.
    pub log_disagreements: Vec<String>,
    /// The repo-relative scripts of the collection that never run because a core verb, or a natural
    /// verb of its types, has their name.
    pub shadowed: Vec<String>,
    /// The repo-relative scripts of the whole box (`docs/boxes/<box>/scripts/`) that never run
    /// because a core verb has their name (`check.py` included), or a natural verb of a box of one
    /// typed collection.
    pub box_shadowed: Vec<String>,
    /// The own verbs of the collection whose name a verb of the whole box also has: at the box key
    /// the box verb runs, so this one runs only at the address.
    pub hidden_by_box_verb: Vec<String>,
    /// The drift between `scripts/index.md` and the non-verb scripts of the collection
    /// ([`script_index::problems`]).
    pub scripts_index: Vec<String>,
    /// The entry files the check could not read. The rest of the box is still checked; a box with
    /// an unread file is incomplete, so each is a finding. The text report says
    /// `<path>: not read: <reason>`; `--json` gives `{path, reason}`, as `list` does.
    pub unread: Vec<Unread>,
    /// `<entry path>: supersedes [[<target>]], which is still in force; run <the close command>`
    /// for each decision of this box with a `**Supersedes:**` line whose target is a decision still
    /// in force (the supersession was written by hand and the old decision was not closed). Only a
    /// decision supersedes.
    pub supersedes_target_live: Vec<String>,
    /// `<entry path>: suspect: <reasons>` for each judged entry of this box in force that is suspect.
    pub suspect: Vec<String>,
    /// The repo-relative readme file whose body [`readme_over_budget`](Self::readme_over_budget)
    /// measured; empty when the box has no readable readme to measure.
    pub readme_path: String,
    /// The bytes of the readme body when they are above [`README_BODY_BUDGET`], else `None`. See
    /// [`readme::served`] for the span.
    pub readme_over_budget: Option<usize>,
    /// The template whose sections the readme inherits and the bytes they add to the body; `None`
    /// when it inherits nothing.
    pub readme_inherited: Option<(String, usize)>,
    /// The bytes of the readme body, whatever their number; `None` when the box has no readable
    /// readme. `--json` carries it as `readme_bytes`.
    pub readme_bytes: Option<usize>,
    /// The box's key when it is one of [`RESERVED_KEYS`]: `at`, `flush`, `help`, `new`, `decisions`,
    /// `timeline`, `target`, `relayout`, `merge-entry`, `scratch` (the binary answers `codescout box <that key>` before it looks
    /// up a box, so no command line reaches `check` of such a box) or `batched` (no command of the
    /// binary answers it, so `codescout box batched check` does reach the box, but the box's state
    /// folder `.codescout/box/state/batched/` is the folder of the batched records).
    pub reserved_key: Option<String>,
    /// The key of each entry (archived ones included) whose status is `promoted` and whose text has
    /// no `**Promoted to:**` line. The label counts, not its value: a file path is a target too.
    pub promoted_without_target: Vec<String>,
    /// The key of each open entry whose body is still the `## Entry template` of the readme: an `add`
    /// with no body files it, and nobody filled it. See [`unfilled_template`].
    pub unfilled_template: Vec<String>,
    /// What is worth saying and is not a finding: it does not change the exit code.
    pub notes: Vec<String>,
    /// One line for each set of tags that differ only in spelling (case, `-`, `_`, `/` or one
    /// trailing `s`): `tags 'a' and 'b' differ only in spelling; keep one`. The tags of every entry
    /// of the folder count, archived ones included.
    pub tag_drift: Vec<String>,
    /// The file problems of the box (see [`file_report`]): a `files/<name>/` folder with no entry, a
    /// `files/…` link of a live entry that is not on disk, and a `.hidden/` folder git does not
    /// ignore. The notes of the files (a `.hidden/…` link not on this machine, a committed file over
    /// 5 MB) are in `notes`.
    pub files: Vec<String>,
    /// The `ref` problems of the collection (see [`ref_findings`]): a `ref` field of the readme whose
    /// `to` does not load or whose `status` names a status the target does not declare (one line
    /// per field), and a `ref` value of a live entry that no longer holds, `<entry path>: <problem>`.
    pub refs: Vec<String>,
    /// What the layout of the box folders forbids (see [`layout_findings`]): a collection inside a
    /// collection, two collections that share a readme key, and a readme in a folder named `files`
    /// or `scripts` above the collection.
    pub layout: Vec<String>,
    /// The citations of another repository in the live entries (see [`cross_repo_findings`]) that
    /// name a repository no checkout declares, a key or a token that the index of that repository
    /// does not hold at its `HEAD`, or a key or a token that two documents hold in an index at its
    /// `HEAD`, one line each:
    /// `<entry path>:<line>: [[<repo>/<key>]] <what>`. A citation that could not be checked is a
    /// note, one per repository and reason.
    pub cross_repo: Vec<String>,
    /// Rendered one-line Knowledge Graph Datalog findings (`FailureWitness::to_string()`).
    pub graph: Vec<String>,
    /// Structured Rattle-style [`crate::librarian::kg::witness::FailureWitness`] records for `--json`.
    pub graph_witnesses: Vec<crate::librarian::kg::witness::FailureWitness>,
}

impl Findings {
    /// No finding. The `notes` are not findings and do not count.
    pub fn is_empty(&self) -> bool {
        self.problems.is_empty()
            && self.log_disagreements.is_empty()
            && self.shadowed.is_empty()
            && self.box_shadowed.is_empty()
            && self.hidden_by_box_verb.is_empty()
            && self.scripts_index.is_empty()
            && self.unread.is_empty()
            && self.supersedes_target_live.is_empty()
            && self.suspect.is_empty()
            && self.readme_over_budget.is_none()
            && self.reserved_key.is_none()
            && self.tag_drift.is_empty()
            && self.promoted_without_target.is_empty()
            && self.unfilled_template.is_empty()
            && self.files.is_empty()
            && self.refs.is_empty()
            && self.layout.is_empty()
            && self.cross_repo.is_empty()
            && self.graph.is_empty()
    }
}

/// What two spellings of one tag share: lower case, no `-`, `_` or `/`, one trailing `s` dropped.
fn tag_key(tag: &str) -> String {
    let key: String = tag
        .to_lowercase()
        .chars()
        .filter(|c| !matches!(c, '-' | '_' | '/'))
        .collect();
    match key.strip_suffix('s') {
        Some(stem) if !stem.is_empty() => stem.to_string(),
        _ => key,
    }
}

/// The lines of [`Findings::tag_drift`] for the tags `tags` (repeats do not matter): one for each
/// group of two or more spellings that share a [`tag_key`], in the order of the key.
fn tag_drift<'a>(tags: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut groups: std::collections::BTreeMap<String, std::collections::BTreeSet<&str>> =
        std::collections::BTreeMap::new();
    for tag in tags {
        groups.entry(tag_key(tag)).or_default().insert(tag);
    }
    groups
        .into_values()
        .filter(|spellings| spellings.len() > 1)
        .map(|spellings| {
            let names: Vec<String> = spellings.iter().map(|s| format!("'{s}'")).collect();
            format!(
                "tags {} differ only in spelling; keep one",
                names.join(" and ")
            )
        })
        .collect()
}

/// The key of each entry of the collection (archived ones included) whose status is `promoted` and
/// whose text has no `**Promoted to:**` line (D2 of the box lifetimes design). An entry file that
/// cannot be read is already an `unread` finding, so it is skipped here.
fn promoted_without_target(root: &Path, loaded: &LoadedCollection) -> Vec<String> {
    loaded
        .tree
        .collections
        .iter()
        .filter(|c| c.dir == loaded.dir)
        .flat_map(|c| &c.entries)
        .filter(|e| e.meta.status == PROMOTED)
        .filter(|e| {
            std::fs::read_to_string(root.join(&e.rel_path))
                .map(|text| !relation_labels(&text).values().any(|l| l == PROMOTED_TO))
                .unwrap_or(false)
        })
        .map(|e| e.key.to_string())
        .collect()
}

/// The command that fills the entry `entry` of the collection `key`, and what it also takes away: an
/// `edit` of the body writes the text it is given and nothing else.
pub(super) fn fill_hint(key: &str, entry: &str) -> String {
    format!(
        "`{} {key} edit {entry} --text body -` replaces the whole body, a `## Relations` section too",
        super::box_command()
    )
}

/// `body` cut in its sections without `## Relations`, which an `add` with a relation puts after the
/// template. The cut drops the blank lines around a section and the kind of line end: the write puts
/// a line break around the template, and a checkout may turn `\n` into `\r\n`.
fn without_relations(body: &str) -> Sections {
    let mut cut = split_sections(body.trim());
    cut.sections
        .retain(|s| s.heading_line.trim_end() != RELATIONS_HEADING);
    cut
}

/// The key of each entry of the collection that is live and of an open-class status, and whose body,
/// its relations left out ([`without_relations`]), is still the readme's `## Entry template`. A file
/// that cannot be read is an `unread` finding, so it is skipped here.
fn unfilled_template(root: &Path, loaded: &LoadedCollection) -> Vec<String> {
    let Some(template) = loaded.template.as_deref().map(without_relations) else {
        return Vec::new();
    };
    let holds_template = |rel_path: &str| {
        std::fs::read_to_string(root.join(rel_path)).is_ok_and(|text| {
            frontmatter::parse(&text).is_ok_and(|(_, body)| without_relations(body) == template)
        })
    };
    loaded
        .node()
        .entries
        .iter()
        .filter(|e| {
            !e.archived
                && class_of(loaded.schema(), &e.meta) == Some(StatusClass::Open)
                && holds_template(&e.rel_path)
        })
        .map(|e| e.key.to_string())
        .collect()
}

/// How many paths of one entry a note names before it counts the rest.
const OUTSIDE_NAMED: usize = 3;

/// The paths of `text` outside the repository that a session leaves behind: below a user's
/// `.cache`, `/tmp`, `/var/tmp` or `/dev/shm`, in the order they appear, each once. The character
/// before a path is not part of a longer path (`docs/tmp/x` is no `/tmp/x`), and the punctuation
/// that ends a sentence is not part of it.
fn outside_paths(text: &str) -> Vec<String> {
    static PATH: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = PATH.get_or_init(|| {
        regex::Regex::new(
            r#"(?:^|[^A-Za-z0-9_./~-])((?:(?:~|/home/[A-Za-z0-9._-]+)/\.cache/|/tmp/|/var/tmp/|/dev/shm/)[^\s`)"'<>\]]+)"#,
        )
        .expect("valid regex")
    });
    let mut found: Vec<String> = Vec::new();
    for caps in re.captures_iter(text) {
        let path = caps[1].trim_end_matches(['.', ',', ';', ':']);
        if !found.iter().any(|p| p == path) {
            found.push(path.to_string());
        }
    }
    found
}

/// Whether the outside path `path` (`~/` is the home of `home`) is on this machine.
fn outside_path_exists(path: &str, home: Option<&Path>) -> bool {
    match (path.strip_prefix("~/"), home) {
        (Some(rest), Some(home)) => home.join(rest).exists(),
        (Some(_), None) => false,
        (None, _) => Path::new(path).exists(),
    }
}

/// One note for each entry of `loaded` that cites a path outside the repository: the evidence of a
/// session scratchpad or `/tmp` is lost with the machine's cleanup, so the note says which paths are
/// gone and names the remedy. A note, not a finding: a path quoted as an example is read the same.
fn outside_evidence(root: &Path, loaded: &LoadedCollection) -> Vec<String> {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    loaded
        .tree
        .collections
        .iter()
        .filter(|c| c.dir == loaded.dir)
        .flat_map(|c| &c.entries)
        .filter_map(|e| {
            let text = std::fs::read_to_string(root.join(&e.rel_path)).ok()?;
            let paths = outside_paths(&text);
            if paths.is_empty() {
                return None;
            }
            let alive = paths
                .iter()
                .any(|p| outside_path_exists(p, home.as_deref()));
            let shown: Vec<String> = paths
                .iter()
                .take(OUTSIDE_NAMED)
                .map(|p| {
                    let state = if outside_path_exists(p, home.as_deref()) {
                        "on this machine only"
                    } else {
                        "gone"
                    };
                    format!("{p} ({state})")
                })
                .collect();
            let more = match paths.len().saturating_sub(OUTSIDE_NAMED) {
                0 => String::new(),
                n => format!(" and {n} more"),
            };
            let remedy = if alive {
                format!(
                    "keep what must stay with `{} {} edit {} --attach <path>` (`--hidden` when it must not be committed)",
                    super::box_command(), loaded.address, e.key
                )
            } else {
                "the files are gone: say in the entry what they held".to_string()
            };
            Some(format!(
                "{}: cites {} outside the repository: {}{more}; {remedy}",
                e.rel_path,
                if paths.len() == 1 { "a path" } else { "paths" },
                shown.join(", "),
            ))
        })
        .collect()
}

/// The readme findings about `judged_kinds`: a kind that `anchored_kinds` does not list cannot be
/// judged, and a box that judges a kind but declares neither ending status keeps every entry in
/// force. A box that sets no `judged_kinds` has none.
fn judged_kind_problems(schema: &CollectionSchema) -> Vec<String> {
    let mut problems: Vec<String> = schema
        .unjudgeable()
        .into_iter()
        .map(|kind| {
            format!(
                "judged_kinds lists `{kind}`, which anchored_kinds does not list: the box cannot judge it; add it to anchored_kinds or remove it"
            )
        })
        .collect();
    let ends = ["superseded", "dropped"]
        .iter()
        .any(|status| schema.statuses.contains_key(*status));
    let judged = schema.judged();
    if !schema.judged_kinds.is_empty() && !judged.is_empty() && !ends {
        problems.push(format!(
            "the box judges {} but declares neither `superseded` nor `dropped` among its statuses: no entry ever leaves force",
            judged.join(", ")
        ));
    }
    problems
}

/// The readme finding about `shared_anchor_kinds`: a kind that `anchored_kinds` does not list holds
/// no anchor, so naming it there does nothing.
fn shared_kind_problems(schema: &CollectionSchema) -> Vec<String> {
    let anchored = schema.anchored();
    schema
        .shared_anchor_kinds
        .iter()
        .filter(|kind| !anchored.contains(&kind.as_str()))
        .map(|kind| {
            format!(
                "shared_anchor_kinds lists `{kind}`, which anchored_kinds does not list: the entry holds no anchor to share; add it to anchored_kinds or remove it"
            )
        })
        .collect()
}

/// The live entries of a kind that the box anchors and does not judge (a bug) whose anchor target is
/// gone: `<entry path>: anchor <target> is gone: <why>`. A change of the target is not a finding for
/// such an entry, only a target that no longer exists, so a rename shows up and is re-anchored.
fn gone_anchor_problems(root: &Path, loaded: &LoadedCollection) -> Vec<String> {
    let schema = loaded.schema();
    let judged = schema.judged();
    let watched: Vec<&str> = schema
        .anchored()
        .into_iter()
        .filter(|kind| !judged.contains(kind))
        .collect();
    loaded
        .node()
        .entries
        .iter()
        .filter(|e| {
            !e.archived
                && watched.contains(&e.meta.entry_kind.as_str())
                && schema.statuses.get(&e.meta.status) != Some(&StatusClass::Terminal)
        })
        .flat_map(|e| {
            anchor_reasons(&e.meta, &|target| hash_in_worktree(root, target))
                .into_iter()
                .filter(|reason| matches!(reason, Reason::AnchorGone { .. }))
                .map(move |reason| format!("{}: {reason}", e.rel_path))
        })
        .collect()
}

/// The own verbs of the collection `address` whose name a verb of its whole box also has, sorted:
/// `codescout box <box> <verb>` runs the box verb, so this one runs only at the address.
fn hidden_by_box_verb(root: &Path, address: &Address) -> Vec<String> {
    let of_box = box_verbs(root, &address.box_key);
    verbs(root, Some(address))
        .into_iter()
        .filter(|v| of_box.iter().any(|b| b.name == v.name))
        .map(|v| v.name)
        .collect()
}

/// What the layout of the box folders forbids and `box new` and `box mv` refuse, for the collection
/// `address`: a collection inside a collection and two collections that share a readme key (a
/// finding of each collection that is party to it), and a readme in a folder named `files` or
/// `scripts` above `address` (see [`reserved_folders`]).
fn layout_findings(root: &Path, address: &Address) -> Vec<String> {
    let all = collection_addresses(root);
    let mut out = Vec::new();
    for inner in &all {
        if let Some(outer) = collection_above(root, inner) {
            if address == inner || *address == outer {
                out.push(format!(
                    "{inner} is a collection inside the collection {outer}: move it out ({} mv {inner} <box>/<group>/<name>) or make {outer} a group by moving its entries",
                    super::box_command()
                ));
            }
        }
    }
    // `all` is sorted, so `a` comes before `b` in the text.
    for (i, a) in all.iter().enumerate() {
        for b in all[i + 1..]
            .iter()
            .filter(|b| b.readme_key() == a.readme_key())
        {
            if address == a || address == b {
                out.push(format!(
                    "{a} and {b} share the readme key {}: rename one with {} mv",
                    a.readme_key(),
                    super::box_command()
                ));
            }
        }
    }
    out.extend(reserved_folders(root, address));
    out
}

/// A folder named `files` or `scripts` that holds a readme, at any depth, directly in the box or
/// in a group above `address`: the walk of the collections skips it, so what it holds is no
/// collection. The `scripts` folder of the box itself is its verbs folder, and the `files` and
/// `scripts` folders of a collection are its own support folders, so neither is reported.
/// `box mv` cannot move it (a target names no such folder), so the text says to move it by hand.
fn reserved_folders(root: &Path, address: &Address) -> Vec<String> {
    let mut out = Vec::new();
    let mut dir = format!("{BOXES_DIR}/{}", address.box_key);
    let groups = address.collection.segments();
    for (depth, group) in groups.iter().enumerate() {
        // A folder above `address` that holds a readme is a collection (the box readme is no
        // collection readme): its support folders are not wrong.
        if depth > 0 && has_readme(&root.join(&dir)) {
            break;
        }
        for name in RESERVED_SEGMENTS {
            let reserved = format!("{dir}/{name}");
            let box_verbs = depth == 0 && name == SCRIPTS_FOLDER;
            if !box_verbs && holds_readme(&root.join(&reserved)) {
                out.push(format!(
                    "{reserved} uses {name:?}, a folder name reserved for a box's support files: move it by hand"
                ));
            }
        }
        dir = format!("{dir}/{group}");
    }
    out
}

/// Whether `dir` or a folder below it holds a readme.
fn holds_readme(dir: &Path) -> bool {
    has_readme(dir)
        || std::fs::read_dir(dir).is_ok_and(|read| {
            read.flatten()
                .any(|e| e.file_type().is_ok_and(|t| t.is_dir()) && holds_readme(&e.path()))
        })
}

/// The findings for the live collection `key`. The workspace file is read only when an entry cites
/// another repository ([`workspace_from_env`]).
pub fn findings(graph: &RepoGraph, key: &str) -> Result<Findings> {
    findings_with(graph, key, workspace_from_env)
}

/// [`findings`] with the workspace given by `workspace`, called only when an entry cites another
/// repository.
fn findings_with(
    graph: &RepoGraph,
    key: &str,
    workspace: impl FnOnce() -> (WorkspaceConfig, Option<String>),
) -> Result<Findings> {
    let root = graph.root();
    target_name(key).map_err(|e| anyhow!(e))?;
    let loaded = load_collection_lenient(root, key)?;
    let mut problems: Vec<String> = loaded
        .tree
        .problems
        .iter()
        .map(ToString::to_string)
        .collect();
    problems.extend(judged_kind_problems(loaded.schema()));
    problems.extend(shared_kind_problems(loaded.schema()));
    problems.extend(gone_anchor_problems(root, &loaded));
    problems.extend(field_problems(&loaded));
    let log_disagreements = loaded
        .tree
        .collections
        .iter()
        .filter(|c| c.dir == loaded.dir)
        .flat_map(|c| &c.entries)
        .filter_map(|e| {
            log_disagreement(&e.meta.status, &e.meta.log).map(|l| format!("{}: {l}", e.rel_path))
        })
        .collect();
    // The entries the box judges: a box with none reads no repository listing. When the
    // documents cannot be listed or read, the entries are not judged and a finding says so (a
    // check that skipped them would pass them).
    let judged = judge_box(graph, &loaded).unwrap_or_else(|e| {
        problems.push(format!("the entries of this box were not judged: {e}"));
        Vec::new()
    });
    let supersedes_target_live = judged
        .iter()
        .flat_map(|j| {
            j.live_targets.iter().map(move |(target, holder)| {
                format!(
                    "{}: supersedes [[{target}]], which is still in force; run `{} {holder} close {target} superseded`",
                    j.rel_path,
                    super::box_command()
                )
            })
        })
        .collect();
    let suspect = judged
        .iter()
        .filter(|j| !j.reasons.is_empty())
        .map(|j| format!("{}: suspect: {}", j.rel_path, j.reasons.join("; ")))
        .collect();
    let tag_drift = tag_drift(
        loaded
            .tree
            .collections
            .iter()
            .filter(|c| c.dir == loaded.dir)
            .flat_map(|c| &c.entries)
            .flat_map(|e| e.meta.tags.iter().map(String::as_str)),
    );
    let served = readme::served(root, &loaded.dir, loaded.schema().template_with_types());
    let readme_bytes = served.as_ref().map(|s| s.text.len());
    let readme_inherited = served.as_ref().and_then(|s| s.inherited.clone());
    let missing_template = served.as_ref().and_then(|s| s.missing_template.clone());
    let not_inherited = served.as_ref().and_then(|s| s.not_inherited.clone());
    let readme_path = served.map(|s| s.path);
    // A reserved key makes the bare name of a collection unreachable (`codescout box <key>` is the
    // binary's own command) or shares its folder (`batched`): a finding.
    let name = loaded.address.collection.leaf().as_str();
    let reserved_key = RESERVED_KEYS.contains(&name).then(|| name.to_string());
    let mut notes = Vec::new();
    let file_report = file_report(root, &loaded);
    notes.extend(file_report.notes);
    let refs: Vec<String> = ref_findings(root, &loaded, readme_path.as_deref().unwrap_or(""))
        .iter()
        .map(|finding| super::naming_project(finding))
        .collect();
    if let Some(name) = missing_template {
        notes.push(format!(
            "template {name} not found; the readme is read as written"
        ));
    }
    if let Some((name, lacking)) = not_inherited {
        let noun = if lacking.len() == 1 { "type" } else { "types" };
        notes.push(format!(
            "template {name} names {noun} {}, which this box does not hold; its sections are not inherited",
            lacking.join(", ")
        ));
    }
    if let (Some(path), Some(bytes)) = (&readme_path, readme_bytes) {
        if (README_NOTE_AT..=README_BODY_BUDGET).contains(&bytes) {
            notes.push(format!(
                "{path}: the body is {bytes} of {README_BODY_BUDGET} bytes. {}",
                readme::LESSON
            ));
        }
    }
    notes.extend(outside_evidence(root, &loaded));
    let (cross_repo, cross_repo_notes) = cross_repo_findings(root, &loaded, workspace);
    notes.extend(cross_repo_notes);
    let promoted_without_target = promoted_without_target(root, &loaded);
    let unfilled_template = unfilled_template(root, &loaded);
    let graph_witnesses = graph_findings(graph, &loaded);
    let graph: Vec<String> = graph_witnesses.iter().map(ToString::to_string).collect();
    Ok(Findings {
        address: loaded.address.clone(),
        scope: format!(
            "check: {key} ({}). Scope: this collection folder and the names of the box's scripts; for its decisions, the documents they cite in other folders, and the documents of other repositories that its live entries cite, read-only. Not checked: that a `[[key]]` of this repository names an entry; `codescout call librarian '{{\"action\":\"link_scan\"}}'` lists the ones that name none.",
            loaded.dir
        ),
        problems,
        log_disagreements,
        shadowed: shadowed(root, &loaded.address),
        box_shadowed: box_shadowed(root, &loaded.address.box_key),
        hidden_by_box_verb: hidden_by_box_verb(root, &loaded.address),
        scripts_index: script_index::problems(root, &loaded.address),
        unread: loaded.unread,
        supersedes_target_live,
        suspect,
        readme_path: readme_path.unwrap_or_default(),
        readme_over_budget: readme_bytes.filter(|&n| n > README_BODY_BUDGET),
        readme_inherited,
        readme_bytes,
        reserved_key,
        promoted_without_target,
        unfilled_template,
        notes,
        tag_drift,
        files: file_report.findings,
        refs,
        layout: layout_findings(root, &loaded.address),
        cross_repo,
        graph,
        graph_witnesses,
    })
}

/// Evaluate the stratified Knowledge Graph Datalog rules across `root` and return the witnesses
/// involving `loaded`'s entries, each remedy with the `--project` of the call.
fn graph_findings(
    graph: &RepoGraph,
    loaded: &LoadedCollection,
) -> Vec<crate::librarian::kg::witness::FailureWitness> {
    use std::collections::BTreeSet;
    let collection_keys: BTreeSet<String> = loaded
        .node()
        .entries
        .iter()
        .map(|e| e.key.as_str().to_owned())
        .collect();
    if collection_keys.is_empty() {
        return Vec::new();
    }
    graph
        .derived()
        .witnesses
        .iter()
        .filter(|w| w.involves_any(&collection_keys))
        .cloned()
        .map(|mut w| {
            w.remedy = super::naming_project(&w.remedy);
            w
        })
        .collect()
}

/// `<entry path>: <problem>` for each field of an entry of `loaded` that the readme does not
/// declare, whose value does not fit its declared type, or whose tag the readme's `entry_tags` does
/// not list (`validate_entry`).
fn field_problems(loaded: &LoadedCollection) -> Vec<String> {
    use crate::librarian::lifecycle::entry::{validate_entry, EntryProblem};
    loaded
        .node()
        .entries
        .iter()
        .flat_map(|e| {
            validate_entry(loaded.schema(), &e.meta)
                .into_iter()
                .filter(|p| {
                    matches!(
                        p,
                        EntryProblem::FieldType { .. }
                            | EntryProblem::FieldUndeclared(_)
                            | EntryProblem::TagUndeclared { .. }
                    )
                })
                .map(move |p| format!("{}: {p}", e.rel_path))
        })
        .collect()
}

/// The `ref` problems of the collection `loaded`, one line each. The readme is judged once
/// ([`schema_problems`]: `<collection dir>/readme.md: <problem>`), then each live entry (not
/// archived, status class not terminal, as [`file_report`] reads "live") through [`evaluate`] over
/// its fields (`<entry path>: <problem>`). One [`Targets`] serves the run, so each target
/// collection loads once. A collection with no `ref` field loads no other collection.
fn ref_findings(root: &Path, loaded: &LoadedCollection, readme_path: &str) -> Vec<String> {
    let schema = loaded.schema();
    if !schema
        .fields
        .values()
        .any(|ty| matches!(ty, FieldType::Ref { .. }))
    {
        return Vec::new();
    }
    let mut targets = Targets::new();
    let readme = if readme_path.is_empty() {
        format!("{}/readme.md", loaded.dir.trim_matches('/'))
    } else {
        readme_path.to_string()
    };
    let mut lines: Vec<String> = schema_problems(root, schema, &mut targets)
        .iter()
        .map(|p| format!("{readme}: {p}"))
        .collect();
    for entry in loaded.node().entries.iter().filter(|e| !e.archived) {
        if class_of(schema, &entry.meta) == Some(StatusClass::Terminal) {
            continue;
        }
        if let Err(problems) = evaluate(root, schema, &entry.meta.fields, &mut targets) {
            // A problem of the readme is said once, above, not once per entry.
            lines.extend(
                problems
                    .iter()
                    .filter(|p| {
                        !matches!(
                            p,
                            RefProblem::TargetCollection { .. }
                                | RefProblem::StatusUndeclared { .. }
                        )
                    })
                    .map(|p| format!("{}: {p}", entry.rel_path)),
            );
        }
    }
    lines
}

// --- Citations of another repository ------------------------------------------------------------

/// One citation of another repository in a live entry.
struct ForeignCitation {
    /// The entry file that holds the citation.
    rel_path: String,
    /// The 1-indexed line of the citation in that file.
    line: u32,
    /// The repository, the key and the token (when one is cited), as written.
    repo: RepoName,
    key: Key,
    token: Option<String>,
}

/// The findings and the notes of the citations of another repository in the live entries of
/// `loaded` (see [`Findings::cross_repo`]). `workspace` gives the configuration that names the
/// umbrella and the scan folders, and a note when it could not be read; it is called only when such
/// a citation exists, so a collection with none reads no workspace file and no other repository.
fn cross_repo_findings(
    root: &Path,
    loaded: &LoadedCollection,
    workspace: impl FnOnce() -> (WorkspaceConfig, Option<String>),
) -> (Vec<String>, Vec<String>) {
    let citations = foreign_citations(root, loaded);
    if citations.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let (ws, ws_note) = workspace();
    let (findings, notes) = judge_citations(&citations, &mut |name| resolve_repo(root, &ws, name));
    (findings, ws_note.into_iter().chain(notes).collect())
}

/// The workspace configuration the server reads: the file `LIBRARIAN_WORKSPACE` names
/// ([`LibrarianEnv::workspace_from_env`], an empty value included), else the default one
/// ([`load_workspace_for_check`]).
fn workspace_from_env() -> (WorkspaceConfig, Option<String>) {
    load_workspace_for_check(
        LibrarianEnv::workspace_from_env(),
        workspace::default_config_path,
    )
}

/// The workspace file at `explicit`, else at `default`, read with [`workspace::load`] and never
/// created. A file that cannot be read gives the empty configuration and one note, and so does an
/// explicit path with no file. A default file that is absent (or a platform with no default) is
/// no note: a machine with no umbrella is normal.
fn load_workspace_for_check(
    explicit: Option<PathBuf>,
    default: impl FnOnce() -> anyhow::Result<PathBuf>,
) -> (WorkspaceConfig, Option<String>) {
    let path = match explicit {
        Some(path) => path,
        None => match default() {
            Ok(path) if !is_absent(&path) => path,
            _ => return (WorkspaceConfig::default(), None),
        },
    };
    match workspace::load(&path) {
        Ok(ws) => (ws, None),
        Err(e) => (
            WorkspaceConfig::default(),
            Some(format!(
                "workspace.toml not read: {}; checked without an umbrella",
                one_line(&e)
            )),
        ),
    }
}

/// Whether nothing exists at `path`.
fn is_absent(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
}

/// The citations of another repository in the live entries of `loaded` (not archived, status class
/// not terminal, as [`ref_findings`] reads "live"), in entry and line order, taken with
/// [`grammar::extract`]: code, labels and frontmatter hold none. A citation is of another
/// repository when it names one and that name is not the one `.codescout/repo.toml` declares for
/// the repository at `root`. An entry file that cannot be read has none (it is an unread finding).
fn foreign_citations(root: &Path, loaded: &LoadedCollection) -> Vec<ForeignCitation> {
    let own = repo_name::read(root).ok().flatten();
    let schema = loaded.schema();
    let mut out = Vec::new();
    for entry in loaded.node().entries.iter().filter(|e| !e.archived) {
        if class_of(schema, &entry.meta) == Some(StatusClass::Terminal) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(root.join(&entry.rel_path)) else {
            continue;
        };
        for citation in grammar::extract(&text) {
            let (repo, key, token) = match citation.reference {
                Reference::File {
                    repo: Some(repo),
                    key,
                } => (repo, key, None),
                Reference::Entry {
                    repo: Some(repo),
                    key,
                    token,
                } => (repo, key, Some(token)),
                _ => continue,
            };
            if own.as_ref() == Some(&repo) {
                continue;
            }
            out.push(ForeignCitation {
                rel_path: entry.rel_path.clone(),
                line: citation.line,
                repo,
                key,
                token,
            });
        }
    }
    out
}

/// Judge each of `citations`, with `resolve` called once per repository name. A citation the
/// repository's index answers is a finding or nothing; one that could not be checked counts toward
/// one note per repository and reason, in the order they first appear.
fn judge_citations(
    citations: &[ForeignCitation],
    resolve: &mut dyn FnMut(&RepoName) -> Resolved,
) -> (Vec<String>, Vec<String>) {
    let mut resolved: Vec<(&RepoName, Resolved)> = Vec::new();
    let mut findings = Vec::new();
    let mut unchecked: Vec<(&RepoName, String, usize)> = Vec::new();
    for c in citations {
        let slot = match resolved.iter().position(|(name, _)| *name == &c.repo) {
            Some(i) => i,
            None => {
                resolved.push((&c.repo, resolve(&c.repo)));
                resolved.len() - 1
            }
        };
        let repo = &c.repo;
        let written = match &c.token {
            Some(token) => format!("[[{repo}/{}:{token}]]", c.key),
            None => format!("[[{repo}/{}]]", c.key),
        };
        let place = format!("{}:{}: {written}", c.rel_path, c.line);
        let reason = match judge(&resolved[slot].1, &c.key, c.token.as_deref()) {
            Verdict::Ok => continue,
            Verdict::NoRepo => {
                push_once(
                    &mut findings,
                    format!(
                        "{place} reads as repository {repo}, key {}: no umbrella member or checkout near the scan folders declares the name {repo}",
                        c.key
                    ),
                );
                continue;
            }
            Verdict::NoKey {
                at, current: true, ..
            } => {
                push_once(
                    &mut findings,
                    format!(
                        "{place} names no document {} of {repo} (at {})",
                        c.key,
                        short_sha(&at)
                    ),
                );
                continue;
            }
            Verdict::NoToken {
                at, current: true, ..
            } => {
                push_once(
                    &mut findings,
                    format!(
                        "{place} names no entry {} in {} of {repo} (at {})",
                        c.token.as_deref().unwrap_or_default(),
                        c.key,
                        short_sha(&at)
                    ),
                );
                continue;
            }
            Verdict::AmbiguousKey { current: true, .. } => {
                push_once(
                    &mut findings,
                    format!("{place} names a key that two documents of {repo} hold"),
                );
                continue;
            }
            Verdict::AmbiguousToken { current: true, .. } => {
                push_once(
                    &mut findings,
                    format!("{place} names an entry that two documents of {repo} define"),
                );
                continue;
            }
            Verdict::NotServed(reason) => reason,
            Verdict::NoKey { at, head, .. }
            | Verdict::NoToken { at, head, .. }
            | Verdict::AmbiguousKey { at, head, .. }
            | Verdict::AmbiguousToken { at, head, .. } => format!(
                "its index is at {}, HEAD is {}",
                short_sha(&at),
                head.as_deref().map_or("unreadable", short_sha)
            ),
        };
        match unchecked
            .iter_mut()
            .find(|(name, why, _)| *name == repo && *why == reason)
        {
            Some((_, _, n)) => *n += 1,
            None => unchecked.push((repo, reason, 1)),
        }
    }
    let notes = unchecked
        .into_iter()
        .map(|(repo, reason, n)| {
            let noun = if n == 1 { "citation" } else { "citations" };
            format!("{n} {noun} of {repo} not checked: {reason}")
        })
        .collect();
    (findings, notes)
}

/// The first seven characters of a commit id.
fn short_sha(sha: &str) -> &str {
    sha.get(..7).unwrap_or(sha)
}

/// Add `line` to `findings` unless the same line is there: one citation written twice on a line
/// is one finding.
fn push_once(findings: &mut Vec<String>, line: String) {
    if !findings.contains(&line) {
        findings.push(line);
    }
}

/// What the root check adds to the findings of the ledger `runtime`: more lists of findings, notes
/// that are no finding (the candidates), and the keys of the `--json` object.
#[derive(Debug, Clone, PartialEq)]
pub struct Addendum {
    /// The first line of the report in place of the box's own scope line: what the root check read.
    pub scope: String,
    /// `(label, items)`: each non-empty list is a finding, printed after those of the ledger.
    pub lists: Vec<(&'static str, Vec<String>)>,
    /// Text printed after the findings, whole lines: it never makes the check exit 1.
    pub notes: String,
    /// Keys of the JSON object, beside `scope`, `findings` (the ledger's own report) and `box_check`.
    pub json: serde_json::Map<String, serde_json::Value>,
}

impl Addendum {
    fn has_findings(&self) -> bool {
        self.lists.iter().any(|(_, items)| !items.is_empty())
    }
}

/// The report as text: the scope line, then each finding, or that there is none, then the notes
/// of the findings and those of the addendum.
fn render_text(f: &Findings, extra: Option<&Addendum>) -> String {
    let scope = extra.map_or(f.scope.as_str(), |e| e.scope.as_str());
    let mut text = format!("{scope}\n");
    if f.is_empty() && !extra.is_some_and(Addendum::has_findings) {
        text.push_str("no findings.\n");
    }
    // A shadowed script has the name of a core verb or of a natural verb of the box's type.
    let is_core_named = |file: &str| {
        let name = file.rsplit('/').next().and_then(|n| n.strip_suffix(".py"));
        name.is_some_and(super::core::is_core)
    };
    let shadowed: Vec<String> = f
        .shadowed
        .iter()
        .map(|file| {
            let whose = if is_core_named(file) {
                "a core verb"
            } else {
                "a verb of the box's type"
            };
            format!("{file}: a script with the name of {whose} is never run; give it another name")
        })
        .collect();
    let box_shadowed: Vec<String> = f
        .box_shadowed
        .iter()
        .map(|file| {
            let why = if is_core_named(file) {
                "a core verb is never run (a check.py runs only from the scripts/ folder of a collection)"
            } else {
                "a verb of the box's type is never run"
            };
            format!("{file}: a box script with the name of {why}; give it another name")
        })
        .collect();
    let hidden: Vec<String> = f
        .hidden_by_box_verb
        .iter()
        .map(|verb| {
            format!(
                "{verb}: the box verb runs at {command} {box_key} {verb}; this one runs at {command} {address} {verb}",
                command = super::box_command(),
                box_key = f.address.box_key,
                address = f.address,
            )
        })
        .collect();
    let unread: Vec<String> = f
        .unread
        .iter()
        .map(|u| {
            format!(
                "{}: not read: {}",
                clipped_to(&u.rel_path, UNREAD_PATH_CLIP),
                clipped(&u.reason)
            )
        })
        .collect();
    let from = f
        .readme_inherited
        .as_ref()
        .map(|(name, bytes)| format!(" ({bytes} from template {name})"))
        .unwrap_or_default();
    // Cutting the box's own text may not be enough: an inheriting box can also drop a section.
    let remedy = if f.readme_inherited.is_some() {
        ", or drop a section of the template with an empty `## <heading>`"
    } else {
        ""
    };
    let over_budget: Vec<String> = f
        .readme_over_budget
        .iter()
        .map(|bytes| {
            format!(
                "{}: the body is {bytes} bytes{from}, above the limit of {README_BODY_BUDGET} bytes (the bytes after the frontmatter, untrimmed); cut the readme body to {README_BODY_BUDGET} bytes{remedy}",
                f.readme_path
            )
        })
        .collect();
    let reserved: Vec<String> = f
        .reserved_key
        .iter()
        .map(|key| {
            if key == "batched" {
                return format!(
                    "`{key}`: the box shares `{BATCH_DIR}/` with the batched records, so its state folder would collide with them; give the box another key"
                );
            }
            format!(
                "`{key}`: the binary answers `codescout box {key}` itself, so this box cannot be opened by its key; give the box another key"
            )
        })
        .collect();
    let promoted: Vec<String> = f
        .promoted_without_target
        .iter()
        .map(|key| {
            format!(
                "{key} has the status promoted and no **Promoted to:** line; add the line or set another status"
            )
        })
        .collect();
    let unfilled: Vec<String> = f
        .unfilled_template
        .iter()
        .map(|key| {
            format!(
                "{key}: the body is still the unfilled `## Entry template`; {}",
                fill_hint(&f.address.to_string(), key)
            )
        })
        .collect();
    let own = [
        ("problems", &f.problems),
        ("log disagreements", &f.log_disagreements),
        ("unread files", &unread),
        ("supersedes with a live target", &f.supersedes_target_live),
        ("suspect decisions", &f.suspect),
        ("shadowed scripts", &shadowed),
        ("shadowed box scripts", &box_shadowed),
        ("hidden by a box verb", &hidden),
        ("scripts index", &f.scripts_index),
        ("readme over budget", &over_budget),
        ("reserved key", &reserved),
        ("tag drift", &f.tag_drift),
        ("promoted without a target", &promoted),
        ("unfilled entry template", &unfilled),
        ("files", &f.files),
        ("refs", &f.refs),
        ("layout", &f.layout),
        ("cross-repo citations", &f.cross_repo),
        ("graph", &f.graph),
    ];
    let more = extra.map_or(&[][..], |e| &e.lists[..]);
    let lists = own
        .into_iter()
        .chain(more.iter().map(|(label, items)| (*label, items)));
    for (label, list) in lists {
        push_list(&mut text, label, list);
    }
    push_list(&mut text, "notes", &f.notes);
    if let Some(e) = extra {
        text.push_str(&e.notes);
    }
    text
}

/// `<label> (<n>):` and one `- <item>` line each, the item on one line (a line break in a reason
/// or a name would start a line of its own); nothing for an empty list.
pub(super) fn push_list(text: &mut String, label: &str, list: &[String]) {
    if !list.is_empty() {
        text.push_str(&format!("{label} ({}):\n", list.len()));
        for item in list {
            text.push_str(&format!("- {}\n", flattened(item)));
        }
    }
}

/// Whether `args` request the propose-only graph-gardening mode (`check --garden`).
pub fn asks_garden(args: &[String]) -> bool {
    args.iter().any(|a| a == "--garden")
}

fn parse_garden_args(
    args: &[String],
) -> std::result::Result<(crate::librarian::kg::garden::GardenOptions, Vec<String>), String> {
    let mut opts = crate::librarian::kg::garden::GardenOptions::default();
    let mut notes = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--garden" => i += 1,
            "--all" => {
                opts.all = true;
                i += 1;
            }
            "--limit" => {
                let Some(val) = args.get(i + 1) else {
                    return Err(
                        "`--limit` on `check --garden` requires a positive whole number".to_owned(),
                    );
                };
                let Ok(n) = val.trim().parse::<usize>() else {
                    return Err(format!(
                        "`--limit` on `check --garden` takes a whole number >= 1, got {val:?}"
                    ));
                };
                if n == 0 {
                    return Err("`--limit` on `check --garden` must be >= 1".to_owned());
                }
                opts.limit = Some(n);
                i += 2;
            }
            other => {
                if let Some(val) = other.strip_prefix("--limit=") {
                    let Ok(n) = val.trim().parse::<usize>() else {
                        return Err(format!(
                            "`--limit` on `check --garden` takes a whole number >= 1, got {val:?}"
                        ));
                    };
                    if n == 0 {
                        return Err("`--limit` on `check --garden` must be >= 1".to_owned());
                    }
                    opts.limit = Some(n);
                } else {
                    notes.push(format!(
                        "ignored {other}: `check --garden` takes --limit N, --all and --json"
                    ));
                }
                i += 1;
            }
        }
    }
    Ok((opts, notes))
}

fn garden_report_json(report: &crate::librarian::kg::garden::GardenReport) -> serde_json::Value {
    json!({
        "schema_version": super::READ_SCHEMA_VERSION,
        "shown": true,
        "garden": true,
        "propose_only": true,
        "scope": report.scope,
        "limit": report.limit,
        "truncated": report.truncated,
        "counts": report.counts,
        "typed_edge_upgrades": report.typed_edge_upgrades,
        "missing_anchors": report.missing_anchors,
        "latent_conflicts": report.latent_conflicts,
    })
}

/// The gardening report of `scope`, each command with the `--project` of the call.
fn garden_report(
    root: &Path,
    scope: &crate::librarian::kg::garden::GardenScope,
    opts: crate::librarian::kg::garden::GardenOptions,
) -> crate::librarian::kg::garden::GardenReport {
    let mut report = crate::librarian::kg::garden::run_garden(root, scope, opts);
    let edges = report
        .typed_edge_upgrades
        .iter_mut()
        .map(|u| &mut u.command);
    let anchors = report.missing_anchors.iter_mut().map(|m| &mut m.command);
    let conflicts = report
        .latent_conflicts
        .iter_mut()
        .flat_map(|c| [&mut c.distinct_command, &mut c.conflict_command]);
    for command in edges.chain(anchors).chain(conflicts) {
        *command = super::naming_project(command);
    }
    report
}

/// Propose-only `codescout box check --garden` across all live collections of `root`.
pub fn garden_root(
    root: &Path,
    json: bool,
    args: &[String],
    out: &mut dyn Write,
) -> Result<Outcome> {
    let (rest, json) = super::read::without_json(args, json);
    let (opts, notes) = match parse_garden_args(&rest) {
        Ok(p) => p,
        Err(why) => return Ok(not_done(json, &why)),
    };
    if collection_addresses(root).is_empty() {
        return Ok(crate::cli::hot_view::not_shown(
            json,
            "no boxes in this repository",
        ));
    }
    let scope = crate::librarian::kg::garden::GardenScope::all_boxes();
    let report = garden_report(root, &scope, opts);
    if json {
        let stdout = format!("{}\n", garden_report_json(&report));
        Ok(super::read::with_notes(
            Outcome { code: 0, stdout },
            &notes,
            true,
        ))
    } else {
        let mut rendered = report.render_text();
        for note in &notes {
            rendered.push_str(&format!("note: {note}\n"));
        }
        let _ = out.write_all(rendered.as_bytes());
        let _ = out.flush();
        Ok(Outcome {
            code: 0,
            stdout: String::new(),
        })
    }
}

/// Propose-only `codescout box <box> check --garden` across the collections of a multi-collection box.
pub fn garden_in_box(
    root: &Path,
    box_key: &str,
    collections: &[Address],
    args: &[String],
    json: bool,
) -> Result<Outcome> {
    let (rest, json) = super::read::without_json(args, json);
    let (opts, notes) = match parse_garden_args(&rest) {
        Ok(p) => p,
        Err(why) => return Ok(not_done(json, &why)),
    };
    if collections.is_empty() {
        return Ok(not_done(
            json,
            &format!("box `{box_key}` holds no collection"),
        ));
    }
    let set: std::collections::BTreeSet<String> =
        collections.iter().map(ToString::to_string).collect();
    let scope = crate::librarian::kg::garden::GardenScope {
        label: format!("box {box_key}"),
        collections: Some(set),
    };
    let report = garden_report(root, &scope, opts);
    let stdout = if json {
        format!("{}\n", garden_report_json(&report))
    } else {
        report.render_text()
    };
    Ok(super::read::with_notes(
        Outcome { code: 0, stdout },
        &notes,
        json,
    ))
}

fn garden_collection(
    root: &Path,
    key: &str,
    args: &[String],
    json: bool,
    out: &mut dyn Write,
) -> Result<Outcome> {
    target_name(key).map_err(|e| anyhow!(e))?;
    let loaded = load_collection_lenient(root, key)?;
    let (rest, json) = super::read::without_json(args, json);
    let (opts, notes) = match parse_garden_args(&rest) {
        Ok(p) => p,
        Err(why) => return Ok(not_done(json, &why)),
    };
    let addr_str = loaded.address.to_string();
    let scope = crate::librarian::kg::garden::GardenScope {
        label: addr_str.clone(),
        collections: Some(std::collections::BTreeSet::from([addr_str])),
    };
    let report = garden_report(root, &scope, opts);
    if json {
        let stdout = format!("{}\n", garden_report_json(&report));
        Ok(super::read::with_notes(
            Outcome { code: 0, stdout },
            &notes,
            true,
        ))
    } else {
        let mut rendered = report.render_text();
        for note in &notes {
            rendered.push_str(&format!("note: {note}\n"));
        }
        let _ = out.write_all(rendered.as_bytes());
        let _ = out.flush();
        Ok(Outcome {
            code: 0,
            stdout: String::new(),
        })
    }
}

/// Check the box `key`: print the findings to `out`, run its `check.py` if it has one, and decide
/// the exit code. `exe` is the `codescout` binary `check.py` runs through. In text mode the whole
/// report went to `out` and the outcome carries no text; in JSON mode `out` gets nothing and the
/// outcome carries the one object, printed after `check.py` has run (its code is in it).
///
/// An error is a `NOT SHOWN` reason: no such box, or a key that is not a plain name.
pub fn check_box(
    exe: std::result::Result<&Path, &str>,
    graph: &RepoGraph,
    key: &str,
    json: bool,
    args: &[String],
    out: &mut dyn Write,
) -> Result<Outcome> {
    if asks_garden(args) {
        return garden_collection(graph.root(), key, args, json, out);
    }
    check_with(exe, graph, key, json, args, out, None)
}

/// [`check_box`] with an `extra` that adds findings, notes and JSON keys after those of the box
/// (the root check), and whose scope line stands first. Its findings count toward the exit code;
/// with an `extra`, the JSON object is `{"shown": true, "scope", "findings": <the box's object
/// without `shown` and `box_check`>, "box_check", …the extra's keys}`.
pub(super) fn check_with(
    exe: std::result::Result<&Path, &str>,
    graph: &RepoGraph,
    key: &str,
    json: bool,
    args: &[String],
    out: &mut dyn Write,
    extra: Option<&Addendum>,
) -> Result<Outcome> {
    let root = graph.root();
    let f = findings(graph, key)?;
    let address = resolve(root, key)?;
    let has_script = script(root, Some(&address), "check").is_some();
    let exe = match (has_script, exe) {
        (true, Err(why)) => {
            return Ok(not_done(json, &format!("no codescout binary: {why}")));
        }
        (true, Ok(exe)) => Some(exe),
        (false, _) => None,
    };
    if !json {
        let _ = out.write_all(render_text(&f, extra).as_bytes());
        let _ = out.flush();
    }
    let script_code = match exe {
        None => None,
        Some(exe) => {
            // In JSON mode our stdout is one document: the script's text goes to stderr.
            let stdout = if json { Sink::Stderr } else { Sink::Stdout };
            match run_verb_with(exe, root, key, "check", args, stdout) {
                Ok(run) => Some(run.code),
                Err(e) => {
                    return Ok(match e.downcast::<NotDone>() {
                        Ok(refused) => not_done(json, &refused.0),
                        Err(e) => not_done(json, &one_line(&e)),
                    })
                }
            }
        }
    };
    let found = !f.is_empty() || extra.is_some_and(Addendum::has_findings);
    let code = match script_code {
        Some(c) if c != 0 => c,
        _ if found => 1,
        _ => 0,
    };
    let stdout = if json {
        let box_check = json!({"code": script_code, "ran": script_code.is_some()});
        let readme_over_budget = f.readme_over_budget.map(|bytes| {
            json!({
                "path": f.readme_path,
                "bytes": bytes,
                "limit": README_BODY_BUDGET,
            })
        });
        let object = match extra {
            None => json!({
                "shown": true,
                "scope": f.scope,
                "problems": f.problems,
                "log_disagreements": f.log_disagreements,
                "shadowed": f.shadowed,
                "box_shadowed": f.box_shadowed,
                "hidden_by_box_verb": f.hidden_by_box_verb,
                "scripts_index": f.scripts_index,
                "unread": unread_json(&f.unread),
                "supersedes_target_live": f.supersedes_target_live,
                "suspect": f.suspect,
                "readme_over_budget": readme_over_budget,
                "readme_bytes": f.readme_bytes,
                "limit": README_BODY_BUDGET,
                "reserved_key": f.reserved_key,
                "tag_drift": f.tag_drift,
                "promoted_without_target": f.promoted_without_target,
                "unfilled_template": f.unfilled_template,
                "files": f.files,
                "refs": f.refs,
                "layout": f.layout,
                "cross_repo": f.cross_repo,
                "graph": f.graph,
                "graph_witnesses": f.graph_witnesses,
                "notes": f.notes,
                "box_check": box_check,
            }),
            Some(e) => {
                let own = json!({
                    "scope": f.scope,
                    "problems": f.problems,
                    "log_disagreements": f.log_disagreements,
                    "shadowed": f.shadowed,
                    "box_shadowed": f.box_shadowed,
                    "hidden_by_box_verb": f.hidden_by_box_verb,
                "scripts_index": f.scripts_index,
                    "unread": unread_json(&f.unread),
                    "supersedes_target_live": f.supersedes_target_live,
                    "suspect": f.suspect,
                    "readme_over_budget": readme_over_budget,
                    "readme_bytes": f.readme_bytes,
                    "limit": README_BODY_BUDGET,
                    "reserved_key": f.reserved_key,
                    "tag_drift": f.tag_drift,
                    "promoted_without_target": f.promoted_without_target,
                    "unfilled_template": f.unfilled_template,
                    "files": f.files,
                    "refs": f.refs,
                    "layout": f.layout,
                    "cross_repo": f.cross_repo,
                    "graph": f.graph,
                    "graph_witnesses": f.graph_witnesses,
                    "notes": f.notes,
                });
                let mut object = serde_json::Map::new();
                object.insert("shown".to_string(), json!(true));
                object.insert("scope".to_string(), json!(e.scope));
                object.insert("findings".to_string(), own);
                object.insert("box_check".to_string(), box_check);
                object.extend(e.json.clone());
                serde_json::Value::Object(object)
            }
        };
        format!("{object}\n")
    } else {
        String::new()
    };
    let out = Outcome { code, stdout };
    // `check` reads no flag of its own; only a box's `check.py` reads the words after it. With no
    // script they are dropped, so say so, as `list` does for a flag it does not read.
    let (rest, _) = super::read::without_json(args, json);
    Ok(match has_script || rest.is_empty() {
        true => out,
        false => super::read::with_notes(
            out,
            &[format!(
                "ignored {}: `check` takes no argument; only a box's check.py reads the words after it",
                rest.join(" ")
            )],
            json,
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    const README: &str = "---\ntitle: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, fixed: terminal}\ninitial_status: open\n---\nBody.\n";

    pub(super) struct Repo(tempfile::TempDir);

    impl Repo {
        pub(super) fn new() -> Repo {
            Repo::with_key("l")
        }

        /// A repository with the one box `key`, whose readme is [`README`].
        fn with_key(key: &str) -> Repo {
            let repo = Repo(tempfile::tempdir().unwrap());
            let mut init = std::process::Command::new("git");
            init.arg("init").arg("-q").arg(repo.0.path());
            for var in crate::util::git_env::GIT_REDIRECTING_ENV {
                init.env_remove(var);
            }
            let init = init.status().unwrap();
            assert!(init.success());
            repo.write(&format!("docs/boxes/{key}/{key}/readme.md"), README);
            repo
        }

        /// Replace the readme of the box `l` by [`README`]'s frontmatter and `body`.
        fn body(&self, body: &str) {
            self.write("docs/boxes/l/l/readme.md", &README.replace("Body.\n", body));
        }

        pub(super) fn write(&self, rel: &str, text: &str) {
            let p = self.0.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }

        /// An entry with `status` and a `log` whose items are `log` (each `<event> `).
        fn entry(&self, name: &str, status: &str, log: &[&str]) {
            let mut front = format!(
                "---\nentry_kind: f\ntitle: t\nstatus: {status}\nstatus_since: 2026-11-10\ncreated: 2026-11-10\n"
            );
            if !log.is_empty() {
                front.push_str("log:\n");
                for item in log {
                    front.push_str(&format!("- {item}\n"));
                }
            }
            front.push_str("---\n");
            self.write(&format!("docs/boxes/l/l/{name}.md"), &front);
        }

        /// Run the check with no `check.py` and no binary; the report as text, and the outcome.
        pub(super) fn check(&self, json: bool) -> (String, Outcome) {
            self.check_key("l", json)
        }

        /// [`Repo::check`] for the box `key`.
        fn check_key(&self, key: &str, json: bool) -> (String, Outcome) {
            let mut out = Vec::new();
            let o = check_box(
                Err("none"),
                &RepoGraph::new(self.0.path()),
                key,
                json,
                &[],
                &mut out,
            )
            .unwrap();
            (String::from_utf8(out).unwrap(), o)
        }
    }

    /// An entry `name` with these `tags` (a YAML flow sequence body, e.g. `a, b`).
    fn tagged(r: &Repo, name: &str, tags: &str) {
        r.write(
            &format!("docs/boxes/l/l/{name}.md"),
            &format!(
                "---\nentry_kind: f\ntitle: t\nstatus: open\nstatus_since: 2026-11-10\n\
                 created: 2026-11-10\ntags: [{tags}]\n---\n"
            ),
        );
    }

    #[test]
    fn tags_that_differ_only_in_spelling_are_a_finding() {
        for (one, other) in [
            ("python-env", "python_env"),
            ("Env", "env"),
            ("os-package", "os-packages"),
            ("a/b", "ab"),
        ] {
            let r = Repo::new();
            tagged(&r, "a", one);
            tagged(&r, "b", other);
            let (text, o) = r.check(false);
            assert_eq!(o.code, 1, "{one} {other}: {text}");
            let mut names = [one, other];
            names.sort_unstable();
            assert!(
                text.contains(&format!(
                    "tag drift (1):\n- tags '{}' and '{}' differ only in spelling; keep one\n",
                    names[0], names[1]
                )),
                "{text}"
            );
        }
    }

    #[test]
    fn tags_that_agree_or_that_are_absent_are_clean() {
        let r = Repo::new();
        tagged(&r, "a", "system, harness-script");
        tagged(&r, "b", "system");
        tagged(&r, "c", "");
        r.entry("d", "open", &[]);
        let (text, o) = r.check(false);
        assert_eq!(o.code, 0, "{text}");
        assert!(text.contains("no findings."), "{text}");
    }

    #[test]
    fn the_tag_drift_is_in_json() {
        let r = Repo::new();
        tagged(&r, "a", "python-env");
        tagged(&r, "b", "python_env");
        let (_, o) = r.check(true);
        let v: Value = serde_json::from_str(&o.stdout).unwrap();
        assert_eq!(
            v["tag_drift"],
            serde_json::json!([
                "tags 'python-env' and 'python_env' differ only in spelling; keep one"
            ])
        );
        assert_eq!(o.code, 1);
    }

    // `box new` refuses these shapes, so the fixtures are hand-written readmes.
    // mutation: report nothing, or report the pair from only one of its two collections.
    #[test]
    fn check_reports_a_collection_inside_a_collection() {
        let r = Repo::new();
        r.write("docs/boxes/l/l/inner/readme.md", README);
        let finding = "l/l/inner is a collection inside the collection l/l: move it out (codescout box mv l/l/inner <box>/<group>/<name>) or make l/l a group by moving its entries";
        for key in ["l/l/inner", "l/l"] {
            let (text, o) = r.check_key(key, false);
            assert_eq!(o.code, 1, "{key}: {text}");
            assert!(
                text.contains(&format!("layout (1):\n- {finding}\n")),
                "{key}: {text}"
            );
        }
        let (_, o) = r.check_key("l/l/inner", true);
        let v: Value = serde_json::from_str(&o.stdout).unwrap();
        assert_eq!(v["layout"], serde_json::json!([finding]));
    }

    // mutation: compare the collection keys instead of the readme keys, or the readme keys of
    // collections that are not both live.
    #[test]
    fn check_reports_a_shared_readme_key() {
        let r = Repo::new();
        r.write("docs/boxes/l/a-b/readme.md", README);
        r.write("docs/boxes/l/a/b/readme.md", README);
        let finding =
            "l/a/b and l/a-b share the readme key l-a-b: rename one with codescout box mv";
        for key in ["l/a/b", "l/a-b"] {
            let (text, o) = r.check_key(key, false);
            assert_eq!(o.code, 1, "{key}: {text}");
            assert!(
                text.contains(&format!("layout (1):\n- {finding}\n")),
                "{key}: {text}"
            );
        }
        // The collection that holds neither key reports nothing.
        let (text, o) = r.check_key("l/l", false);
        assert_eq!(o.code, 0, "{text}");
        assert!(!text.contains("layout"), "{text}");
    }

    // mutation: skip the folders named `files` or `scripts`, or report a `scripts` folder of the
    // box or a `files` or `scripts` folder of a collection (their support folders).
    #[test]
    fn check_reports_a_readme_in_a_folder_named_files_or_scripts() {
        let r = Repo::new();
        r.write("docs/boxes/l/files/readme.md", README);
        r.write("docs/boxes/l/g/scripts/c/readme.md", README);
        r.write("docs/boxes/l/g/d/readme.md", README);
        // Support folders that are not wrong: the box's scripts, and a collection's own.
        r.write("docs/boxes/l/scripts/readme.md", "x\n");
        r.write("docs/boxes/l/l/files/e/readme.md", "x\n");
        r.write("docs/boxes/l/l/scripts/readme.md", "x\n");
        let tail = "a folder name reserved for a box's support files";
        let (text, o) = r.check_key("l/l", false);
        assert_eq!(o.code, 1, "{text}");
        assert!(
            text.contains(&format!(
                "layout (1):\n- docs/boxes/l/files uses \"files\", {tail}: move it by hand\n"
            )),
            "{text}"
        );
        // `box mv` reads its source as a target, which refuses the name: the text says "by hand".
        assert!(crate::librarian::lifecycle::collection::resolve(r.0.path(), "l/files").is_err());
        let (text, _) = r.check_key("l/g/d", false);
        assert!(
            text.contains(&format!(
                "- docs/boxes/l/g/scripts uses \"scripts\", {tail}: move it by hand\n"
            )),
            "{text}"
        );
        assert!(
            text.contains("- docs/boxes/l/files uses \"files\""),
            "{text}"
        );
        assert!(!text.contains("docs/boxes/l/scripts"), "{text}");
    }

    #[test]
    fn a_clean_box_checks_clean() {
        let r = Repo::new();
        r.entry("a", "open", &["2026-11-10 open created codescout:a"]);
        let (text, o) = r.check(false);
        assert_eq!(o.code, 0, "{text}");
        assert!(text.contains("no findings."), "{text}");
        assert_eq!(o.stdout, "");
    }
    /// A readme body of exactly `bytes` bytes: `x` and a closing newline.
    fn body_of(bytes: usize) -> String {
        format!("{}\n", "x".repeat(bytes - 1))
    }

    #[test]
    fn a_field_value_of_the_wrong_type_is_a_finding() {
        let r = Repo::new();
        r.write(
            "docs/boxes/l/l/readme.md",
            &README.replace(
                "initial_status: open\n",
                "initial_status: open\nfields:\n  sev: {type: enum, values: [low, high]}\n  n: {type: number}\n",
            ),
        );
        r.write(
            "docs/boxes/l/l/a.md",
            "---\nentry_kind: f\ntitle: t\nstatus: open\nstatus_since: 2026-11-10\ncreated: 2026-11-10\nsev: bogus\nn: seven\n---\n",
        );
        let f = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
        let joined = f.problems.join("\n");
        assert!(
            joined.contains("a.md") && joined.contains("\"sev\""),
            "{joined}"
        );
        assert!(joined.contains("\"n\""), "{joined}");
        let (text, o) = r.check(false);
        assert_eq!(o.code, 1, "{text}");
    }

    // The span the budget measures: the bytes after the frontmatter's closing `\n---\n`,
    // untrimmed. `body_of(n)` is exactly that span, so `n` is the number the finding names.
    #[test]
    fn a_readme_body_of_3001_bytes_is_a_finding() {
        let r = Repo::new();
        r.body(&body_of(3001));
        let f = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
        assert_eq!(f.readme_over_budget, Some(3001), "{f:?}");
        assert!(!f.is_empty(), "{f:?}");
        let (text, o) = r.check(false);
        assert_eq!(o.code, 1, "the finding alone exits 1: {text}");
        assert!(
            text.contains(
                "readme over budget (1):\n- docs/boxes/l/l/readme.md: the body is 3001 bytes, above the limit of 3000 bytes"
            ),
            "{text}"
        );
        assert!(!text.contains("no findings."), "{text}");
    }

    #[test]
    fn a_readme_body_of_3000_bytes_is_clean() {
        let r = Repo::new();
        r.body(&body_of(3000));
        let f = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
        assert_eq!(f.readme_over_budget, None, "{f:?}");
        let (text, o) = r.check(false);
        assert_eq!(o.code, 0, "{text}");
        assert!(text.contains("no findings."), "{text}");
    }

    #[test]
    fn a_readme_body_of_2700_bytes_is_a_note_and_not_a_finding() {
        let r = Repo::new();
        r.body(&body_of(2700));
        let f = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
        assert_eq!(f.readme_over_budget, None, "{f:?}");
        assert_eq!(f.readme_bytes, Some(2700), "{f:?}");
        assert_eq!(f.notes.len(), 1, "{f:?}");
        assert_eq!(
            f.notes[0],
            format!(
                "docs/boxes/l/l/readme.md: the body is 2700 of 3000 bytes. {}",
                crate::cli::boxes::readme::LESSON
            )
        );
        assert!(f.is_empty(), "a note is no finding: {f:?}");
        let (text, o) = r.check(false);
        assert_eq!(o.code, 0, "{text}");
        assert!(text.contains("2700 of 3000 bytes"), "{text}");
    }

    #[test]
    fn a_readme_body_of_2699_bytes_has_no_note() {
        let r = Repo::new();
        r.body(&body_of(2699));
        let f = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
        assert_eq!(f.readme_bytes, Some(2699), "{f:?}");
        assert!(f.notes.is_empty(), "{f:?}");
    }

    #[test]
    fn a_box_over_budget_only_through_inheritance_is_a_finding_that_names_the_inherited_bytes() {
        let r = Repo::new();
        r.write(
            "docs/boxes/l/l/readme.md",
            &README
                .replace("lifetime: ledger\n", "lifetime: ledger\ntemplate: issues\n")
                .replace("Body.\n", &body_of(2900)),
        );
        let f = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
        assert!(f.readme_over_budget.is_some(), "{f:?}");
        let (name, bytes) = f.readme_inherited.clone().unwrap();
        assert_eq!(name, "issues");
        assert!(bytes > 0, "{f:?}");
        let (text, o) = r.check(false);
        assert_eq!(o.code, 1, "{text}");
        assert!(
            text.contains(&format!(
                "bytes ({bytes} from template issues), above the limit of 3000 bytes"
            )),
            "{text}"
        );
        assert!(
            text.contains("or drop a section of the template with an empty `## <heading>`"),
            "an inheriting box needs the remedy that works for it: {text}"
        );
    }

    #[test]
    fn a_missing_template_is_a_note_and_not_a_finding() {
        let r = Repo::new();
        r.write(
            "docs/boxes/l/l/readme.md",
            &README.replace("lifetime: ledger\n", "lifetime: ledger\ntemplate: nope\n"),
        );
        let f = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
        assert_eq!(
            f.notes,
            vec!["template nope not found; the readme is read as written".to_string()],
            "{f:?}"
        );
        assert!(f.is_empty(), "{f:?}");
    }

    // mutation: `check` says nothing of a template its box does not inherit.
    #[test]
    fn a_template_that_names_a_type_the_box_does_not_hold_is_a_note_and_not_a_finding() {
        let r = Repo::new();
        let untyped = |extra: &str| {
            README.replace("lifetime: ledger\n", &format!("lifetime: ledger\n{extra}"))
        };
        r.write("docs/boxes/l/l/readme.md", &untyped("template: adr\n"));
        let f = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
        assert_eq!(
            f.notes,
            vec![
                "template adr names type decision, which this box does not hold; its sections are not inherited"
                    .to_string()
            ],
            "{f:?}"
        );
        assert!(f.is_empty(), "{f:?}");
        let (text, o) = r.check(false);
        assert_eq!(o.code, 0, "{text}");

        // The built-in `issues` states core verbs only: every box inherits it.
        r.write("docs/boxes/l/l/readme.md", &untyped("template: issues\n"));
        assert!(findings(&RepoGraph::new(r.0.path()), "l")
            .unwrap()
            .notes
            .is_empty());

        // A box that holds the type inherits the template and says nothing.
        r.write(
            "docs/boxes/l/l/readme.md",
            "---\ntitle: L\nlifetime: ledger\ntype: decision\ntemplate: adr\n---\nBody.\n",
        );
        let f = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
        assert!(f.notes.is_empty(), "{f:?}");
    }

    #[test]
    fn the_finding_is_in_json_and_names_the_size() {
        let r = Repo::new();
        r.body(&body_of(3001));
        let (text, o) = r.check(true);
        assert_eq!(text, "");
        assert_eq!(o.code, 1);
        let v: Value = serde_json::from_str(&o.stdout).unwrap();
        assert_eq!(
            v["readme_over_budget"],
            json!({"path": "docs/boxes/l/l/readme.md", "bytes": 3001, "limit": 3000}),
            "{v}"
        );
        // Within the budget the key is there and null.
        r.body(&body_of(3000));
        let (_, o) = r.check(true);
        let v: Value = serde_json::from_str(&o.stdout).unwrap();
        assert_eq!(v["readme_over_budget"], Value::Null, "{v}");
        assert_eq!(o.code, 0);
    }

    #[test]
    fn the_json_carries_readme_bytes_and_limit_for_a_box_with_a_readme() {
        let r = Repo::new();
        r.body(&body_of(1234));
        let (_, o) = r.check(true);
        let v: Value = serde_json::from_str(&o.stdout).unwrap();
        assert_eq!(v["readme_bytes"], 1234, "{v}");
        assert_eq!(v["limit"], 3000, "{v}");
    }

    #[test]
    fn the_budget_counts_bytes_not_characters() {
        let r = Repo::new();
        // 1,500 two-byte characters, no newline: 1,500 chars, 3,000 bytes.
        r.body(&"é".repeat(1500));
        let f = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
        assert_eq!(f.readme_over_budget, None, "3000 bytes, 1500 chars: {f:?}");
        r.body(&"é".repeat(1501));
        let f = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
        assert_eq!(f.readme_over_budget, Some(3002), "1501 chars: {f:?}");
    }

    #[test]
    fn a_crlf_counts_as_two_bytes() {
        let r = Repo::new();
        r.body(&format!("{}\r\n", "x".repeat(2998)));
        let f = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
        assert_eq!(f.readme_over_budget, None, "2998 + CRLF = 3000 bytes");
        r.body(&format!("{}\r\n", "x".repeat(2999)));
        let f = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
        assert_eq!(f.readme_over_budget, Some(3001), "2999 + CRLF = 3001 bytes");
    }

    #[test]
    fn a_readme_without_frontmatter_or_unreadable_never_crashes_the_measure() {
        let r = Repo::new();
        let dir = "docs/boxes/l/l";
        // No frontmatter: the whole text is the body, as the open view reads it.
        r.write(&format!("{dir}/readme.md"), &body_of(2500));
        let served = crate::cli::boxes::readme::served(r.0.path(), dir, None).unwrap();
        assert_eq!(served.path, format!("{dir}/readme.md"));
        assert_eq!(served.text.len(), 2500);
        // Not UTF-8, or no readme at all: nothing to measure, no panic.
        std::fs::write(r.0.path().join(dir).join("readme.md"), [0xffu8, 0xfe]).unwrap();
        assert!(crate::cli::boxes::readme::served(r.0.path(), dir, None).is_none());
        assert!(crate::cli::boxes::readme::served(r.0.path(), "docs/nowhere", None).is_none());
        // `check` of such a box is the refusal it always was (`NOT SHOWN`), not a panic.
        let mut out = Vec::new();
        assert!(check_box(
            Err("none"),
            &RepoGraph::new(r.0.path()),
            "l",
            false,
            &[],
            &mut out
        )
        .is_err());
        assert!(out.is_empty());
    }

    #[test]
    fn a_box_keyed_with_a_reserved_word_is_a_finding_that_names_the_true_reason() {
        for key in [
            "batched",
            "help",
            "new",
            "decisions",
            "timeline",
            "changes",
            "scratch",
            "target",
            "relayout",
            "merge-entry",
        ] {
            let r = Repo::with_key(key);
            let f = findings(&RepoGraph::new(r.0.path()), key).unwrap();
            assert_eq!(f.reserved_key.as_deref(), Some(key), "{f:?}");
            assert!(f.notes.is_empty(), "{f:?}");
            assert!(!f.is_empty(), "{f:?}");
            let (text, o) = r.check_key(key, false);
            assert_eq!(o.code, 1, "the finding alone exits 1: {text}");
            assert!(
                text.contains(&format!("reserved key (1):\n- `{key}`: ")),
                "{text}"
            );
            assert!(text.contains("give the box another key"), "{text}");
            if key == "batched" {
                assert!(text.contains(".codescout/box/state/batched"), "{text}");
                assert!(
                    !text.contains("answers"),
                    "no dispatcher arm answers it: {text}"
                );
            } else {
                assert!(text.contains("the binary answers"), "{text}");
            }
            let (_, o) = r.check_key(key, true);
            let v: Value = serde_json::from_str(&o.stdout).unwrap();
            assert_eq!(v["reserved_key"], key, "{v}");
            assert_eq!(o.code, 1);
        }
    }

    // mutation: keep `scratch` as a note (no finding, exit 0), or word its finding as the `batched` one.
    #[test]
    fn a_box_keyed_scratch_is_a_reserved_key_finding() {
        let r = Repo::with_key("scratch");
        let f = findings(&RepoGraph::new(r.0.path()), "scratch").unwrap();
        assert_eq!(f.reserved_key.as_deref(), Some("scratch"), "{f:?}");
        assert!(f.notes.is_empty(), "{f:?}");
        let (text, o) = r.check_key("scratch", false);
        assert_eq!(o.code, 1, "the finding alone exits 1: {text}");
        assert!(
            text.contains(
                "reserved key (1):\n- `scratch`: the binary answers `codescout box scratch` itself, so this box cannot be opened by its key; give the box another key"
            ),
            "{text}"
        );
        let (_, o) = r.check_key("scratch", true);
        let v: Value = serde_json::from_str(&o.stdout).unwrap();
        assert_eq!(v["reserved_key"], "scratch", "{v}");
        assert_eq!(v["notes"], json!([]), "{v}");
        // An ordinary box has neither.
        let (_, o) = Repo::new().check(true);
        let v: Value = serde_json::from_str(&o.stdout).unwrap();
        assert_eq!(v["notes"], json!([]), "{v}");
        assert_eq!(v["reserved_key"], Value::Null, "{v}");
    }

    #[test]
    fn a_hand_edited_status_is_reported() {
        let r = Repo::new();
        r.entry("a", "fixed", &["2026-11-10 open created codescout:a"]);
        let (text, o) = r.check(false);
        assert_eq!(o.code, 1, "{text}");
        assert!(
            text.contains(
                "- docs/boxes/l/l/a.md: the log ends at \"open\" but the status is \"fixed\"\n"
            ),
            "{text}"
        );
    }

    #[test]
    fn a_broken_entry_is_reported() {
        let r = Repo::new();
        r.write("docs/boxes/l/l/bad.md", "---\ntitle: x\n---\n");
        let (text, o) = r.check(false);
        assert_eq!(o.code, 1, "{text}");
        assert!(text.contains("problems (1):\n- "), "{text}");
        assert!(text.contains("bad.md"), "{text}");
    }

    // mutation: leave the entries with `archived:` out of the log check.
    #[test]
    fn an_archived_entry_whose_log_disagrees_is_reported() {
        let r = Repo::new();
        r.write(
            "docs/boxes/l/l/2026-10-01-b.md",
            "---\nentry_kind: f\ntitle: t\nstatus: fixed\nstatus_since: 2026-10-02\ncreated: 2026-10-01\nclosed: 2026-10-02\narchived: 2026-10-03\nlog:\n- 2026-10-01 open created codescout:a\n---\n",
        );
        let (text, o) = r.check(false);
        assert_eq!(o.code, 1, "{text}");
        assert!(
            text.contains("l/2026-10-01-b.md: the log ends at \"open\""),
            "{text}"
        );
    }
    const PROMOTING_README: &str = "---\ntitle: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, promoted: terminal}\ninitial_status: open\n---\nBody.\n";

    /// A box whose readme declares `promoted: terminal`, with one entry `a` of status `promoted`
    /// whose body is `body`.
    fn promoted_entry(body: &str) -> Repo {
        let r = Repo::new();
        r.write("docs/boxes/l/l/readme.md", PROMOTING_README);
        r.write(
            "docs/boxes/l/l/a.md",
            &format!(
                "---\nentry_kind: f\ntitle: t\nstatus: promoted\nstatus_since: 2026-11-10\ncreated: 2026-11-10\nclosed: 2026-11-10\n---\n{body}"
            ),
        );
        r
    }

    #[test]
    fn check_reports_a_promoted_entry_with_no_promoted_to_line() {
        let r = promoted_entry("The text of the entry.\n");
        let (text, o) = r.check(false);
        assert_eq!(o.code, 1, "{text}");
        assert!(
            text.contains(
                "- a has the status promoted and no **Promoted to:** line; add the line or set another status\n"
            ),
            "{text}"
        );
        let f = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
        assert_eq!(f.promoted_without_target, ["a"]);
    }

    #[test]
    fn check_accepts_a_promoted_entry_with_a_promoted_to_line() {
        let r = promoted_entry("**Promoted to:** [[other]]\n");
        let (text, o) = r.check(false);
        assert_eq!(o.code, 0, "{text}");
        assert!(findings(&RepoGraph::new(r.0.path()), "l")
            .unwrap()
            .promoted_without_target
            .is_empty());
    }

    #[test]
    fn check_accepts_a_promoted_to_line_with_a_file_path() {
        let r = promoted_entry("**Promoted to:** docs/x.md\n");
        let (text, o) = r.check(false);
        assert_eq!(o.code, 0, "{text}");
    }

    #[test]
    fn a_promoted_to_label_that_is_prose_or_code_does_not_count() {
        for body in [
            "Note: **Promoted to:** [[other]]\n",
            "```\n**Promoted to:** [[other]]\n```\n",
        ] {
            let r = promoted_entry(body);
            let (text, o) = r.check(false);
            assert_eq!(o.code, 1, "{body}: {text}");
        }
    }

    #[test]
    fn an_entry_that_is_not_promoted_needs_no_promoted_to_line() {
        let r = Repo::new();
        r.entry("a", "open", &[]);
        let f = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
        assert!(f.promoted_without_target.is_empty());
    }

    #[test]
    fn the_promoted_finding_is_in_json() {
        let r = promoted_entry("The text of the entry.\n");
        let (_, o) = r.check(true);
        assert_eq!(o.code, 1, "{}", o.stdout);
        let v: Value = serde_json::from_str(&o.stdout).unwrap();
        assert_eq!(v["promoted_without_target"], serde_json::json!(["a"]));
    }

    const TEMPLATED: &str = "Intro.\n\n## Entry template\n\n**What:** <one line>\n\n**Next:** <step>\n\n## Rules\n\nx\n";
    const PLACEHOLDERS: &str = "**What:** <one line>\n\n**Next:** <step>";

    /// The box `l` with the template of [`TEMPLATED`] and the entry `a`: its status, more frontmatter
    /// lines and its body.
    fn templated_entry(status: &str, extra: &str, body: &str) -> Repo {
        let r = Repo::new();
        r.body(TEMPLATED);
        r.write(
            "docs/boxes/l/l/a.md",
            &format!(
                "---\nentry_kind: f\ntitle: t\nstatus: {status}\nstatus_since: 2026-11-10\ncreated: 2026-11-10\n{extra}---\n{body}"
            ),
        );
        r
    }

    // mutation: compare the body untrimmed, without the line ends made equal or with its relations; or drop
    // `unfilled_template` from `is_empty`, the text or either JSON object.
    #[test]
    fn an_open_entry_that_still_holds_the_template_is_a_finding() {
        for body in [
            format!("\n{PLACEHOLDERS}\n"),
            PLACEHOLDERS.to_string(),
            format!("\n\n{PLACEHOLDERS}\n\n\n"),
            format!("\n{PLACEHOLDERS}\n").replace('\n', "\r\n"),
            format!("\n{PLACEHOLDERS}\n\n## Relations\n\n**Relates to:** [[b]]\n"),
        ] {
            let r = templated_entry("open", "", &body);
            let (text, o) = r.check(false);
            assert_eq!(o.code, 1, "{body:?}: {text}");
            assert!(
                text.contains(
                    "unfilled entry template (1):\n- a: the body is still the unfilled `## Entry template`; `codescout box l/l edit a --text body -` replaces the whole body, a `## Relations` section too\n"
                ),
                "{text}"
            );
            let (_, o) = r.check(true);
            assert_eq!(o.code, 1, "{}", o.stdout);
            let v: Value = serde_json::from_str(&o.stdout).unwrap();
            assert_eq!(v["unfilled_template"], serde_json::json!(["a"]), "{v}");
        }
    }

    // mutation: drop the status or the `archived` filter, or test `contains` for the equality.
    #[test]
    fn a_filled_a_closed_and_an_archived_entry_are_no_unfilled_template() {
        let same = format!("\n{PLACEHOLDERS}\n");
        for (status, extra, body) in [
            ("open", "", format!("{same}\nMore.\n")),
            ("open", "", format!("{same}\n## Evidence\n\nA log.\n")),
            ("open", "", same.replace("<one line>", "It broke.")),
            ("open", "", String::new()),
            ("fixed", "closed: 2026-11-10\n", same.clone()),
            (
                "fixed",
                "closed: 2026-11-10\narchived: 2026-11-11\n",
                same.clone(),
            ),
            ("open", "archived: 2026-11-11\n", same.clone()),
        ] {
            let r = templated_entry(status, extra, &body);
            let f = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
            assert!(
                f.unfilled_template.is_empty(),
                "{status} {extra:?} {body:?}"
            );
        }
    }

    /// A readme with no `## Entry template` has nothing an entry can still hold.
    #[test]
    fn a_box_without_a_template_has_no_unfilled_template() {
        let r = Repo::new();
        r.entry("a", "open", &[]);
        let (text, o) = r.check(false);
        assert_eq!(o.code, 0, "{text}");
    }

    #[test]
    fn the_scope_line_comes_first() {
        let r = Repo::new();
        r.entry("a", "fixed", &["2026-11-10 open created codescout:a"]);
        let (text, _) = r.check(false);
        assert_eq!(
            text.lines().next().unwrap(),
            "check: l (docs/boxes/l/l). Scope: this collection folder and the names of the box's scripts; for its decisions, the documents they cite in other folders, and the documents of other repositories that its live entries cite, read-only. Not checked: that a `[[key]]` of this repository names an entry; `codescout call librarian '{\"action\":\"link_scan\"}'` lists the ones that name none."
        );
    }

    /// A box `l` with the readme `entry_kinds`, `judged`, `statuses` lines and `anchored_kinds: [law]`.
    fn judging_readme(entry_kinds: &str, judged: &str, statuses: &str) -> String {
        format!(
            "---\ntitle: L\nlifetime: ledger\nentry_kinds: {entry_kinds}\nanchored_kinds: [law]\n{judged}statuses: {statuses}\ninitial_status: new\n---\nBody.\n"
        )
    }

    #[test]
    fn a_judged_kind_outside_anchored_kinds_is_a_finding_and_the_box_still_loads() {
        let r = Repo::new();
        r.write(
            "docs/boxes/l/l/readme.md",
            &judging_readme(
                "[law, note]",
                "judged_kinds: [note]\n",
                "{new: open, superseded: terminal, dropped: terminal}",
            ),
        );
        let f = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
        assert_eq!(f.problems.len(), 1, "{:?}", f.problems);
        assert!(
            f.problems[0].contains("judged_kinds") && f.problems[0].contains("note"),
            "{:?}",
            f.problems
        );
    }

    // mutation: join `judged_kinds` (all listed) in the no-ending-status finding instead of `judged()`.
    #[test]
    fn a_box_that_judges_no_kind_gets_no_ending_status_finding_for_an_unjudgeable_one() {
        let r = Repo::new();
        r.write(
            "docs/boxes/l/l/readme.md",
            &judging_readme(
                "[law, note]",
                "judged_kinds: [note]\n",
                "{new: open, done: terminal}",
            ),
        );
        let f = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
        // `note` is not anchored, so the box judges nothing: one finding, about the unjudgeable kind.
        assert_eq!(f.problems.len(), 1, "{:?}", f.problems);
        assert!(
            !f.problems[0].contains("the box judges"),
            "{:?}",
            f.problems
        );
    }

    #[test]
    fn a_box_that_judges_a_kind_and_declares_neither_ending_status_is_a_finding() {
        let r = Repo::new();
        r.write(
            "docs/boxes/l/l/readme.md",
            &judging_readme(
                "[law]",
                "judged_kinds: [law]\n",
                "{new: open, done: terminal}",
            ),
        );
        let f = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
        assert_eq!(f.problems.len(), 1, "{:?}", f.problems);
        assert!(
            f.problems[0].contains("superseded") && f.problems[0].contains("dropped"),
            "{:?}",
            f.problems
        );
    }

    #[test]
    fn a_box_without_judged_kinds_gets_neither_finding() {
        let r = Repo::new();
        r.write(
            "docs/boxes/l/l/readme.md",
            &judging_readme("[law]", "", "{new: open, done: terminal}"),
        );
        let f = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
        assert!(f.problems.is_empty(), "{:?}", f.problems);
    }

    // mutation: drop the subset check (a shared kind that is not anchored does nothing, silently).
    #[test]
    fn a_shared_anchor_kind_outside_anchored_kinds_is_a_finding_and_a_listed_one_is_not() {
        let r = Repo::new();
        let readme = |shared: &str| {
            format!(
                "---\ntitle: L\nlifetime: ledger\nentry_kinds: [law, bug]\nanchored_kinds: [law]\nshared_anchor_kinds: {shared}\nstatuses: {{new: open, done: terminal}}\ninitial_status: new\n---\nBody.\n"
            )
        };
        r.write("docs/boxes/l/l/readme.md", &readme("[bug]"));
        let f = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
        assert_eq!(f.problems.len(), 1, "{:?}", f.problems);
        assert!(
            f.problems[0].contains("shared_anchor_kinds") && f.problems[0].contains("bug"),
            "{:?}",
            f.problems
        );

        r.write("docs/boxes/l/l/readme.md", &readme("[law]"));
        let f = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
        assert!(f.problems.is_empty(), "{:?}", f.problems);
    }

    // mutation: report a changed anchor of a kind the box does not judge, or skip the gone one.
    #[test]
    fn a_live_entry_of_an_anchored_kind_that_is_not_judged_is_a_finding_when_its_anchor_file_is_gone(
    ) {
        let r = Repo::new();
        r.write(
            "docs/boxes/b/b/readme.md",
            "---\ntitle: B\nlifetime: ledger\nentry_kinds: [bug]\nanchored_kinds: [bug]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\nBody.\n",
        );
        r.write("src/here.rs", "fn a() {}\n");
        let bug = |name: &str, status: &str, target: &str| {
            r.write(
                &format!("docs/boxes/b/b/{name}.md"),
                &format!(
                    "---\nentry_kind: bug\ntitle: t\nstatus: {status}\nstatus_since: 2026-11-01\ncreated: 2026-11-01\nanchors:\n- {target} sha256:{}\n---\nBody.\n",
                    "a".repeat(64)
                ),
            );
        };
        bug("2026-11-01-gone", "open", "src/gone.rs");
        // A changed file is not a finding: a bug is not judged, so its anchors only have to exist.
        bug("2026-11-02-changed", "open", "src/here.rs");
        // A closed entry is not live.
        bug("2026-11-03-closed", "done", "src/gone.rs");

        let f = findings(&RepoGraph::new(r.0.path()), "b").unwrap();
        assert_eq!(f.problems.len(), 1, "{:?}", f.problems);
        assert!(
            f.problems[0].contains("2026-11-01-gone.md")
                && f.problems[0].contains("anchor src/gone.rs is gone"),
            "{:?}",
            f.problems
        );
    }

    // mutation: print a finding as it is, so a line break in it starts a line of its own.
    #[test]
    fn a_finding_whose_text_holds_a_line_break_is_printed_on_one_line() {
        let r = Repo::new();
        r.write(
            "docs/boxes/b/b/readme.md",
            "---\ntitle: B\nlifetime: ledger\nentry_kinds: [bug]\nanchored_kinds: [bug]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\nBody.\n",
        );
        r.write(
            "docs/boxes/b/b/2026-11-01-gone.md",
            &format!(
                "---\nentry_kind: bug\ntitle: t\nstatus: open\nstatus_since: 2026-11-01\ncreated: 2026-11-01\nanchors:\n- \"docs/gone.md#A\\nB sha256:{}\"\n---\nBody.\n",
                "a".repeat(64)
            ),
        );
        let f = findings(&RepoGraph::new(r.0.path()), "b").unwrap();
        assert!(
            f.problems.iter().any(|p| p.contains("#A\nB is gone")),
            "the finding keeps its text: {:?}",
            f.problems
        );
        let text = render_text(&f, None);
        assert!(
            text.lines()
                .any(|l| l.starts_with("- ") && l.contains("#A B is gone")),
            "{text}"
        );
        assert!(!text.lines().any(|l| l.starts_with("B is gone")), "{text}");
    }

    /// A box that holds decisions: a decision ends as `superseded` or `dropped`, or is carried out as `done`.
    const DECISION_README: &str = "---\ntitle: D\nlifetime: ledger\nentry_kinds: [decision]\nstatuses: {open: open, done: terminal, superseded: terminal, dropped: terminal}\ninitial_status: open\n---\nBody.\n";

    impl Repo {
        /// A decision of the box `boxname`: `extra` is more frontmatter lines, `body` the text below.
        fn decision(
            &self,
            boxname: &str,
            name: &str,
            status: &str,
            created: &str,
            extra: &str,
            body: &str,
        ) {
            self.write(
                &format!("docs/boxes/{boxname}/{boxname}/{name}.md"),
                &format!(
                    "---\nentry_kind: decision\ntitle: t\nstatus: {status}\nstatus_since: {created}\ncreated: {created}\n{extra}---\n{body}\n"
                ),
            );
        }

        /// The decision `name` of `boxname`, superseded on `on` (it names no successor).
        fn superseded(&self, boxname: &str, name: &str, created: &str, on: &str) {
            self.decision(
                boxname,
                name,
                "superseded",
                created,
                &format!(
                    "closed: {on}\nlog:\n  - \"{created} open created me\"\n  - \"{on} open -> superseded me\"\n"
                ),
                "",
            );
        }

        /// The check of the box `key`: the report as text, and the outcome.
        fn check_of(&self, key: &str, json: bool) -> (String, Outcome) {
            let mut out = Vec::new();
            let o = check_box(
                Err("none"),
                &RepoGraph::new(self.0.path()),
                key,
                json,
                &[],
                &mut out,
            )
            .unwrap();
            (String::from_utf8(out).unwrap(), o)
        }
    }

    #[test]
    fn a_suspect_decision_is_a_finding_of_its_own_box_only() {
        let r = Repo::new();
        r.write("docs/boxes/l/l/readme.md", DECISION_README);
        r.write("docs/boxes/s/s/readme.md", DECISION_README);
        // `A` of box `l` rests on `b` of box `s`, which left force after `A` was set.
        r.decision(
            "l",
            "2026-11-01-a",
            "open",
            "2026-11-01",
            "",
            "**Rests on:** [[2026-11-02-b]]",
        );
        r.superseded("s", "2026-11-02-b", "2026-11-02", "2026-11-10");
        // `c` of box `s` names `A` as where it came from (a backward label: it rests on nothing),
        // so `A` is loaded into the check of `s` and must still not be a finding of `s`.
        r.decision(
            "s",
            "2026-11-03-c",
            "open",
            "2026-11-03",
            "",
            "**Promoted from:** [[2026-11-01-a]]",
        );

        let (text, o) = r.check_of("l", false);
        assert_eq!(o.code, 1, "{text}");
        assert!(
            text.contains("suspect decisions (1):\n- docs/boxes/l/l/2026-11-01-a.md: suspect: rests on [[2026-11-02-b]], which was superseded\n"),
            "{text}"
        );
        let f = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
        assert_eq!(f.suspect.len(), 1, "{f:?}");
        assert!(f.supersedes_target_live.is_empty(), "{f:?}");

        // The suspect decision belongs to `l`: the box `s`, which holds the superseded `b` and the
        // fresh `c`, has no finding.
        let (text, o) = r.check_of("s", false);
        assert_eq!(o.code, 0, "{text}");
        assert!(text.contains("no findings."), "{text}");

        // `--json`: both new keys are arrays of strings.
        let (_, o) = r.check_of("l", true);
        let v: Value = serde_json::from_str(&o.stdout).unwrap();
        assert_eq!(v["suspect"], json!([f.suspect[0]]), "{v}");
        assert_eq!(v["supersedes_target_live"], json!([]), "{v}");
        let (_, o) = r.check_of("s", true);
        let v: Value = serde_json::from_str(&o.stdout).unwrap();
        assert_eq!(v["suspect"], json!([]), "{v}");
    }

    #[test]
    fn a_hand_written_supersedes_line_on_a_live_target_is_a_finding_that_names_the_command() {
        let r = Repo::new();
        r.write("docs/boxes/l/l/readme.md", DECISION_README);
        r.write("docs/boxes/s/s/readme.md", DECISION_README);
        r.decision("l", "2026-11-01-old", "open", "2026-11-01", "", "");
        r.decision(
            "l",
            "2026-11-05-new",
            "open",
            "2026-11-05",
            "",
            "**Supersedes:** [[2026-11-01-old]]",
        );
        let (text, o) = r.check_of("l", false);
        assert_eq!(o.code, 1, "{text}");
        assert!(
            text.contains("supersedes with a live target (1):\n- docs/boxes/l/l/2026-11-05-new.md: supersedes [[2026-11-01-old]], which is still in force; run `codescout box l close 2026-11-01-old superseded`\n"),
            "{text}"
        );
        let f = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
        assert!(
            f.suspect.is_empty(),
            "a supersession is a note, not a reason: {f:?}"
        );

        // The command names the box that holds the target: here another box.
        r.decision("s", "2026-11-02-far", "open", "2026-11-02", "", "");
        r.decision(
            "l",
            "2026-11-06-newer",
            "open",
            "2026-11-06",
            "",
            "**Supersedes:** [[2026-11-02-far]]",
        );
        let (text, _) = r.check_of("l", false);
        assert!(
            text.contains("2026-11-06-newer.md: supersedes [[2026-11-02-far]], which is still in force; run `codescout box s close 2026-11-02-far superseded`"),
            "{text}"
        );

        // Closing the targets as superseded clears both findings.
        r.superseded("l", "2026-11-01-old", "2026-11-01", "2026-11-05");
        r.superseded("s", "2026-11-02-far", "2026-11-02", "2026-11-06");
        let (text, o) = r.check_of("l", false);
        assert_eq!(o.code, 0, "{text}");
        assert!(text.contains("no findings."), "{text}");
    }
    // mutation: the live target is found with `doc_of`, which refuses a key that a plan shares.
    #[test]
    fn a_live_target_whose_key_is_also_a_plan_stem_is_still_a_finding_naming_its_box() {
        let r = Repo::new();
        r.write("docs/boxes/l/l/readme.md", DECISION_README);
        r.write("docs/boxes/s/s/readme.md", DECISION_README);
        r.decision("s", "2026-11-02-far", "open", "2026-11-02", "", "");
        r.write(
            "docs/plans/2026-11-02-far.md",
            "---\ntitle: plan\n---\nthe plan\n",
        );
        r.decision(
            "l",
            "2026-11-06-newer",
            "open",
            "2026-11-06",
            "",
            "**Supersedes:** [[2026-11-02-far]]",
        );
        let (text, o) = r.check_of("l", false);
        assert_eq!(o.code, 1, "{text}");
        assert!(
            text.contains("2026-11-06-newer.md: supersedes [[2026-11-02-far]], which is still in force; run `codescout box s close 2026-11-02-far superseded`"),
            "{text}"
        );
    }

    #[test]
    fn a_box_with_no_decision_is_judged_without_listing_the_repository() {
        // A directory with no repository: the listing would fail. The box holds no decision, so
        // none is made, and the report is the one it always was.
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("docs/boxes/l/l");
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(p.join("readme.md"), README).unwrap();
        let f = findings(&RepoGraph::new(dir.path()), "l").unwrap();
        assert!(f.is_empty(), "{f:?}");
    }

    // ---- `ref` fields ----

    /// The target collection `cases` of the box `t`: `draft` and `labelled` are live, `retired` ends.
    const CASES_README: &str = "---\ntitle: C\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {draft: open, labelled: open, retired: terminal}\ninitial_status: draft\n---\nBody.\n";

    /// The box `l` with a `ref` field `case` (`fields_yaml` after `fields:`) and the collection
    /// `cases` with one entry, `2026-11-01-a`, in `case_status`.
    fn ref_repo(fields_yaml: &str, case_status: &str) -> Repo {
        let r = Repo::new();
        r.write(
            "docs/boxes/l/l/readme.md",
            &README.replace("---\nBody.", &format!("fields:\n{fields_yaml}---\nBody.")),
        );
        r.write("docs/boxes/t/cases/readme.md", CASES_README);
        r.write(
            "docs/boxes/t/cases/2026-11-01-a.md",
            &format!(
                "---\nentry_kind: f\ntitle: t\nstatus: {case_status}\nstatus_since: 2026-11-10\ncreated: 2026-11-10\n---\n"
            ),
        );
        r
    }

    const CASE_LABELLED: &str = "  case: {type: ref, to: cases, status: [labelled]}\n";

    /// An entry `name` of the box `l` in `status` whose `case` is `value`.
    fn citing(r: &Repo, name: &str, status: &str, value: &str) {
        let closed = if status == "fixed" {
            "closed: 2026-11-10\n"
        } else {
            ""
        };
        r.write(
            &format!("docs/boxes/l/l/{name}.md"),
            &format!(
                "---\nentry_kind: f\ntitle: t\nstatus: {status}\nstatus_since: 2026-11-10\ncreated: 2026-11-10\n{closed}case: {value}\n---\n"
            ),
        );
    }

    #[test]
    fn check_flags_a_ref_whose_target_left_the_allowed_status() {
        let r = ref_repo(CASE_LABELLED, "labelled");
        citing(&r, "s", "open", "2026-11-01-a");
        let (text, o) = r.check(false);
        assert_eq!(o.code, 0, "a cited labelled case holds: {text}");
        assert!(!text.contains("refs ("), "{text}");

        r.write(
            "docs/boxes/t/cases/2026-11-01-a.md",
            "---\nentry_kind: f\ntitle: t\nstatus: draft\nstatus_since: 2026-11-11\ncreated: 2026-11-10\n---\n",
        );
        let (text, o) = r.check(false);
        assert_eq!(o.code, 1, "{text}");
        assert!(
            text.contains("refs (1):\n- docs/boxes/l/l/s.md: case: entry \"2026-11-01-a\" of cases has status \"draft\", not labelled;"),
            "{text}"
        );
        let o = check_box(
            Err("none"),
            &RepoGraph::new(r.0.path()),
            "l",
            true,
            &[],
            &mut Vec::new(),
        )
        .unwrap();
        let v: Value = serde_json::from_str(&o.stdout).unwrap();
        assert_eq!(v["refs"].as_array().unwrap().len(), 1, "{v}");
    }

    #[test]
    fn check_flags_a_ref_to_a_missing_key() {
        let r = ref_repo(CASE_LABELLED, "labelled");
        citing(&r, "s", "open", "2026-11-09-gone");
        let (text, o) = r.check(false);
        assert_eq!(o.code, 1, "{text}");
        assert!(
            text.contains(
                "- docs/boxes/l/l/s.md: case: \"2026-11-09-gone\" is no entry of collection cases;"
            ),
            "{text}"
        );
    }

    #[test]
    fn check_does_not_read_a_closed_entry() {
        let r = ref_repo(CASE_LABELLED, "draft");
        citing(&r, "s", "fixed", "2026-11-09-gone");
        let (text, o) = r.check(false);
        assert_eq!(o.code, 0, "{text}");
        assert!(!text.contains("refs ("), "{text}");
    }

    #[test]
    fn check_flags_a_ref_field_whose_to_is_unresolved_or_names_an_undeclared_status() {
        // Two live entries cite the same field: the readme's problem is said once.
        let r = ref_repo(
            "  case: {type: ref, to: cases, status: [labelled, nope]}\n  other: {type: ref, to: nowhere}\n",
            "labelled",
        );
        citing(&r, "s1", "open", "2026-11-01-a");
        citing(&r, "s2", "open", "2026-11-01-a");
        // A live entry that sets `other` too: its per-entry problems are dropped, not repeated.
        r.write(
            "docs/boxes/l/l/s3.md",
            "---\nentry_kind: f\ntitle: t\nstatus: open\nstatus_since: 2026-11-10\ncreated: 2026-11-10\ncase: 2026-11-01-a\nother: x\n---\n",
        );
        let (text, o) = r.check(false);
        assert_eq!(o.code, 1, "{text}");
        assert!(!text.contains("s3.md:"), "{text}");
        assert_eq!(
            text.matches("docs/boxes/l/l/readme.md: case: status \"nope\" in the readme is no status of collection cases").count(),
            1,
            "{text}"
        );
        assert_eq!(
            text.matches("docs/boxes/l/l/readme.md: other: no collection \"nowhere\" exists")
                .count(),
            1,
            "{text}"
        );
        assert!(text.contains("refs (2):"), "{text}");
    }

    #[test]
    fn check_on_a_collection_without_a_ref_field_adds_nothing() {
        let r = Repo::new();
        r.entry("a", "open", &[]);
        // A collection that would not load as a target changes nothing for a box with no `ref` field.
        r.write("docs/boxes/q/cases/readme.md", CASES_README);
        r.write("docs/boxes/w/cases/readme.md", CASES_README);
        let f = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
        assert!(f.refs.is_empty(), "{f:?}");
        let (text, o) = r.check(false);
        assert_eq!(o.code, 0, "{text}");
        assert!(!text.contains("refs"), "{text}");
    }

    // ---- entry files: `files/`, `.hidden/` ----

    const FILES_DIR_L: &str = "docs/boxes/l/l";

    /// A repository whose git ignores nothing but the repository's own `.gitignore` (a global
    /// excludes file of the developer must not decide these tests).
    fn file_repo() -> Repo {
        let r = Repo::new();
        let empty = r.0.path().join(".git").join("empty-excludes");
        std::fs::write(&empty, "").unwrap();
        let mut c = std::process::Command::new("git");
        c.args(["config", "core.excludesFile"])
            .arg(&empty)
            .current_dir(r.0.path());
        for var in crate::util::git_env::GIT_REDIRECTING_ENV {
            c.env_remove(var);
        }
        assert!(c.status().unwrap().success());
        r
    }

    /// An entry of the box `l` with `status` (`closed` is written for `fixed`) and `body`.
    fn body_entry(r: &Repo, name: &str, status: &str, body: &str) {
        let closed = if status == "fixed" {
            "closed: 2026-11-10\n"
        } else {
            ""
        };
        r.write(
            &format!("{FILES_DIR_L}/{name}.md"),
            &format!(
                "---\nentry_kind: f\ntitle: t\nstatus: {status}\nstatus_since: 2026-11-10\ncreated: 2026-11-10\n{closed}---\n{body}"
            ),
        );
    }

    fn ignore_hidden_line(r: &Repo) {
        r.write(".gitignore", ".hidden/\n");
    }

    #[test]
    fn check_reports_a_files_folder_with_no_entry() {
        let r = file_repo();
        body_entry(&r, "a", "open", "text\n");
        r.write(&format!("{FILES_DIR_L}/files/a/x.txt"), "x");
        r.write(&format!("{FILES_DIR_L}/files/zzz/x.txt"), "x");
        let (text, o) = r.check(false);
        assert_eq!(o.code, 1, "{text}");
        assert!(
            text.contains(&format!(
                "- {FILES_DIR_L}/files/zzz/: no entry of this box has the key zzz; move it to the entry's key, or delete the folder\n"
            )),
            "{text}"
        );
        assert!(!text.contains("files/a/: no entry"), "{text}");
    }

    #[test]
    fn check_does_not_report_the_files_folder_of_an_archived_entry() {
        let r = file_repo();
        r.write(
            &format!("{FILES_DIR_L}/2026-10-01-b.md"),
            "---\nentry_kind: f\ntitle: t\nstatus: fixed\nstatus_since: 2026-10-02\ncreated: 2026-10-01\nclosed: 2026-10-02\narchived: 2026-10-03\nlog:\n- 2026-10-01 fixed created codescout:a\n---\n",
        );
        let key = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
        assert!(key.log_disagreements.is_empty(), "{key:?}");
        let loaded = load_collection_lenient(r.0.path(), "l").unwrap();
        let archived_key = loaded.node().entries[0].key.to_string();
        r.write(&format!("{FILES_DIR_L}/files/{archived_key}/x.txt"), "x");
        let (text, o) = r.check(false);
        assert!(!text.contains("no entry of this box"), "{text}");
        assert_eq!(o.code, 0, "{text}");
    }

    #[test]
    fn check_reports_a_broken_files_link_of_a_live_entry() {
        let r = file_repo();
        body_entry(
            &r,
            "a",
            "open",
            "See files/a/there.txt and files/a/gone.txt.\n",
        );
        r.write(&format!("{FILES_DIR_L}/files/a/there.txt"), "x");
        let (text, o) = r.check(false);
        assert_eq!(o.code, 1, "{text}");
        assert!(
            text.contains(&format!(
                "- {FILES_DIR_L}/a.md: links files/a/gone.txt, which does not exist; attach the file again or edit the link\n"
            )),
            "{text}"
        );
        assert!(!text.contains("there.txt"), "{text}");
    }

    #[test]
    fn check_reads_a_link_written_in_markdown_bold() {
        let r = file_repo();
        body_entry(
            &r,
            "a",
            "open",
            "**files/a/gone.txt** and **files/a/there.txt** and **files/a/*.pdf**\n",
        );
        r.write(&format!("{FILES_DIR_L}/files/a/there.txt"), "x");
        let (text, o) = r.check(false);
        assert_eq!(o.code, 1, "{text}");
        assert!(
            text.contains("links files/a/gone.txt, which does not exist"),
            "{text}"
        );
        assert!(!text.contains("there.txt"), "{text}");
        assert!(!text.contains(".pdf"), "{text}");
    }

    #[test]
    fn check_reads_a_link_to_its_end_and_strips_trailing_punctuation() {
        let r = file_repo();
        body_entry(
            &r,
            "a",
            "open",
            "(see [the shot](files/a/s.png)), `files/a/t.txt`, <files/a/u.txt>; files/a/v.txt, \"files/a/missing.txt\".\n",
        );
        for f in ["s.png", "t.txt", "u.txt", "v.txt"] {
            r.write(&format!("{FILES_DIR_L}/files/a/{f}"), "x");
        }
        let (text, o) = r.check(false);
        assert_eq!(o.code, 1, "{text}");
        assert!(
            text.contains("a.md: links files/a/missing.txt, which does not exist; attach the file again or edit the link\n"),
            "{text}"
        );
        assert_eq!(text.matches("which does not exist").count(), 1, "{text}");
    }

    #[test]
    fn check_accepts_a_link_written_with_the_collection_prefix() {
        let r = file_repo();
        body_entry(
            &r,
            "a",
            "open",
            &format!("{FILES_DIR_L}/files/a/x.txt and {FILES_DIR_L}/files/a/no.txt\n"),
        );
        r.write(&format!("{FILES_DIR_L}/files/a/x.txt"), "x");
        let (text, _) = r.check(false);
        assert!(
            text.contains("a.md: links files/a/no.txt, which does not exist; attach the file again or edit the link\n"),
            "{text}"
        );
        assert_eq!(text.matches("which does not exist").count(), 1, "{text}");
    }

    #[test]
    fn check_ignores_text_that_is_not_a_link_below_the_box() {
        let r = file_repo();
        body_entry(
            &r,
            "a",
            "open",
            "profiles/a/x and files/a and files/a/ and ../files/a/x.txt and other/files/a/x.txt\n",
        );
        let (text, o) = r.check(false);
        assert_eq!(o.code, 0, "{text}");
    }

    #[test]
    fn check_notes_a_missing_hidden_link_as_not_on_this_machine() {
        let r = file_repo();
        ignore_hidden_line(&r);
        body_entry(&r, "a", "open", "Log in .hidden/a/session.log please.\n");
        let (text, o) = r.check(false);
        assert_eq!(o.code, 0, "{text}");
        assert!(
            text.contains(&format!(
                "notes (1):\n- {FILES_DIR_L}/a.md: links .hidden/a/session.log, which is not on this machine\n"
            )),
            "{text}"
        );
        assert!(text.contains("no findings."), "{text}");
    }

    #[test]
    fn check_skips_the_links_of_a_closed_entry() {
        let r = file_repo();
        body_entry(
            &r,
            "a",
            "fixed",
            "Was files/a/gone.txt and .hidden/a/gone.log\n",
        );
        let (text, o) = r.check(false);
        assert_eq!(o.code, 0, "{text}");
        assert!(!text.contains("gone"), "{text}");
    }

    #[test]
    fn check_reports_an_unignored_hidden_folder_only_when_it_exists() {
        let r = file_repo();
        body_entry(&r, "a", "open", "text\n");
        let (text, o) = r.check(false);
        assert_eq!(o.code, 0, "{text}");
        r.write(&format!("{FILES_DIR_L}/.hidden/a/s.log"), "x");
        let (text, o) = r.check(false);
        assert_eq!(o.code, 1, "{text}");
        assert!(
            text.contains(
                "- .hidden/ of this box is not ignored by git, so its files are visible to git \
                 status; add the line .hidden/ to .gitignore\n"
            ),
            "{text}"
        );
        ignore_hidden_line(&r);
        let (text, o) = r.check(false);
        assert_eq!(o.code, 0, "{text}");
        // A `!` line overrides the line: adding it again is no remedy, the override is named.
        r.write("docs/.gitignore", "!.hidden/\n");
        let (text, o) = r.check(false);
        assert_eq!(o.code, 1, "{text}");
        assert!(
            text.contains(
                "- .hidden/ of this box is not ignored by git, so its files are visible to git \
                 status: docs/.gitignore has a `!` line for .hidden, which overrides the line \
                 .hidden/; remove that override\n"
            ),
            "{text}"
        );
    }

    #[test]
    fn check_counts_a_machine_local_ignore_as_ignored() {
        let r = file_repo();
        body_entry(&r, "a", "open", "text\n");
        r.write(&format!("{FILES_DIR_L}/.hidden/a/s.log"), "x");
        r.write(".git/info/exclude", ".hidden/\n");
        let (text, o) = r.check(false);
        assert_eq!(o.code, 0, "{text}");
    }

    #[test]
    fn check_says_nothing_about_loose_hidden_files() {
        let r = file_repo();
        ignore_hidden_line(&r);
        body_entry(&r, "a", "open", "text\n");
        r.write(&format!("{FILES_DIR_L}/.hidden/loose.txt"), "x");
        r.write(&format!("{FILES_DIR_L}/.hidden/nobody/x.txt"), "x");
        let (text, o) = r.check(false);
        assert_eq!(o.code, 0, "{text}");
        assert!(text.contains("no findings."), "{text}");
        assert!(!text.contains("notes"), "{text}");
        assert!(
            !text.contains("nobody") && !text.contains("loose"),
            "{text}"
        );
    }

    #[test]
    fn check_notes_a_committed_file_over_5_mb() {
        let r = file_repo();
        body_entry(&r, "a", "open", "text\n");
        let big = r.0.path().join(FILES_DIR_L).join("files/a/big.bin");
        std::fs::create_dir_all(big.parent().unwrap()).unwrap();
        std::fs::File::create(&big)
            .unwrap()
            .set_len(6 * 1024 * 1024)
            .unwrap();
        let small = r.0.path().join(FILES_DIR_L).join("files/a/exact.bin");
        std::fs::File::create(&small)
            .unwrap()
            .set_len(5 * 1024 * 1024)
            .unwrap();
        let (text, o) = r.check(false);
        assert_eq!(o.code, 0, "{text}");
        assert!(
            text.contains(&format!(
                "- {FILES_DIR_L}/files/a/big.bin: 6.0 MB, committed; attach it with --hidden to keep it out of git\n"
            )),
            "{text}"
        );
        assert!(!text.contains("exact.bin"), "{text}");
    }

    // The big-file scan shares the walk of `show`, which counts a link by its target's size; the note
    // must still skip a link (git commits it as a small blob) and read nested folders.
    #[cfg(unix)]
    #[test]
    fn check_does_not_note_a_link_to_a_big_file_but_notes_one_in_a_nested_folder() {
        let r = file_repo();
        body_entry(&r, "a", "open", "text\n");
        let dir = r.0.path().join(FILES_DIR_L).join("files/a");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let big = dir.join("sub/big.bin");
        std::fs::File::create(&big)
            .unwrap()
            .set_len(6 * 1024 * 1024)
            .unwrap();
        std::os::unix::fs::symlink(&big, dir.join("link.bin")).unwrap();
        let (text, o) = r.check(false);
        assert_eq!(o.code, 0, "{text}");
        assert!(text.contains("files/a/sub/big.bin: 6.0 MB"), "{text}");
        assert!(!text.contains("link.bin"), "{text}");
    }

    #[test]
    fn check_of_a_box_with_entry_files_is_clean() {
        let r = file_repo();
        ignore_hidden_line(&r);
        body_entry(
            &r,
            "a",
            "open",
            "Shot files/a/s.png and log .hidden/a/s.log\n",
        );
        r.write(&format!("{FILES_DIR_L}/files/a/s.png"), "x");
        r.write(&format!("{FILES_DIR_L}/.hidden/a/s.log"), "x");
        let (text, o) = r.check(false);
        assert_eq!(o.code, 0, "{text}");
        assert!(text.contains("no findings."), "{text}");
    }

    /// `check` of the box `l` with an open entry `a` whose body is `body`, and the files `files`
    /// (paths below the box folder) on disk.
    fn link_check(body: &str, files: &[&str]) -> (String, Outcome) {
        let r = file_repo();
        ignore_hidden_line(&r);
        body_entry(&r, "a", "open", body);
        for f in files {
            r.write(&format!("{FILES_DIR_L}/{f}"), "x");
        }
        r.check(false)
    }

    fn assert_clean(body: &str, files: &[&str]) {
        let (text, o) = link_check(body, files);
        assert_eq!(o.code, 0, "{body:?}: {text}");
        assert!(text.contains("no findings."), "{body:?}: {text}");
    }

    #[test]
    fn a_link_to_a_name_with_spaces_is_found_by_its_words() {
        assert_clean("see files/a/my file.pdf for it\n", &["files/a/my file.pdf"]);
        let (text, o) = link_check("see files/a/my gone.pdf for it\n", &[]);
        assert_eq!(o.code, 1, "{text}");
        assert!(
            text.contains("a.md: links files/a/my, which does not exist; attach the file again or edit the link\n"),
            "{text}"
        );
    }

    #[test]
    fn a_link_loses_a_trailing_colon_question_bang_and_line_number() {
        for body in [
            "files/a/d.pdf: it says\n",
            "files/a/d.pdf? and\n",
            "files/a/d.pdf! and\n",
            "files/a/d.pdf:12 and\n",
            "files/a/d.pdf:12.\n",
            "**files/a/d.pdf**\n",
        ] {
            assert_clean(body, &["files/a/d.pdf"]);
        }
        let (text, o) = link_check("files/a/gone.py:12 here\n", &[]);
        assert_eq!(o.code, 1, "{text}");
        assert!(text.contains("links files/a/gone.py, which"), "{text}");
    }

    #[test]
    fn a_markdown_destination_is_taken_whole_and_percent_decoded() {
        assert_clean("[x](files/a/my%20file.pdf)\n", &["files/a/my file.pdf"]);
        assert_clean(
            "[x](<files/a/sp ace.pdf>) and more\n",
            &["files/a/sp ace.pdf"],
        );
        let (text, o) = link_check("[x](<files/a/no such.pdf>) and more\n", &[]);
        assert_eq!(o.code, 1, "{text}");
        assert!(
            text.contains("links files/a/no such.pdf, which does not exist; attach the file again or edit the link\n"),
            "{text}"
        );
    }

    #[test]
    fn a_placeholder_pattern_or_a_key_of_no_entry_is_not_a_link() {
        for body in [
            "files/KEY/x.py\n",
            "files/{key}/x.py\n",
            "files/a/*.png\n",
            "files/a/\u{2026}\n",
            "files/other/x.py\n",
            ".hidden/other/x.log\n",
        ] {
            assert_clean(body, &[]);
        }
    }

    #[test]
    fn a_broken_link_of_a_real_key_is_a_finding_and_a_hidden_one_a_note() {
        let (text, o) = link_check("files/a/gone.pdf and .hidden/a/gone.log\n", &[]);
        assert_eq!(o.code, 1, "{text}");
        assert!(
            text.contains(&format!(
                "- {FILES_DIR_L}/a.md: links files/a/gone.pdf, which does not exist; attach the file again or edit the link\n"
            )),
            "{text}"
        );
        assert!(
            text.contains(&format!(
                "- {FILES_DIR_L}/a.md: links .hidden/a/gone.log, which is not on this machine\n"
            )),
            "{text}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_in_files_is_not_a_committed_big_file() {
        let r = file_repo();
        body_entry(&r, "a", "open", "text\n");
        let big = r.0.path().join("target-of-link.bin");
        std::fs::File::create(&big)
            .unwrap()
            .set_len(6 * 1024 * 1024)
            .unwrap();
        let link = r.0.path().join(FILES_DIR_L).join("files/a/link.bin");
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&big, &link).unwrap();
        let (text, o) = r.check(false);
        assert_eq!(o.code, 0, "{text}");
        assert!(!text.contains("committed"), "{text}");
    }

    #[test]
    fn check_json_has_a_files_array() {
        let r = file_repo();
        body_entry(&r, "a", "open", "files/a/gone.txt\n");
        r.write(&format!("{FILES_DIR_L}/files/zzz/x.txt"), "x");
        let (text, o) = r.check(true);
        assert_eq!(o.code, 1, "{text}");
        let v: serde_json::Value = serde_json::from_str(o.stdout.trim()).unwrap();
        let files = v["files"].as_array().unwrap();
        assert_eq!(files.len(), 2, "{v}");
        assert!(files.iter().any(|l| l
            .as_str()
            .unwrap()
            .contains("no entry of this box has the key zzz")));
        let clean = file_repo();
        let (_, o) = clean.check(true);
        let v: serde_json::Value = serde_json::from_str(o.stdout.trim()).unwrap();
        assert_eq!(v["files"], serde_json::json!([]));
    }

    #[test]
    fn json_has_the_shape_and_no_script_means_ran_false() {
        let r = Repo::new();
        r.entry("a", "fixed", &["2026-11-10 open created codescout:a"]);
        let (text, o) = r.check(true);
        assert_eq!(text, "", "JSON mode writes nothing to the stream");
        assert_eq!(o.code, 1);
        let v: Value = serde_json::from_str(&o.stdout).unwrap();
        assert_eq!(v["shown"], true);
        assert!(v["scope"].as_str().unwrap().starts_with("check: l ("));
        assert_eq!(v["problems"], json!([]));
        assert_eq!(v["log_disagreements"].as_array().unwrap().len(), 1);
        assert_eq!(v["box_check"], json!({"code": null, "ran": false}));
    }

    #[test]
    fn a_check_py_that_cannot_run_without_a_binary_is_not_done() {
        let r = Repo::new();
        r.write("docs/boxes/l/l/scripts/check.py", "print(1)\n");
        let (text, o) = r.check(false);
        assert_eq!(o.code, 2);
        assert_eq!(text, "", "nothing printed before the refusal");
        assert!(o.stdout.starts_with("NOT DONE — "), "{o:?}");
    }

    #[test]
    fn a_script_without_an_index_line_is_a_finding() {
        let r = Repo::new();
        r.write("docs/boxes/l/l/scripts/a.ts", "x");
        r.write("docs/boxes/l/l/scripts/index.md", "# Index\n");
        let f = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
        assert_eq!(f.scripts_index.len(), 1, "{:?}", f.scripts_index);
        assert!(!f.is_empty(), "a scripts index finding alone is a finding");
        let text = render_text(&f, None);
        assert!(text.contains("scripts index (1):\n"), "{text}");
        assert!(
            text.contains("docs/boxes/l/l/scripts/a.ts: no line in"),
            "{text}"
        );
    }

    #[test]
    fn a_collection_without_scripts_has_no_scripts_index_finding() {
        let r = Repo::new();
        let f = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
        assert!(f.scripts_index.is_empty());
        assert!(render_text(&f, None).contains("no findings.\n"));
    }

    #[test]
    fn an_index_that_matches_the_folder_is_clean() {
        let r = Repo::new();
        r.write("docs/boxes/l/l/scripts/a.ts", "x");
        r.write(
            "docs/boxes/l/l/scripts/index.md",
            "- `a.ts`: does a. Run: `node a.ts`.\n",
        );
        let f = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
        assert!(f.scripts_index.is_empty(), "{:?}", f.scripts_index);
        assert!(render_text(&f, None).contains("no findings.\n"));
    }

    #[test]
    fn the_scripts_index_finding_is_in_the_json_report() {
        let r = Repo::new();
        r.write("docs/boxes/l/l/scripts/a.ts", "x");
        r.write("docs/boxes/l/l/scripts/index.md", "# Index\n");
        let (text, o) = r.check(true);
        let v: Value = serde_json::from_str(o.stdout.trim()).unwrap();
        assert_eq!(v["scripts_index"].as_array().unwrap().len(), 1, "{text}{v}");
    }

    #[test]
    fn a_script_with_a_core_name_is_a_finding_and_check_py_is_not() {
        let r = Repo::new();
        r.write("docs/boxes/l/l/scripts/find.py", "\"\"\"Shadow.\"\"\"\n");
        let f = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
        assert_eq!(f.shadowed, ["docs/boxes/l/l/scripts/find.py".to_string()]);
        assert!(!f.is_empty(), "a shadowed script alone is a finding");
        let text = render_text(&f, None);
        assert!(
            text.contains(
                "- docs/boxes/l/l/scripts/find.py: a script with the name of a core verb is never run; give it another name\n"
            ),
            "{text}"
        );
        // `check.py` runs after the findings: it is no shadowed script.
        std::fs::remove_file(r.0.path().join("docs/boxes/l/l/scripts/find.py")).unwrap();
        r.write("docs/boxes/l/l/scripts/check.py", "print(1)\n");
        let f = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
        assert!(f.shadowed.is_empty(), "{f:?}");
        assert!(f.is_empty(), "{f:?}");
    }

    // mutation: every shadowed script is said to have the name of a core verb.
    #[test]
    fn a_script_with_a_natural_verb_name_is_a_finding_that_names_the_type() {
        let r = Repo::new();
        r.write(
            "docs/boxes/l/l/readme.md",
            "---\ntitle: L\nlifetime: ledger\ntype: bug\n---\n",
        );
        r.write("docs/boxes/l/l/scripts/fix.py", "\"\"\"Shadow.\"\"\"\n");
        let text = render_text(&findings(&RepoGraph::new(r.0.path()), "l").unwrap(), None);
        assert!(
            text.contains(
                "- docs/boxes/l/l/scripts/fix.py: a script with the name of a verb of the box's type is never run; give it another name\n"
            ),
            "{text}"
        );
    }

    /// An entry file of the box `l` whose bytes are not UTF-8.
    fn write_unreadable(r: &Repo, name: &str) {
        let p = r.0.path().join(format!("docs/boxes/l/l/{name}.md"));
        std::fs::write(p, [0xffu8, 0xfe, b'\n']).unwrap();
    }

    #[test]
    fn a_file_that_is_not_utf8_is_a_finding_and_the_rest_of_the_box_is_checked() {
        let r = Repo::new();
        r.entry("good", "open", &["2026-11-10 open created codescout:a"]);
        r.entry("hand", "fixed", &["2026-11-10 open created codescout:a"]);
        write_unreadable(&r, "bad");
        let f = findings(&RepoGraph::new(r.0.path()), "l").unwrap();
        assert!(!f.is_empty(), "{f:?}");
        assert_eq!(f.unread.len(), 1, "{f:?}");
        assert!(
            f.unread[0].rel_path.starts_with("docs/boxes/l/l/bad.md"),
            "{f:?}"
        );
        assert_eq!(
            f.log_disagreements.len(),
            1,
            "the other entries are still checked: {f:?}"
        );
        assert!(
            f.problems.is_empty(),
            "no second, misleading problem for the unread file: {f:?}"
        );
        let (text, o) = r.check(false);
        assert_eq!(o.code, 1, "{text}");
        assert!(
            text.contains("unread files (1):\n- docs/boxes/l/l/bad.md: not read: "),
            "{text}"
        );
    }

    #[test]
    fn a_file_that_is_not_utf8_alone_exits_1_and_json_lists_it() {
        let r = Repo::new();
        r.entry("good", "open", &["2026-11-10 open created codescout:a"]);
        write_unreadable(&r, "bad");
        let (_, o) = r.check(true);
        assert_eq!(o.code, 1);
        let v: Value = serde_json::from_str(&o.stdout).unwrap();
        // The same shape and texts as `list --json`: `{path, reason}`, the reason whole.
        let loaded = load_collection_lenient(r.0.path(), "l").unwrap();
        assert_eq!(loaded.unread.len(), 1);
        assert_eq!(
            v["unread"],
            json!([{"path": "docs/boxes/l/l/bad.md", "reason": loaded.unread[0].reason}]),
            "{v}"
        );
        // A clean box has an empty `unread` and exits 0.
        let clean = Repo::new();
        clean.entry("a", "open", &["2026-11-10 open created codescout:a"]);
        let (_, o) = clean.check(true);
        let v: Value = serde_json::from_str(&o.stdout).unwrap();
        assert_eq!(v["unread"], json!([]), "{v}");
        assert_eq!(o.code, 0);
    }

    #[test]
    fn an_unknown_box_or_a_key_with_a_slash_is_an_error() {
        let r = Repo::new();
        let mut out = Vec::new();
        for key in ["nope", "l/../x"] {
            let e = check_box(
                Err("none"),
                &RepoGraph::new(r.0.path()),
                key,
                false,
                &[],
                &mut out,
            )
            .unwrap_err();
            assert!(!format!("{e}").is_empty());
        }
        assert!(out.is_empty());
    }
}

#[cfg(test)]
mod outside_evidence_tests {
    use super::*;

    // mutation: a path inside the repository is read as outside, a trailing full stop stays in the
    // path, a longer path that merely contains /tmp/ is taken, or a path is listed twice.
    #[test]
    fn the_paths_outside_the_repository_are_read_from_prose() {
        let text = "Evidence: /tmp/probe/out.txt. Also ~/.cache/cc-tmp/s/x.py, and `/home/me/.cache/cc-tmp/y.log` \
                    twice /tmp/probe/out.txt. Inside: docs/tmp/x.md and ./tmp/z and /srv/tmp/q. Shm (/dev/shm/a/b).";
        assert_eq!(
            outside_paths(text),
            [
                "/tmp/probe/out.txt",
                "~/.cache/cc-tmp/s/x.py",
                "/home/me/.cache/cc-tmp/y.log",
                "/dev/shm/a/b"
            ]
        );
        assert!(outside_paths("nothing here, docs/boxes/a/b.md").is_empty());
    }

    #[test]
    fn a_tilde_path_is_looked_up_under_the_given_home() {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(home.path().join(".cache/x")).unwrap();
        assert!(outside_path_exists("~/.cache/x", Some(home.path())));
        assert!(!outside_path_exists("~/.cache/y", Some(home.path())));
        assert!(!outside_path_exists("~/.cache/x", None));
    }
}

#[cfg(test)]
mod cross_repo_tests {
    use super::*;
    use crate::librarian::derived::{reader, testkit};
    use serde_json::Value;

    const README: &str = "---\ntitle: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, fixed: terminal}\ninitial_status: open\n---\nBody.\n";

    /// A checkout `checkout` named `target` that has opted in, and beside it, in the same temp
    /// folder, the citing checkout `home` named `home` that holds the box `l`. The scan from `home`
    /// finds `checkout` with no workspace file.
    struct Machine {
        _tmp: tempfile::TempDir,
        home: PathBuf,
        there: PathBuf,
    }

    /// A [`Machine`] whose target holds `files`; its derived index is built when `index`.
    fn machine(files: &[(&str, &str)], index: bool) -> Machine {
        let mut all = vec![(".codescout/repo.toml", "name = \"target\"\n")];
        all.extend_from_slice(files);
        let (tmp, there) = testkit::opted_in(&all);
        if index {
            drop(reader::open_fresh(&there).unwrap());
        }
        let home = there.parent().unwrap().join("home");
        testkit::committed_checkout(
            &home,
            &[
                (".codescout/repo.toml", "name = \"home\"\n"),
                ("docs/boxes/l/l/readme.md", README),
            ],
        );
        Machine {
            _tmp: tmp,
            home,
            there,
        }
    }

    impl Machine {
        /// The entry `docs/boxes/l/l/<rel>.md` with `status` and `body`, whose first line is line 8.
        fn entry(&self, rel: &str, status: &str, body: &str) {
            self.entry_with(rel, status, "", body);
        }

        /// [`Machine::entry`] with the frontmatter lines `front` added after the others.
        fn entry_with(&self, rel: &str, status: &str, front: &str, body: &str) {
            let path = self.home.join(format!("docs/boxes/l/l/{rel}.md"));
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(
                path,
                format!(
                    "---\nentry_kind: f\ntitle: t\nstatus: {status}\nstatus_since: 2026-11-10\ncreated: 2026-11-10\n{front}---\n{body}"
                ),
            )
            .unwrap();
        }

        /// The findings of the box `l`, with no workspace file.
        fn findings(&self) -> Findings {
            findings_with(&RepoGraph::new(&self.home), "l", no_workspace).unwrap()
        }

        /// The first seven characters of the target's `HEAD`.
        fn head7(&self) -> String {
            testkit::git(&self.there, &["rev-parse", "HEAD"])[..7].to_owned()
        }

        /// One more commit in the target, so its index is older than its `HEAD`.
        fn commit_later(&self) {
            std::fs::write(self.there.join("docs/later.md"), "# Later\n").unwrap();
            testkit::git(&self.there, &["add", "-A"]);
            testkit::git(
                &self.there,
                &[
                    "-c",
                    "user.name=T",
                    "-c",
                    "user.email=t@example.invalid",
                    "commit",
                    "--quiet",
                    "-m",
                    "later",
                ],
            );
        }
    }

    fn no_workspace() -> (WorkspaceConfig, Option<String>) {
        (WorkspaceConfig::default(), None)
    }

    /// A workspace that a test with no citation of another repository must never read.
    fn unread_workspace() -> (WorkspaceConfig, Option<String>) {
        panic!("the workspace was read")
    }

    // mutation: report a missing key as a note, drop the line number, or print the full commit.
    #[test]
    fn a_citation_of_a_missing_key_of_another_repository_is_a_finding() {
        let m = machine(&[("docs/a.md", "# A\n")], true);
        m.entry("a", "open", "See [[target/zzz]].\n");
        let f = m.findings();
        assert_eq!(
            f.cross_repo,
            [format!(
                "docs/boxes/l/l/a.md:8: [[target/zzz]] names no document zzz of target (at {})",
                m.head7()
            )]
        );
        assert!(!f.is_empty());
    }

    // mutation: judge the token citation without its token.
    #[test]
    fn a_citation_of_a_missing_token_is_a_finding() {
        let m = machine(&[("docs/a.md", "## F-1 — one\n")], true);
        m.entry("a", "open", "First line.\n\nSee [[target/a:F-9]].\n");
        assert_eq!(
            m.findings().cross_repo,
            [format!(
                "docs/boxes/l/l/a.md:10: [[target/a:F-9]] names no entry F-9 in a of target (at {})",
                m.head7()
            )]
        );
    }

    #[test]
    fn a_citation_of_a_present_key_and_token_is_clean() {
        let m = machine(&[("docs/a.md", "## F-1 — one\n")], true);
        m.entry("a", "open", "See [[target/a]] and [[target/a:F-1]].\n");
        let f = m.findings();
        assert!(f.cross_repo.is_empty(), "{:?}", f.cross_repo);
        assert!(f.notes.is_empty(), "{:?}", f.notes);
        assert!(f.is_empty());
    }

    // mutation: a folder index's token is looked up in the folder index only.
    #[test]
    fn a_token_owned_through_a_folder_index_is_found() {
        let m = machine(
            &[
                ("docs/frictions/README.md", "# Frictions\n"),
                ("docs/frictions/2026-11-11-fr-two.md", "## FR-2 — two\n"),
            ],
            true,
        );
        m.entry("a", "open", "See [[target/frictions:FR-2]].\n");
        let f = m.findings();
        assert!(f.cross_repo.is_empty(), "{:?}", f.cross_repo);
        assert!(f.notes.is_empty(), "{:?}", f.notes);
    }

    // mutation: take the citations with a regex over the whole text.
    #[test]
    fn a_citation_in_a_code_fence_or_as_a_label_is_not_read() {
        let m = machine(&[("docs/a.md", "# A\n")], true);
        m.entry(
            "a",
            "open",
            "```\n[[target/zzz]]\n```\n\nInline `[[target/zzz]]` and a label [[a|target/zzz]].\n",
        );
        let f = findings_with(&RepoGraph::new(&m.home), "l", unread_workspace).unwrap();
        assert!(f.cross_repo.is_empty(), "{:?}", f.cross_repo);
    }

    // mutation: print the scan depth again, name another text, or report an unknown repository as
    // a note.
    #[test]
    fn a_citation_of_an_unknown_repository_is_a_finding_that_says_how_it_was_read() {
        let m = machine(&[("docs/a.md", "# A\n")], true);
        m.entry("a", "open", "[[nowhere/a]]\n[[nowhere/a:F-1]]\n");
        let f = m.findings();
        assert_eq!(
            f.cross_repo,
            [
                "docs/boxes/l/l/a.md:8: [[nowhere/a]] reads as repository nowhere, key a: no umbrella member or checkout near the scan folders declares the name nowhere",
                "docs/boxes/l/l/a.md:9: [[nowhere/a:F-1]] reads as repository nowhere, key a: no umbrella member or checkout near the scan folders declares the name nowhere",
            ]
        );
        assert!(!f.is_empty());
    }

    // mutation: one note per citation, or a not-served target as a finding.
    #[test]
    fn a_target_that_is_not_served_is_one_note_for_all_its_citations_and_no_finding() {
        let m = machine(&[("docs/a.md", "# A\n")], false);
        m.entry("a", "open", "[[target/a]] and [[target/b]]\n");
        m.entry("b", "open", "[[target/a:F-1]]\n");
        let f = m.findings();
        assert!(f.cross_repo.is_empty(), "{:?}", f.cross_repo);
        assert_eq!(
            f.notes,
            ["3 citations of target not checked: no derived index"]
        );
        assert!(f.is_empty());
        let one = machine(&[("docs/a.md", "# A\n")], false);
        one.entry("a", "open", "[[target/a]]\n");
        assert_eq!(
            one.findings().notes,
            ["1 citation of target not checked: no derived index"]
        );
    }

    // mutation: read `current` as true, or name HEAD where the index commit belongs.
    #[test]
    fn a_missing_key_in_an_older_index_is_a_note() {
        let m = machine(&[("docs/a.md", "# A\n")], true);
        let old = m.head7();
        std::fs::write(m.there.join("docs/b.md"), "# B\n").unwrap();
        testkit::git(&m.there, &["add", "-A"]);
        testkit::git(
            &m.there,
            &[
                "-c",
                "user.name=T",
                "-c",
                "user.email=t@example.invalid",
                "commit",
                "--quiet",
                "-m",
                "later",
            ],
        );
        let new = m.head7();
        assert_ne!(old, new, "precondition");
        m.entry("a", "open", "[[target/b]] [[target/a:F-1]]\n");
        let f = m.findings();
        assert!(f.cross_repo.is_empty(), "{:?}", f.cross_repo);
        assert_eq!(
            f.notes,
            [format!(
                "2 citations of target not checked: its index is at {old}, HEAD is {new}"
            )]
        );
        assert!(f.is_empty());
    }

    // mutation: report a key that two documents hold as found, or name the wrong kind.
    #[test]
    fn an_ambiguous_key_and_an_ambiguous_token_are_findings() {
        let m = machine(
            &[
                ("docs/alpha.md", "# Alpha\n"),
                ("docs/x/alpha.md", "# Alpha two\n"),
                ("docs/logs/README.md", "# Logs\n"),
                ("docs/logs/a-log.md", "## F-1 — a\n"),
                ("docs/logs/b-log.md", "## F-1 — b\n"),
            ],
            true,
        );
        m.entry("a", "open", "[[target/alpha]]\n[[target/logs:F-1]]\n");
        assert_eq!(
            m.findings().cross_repo,
            [
                "docs/boxes/l/l/a.md:8: [[target/alpha]] names a key that two documents of target hold",
                "docs/boxes/l/l/a.md:9: [[target/logs:F-1]] names an entry that two documents of target define",
            ]
        );
    }

    // mutation: drop the test of the citing repository's own name.
    #[test]
    fn a_citation_that_names_this_repository_is_not_foreign() {
        let m = machine(&[("docs/a.md", "# A\n")], true);
        m.entry("a", "open", "[[home/zzz]] [[home/zzz:F-1]] [[zzz]]\n");
        let f = findings_with(&RepoGraph::new(&m.home), "l", unread_workspace).unwrap();
        assert!(f.cross_repo.is_empty(), "{:?}", f.cross_repo);
    }

    // mutation: read archived entries, or entries whose status class is terminal.
    #[test]
    fn an_archived_entry_and_a_terminal_entry_are_not_read() {
        let m = machine(&[("docs/a.md", "# A\n")], true);
        m.entry_with("old", "open", "archived: 2026-11-12\n", "[[target/zzz]]\n");
        m.entry("done", "fixed", "[[target/zzz]]\n");
        let loaded = load_collection_lenient(&m.home, "l").unwrap();
        let entries = &loaded.node().entries;
        assert!(
            entries.iter().any(|e| e.archived),
            "precondition: an archived entry"
        );
        assert!(
            entries.iter().any(|e| e.meta.status == "fixed"),
            "precondition: a terminal entry"
        );
        let f = findings_with(&RepoGraph::new(&m.home), "l", unread_workspace).unwrap();
        assert!(f.cross_repo.is_empty(), "{:?}", f.cross_repo);
    }

    // mutation: read the workspace before the citations are known.
    #[test]
    fn a_collection_with_no_foreign_citation_opens_no_other_repository() {
        let m = machine(&[("docs/a.md", "# A\n")], true);
        m.entry(
            "a",
            "open",
            "[[a-doc]] and [[a-doc:F-1]] and F-2 and [[bad/x/y]].\n",
        );
        let f = findings_with(&RepoGraph::new(&m.home), "l", unread_workspace).unwrap();
        assert!(f.cross_repo.is_empty(), "{:?}", f.cross_repo);
        assert!(f.notes.is_empty(), "{:?}", f.notes);
    }

    // mutation: resolve once per citation.
    #[test]
    fn each_repository_is_resolved_once() {
        let m = machine(&[("docs/a.md", "# A\n")], true);
        m.entry(
            "a",
            "open",
            "[[target/a]] [[nowhere/a]] [[target/b]]\n[[nowhere/b:F-1]] [[target/a:F-1]]\n",
        );
        let loaded = load_collection_lenient(&m.home, "l").unwrap();
        let citations = foreign_citations(&m.home, &loaded);
        assert_eq!(citations.len(), 5, "precondition");
        let mut asked: Vec<String> = Vec::new();
        let (findings, _) = judge_citations(&citations, &mut |name| {
            asked.push(name.to_string());
            Resolved::NoRepo
        });
        assert_eq!(asked, ["target", "nowhere"]);
        assert_eq!(findings.len(), 5, "{findings:?}");
    }

    // mutation: a missing or malformed file stops the check, or gives no note.
    #[test]
    fn an_unreadable_workspace_file_is_a_note_and_the_check_runs() {
        let tmp = tempfile::tempdir().unwrap();
        let missing = tmp.path().join("missing.toml");
        let malformed = tmp.path().join("malformed.toml");
        std::fs::write(&malformed, "roots = [unclosed\n").unwrap();
        for path in [missing, malformed] {
            let (ws, note) = load_workspace_for_check(Some(path.clone()), no_default);
            assert!(ws.umbrellas.is_empty() && ws.roots.is_empty());
            let note = note.expect("a note");
            assert!(
                note.starts_with("workspace.toml not read: ")
                    && note.ends_with("; checked without an umbrella"),
                "{note}"
            );
            assert!(!note.contains('\n'), "{note}");
            let m = machine(&[("docs/a.md", "# A\n")], true);
            m.entry("a", "open", "[[target/zzz]]\n");
            let f = findings_with(&RepoGraph::new(&m.home), "l", || {
                load_workspace_for_check(Some(path.clone()), no_default)
            })
            .unwrap();
            assert_eq!(f.notes, [note]);
            assert_eq!(f.cross_repo.len(), 1, "{:?}", f.cross_repo);
        }
        let empty = tmp.path().join("empty.toml");
        std::fs::write(&empty, "").unwrap();
        let (_, note) = load_workspace_for_check(Some(empty), no_default);
        assert_eq!(note, None, "a readable file is no note");
    }

    /// The default path, which no test with an explicit path asks for.
    fn no_default() -> anyhow::Result<PathBuf> {
        panic!("the default path was asked for although a path was given")
    }

    // mutation: a note for an absent default file, or none for a malformed default file.
    #[test]
    fn an_absent_default_workspace_file_is_no_note_and_a_malformed_one_is() {
        let tmp = tempfile::tempdir().unwrap();
        let absent = tmp.path().join("absent.toml");
        let (ws, note) = load_workspace_for_check(None, || Ok(absent.clone()));
        assert!(ws.umbrellas.is_empty() && ws.roots.is_empty());
        assert_eq!(note, None, "a machine with no umbrella is normal");
        let (_, note) =
            load_workspace_for_check(None, || Err(anyhow!("this platform has no config dir")));
        assert_eq!(note, None, "no default location is no umbrella");
        let malformed = tmp.path().join("malformed.toml");
        std::fs::write(&malformed, "roots = [unclosed\n").unwrap();
        let (_, note) = load_workspace_for_check(None, || Ok(malformed.clone()));
        assert!(
            note.is_some_and(|n| n.starts_with("workspace.toml not read: ")),
            "a default file that exists and cannot be read is a note"
        );
        // The same citation with an absent default file: the findings are as before, no note.
        let m = machine(&[("docs/a.md", "# A\n")], true);
        m.entry("a", "open", "[[target/zzz]]\n");
        let f = findings_with(&RepoGraph::new(&m.home), "l", || {
            load_workspace_for_check(None, || Ok(absent.clone()))
        })
        .unwrap();
        assert!(f.notes.is_empty(), "{:?}", f.notes);
        assert_eq!(f.cross_repo.len(), 1, "{:?}", f.cross_repo);
    }

    // The server reads an empty `LIBRARIAN_WORKSPACE` as the empty path (`LibrarianEnv::from_env`)
    // and fails to load it; the check reads it the same way: a note, never the default file.
    // mutation: filter an empty value out again (the default file answers, no note).
    #[cfg(unix)]
    #[test]
    fn an_empty_librarian_workspace_is_the_empty_path_as_the_server_reads_it() {
        crate::platform::test_child::run(
            module_path!(),
            "an_empty_librarian_workspace_is_the_empty_path_as_the_server_reads_it",
            &[("LIBRARIAN_WORKSPACE", Some(""))],
            || {
                assert_eq!(
                    LibrarianEnv::from_env().workspace,
                    Some(PathBuf::new()),
                    "the server keeps the empty value"
                );
                let (ws, note) = workspace_from_env();
                assert!(ws.umbrellas.is_empty() && ws.roots.is_empty());
                assert!(
                    note.is_some_and(|n| n.starts_with("workspace.toml not read: ")),
                    "an empty path is an explicit path that no file answers"
                );
            },
        );
    }

    // mutation: dedupe nothing, or dedupe across lines.
    #[test]
    fn a_citation_written_twice_on_one_line_is_one_finding() {
        let m = machine(&[("docs/a.md", "# A\n")], true);
        m.entry(
            "a",
            "open",
            "[[target/zzz]] and again [[target/zzz]]\n[[target/zzz]]\n",
        );
        let head = m.head7();
        assert_eq!(
            m.findings().cross_repo,
            [
                format!("docs/boxes/l/l/a.md:8: [[target/zzz]] names no document zzz of target (at {head})"),
                format!("docs/boxes/l/l/a.md:9: [[target/zzz]] names no document zzz of target (at {head})"),
            ],
            "one line for line 8, one for line 9"
        );
    }

    // mutation: read an ambiguous answer of an older index as a finding.
    #[test]
    fn an_ambiguous_answer_in_an_older_index_is_a_note_and_in_a_current_one_a_finding() {
        let m = machine(
            &[
                ("docs/alpha.md", "# Alpha\n"),
                ("docs/x/alpha.md", "# Alpha two\n"),
                ("docs/logs/README.md", "# Logs\n"),
                ("docs/logs/a-log.md", "## F-1 — a\n"),
                ("docs/logs/b-log.md", "## F-1 — b\n"),
            ],
            true,
        );
        m.entry("a", "open", "[[target/alpha]]\n[[target/logs:F-1]]\n");
        let current = m.findings();
        assert_eq!(current.cross_repo.len(), 2, "{:?}", current.cross_repo);
        assert!(!current.is_empty());
        let old = m.head7();
        m.commit_later();
        let new = m.head7();
        let f = m.findings();
        assert!(f.cross_repo.is_empty(), "{:?}", f.cross_repo);
        assert_eq!(
            f.notes,
            [format!(
                "2 citations of target not checked: its index is at {old}, HEAD is {new}"
            )]
        );
        assert!(f.is_empty(), "a note leaves the exit code at 0");
    }

    // mutation: print the commit that was read, or panic on a head that cannot be read.
    #[test]
    fn a_head_that_cannot_be_read_is_named_in_the_note() {
        let m = machine(&[("docs/a.md", "# A\n")], true);
        m.entry("a", "open", "[[target/zzz]]\n");
        let old = m.head7();
        let loaded = load_collection_lenient(&m.home, "l").unwrap();
        let citations = foreign_citations(&m.home, &loaded);
        let mut resolved = Some(resolve_repo(
            &m.home,
            &WorkspaceConfig::default(),
            &RepoName::parse("target").unwrap(),
        ));
        assert!(
            matches!(resolved, Some(Resolved::Served { .. })),
            "precondition"
        );
        // The repository of the target is gone: its `HEAD` cannot be read, its index still can.
        std::fs::rename(m.there.join(".git"), m.there.join(".git-moved")).unwrap();
        let (findings, notes) = judge_citations(&citations, &mut |_| resolved.take().unwrap());
        assert!(findings.is_empty(), "{findings:?}");
        assert_eq!(
            notes,
            [format!(
                "1 citation of target not checked: its index is at {old}, HEAD is unreadable"
            )]
        );
    }

    // mutation: unwrap the name of the citing repository.
    #[test]
    fn a_citing_repository_with_no_repo_toml_treats_every_named_citation_as_foreign() {
        let m = machine(&[("docs/a.md", "# A\n")], true);
        std::fs::remove_file(m.home.join(".codescout/repo.toml")).unwrap();
        m.entry("a", "open", "[[home/zzz]] [[target/a]]\n");
        let f = m.findings();
        assert_eq!(
            f.cross_repo,
            ["docs/boxes/l/l/a.md:8: [[home/zzz]] reads as repository home, key zzz: no umbrella member or checkout near the scan folders declares the name home"],
            "{:?}",
            f.cross_repo
        );
    }

    // mutation: leave `cross_repo` out of `is_empty`, the text or either JSON object.
    #[cfg(unix)]
    #[test]
    fn the_finding_changes_the_exit_code_and_the_note_does_not() {
        let tmp = tempfile::tempdir().unwrap();
        let missing = tmp.path().join("missing.toml");
        crate::platform::test_child::run(
            module_path!(),
            "the_finding_changes_the_exit_code_and_the_note_does_not",
            &[("LIBRARIAN_WORKSPACE", missing.to_str())],
            || {
                let m = machine(&[("docs/a.md", "# A\n")], true);
                m.entry("a", "open", "[[target/zzz]]\n");
                let finding = format!(
                    "docs/boxes/l/l/a.md:8: [[target/zzz]] names no document zzz of target (at {})",
                    m.head7()
                );
                let mut out = Vec::new();
                let o = check_box(
                    Err("none"),
                    &RepoGraph::new(&m.home),
                    "l",
                    false,
                    &[],
                    &mut out,
                )
                .unwrap();
                let text = String::from_utf8(out).unwrap();
                assert_eq!(o.code, 1, "{text}");
                assert!(
                    text.contains(&format!("cross-repo citations (1):\n- {finding}\n")),
                    "{text}"
                );
                assert!(text.contains("- workspace.toml not read: "), "{text}");
                let mut out = Vec::new();
                let o = check_box(
                    Err("none"),
                    &RepoGraph::new(&m.home),
                    "l",
                    true,
                    &[],
                    &mut out,
                )
                .unwrap();
                let v: Value = serde_json::from_str(&o.stdout).unwrap();
                assert_eq!(v["cross_repo"], serde_json::json!([finding]), "{v}");
                let extra = Addendum {
                    scope: "root".to_owned(),
                    lists: Vec::new(),
                    notes: String::new(),
                    json: serde_json::Map::new(),
                };
                let o = check_with(
                    Err("none"),
                    &RepoGraph::new(&m.home),
                    "l",
                    true,
                    &[],
                    &mut out,
                    Some(&extra),
                )
                .unwrap();
                let v: Value = serde_json::from_str(&o.stdout).unwrap();
                assert_eq!(
                    v["findings"]["cross_repo"],
                    serde_json::json!([finding]),
                    "{v}"
                );
                assert_eq!(o.code, 1);

                let unserved = machine(&[("docs/a.md", "# A\n")], false);
                unserved.entry("a", "open", "[[target/zzz]]\n");
                let mut out = Vec::new();
                let o = check_box(
                    Err("none"),
                    &RepoGraph::new(&unserved.home),
                    "l",
                    false,
                    &[],
                    &mut out,
                )
                .unwrap();
                let text = String::from_utf8(out).unwrap();
                assert_eq!(o.code, 0, "{text}");
                assert!(text.contains("no findings."), "{text}");
                assert!(
                    text.contains("- 1 citation of target not checked: no derived index\n"),
                    "{text}"
                );
            },
        );
    }

    #[test]
    fn check_reports_all_six_kg_datalog_violations_and_decontaminates_prose_headers() {
        use super::tests::Repo;
        let r = Repo::new();
        r.write(
            "docs/boxes/l/l/readme.md",
            "---\ntitle: L\nlifetime: ledger\nentry_kinds: [task, feature]\n\
             statuses: {proposed: open, open: open, done: terminal, dropped: terminal, superseded: terminal}\n\
             initial_status: open\n\
             relations:\n  provides:\n    to_types: [feature]\n    min: 0\n    max: 1\n---\nBody.\n",
        );
        // Clean baseline + prose bold headers citing missing/closed targets -> must exit 0!
        r.write(
            "docs/boxes/l/l/closed-dropped.md",
            "---\nentry_kind: task\ntitle: Dropped\nstatus: dropped\nstatus_since: 2026-12-01\n\
             created: 2026-12-01\nclosed: 2026-12-02\n---\nDropped.\n",
        );
        r.write(
            "docs/boxes/l/l/prose-only.md",
            "---\nentry_kind: task\ntitle: Prose\nstatus: open\nstatus_since: 2026-12-01\n\
             created: 2026-12-01\n---\n\
             **Root cause:** see [[closed-dropped]] and [[nonexistent-prose-key]]\n\n\
             **Fix wanted:** [[closed-dropped]]\n",
        );
        let (clean_text, clean_out) = r.check(false);
        assert_eq!(clean_out.code, 0, "{clean_text}");
        assert!(clean_text.contains("no findings."), "{clean_text}");

        // Now add entries triggering all 6 KG Datalog violation predicates:
        // 1. `shape_violation` (`provides` target has type `task`, expected `[feature]`)
        r.write(
            "docs/boxes/l/l/bad-shape.md",
            "---\nentry_kind: task\ntitle: Bad shape\nstatus: open\nstatus_since: 2026-12-01\n\
             created: 2026-12-01\n---\n## Relations\n\n**Provides:** [[prose-only]]\n",
        );
        // 2. `broken_relation_target` (`**Rests on:** [[ghost-target]]`)
        r.write(
            "docs/boxes/l/l/bad-target.md",
            "---\nentry_kind: task\ntitle: Bad target\nstatus: open\nstatus_since: 2026-12-01\n\
             created: 2026-12-01\n---\n**Rests on:** [[ghost-target]]\n",
        );
        // 3. `relation_cycle` (`cyc-a` -> `cyc-b` -> `cyc-a`)
        r.write(
            "docs/boxes/l/l/cyc-a.md",
            "---\nentry_kind: task\ntitle: Cyc A\nstatus: open\nstatus_since: 2026-12-01\n\
             created: 2026-12-01\n---\n**Depends on:** [[cyc-b]]\n",
        );
        r.write(
            "docs/boxes/l/l/cyc-b.md",
            "---\nentry_kind: task\ntitle: Cyc B\nstatus: open\nstatus_since: 2026-12-01\n\
             created: 2026-12-01\n---\n**Depends on:** [[cyc-a]]\n",
        );
        // 4. `dependency_abandoned` (`open` depends_on `closed-dropped`)
        r.write(
            "docs/boxes/l/l/abandoned-waiter.md",
            "---\nentry_kind: task\ntitle: Waiter\nstatus: open\nstatus_since: 2026-12-01\n\
             created: 2026-12-01\n---\n**Depends on:** [[closed-dropped]]\n",
        );
        // 5. `active_conflict` (two live `open` entries linked by `conflicts_with`; a `proposed` pair is clean)
        r.write(
            "docs/boxes/l/l/conf-1.md",
            "---\nentry_kind: feature\ntitle: Conf 1\nstatus: open\nstatus_since: 2026-12-01\n\
             created: 2026-12-01\n---\n**Conflicts with:** [[conf-2]]\n",
        );
        r.write(
            "docs/boxes/l/l/conf-2.md",
            "---\nentry_kind: feature\ntitle: Conf 2\nstatus: open\nstatus_since: 2026-12-01\n\
             created: 2026-12-01\n---\nFeature 2.\n",
        );
        r.write(
            "docs/boxes/l/l/prop-conf.md",
            "---\nentry_kind: feature\ntitle: Prop\nstatus: proposed\nstatus_since: 2026-12-01\n\
             created: 2026-12-01\n---\n**Conflicts with:** [[conf-2]]\n",
        );
        // 6. `stale_supersession_cite` (`stale-citer` rests_on `old-feat` which is superseded by `new-feat`)
        r.write(
            "docs/boxes/l/l/old-feat.md",
            "---\nentry_kind: feature\ntitle: Old\nstatus: superseded\nstatus_since: 2026-12-01\n\
             created: 2026-12-01\nclosed: 2026-12-02\n---\n**Superseded by:** [[new-feat]]\n",
        );
        r.write(
            "docs/boxes/l/l/new-feat.md",
            "---\nentry_kind: feature\ntitle: New\nstatus: open\nstatus_since: 2026-12-02\n\
             created: 2026-12-02\n---\nNew.\n",
        );
        r.write(
            "docs/boxes/l/l/stale-citer.md",
            "---\nentry_kind: task\ntitle: Stale citer\nstatus: open\nstatus_since: 2026-12-01\n\
             created: 2026-12-01\n---\n**Rests on:** [[old-feat]]\n",
        );

        let (text, out) = r.check(false);
        assert_eq!(out.code, 1, "{text}");
        for expected_rule in [
            "[shape.target_type]",
            "[graph.broken_relation_target]",
            "[dag.relation_cycle]",
            "[dag.dependency_abandoned]",
            "[conflict.active_conflict]",
            "[drift.stale_supersession_cite]",
        ] {
            assert!(
                text.contains(expected_rule),
                "missing `{expected_rule}` in:\n{text}"
            );
        }
        assert!(
            !text.contains("prop-conf"),
            "`proposed` conflict must not trigger `active_conflict`:\n{text}"
        );

        let (_, json_out) = r.check(true);
        assert_eq!(json_out.code, 1);
        let v: Value = serde_json::from_str(&json_out.stdout).unwrap();
        let witnesses = v["graph_witnesses"].as_array().unwrap();
        assert_eq!(witnesses.len(), 6, "{witnesses:?}");
    }

    // mutation: drop `commit.gpgsign=false` from the commit of the fixture.
    // docs/boxes/runtime/residuals/2026-12-30-check-garden-is-propose-only-test-omits-c-commit-gpgsign.md
    #[cfg(unix)]
    #[test]
    fn the_garden_fixture_commits_on_a_host_that_signs_and_cannot() {
        use std::os::unix::fs::PermissionsExt;
        let host = tempfile::tempdir().unwrap();
        let config = host.path().join("gitconfig");
        std::fs::write(&config, "[commit]\n\tgpgsign = true\n").unwrap();
        let gnupg = host.path().join("gnupg");
        std::fs::create_dir(&gnupg).unwrap();
        std::fs::set_permissions(&gnupg, std::fs::Permissions::from_mode(0o500)).unwrap();
        crate::platform::test_child::run(
            module_path!(),
            "the_garden_fixture_commits_on_a_host_that_signs_and_cannot",
            &[
                ("GIT_CONFIG_GLOBAL", config.to_str()),
                ("GNUPGHOME", gnupg.to_str()),
            ],
            check_garden_is_propose_only_exits_0_and_never_runs_check_py,
        );
    }

    #[test]
    fn check_garden_is_propose_only_exits_0_and_never_runs_check_py() {
        use crate::cli::boxes::tests::Repo;
        let r = Repo::new();
        r.write("src/router.rs", "pub fn route() -> bool {\n    true\n}\n");
        r.write(
            "docs/boxes/knowledge/adr/readme.md",
            "---\ntitle: ADR\nlifetime: ledger\ntype: decision\n---\nADR.\n",
        );
        r.write(
            "docs/boxes/work/tasks/readme.md",
            "---\ntitle: Tasks\nlifetime: ledger\ntype: task\n---\nTasks.\n",
        );
        // A `check.py` that would exit 1 and create a sentinel file if `check --garden` ever ran it!
        r.write(
            "docs/boxes/work/tasks/scripts/check.py",
            "import pathlib, sys\npathlib.Path('check_py_ran.sentinel').write_text('bad')\nsys.exit(1)\n",
        );
        // Unanchored ADR citing `src/router.rs#route` (and a dead path `src/ghost.rs#missing`), plus a conflicting ADR!
        r.write(
            "docs/boxes/knowledge/adr/2026-12-01-adr-route.md",
            "---\nentry_kind: decision\ntitle: Router contract dispatch policy\nstatus: accepted\nstatus_since: 2026-12-01\ncreated: 2026-12-01\n---\nRouter contract dispatch policy enforced in `src/router.rs#route` (not `src/ghost.rs#missing`).\n",
        );
        r.write(
            "docs/boxes/knowledge/adr/2026-12-02-adr-route-alt.md",
            "---\nentry_kind: decision\ntitle: Router contract dispatch rules\nstatus: accepted\nstatus_since: 2026-12-02\ncreated: 2026-12-02\n---\nRouter contract dispatch policy rules enforced in `src/router.rs#route`.\n",
        );
        // Task with untyped prose citation `[[2026-12-01-adr-route]]`.
        r.write(
            "docs/boxes/work/tasks/2026-12-03-task-impl.md",
            "---\nentry_kind: task\ntitle: Wire router\nstatus: open\nstatus_since: 2026-12-03\ncreated: 2026-12-03\n---\nImplements [[2026-12-01-adr-route]] in router.\n",
        );
        // Commit `src/router.rs` so `reaffirm --anchor` target preparation verifies committed HEAD state.
        for args in [
            &["add", "-A"][..],
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.com",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-q",
                "-m",
                "init",
            ],
        ] {
            let mut cmd = std::process::Command::new("git");
            cmd.arg("-C").arg(r.path()).args(args);
            for var in crate::util::git_env::GIT_REDIRECTING_ENV {
                cmd.env_remove(var);
            }
            assert!(cmd.status().unwrap().success(), "git {args:?}");
        }

        // 1. Root `check --garden --json` (works without `runtime/runtime`!).
        let mut sink = Vec::new();
        let root_out = garden_root(r.path(), true, &["--garden".into()], &mut sink).unwrap();
        assert_eq!(root_out.code, 0, "{}", root_out.stdout);
        assert!(
            !r.path().join("check_py_ran.sentinel").exists(),
            "check --garden must never run check.py"
        );
        let rv: Value = serde_json::from_str(&root_out.stdout).unwrap();
        assert_eq!(rv["shown"], true, "{rv}");
        assert_eq!(rv["garden"], true, "{rv}");
        assert_eq!(rv["propose_only"], true, "{rv}");
        assert!(
            !rv["typed_edge_upgrades"].as_array().unwrap().is_empty(),
            "{rv}"
        );
        let anchors = rv["missing_anchors"].as_array().unwrap();
        assert!(!anchors.is_empty(), "{rv}");
        assert!(
            anchors
                .iter()
                .all(|p| !p["command"].as_str().unwrap().contains("ghost.rs")),
            "dead paths must never be proposed: {anchors:?}"
        );
        assert!(
            !rv["latent_conflicts"].as_array().unwrap().is_empty(),
            "{rv}"
        );

        // 2. Single-collection `check_box` with `--garden --limit 1` in text mode.
        let mut text_buf = Vec::new();
        let coll_out = check_box(
            Err("no binary"),
            &RepoGraph::new(r.path()),
            "work/tasks",
            false,
            &["--garden".into(), "--limit".into(), "1".into()],
            &mut text_buf,
        )
        .unwrap();
        assert_eq!(coll_out.code, 0);
        let rendered = String::from_utf8(text_buf).unwrap();
        assert!(rendered.contains("garden: work/tasks ("), "{rendered}");
        assert!(
            rendered.contains("--rel implements=2026-12-01-adr-route"),
            "{rendered}"
        );
    }
}
