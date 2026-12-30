//! The two views of `codescout box`: the root box and the box of one collection.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::SystemTime;

use anyhow::{anyhow, Result};
use chrono::NaiveDate;
use serde_json::{json, Value};

use super::core::{Session, CORE};
use super::end;
use super::judge::{
    decision_counts, holds_judged, judge_box, reasons_of, suspect_reasons, suspects_by_box,
};
use super::liveness::{liveness_from, Liveness};
use super::names::{
    aim, box_shadowed, box_verbs, collection_targets, folders, root_ledger_address, script,
    shadowed, target_name, verbs, Aim, Verb, STATE_DIR,
};
use super::new::ROOT_LEDGER_NAME;
use super::read::{clipped_to, rows, UNREAD_PATH_CLIP};
use super::readme;
use super::root::{candidates, Candidate, ROOT_LEDGER};
use super::scratch::{self, ScratchAction, ScratchLine};
use super::script_index;
use super::{box_command, naming_project};
use crate::cli::hot_view::{self, build_collection_hot_view, HotViewArgs, Outcome};
use crate::librarian::identity::key::{is_folder_index, Key};
use crate::librarian::identity::repo_name;
use crate::librarian::kg::repo_graph::RepoGraph;
use crate::librarian::lifecycle::address::Address;
use crate::librarian::lifecycle::box_folder::{
    box_keys, boxes_dir_problem, collection_addresses, parse_box_readme, unlisted_folders,
    BoxReadme, Unlisted,
};
use crate::librarian::lifecycle::collection::{
    load_collection_lenient, CollectionLoadError, LoadedCollection,
};
use crate::librarian::lifecycle::hot_view::HotView;
use crate::librarian::lifecycle::layout::BOXES_DIR;
use crate::librarian::lifecycle::listing::{unparsed_only, unread_json};
use crate::librarian::lifecycle::resident;
use crate::librarian::lifecycle::schema::{CollectionSchema, FieldType, Lifetime};
use crate::markdown::frontmatter;
use crate::util::git_env::GIT_REDIRECTING_ENV;

/// The index of the root box, repo-relative.
pub const ROOT_INDEX: &str = ".codescout/harness.md";
const MEMORIES_DIR: &str = ".codescout/memories";

/// The most bytes the text view of the root box holds, the core card left out. When the box lines
/// pass it, the collections of each box give way first ([`COLLECTION_FORMS`]). Only when one line
/// per box does not fit either does the view drop box lines from the end, and says how many it
/// dropped (`… N more boxes`).
// cap-class: RESULT_CAP box_root.view_bytes — probed
pub const ROOT_VIEW_CAP: usize = 4_000;
/// The most hot entries of the root ledger the text view lists; its first line says how many are hot.
// cap-class: RESULT_CAP box_root.hot_lines — probed
const ROOT_HOT_LINES: usize = 8;
/// The longest first paragraph of the index the text view prints.
const INDEX_HEAD_BYTES: usize = 600;
/// The longest list of section names the pointer to the index carries.
const INDEX_TOC_BYTES: usize = 180;
/// The longest first sentence of a readme a box line shows.
const SUMMARY_BYTES: usize = 100;
/// The longest title of a hot line, in bytes.
const HOT_TITLE_BYTES: usize = 100;
/// The longest reason a box line gives for a box that cannot be loaded, in bytes.
const PROBLEM_BYTES: usize = 160;
/// The candidates the view names before it says how many more there are.
const CANDIDATES_SHOWN: usize = 3;
/// The folders without a box the view names before it says how many more there are.
const MISSING_SHOWN: usize = 3;
/// The most `stalled:` lines the root view shows; the rest are counted.
const STALLED_SHOWN: usize = 3;

fn lifecycle_word(l: Lifetime) -> &'static str {
    match l {
        Lifetime::Ledger => "ledger",
        Lifetime::Stream => "stream",
        Lifetime::Scratch => "scratch",
    }
}

fn verb_json(v: &Verb) -> Value {
    json!({"name": v.name, "description": v.description})
}

/// `<label>:` and one `- <name>: <description>` line per verb; `<label>: none` when there are
/// none. An empty description leaves no trailing space.
fn verb_lines(label: &str, list: &[Verb]) -> String {
    if list.is_empty() {
        return format!("{label}: none\n");
    }
    let mut out = format!("{label}:\n");
    for v in list {
        if v.description.is_empty() {
            let _ = writeln!(out, "- {}:", v.name);
        } else {
            let _ = writeln!(out, "- {}: {}", v.name, v.description);
        }
    }
    out
}

/// The body of the readme of the collection folder `dir` (repo-relative), frontmatter removed.
fn readme_body(root: &Path, dir: &str) -> Result<String> {
    Ok(readme_served(root, dir, None)?.0)
}

/// The summary of the collection folder `dir` (repo-relative): the first sentence of its readme, as
/// the open view lists it; empty when the readme is missing, unreadable or has no text beyond its
/// heading.
pub(super) fn collection_summary(root: &Path, dir: &str) -> String {
    readme_body(root, dir)
        .map(|body| first_sentence(&body, SUMMARY_BYTES))
        .unwrap_or_default()
}

/// The body of the readme of `dir` as the open view prints it (trimmed), and the bytes that
/// [`readme::served`] measures (untrimmed): the number the budget line and `check` name. `template`
/// is the template the readme names and the types the box holds, as [`readme::served`] takes them.
fn readme_served(
    root: &Path,
    dir: &str,
    template: Option<(&str, &[String])>,
) -> Result<(String, usize)> {
    let served =
        readme::served(root, dir, template).ok_or_else(|| anyhow!("{dir} has no readme"))?;
    Ok((served.text.trim().to_string(), served.text.len()))
}

/// What the open view adds to the description of a box's `check.py`.
const AFTER_CHECK: &str = "(runs after the core check)";

/// The own verbs of the collection `address` as the open view lists them, sorted by name: its
/// verbs, and its `check.py`, which the core `check` runs after its findings (`true` marks it).
fn own_verbs(root: &Path, address: &Address) -> Vec<(Verb, bool)> {
    let mut list: Vec<(Verb, bool)> = verbs(root, Some(address))
        .into_iter()
        .map(|v| (v, false))
        .chain(script(root, Some(address), "check").map(|v| (v, true)))
        .collect();
    list.sort_by(|a, b| a.0.name.cmp(&b.0.name));
    list
}

/// The verbs of the whole box `box_key` and the paths of its scripts that never run (a core name),
/// as the open views list them.
fn box_scripts_of(root: &Path, box_key: &Key) -> (Vec<Verb>, Vec<String>) {
    (box_verbs(root, box_key), box_shadowed(root, box_key))
}

/// The text lines of a box's own scripts: `box verbs:` and one line per verb, and the scripts that
/// never run. Empty when the box has neither.
fn box_script_lines(list: &[Verb], shadowed: &[String]) -> String {
    let mut text = String::new();
    if !list.is_empty() {
        text.push_str(&verb_lines("box verbs", list));
    }
    if !shadowed.is_empty() {
        let _ = writeln!(
            text,
            "shadowed box scripts, never run: {}",
            shadowed.join(", ")
        );
    }
    text
}

/// The most memory titles the open view lists; the rest is one `find` away.
const MEMORIES_SHOWN: usize = 20;

/// The `(key, title)` of each live memory of the box `loaded`, in key order: an entry that is not
/// archived, whose status class is not `terminal`, and whose kind the readme lists as a memory
/// ([`CollectionSchema::memories`]).
fn memory_rows(loaded: &LoadedCollection) -> Vec<(String, String)> {
    let kinds = loaded.schema().memories();
    let mut found: Vec<(String, String)> = rows(loaded)
        .into_iter()
        .filter(|r| r.live && kinds.contains(&r.node.meta.entry_kind.as_str()))
        .map(|r| (r.node.key.as_str().to_string(), r.node.meta.title.clone()))
        .collect();
    found.sort();
    found
}

/// The memory lines of the text open view: the count, the first [`MEMORIES_SHOWN`] titles and the
/// line that names the call for the rest. Empty when the box has no live memory.
fn memory_lines(key: &str, memories: &[(String, String)]) -> String {
    if memories.is_empty() {
        return String::new();
    }
    let mut text = format!("memories ({}):\n", memories.len());
    for (_, title) in memories.iter().take(MEMORIES_SHOWN) {
        let _ = writeln!(text, "  - {title}");
    }
    if memories.len() > MEMORIES_SHOWN {
        let _ = writeln!(
            text,
            "  … {} more: {} {key} find \"<words>\"",
            memories.len() - MEMORIES_SHOWN,
            box_command()
        );
    }
    text
}

/// Each required field that only some of the entry kinds must set, with those kinds in the order of
/// `entry_kinds`. Empty when every required field binds every kind.
fn required_only_for(schema: &CollectionSchema) -> BTreeMap<&str, Vec<&str>> {
    schema
        .required_fields
        .iter()
        .filter_map(|field| {
            let kinds: Vec<&str> = schema
                .entry_kinds
                .iter()
                .filter(|kind| schema.required_for(kind).contains(field))
                .map(String::as_str)
                .collect();
            (kinds.len() < schema.entry_kinds.len()).then_some((field.as_str(), kinds))
        })
        .collect()
}

/// One declared field as the open view prints it: `name`, then `*` when an entry must set it (with
/// ` for a|b` when only those kinds must), `[]` for a list, and `(a|b|c)` for the values of an enum.
fn field_signature(schema: &CollectionSchema, name: &str, ty: &FieldType) -> String {
    let mut out = name.to_string();
    if schema.required_fields.contains(name) {
        out.push('*');
        if let Some(kinds) = required_only_for(schema).get(name) {
            let _ = write!(out, " for {}", kinds.join("|"));
        }
    }
    match ty {
        FieldType::List => out.push_str("[]"),
        FieldType::Enum(values) => {
            let _ = write!(out, " ({})", values.join("|"));
        }
        _ => {}
    }
    out
}

/// Open the box of the collection `key`: what the box declares (its title, kinds, types and their
/// verbs, fields and statuses), its own verbs (its `check.py` among them, marked as running after the
/// core `check`) and the scripts a core or natural verb shadows (for a box of one collection, the verbs of the whole box and
/// its shadowed scripts too), the hot view as `codescout
/// hot-view` prints it, then the readme body. An error is a `NOT SHOWN` reason. The line or card of
/// the core that comes first is the caller's. A readme that this session printed already is not
/// printed again unless `full` (see [`readme::print_once`]); `--json` prints it every time.
pub fn open_box(
    root: &Path,
    key: &str,
    today: NaiveDate,
    json: bool,
    session: &Session,
    full: bool,
) -> Result<Outcome> {
    target_name(key).map_err(|e| anyhow!(e))?;
    let target = match aim(root, key) {
        Aim::Box { key, collections } => {
            return open_whole_box(root, &key, &collections, today, json, session, full)
        }
        Aim::Collection(target) => target,
    };
    let key = target.as_str();
    let loaded = load_collection_lenient(root, key)?;
    let (readme, readme_bytes) =
        readme_served(root, &loaded.dir, loaded.schema().template_with_types())?;
    // One judgement of the box serves the flags of the hot view and the counts of the open view.
    let graph = RepoGraph::new(root);
    let judged = judge_box(&graph, &loaded);
    let hot = hot_view::evaluate_without_unread_note(
        &HotViewArgs {
            collection: key.to_string(),
            project: Some(root.to_path_buf()),
            json,
        },
        root,
        today,
        &graph,
        judged
            .as_ref()
            .map(|judged| reasons_of(judged))
            .map_err(hot_view::one_line),
    );
    if hot.code != 0 {
        return Ok(hot);
    }
    let schema = loaded.schema();
    let list = own_verbs(root, &loaded.address);
    let shadowed = shadowed(root, &loaded.address);
    let index = script_index::summary(root, &loaded.address);
    let entry_scripts = script_index::entry_scripts(root, &loaded.dir);
    // A box of one collection opens on this view, so the verbs of the whole box are listed here.
    let one_collection = collection_addresses(root)
        .iter()
        .filter(|a| a.box_key == loaded.address.box_key)
        .count()
        == 1;
    let (box_list, box_shadowed) = if one_collection {
        box_scripts_of(root, &loaded.address.box_key)
    } else {
        Default::default()
    };
    let fields: Vec<&str> = schema.fields.keys().map(String::as_str).collect();
    let field_signatures: Vec<String> = schema
        .fields
        .iter()
        .map(|(name, ty)| field_signature(schema, name, ty))
        .collect();
    let required: Vec<&str> = schema.required_fields.iter().map(String::as_str).collect();
    let decisions = judged
        .as_ref()
        .ok()
        .and_then(|judged| decision_counts(&loaded, judged));
    let pend = super::pending::read(root);
    let memories = memory_rows(&loaded);
    let stdout = if json {
        let hot: Value = serde_json::from_str(&hot.stdout)?;
        let statuses: serde_json::Map<String, Value> = schema
            .statuses
            .iter()
            .map(|(name, class)| (name.clone(), json!(class.word())))
            .collect();
        let field_values: serde_json::Map<String, Value> = schema
            .fields
            .iter()
            .filter_map(|(name, ty)| match ty {
                FieldType::Enum(values) => Some((name.clone(), json!(values))),
                _ => None,
            })
            .collect();
        let mut value = json!({
            "schema_version": super::READ_SCHEMA_VERSION,
            "shown": true,
            "key": key,
            "box": loaded.address.box_key.as_str(),
            "address": loaded.address.to_string(),
            "dir": loaded.dir,
            "schema": {
                "title": schema.title,
                "kinds": schema.entry_kinds,
                "fields": fields,
                "field_values": field_values,
                "required_fields": required,
                "statuses": statuses,
                "initial_status": schema.initial_status,
            },
            "verbs": list.iter().map(|(v, after_check)| {
                let mut value = verb_json(v);
                if *after_check {
                    value["runs_after_core_check"] = json!(true);
                }
                value
            }).collect::<Vec<_>>(),
            "shadowed": shadowed,
            "unread": unread_json(loaded.not_read()),
            "hot_view": hot,
            "readme": readme,
        });
        if !memories.is_empty() {
            value["memories"] = json!(memories
                .iter()
                .map(|(key, title)| json!({"key": key, "title": title}))
                .collect::<Vec<_>>());
        }
        if one_collection {
            value["box_verbs"] = json!(box_list.iter().map(verb_json).collect::<Vec<_>>());
            value["shadowed_box_scripts"] = json!(box_shadowed);
        }
        if let Some((path, count)) = &index {
            value["scripts_index"] = json!({"path": path, "count": count});
        }
        if let Some((count, entries)) = entry_scripts {
            value["entry_scripts"] = json!({"count": count, "entries": entries});
        }
        if let Some((in_force, suspect)) = decisions {
            value["decisions"] = json!({"in_force": in_force, "suspect": suspect});
        }
        if let Some(write) = schema.write_contract() {
            value["schema"]["write"] = json!(write);
        }
        if !schema.types.is_empty() {
            value["types"] = json!(schema.types);
            value["type_verbs"] = json!(schema.verbs);
        }
        let partly = required_only_for(schema);
        if !partly.is_empty() {
            value["schema"]["required_only_for"] = json!(partly);
        }
        if let Some(name) = &schema.template_name {
            value["schema"]["template"] = json!(name);
        }
        if let Some(version) = schema.template_version {
            value["schema"]["template_version"] = json!(version);
        }
        pend.box_json(&loaded.dir, &mut value);
        format!("{value}\n")
    } else {
        let mut text = format!(
            "{key} ({}): {}\nin box {} (key {})\n",
            lifecycle_word(loaded.schema().lifetime),
            schema.title,
            loaded.address.box_key,
            loaded.address.readme_key()
        );
        if let Some(name) = &schema.template_name {
            match schema.template_version {
                Some(version) => {
                    let _ = writeln!(text, "template: {name}, version {version}");
                }
                None => {
                    let _ = writeln!(text, "template: {name}");
                }
            }
        }
        if !schema.entry_kinds.is_empty() {
            let _ = writeln!(text, "kinds: {}", schema.entry_kinds.join(", "));
        }
        if !schema.types.is_empty() {
            let label = if schema.types.len() == 1 {
                "type"
            } else {
                "types"
            };
            let verbs: Vec<&str> = schema.verbs.keys().map(String::as_str).collect();
            let _ = writeln!(
                text,
                "{label}: {} (verbs: {})",
                schema.types.join(", "),
                verbs.join(", ")
            );
        }
        if !field_signatures.is_empty() {
            let _ = writeln!(text, "fields: {}", field_signatures.join(", "));
        }
        let statuses: Vec<String> = schema
            .statuses
            .iter()
            .map(|(name, class)| format!("{name} ({})", class.word()))
            .collect();
        let _ = writeln!(
            text,
            "statuses: {}; a new entry starts as {}",
            statuses.join(", "),
            schema.initial_status
        );
        if let Some(write) = schema.write_contract() {
            let _ = writeln!(text, "{write}");
        }
        if let Some((in_force, suspect)) = decisions {
            let _ = writeln!(
                text,
                "decisions: {in_force} in force, {suspect} suspect ({} {key} decisions)",
                box_command()
            );
        }
        if !loaded.not_read().is_empty() {
            let paths: Vec<String> = loaded
                .not_read()
                .iter()
                .map(|u| clipped_to(&u.rel_path, UNREAD_PATH_CLIP))
                .collect();
            let _ = writeln!(
                text,
                "{} not read: {}",
                count_files(paths.len()),
                paths.join(", ")
            );
        }
        let lines: Vec<Verb> = list
            .iter()
            .map(
                |(v, after_check)| match (after_check, v.description.is_empty()) {
                    (false, _) => v.clone(),
                    (true, true) => Verb {
                        description: AFTER_CHECK.to_string(),
                        ..v.clone()
                    },
                    (true, false) => Verb {
                        description: format!("{} {AFTER_CHECK}", v.description),
                        ..v.clone()
                    },
                },
            )
            .collect();
        text.push_str(&verb_lines("own verbs", &lines));
        if !shadowed.is_empty() {
            let _ = writeln!(text, "shadowed scripts, never run: {}", shadowed.join(", "));
        }
        if let Some((path, count)) = &index {
            let _ = writeln!(text, "scripts: {count} listed in {path}");
        }
        if let Some((count, entries)) = entry_scripts {
            let _ =
                writeln!(
                text,
                "scripts: {count} in the files of {entries} {}; `{} {key} show <entry>` prints {}",
                if entries == 1 { "entry" } else { "entries" },
                box_command(),
                if count == 1 { "its path" } else { "their paths" }
            );
        }
        text.push_str(&box_script_lines(&box_list, &box_shadowed));
        text.push('\n');
        text.push_str(&hot.stdout);
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&memory_lines(key, &memories));
        if !readme.is_empty() {
            text.push('\n');
            let address = loaded.address.to_string();
            match readme::print_once(session, root, &address, &readme, full) {
                readme::Print::Full => {
                    if let Some(line) = readme::budget_line(readme_bytes) {
                        text.push_str(&line);
                        text.push('\n');
                    }
                    text.push_str(&readme);
                }
                readme::Print::Repeat { bytes } => {
                    text.push_str(&naming_project(&readme::repeat_line(key, bytes)));
                }
            }
            text.push('\n');
        }
        text.push_str(&pend.box_text(&loaded.dir));
        text
    };
    Ok(Outcome { code: 0, stdout })
}

/// Open the box `key` of no collection or of several, or the group `key` (`<box>/<path>`, a
/// folder of collections with no readme): its title and summary (a group has none), one line per
/// collection (ended ones too, with their day; named by the path below `key`), how to open one,
/// the verbs of the whole box and its scripts that never run (`box_verbs`, `shadowed_box_scripts`),
/// and the body of its readme. A box readme that is missing or does not parse is said in one line,
/// and the rest is shown.
fn open_whole_box(
    root: &Path,
    key: &str,
    collections: &[Address],
    today: NaiveDate,
    json: bool,
    session: &Session,
    full: bool,
) -> Result<Outcome> {
    // A group of collections is a folder with no readme and no `scripts/`: it has no box readme
    // to report missing, and its collections are named by their path below it.
    let is_group = key.contains('/');
    let readme = if is_group {
        Err(String::new())
    } else {
        box_readme(root, key)
    };
    let below = key.split('/').count();
    let relative = |a: &Address| {
        a.segments()
            .iter()
            .skip(below)
            .map(|k| k.as_str())
            .collect::<Vec<_>>()
            .join("/")
    };
    let mut lines = collection_lines(
        &RepoGraph::new(root),
        collections.iter().map(|a| (a.to_string(), a.clone())),
        today,
    );
    let here = format!("{key}/");
    lines.extend(
        unlisted_folders(root)
            .iter()
            .filter_map(unlisted_line)
            .filter(|c| c.address.to_string().starts_with(&here)),
    );
    let body = readme_body(root, &format!("{BOXES_DIR}/{key}")).unwrap_or_default();
    let (box_list, box_shadowed) = Key::parse(key)
        .map(|k| box_scripts_of(root, &k))
        .unwrap_or_default();
    let stdout = if json {
        let value = json!({
            "schema_version": super::READ_SCHEMA_VERSION,
            "shown": true,
            "box": key,
            "box_verbs": box_list.iter().map(verb_json).collect::<Vec<_>>(),
            "shadowed_box_scripts": box_shadowed,
            "title": readme.as_ref().ok().map(|r| r.title.clone()),
            "summary": readme.as_ref().ok().and_then(|r| r.summary.clone()),
            "readme_problem": readme.as_ref().err().filter(|_| !is_group),
            "collections": lines.iter().map(|c| json!({
                "address": c.address.to_string(),
                "key": c.address.readme_key().to_string(),
                "dir": c.dir,
                "lifecycle": c.lifecycle,
                "title": c.title,
                "hot": c.hot,
                "ended": c.ended.map(|d| d.to_string()),
                "problem": c.problem,
                "unread": c.unread,
                "unparsed": c.unparsed,
            })).collect::<Vec<_>>(),
            "readme": body,
        });
        format!("{value}\n")
    } else {
        let mut text = match &readme {
            Ok(r) => {
                let mut t = format!("{key} (box): {}\n", r.title);
                if let Some(summary) = &r.summary {
                    let _ = writeln!(t, "{summary}");
                }
                t
            }
            Err(_) if is_group => format!("{key} (group)\n"),
            Err(why) => format!("{key} (box)\nbox readme: {why}\n"),
        };
        if lines.is_empty() {
            let _ = writeln!(
                text,
                "collections: none; a collection is a folder {BOXES_DIR}/{key}/<collection>/ with a readme"
            );
        } else {
            let _ = writeln!(text, "collections:");
            for c in &lines {
                let (mut line, _) = collection_text(c, "  ", &relative(&c.address), false);
                if !c.title.is_empty() {
                    line = format!("{}: {}\n", line.trim_end(), c.title);
                }
                text.push_str(&line);
            }
            let _ = writeln!(
                text,
                "open one: {command} {key}/<collection>; a core verb on {key} runs over them ({command} {key} help)",
                command = box_command()
            );
        }
        text.push_str(&box_script_lines(&box_list, &box_shadowed));
        if !body.is_empty() {
            text.push('\n');
            match readme::print_once(session, root, key, &body, full) {
                readme::Print::Full => text.push_str(&body),
                readme::Print::Repeat { bytes } => {
                    text.push_str(&naming_project(&readme::repeat_line(key, bytes)));
                }
            }
            text.push('\n');
        }
        text
    };
    Ok(Outcome { code: 0, stdout })
}

/// What `git` says in `root`, one trimmed output, or `None` when it cannot say. `git` gets the
/// environment of this process without [`GIT_REDIRECTING_ENV`]: a hook exports `GIT_INDEX_FILE`,
/// and the report is about the repository at `root`, not about what an exported variable points at.
pub(super) fn git(root: &Path, args: &[&str]) -> Option<String> {
    let out = git_command(root, args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// `git --no-optional-locks -C <root> <args>` with [`GIT_REDIRECTING_ENV`] removed: the one place
/// `git` builds its command, so a test can inspect it without touching the process environment.
fn git_command(root: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new("git");
    cmd.arg("--no-optional-locks")
        .arg("-C")
        .arg(root)
        .args(args);
    for var in GIT_REDIRECTING_ENV {
        cmd.env_remove(var);
    }
    cmd
}

/// What `codescout py status` says, as the text after `python environment: `. Asks `exe`, which
/// is the `codescout` binary (a unit test passes a path that is not one). The status call builds
/// no environment.
fn python_status(exe: &Path, root: &Path) -> std::result::Result<String, String> {
    let out = Command::new(exe)
        .arg("py")
        .arg("--project")
        .arg(root)
        .args(["status", "--json"])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cannot start {}: {e}", exe.display()))?;
    if !out.status.success() {
        return Err(match out.status.code() {
            Some(c) => format!("`codescout py status` exited {c}"),
            None => "`codescout py status` was stopped by a signal".to_string(),
        });
    }
    let v: Value = serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("`codescout py status` gave no JSON: {e}"))?;
    let python = v["python"].as_str().unwrap_or("no interpreter");
    let current = if v["current"].as_bool() == Some(true) {
        "current"
    } else {
        "not current"
    };
    let installer = v["installer"].as_str().unwrap_or("unknown");
    Ok(format!("{python}, {current}, installer {installer}"))
}

/// The `python environment:` line for the root box. It never fails: a spawn problem reads
/// `python environment: unknown (<reason>)`.
pub fn python_line(exe: &Path, root: &Path) -> String {
    match python_status(exe, root) {
        Ok(text) => format!("python environment: {text}"),
        Err(reason) => format!(
            "python environment: unknown ({})",
            reason.replace('\n', " ")
        ),
    }
}

/// The count of `.md` topics below `.codescout/memories/`.
fn memory_topics(root: &Path) -> usize {
    fn walk(dir: &Path) -> usize {
        let Ok(read) = std::fs::read_dir(dir) else {
            return 0;
        };
        read.flatten()
            .map(|e| {
                let p = e.path();
                match e.file_type() {
                    Ok(t) if t.is_dir() => walk(&p),
                    Ok(t) if t.is_file() && p.extension().is_some_and(|x| x == "md") => 1,
                    _ => 0,
                }
            })
            .sum()
    }
    walk(&root.join(MEMORIES_DIR))
}

/// One collection of the root listing.
struct CollectionLine {
    /// The shortest target that names it: its bare name, or its address when another box holds a
    /// collection of that name.
    key: String,
    address: Address,
    lifecycle: &'static str,
    /// The count of hot entries; `None` when the collection has no hot view (ended) or could not
    /// be loaded.
    hot: Option<usize>,
    /// Why it could not be loaded.
    problem: Option<String>,
    /// How many entry files of it could not be read; the rest of it loaded.
    unread: usize,
    /// How many entry files of it were read and do not parse as an entry.
    unparsed: usize,
    /// What the root report says of a live stream ([`end::stream_view`]); `None` for the others.
    stream: Option<end::StreamView>,
    /// The first sentence of its readme body, at most [`SUMMARY_BYTES`]; empty when it has none.
    summary: String,
    /// The repo-relative folder of the collection.
    dir: Option<String>,
    /// The collection's `hot_cap`; `None` when it has none or could not be loaded.
    hot_cap: Option<u32>,
    /// The day its readme says it ended; `None` while it runs.
    ended: Option<NaiveDate>,
    /// The title of its readme; empty when it could not be loaded.
    title: String,
    /// What the root view says of the root ledger, from this one load, so its hot count is the
    /// [`Self::hot`] of the listing; `None` for every other collection, and when the ledger's flags
    /// could not be judged with the other boxes.
    root_ledger: Option<Runtime>,
}

/// `1 file`, `2 files`.
fn count_files(n: usize) -> String {
    format!("{n} {}", if n == 1 { "file" } else { "files" })
}

/// Every live collection, by address, each under the shortest target that names it, and each of
/// `unlisted` that has an address, with its problem. An ended collection is no longer listed.
fn collections(graph: &RepoGraph, unlisted: &[Unlisted], today: NaiveDate) -> Vec<CollectionLine> {
    let mut lines: Vec<CollectionLine> =
        collection_lines(graph, collection_targets(graph.root()), today)
            .into_iter()
            .filter(|c| c.ended.is_none())
            .collect();
    lines.extend(unlisted.iter().filter_map(unlisted_line));
    lines.sort_by(|a, b| a.address.cmp(&b.address));
    lines
}

/// The line of `u`, under its address; `None` when it has none ([`Unlisted::address`]).
fn unlisted_line(u: &Unlisted) -> Option<CollectionLine> {
    let address = u.address()?;
    Some(problem_line(address.to_string(), address, u.why.clone()))
}

/// The line of each target `(key, address)`. The collections are loaded first and the boxes that
/// judge a kind are judged from one repository listing, not one each.
fn collection_lines(
    graph: &RepoGraph,
    targets: impl IntoIterator<Item = (String, Address)>,
    today: NaiveDate,
) -> Vec<CollectionLine> {
    let root = graph.root();
    let loaded: Vec<_> = targets
        .into_iter()
        .map(|(key, address)| {
            let loaded = load_collection_lenient(root, &address.to_string());
            (key, address, loaded)
        })
        .collect();
    let boxes: Vec<&LoadedCollection> = loaded
        .iter()
        .filter_map(|(_, _, loaded)| loaded.as_ref().ok())
        .collect();
    let suspects = suspects_by_box(graph, &boxes);
    loaded
        .into_iter()
        .filter_map(|(key, address, loaded)| {
            let flags = loaded.as_ref().ok().and_then(|l| suspects.get(&l.dir));
            collection_line(graph, key, address, today, loaded, flags)
        })
        .collect()
}

/// The line of the collection `address`, listed as `key`; `None` when its folder holds no
/// collection after all (it vanished since the walk). `suspects` is absent for a collection that
/// holds no judged entry, or when no box could be judged ([`suspects_by_box`]).
fn collection_line(
    graph: &RepoGraph,
    key: String,
    address: Address,
    today: NaiveDate,
    loaded: Result<LoadedCollection, CollectionLoadError>,
    suspects: Option<&BTreeMap<Key, String>>,
) -> Option<CollectionLine> {
    match loaded {
        Ok(loaded) => {
            let none = BTreeMap::new();
            let view =
                build_collection_hot_view(graph, &loaded, today, suspects.unwrap_or(&none)).ok();
            Some(CollectionLine {
                stream: (!loaded.node().ended)
                    .then(|| end::stream_view(graph.root(), &loaded))
                    .flatten(),
                hot: view.as_ref().map(|v| v.hot),
                root_ledger: view
                    .filter(|_| address == root_ledger_address())
                    .filter(|_| suspects.is_some() || !holds_judged(&loaded))
                    .map(|v| Runtime::of(&loaded, &v)),
                lifecycle: lifecycle_word(loaded.schema().lifetime),
                unread: loaded.not_read().len(),
                unparsed: unparsed_only(&loaded).len(),
                summary: collection_summary(graph.root(), &loaded.dir),
                hot_cap: loaded.schema().hot_cap,
                dir: Some(loaded.dir.clone()),
                ended: loaded.schema().ended,
                title: loaded.schema().title.clone(),
                key,
                address,
                problem: None,
            })
        }
        Err(e) if e.is_missing() => None,
        Err(e) => Some(problem_line(key, address, hot_view::one_line(&anyhow!(e)))),
    }
}

/// The line of a collection that could not be loaded, with the reason.
fn problem_line(key: String, address: Address, problem: String) -> CollectionLine {
    CollectionLine {
        lifecycle: "unknown",
        hot: None,
        unread: 0,
        unparsed: 0,
        stream: None,
        summary: String::new(),
        hot_cap: None,
        dir: Some(address.dir()),
        ended: None,
        title: String::new(),
        problem: Some(problem),
        root_ledger: None,
        key,
        address,
    }
}

/// A stream with open entries and no commit on its folder for longer than its `stale_after`.
struct Stalled {
    key: String,
    open: usize,
    days: i64,
}

/// The streams of `cols` that are stalled, in key order. A stream with no `stale_after`, no open entry
/// or no commit on its folder (git cannot say how long it has been quiet) is not listed.
fn stalled_streams(root: &Path, today: NaiveDate, cols: &[CollectionLine]) -> Vec<Stalled> {
    cols.iter()
        .filter_map(|c| {
            let view = c.stream.as_ref()?;
            let limit = i64::from(view.stale_after?);
            (view.open > 0).then_some(())?;
            let days = end::quiet_days(root, today, c.dir.as_deref()?)?;
            (days > limit).then(|| Stalled {
                key: c.key.clone(),
                open: view.open,
                days,
            })
        })
        .collect()
}

/// The folders of `.codescout/box/state/` that belong to no live collection, as repo-relative
/// paths: a folder `<box>` of a box that holds none of `live`, and a folder `<box>/<collection>` of
/// a collection that `live` does not hold. The folder of the batched records
/// ([`batch::BATCH_DIR`]) belongs to no box and is never listed, and neither is a `.box` folder, the
/// state of a box's own verbs: [`folders`] lists plain names only.
fn missing_boxes(root: &Path, live: &[Address]) -> Vec<String> {
    let mut out = Vec::new();
    for box_key in folders(root, STATE_DIR) {
        let path = format!("{STATE_DIR}/{box_key}");
        if path == super::batch::BATCH_DIR {
            continue;
        }
        let held: Vec<&Address> = live
            .iter()
            .filter(|a| a.box_key.as_str() == box_key)
            .collect();
        if held.is_empty() {
            out.push(path);
            continue;
        }
        for collection in folders(root, &path) {
            if !held
                .iter()
                .any(|a| a.collection.segments()[0].as_str() == collection)
            {
                out.push(format!("{path}/{collection}"));
            }
        }
    }
    out
}

/// `text` cut to at most `max` bytes, on a character boundary, with `…` where it was cut.
fn clip_bytes(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let mut end = max.saturating_sub('…'.len_utf8());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
}

/// The first paragraph of `text` that is no heading (its lines, one per line), at most `max`
/// bytes; empty when there is none.
fn first_paragraph(text: &str, max: usize) -> String {
    let mut paragraph: Vec<&str> = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            if paragraph.is_empty() {
                continue;
            }
            break;
        }
        paragraph.push(line);
    }
    clip_bytes(&paragraph.join("\n"), max)
}

/// The `## ` headings of `text` in file order, outside code fences, joined by ` · `, at most `max`
/// bytes. Names that do not fit end the list as `+N`; empty when there is no heading, or when not
/// even the first one fits.
fn index_sections(text: &str, max: usize) -> String {
    let mut names: Vec<&str> = Vec::new();
    let mut fenced = false;
    for line in text.lines().map(str::trim_end) {
        if line.starts_with("```") || line.starts_with("~~~") {
            fenced = !fenced;
        } else if !fenced {
            if let Some(name) = line.strip_prefix("## ") {
                names.push(name.trim());
            }
        }
    }
    const SEP: &str = " · ";
    // Room kept for ` · +N` while names are left out.
    const TAIL: usize = SEP.len() + 3;
    let mut out = String::new();
    for (i, name) in names.iter().enumerate() {
        let more = names.len() - i - 1;
        let joined = out.len() + if out.is_empty() { 0 } else { SEP.len() } + name.len();
        if joined + if more > 0 { TAIL } else { 0 } > max {
            if out.is_empty() {
                return out;
            }
            out.push_str(&format!("{SEP}+{}", names.len() - i));
            return out;
        }
        if !out.is_empty() {
            out.push_str(SEP);
        }
        out.push_str(name);
    }
    out
}

/// The first sentence of the readme `readme`, after its frontmatter and its heading, on one line,
/// at most `max` bytes; empty when the readme has no text beyond the heading.
fn first_sentence(readme: &str, max: usize) -> String {
    let body = match frontmatter::parse(readme) {
        Ok((_, body)) => body,
        Err(_) => readme,
    };
    let text = first_paragraph(body, usize::MAX).replace('\n', " ");
    let mut end = text.len();
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if matches!(c, '.' | '!' | '?') && chars.peek().is_none_or(|(_, n)| n.is_whitespace()) {
            end = i + c.len_utf8();
            break;
        }
    }
    clip_bytes(&text[..end], max)
}

/// The root ledger as the root view reads it.
enum Runtime {
    /// No collection has the key of the root ledger.
    Missing,
    /// The ledger is there and cannot be loaded; carries why.
    Broken(String),
    Loaded {
        lifecycle: &'static str,
        /// The hot entries before the ledger's own `hot_cap`.
        hot: usize,
        /// The hot entries the ledger's hot view shows, in rank order.
        entries: Vec<HotRow>,
        candidates: Vec<Candidate>,
    },
}

/// One hot entry of the root ledger.
struct HotRow {
    key: String,
    kind: String,
    status: String,
    title: String,
}

impl Runtime {
    /// The loaded root ledger `loaded`, whose hot view is `view`.
    fn of(loaded: &LoadedCollection, view: &HotView) -> Runtime {
        Runtime::Loaded {
            lifecycle: lifecycle_word(loaded.schema().lifetime),
            hot: view.hot,
            entries: view
                .entries
                .iter()
                .map(|e| HotRow {
                    key: e.row.key.to_string(),
                    kind: e.row.entry_kind.clone(),
                    status: e.row.status.clone(),
                    title: e.row.title.clone(),
                })
                .collect(),
            candidates: candidates(loaded),
        }
    }
}

/// The root ledger of `root` as of `today`, read by itself: for a ledger that the listing of every
/// collection has no answer for ([`CollectionLine::root_ledger`]). An ended root ledger still holds
/// the key: it is `Broken` with that reason, so the view does not offer a `box new` that would be
/// refused.
fn runtime(graph: &RepoGraph, today: NaiveDate) -> Runtime {
    match load_collection_lenient(graph.root(), ROOT_LEDGER) {
        Ok(loaded) => {
            match build_collection_hot_view(graph, &loaded, today, &suspect_reasons(graph, &loaded))
            {
                Ok(view) => Runtime::of(&loaded, &view),
                Err(ended) => Runtime::Broken(ended.to_string()),
            }
        }
        Err(e) if e.is_missing() => Runtime::Missing,
        Err(e) => Runtime::Broken(hot_view::one_line(&anyhow!(e))),
    }
}

/// Whether the root ledger is missing: the view would say `runtime: none`. A ledger that exists but
/// cannot be loaded is not missing. It reads the collection and does not build the hot view.
pub(super) fn root_ledger_is_missing(root: &Path) -> bool {
    load_collection_lenient(root, ROOT_LEDGER).is_err_and(|e| e.is_missing())
}

/// The `candidates:` line of the root view; `None` when there is no root ledger to read them from.
fn candidates_line(runtime: &Runtime) -> Option<String> {
    let Runtime::Loaded { candidates, .. } = runtime else {
        return None;
    };
    if candidates.is_empty() {
        return Some(format!(
            "candidates: none (no topic of {ROOT_LEDGER_NAME} has enough open entries)\n"
        ));
    }
    let mut parts: Vec<String> = candidates
        .iter()
        .take(CANDIDATES_SHOWN)
        .map(|c| {
            format!(
                "{} ({} open)",
                one_line_bytes(&c.topic, TOPIC_BYTES),
                c.open
            )
        })
        .collect();
    if let Some(more) = candidates
        .len()
        .checked_sub(CANDIDATES_SHOWN)
        .filter(|n| *n > 0)
    {
        parts.push(format!("and {more} more"));
    }
    Some(format!(
        "candidates: {}; see: {} check\n",
        parts.join(", "),
        box_command()
    ))
}

/// What the root view says of the streams: one `can end:` line (clipped), then at most
/// [`STALLED_SHOWN`] `stalled:` lines and a count of the rest. Empty when no stream can end and
/// none is stalled.
fn streams_text(can_end: &[&str], stalled: &[Stalled]) -> String {
    let mut t = String::new();
    if !can_end.is_empty() {
        let _ = writeln!(
            t,
            "can end: {}",
            clipped_to(&can_end.join(", "), PROBLEM_BYTES)
        );
    }
    for s in stalled.iter().take(STALLED_SHOWN) {
        let _ = writeln!(
            t,
            "stalled: {} ({} open, no commit for {} days)",
            clipped_to(&s.key, PROBLEM_BYTES),
            s.open,
            s.days
        );
    }
    if let Some(more) = stalled.len().checked_sub(STALLED_SHOWN).filter(|n| *n > 0) {
        let _ = writeln!(t, "stalled: and {more} more ({} --json)", box_command());
    }
    t
}

/// The streams of the root view in one line, for when [`streams_text`] does not fit the cap.
fn streams_summary(can_end: &[&str], stalled: &[Stalled]) -> String {
    if can_end.is_empty() && stalled.is_empty() {
        return String::new();
    }
    format!(
        "streams: {} can end, {} stalled ({} --json)\n",
        can_end.len(),
        stalled.len(),
        box_command()
    )
}

/// One line of the box list of the root view, and whether it is a warning (a box that cannot be
/// loaded, or one with files that were not read): a warning is never dropped to fit the cap, but
/// the view shows at most [`WARNINGS_SHOWN`] of them and counts the rest. When the box key and
/// collection path differ, the full `<box>/<collection>` address is shown so the parent box is
/// not hidden. The line is at most [`BOX_LINE_BYTES`].
fn box_line(c: &CollectionLine) -> (String, bool) {
    let address;
    let name = if c.address.box_key.as_str() == c.address.collection.to_string() {
        c.key.as_str()
    } else {
        address = c.address.to_string();
        address.as_str()
    };
    collection_text(c, "  ", name, true)
}

/// The line of the collection `c` named `name` after `indent`, with its first sentence when
/// `with_summary`, and whether it is a warning ([`box_line`]). At most [`BOX_LINE_BYTES`].
fn collection_text(
    c: &CollectionLine,
    indent: &str,
    name: &str,
    with_summary: bool,
) -> (String, bool) {
    if let Some(problem) = &c.problem {
        let line = format!(
            "{indent}{name} (cannot be loaded): {}",
            one_line_bytes(problem, PROBLEM_BYTES)
        );
        return (format!("{}\n", clip_bytes(&line, BOX_LINE_BYTES)), true);
    }
    let mut line = match c.hot {
        Some(h) => format!("{indent}{name} ({}) {h} hot", c.lifecycle),
        None => match c.ended {
            Some(day) => format!("{indent}{name} ({}) ended {day}", c.lifecycle),
            None => format!("{indent}{name} ({}) ended", c.lifecycle),
        },
    };
    if c.unread > 0 {
        let _ = write!(line, "; {} not read", count_files(c.unread));
    }
    if with_summary && !c.summary.is_empty() {
        let _ = write!(line, "  {}", c.summary);
    }
    (
        format!("{}\n", clip_bytes(&line, BOX_LINE_BYTES)),
        c.unread > 0,
    )
}

/// One box of the root view's box list: its line, its collections, and whether a line of it is a
/// warning.
struct BoxItem {
    head: String,
    /// `(name, line, warning)` per live collection; empty for a box shown as one line.
    collections: Vec<(String, String, bool)>,
    warning: bool,
}

impl BoxItem {
    /// The item with one line per collection (`names` is `None`), or with its collections named on
    /// one line, the first `names` of them. A warning line always stands whole.
    fn text(&self, names: Option<usize>) -> String {
        let mut text = self.head.clone();
        let mut named = Vec::new();
        for (name, line, warning) in &self.collections {
            if names.is_none() || *warning {
                text.push_str(line);
            } else {
                named.push(name.as_str());
            }
        }
        if let Some(shown) = names.filter(|n| *n > 0 && !named.is_empty()) {
            text.push_str(&names_line(&named, shown));
        }
        text
    }
}

/// One line naming the first `shown` collections of a box, fewer when that passes
/// [`BOX_LINE_BYTES`], then how many more there are. A name is not clipped as [`names_with_more`]
/// clips it: it is the address of the collection.
fn names_line(names: &[&str], shown: usize) -> String {
    let mut shown = shown.min(names.len());
    loop {
        let mut line = format!("    {}", names[..shown].join(", "));
        if let Some(more) = names.len().checked_sub(shown).filter(|n| *n > 0) {
            let _ = write!(line, ", and {more} more");
        }
        if line.len() <= BOX_LINE_BYTES || shown <= 1 {
            return format!("{}\n", clip_bytes(&line, BOX_LINE_BYTES));
        }
        shown -= 1;
    }
}

/// The item of a box of several live collections in the root view, or of one that has a summary:
/// `{box} (box) {n} collections {summary}` (`1 collection` for one), then its collections.
fn box_group(box_key: &str, summary: &str, group: &[&CollectionLine]) -> BoxItem {
    let n = group.len();
    let noun = if n == 1 { "collection" } else { "collections" };
    let mut line = format!("  {box_key} (box) {n} {noun}");
    if !summary.is_empty() {
        let _ = write!(line, "  {}", one_line_bytes(summary, SUMMARY_BYTES));
    }
    let collections: Vec<(String, String, bool)> = group
        .iter()
        .map(|c| {
            let name = c.address.collection.to_string();
            let (child, warn) = collection_text(c, "    ", &name, false);
            (name, child, warn)
        })
        .collect();
    BoxItem {
        head: format!("{}\n", clip_bytes(&line, BOX_LINE_BYTES)),
        warning: collections.iter().any(|(_, _, warn)| *warn),
        collections,
    }
}

/// The readme of the box `box_key`, parsed, or why it cannot be: it has none, it cannot be read,
/// or it does not parse.
fn box_readme(root: &Path, box_key: &str) -> std::result::Result<BoxReadme, String> {
    let dir = root.join(BOXES_DIR).join(box_key);
    let name = std::fs::read_dir(&dir)
        .map_err(|e| format!("cannot list {BOXES_DIR}/{box_key}: {e}"))?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| !t.is_dir()))
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter(|n| is_folder_index(n))
        .min()
        .ok_or_else(|| format!("{BOXES_DIR}/{box_key} has no readme"))?;
    let rel = format!("{BOXES_DIR}/{box_key}/{name}");
    let text = std::fs::read_to_string(dir.join(&name)).map_err(|e| format!("{rel}: {e}"))?;
    let key = Key::parse(box_key).map_err(|e| format!("{rel}: {e}"))?;
    parse_box_readme(key, &text).map_err(|e| format!("{rel}: {e}"))
}

/// The lines of the box list of the root view, in address order: a box of several collections is a
/// group ([`box_group`]); a box of one collection is one line ([`box_line`]; the root ledger is left
/// out, the head shows it), unless its readme has a summary: that box is a group too, so that the
/// filing rule of the box is not lost while the box holds one collection.
fn box_list(root: &Path, cols: &[CollectionLine]) -> Vec<BoxItem> {
    let ledger = root_ledger_address();
    let mut lines = Vec::new();
    let mut rest = cols;
    while let Some(first) = rest.first() {
        let box_key = first.address.box_key.clone();
        let n = rest
            .iter()
            .take_while(|c| c.address.box_key == box_key)
            .count();
        let group: Vec<&CollectionLine> = rest[..n].iter().collect();
        rest = &rest[n..];
        let summary = box_readme(root, box_key.as_str())
            .ok()
            .and_then(|r| r.summary)
            .unwrap_or_default();
        match group.as_slice() {
            [one] if one.address == ledger => {}
            [one] if summary.is_empty() => {
                let (head, warning) = box_line(one);
                lines.push(BoxItem {
                    head,
                    collections: Vec::new(),
                    warning,
                });
            }
            many => lines.push(box_group(box_key.as_str(), &summary, many)),
        }
    }
    lines
}

/// One object per box of `root` for the JSON view: `{key, title, summary, collections, problem}`,
/// where `collections` are the addresses of its live collections (`cols`). A box folder with no
/// readme or one that does not parse has a `null` title and summary; `codescout box check` names
/// why. `problem` names what of the box is not listed (`unlisted`) and why, the box folder itself or
/// a folder below it: more collections may sit there than `collections` says. Else it is `null`.
fn box_facts(root: &Path, cols: &[CollectionLine], unlisted: &[Unlisted]) -> Vec<Value> {
    let mut broken: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for u in unlisted {
        let whys = broken.entry(u.box_name()).or_default();
        whys.push(format!("{}: {}", u.path.join("/"), u.why));
    }
    let mut keys: std::collections::BTreeSet<String> =
        box_keys(root).into_iter().map(|k| k.to_string()).collect();
    keys.extend(cols.iter().map(|c| c.address.box_key.to_string()));
    keys.extend(broken.keys().map(ToString::to_string));
    keys.into_iter()
        .map(|key| {
            let readme = box_readme(root, &key).ok();
            json!({
                "key": key,
                "title": readme.as_ref().map(|r| r.title.clone()),
                "summary": readme.and_then(|r| r.summary),
                "collections": cols
                    .iter()
                    .filter(|c| c.address.box_key.as_str() == key)
                    .filter(|c| !unlisted.iter().any(|u| u.address().as_ref() == Some(&c.address)))
                    .map(|c| c.address.to_string())
                    .collect::<Vec<_>>(),
                "problem": broken.get(key.as_str()).map(|whys| whys.join("; ")),
            })
        })
        .collect()
}

/// `text` on one line (as [`clipped_to`] flattens it) and cut to at most `max` bytes, on a
/// character boundary, with `…` where it was cut.
pub(super) fn one_line_bytes(text: &str, max: usize) -> String {
    clip_bytes(&clipped_to(text, usize::MAX), max)
}

/// The names of `names` that the root view lists: the first `shown`, each at most
/// [`LIST_NAME_BYTES`], then `and N more` when there are others.
fn names_with_more(names: &[&str], shown: usize) -> String {
    let mut parts: Vec<String> = names
        .iter()
        .take(shown)
        .map(|n| one_line_bytes(n, LIST_NAME_BYTES))
        .collect();
    if let Some(more) = names.len().checked_sub(shown).filter(|n| *n > 0) {
        parts.push(format!("and {more} more"));
    }
    parts.join(", ")
}

/// The Python environment text of the state line, one line, as `python_line` gives it.
fn state_python(python: &str) -> String {
    one_line_bytes(python, PROBLEM_BYTES)
}

/// The one `state:` line of the root view. The repository and the branch are cut to
/// [`NAME_BYTES`], the target branch to [`TARGET_BYTES`], the head to [`HEAD_BYTES`], the Python
/// environment to [`PROBLEM_BYTES`]. `target` is the text of [`super::target::state_text`].
#[allow(clippy::too_many_arguments)]
fn state_line(
    repository: &str,
    branch: &str,
    target: &str,
    head: &str,
    dirty: &str,
    version: &str,
    python: &str,
    os: &str,
    topics: usize,
) -> String {
    format!(
        "state: repository: {}; branch: {}; target: {}; head: {}; dirty paths: {dirty}; \
         codescout: {version}; {}; os: {os}; memory topics: {topics}\n",
        one_line_bytes(repository, NAME_BYTES),
        one_line_bytes(branch, NAME_BYTES),
        one_line_bytes(target, TARGET_BYTES),
        one_line_bytes(head, HEAD_BYTES),
        state_python(python)
    )
}

/// `text` as the root view prints it: at most `cap` bytes. A text over the cap is cut after its
/// last whole line that leaves room for one closing line, which says the view is capped and how to
/// see all of it. The head of the text is kept, the end goes.
fn fit_to_cap(text: String, cap: usize) -> String {
    if text.len() <= cap {
        return text;
    }
    let notice = format!(
        "… the view is capped at {cap} bytes; all of it: {} --json\n",
        box_command()
    );
    let room = cap.saturating_sub(notice.len());
    let mut end = 0;
    for line in text.split_inclusive('\n') {
        if end + line.len() > room {
            break;
        }
        end += line.len();
    }
    format!("{}{notice}", &text[..end])
}

/// The most root scripts the `root scripts:` list names before it says how many more.
const SCRIPTS_SHOWN: usize = 10;
/// The most templates the `templates:` list names before it says how many more.
const TEMPLATES_SHOWN: usize = 10;
/// The most box lines with a warning (a box that cannot be loaded, or with unread files) the view
/// shows before it says how many more.
const WARNINGS_SHOWN: usize = 3;
/// The longest line of the box list, in bytes.
const BOX_LINE_BYTES: usize = 240;
/// How the root view shows the collections of its boxes, most detail first: one line each, then
/// their names on one line per box (all, the first 6, the first 3), then none.
const COLLECTION_FORMS: [Option<usize>; 5] = [None, Some(usize::MAX), Some(6), Some(3), Some(0)];
/// The longest hot line of the root ledger, in bytes.
const HOT_LINE_BYTES: usize = 140;
/// The longest entry kind a hot line shows, in bytes.
const KIND_BYTES: usize = 24;
/// The longest candidate topic the `candidates:` line shows, in bytes.
const TOPIC_BYTES: usize = 40;
/// The longest name of a root script or a template the view lists, in bytes.
const LIST_NAME_BYTES: usize = 30;
/// The longest repository or branch name of the state line, in bytes.
const NAME_BYTES: usize = 60;
/// The longest target of the state line (`<branch> (<source>)`), in bytes.
const TARGET_BYTES: usize = 100;
/// The longest head of the state line, in bytes.
const HEAD_BYTES: usize = 40;
/// The longest path of a `box missing:` line, in bytes.
const MISSING_PATH_BYTES: usize = 120;

/// Open the root box: the head of the index, the root ledger's hot view, one line per box, the
/// box candidates, the verbs, the templates and one line of state. The text view is bounded by
/// [`ROOT_VIEW_CAP`]; `--json` keeps every key it had and adds `runtime_hot`, `candidates` and the
/// `summary` of each collection. `exe` is the `codescout` binary asked for the Python environment
/// (`Err` carries why there is none). The scratch boxes of the checkout's other sessions (under its
/// resident root) are reported and the expired ones removed ([`scratch::report_and_expire`]); the
/// box of `session` is left out.
pub fn open_root(
    root: &Path,
    exe: std::result::Result<&Path, &str>,
    today: NaiveDate,
    json: bool,
    session: &Session,
) -> Result<Outcome> {
    let boxes_dir = resident::scratch_boxes_dir(root).ok();
    let liveness = liveness_from(crate::platform::home_dir());
    let sweep = boxes_dir.as_deref().map(|boxes_dir| ScratchSweep {
        boxes_dir,
        own: session.id.as_deref(),
        liveness: &*liveness,
        now: SystemTime::now(),
    });
    open_root_in(root, exe, today, json, sweep.as_ref())
}

/// Where the root view finds the scratch boxes of the sessions, whose box is the caller's, how it
/// tells a live session, and the moment it judges their age at.
pub(super) struct ScratchSweep<'a> {
    pub boxes_dir: &'a Path,
    pub own: Option<&'a str>,
    pub liveness: &'a dyn Fn(&str) -> Liveness,
    pub now: SystemTime,
}

/// [`open_root`] with the scratch boxes given (`None`: no scratch report). Under `--json`, scratch
/// boxes are reported read-only (never expired or deleted). A `docs/boxes/` that is there and cannot
/// be read is a refusal.
pub(super) fn open_root_in(
    root: &Path,
    exe: std::result::Result<&Path, &str>,
    today: NaiveDate,
    json: bool,
    sweep: Option<&ScratchSweep<'_>>,
) -> Result<Outcome> {
    if let Some(why) = boxes_dir_problem(root) {
        return Ok(hot_view::not_shown(json, &why));
    }
    let facts = gather_root(root, exe, today, !json, sweep);
    let stdout = if json {
        root_json(&facts)
    } else {
        root_text(&facts, root)
    };
    Ok(Outcome { code: 0, stdout })
}

/// What the root view shows, read once. The JSON view and the text view are two renderings of it,
/// so a new line of the view reads its facts here and names them in each rendering.
struct RootFacts {
    index: Option<String>,
    repository: String,
    branch: String,
    /// The target branch as the state line says it ([`super::target::state_text`]).
    target: String,
    head: String,
    dirty: Option<usize>,
    python: String,
    os: String,
    version: &'static str,
    cols: Vec<CollectionLine>,
    stalled: Vec<Stalled>,
    root_verbs: Vec<Verb>,
    topics: usize,
    missing: Vec<String>,
    pend: super::pending::Pending,
    runtime: Runtime,
    /// The `boxes` array of the JSON view ([`box_facts`]).
    boxes: Vec<Value>,
    /// The scratch boxes of the other sessions, after the sweep.
    scratch: Vec<ScratchLine>,
    /// The old folders of the box system that exist ([`super::root::old_folders_present`]).
    old_folders: Vec<&'static str>,
}

impl RootFacts {
    /// The keys of the streams that can end now.
    fn can_end(&self) -> Vec<&str> {
        self.cols
            .iter()
            .filter(|c| c.stream.as_ref().is_some_and(|s| s.can_end))
            .map(|c| c.key.as_str())
            .collect()
    }
}

/// Read every fact of the root view: the index, the state of the repository, the boxes, the root
/// ledger, the batched paths that wait, and the scratch boxes of `sweep`. When `expire_scratch` is
/// `true` (text view), expired and empty scratch boxes are removed; when `false` (`--json`), they
/// are reported read-only.
fn gather_root(
    root: &Path,
    exe: std::result::Result<&Path, &str>,
    today: NaiveDate,
    expire_scratch: bool,
    sweep: Option<&ScratchSweep<'_>>,
) -> RootFacts {
    let index = std::fs::read_to_string(root.join(ROOT_INDEX)).ok();
    let repository = repo_name::read(root)
        .ok()
        .flatten()
        .unwrap_or_else(|| repo_name::suggest(root))
        .to_string();
    let branch = git(root, &["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or("unknown".into());
    let target = super::target::state_text(root);
    let head = git(root, &["rev-parse", "--short", "HEAD"]).unwrap_or("unknown".into());
    let dirty = git(root, &["status", "--porcelain"]).map(|s| s.lines().count());
    let python = match exe {
        Ok(exe) => python_line(exe, root),
        Err(reason) => format!("python environment: unknown ({reason})"),
    };
    let os = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);
    let graph = RepoGraph::new(root);
    let unlisted = unlisted_folders(root);
    let mut cols = collections(&graph, &unlisted, today);
    let runtime = cols
        .iter_mut()
        .find_map(|c| c.root_ledger.take())
        .unwrap_or_else(|| runtime(&graph, today));
    let stalled = stalled_streams(root, today, &cols);
    // The state of a collection that is there and cannot be listed is not left over.
    let mut live = collection_addresses(root);
    live.extend(unlisted.iter().filter_map(Unlisted::address));
    let missing = missing_boxes(root, &live);
    let boxes = box_facts(root, &cols, &unlisted);
    RootFacts {
        index,
        repository,
        branch,
        target,
        head,
        dirty,
        python,
        os,
        version: env!("CARGO_PKG_VERSION"),
        cols,
        stalled,
        root_verbs: verbs(root, Some(&root_ledger_address())),
        topics: memory_topics(root),
        missing,
        pend: super::pending::read(root),
        runtime,
        boxes,
        scratch: sweep.map_or_else(Vec::new, |s| {
            if expire_scratch {
                scratch::report_and_expire(s.boxes_dir, s.own, s.liveness, s.now)
            } else {
                scratch::report_only(s.boxes_dir, s.own, s.liveness, s.now)
            }
        }),
        old_folders: super::root::old_folders_present(root),
    }
}

/// The JSON view: every key the view has, uncapped.
fn root_json(f: &RootFacts) -> String {
    let (runtime_hot, found) = match &f.runtime {
        Runtime::Loaded {
            hot,
            entries,
            candidates,
            ..
        } => (
            json!({
                "hot": hot,
                "entries": entries.iter().map(|e| json!({
                    "key": e.key,
                    "kind": e.kind,
                    "status": e.status,
                    "title": e.title,
                })).collect::<Vec<_>>(),
            }),
            candidates
                .iter()
                .map(|c| json!({"topic": c.topic, "open": c.open, "entries": c.entries}))
                .collect::<Vec<_>>(),
        ),
        Runtime::Missing => (Value::Null, Vec::new()),
        Runtime::Broken(why) => (json!({"problem": why}), Vec::new()),
    };
    let mut value = json!({
        "schema_version": super::READ_SCHEMA_VERSION,
        "shown": true,
        "index": f.index,
        "repository": f.repository,
        "branch": f.branch,
        "head": f.head,
        "dirty_paths": f.dirty,
        "version": f.version,
        "python_environment": f.python.strip_prefix("python environment: ").unwrap_or(&f.python),
        "os": f.os,
        "collections": f.cols.iter().map(|c| json!({
            "key": c.key,
            "box": c.address.box_key.as_str(),
            "address": c.address.to_string(),
            "lifecycle": c.lifecycle,
            "hot": c.hot,
            "problem": c.problem,
            "unread": c.unread,
            "unparsed": c.unparsed,
            "summary": c.summary,
            "dir": c.dir,
            "hot_cap": c.hot_cap,
        })).collect::<Vec<_>>(),
        "can_end": f.can_end(),
        "stalled": f.stalled.iter().map(|s| json!({"key": s.key, "open": s.open, "days": s.days})).collect::<Vec<_>>(),
        "root_verbs": f.root_verbs.iter().map(verb_json).collect::<Vec<_>>(),
        "memory_topics": f.topics,
        "missing_boxes": f.missing,
        "runtime_hot": runtime_hot,
        "candidates": found,
        "boxes": f.boxes,
        "scratch": f.scratch.iter().map(scratch_json).collect::<Vec<_>>(),
        "old_folders": f.old_folders,
    });
    f.pend.root_json(&mut value);
    format!("{value}\n")
}

/// One scratch box of the JSON view: `action` is `listed` (with `expires`), `removed_terminal`,
/// `removed_plans_only`, `expired` (with `dropped`), or `kept_cannot_log`, `kept_unreadable`, `kept_cannot_remove` (with
/// `why`).
fn scratch_json(line: &ScratchLine) -> Value {
    let mut v = json!({"session": line.session, "open": line.open});
    let (action, extra) = match &line.action {
        ScratchAction::Listed { expires } => {
            ("listed", Some(("expires", json!(expires.to_string()))))
        }
        ScratchAction::RemovedTerminal => ("removed_terminal", None),
        ScratchAction::RemovedPlansOnly => ("removed_plans_only", None),
        ScratchAction::Expired { dropped } => ("expired", Some(("dropped", json!(dropped)))),
        ScratchAction::KeptCannotLog { why } => ("kept_cannot_log", Some(("why", json!(why)))),
        ScratchAction::KeptUnreadable { why } => ("kept_unreadable", Some(("why", json!(why)))),
        ScratchAction::KeptCannotRemove { why } => {
            ("kept_cannot_remove", Some(("why", json!(why))))
        }
    };
    v["action"] = json!(action);
    if let Some((key, value)) = extra {
        v[key] = value;
    }
    v
}

/// The part of the text view before the box lines: the head of the index and the root ledger. What is
/// missing is named with the write that makes it: the view itself makes nothing.
fn root_head(f: &RootFacts, root: &Path) -> String {
    let mut head_text = String::new();
    match &f.index {
        Some(body) => {
            let first = first_paragraph(body, INDEX_HEAD_BYTES);
            if !first.is_empty() {
                head_text.push_str(&first);
                head_text.push('\n');
            }
            let sections = index_sections(body, INDEX_TOC_BYTES);
            if sections.is_empty() {
                let _ = writeln!(head_text, "(the rest: {ROOT_INDEX})");
            } else {
                let _ = writeln!(head_text, "(the rest: {ROOT_INDEX}; sections: {sections})");
            }
        }
        None => {
            // With no root ledger, its line below names the write that makes both. A write in a linked
            // worktree makes no index.
            let named_below = matches!(f.runtime, Runtime::Missing);
            let made_by = if named_below || crate::util::path_security::is_linked_worktree(root) {
                ".".to_string()
            } else {
                naming_project("; the next codescout box add or codescout box new makes it.")
            };
            let _ = writeln!(head_text, "The root index {ROOT_INDEX} is missing{made_by}");
        }
    }
    match &f.runtime {
        Runtime::Loaded {
            lifecycle,
            hot,
            entries,
            ..
        } => {
            let shown = entries.len().min(ROOT_HOT_LINES);
            let _ = writeln!(
                head_text,
                "{ROOT_LEDGER_NAME} ({lifecycle}): {shown} of {hot} hot"
            );
            for e in entries.iter().take(ROOT_HOT_LINES) {
                let line = format!(
                    "  - [{}] {}",
                    one_line_bytes(&e.kind, KIND_BYTES),
                    one_line_bytes(&e.title, HOT_TITLE_BYTES)
                );
                let _ = writeln!(head_text, "{}", clip_bytes(&line, HOT_LINE_BYTES));
            }
        }
        Runtime::Missing => {
            let _ = writeln!(
                head_text,
                "{ROOT_LEDGER_NAME}: none; {}",
                naming_project(&super::skeleton::first_write(root))
            );
        }
        Runtime::Broken(why) => {
            let _ = writeln!(
                head_text,
                "{ROOT_LEDGER_NAME} (cannot be loaded): {}",
                one_line_bytes(why, PROBLEM_BYTES)
            );
        }
    }
    head_text
}

/// The `box missing:` lines: the folders without a box, at most [`MISSING_SHOWN`] of them.
fn missing_lines(missing: &[String]) -> String {
    let mut warnings = String::new();
    for m in missing.iter().take(MISSING_SHOWN) {
        let _ = writeln!(
            warnings,
            "box missing: {} (no collection with that key has a readme)",
            one_line_bytes(m, MISSING_PATH_BYTES)
        );
    }
    if let Some(more) = missing.len().checked_sub(MISSING_SHOWN).filter(|n| *n > 0) {
        let _ = writeln!(warnings, "box missing: and {more} more folders");
    }
    warnings
}

/// The part of the text view after the box lines: the candidates, the verbs, the templates and the
/// state.
fn root_tail(f: &RootFacts, root: &Path) -> String {
    let mut tail = candidates_line(&f.runtime).unwrap_or_default();
    let core: Vec<&str> = CORE.iter().map(|v| v.name).collect();
    let scripts: Vec<&str> = f.root_verbs.iter().map(|v| v.name.as_str()).collect();
    let _ = writeln!(
        tail,
        "verbs: {} | root scripts: {}",
        core.join(" "),
        if scripts.is_empty() {
            "none".to_string()
        } else {
            names_with_more(&scripts, SCRIPTS_SHOWN)
        }
    );
    let templates = super::templates::load(root);
    let names: Vec<&str> = templates
        .templates
        .iter()
        .map(|t| t.name.as_str())
        .collect();
    let _ = write!(
        tail,
        "templates: {}",
        names_with_more(&names, TEMPLATES_SHOWN)
    );
    if !templates.broken.is_empty() {
        let _ = write!(
            tail,
            " ({} broken: {} new)",
            templates.broken.len(),
            box_command()
        );
    }
    tail.push('\n');
    if !f.old_folders.is_empty() {
        let _ = writeln!(
            tail,
            "old folders: {}; {} check names the move",
            f.old_folders.join(", "),
            box_command()
        );
    }
    let dirty = f.dirty.map_or("unknown".to_string(), |n| n.to_string());
    tail.push_str(&state_line(
        &f.repository,
        &f.branch,
        &f.target,
        &f.head,
        &dirty,
        f.version,
        &f.python,
        &f.os,
        f.topics,
    ));
    tail
}

/// The text view, bounded by [`ROOT_VIEW_CAP`].
fn root_text(f: &RootFacts, root: &Path) -> String {
    let head_text = root_head(f, root);
    // The box lines, then the folders without a box.
    let lines = box_list(root, &f.cols);
    let warnings = missing_lines(&f.missing);
    let tail = root_tail(f, root);
    let droppable = lines.iter().filter(|item| !item.warning).count();
    let grouped = lines.iter().any(|item| !item.collections.is_empty());
    // The batched paths that wait: the bounded lines, or, when they do not fit, one line.
    // The streams that can end or stall come first in that part; they give way the same way.
    let can_end = f.can_end();
    // The scratch lines stand in both pending variants, before the pending lines, so no box line
    // outranks them: every removed or kept box has its line (a removal is not undone), and the
    // listed boxes are bounded by `scratch_text`. Only the final cut to the cap, when even the bare
    // view passes it, can shorten them.
    let scratch_lines = scratch::scratch_text(&f.scratch);
    let pending_full = format!(
        "{}{}{}",
        streams_text(&can_end, &f.stalled),
        scratch_lines,
        f.pend.root_text()
    );
    let pending_one = format!(
        "{}{}{}",
        streams_summary(&can_end, &f.stalled),
        scratch_lines,
        f.pend.root_summary()
    );
    // The text with the first `kept` droppable box lines, the collections in `form`; a warning is
    // always kept.
    let render = |form: Option<usize>, kept: usize, pending: &str| -> String {
        let mut t = head_text.clone();
        if lines.is_empty() {
            let _ = writeln!(
                t,
                "boxes: none (no collection besides {ROOT_LEDGER_NAME} has a readme)"
            );
        } else {
            t.push_str("boxes:\n");
        }
        let mut seen = 0;
        let mut warned = 0;
        for item in &lines {
            if item.warning {
                if warned < WARNINGS_SHOWN {
                    t.push_str(&item.text(form));
                }
                warned += 1;
            } else if seen < kept {
                seen += 1;
                t.push_str(&item.text(form));
            }
        }
        if let Some(more) = warned.checked_sub(WARNINGS_SHOWN).filter(|n| *n > 0) {
            let _ = writeln!(
                t,
                "… {more} more boxes with a warning ({} --json)",
                box_command()
            );
        }
        if kept < droppable {
            let _ = writeln!(
                t,
                "… {} more boxes ({} --json)",
                droppable - kept,
                box_command()
            );
        }
        if form.is_some() && grouped {
            let _ = writeln!(t, "all collections of a box: {} <box>", box_command());
        }
        t.push_str(&warnings);
        t.push_str(&tail);
        t.push_str(pending);
        t
    };
    // Every box first: the collections give way, then the pending lines shrink to their one-line
    // summary. Box lines drop only when not even one line per box fits beside that. The text is
    // cut to the cap at the end when even the bare view passes it.
    let every_box = [pending_full.as_str(), pending_one.as_str()]
        .into_iter()
        .flat_map(|pending| COLLECTION_FORMS.map(|form| (form, droppable, pending)));
    let fewer_boxes = (0..droppable)
        .rev()
        .map(|kept| (Some(0), kept, pending_one.as_str()));
    let text = every_box
        .chain(fewer_boxes)
        .map(|(form, kept, pending)| render(form, kept, pending))
        .find(|t| t.len() <= ROOT_VIEW_CAP)
        .unwrap_or_else(|| render(Some(0), 0, &pending_one));
    fit_to_cap(text, ROOT_VIEW_CAP)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::lifecycle::layout::BOXES_DIR;

    // mutation: map the plan-only removal to `removed_terminal`, or give it an `extra` field.
    #[test]
    fn the_json_of_a_plan_only_removal_is_removed_plans_only() {
        let line = ScratchLine {
            session: "s-1".into(),
            open: 0,
            action: ScratchAction::RemovedPlansOnly,
        };
        assert_eq!(
            scratch_json(&line),
            json!({"session": "s-1", "open": 0, "action": "removed_plans_only"})
        );
    }

    // mutation: compare a box folder with the collection names, or skip the second level, so
    // `state/live/stray` (a box that is live, a collection that is not) is not reported.
    #[test]
    fn a_bytecode_folder_is_not_a_missing_box_and_a_real_one_is() {
        let d = tempfile::tempdir().unwrap();
        for p in [
            ".codescout/box/state/__pycache__",
            ".codescout/box/state/nobox",
            ".codescout/box/state/live/__pycache__",
            ".codescout/box/state/live/stray",
            ".codescout/box/state/live/live",
        ] {
            std::fs::create_dir_all(d.path().join(p)).unwrap();
        }
        let live = [Address {
            box_key: crate::librarian::identity::key::Key::parse("live").unwrap(),
            collection: crate::librarian::lifecycle::address::CollectionPath::single(
                crate::librarian::identity::key::Key::parse("live").unwrap(),
            ),
        }];
        assert_eq!(
            missing_boxes(d.path(), &live),
            [
                ".codescout/box/state/live/stray".to_string(),
                ".codescout/box/state/nobox".to_string()
            ]
        );
    }
    // mutation: drop the BATCH_DIR filter from `missing_boxes`; every root view of a checkout with
    // batched records then says `box missing: .codescout/box/state/batched`.
    #[test]
    fn the_folder_of_the_batched_records_is_not_a_missing_box() {
        let d = tempfile::tempdir().unwrap();
        for p in [super::super::batch::BATCH_DIR, ".codescout/box/state/lost"] {
            std::fs::create_dir_all(d.path().join(p)).unwrap();
        }
        assert_eq!(
            missing_boxes(d.path(), &[]),
            [".codescout/box/state/lost".to_string()]
        );
    }

    // mutation: walk the old verb folder in `missing_boxes`, or list the `.box` folder of a box's own
    // verb state; every root view of a checkout whose box verbs ran then says `box missing`.
    #[test]
    fn the_old_verb_folder_and_the_state_of_box_verbs_are_no_missing_box() {
        let d = tempfile::tempdir().unwrap();
        for p in [
            ".codescout/box/scripts/other",
            ".codescout/box/state/live/.box",
            ".codescout/box/state/live/live",
            ".codescout/box/state/.box",
        ] {
            std::fs::create_dir_all(d.path().join(p)).unwrap();
        }
        std::fs::write(d.path().join(".codescout/box/scripts/other/x.py"), "").unwrap();
        let live = [Address {
            box_key: crate::librarian::identity::key::Key::parse("live").unwrap(),
            collection: crate::librarian::lifecycle::address::CollectionPath::single(
                crate::librarian::identity::key::Key::parse("live").unwrap(),
            ),
        }];
        assert!(missing_boxes(d.path(), &live).is_empty());
    }

    #[test]
    fn pycache_is_skipped_in_every_listed_folder() {
        let d = tempfile::tempdir().unwrap();
        let bases = [
            STATE_DIR.to_string(),
            BOXES_DIR.to_string(),
            // A box folder below `docs/boxes/`: `real` is listed in the base above it too.
            format!("{BOXES_DIR}/real"),
        ];
        for base in &bases {
            for name in ["__pycache__", "real"] {
                std::fs::create_dir_all(d.path().join(base).join(name)).unwrap();
            }
        }
        for base in &bases {
            assert_eq!(folders(d.path(), base), ["real".to_string()], "{base}");
        }
    }

    /// The collections of the root listing of a checkout holding `files`, as JSON.
    fn listed(files: &[(&str, &str)]) -> Vec<Value> {
        let d = tempfile::tempdir().unwrap();
        for (rel, text) in files {
            let path = d.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let today = NaiveDate::from_ymd_opt(2026, 11, 18).unwrap();
        let out = open_root_in(d.path(), Err("none"), today, true, None).unwrap();
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        v["collections"].as_array().unwrap().clone()
    }

    const STREAM_README: &str = "---\ntitle: S\nlifetime: stream\nentry_kinds: [f]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nexit_when: it ships\n---\n";

    #[test]
    fn a_stream_collection_is_listed_with_its_lifecycle_and_hot_count() {
        let c = listed(&[("docs/boxes/s/s/readme.md", STREAM_README)]);
        assert_eq!(c.len(), 1, "{c:?}");
        assert_eq!(c[0]["key"], "s");
        assert_eq!(c[0]["lifecycle"], "stream");
        assert_eq!(c[0]["hot"], 0);
        assert!(c[0]["problem"].is_null(), "{c:?}");
    }

    #[test]
    fn a_broken_collection_is_listed_as_unknown_with_its_problem() {
        let c = listed(&[("docs/boxes/b/b/readme.md", "---\ntitle: [unclosed\n---\n")]);
        assert_eq!(c.len(), 1, "{c:?}");
        assert_eq!(c[0]["key"], "b");
        assert_eq!(c[0]["lifecycle"], "unknown");
        assert!(c[0]["hot"].is_null(), "{c:?}");
        let problem = c[0]["problem"].as_str().unwrap();
        assert!(problem.contains("readme.md"), "{problem}");
    }

    #[test]
    fn root_json_items_carry_dir_and_hot_cap() {
        let capped = "---\ntitle: A\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nhot_cap: 5\n---\n";
        let c = listed(&[
            ("docs/boxes/a/a/readme.md", capped),
            ("docs/boxes/b/b/readme.md", STREAM_README),
            (
                "docs/boxes/bad/bad/readme.md",
                "---\ntitle: [unclosed\n---\n",
            ),
        ]);
        let by_key = |k: &str| {
            c.iter()
                .find(|i| i["key"] == k)
                .unwrap_or_else(|| panic!("{c:?}"))
        };
        assert!(by_key("a")["problem"].is_null(), "{c:?}");
        assert_eq!(by_key("a")["dir"], "docs/boxes/a/a", "{c:?}");
        assert_eq!(by_key("a")["hot_cap"], 5, "{c:?}");
        assert_eq!(by_key("b")["dir"], "docs/boxes/b/b", "{c:?}");
        assert!(by_key("b")["hot_cap"].is_null(), "{c:?}");
        // A collection that cannot be loaded names the folder that failed and has no cap.
        assert!(by_key("bad")["problem"].is_string(), "{c:?}");
        assert_eq!(by_key("bad")["dir"], "docs/boxes/bad/bad", "{c:?}");
        assert!(by_key("bad")["hot_cap"].is_null(), "{c:?}");
    }

    /// Each collection is loaded by its address, so a bare name two boxes hold is no problem of
    /// the listing: each is listed under its address, with its own folder.
    #[test]
    fn a_bare_name_two_boxes_hold_is_listed_under_each_address() {
        let c = listed(&[
            ("docs/boxes/q/inbox/readme.md", STREAM_README),
            ("docs/boxes/r/inbox/readme.md", STREAM_README),
        ]);
        assert_eq!(c.len(), 2, "{c:?}");
        for (item, b) in c.iter().zip(["q", "r"]) {
            assert_eq!(item["key"], format!("{b}/inbox"), "{c:?}");
            assert_eq!(item["address"], format!("{b}/inbox"), "{c:?}");
            assert_eq!(item["box"], b, "{c:?}");
            assert_eq!(item["dir"], format!("docs/boxes/{b}/inbox"), "{c:?}");
            assert!(item["problem"].is_null(), "{c:?}");
        }
    }

    /// An open entry of kind `f` of `STREAM_README`'s collections.
    const OPEN_ENTRY: &str =
        "---\nentry_kind: f\ntitle: t\nstatus: open\nstatus_since: 2026-11-17\ncreated: 2026-11-17\n---\n";

    #[test]
    fn a_stream_collection_with_an_entry_counts_it_as_hot() {
        let c = listed(&[
            ("docs/boxes/s/s/readme.md", STREAM_README),
            ("docs/boxes/s/s/2026-11-17-first.md", OPEN_ENTRY),
        ]);
        assert_eq!(c.len(), 1, "{c:?}");
        assert_eq!(c[0]["key"], "s");
        assert_eq!(c[0]["lifecycle"], "stream");
        assert_eq!(c[0]["hot"], 1, "{c:?}");
        assert!(c[0]["problem"].is_null(), "{c:?}");
    }

    #[test]
    fn a_broken_collection_with_an_entry_is_still_listed_as_unknown_with_its_problem() {
        let c = listed(&[
            ("docs/boxes/b/b/readme.md", "---\ntitle: [unclosed\n---\n"),
            ("docs/boxes/b/b/2026-11-17-first.md", OPEN_ENTRY),
        ]);
        assert_eq!(c.len(), 1, "{c:?}");
        assert_eq!(c[0]["key"], "b");
        assert_eq!(c[0]["lifecycle"], "unknown");
        assert!(c[0]["hot"].is_null(), "{c:?}");
        let problem = c[0]["problem"].as_str().unwrap();
        assert!(problem.contains("readme.md"), "{problem}");
    }

    /// A checkout holding `files` (bytes, so a file can be non-UTF-8) and an empty `.git` folder.
    fn checkout(files: &[(&str, &[u8])]) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join(".git")).unwrap();
        for (rel, bytes) in files {
            let path = d.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
        d
    }

    fn open_s(d: &tempfile::TempDir, json: bool) -> Outcome {
        let today = NaiveDate::from_ymd_opt(2026, 11, 18).unwrap();
        open_box(d.path(), "s", today, json, &Session::none(), false).unwrap()
    }

    fn in_session(hints: &tempfile::TempDir) -> Session {
        Session::new(Some("sess".to_string()), Some(hints.path().to_path_buf()))
    }

    /// `codescout box <key>` in `session`, `full` as `--full` asks.
    fn open_in(
        d: &tempfile::TempDir,
        key: &str,
        json: bool,
        session: &Session,
        full: bool,
    ) -> String {
        let today = NaiveDate::from_ymd_opt(2026, 11, 18).unwrap();
        open_box(d.path(), key, today, json, session, full)
            .unwrap()
            .stdout
    }

    #[test]
    fn the_fields_line_marks_required_lists_and_enum_values() {
        let readme = "---\ntitle: S\nlifetime: ledger\nentry_kinds: [bug]\nfields:\n  severity:\n    type: enum\n    values: [high, low]\n    required: true\n  related:\n    type: list\n  note:\n    type: scalar\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\n";
        let d = checkout(&[("docs/boxes/s/s/readme.md", readme.as_bytes())]);
        let text = open_s(&d, false).stdout;
        assert!(
            text.contains("fields: note, related[], severity* (high|low)\n"),
            "{text}"
        );
        let v: Value = serde_json::from_str(&open_s(&d, true).stdout).unwrap();
        assert_eq!(
            v["schema"]["fields"],
            json!(["note", "related", "severity"])
        );
        assert_eq!(
            v["schema"]["field_values"],
            json!({"severity": ["high", "low"]})
        );
        assert_eq!(v["schema"]["required_fields"], json!(["severity"]));
    }

    #[test]
    fn schema_field_values_preserves_enum_order_and_is_empty_without_enums() {
        let with_enums = "---\ntitle: S\nlifetime: ledger\nentry_kinds: [item]\nfields:\n  group:\n    type: enum\n    values: [zeta, alpha, middle]\n  reader:\n    type: scalar\n  tags_list:\n    type: list\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\n";
        let d = checkout(&[("docs/boxes/s/s/readme.md", with_enums.as_bytes())]);
        let v: Value = serde_json::from_str(&open_s(&d, true).stdout).unwrap();
        assert_eq!(
            v["schema"]["fields"],
            json!(["group", "reader", "tags_list"])
        );
        assert_eq!(
            v["schema"]["field_values"],
            json!({"group": ["zeta", "alpha", "middle"]})
        );

        let no_enums = "---\ntitle: S\nlifetime: ledger\nentry_kinds: [item]\nfields:\n  reader:\n    type: scalar\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\n";
        let d2 = checkout(&[("docs/boxes/s/s/readme.md", no_enums.as_bytes())]);
        let v2: Value = serde_json::from_str(&open_s(&d2, true).stdout).unwrap();
        assert_eq!(v2["schema"]["field_values"], json!({}));
    }

    const BAD: &[u8] = &[0xff, 0xfe, b'\n'];

    const MEMORY_README: &str = "---\ntitle: S\nlifetime: stream\nentry_kinds: [note, memory]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nexit_when: it ships\n---\nThe readme body.\n";

    /// An entry of `kind` titled `title`, in `status`, filed on `day`.
    fn kinded(kind: &str, title: &str, status: &str) -> String {
        format!(
            "---\nentry_kind: {kind}\ntitle: {title}\nstatus: {status}\nstatus_since: 2026-11-17\ncreated: 2026-11-17\n---\nBody.\n"
        )
    }

    fn memory_box(memories: usize) -> tempfile::TempDir {
        let mut files: Vec<(String, Vec<u8>)> = vec![(
            "docs/boxes/s/s/readme.md".to_string(),
            MEMORY_README.as_bytes().to_vec(),
        )];
        for n in 0..memories {
            files.push((
                format!("docs/boxes/s/s/2026-11-17-m{n:02}.md"),
                kinded("memory", &format!("Memory {n:02}"), "open").into_bytes(),
            ));
        }
        let refs: Vec<(&str, &[u8])> = files
            .iter()
            .map(|(p, b)| (p.as_str(), b.as_slice()))
            .collect();
        checkout(&refs)
    }

    #[test]
    fn the_open_view_lists_the_memories_by_title_after_the_hot_view() {
        let d = checkout(&[
            ("docs/boxes/s/s/readme.md", MEMORY_README.as_bytes()),
            (
                "docs/boxes/s/s/2026-11-17-a.md",
                kinded("memory", "Cache policy", "open").as_bytes(),
            ),
            (
                "docs/boxes/s/s/2026-11-17-b.md",
                kinded("memory", "Retry budget", "open").as_bytes(),
            ),
            (
                "docs/boxes/s/s/2026-11-17-c.md",
                kinded("memory", "Closed one", "done").as_bytes(),
            ),
            (
                "docs/boxes/s/s/2026-11-17-d.md",
                kinded("note", "A plain note", "open").as_bytes(),
            ),
        ]);
        let text = open_s(&d, false).stdout;
        let at = |needle: &str| {
            text.find(needle)
                .unwrap_or_else(|| panic!("{needle}: {text}"))
        };
        assert!(
            text.contains("memories (2):\n  - Cache policy\n  - Retry budget\n"),
            "{text}"
        );
        assert!(
            at("memories (2):") > at("hot"),
            "after the hot view: {text}"
        );
        assert!(
            at("memories (2):") < at("The readme body."),
            "before the readme: {text}"
        );
        assert!(!text.contains("Closed one"), "{text}");
        assert!(!text.contains("  - A plain note"), "{text}");
    }

    /// The memory box whose readme body is `bytes` bytes: `x` and a closing newline.
    fn readme_box(bytes: usize) -> tempfile::TempDir {
        let readme = MEMORY_README.replace(
            "The readme body.\n",
            &format!("{}\n", "x".repeat(bytes - 1)),
        );
        checkout(&[("docs/boxes/s/s/readme.md", readme.as_bytes())])
    }

    #[test]
    fn the_open_view_prints_the_budget_line_directly_above_the_readme_from_2700_bytes() {
        let text = open_s(&readme_box(2700), false).stdout;
        let line = crate::cli::boxes::readme::budget_line(2700).unwrap();
        assert!(
            text.contains(&format!("{line}\n{}", "x".repeat(40))),
            "{text}"
        );
    }

    #[test]
    fn the_open_view_prints_no_budget_line_at_2699_bytes() {
        let text = open_s(&readme_box(2699), false).stdout;
        assert!(!text.contains("readme: "), "{text}");
        assert!(text.contains(&"x".repeat(40)), "{text}");
    }

    #[test]
    fn a_box_opens_with_the_sections_of_its_template() {
        let readme = MEMORY_README
            .replace("lifetime: stream\n", "lifetime: stream\ntemplate: issues\n")
            .replace("The readme body.\n", "# S\nThe readme body.\n");
        let d = checkout(&[("docs/boxes/s/s/readme.md", readme.as_bytes())]);
        let text = open_s(&d, false).stdout;
        assert!(text.contains("The readme body."), "{text}");
        assert!(text.contains("## Statuses"), "{text}");
        assert!(!text.contains("## Entry template"), "{text}");
    }

    #[test]
    fn a_repeat_open_prints_the_header_the_hot_view_and_the_repeat_line_and_not_the_readme() {
        let d = readme_box(100);
        let h = tempfile::tempdir().unwrap();
        let s = in_session(&h);
        let first = open_in(&d, "s", false, &s, false);
        assert!(first.contains(&"x".repeat(40)), "{first}");
        let second = open_in(&d, "s", false, &s, false);
        assert!(!second.contains(&"x".repeat(40)), "{second}");
        assert!(
            second.contains("readme printed earlier in this session (99 bytes, unchanged); if you have not read it, run codescout box s --full."),
            "{second}"
        );
        assert!(
            second.starts_with("s (stream): S\n"),
            "the header stays: {second}"
        );
        assert!(second.contains("hot view:"), "the hot view stays: {second}");
    }

    #[test]
    fn full_prints_the_readme_and_records_it() {
        let d = readme_box(100);
        let h = tempfile::tempdir().unwrap();
        let s = in_session(&h);
        let full = open_in(&d, "s", false, &s, true);
        assert!(full.contains(&"x".repeat(40)), "{full}");
        let next = open_in(&d, "s", false, &s, false);
        assert!(!next.contains(&"x".repeat(40)), "{next}");
        let again = open_in(&d, "s", false, &s, true);
        assert!(again.contains(&"x".repeat(40)), "{again}");
    }

    #[test]
    fn json_prints_the_readme_on_every_call() {
        let d = readme_box(100);
        let h = tempfile::tempdir().unwrap();
        let s = in_session(&h);
        for _ in 0..2 {
            let v: Value = serde_json::from_str(&open_in(&d, "s", true, &s, false)).unwrap();
            assert!(
                v["readme"].as_str().unwrap().contains(&"x".repeat(40)),
                "{v}"
            );
        }
    }

    #[test]
    fn a_changed_readme_prints_again_in_the_same_session() {
        let d = readme_box(100);
        let h = tempfile::tempdir().unwrap();
        let s = in_session(&h);
        open_in(&d, "s", false, &s, false);
        std::fs::write(
            d.path().join("docs/boxes/s/s/readme.md"),
            MEMORY_README.replace("The readme body.\n", "The new body of the readme.\n"),
        )
        .unwrap();
        let after = open_in(&d, "s", false, &s, false);
        assert!(after.contains("The new body of the readme."), "{after}");
    }

    #[test]
    fn a_whole_box_open_prints_its_readme_once() {
        let d = checkout(&[
            (
                "docs/boxes/b/readme.md",
                b"---\nkind: box\ntitle: B\n---\nThe box readme.\n",
            ),
            ("docs/boxes/b/x/readme.md", MEMORY_README.as_bytes()),
            ("docs/boxes/b/y/readme.md", MEMORY_README.as_bytes()),
        ]);
        let h = tempfile::tempdir().unwrap();
        let s = in_session(&h);
        let first = open_in(&d, "b", false, &s, false);
        assert!(first.contains("The box readme."), "{first}");
        let second = open_in(&d, "b", false, &s, false);
        assert!(!second.contains("The box readme."), "{second}");
        assert!(second.contains("codescout box b --full."), "{second}");
    }

    // mutation: report a group's missing readme, name its collections by the path below the box, or
    // list the box verbs of a group.
    #[test]
    fn a_group_opens_as_a_box_of_its_collections_and_says_no_readme_is_missing() {
        let d = checkout(&[
            (
                "docs/boxes/h/readme.md",
                b"---\nkind: box\ntitle: H\n---\nThe box readme.\n",
            ),
            ("docs/boxes/h/evals/cm/readme.md", MEMORY_README.as_bytes()),
            ("docs/boxes/h/evals/cl/readme.md", MEMORY_README.as_bytes()),
            ("docs/boxes/h/other/readme.md", MEMORY_README.as_bytes()),
        ]);
        let h = tempfile::tempdir().unwrap();
        let s = in_session(&h);
        let group = open_in(&d, "h/evals", false, &s, false);
        assert!(
            group.starts_with("h/evals (group)\ncollections:\n"),
            "{group}"
        );
        assert!(!group.contains("readme:"), "{group}");
        assert!(
            group.contains("\n  cl (stream)") && group.contains("\n  cm (stream)"),
            "{group}"
        );
        assert!(!group.contains("other"), "{group}");
        assert!(
            group.contains("open one: codescout box h/evals/<collection>"),
            "{group}"
        );
        // The box lists every collection below it, named by the path below the box.
        let whole = open_in(&d, "h", false, &s, false);
        assert!(
            whole.contains("\n  evals/cm (stream)") && whole.contains("\n  other (stream)"),
            "{whole}"
        );
    }

    #[test]
    fn the_memory_list_is_cut_at_20_with_the_find_line() {
        let text = open_s(&memory_box(23), false).stdout;
        assert!(text.contains("memories (23):"), "{text}");
        assert_eq!(text.matches("\n  - Memory ").count(), 20, "{text}");
        assert!(
            text.contains("\n  … 3 more: codescout box s find \"<words>\"\n"),
            "{text}"
        );
    }

    #[test]
    fn a_box_with_no_memory_prints_no_memory_line() {
        let d = checkout(&[
            ("docs/boxes/s/s/readme.md", MEMORY_README.as_bytes()),
            (
                "docs/boxes/s/s/2026-11-17-d.md",
                kinded("note", "A plain note", "open").as_bytes(),
            ),
        ]);
        let text = open_s(&d, false).stdout;
        assert!(!text.contains("memories ("), "{text}");
        let v: Value = serde_json::from_str(&open_s(&d, true).stdout).unwrap();
        assert!(v.get("memories").is_none(), "{v}");
    }

    #[test]
    fn the_json_open_view_has_the_memories() {
        let v: Value = serde_json::from_str(&open_s(&memory_box(23), true).stdout).unwrap();
        let memories = v["memories"].as_array().unwrap();
        assert_eq!(memories.len(), 23, "uncut");
        assert_eq!(
            memories[0],
            json!({"key": "2026-11-17-m00", "title": "Memory 00"})
        );
    }

    #[test]
    fn the_open_view_of_a_box_with_a_file_that_is_not_utf8_says_so_in_one_line() {
        let d = checkout(&[
            ("docs/boxes/s/s/readme.md", STREAM_README.as_bytes()),
            ("docs/boxes/s/s/2026-11-17-first.md", OPEN_ENTRY.as_bytes()),
            ("docs/boxes/s/s/bad.md", BAD),
        ]);
        let out = open_s(&d, false);
        assert_eq!(out.code, 0, "{out:?}");
        let lines: Vec<&str> = out.stdout.lines().collect();
        let at = lines
            .iter()
            .position(|l| l.starts_with("statuses: "))
            .unwrap_or_else(|| panic!("{out:?}"));
        assert_eq!(
            lines[at + 1],
            "1 file not read: docs/boxes/s/s/bad.md",
            "{out:?}"
        );
        assert!(
            out.stdout.contains("[[2026-11-17-first]]"),
            "the rest is shown: {out:?}"
        );
        assert_eq!(
            out.stdout.matches("not read").count(),
            1,
            "said once, not again by the hot view: {out:?}"
        );
    }

    #[test]
    fn the_open_view_names_every_unread_file_in_the_plural_line() {
        let d = checkout(&[
            ("docs/boxes/s/s/readme.md", STREAM_README.as_bytes()),
            ("docs/boxes/s/s/a.md", BAD),
            ("docs/boxes/s/s/b.md", BAD),
        ]);
        let out = open_s(&d, false);
        assert!(
            out.stdout
                .contains("\n2 files not read: docs/boxes/s/s/a.md, docs/boxes/s/s/b.md\n"),
            "{out:?}"
        );
    }

    #[test]
    fn the_open_view_json_lists_the_unread_files_and_a_clean_box_lists_none() {
        let d = checkout(&[
            ("docs/boxes/s/s/readme.md", STREAM_README.as_bytes()),
            ("docs/boxes/s/s/bad.md", BAD),
        ]);
        let v: Value = serde_json::from_str(&open_s(&d, true).stdout).unwrap();
        let unread = v["unread"].as_array().unwrap();
        assert_eq!(unread.len(), 1, "{v}");
        assert_eq!(unread[0]["path"], "docs/boxes/s/s/bad.md");
        assert!(
            unread[0]["reason"].as_str().is_some_and(|r| !r.is_empty()),
            "{v}"
        );
        let clean = checkout(&[("docs/boxes/s/s/readme.md", STREAM_README.as_bytes())]);
        let v: Value = serde_json::from_str(&open_s(&clean, true).stdout).unwrap();
        assert_eq!(v["unread"], json!([]), "{v}");
        let text = open_s(&clean, false).stdout;
        assert!(!text.contains("not read"), "{text}");
    }

    #[test]
    fn the_open_view_names_the_template_and_its_version() {
        let readme = |extra: &str| {
            let text = STREAM_README.replacen(
                "exit_when: it ships\n",
                &format!("exit_when: it ships\n{extra}"),
                1,
            );
            checkout(&[("docs/boxes/s/s/readme.md", text.as_bytes())])
        };
        let line_two = |d: &tempfile::TempDir| {
            let out = open_s(d, false);
            assert_eq!(out.code, 0, "{out:?}");
            let lines: Vec<String> = out.stdout.lines().map(String::from).collect();
            assert!(lines[0].starts_with("s ("), "{out:?}");
            assert_eq!(lines[1], "in box s (key s-s)", "{out:?}");
            lines[2].clone()
        };
        let both = readme("template: worklog\ntemplate_version: 3\n");
        assert_eq!(line_two(&both), "template: worklog, version 3");
        let v: Value = serde_json::from_str(&open_s(&both, true).stdout).unwrap();
        assert_eq!(v["schema"]["template"], "worklog", "{v}");
        assert_eq!(v["schema"]["template_version"], 3, "{v}");

        let name_only = readme("template: worklog\n");
        assert_eq!(line_two(&name_only), "template: worklog");
        let v: Value = serde_json::from_str(&open_s(&name_only, true).stdout).unwrap();
        assert_eq!(v["schema"]["template"], "worklog", "{v}");
        assert!(v["schema"].get("template_version").is_none(), "{v}");

        let none = readme("");
        assert!(
            !open_s(&none, false).stdout.contains("template"),
            "no template, no line"
        );
        let v: Value = serde_json::from_str(&open_s(&none, true).stdout).unwrap();
        assert!(v["schema"].get("template").is_none(), "{v}");
    }

    #[test]
    fn the_root_lists_a_box_with_a_file_that_is_not_utf8_as_loaded_with_its_unread_count() {
        let d = checkout(&[
            ("docs/boxes/s/s/readme.md", STREAM_README.as_bytes()),
            ("docs/boxes/s/s/2026-11-17-first.md", OPEN_ENTRY.as_bytes()),
            ("docs/boxes/s/s/bad.md", BAD),
        ]);
        let today = NaiveDate::from_ymd_opt(2026, 11, 18).unwrap();
        let json: Value = serde_json::from_str(
            &open_root_in(d.path(), Err("none"), today, true, None)
                .unwrap()
                .stdout,
        )
        .unwrap();
        let c = &json["collections"][0];
        assert_eq!(c["lifecycle"], "stream", "{json}");
        assert_eq!(c["hot"], 1, "{json}");
        assert!(c["problem"].is_null(), "{json}");
        assert_eq!(c["unread"], 1, "{json}");
        let text = open_root_in(d.path(), Err("none"), today, false, None)
            .unwrap()
            .stdout;
        assert!(
            text.contains("\n  s (stream) 1 hot; 1 file not read\n"),
            "{text}"
        );
    }

    /// The root view of `d`, as JSON.
    fn root_answer(d: &tempfile::TempDir) -> Value {
        let today = NaiveDate::from_ymd_opt(2026, 11, 18).unwrap();
        let out = open_root_in(d.path(), Err("none"), today, true, None).unwrap();
        serde_json::from_str(&out.stdout).unwrap()
    }

    /// The collection `address` of the root view `v`.
    fn collection_of<'a>(v: &'a Value, address: &str) -> &'a Value {
        let all = v["collections"].as_array().unwrap();
        let found: Vec<&Value> = all.iter().filter(|c| c["address"] == address).collect();
        assert_eq!(found.len(), 1, "{address}: {v}");
        found[0]
    }

    #[test]
    fn the_root_json_counts_the_entries_that_do_not_parse_apart_from_the_unread_ones() {
        let d = checkout(&[
            ("docs/boxes/s/s/readme.md", STREAM_README.as_bytes()),
            ("docs/boxes/s/s/2026-11-17-first.md", OPEN_ENTRY.as_bytes()),
            (
                "docs/boxes/s/s/2026-11-17-a.md",
                b"---\nkind: [entry\n---\n",
            ),
            (
                "docs/boxes/s/s/2026-11-17-b.md",
                b"---\nkind: [entry\n---\n",
            ),
            ("docs/boxes/s/s/bad.md", BAD),
        ]);
        let v = root_answer(&d);
        let c = collection_of(&v, "s/s");
        assert_eq!(
            (&c["hot"], &c["unread"], &c["unparsed"], &c["problem"]),
            (&json!(1), &json!(1), &json!(2), &Value::Null),
            "{v}"
        );
        assert!(v["boxes"][0]["problem"].is_null(), "{v}");
    }

    #[test]
    fn the_root_names_a_folder_with_entries_and_no_readme_and_no_group_folder() {
        let d = checkout(&[
            ("docs/boxes/s/s/readme.md", STREAM_README.as_bytes()),
            (
                "docs/boxes/s/lost/2026-11-17-first.md",
                OPEN_ENTRY.as_bytes(),
            ),
            (
                "docs/boxes/s/group/deep/readme.md",
                STREAM_README.as_bytes(),
            ),
            ("docs/boxes/s/s/files/x/note.md", b"a file of an entry"),
            (".codescout/box/state/s/lost/seen.json", b"{}"),
            ("docs/boxes/z/other/2026-11-17-z.md", OPEN_ENTRY.as_bytes()),
        ]);
        let v = root_answer(&d);
        let lost = collection_of(&v, "s/lost");
        assert!(
            lost["problem"].as_str().unwrap().contains("no readme.md"),
            "{v}"
        );
        assert_eq!(lost["key"], "s/lost", "{v}");
        let of_box = v["boxes"][0]["problem"].as_str().unwrap();
        assert!(
            of_box.starts_with("s/lost: no readme.md, so its 1 entry file belongs to"),
            "{v}"
        );
        let addresses: Vec<&str> = v["collections"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["address"].as_str().unwrap())
            .collect();
        assert_eq!(
            addresses,
            ["s/group/deep", "s/lost", "s/s", "z/other"],
            "in order: {v}"
        );
        assert_eq!(
            v["boxes"][0]["collections"],
            json!(["s/group/deep", "s/s"]),
            "a folder that is no collection is only in the problem: {v}"
        );
        let today = NaiveDate::from_ymd_opt(2026, 11, 18).unwrap();
        let whole = open_whole_box(
            d.path(),
            "s",
            &collection_addresses(d.path()),
            today,
            true,
            &Session::none(),
            false,
        )
        .unwrap();
        let whole: Value = serde_json::from_str(&whole.stdout).unwrap();
        assert!(
            collection_of(&whole, "s/lost")["problem"]
                .as_str()
                .is_some_and(|p| p.contains("no readme.md")),
            "the view of one box says it too: {whole}"
        );
        assert!(
            !whole["collections"].to_string().contains("z/other"),
            "a folder of another box: {whole}"
        );
        assert_eq!(
            v["missing_boxes"],
            json!([]),
            "the state of a collection that is there: {v}"
        );
    }

    /// A folder whose name is no key has no address, so only the problem of its box can name it.
    #[test]
    fn the_root_names_a_folder_whose_name_is_no_key() {
        let d = checkout(&[
            ("docs/boxes/s/s/readme.md", STREAM_README.as_bytes()),
            ("docs/boxes/s/Adr/readme.md", STREAM_README.as_bytes()),
            (
                "docs/boxes/s/Old_Group/deep/readme.md",
                STREAM_README.as_bytes(),
            ),
            (
                "docs/boxes/Runtime/readme.md",
                b"---\nkind: box\ntitle: R\n---\n",
            ),
            (
                "docs/boxes/s/s/files/Some_Folder/note.md",
                b"a file of an entry",
            ),
            ("docs/boxes/s/s/__cache__/x.bin", b"no document"),
        ]);
        let v = root_answer(&d);
        assert_eq!(v["collections"].as_array().unwrap().len(), 1, "{v}");
        let problems: Vec<(&str, &str)> = v["boxes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| (b["key"].as_str().unwrap(), b["problem"].as_str().unwrap()))
            .collect();
        assert_eq!(problems.len(), 2, "{v}");
        assert_eq!(problems[0].0, "Runtime", "{v}");
        assert!(problems[0].1.starts_with("Runtime: the folder name"), "{v}");
        let parts: Vec<&str> = problems[1].1.split("; s/").collect();
        assert_eq!(parts.len(), 2, "the group and the adr folder: {v}");
        assert!(
            parts[0].starts_with("s/Adr: the folder name \"Adr\""),
            "{v}"
        );
        assert!(
            parts[1].starts_with("Old_Group/deep: the folder name \"Old_Group\""),
            "{v}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_root_counts_an_entry_that_is_a_symlink_to_nothing_as_unread() {
        let d = checkout(&[("docs/boxes/s/s/readme.md", STREAM_README.as_bytes())]);
        let entry = d.path().join("docs/boxes/s/s/2026-11-17-first.md");
        std::os::unix::fs::symlink("nowhere", entry).unwrap();
        let v = root_answer(&d);
        let c = collection_of(&v, "s/s");
        assert_eq!(
            (&c["unread"], &c["unparsed"]),
            (&json!(1), &json!(0)),
            "{v}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_root_names_a_folder_that_is_a_symlink_to_nothing() {
        let d = checkout(&[("docs/boxes/s/s/readme.md", STREAM_README.as_bytes())]);
        let boxes = d.path().join("docs/boxes");
        std::os::unix::fs::symlink("nowhere", boxes.join("s/issues")).unwrap();
        std::os::unix::fs::symlink("nowhere", boxes.join("gone")).unwrap();
        let v = root_answer(&d);
        let issues = collection_of(&v, "s/issues");
        assert!(
            issues["problem"].as_str().unwrap().contains("symlink"),
            "{v}"
        );
        let boxes = v["boxes"].as_array().unwrap();
        let of = |key: &str| boxes.iter().find(|b| b["key"] == key).unwrap();
        assert!(
            of("gone")["problem"].as_str().unwrap().contains("symlink"),
            "{v}"
        );
        let s = of("s")["problem"].as_str().unwrap();
        assert!(s.starts_with("s/issues: a symlink"), "{v}");
    }

    #[cfg(unix)]
    #[test]
    fn the_root_names_a_linked_folder_and_leaves_a_link_of_a_collection_alone() {
        let d = checkout(&[
            ("docs/boxes/s/s/readme.md", STREAM_README.as_bytes()),
            ("elsewhere/group/deep/readme.md", STREAM_README.as_bytes()),
            ("elsewhere/data/x.csv", b"1"),
        ]);
        let from = |rel: &str| d.path().join("elsewhere").join(rel);
        let boxes = d.path().join("docs/boxes");
        std::os::unix::fs::symlink(from("group"), boxes.join("s/team")).unwrap();
        std::os::unix::fs::symlink(from("group"), boxes.join("linked")).unwrap();
        std::os::unix::fs::symlink(from("data"), boxes.join("s/s/data")).unwrap();
        std::os::unix::fs::symlink("nowhere", boxes.join("s/s/unmounted")).unwrap();
        std::os::unix::fs::symlink(from("group/deep"), boxes.join("s/s/inner")).unwrap();
        let v = root_answer(&d);
        let team = collection_of(&v, "s/team");
        assert!(
            team["problem"].as_str().unwrap().contains("not follow"),
            "{v}"
        );
        let addresses: Vec<&str> = v["collections"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["address"].as_str().unwrap())
            .collect();
        assert_eq!(addresses, ["s/s", "s/s/inner", "s/team"], "in order: {v}");
        let boxes = v["boxes"].as_array().unwrap();
        let linked = boxes.iter().find(|b| b["key"] == "linked").unwrap();
        assert!(
            linked["problem"].as_str().unwrap().contains("not follow"),
            "{v}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_boxes_folder_that_cannot_be_read_is_refused_and_none_is_no_refusal() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 18).unwrap();
        let open =
            |d: &tempfile::TempDir| open_root_in(d.path(), Err("none"), today, true, None).unwrap();
        let d = checkout(&[("docs/x.md", b"x")]);
        assert_eq!(open(&d).code, 0, "a repository with no boxes");
        let file = checkout(&[("docs", b"not a folder")]);
        assert_eq!(
            open(&file).code,
            0,
            "`docs` is a file, so there are no boxes"
        );
        // A link to nothing and a plain file fail the listing for every user, root included.
        let boxes = d.path().join("docs/boxes");
        std::os::unix::fs::symlink("nowhere", &boxes).unwrap();
        let out = open(&d);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains("docs/boxes is a symlink"), "{out:?}");
        std::fs::remove_file(&boxes).unwrap();
        std::fs::write(&boxes, "x").unwrap();
        let out = open(&d);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.contains("docs/boxes cannot be read")
                // A reader outside takes a refusal with these two words as a healthy repository.
                && !out.stdout.contains("no boxes")
                && !out.stdout.contains(&d.path().display().to_string()),
            "{out:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_root_names_a_collection_folder_that_cannot_be_read() {
        use std::os::unix::fs::PermissionsExt;
        let d = checkout(&[
            ("docs/boxes/s/s/readme.md", STREAM_README.as_bytes()),
            ("docs/boxes/s/shut/readme.md", STREAM_README.as_bytes()),
        ]);
        let shut = d.path().join("docs/boxes/s/shut");
        let mode = |m: u32| {
            std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(m)).unwrap();
        };
        mode(0o000);
        if std::fs::read_dir(&shut).is_ok() {
            eprintln!("skipped: the test user can read a mode 000 folder (running as root)");
            return;
        }
        let v = root_answer(&d);
        mode(0o755);
        let c = collection_of(&v, "s/shut");
        let problem = c["problem"].as_str().unwrap();
        assert!(problem.contains("cannot be read"), "{v}");
        assert!(
            !problem.contains(&d.path().display().to_string()),
            "no machine path: {v}"
        );
    }

    /// `git` is built by `git_command`, so inspecting that one builder covers it. The process
    /// environment is not touched: a test that sets `GIT_INDEX_FILE` is global and racy. A junk
    /// `GIT_INDEX_FILE` made the root's `branch`, `head` and `dirty paths` read `unknown`
    /// (bug 768aba4b6416840c).
    #[test]
    fn the_git_builder_removes_the_variables_that_redirect_git() {
        let cmd = git_command(Path::new("."), &["status"]);
        let args: Vec<_> = cmd.get_args().collect();
        assert_eq!(
            args,
            [
                std::ffi::OsStr::new("--no-optional-locks"),
                std::ffi::OsStr::new("-C"),
                std::ffi::OsStr::new("."),
                std::ffi::OsStr::new("status"),
            ]
        );
        for var in [
            "GIT_DIR",
            "GIT_INDEX_FILE",
            "GIT_WORK_TREE",
            "GIT_PREFIX",
            "GIT_COMMON_DIR",
            "GIT_OBJECT_DIRECTORY",
        ] {
            let entry = cmd
                .get_envs()
                .find(|(k, _)| *k == std::ffi::OsStr::new(var));
            assert_eq!(entry, Some((std::ffi::OsStr::new(var), None)), "{var}");
        }
    }
    // ---- pending and stuck batched paths --------------------------------------------------

    use super::super::commit::tests::{readme_line, repo_with_readme, T};
    use super::super::pending::fixtures::write_as;

    const A: &str = "docs/boxes/l/l/a.md";
    const B: &str = "docs/boxes/l/l/b.md";
    const OLD: &str = "docs/boxes/l/l/old.md";

    fn batched() -> T {
        repo_with_readme(&readme_line("commit: batched\n"))
    }

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, 22).unwrap()
    }

    fn root_view(t: &T, json: bool) -> String {
        open_root_in(t.repo.path(), Err("none"), today(), json, None)
            .unwrap()
            .stdout
    }

    fn box_view(t: &T, json: bool) -> String {
        open_box(t.repo.path(), "l", today(), json, &Session::none(), false)
            .unwrap()
            .stdout
    }

    fn lines_with<'a>(text: &'a str, prefix: &str) -> Vec<&'a str> {
        text.lines().filter(|l| l.starts_with(prefix)).collect()
    }

    // mutation: leave the scratch lines out of the view or the JSON, sweep the caller's own box, or
    // print them before the box lines.
    #[test]
    fn the_root_view_prints_the_scratch_lines_after_the_streams() {
        let t = batched();
        write_as(&t, "abcdef0123456789", A, Some("a\n"), 1);
        let boxes = tempfile::tempdir().unwrap();
        let now = SystemTime::now();
        for id in ["mine-1", "gone-2"] {
            let dir = boxes.path().join(id);
            std::fs::create_dir_all(&dir).unwrap();
            let file = dir.join("stray.txt");
            std::fs::write(&file, "x\n").unwrap();
            std::fs::File::options()
                .write(true)
                .open(&file)
                .unwrap()
                .set_modified(now - std::time::Duration::from_secs(20 * 86_400))
                .unwrap();
        }
        let dead = |_: &str| Liveness::Dead;
        let sweep = ScratchSweep {
            boxes_dir: boxes.path(),
            own: Some("mine-1"),
            liveness: &dead,
            now,
        };
        let view = |json| {
            open_root_in(t.repo.path(), Err("none"), today(), json, Some(&sweep))
                .unwrap()
                .stdout
        };
        let text = view(false);
        let scratch = lines_with(&text, "scratch: ");
        assert_eq!(scratch.len(), 1, "the own box is left out: {text}");
        assert!(
            scratch[0].starts_with("scratch: kept gone-2: cannot read it ("),
            "{text}"
        );
        let lines: Vec<&str> = text.lines().collect();
        let at = |prefix: &str| lines.iter().position(|l| l.starts_with(prefix)).unwrap();
        assert!(at("boxes:") < at("scratch: "), "{text}");
        assert!(at("scratch: ") < at("pending: "), "{text}");
        assert!(boxes.path().join("gone-2").is_dir() && boxes.path().join("mine-1").is_dir());
        let v: Value = serde_json::from_str(&view(true)).unwrap();
        assert_eq!(v["scratch"].as_array().map(Vec::len), Some(1), "{v}");
        assert_eq!(v["scratch"][0]["session"], "gone-2");
        assert_eq!(v["scratch"][0]["action"], "kept_unreadable");
        assert!(
            v["scratch"][0]["why"]
                .as_str()
                .is_some_and(|w| !w.is_empty()),
            "{v}"
        );
        // Without a scratch folder there is no line and an empty array.
        let none = open_root_in(t.repo.path(), Err("none"), today(), false, None)
            .unwrap()
            .stdout;
        assert!(lines_with(&none, "scratch: ").is_empty(), "{none}");
    }

    /// Every file below `dir` last changed at `at`.
    fn set_mtimes(dir: &Path, at: SystemTime) {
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

    /// Remove every entry file below `dir`, the readme kept: a box whose entries are all gone.
    fn drop_entries(dir: &Path) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                drop_entries(&path);
            } else if path.file_name().is_some_and(|n| n != "readme.md") {
                std::fs::remove_file(&path).unwrap();
            }
        }
    }

    // mutation: print every listed box, or let a listed line push an action line or the box lines
    // out of the capped view.
    #[test]
    fn many_listed_scratch_boxes_stay_bounded_and_every_action_line_shows() {
        let t = batched();
        let boxes = tempfile::tempdir().unwrap();
        let now = SystemTime::now();
        let day = std::time::Duration::from_secs(86_400);
        let sid = |kind: &str, n: usize| format!("{kind}{n:07}-aaaa-bbbb-cccc-dddddddddddd");
        for n in 0..50 {
            let id = sid("l", n);
            let dir = boxes.path().join(&id);
            scratch::add_for_test(&dir, &id, "Open");
            // Each a day apart in age within the 14 days, so their expiries differ.
            set_mtimes(&dir, now - day * (1 + (n as u32 % 12)));
        }
        for n in 0..2 {
            let id = sid("t", n);
            let dir = boxes.path().join(&id);
            scratch::add_for_test(&dir, &id, "Gone");
            drop_entries(&dir);
            set_mtimes(&dir, now - day * 2);
            let id = sid("x", n);
            let dir = boxes.path().join(&id);
            scratch::add_for_test(&dir, &id, "Old");
            set_mtimes(&dir, now - day * 20);
        }
        let dead = |_: &str| Liveness::Dead;
        let sweep = ScratchSweep {
            boxes_dir: boxes.path(),
            own: None,
            liveness: &dead,
            now,
        };
        let text = open_root_in(t.repo.path(), Err("none"), today(), false, Some(&sweep))
            .unwrap()
            .stdout;
        assert!(text.len() <= ROOT_VIEW_CAP, "{} bytes: {text}", text.len());
        assert!(
            text.lines().any(|l| l.starts_with("  l")) && !text.contains("more boxes (codescout"),
            "the box lines of the root are shown: {text}"
        );
        assert_eq!(lines_with(&text, "scratch: removed t").len(), 2, "{text}");
        assert_eq!(lines_with(&text, "scratch: removed x").len(), 2, "{text}");
        let listed: Vec<&str> = text
            .lines()
            .filter(|l| l.starts_with("scratch: l") && l.contains(" open, expires "))
            .collect();
        assert_eq!(listed.len(), 3, "{text}");
        assert_eq!(
            lines_with(&text, "scratch: 47 more"),
            ["scratch: 47 more boxes of other sessions with open entries (codescout box --json)"],
            "{text}"
        );
        // The sweep ran once and removed its boxes; the next view lists the same 50, all in JSON.
        let v: Value = serde_json::from_str(
            &open_root_in(t.repo.path(), Err("none"), today(), true, Some(&sweep))
                .unwrap()
                .stdout,
        )
        .unwrap();
        let all = v["scratch"].as_array().unwrap();
        assert_eq!(all.len(), 50, "{v}");
        assert!(all.iter().all(|s| s["action"] == "listed"), "{v}");
    }

    // mutation: pass `expire_scratch = true` on `--json` in `open_root_in`; `box --json` then
    // deletes expired/terminal scratch boxes and writes `expired.tsv`.
    #[test]
    fn json_root_view_reports_scratch_boxes_without_expiring_or_removing_them() {
        let t = batched();
        let boxes = tempfile::tempdir().unwrap();
        let now = SystemTime::now();
        let day = std::time::Duration::from_secs(86_400);
        let expired_id = "exp00001-aaaa-bbbb-cccc-dddddddddddd";
        let empty_id = "emp00001-aaaa-bbbb-cccc-dddddddddddd";
        let expired_dir = boxes.path().join(expired_id);
        scratch::add_for_test(&expired_dir, expired_id, "Old open note");
        set_mtimes(&expired_dir, now - day * 20);
        let empty_dir = boxes.path().join(empty_id);
        scratch::add_for_test(&empty_dir, empty_id, "Done note");
        drop_entries(&empty_dir);
        set_mtimes(&empty_dir, now - day * 2);

        let dead = |_: &str| Liveness::Dead;
        let sweep = ScratchSweep {
            boxes_dir: boxes.path(),
            own: None,
            liveness: &dead,
            now,
        };
        let v: Value = serde_json::from_str(
            &open_root_in(t.repo.path(), Err("none"), today(), true, Some(&sweep))
                .unwrap()
                .stdout,
        )
        .unwrap();
        assert!(
            expired_dir.is_dir(),
            "expired scratch box must not be removed by --json"
        );
        assert!(
            empty_dir.is_dir(),
            "terminal scratch box must not be removed by --json"
        );
        assert!(
            !boxes.path().join(resident::EXPIRED_LOG).exists(),
            "{} must not be written by --json",
            resident::EXPIRED_LOG
        );
        let listed = v["scratch"].as_array().unwrap();
        assert_eq!(listed.len(), 1, "{v}");
        assert_eq!(listed[0]["session"], expired_id, "{v}");
        assert_eq!(listed[0]["action"], "listed", "{v}");

        // Text root view still expires and removes dead scratch boxes as before.
        let text = open_root_in(t.repo.path(), Err("none"), today(), false, Some(&sweep))
            .unwrap()
            .stdout;
        assert!(
            !expired_dir.is_dir(),
            "text root view still expires old box: {text}"
        );
        assert!(
            !empty_dir.is_dir(),
            "text root view still removes empty box: {text}"
        );
        assert!(
            boxes.path().join(resident::EXPIRED_LOG).is_file(),
            "text root view writes {}",
            resident::EXPIRED_LOG
        );
    }

    // mutation: count the records of all sessions together, or print the whole session id.
    #[test]
    fn root_view_lists_pending_records_per_session() {
        let t = batched();
        write_as(&t, "abcdef0123456789", A, Some("a\n"), 1);
        write_as(&t, "abcdef0123456789", B, Some("b\n"), 2);
        write_as(&t, "zzzzzzzz-other", "docs/x.md", Some("x\n"), 3);
        let text = root_view(&t, false);
        assert_eq!(
            lines_with(&text, "pending:"),
            [
                "pending: 2 records of session abcdef01",
                "pending: 1 records of session zzzzzzzz"
            ],
            "{text}"
        );
        assert!(lines_with(&text, "stuck:").is_empty(), "{text}");
        let v: Value = serde_json::from_str(&root_view(&t, true)).unwrap();
        assert_eq!(
            v["pending"],
            json!([
                {"session": "abcdef0123456789", "records": 2},
                {"session": "zzzzzzzz-other", "records": 1}
            ])
        );
        assert_eq!(v["stuck"], json!([]));
    }

    #[test]
    fn a_root_view_with_nothing_batched_has_no_pending_lines_and_empty_arrays() {
        let t = batched();
        let text = root_view(&t, false);
        assert!(
            lines_with(&text, "pending:").is_empty()
                && lines_with(&text, "stuck:").is_empty()
                && lines_with(&text, "sweep:").is_empty(),
            "{text}"
        );
        let v: Value = serde_json::from_str(&root_view(&t, true)).unwrap();
        assert_eq!(v["pending"], json!([]));
        assert_eq!(v["stuck"], json!([]));
        assert!(v.get("sweep").is_none() && v.get("torn").is_none(), "{v}");
    }

    // mutation: judge against nothing (never stuck), cut the hand commit off the line, or print it
    // without the `git diff` to read first.
    #[test]
    fn root_view_lists_a_stuck_path_with_its_commit_line() {
        let t = batched();
        write_as(&t, "s1", A, Some("a\n"), 1);
        let post = t.g(&["hash-object", "--", A]);
        // An unrecorded write after the last record breaks the chain.
        t.write(A, "a, edited by hand\n");
        write_as(&t, "s1", B, Some("b\n"), 2); // a healthy chain beside it
        let text = root_view(&t, false);
        let stuck = lines_with(&text, "stuck:");
        assert_eq!(stuck.len(), 1, "{text}");
        assert!(
            stuck[0].starts_with(&format!("stuck: {A}: ")) && stuck[0].contains("commit"),
            "{}",
            stuck[0]
        );
        // The test runs in the folder of the crate, away from the root.
        let git = format!("git -C {}", super::super::new::quoted_root(t.repo.path()));
        let commit = format!("{git} add -- {A} && {git} commit -m 'docs: {A}' -- {A}");
        // A long temporary directory leaves no room for the command: the line then says where it is.
        let command = format!("read its `{git} diff {}`, then: {commit}", &post[..12]);
        let pointer = "read its diff, then commit: commands in codescout box --json";
        assert!(
            stuck[0].ends_with(&command) || stuck[0].ends_with(pointer),
            "{}",
            stuck[0]
        );
        assert_eq!(
            lines_with(&text, "pending:"),
            ["pending: 2 records of session s1"],
            "a stuck path stays pending: {text}"
        );
        let v: Value = serde_json::from_str(&root_view(&t, true)).unwrap();
        let s = v["stuck"].as_array().unwrap();
        assert_eq!(s.len(), 1, "{v}");
        assert_eq!(s[0]["path"], A);
        let reason = s[0]["reason"].as_str().unwrap();
        assert!(
            reason.contains(&format!("read `{git} diff {post} -- {A}`, then commit"))
                && reason.ends_with(&commit),
            "{v}"
        );
    }

    // mutation: print every session of `Pending::root_text`, or drop the count of the ones left out.
    #[test]
    fn the_root_view_bounds_its_pending_lines_and_json_keeps_them_all() {
        let t = batched();
        for n in 0..6 {
            write_as(
                &t,
                &format!("session-{n}"),
                &format!("docs/x{n}.md"),
                Some("x\n"),
                n,
            );
        }
        let text = root_view(&t, false);
        assert_eq!(lines_with(&text, "pending: ").len(), 4, "{text}");
        assert_eq!(
            lines_with(&text, "pending: and"),
            ["pending: and 3 more sessions"],
            "{text}"
        );
        assert!(text.len() <= ROOT_VIEW_CAP, "{} bytes", text.len());
        let v: Value = serde_json::from_str(&root_view(&t, true)).unwrap();
        assert_eq!(v["pending"].as_array().unwrap().len(), 6, "{v}");
    }

    // Review Focus 3. mutation: treat an absent working file as `Done` for an existing entry.
    #[test]
    fn an_existing_entry_deleted_by_hand_is_shown_stuck() {
        let t = batched();
        // OLD exists in HEAD: the record is pre = HEAD blob, post = the edit.
        write_as(&t, "s1", OLD, Some("old, edited\n"), 1);
        std::fs::remove_file(t.repo.path().join(OLD)).unwrap();
        // A new entry deleted by hand is Done (its working file equals HEAD: absent): not shown.
        write_as(&t, "s1", A, Some("a\n"), 2);
        std::fs::remove_file(t.repo.path().join(A)).unwrap();
        let text = root_view(&t, false);
        let stuck = lines_with(&text, "stuck:");
        assert_eq!(stuck.len(), 1, "{text}");
        assert!(
            stuck[0].starts_with(&format!("stuck: {OLD}: ")),
            "{}",
            stuck[0]
        );
        assert!(
            // The pointer stands in for the commit when the temporary directory is long.
            stuck[0].contains("deleted")
                && (stuck[0].ends_with(&format!(" -- {OLD}"))
                    || stuck[0].ends_with(
                        "; read its diff, then commit: commands in codescout box --json"
                    )),
            "{}",
            stuck[0]
        );
        assert!(!text.contains(A), "{text}");
    }

    #[test]
    fn a_box_view_shows_only_its_own_stuck_paths_after_the_readme() {
        let t = batched();
        write_as(&t, "s1", A, Some("a\n"), 1);
        t.write(A, "a, edited by hand\n");
        write_as(&t, "s1", "docs/elsewhere/x.md", Some("x\n"), 2);
        t.write("docs/elsewhere/x.md", "x, edited by hand\n");
        let text = box_view(&t, false);
        let stuck = lines_with(&text, "stuck:");
        assert_eq!(stuck.len(), 1, "{text}");
        assert!(
            stuck[0].starts_with(&format!("stuck: {A}: ")),
            "{}",
            stuck[0]
        );
        assert!(
            text.trim_end().ends_with(stuck[0]),
            "the stuck line is the last line of the view: {text}"
        );
        assert!(lines_with(&text, "pending:").is_empty(), "{text}");
        let v: Value = serde_json::from_str(&box_view(&t, true)).unwrap();
        let s = v["stuck"].as_array().unwrap();
        assert_eq!(s.len(), 1, "{v}");
        assert_eq!(s[0]["path"], A);
        // A box with nothing stuck still carries the key.
        let clean = batched();
        let v: Value = serde_json::from_str(&box_view(&clean, true)).unwrap();
        assert_eq!(v["stuck"], json!([]));
    }

    // A repository with no commit: the view works, shows `pending:` and says in one `sweep:` line why
    // it judged nothing.
    #[test]
    fn a_repository_with_no_commit_shows_pending_and_one_sweep_line_never_a_failed_view() {
        let d = tempfile::tempdir().unwrap();
        let init = std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(d.path())
            .status()
            .unwrap();
        assert!(init.success());
        let t = T {
            repo: d,
            home: tempfile::tempdir().unwrap(),
        };
        write_as(&t, "s1", A, Some("a\n"), 1);
        let out = open_root_in(t.repo.path(), Err("none"), today(), false, None).unwrap();
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            lines_with(&out.stdout, "pending:"),
            ["pending: 1 records of session s1"]
        );
        assert!(
            lines_with(&out.stdout, "stuck:").is_empty(),
            "{}",
            out.stdout
        );
        assert_eq!(lines_with(&out.stdout, "sweep:").len(), 1, "{}", out.stdout);
        let v: Value = serde_json::from_str(&root_view(&t, true)).unwrap();
        assert_eq!(v["sweep"].as_array().map(Vec::len), Some(1), "{v}");
        assert_eq!(v["stuck"], json!([]));
    }

    #[test]
    fn a_torn_record_line_is_one_torn_line_and_the_good_records_still_show() {
        let t = batched();
        write_as(&t, "s1", A, Some("a\n"), 1);
        let file = t.repo.path().join(".codescout/box/state/batched/s1.jsonl");
        let mut text = std::fs::read_to_string(&file).unwrap();
        text.push_str("{not json\n");
        std::fs::write(&file, text).unwrap();
        let view = root_view(&t, false);
        assert_eq!(
            lines_with(&view, "pending:"),
            ["pending: 1 records of session s1"]
        );
        assert_eq!(
            lines_with(&view, "torn:"),
            ["torn: s1.jsonl:2 skipped"],
            "{view}"
        );
    }

    /// The root ledger readme of the root-view tests: kinds, the `topics` field the candidates read,
    /// the statuses `open` and `done`.
    const RUNTIME_README: &str = "---\ntitle: Runtime\nlifetime: ledger\nentry_kinds: [note, question]\nfields:\n  topics:\n    type: list\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\nThe root ledger.\n";

    /// A box readme whose body is `# Title`, a blank line and `body`.
    fn box_readme(body: &str) -> String {
        format!("{STREAM_README}\n# Title\n\n{body}\n")
    }

    /// `n` open runtime entries with a title of 100 characters and the topics `t0` to `t4`.
    fn runtime_entries(n: usize) -> Vec<(String, Vec<u8>)> {
        runtime_entries_with(n, |i| format!("{i:03} {}", "w".repeat(96)))
    }

    /// `n` open runtime entries titled `title` and their number, with the topics `t0` to `t4`.
    fn runtime_entries_titled(n: usize, title: &str) -> Vec<(String, Vec<u8>)> {
        runtime_entries_with(n, |i| format!("{title}{i}"))
    }

    /// `n` open runtime entries, entry `i` titled `title(i)`, with the topics `t0` to `t4`.
    fn runtime_entries_with(n: usize, title: impl Fn(usize) -> String) -> Vec<(String, Vec<u8>)> {
        (0..n)
            .map(|i| {
                let title = serde_json::to_string(&title(i)).unwrap();
                (
                    format!("docs/boxes/runtime/runtime/2026-11-{:02}-e{i:03}.md", 1 + i % 20),
                    format!(
                        "---\nentry_kind: note\ntitle: {title}\nstatus: open\nstatus_since: 2026-11-{:02}\ncreated: 2026-11-{:02}\ntopics: [t0, t1, t2, t3, t4]\n---\n",
                        1 + i % 20,
                        1 + i % 20
                    )
                    .into_bytes(),
                )
            })
            .collect()
    }

    fn root_text(d: &tempfile::TempDir) -> String {
        let today = NaiveDate::from_ymd_opt(2026, 11, 22).unwrap();
        let out = open_root_in(d.path(), Err("none"), today, false, None).unwrap();
        assert_eq!(out.code, 0, "{out:?}");
        out.stdout
    }

    /// A heavy tree: a 3,000-byte first paragraph of `harness.md`, 20 boxes whose first sentence has
    /// 200 characters, one box with no sentence, `runtime` with 30 open entries of 100-character
    /// titles that make 5 candidates, and 3 root scripts.
    fn heavy_tree() -> tempfile::TempDir {
        let harness = format!(
            "# The harness\n\n{}\n\n## The rest\n\nmore\n",
            "word ".repeat(600)
        );
        let sentence = format!("{}.", "s".repeat(199));
        let mut files: Vec<(String, Vec<u8>)> = vec![
            (".codescout/harness.md".to_string(), harness.into_bytes()),
            (
                "docs/boxes/runtime/runtime/readme.md".to_string(),
                RUNTIME_README.as_bytes().to_vec(),
            ),
            (
                "docs/boxes/nosentence/nosentence/readme.md".to_string(),
                STREAM_README.as_bytes().to_vec(),
            ),
        ];
        for i in 0..20 {
            files.push((
                format!("docs/boxes/b{i:02}/b{i:02}/readme.md"),
                box_readme(&format!("{sentence} And a second sentence.")).into_bytes(),
            ));
        }
        files.extend(runtime_entries(30));
        for s in ["s1", "s2", "s3"] {
            files.push((
                format!("docs/boxes/scripts/{s}.py"),
                format!("\"\"\"Script {s}.\"\"\"\n").into_bytes(),
            ));
        }
        let refs: Vec<(&str, &[u8])> = files
            .iter()
            .map(|(p, b)| (p.as_str(), b.as_slice()))
            .collect();
        checkout(&refs)
    }

    #[test]
    fn the_root_view_fits_the_cap_on_a_heavy_tree() {
        let text = root_text(&heavy_tree());
        assert!(
            text.len() <= ROOT_VIEW_CAP,
            "{} bytes pass the cap {ROOT_VIEW_CAP}: {text}",
            text.len()
        );
        assert!(
            text.contains("(the rest: .codescout/harness.md; sections: The rest)"),
            "{text}"
        );
        let hot = text.lines().filter(|l| l.starts_with("  - [")).count();
        assert_eq!(hot, ROOT_HOT_LINES, "{text}");
        assert!(text.contains("more boxes"), "{text}");
        // The N of `… N more boxes` is the box lines the view left out: 21 boxes besides runtime.
        let shown = text
            .lines()
            .filter(|l| l.starts_with("  b") || l.starts_with("  nosentence "))
            .count();
        let more: usize = text
            .lines()
            .find_map(|l| {
                l.strip_prefix("… ")?
                    .strip_suffix(" more boxes (codescout box --json)")
            })
            .unwrap_or_else(|| panic!("no more-boxes line: {text}"))
            .parse()
            .unwrap();
        assert_eq!(shown + more, 21, "{text}");
        assert!(text.contains("candidates: "), "{text}");
        assert!(text.contains("root scripts: s1, s2, s3"), "{text}");
        // A box with no sentence is still one line of the view, when the cap leaves room for it.
        assert!(text.contains("  b00 (stream)"), "{text}");
    }

    /// Eight boxes `x0` to `x7`, each with a summary and `n` collections named `name(j)`, beside a
    /// full root ledger: the box lines of the root view do not fit with one line per collection.
    fn wide_tree(n: usize, name: impl Fn(usize) -> String) -> tempfile::TempDir {
        let mut files: Vec<(String, Vec<u8>)> = vec![
            (
                ".codescout/harness.md".to_string(),
                format!("# The harness\n\n{}\n", "word ".repeat(100)).into_bytes(),
            ),
            (
                "docs/boxes/runtime/runtime/readme.md".to_string(),
                RUNTIME_README.as_bytes().to_vec(),
            ),
        ];
        for b in 0..8 {
            files.push((
                format!("docs/boxes/x{b}/readme.md"),
                format!("---\nkind: box\ntitle: X{b}\nsummary: Box x{b} takes things.\n---\n")
                    .into_bytes(),
            ));
            for j in 0..n {
                files.push((
                    format!("docs/boxes/x{b}/{}/readme.md", name(j)),
                    box_readme("A collection.").into_bytes(),
                ));
            }
        }
        files.extend(runtime_entries(30));
        let refs: Vec<(&str, &[u8])> = files
            .iter()
            .map(|(p, b)| (p.as_str(), b.as_slice()))
            .collect();
        checkout(&refs)
    }

    // mutation: render every box with one line per collection and drop from the end again.
    #[test]
    fn the_root_view_names_the_collections_on_one_line_when_their_lines_pass_the_cap() {
        let text = root_text(&wide_tree(12, |j| format!("c{j:02}")));
        assert!(text.len() <= ROOT_VIEW_CAP, "{} bytes: {text}", text.len());
        for b in 0..8 {
            let head = format!("  x{b} (box) 12 collections  Box x{b} takes things.\n");
            assert!(text.contains(&head), "{head:?} is missing: {text}");
        }
        let names = "    c00, c01, c02, c03, c04, c05, c06, c07, c08, c09, c10, c11\n";
        assert_eq!(text.matches(names).count(), 8, "{text}");
        assert!(!text.contains("more boxes"), "{text}");
        assert!(
            text.contains("all collections of a box: codescout box <box>\n"),
            "{text}"
        );
    }

    // mutation: let a box line be dropped before the collection names are cut.
    #[test]
    fn the_root_view_cuts_collection_names_before_it_drops_a_box() {
        let text = root_text(&wide_tree(10, |j| {
            format!("collection-{j:02}-with-a-name-as-long-as-a-session-log")
        }));
        assert!(text.len() <= ROOT_VIEW_CAP, "{} bytes: {text}", text.len());
        for b in 0..8 {
            let head = format!("  x{b} (box) 10 collections  Box x{b} takes things.\n");
            assert!(text.contains(&head), "{head:?} is missing: {text}");
        }
        assert!(!text.contains("more boxes"), "{text}");
        // A names line holds whole names, each one an address, and counts the rest.
        let cut: Vec<&str> = text
            .lines()
            .filter(|l| l.starts_with("    collection-00-with-a-name-as-long-as-a-session-log, "))
            .collect();
        assert_eq!(cut.len(), 8, "{text}");
        for line in cut {
            assert!(line.len() <= BOX_LINE_BYTES, "{line}");
            assert!(line.ends_with(" more"), "{line}");
            assert!(!line.contains('…'), "{line}");
        }
    }

    #[test]
    fn the_root_view_says_how_many_hot_entries_it_shows_of_how_many() {
        let text = root_text(&heavy_tree());
        assert!(text.contains("runtime (ledger): 8 of 30 hot\n"), "{text}");
    }

    #[test]
    fn the_root_view_routes() {
        let mut files: Vec<(String, Vec<u8>)> = vec![
            (
                ".codescout/harness.md".to_string(),
                b"# H\n\nThe harness paragraph.\n\nSecond paragraph.\n".to_vec(),
            ),
            (
                "docs/boxes/runtime/runtime/readme.md".to_string(),
                RUNTIME_README.as_bytes().to_vec(),
            ),
        ];
        for (key, first) in [
            ("alpha", "Alpha routes here."),
            ("beta", "Beta keeps notes."),
            ("gamma", "Gamma is for gates."),
        ] {
            files.push((
                format!("docs/boxes/{key}/{key}/readme.md"),
                box_readme(&format!("{first} The second sentence is not shown.")).into_bytes(),
            ));
        }
        files.extend(runtime_entries(6));
        let refs: Vec<(&str, &[u8])> = files
            .iter()
            .map(|(p, b)| (p.as_str(), b.as_slice()))
            .collect();
        let text = root_text(&checkout(&refs));
        for (key, first) in [
            ("alpha", "Alpha routes here."),
            ("beta", "Beta keeps notes."),
            ("gamma", "Gamma is for gates."),
        ] {
            assert_eq!(
                text.matches(&format!("  {key} (stream)")).count(),
                1,
                "{text}"
            );
            assert_eq!(text.matches(first).count(), 1, "{text}");
        }
        assert!(!text.contains("second sentence"), "{text}");
        assert!(!text.contains("Second paragraph"), "{text}");
        let at = |needle: &str| {
            text.find(needle)
                .unwrap_or_else(|| panic!("{needle:?} is missing: {text}"))
        };
        let order = [
            at("The harness paragraph."),
            at("runtime (ledger):"),
            at("\nboxes:\n"),
            at("\ncandidates: "),
            at("\nverbs: "),
            at("\ntemplates: "),
            at("\nstate: "),
        ];
        assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}: {text}");
    }

    #[test]
    fn no_runtime_ledger_names_the_remedy() {
        let d = checkout(&[("docs/boxes/s/s/readme.md", STREAM_README.as_bytes())]);
        let text = root_text(&d);
        assert!(
            text.contains("runtime: none; the first write makes the root ledger: codescout box add --kind note --title \"<title>\" --text body -, or codescout box new <template> <box>/<collection> --title \"<title>\"\n"),
            "{text}"
        );
    }

    #[test]
    fn single_collection_box_with_different_name_shows_box_prefix_in_root_view() {
        let d = checkout(&[
            ("docs/boxes/team/bugs/readme.md", RUNTIME_README.as_bytes()),
            ("docs/boxes/alpha/alpha/readme.md", STREAM_README.as_bytes()),
        ]);
        let text = root_text(&d);
        assert!(text.contains("\n  team/bugs (ledger) "), "{text}");
        assert!(!text.contains("\n  bugs (ledger)"), "{text}");
        assert!(text.contains("\n  alpha (stream) "), "{text}");
    }

    /// A root ledger that has ended is there and has no hot view: the line says so, and offers no
    /// `box new runtime`, which a collection of that address refuses.
    #[test]
    fn an_ended_runtime_ledger_is_named_not_offered_again() {
        let ended = "---\ntitle: Runtime\nlifetime: stream\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nexit_when: never\nended: 2026-11-20\n---\n";
        let d = checkout(&[("docs/boxes/runtime/runtime/readme.md", ended.as_bytes())]);
        let text = root_text(&d);
        assert!(!text.contains("make it with"), "{text}");
        assert!(
        text.contains(
            "runtime (cannot be loaded): the collection at docs/boxes/runtime/runtime has ended"
        ),
        "{text}"
    );
    }

    /// The root ledger comes from the listing of every collection, with the flags the listing
    /// judged: a law that is hot only for being suspect is in its rows. When another box cannot be
    /// judged, the listing has no flags at all, and the ledger is read by itself and keeps its own.
    // mutation: drop the `holds_judged` filter of `root_ledger`, and the second half shows no law.
    #[test]
    fn the_root_ledger_of_the_listing_keeps_its_suspect_law() {
        let laws = "---\ntitle: Laws\nlifetime: ledger\nentry_kinds: [law, note]\nanchored_kinds: [law]\njudged_kinds: [law]\nstatuses: {open: open, in-force: deferred, gone: terminal}\ninitial_status: open\n---\n\n";
        let law = "---\nkind: entry\nentry_kind: law\ntitle: Keep it\nstatus: in-force\nstatus_since: 2026-11-01\ncreated: 2026-11-01\nanchors:\n  - \"src/gone.rs sha256:0000000000000000000000000000000000000000000000000000000000000000\"\n---\n\nBody.\n";
        let d = checkout(&[
            ("docs/boxes/runtime/runtime/readme.md", laws.as_bytes()),
            (
                "docs/boxes/runtime/runtime/2026-11-01-keep-it.md",
                law.as_bytes(),
            ),
            ("docs/boxes/o/o/readme.md", laws.as_bytes()),
            (
                "docs/boxes/o/o/2026-11-01-other.md",
                law.replace("Keep it", "Another box").as_bytes(),
            ),
        ]);
        std::fs::remove_dir(d.path().join(".git")).unwrap();
        assert!(git(d.path(), &["init", "-q"]).is_some());
        let today = NaiveDate::from_ymd_opt(2026, 11, 22).unwrap();
        let from_listing = || {
            collections(&RepoGraph::new(d.path()), &[], today)
                .into_iter()
                .find_map(|c| c.root_ledger)
                .is_some()
        };
        let hot = || -> Vec<String> {
            match gather_root(d.path(), Err("none"), today, false, None).runtime {
                Runtime::Loaded { hot, entries, .. } => {
                    assert_eq!(hot, entries.len());
                    entries.into_iter().map(|e| e.title).collect()
                }
                Runtime::Missing | Runtime::Broken(_) => panic!("the ledger loads"),
            }
        };
        assert!(from_listing());
        assert_eq!(hot(), ["Keep it"]);
        std::fs::write(d.path().join("docs/boxes/o/o/2026-11-02-bad.md"), BAD).unwrap();
        assert!(!from_listing());
        assert_eq!(hot(), ["Keep it"]);
    }

    /// A root ledger with no entry of a judged kind has no flags to miss: the listing answers for it.
    #[test]
    fn a_root_ledger_with_nothing_to_judge_is_read_once() {
        let d = checkout(&[(
            "docs/boxes/runtime/runtime/readme.md",
            RUNTIME_README.as_bytes(),
        )]);
        let cols = collections(&RepoGraph::new(d.path()), &[], today());
        assert!(cols.iter().any(|c| c.root_ledger.is_some()));
    }

    /// The skeleton step makes the root ledger only when none exists, in any form.
    #[test]
    fn the_root_ledger_is_missing_only_when_no_form_of_it_exists() {
        let empty = checkout(&[]);
        assert!(root_ledger_is_missing(empty.path()));
        let live = checkout(&[(
            "docs/boxes/runtime/runtime/readme.md",
            RUNTIME_README.as_bytes(),
        )]);
        assert!(!root_ledger_is_missing(live.path()));
        // A readme that does not load: the view calls it `Broken`, and a make of the key is refused.
        let broken = checkout(&[(
            "docs/boxes/runtime/runtime/readme.md",
            b"---\ntitle: Runtime\n---\nNo schema.\n".as_slice(),
        )]);
        assert!(!root_ledger_is_missing(broken.path()));
    }

    /// A root script that a live box names never runs as `codescout box <name>`: the view does not
    /// list it among the root scripts.
    #[test]
    fn the_root_scripts_line_leaves_out_a_script_a_box_names() {
        let mut files = base_files();
        files.push((
            "docs/boxes/alpha/alpha/readme.md".to_string(),
            STREAM_README.as_bytes().to_vec(),
        ));
        for s in ["alpha", "beta"] {
            files.push((
                format!("docs/boxes/scripts/{s}.py"),
                format!("\"\"\"Script {s}.\"\"\"\n").into_bytes(),
            ));
        }
        let text = view_of(&files);
        let line = text
            .lines()
            .find(|l| l.starts_with("verbs: "))
            .unwrap_or_else(|| panic!("{text}"));
        assert!(line.ends_with("| root scripts: beta"), "{line}");
    }

    #[test]
    fn json_view_keeps_its_keys() {
        let d = heavy_tree();
        let today = NaiveDate::from_ymd_opt(2026, 11, 22).unwrap();
        let v: Value = serde_json::from_str(
            &open_root_in(d.path(), Err("none"), today, true, None)
                .unwrap()
                .stdout,
        )
        .unwrap();
        for key in [
            "shown",
            "index",
            "repository",
            "branch",
            "head",
            "dirty_paths",
            "version",
            "python_environment",
            "os",
            "collections",
            "root_verbs",
            "memory_topics",
            "missing_boxes",
            "runtime_hot",
            "candidates",
        ] {
            assert!(v.get(key).is_some(), "{key} is missing: {v}");
        }
        assert!(
            v["index"].as_str().unwrap().contains("## The rest"),
            "the JSON view keeps the whole index"
        );
        assert_eq!(v["candidates"].as_array().unwrap().len(), 5, "{v}");
        assert_eq!(v["runtime_hot"]["hot"], 30, "{v}");
        let b00 = v["collections"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["key"] == "b00")
            .unwrap();
        assert!(b00["summary"].as_str().unwrap().starts_with("sss"), "{b00}");
    }

    #[test]
    fn first_paragraph_skips_headings_and_clips_on_a_character_boundary() {
        let text = "# Title\n\n## Sub\n\nfirst line\nsecond line\n\nnext paragraph\n";
        assert_eq!(first_paragraph(text, 600), "first line\nsecond line");
        assert_eq!(first_paragraph("# only a heading\n", 600), "");
        let clipped = first_paragraph(&"é".repeat(400), 11);
        assert!(clipped.len() <= 11, "{clipped:?}");
        assert!(clipped.ends_with('…'), "{clipped:?}");
        assert_eq!(first_paragraph("short", 600), "short");
    }
    #[test]
    fn the_first_paragraph_of_this_repositorys_harness_index_fits_the_root_view_whole() {
        // The root view prints it, clipped at `INDEX_HEAD_BYTES`; a clipped teaching line is lost.
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/", ".codescout/harness.md");
        let body = std::fs::read_to_string(path).expect("the harness index is committed");
        let first = first_paragraph(&body, usize::MAX);
        assert!(
            first.len() <= INDEX_HEAD_BYTES,
            "{} bytes pass {INDEX_HEAD_BYTES}: {first}",
            first.len()
        );
        assert!(first.contains("`codescout box`"), "{first}");
        assert!(first.contains("`codescout box add`"), "{first}");
        assert!(first.contains("runtime"), "{first}");
    }

    #[test]
    fn index_sections_lists_the_level_two_headings_in_file_order() {
        let text = "# Title\n\nlead\n\n## B one\n\n### deeper\n\n```\n## in a fence\n```\n\n## A two  \n\n#### x\n## C\n";
        assert_eq!(index_sections(text, 180), "B one · A two · C");
        assert_eq!(index_sections("# Only a title\n\ntext\n", 180), "");
        assert_eq!(index_sections("", 180), "");
    }

    #[test]
    fn index_sections_counts_the_names_that_do_not_fit() {
        let text = "## aaaa\n## bbbb\n## cccc\n## dddd\n";
        assert_eq!(index_sections(text, 100), "aaaa · bbbb · cccc · dddd");
        // A name joins only with the room for ` · +N` kept (the dot is two bytes): 19 bytes hold
        // two names and the tail.
        let got = index_sections(text, 19);
        assert_eq!(got, "aaaa · bbbb · +2");
        assert!(got.len() <= 19, "{got:?}");
        // The first name alone does not fit: no list at all.
        assert_eq!(index_sections("## a long section name\n## b\n", 8), "");
    }

    #[test]
    fn the_pointer_to_this_repositorys_harness_index_names_the_sections_agents_ask_for() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/", ".codescout/harness.md");
        let body = std::fs::read_to_string(path).expect("the harness index is committed");
        let sections = index_sections(&body, INDEX_TOC_BYTES);
        assert!(sections.len() <= INDEX_TOC_BYTES, "{sections}");
        // The two sections that sessions read most (27 `heading=` reads in 19 transcripts).
        for name in ["Making a box", "Add a verb"] {
            assert!(sections.contains(name), "{name:?} is not in {sections}");
        }
    }

    #[test]
    fn first_sentence_follows_the_frontmatter_and_the_heading() {
        let readme = "---\ntitle: x\n---\n# Heading\n\nOne sentence here. Another follows.\n";
        assert_eq!(first_sentence(readme, 100), "One sentence here.");
        assert_eq!(first_sentence("---\ntitle: x\n---\n# Heading\n", 100), "");
        assert_eq!(first_sentence("", 100), "");
        let long = format!("# H\n\n{}\n", "a".repeat(300));
        let got = first_sentence(&long, 100);
        assert!(got.len() <= 100 && got.ends_with('…'), "{got:?}");
        // A paragraph that runs over lines is one sentence stream.
        assert_eq!(
            first_sentence("# H\n\nA sentence that\nruns on. Next.\n", 100),
            "A sentence that runs on."
        );
    }
    const FIRST_PARAGRAPH: &str = "The harness first paragraph.";

    /// The files every cap case starts from: an index, and the root ledger.
    fn base_files() -> Vec<(String, Vec<u8>)> {
        vec![
            (
                ".codescout/harness.md".to_string(),
                format!("# H\n\n{FIRST_PARAGRAPH}\n\nMore.\n").into_bytes(),
            ),
            (
                "docs/boxes/runtime/runtime/readme.md".to_string(),
                RUNTIME_README.as_bytes().to_vec(),
            ),
        ]
    }

    fn view_of(files: &[(String, Vec<u8>)]) -> String {
        let refs: Vec<(&str, &[u8])> = files
            .iter()
            .map(|(p, b)| (p.as_str(), b.as_slice()))
            .collect();
        root_text(&checkout(&refs))
    }

    #[test]
    fn the_root_view_names_the_sections_of_the_index_on_the_pointer_line() {
        let mut files = base_files();
        files[0].1 =
            format!("# H\n\n{FIRST_PARAGRAPH}\n\n## Making a box\n\nx\n\n## Add a verb\n\ny\n")
                .into_bytes();
        let text = view_of(&files);
        assert!(
            text.contains(
                "(the rest: .codescout/harness.md; sections: Making a box · Add a verb)\n"
            ),
            "{text}"
        );
        assert!(text.len() <= ROOT_VIEW_CAP, "{} bytes", text.len());
    }

    /// The view `text` holds the cap, still opens with the first paragraph and names the index file,
    /// and says (`needle`) that something is not shown.
    fn assert_capped(text: &str, needle: &str) {
        assert!(
            text.len() <= ROOT_VIEW_CAP,
            "{} bytes pass the cap {ROOT_VIEW_CAP}: {text}",
            text.len()
        );
        assert!(text.starts_with(FIRST_PARAGRAPH), "{text}");
        assert!(text.contains("(the rest: .codescout/harness.md)"), "{text}");
        assert!(text.contains(needle), "{needle:?} is missing: {text}");
    }

    #[test]
    fn thirty_boxes_that_cannot_be_loaded_hold_the_cap_and_are_counted() {
        let mut files = base_files();
        for i in 0..30 {
            files.push((
                format!("docs/boxes/bad{i:02}/bad{i:02}/readme.md"),
                b"---\ntitle: [unclosed\n---\n".to_vec(),
            ));
        }
        let text = view_of(&files);
        assert_capped(&text, "more boxes with a warning");
        // The warning lines the view shows survive the cap, and the line after them counts the rest.
        let warned = text
            .lines()
            .filter(|l| l.starts_with("  bad") && l.contains("(cannot be loaded)"))
            .count();
        assert_eq!(warned, WARNINGS_SHOWN, "{text}");
        assert!(
            text.contains(&format!(
                "… {} more boxes with a warning (codescout box --json)\n",
                30 - WARNINGS_SHOWN
            )),
            "{text}"
        );
    }

    #[test]
    fn a_hundred_root_scripts_hold_the_cap_and_are_counted() {
        let mut files = base_files();
        for i in 0..100 {
            files.push((
                format!("docs/boxes/scripts/s{i:03}.py"),
                format!("\"\"\"Script {i}.\"\"\"\n").into_bytes(),
            ));
        }
        let text = view_of(&files);
        assert_capped(&text, &format!("and {} more", 100 - SCRIPTS_SHOWN));
    }

    #[test]
    fn a_hundred_templates_hold_the_cap_and_are_counted() {
        let template = "---\nlifetime: ledger\nsummary: s\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: dated\n---\n\n# {title}\n";
        let mut files = base_files();
        for i in 0..100 {
            files.push((
                format!(".codescout/box/templates/t{i:03}/readme.md"),
                template.as_bytes().to_vec(),
            ));
        }
        let refs: Vec<(&str, &[u8])> = files
            .iter()
            .map(|(p, b)| (p.as_str(), b.as_slice()))
            .collect();
        let d = checkout(&refs);
        let total = super::super::templates::load(d.path()).templates.len();
        assert!(total >= 100, "the fixture makes templates: {total}");
        let text = root_text(&d);
        assert_capped(&text, &format!("and {} more", total - TEMPLATES_SHOWN));
    }

    #[test]
    fn eight_hot_lines_of_multibyte_titles_hold_the_cap_and_each_line_is_bounded() {
        let mut files = base_files();
        files.extend(runtime_entries_titled(12, &"日".repeat(100)));
        let text = view_of(&files);
        assert_capped(&text, "8 of 12 hot");
        for line in text.lines().filter(|l| l.starts_with("  - [")) {
            assert!(line.len() <= 140, "{} bytes: {line}", line.len());
        }
    }

    #[test]
    fn a_view_with_every_part_at_its_worst_holds_the_cap_by_its_bounds_alone() {
        let mut files = base_files();
        files.extend(runtime_entries_titled(12, &"日".repeat(100)));
        for i in 0..30 {
            files.push((
                format!("docs/boxes/bad{i:02}/bad{i:02}/readme.md"),
                b"---\ntitle: [unclosed\n---\n".to_vec(),
            ));
            files.push((format!(".codescout/box/state/gone{i:02}/x"), b"x".to_vec()));
        }
        for i in 0..100 {
            files.push((
                format!("docs/boxes/scripts/{}{i:03}.py", "s".repeat(200)),
                b"\"\"\"S.\"\"\"\n".to_vec(),
            ));
        }
        let text = view_of(&files);
        assert_capped(&text, "more boxes with a warning");
        // Every part is bounded, so the worst case fits without the final trim of `fit_to_cap`
        // (whose own test is `fit_to_cap_cuts_on_a_line_boundary_keeps_the_head_and_says_so`).
        assert!(!text.contains("the view is capped at"), "{text}");
        assert!(text.contains("box missing: and"), "{text}");
        assert!(text.contains("root scripts: "), "{text}");
        assert!(text.contains("\nstate: "), "{text}");
    }

    #[test]
    fn the_state_line_bounds_a_huge_repository_and_branch_name() {
        let line = state_line(
            &"r".repeat(2000),
            &"b".repeat(2000),
            &"t".repeat(2000),
            "abc",
            "3",
            "0.15.0",
            "python environment: x",
            "linux x86_64",
            5,
        );
        assert!(line.len() <= 500, "{} bytes: {line}", line.len());
        assert!(line.starts_with("state: repository: "), "{line}");
        assert!(line.contains("…"), "{line}");
        assert!(line.ends_with("memory topics: 5\n"), "{line}");
    }

    /// The text of the root view of the repository `t`.
    fn root_view_of(t: &T) -> String {
        open_root_in(
            t.repo.path(),
            Err("no binary in a unit test"),
            NaiveDate::from_ymd_opt(2026, 12, 18).unwrap(),
            false,
            None,
        )
        .unwrap()
        .stdout
    }

    // mutation: the state line leaves the target out, or names it without its source.
    #[test]
    fn the_state_line_names_the_target_branch() {
        use super::super::target::tests::fixture;
        let f = fixture(true, true, None);
        let view = root_view_of(&f.t);
        assert!(view.contains("target: dev (origin/HEAD);"), "{view}");
    }

    // mutation: the state line hides an override that is not the branch `origin/HEAD` names.
    #[test]
    fn the_state_line_says_when_the_override_differs() {
        use super::super::target::tests::fixture;
        let f = fixture(true, true, Some("[branch]\ntarget = \"main\"\n"));
        let view = root_view_of(&f.t);
        assert!(
            view.contains("target: main (override; origin/HEAD is dev);"),
            "{view}"
        );
    }

    // mutation: the state line says nothing when no branch is the target.
    #[test]
    fn the_state_line_says_when_there_is_no_target() {
        use super::super::target::tests::fixture;
        let f = fixture(false, true, None);
        let view = root_view_of(&f.t);
        assert!(view.contains("target: none;"), "{view}");
    }

    #[test]
    fn the_candidates_line_bounds_twenty_long_topics() {
        let candidates: Vec<Candidate> = (0..20)
            .map(|i| Candidate {
                topic: format!("{i:02}{}", "t".repeat(48)),
                open: 5,
                entries: Vec::new(),
            })
            .collect();
        let line = candidates_line(&Runtime::Loaded {
            lifecycle: "ledger",
            hot: 0,
            entries: Vec::new(),
            candidates,
        })
        .unwrap();
        assert!(line.len() <= 215, "{} bytes: {line}", line.len());
        assert!(line.contains("and 17 more"), "{line}");
    }

    #[test]
    fn fit_to_cap_cuts_on_a_line_boundary_keeps_the_head_and_says_so() {
        let text: String = (0..200).map(|i| format!("line {i} 日日日日日\n")).collect();
        let fitted = fit_to_cap(text.clone(), 1_000);
        assert!(fitted.len() <= 1_000, "{} bytes: {fitted}", fitted.len());
        assert!(fitted.starts_with("line 0 日日日日日\nline 1 "), "{fitted}");
        let last = fitted.lines().last().unwrap();
        assert!(
            last.contains("capped") && last.contains("codescout box --json"),
            "{last}"
        );
        // Every kept line before the notice is a whole line of the text.
        let kept: Vec<&str> = fitted.lines().collect();
        for (i, line) in kept[..kept.len() - 1].iter().enumerate() {
            assert_eq!(*line, format!("line {i} 日日日日日"), "{fitted}");
        }
        // A text that fits is left alone.
        assert_eq!(fit_to_cap("short\n".to_string(), 1_000), "short\n");
    }

    // ---- the card of a typed collection ----

    const BUGS: &str = "title: Bugs\nlifetime: ledger\ntype: bug\n";
    const MIXED: &str = "title: Mixed\nlifetime: ledger\ntypes: [bug, task]\n";
    const LEGACY_BUGS_README: &str = "title: Bugs\nlifetime: ledger\nentry_kinds: [bug]\nfields:\n  severity: {type: enum, values: [high, med, low], required: true}\nstatuses: {open: open, fixed: terminal}\ninitial_status: open\n";

    /// A temp directory with the collection `bugs/bugs` whose readme has the frontmatter `front`.
    fn carded(front: &str) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        assert!(git_command(d.path(), &["init", "-q"])
            .status()
            .unwrap()
            .success());
        for (rel, text) in [
            (
                "docs/boxes/bugs/readme.md",
                "---\nkind: box\ntitle: bugs\n---\n".to_string(),
            ),
            (
                "docs/boxes/bugs/bugs/readme.md",
                format!("---\n{front}---\n"),
            ),
        ] {
            let path = d.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        d
    }

    fn card_of(d: &tempfile::TempDir, json: bool) -> String {
        let today = NaiveDate::from_ymd_opt(2026, 12, 9).unwrap();
        let out = open_box(d.path(), "bugs/bugs", today, json, &Session::none(), false).unwrap();
        assert_eq!(out.code, 0, "{out:?}");
        out.stdout
    }

    fn open_card(front: &str) -> String {
        card_of(&carded(front), false)
    }

    fn card_json(front: &str) -> Value {
        serde_json::from_str(&card_of(&carded(front), true)).unwrap()
    }

    #[test]
    fn the_card_of_a_typed_collection_names_its_type_and_verbs() {
        let out = open_card(BUGS);
        assert!(
            out.contains("kinds: bug, friction\ntype: bug (verbs: fix, mitigate, take, wontfix)\n"),
            "{out}"
        );
    }

    #[test]
    fn the_card_of_two_types_names_both_and_their_verbs_once() {
        let out = open_card("title: Work\nlifetime: ledger\ntypes: [task, decision]\n");
        assert!(
            out.contains(
                "\ntypes: task, decision (verbs: accept, adopt, block, done, drop, take)\n"
            ),
            "{out}"
        );
    }

    #[test]
    fn the_card_of_a_legacy_collection_has_no_type_line() {
        let out = open_card(LEGACY_BUGS_README);
        assert!(
            !out.contains("\ntype: ") && !out.contains("\ntypes: "),
            "{out}"
        );
        assert!(out.contains("fields: severity* (high|med|low)\n"), "{out}");
        let v = card_json(LEGACY_BUGS_README);
        for key in ["types", "type_verbs"] {
            assert!(v.get(key).is_none(), "{key}: {v}");
        }
        assert!(v["schema"].get("required_only_for").is_none(), "{v}");
    }

    #[test]
    fn the_json_card_of_a_typed_collection_carries_types_and_type_verbs() {
        let v = card_json(BUGS);
        assert_eq!(v["types"], json!(["bug"]), "{v}");
        assert_eq!(
            v["type_verbs"],
            json!({"fix": "fixed", "mitigate": "mitigated", "take": "taken", "wontfix": "wontfix"}),
            "{v}"
        );
    }

    // mutation: every required field of a mixed ledger is marked for the whole collection.
    #[test]
    fn a_field_only_some_kinds_require_is_marked_with_those_kinds() {
        let out = open_card(MIXED);
        assert!(
            out.contains("severity* for bug|friction (high|med|low)"),
            "{out}"
        );
        let v = card_json(MIXED);
        assert_eq!(v["schema"]["required_fields"], json!(["severity"]), "{v}");
        assert_eq!(
            v["schema"]["required_only_for"],
            json!({"severity": ["bug", "friction"]}),
            "{v}"
        );
        // One type: every kind requires it, so the card names no kind.
        let out = open_card(BUGS);
        assert!(out.contains("severity* (high|med|low)"), "{out}");
        assert!(card_json(BUGS)["schema"].get("required_only_for").is_none());
    }

    // mutation: the natural verbs of the types shadow no script.
    #[test]
    fn a_script_with_a_natural_verb_name_is_listed_as_shadowed() {
        for (front, shadows) in [(BUGS, true), (LEGACY_BUGS_README, false)] {
            let d = carded(front);
            let scripts = d.path().join("docs/boxes/bugs/bugs/scripts");
            std::fs::create_dir_all(&scripts).unwrap();
            std::fs::write(scripts.join("fix.py"), "\"\"\"Fix it.\"\"\"\n").unwrap();
            std::fs::write(scripts.join("note.py"), "\"\"\"Note.\"\"\"\n").unwrap();
            let out = card_of(&d, false);
            let line = "shadowed scripts, never run: docs/boxes/bugs/bugs/scripts/fix.py\n";
            assert_eq!(out.contains(line), shadows, "{out}");
            assert_eq!(out.contains("- fix: Fix it.\n"), !shadows, "{out}");
            assert!(out.contains("- note: Note.\n"), "{out}");
        }
    }

    #[test]
    fn an_index_is_pointed_to_in_the_open_view() {
        let d = carded(BUGS);
        let scripts = d.path().join("docs/boxes/bugs/bugs/scripts");
        std::fs::create_dir_all(&scripts).unwrap();
        std::fs::write(
            scripts.join("index.md"),
            "- `a.ts`: a. Run: `node a.ts`.\n- `b.sh`: b. Run: `sh b.sh`.\n",
        )
        .unwrap();
        let out = card_of(&d, false);
        assert!(
            out.contains("scripts: 2 listed in docs/boxes/bugs/bugs/scripts/index.md\n"),
            "{out}"
        );
        let v: Value = serde_json::from_str(&card_of(&d, true)).unwrap();
        assert_eq!(
            v["scripts_index"],
            json!({"path": "docs/boxes/bugs/bugs/scripts/index.md", "count": 2})
        );
    }

    /// Put the files `rel` in the collection of [`carded`].
    fn put_files(d: &tempfile::TempDir, rels: &[&str]) {
        for rel in rels {
            let p = d.path().join("docs/boxes/bugs/bugs").join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "x\n").unwrap();
        }
    }

    #[test]
    fn entry_scripts_are_named_in_the_open_view() {
        let d = carded(BUGS);
        put_files(&d, &["files/a/x.py", "files/a/y.sh", "files/b/z.py"]);
        std::fs::create_dir_all(d.path().join("docs/boxes/bugs/bugs/scripts")).unwrap();
        put_files(&d, &["scripts/index.md"]);
        let out = card_of(&d, false);
        // The index of `scripts/` keeps its own line beside this one.
        assert!(
            out.contains(
                "scripts: 0 listed in docs/boxes/bugs/bugs/scripts/index.md\n\
                 scripts: 3 in the files of 2 entries; \
                 `codescout box bugs/bugs show <entry>` prints their paths\n"
            ),
            "{out}"
        );
        let v: Value = serde_json::from_str(&card_of(&d, true)).unwrap();
        assert_eq!(v["entry_scripts"], json!({"count": 3, "entries": 2}));
        assert_eq!(v["schema_version"], json!(2));
    }

    // mutation: read the number of the entry noun from the scripts, or of the path from the entries.
    #[test]
    fn the_entry_and_the_path_each_take_their_own_number() {
        let d = carded(BUGS);
        put_files(&d, &["files/a/x.py"]);
        for (more, count, path) in [
            (None, 1, "its path"),
            (Some("files/a/y.py"), 2, "their paths"),
        ] {
            put_files(&d, more.as_slice());
            let out = card_of(&d, false);
            let line = format!(
                "scripts: {count} in the files of 1 entry; \
                 `codescout box bugs/bugs show <entry>` prints {path}\n"
            );
            assert!(out.contains(&line), "{out}");
        }
    }

    #[test]
    fn a_collection_without_an_index_prints_no_scripts_line() {
        let d = carded(BUGS);
        let out = card_of(&d, false);
        assert!(!out.contains("\nscripts: "), "{out}");
        assert!(card_json(BUGS).get("scripts_index").is_none());
        assert!(card_json(BUGS).get("entry_scripts").is_none());
    }
}
