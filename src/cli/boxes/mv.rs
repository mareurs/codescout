//! `codescout box mv <from> <to> [--apply] [--json]`: move a collection to another box, and
//! repoint every citation of it.
//!
//! A collection is the folder `docs/boxes/<box>/<collection>`, and its key is `<box>-<collection>`.
//! A move to another box changes both, so every citation of the old place stops resolving. The
//! command moves the folder (and its state folder), makes the destination box when it is new,
//! removes the group folders it leaves empty and a generated readme stub from a source box that
//! holds nothing else, and rewrites in
//! the tracked markdown files and in `roles.toml`: the path, the address `<box>/<collection>` and the
//! citation `[[<box>-<collection>]]` (with `:TOKEN`). A frontmatter is never rewritten
//! (the rule of `migrate`): a line of one that names the old place, and a file that is not
//! markdown and names it, are listed `by hand`. So is a line of the body that names another
//! repository (`names_another_repository`): it may cite a same-named collection of that
//! repository, so it is left as it is.
//!
//! Without `--apply` it plans and prints, and writes nothing. With `--apply` it takes the
//! project write lock, refuses unless the checkout is at the tip of the target branch (see
//! [`super::moves::move_allowed`]), plans again, refuses while a path it writes holds uncommitted
//! changes, writes the rewrites first, then moves the folder, so a run that stops is finished by
//! running it again, and appends the move to `docs/boxes/moves.toml`. It commits nothing: it
//! prints the commit line, and refreshes the derived index.

use std::collections::BTreeSet;
use std::path::Path;

use anyhow::{Context, Result};
use serde_json::json;

use super::migrate::{
    commit_line_for, dirty_paths, fields, git, lock, named, refresh_derived, refused,
    remove_empty_tree, Touched,
};
use super::moves::{self, move_id, MoveRecord, MOVES_FILE};
use super::names::{is_root_ledger, STATE_DIR};
use super::roles::ROLES_FILE;
use super::{BoxArgs, Evaluated};
use crate::cli::hot_view::{one_line, Outcome};
use crate::librarian::identity::key::{is_folder_index, Key};
use crate::librarian::lifecycle::address::{parse_target, Address, CollectionPath, Target};
use crate::librarian::lifecycle::collection::resolve;
use crate::librarian::lifecycle::layout::BOXES_DIR;
use crate::librarian::lifecycle::relayout::{rewrite_body, rewrite_citations, BodyRewrite};
use crate::librarian::tools::create_lifecycle::collection_above;

/// The usage of `codescout box mv`, the answer of every spelling of its help.
pub const MV_USAGE: &str = concat!(
    "codescout box mv <from> <to> [--apply] [--json]\n",
    "  Move a collection to another box, and repoint every citation of it.\n",
    "  <from>  a collection: <box>/<collection> (any folder depth: <box>/<group>/<collection>), or\n",
    "          its bare name when one box holds it.\n",
    "  <to>    <box>/<collection> (the collection is renamed), or a box (it keeps its path).\n",
    "  A dry run (the default) lists what would change and writes nothing. --apply writes,\n",
    "  commits nothing, and prints the commit line.\n",
    "--apply appends the move (id, from, to, date) to docs/boxes/moves.toml.\n",
    "It runs only from the tip of the target branch (codescout box target): each commit beyond it\n",
    "is a box commit (paths under docs/boxes/ or .codescout/, and .md files elsewhere when it\n",
    "changes docs/boxes/moves.toml). No target branch, no limit.\n",
    "It moves the folder and its state folder and makes the destination box when it is new.\n",
    "A group folder the move leaves empty is removed. A source box left with only a generated\n",
    "readme stub loses that stub. Other readmes are kept.\n",
    "In the tracked markdown files (not under\n",
    "  .codescout/audit/ or docs/research/data/) and in .codescout/box/roles.toml it rewrites the\n",
    "path docs/boxes/<box>/<collection>, the address <box>/<collection> and the citation\n",
    "[[<box>-<collection>]] (with :TOKEN). A frontmatter is never rewritten: a line of one that\n",
    "names the old place, and a file that is not markdown and names it, are listed by hand.\n",
    "A line that names another repository (the word repository or repo, not led by this, our, my,\n",
    "same or current) is left as it is and listed by hand: it may cite that repository's collection.\n",
    "Refused: a destination that exists, the root ledger, a name box reserves, and (--apply) a path it\n",
    "writes that holds uncommitted changes.\n",
);

/// Files and folders that a rewrite never reads.
const SKIP: [&str; 2] = [".codescout/audit/", "docs/research/data/"];

/// Extensions of the files that are not markdown and are still read, to list a mention by hand.
const READ_FOR_MENTIONS: [&str; 8] = ["rs", "py", "toml", "json", "yml", "yaml", "sh", "txt"];

/// The largest file read for a mention.
// cap-class: NOT_A_CAP — bounds how many bytes of an INPUT file are read for a mention of the old place; a file over it is skipped, no result is shortened and nothing is presented as complete
const MAX_READ: u64 = 2_000_000;

/// How many files a dry run names before it counts the rest.
const SHOWN: usize = 10;

/// Why a line of a frontmatter that names the old place is listed by hand.
pub(super) const IN_FRONTMATTER: &str = "in frontmatter";

/// Whether the call is `codescout box mv`.
pub(super) fn is_mv(args: &BoxArgs) -> bool {
    args.key.as_deref() == Some("mv")
}

/// Run `codescout box mv`.
pub(super) async fn mv_run(args: &BoxArgs, cwd: &Path) -> Evaluated {
    let json = super::wants_json(args);
    let root = match super::project_root(args, cwd) {
        Ok(root) => root,
        Err(e) => {
            let reason = one_line(&e);
            return Evaluated {
                outcome: super::not_done(json, &reason),
                root: None,
                reason,
                written_paths: Vec::new(),
            };
        }
    };
    let words: Vec<String> = args.verb.iter().chain(args.args.iter()).cloned().collect();
    let mut outcome = mv(&root, &words, args.help, json).await;
    outcome.stdout = super::record::commit_line_from(&outcome.stdout, &root, cwd, json);
    let reason = super::refusal_reason(&outcome.stdout);
    Evaluated {
        outcome,
        root: Some(root),
        reason,
        written_paths: Vec::new(),
    }
}

/// The words after `mv`.
#[derive(Debug, Default, PartialEq, Eq)]
struct Options {
    from: Option<String>,
    to: Option<String>,
    apply: bool,
    json: bool,
    help: bool,
}

fn options(words: &[String]) -> Result<Options, String> {
    let mut opts = Options::default();
    for word in words {
        match word.as_str() {
            "--apply" => opts.apply = true,
            "--json" => opts.json = true,
            word if super::is_help_word(word) => opts.help = true,
            other if other.starts_with('-') => return Err(format!("`mv` does not take `{other}`")),
            other if opts.from.is_none() => opts.from = Some(other.to_string()),
            other if opts.to.is_none() => opts.to = Some(other.to_string()),
            other => return Err(format!("`mv` takes two names, and `{other}` is a third")),
        }
    }
    Ok(opts)
}

/// One file the move rewrites.
pub(super) struct Edit {
    pub(super) rel: String,
    text: String,
    pub(super) count: usize,
}

/// What a run would do.
pub(super) struct Plan {
    pub(super) from: Address,
    pub(super) to: Address,
    /// The readme of the destination box, when the box is new.
    pub(super) box_made: Option<String>,
    /// The group folders of the source path that the move leaves empty, deepest first.
    groups_removed: Vec<String>,
    /// The generated readme stub of the source box, when nothing else is left in it.
    box_removed: Option<String>,
    /// The readme kept because it does not match a generated stub.
    box_kept: Option<String>,
    /// The state folder, from and to, when the source has one.
    pub(super) state: Option<(String, String)>,
    pub(super) edits: Vec<Edit>,
    /// A place (`path`, or `path:line` for a line of a frontmatter) and why it is left by hand.
    pub(super) by_hand: Vec<(String, String)>,
}

impl Plan {
    /// The folders and files the apply writes, moves or removes, for the dirty check.
    pub(super) fn touched(&self) -> Touched {
        let mut touched = Touched::default();
        touched.dirs.insert(self.from.dir());
        touched.dirs.insert(self.to.dir());
        touched
            .files
            .extend(self.edits.iter().map(|e| e.rel.clone()));
        touched.files.extend(self.box_made.iter().cloned());
        touched.files.extend(self.box_removed.iter().cloned());
        touched.files.insert(MOVES_FILE.to_string());
        touched
    }
}

/// The readme text of a new box.
fn box_readme(box_key: &str) -> String {
    let mut title = box_key.replace('-', " ");
    if let Some(first) = title.get(..1) {
        title = format!("{}{}", first.to_uppercase(), &title[1..]);
    }
    format!("---\nkind: box\ntitle: {title}\n---\n\n# {title}\n")
}

/// A readme is disposable only if it matches a plain generated box, with no prose
/// or additional frontmatter. Preserve unreadable files and symlinks.
fn is_generated_box_readme(path: &Path, box_key: &str) -> bool {
    let move_stub = box_readme(box_key);
    let default_stub = crate::librarian::lifecycle::relayout::box_readme(box_key, None);
    std::fs::symlink_metadata(path).is_ok_and(|metadata| {
        metadata.is_file()
            && (metadata.len() == move_stub.len() as u64
                || metadata.len() == default_stub.len() as u64)
    }) && std::fs::read_to_string(path).is_ok_and(|text| text == move_stub || text == default_stub)
}

/// The group folders of `from`'s path (below the box folder, deepest first) that hold nothing once
/// the collection has moved out: each holds only the folder on the path (or an emptied group
/// below it). A group the destination lies in is not emptied. The walk stops at the first folder
/// that holds anything else or cannot be read.
fn emptied_groups(root: &Path, from: &Address, to: &Address) -> Vec<String> {
    let path = from.collection.segments();
    let mut removed = Vec::new();
    for n in (1..path.len()).rev() {
        let lands_inside =
            from.box_key == to.box_key && to.collection.segments().starts_with(&path[..n]);
        let group = Address {
            box_key: from.box_key.clone(),
            collection: CollectionPath::new(path[..n].to_vec())
                .expect("a prefix of a non-empty path holds a key"),
        };
        let holds_only_the_path = std::fs::read_dir(root.join(group.dir())).is_ok_and(|entries| {
            entries
                .into_iter()
                .all(|e| e.is_ok_and(|e| e.file_name() == path[n].as_str()))
        });
        if lands_inside || !holds_only_the_path {
            break;
        }
        removed.push(group.dir());
    }
    removed
}

/// The files below the folder `dir`, as paths relative to it with `/`, sorted; none when it cannot
/// be read. A symbolic link is a file: a linked folder is not entered.
pub(super) fn files_below(dir: &Path) -> Vec<String> {
    fn walk(dir: &Path, prefix: &str, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let rel = format!("{prefix}{name}");
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                walk(&entry.path(), &format!("{rel}/"), out);
            } else {
                out.push(rel);
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, "", &mut out);
    out.sort();
    out
}

/// Whether `source` and `target` are two regular files of the same bytes, so a folder that moves
/// into a folder that holds its file may keep one copy. A symbolic link is never one.
pub(super) fn same_file(source: &Path, target: &Path) -> bool {
    let regular = |p: &Path| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_file());
    regular(source)
        && regular(target)
        && matches!(
            (std::fs::read(source), std::fs::read(target)),
            (Ok(a), Ok(b)) if a == b
        )
}

/// The refusal of a move of the folder `from` into the folder `to` that exists, when a file is
/// in both with other bytes (each named by its path in `to`).
fn refuse_shared_files(root: &Path, from: &str, to: &str) -> Result<(), String> {
    let theirs: BTreeSet<String> = files_below(&root.join(to)).into_iter().collect();
    let both: Vec<String> = files_below(&root.join(from))
        .into_iter()
        .filter(|f| theirs.contains(f))
        .filter(|f| !same_file(&root.join(from).join(f), &root.join(to).join(f)))
        .map(|f| format!("{to}/{f}"))
        .collect();
    if both.is_empty() {
        return Ok(());
    }
    Err(format!(
        "{} file(s) of {from} are in {to} too: {}; rename or remove one side, then run it again",
        both.len(),
        named(&both)
    ))
}

/// Move the folder `from` to `to` (both relative to `root`): one rename when `to` is not there,
/// else file by file into it in name order, the collection's readme (any case) last (a file already
/// there is never overwritten; one of the same bytes stays, and the copy in `from` goes), and the
/// folders of `from` it empties go.
fn move_folder(root: &Path, from: &str, to: &str) -> Result<()> {
    let (source, target) = (root.join(from), root.join(to));
    if !target.exists() {
        return std::fs::rename(&source, &target)
            .with_context(|| format!("cannot move {from} to {to}"));
    }
    // The readme goes last: a move that stops part way leaves the collection at its old address,
    // so a re-run finds it and moves the rest.
    let (readme, mut files): (Vec<String>, Vec<String>) = files_below(&source)
        .into_iter()
        .partition(|f| !f.contains('/') && is_folder_index(f));
    files.extend(readme);
    for rel in files {
        let dest = target.join(&rel);
        if std::fs::symlink_metadata(&dest).is_ok() {
            if same_file(&source.join(&rel), &dest) {
                std::fs::remove_file(source.join(&rel))
                    .with_context(|| format!("cannot remove {from}/{rel}"))?;
                continue;
            }
            anyhow::bail!("{to}/{rel} exists: it is not overwritten");
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).with_context(|| format!("cannot make {to}/{rel}"))?;
        }
        std::fs::rename(source.join(&rel), &dest)
            .with_context(|| format!("cannot move {from}/{rel} to {to}/{rel}"))?;
    }
    remove_empty_tree(&source);
    Ok(())
}

/// Old and new texts, each pair one rewrite.
type Pairs = Vec<(String, String)>;

/// What a move from `from` to `to` rewrites: the path and the address, and the readme key when it
/// changes.
fn rewrite_pairs(from: &Address, to: &Address) -> (Pairs, Pairs) {
    let paths = vec![(from.dir(), to.dir()), (from.to_string(), to.to_string())];
    let keys = if from.readme_key() == to.readme_key() {
        Vec::new()
    } else {
        vec![(from.readme_key().to_string(), to.readme_key().to_string())]
    };
    (paths, keys)
}

/// Whether `text` names the place of `from` in a way a move to `to` rewrites or lists by hand.
pub(super) fn mentions(text: &str, from: &Address, to: &Address) -> bool {
    let (paths, keys) = rewrite_pairs(from, to);
    let found = rewrite_body(text, &paths, &keys);
    found.count > 0 || !found.frontmatter_lines.is_empty()
}

/// Read the call and the checkout into a plan, or the one-line reason it cannot be one.
fn plan(root: &Path, from_arg: &str, to_arg: &str) -> Result<Plan, String> {
    plan_scoped(root, from_arg, to_arg, None)
}

/// [`plan`], or with `scope` the plan of a replay (`box relayout`): it reads only the files of
/// `scope` for a mention, and a destination that exists takes the files of the source one by one,
/// refused when a file is on both sides.
pub(super) fn plan_scoped(
    root: &Path,
    from_arg: &str,
    to_arg: &str,
    scope: Option<&BTreeSet<String>>,
) -> Result<Plan, String> {
    let from = resolve(root, from_arg).map_err(|e| format!("{from_arg}: {e}"))?;
    let to = match parse_target(to_arg)? {
        Target::Address(address) => address,
        Target::Bare(box_key) => Address {
            box_key,
            collection: from.collection.clone(),
        },
    };
    if from == to {
        return Err(format!("{from} is already there: nothing to move"));
    }
    if is_root_ledger(&from) || is_root_ledger(&to) {
        return Err("the root ledger stays where it is".to_string());
    }
    // A reserved word names no box, group or collection: `codescout box <name>` would read it as
    // a command.
    for name in to.segments().into_iter().map(Key::as_str) {
        if super::new::RESERVED_KEYS.contains(&name) {
            return Err(format!("{name} is a word box reserves: use another name"));
        }
    }
    let into_existing = root.join(to.dir()).exists();
    if into_existing && scope.is_none() {
        return Err(format!("{} exists: it is not overwritten", to.dir()));
    }
    if into_existing {
        refuse_shared_files(root, &from.dir(), &to.dir())?;
    }
    // A folder is a collection or a group, never both: nothing moves below a readme.
    if let Some(parent) = collection_above(root, &to) {
        return Err(format!(
            "{} is the collection {parent}: a folder is a collection or a group, never both; \
             give {to} a folder beside it",
            parent.dir()
        ));
    }
    // The readme key is the box and the path joined by `-`, so `a/b-c` and `a/b/c` share one.
    // The source keeps its own key through a move into or out of a group, and is not a holder.
    if let Some(refusal) = super::new::readme_key_refusal(root, &to, Some(&from)) {
        return Err(refusal);
    }
    let box_dir = |b: &Address| format!("{BOXES_DIR}/{}", b.box_key);
    let readme = |b: &Address| format!("{}/readme.md", box_dir(b));
    let same_box = from.box_key == to.box_key;
    let box_made = (!same_box && !root.join(readme(&to)).is_file()).then(|| readme(&to));
    let groups_removed = emptied_groups(root, &from, &to);
    let source_readme = readme(&from);
    let source_path = root.join(&source_readme);
    // The folder directly in the box that the move leaves empty: the moved collection itself,
    // or the outermost group when every group up to it is emptied.
    let top_goes = groups_removed.len() + 1 == from.collection.segments().len();
    let source_is_empty_after_move = !same_box
        && source_path.is_file()
        && std::fs::read_dir(root.join(box_dir(&from))).is_ok_and(|mut entries| {
            entries.all(|entry| {
                entry.is_ok_and(|entry| {
                    let name = entry.file_name();
                    name == "readme.md"
                        || name == "__pycache__"
                        || (top_goes && name == from.collection.segments()[0].as_str())
                })
            })
        });
    let (mut box_removed, mut box_kept) = (None, None);
    if source_is_empty_after_move {
        if is_generated_box_readme(&source_path, from.box_key.as_str()) {
            box_removed = Some(source_readme);
        } else {
            box_kept = Some(source_readme);
        }
    }
    let state_from = format!("{STATE_DIR}/{}/{}", from.box_key, from.collection);
    let state_to = format!("{STATE_DIR}/{}/{}", to.box_key, to.collection);
    let state = root
        .join(&state_from)
        .is_dir()
        .then_some((state_from, state_to));
    if let Some((from_state, to_state)) = &state {
        if root.join(to_state).exists() {
            if scope.is_none() {
                return Err(format!("{to_state} exists: it is not overwritten"));
            }
            refuse_shared_files(root, from_state, to_state)?;
        }
    }

    let (paths, keys) = rewrite_pairs(&from, &to);
    let mut edits = Vec::new();
    let mut by_hand = Vec::new();
    let read: Vec<String> = match scope {
        Some(scope) => scope.iter().cloned().collect(),
        None => {
            let listed = git(root, &["ls-files", "-z"]).map_err(|e| one_line(&e))?;
            fields(&listed).into_iter().flatten().collect()
        }
    };
    for path in read {
        if SKIP.iter().any(|s| path.starts_with(s)) {
            continue;
        }
        let markdown = path.ends_with(".md");
        let roles = path == ROLES_FILE;
        let ext = path.rsplit_once('.').map_or("", |(_, e)| e);
        if !markdown && !roles && !READ_FOR_MENTIONS.contains(&ext) {
            continue;
        }
        let full = root.join(&path);
        let small = std::fs::metadata(&full).is_ok_and(|m| m.is_file() && m.len() <= MAX_READ);
        let Some(text) = small.then(|| std::fs::read_to_string(&full).ok()).flatten() else {
            continue;
        };
        let mut found = rewrite_body(&text, &paths, &keys);
        if markdown {
            for line in &found.frontmatter_lines {
                by_hand.push((format!("{path}:{line}"), IN_FRONTMATTER.to_string()));
            }
            let foreign = keep_foreign_lines(&text, &mut found, &paths, &keys);
            for line in foreign {
                by_hand.push((
                    format!("{path}:{line}"),
                    "names another repository; left as it is".to_string(),
                ));
            }
            if found.count > 0 {
                edits.push(Edit {
                    rel: path,
                    text: found.text,
                    count: found.count,
                });
            }
        } else if roles {
            if found.count > 0 || !found.frontmatter_lines.is_empty() {
                // A roles file has no frontmatter: the whole text is the body.
                edits.push(Edit {
                    rel: path,
                    text: found.text,
                    count: found.count.max(found.frontmatter_lines.len()),
                });
            }
        } else if found.count > 0 || !found.frontmatter_lines.is_empty() {
            by_hand.push((
                path,
                "names the old place; not markdown, not rewritten".to_string(),
            ));
        }
    }
    by_hand.sort();
    Ok(Plan {
        from,
        to,
        box_made,
        groups_removed,
        box_removed,
        box_kept,
        state,
        edits,
        by_hand,
    })
}

/// Words that name a repository.
const REPOSITORY_WORDS: [&str; 3] = ["repository", "repositories", "repo"];

/// Words that, right before one of those, make it this repository.
const OWN_WORDS: [&str; 5] = ["this", "our", "my", "same", "current"];

/// Whether a line speaks of another repository: it holds the word `repository`, `repositories` or
/// `repo` (the whole word, not a part of a path or a name such as `repo-name` or `repo.md`) that
/// `this`, `our`, `my`, `the same` or `current` does not lead. A text signal, so it can be wrong:
/// a wrong guess leaves a line for a hand edit and says so, where a wrong rewrite would not.
fn names_another_repository(line: &str) -> bool {
    let mut words: Vec<(usize, usize)> = Vec::new();
    let mut start = None;
    for (at, c) in line.char_indices() {
        match (c.is_alphanumeric(), start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                words.push((from, at));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(from) = start {
        words.push((from, line.len()));
    }
    words.iter().enumerate().any(|(i, &(from, to))| {
        if !REPOSITORY_WORDS.contains(&line[from..to].to_lowercase().as_str()) {
            return false;
        }
        // Part of a path or a name: `a/repo`, `repo-name`, `repo_x`, `repo.md`, `x.repo`.
        let before = line[..from].chars().next_back();
        let mut after = line[to..].chars();
        let joined_after = match after.next() {
            Some('/' | '_' | '-') => true,
            Some('.') => after.next().is_some_and(char::is_alphanumeric),
            _ => false,
        };
        if joined_after || matches!(before, Some('/' | '.' | '_' | '-')) {
            return false;
        }
        // `this repository`: the word before, with only blanks between.
        let own = i > 0
            && line[words[i - 1].1..from].trim().is_empty()
            && OWN_WORDS.contains(&line[words[i - 1].0..words[i - 1].1].to_lowercase().as_str());
        !own
    })
}

/// Put back, in `found`, every line that changed and that names another repository, and give the
/// 1-based numbers of those lines. Such a line cites a same-named collection of that repository,
/// and a rewrite would make the citation false.
fn keep_foreign_lines(
    original: &str,
    found: &mut BodyRewrite,
    paths: &[(String, String)],
    keys: &[(String, String)],
) -> Vec<usize> {
    let (mut kept, mut undone, mut foreign) = (String::new(), 0, Vec::new());
    // A rewrite replaces words inside a line, so the two texts have the same lines.
    for (i, (old, new)) in original
        .split_inclusive('\n')
        .zip(found.text.split_inclusive('\n'))
        .enumerate()
    {
        if old != new && names_another_repository(old) {
            kept.push_str(old);
            undone += rewrite_citations(old, paths, keys).1;
            foreign.push(i + 1);
        } else {
            kept.push_str(new);
        }
    }
    found.text = kept;
    found.count -= undone;
    foreign
}

/// Write the plan: the rewrites first (a rerun finds them done), then the moves.
pub(super) fn apply(root: &Path, plan: &Plan) -> Result<()> {
    for edit in &plan.edits {
        std::fs::write(root.join(&edit.rel), &edit.text)
            .with_context(|| format!("cannot write {}", edit.rel))?;
    }
    let target = root.join(plan.to.dir());
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).context("cannot make the destination box folder")?;
    }
    if let Some(readme) = &plan.box_made {
        std::fs::write(root.join(readme), box_readme(plan.to.box_key.as_str()))
            .with_context(|| format!("cannot write {readme}"))?;
    }
    move_folder(root, &plan.from.dir(), &plan.to.dir())?;
    if let Some((from, to)) = &plan.state {
        if let Some(parent) = root.join(to).parent() {
            std::fs::create_dir_all(parent).context("cannot make the state folder")?;
        }
        move_folder(root, from, to)?;
    }
    // `remove_dir` takes an empty folder only: a group that gained a file since the plan stays.
    for group in &plan.groups_removed {
        let _ = std::fs::remove_dir(root.join(group));
    }
    if let Some(readme) = &plan.box_removed {
        std::fs::remove_file(root.join(readme))
            .with_context(|| format!("cannot remove {readme}"))?;
        let _ = std::fs::remove_dir(root.join(format!("{BOXES_DIR}/{}", plan.from.box_key)));
    }
    Ok(())
}

/// `codescout box mv` in the checkout `root`, with the words after `mv`.
pub(super) async fn mv(root: &Path, words: &[String], help: bool, json: bool) -> Outcome {
    let opts = match options(words) {
        Ok(opts) => opts,
        Err(why) => {
            return super::not_done(
                json,
                &format!("{why}; usage: codescout box mv <from> <to> [--apply] [--json]"),
            )
        }
    };
    let json = json || opts.json;
    if help || opts.help {
        return Outcome {
            code: 0,
            stdout: super::help_stdout(json, MV_USAGE.to_string()),
        };
    }
    let (Some(from), Some(to)) = (opts.from.as_deref(), opts.to.as_deref()) else {
        return super::not_done(
            json,
            "`mv` takes two names; usage: codescout box mv <from> <to> [--apply] [--json]",
        );
    };
    let planned = match plan(root, from, to) {
        Ok(planned) => planned,
        Err(why) => return super::not_done(json, &why),
    };
    if !opts.apply {
        return render(json, &planned, None);
    }
    let _guard = match lock(root, "box mv").await {
        Ok(guard) => guard,
        Err(e) => return super::not_done(json, &one_line(&e)),
    };
    // A move is made from the tip of the target branch: a branch that carries code would carry
    // the move into the target's history out of step with the code.
    match moves::move_allowed(root) {
        Ok(Ok(())) => {}
        Ok(Err(why)) => return super::not_done(json, &why),
        Err(e) => return super::not_done(json, &one_line(&e)),
    }
    // A map that does not parse stays as it is, so it is refused before anything moves. The new
    // record's index is the count of the records before it.
    let index = match moves::read_map(root) {
        Ok(recs) => recs.len(),
        Err(e) => return super::not_done(json, &one_line(&e)),
    };
    // The lock is held: plan again, so the plan is of the files as they stand now.
    let planned = match plan(root, from, to) {
        Ok(planned) => planned,
        Err(why) => return super::not_done(json, &why),
    };
    let touched = planned.touched();
    match dirty_paths(root) {
        Ok(dirty) => {
            let held: Vec<String> = dirty
                .into_iter()
                .filter(|p| {
                    touched.files.contains(p)
                        || touched
                            .dirs
                            .iter()
                            .any(|d| p == d || p.starts_with(&format!("{d}/")))
                })
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            if !held.is_empty() {
                return refused(
                    json,
                    &format!(
                        "{} path(s) this run writes hold uncommitted changes: {}; commit or stash them, then run it again",
                        held.len(),
                        named(&held)
                    ),
                    &[],
                );
            }
        }
        Err(e) => return super::not_done(json, &one_line(&e)),
    }
    if let Err(e) = apply(root, &planned) {
        let reason = format!("{e:#}");
        let stdout = if json {
            format!("{}\n", json!({"done": false, "failed": reason}))
        } else {
            format!("failed: {reason}\nwhat was written stays; run codescout box mv again: it takes up where this run stopped\n")
        };
        return Outcome { code: 1, stdout };
    }
    let date = chrono::Utc::now().date_naive();
    let (from, to) = (planned.from.to_string(), planned.to.to_string());
    let record = MoveRecord {
        id: move_id(index, &from, &to, date),
        from,
        to,
        date,
    };
    if let Err(e) = moves::append_move(root, &record) {
        let reason = format!("{e:#}");
        let stdout = if json {
            format!("{}\n", json!({"done": false, "failed": reason}))
        } else {
            format!("failed: the move is done, and {MOVES_FILE} has no record of it: {reason}\nadd this record by hand:\n[[move]]\nid = \"{}\"\nfrom = \"{}\"\nto = \"{}\"\ndate = \"{}\"\n", record.id, record.from, record.to, record.date)
        };
        return Outcome { code: 1, stdout };
    }
    let derived = refresh_derived(root).await;
    let message = format!(
        "git commit -m 'docs(boxes): move {} to {}' --",
        planned.from, planned.to
    );
    let commit = commit_line_for(root, &touched, &message, false);
    render(json, &planned, Some((derived, commit)))
}

fn render(
    json: bool,
    plan: &Plan,
    applied: Option<(Option<String>, Result<String, String>)>,
) -> Outcome {
    let citations: usize = plan.edits.iter().map(|e| e.count).sum();
    let summary = {
        let stats = format!(
            "{} -> {}: {} file(s) rewritten ({citations} citation(s)), {} by hand",
            plan.from,
            plan.to,
            plan.edits.len(),
            plan.by_hand.len()
        );
        match &applied {
            Some(_) => format!("{stats}; applied, nothing committed"),
            None => format!("{stats}; a dry run, nothing written: run it again with --apply"),
        }
    };
    if json {
        let (derived, commit) = match &applied {
            Some((d, c)) => (
                d.clone(),
                Some(c.clone().unwrap_or_else(|why| format!("by hand: {why}"))),
            ),
            None => (None, None),
        };
        let v = json!({
            "from": plan.from.to_string(),
            "to": plan.to.to_string(),
            "move": {"from": plan.from.dir(), "to": plan.to.dir()},
            "state": plan.state.as_ref().map(|(f, t)| json!({"from": f, "to": t})),
            "box_made": plan.box_made,
            "groups_removed": plan.groups_removed,
            "box_removed": plan.box_removed,
            "box_kept": plan.box_kept,
            "rewrites": plan.edits.iter().map(|e| json!({"path": e.rel, "citations": e.count})).collect::<Vec<_>>(),
            "by_hand": plan.by_hand.iter().map(|(p, r)| json!({"path": p, "reason": r})).collect::<Vec<_>>(),
            "summary": summary,
            "applied": applied.is_some(),
            "derived_index": derived,
            "commit": commit,
        });
        return Outcome {
            code: 0,
            stdout: format!("{v}\n"),
        };
    }
    let mut out = format!("move {} -> {}\n", plan.from.dir(), plan.to.dir());
    if let Some((from, to)) = &plan.state {
        out.push_str(&format!("move {from} -> {to}\n"));
    }
    if let Some(readme) = &plan.box_made {
        out.push_str(&format!("box {readme}: made\n"));
    }
    for group in &plan.groups_removed {
        out.push_str(&format!("group {group}: empty folder removed\n"));
    }
    if let Some(readme) = &plan.box_removed {
        out.push_str(&format!("box {readme}: generated stub removed\n"));
    }
    if let Some(readme) = &plan.box_kept {
        out.push_str(&format!("box {readme}: kept\n"));
    }
    for edit in plan.edits.iter().take(SHOWN) {
        out.push_str(&format!(
            "rewrite {}: {} citation(s)\n",
            edit.rel, edit.count
        ));
    }
    if plan.edits.len() > SHOWN {
        out.push_str(&format!(
            "rewrite and {} more file(s); --json lists them all\n",
            plan.edits.len() - SHOWN
        ));
    }
    for (path, reason) in plan.by_hand.iter().take(SHOWN) {
        out.push_str(&format!("by hand {path}: {reason}\n"));
    }
    if plan.by_hand.len() > SHOWN {
        out.push_str(&format!(
            "by hand and {} more; --json lists them all\n",
            plan.by_hand.len() - SHOWN
        ));
    }
    out.push_str(&format!("summary: {summary}\n"));
    if let Some((derived, commit)) = applied {
        if let Some(derived) = derived {
            out.push_str(&format!("derived index: {derived}\n"));
        }
        match commit {
            Ok(line) => out.push_str(&format!("commit: {line}\n")),
            Err(why) => out.push_str(&format!("commit: by hand: {why}\n")),
        }
    }
    Outcome {
        code: 0,
        stdout: out,
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::target;
    use super::*;

    // mutation: `options` reads a literal `--help` and not `super::is_help_word`, and `-h` is lost.
    #[test]
    fn options_read_both_help_words() {
        for word in ["--help", "-h"] {
            assert!(options(&[word.to_string()]).unwrap().help, "{word}");
        }
    }

    fn sh(root: &Path, args: &[&str]) {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(root)
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    pub(in crate::cli::boxes) fn put(root: &Path, rel: &str, text: &str) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// A repository with the box `runtime` (the collections `recon` and, when asked, `probes`),
    /// the box `quality`, citations of `runtime/recon` in every shape the move treats, committed.
    fn fixture(second_collection: bool) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let r = dir.path();
        sh(r, &["init", "-q"]);
        fill(r, second_collection);
        sh(r, &["add", "-A"]);
        sh(r, &["commit", "-q", "-m", "fixture"]);
        dir
    }

    /// The files of [`fixture`] in the repository `r`, written and not committed.
    pub(in crate::cli::boxes) fn fill(r: &Path, second_collection: bool) {
        put(
            r,
            "docs/boxes/runtime/readme.md",
            "---\nkind: box\ntitle: Runtime\n---\n\n# Runtime\n",
        );
        put(
            r,
            "docs/boxes/runtime/recon/readme.md",
            "---\nkind: collection\ntitle: Recon\n---\n",
        );
        put(
            r,
            "docs/boxes/runtime/recon/e1.md",
            "---\nkind: entry\ntitle: One\nrelated: '[[runtime-recon:R-2]]'\n---\n\nSee [[runtime-recon:R-2]] and docs/boxes/runtime/recon/e2.md.\n",
        );
        put(
            r,
            "docs/boxes/runtime/recon/e2.md",
            "---\nkind: entry\ntitle: Two\n---\n\nbody\n",
        );
        if second_collection {
            put(
                r,
                "docs/boxes/runtime/probes/readme.md",
                "---\nkind: collection\ntitle: Probes\n---\n",
            );
        }
        put(
            r,
            "docs/boxes/quality/readme.md",
            "---\nkind: box\ntitle: Quality\n---\n",
        );
        put(
            r,
            "docs/boxes/quality/bugs/readme.md",
            "---\nkind: collection\ntitle: Bugs\n---\n",
        );
        put(
            r,
            "docs/boxes/quality/bugs/b1.md",
            "---\nkind: entry\ntitle: B\n---\n\nCites [[runtime-recon:R-1]], [[runtime-recon]], and runtime/recon. Not [[runtime-recon-extra]].\n",
        );
        put(
            r,
            ".codescout/box/roles.toml",
            "[roles]\nrecon = \"runtime/recon\"\n",
        );
        put(
            r,
            "src/x.rs",
            "const P: &str = \"docs/boxes/runtime/recon\";\n",
        );
        put(
            r,
            "CLAUDE.md",
            "See [[runtime-recon]], runtime/recon and [[runtime-probes]], runtime/probes.\n",
        );
        put(r, ".codescout/audit/log.md", "docs/boxes/runtime/recon\n");
        put(r, ".codescout/box/state/runtime/recon/state.json", "{}");
    }

    /// [`fixture`] in a repository whose `origin/HEAD` names the branch `dev` (the target), with
    /// the local `dev` at the committed fixture, and the checkout on `main`.
    fn on_target(second_collection: bool) -> target::tests::Fixture {
        let f = target::tests::fixture(true, true, None);
        fill(f.t.repo.path(), second_collection);
        f.t.g(&["add", "-A"]);
        f.t.g(&["commit", "-q", "-m", "layout"]);
        f.t.g(&["branch", "-f", "dev", "HEAD"]);
        f
    }

    /// Commit everything in `r` (the commit line of a move, by hand).
    pub(in crate::cli::boxes) fn commit_all(r: &Path, message: &str) {
        sh(r, &["add", "-A"]);
        sh(r, &["commit", "-q", "-m", message]);
    }

    fn records(r: &Path) -> Vec<MoveRecord> {
        moves::parse_moves(&read(r, MOVES_FILE)).unwrap()
    }

    async fn run(root: &Path, words: &[&str]) -> Outcome {
        let words: Vec<String> = words.iter().map(|w| w.to_string()).collect();
        mv(root, &words, false, false).await
    }

    pub(in crate::cli::boxes) fn read(root: &Path, rel: &str) -> String {
        std::fs::read_to_string(root.join(rel)).unwrap()
    }

    // mutation: the dry run writes, or it skips a kind of citation, or it rewrites a frontmatter.
    #[tokio::test]
    async fn a_dry_run_names_every_rewrite_and_writes_nothing() {
        let dir = fixture(true);
        let r = dir.path();
        let before = read(r, "docs/boxes/quality/bugs/b1.md");
        let out = run(r, &["recon", "codescout"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        let s = &out.stdout;
        assert!(
            s.contains("move docs/boxes/runtime/recon -> docs/boxes/codescout/recon"),
            "{s}"
        );
        assert!(
            s.contains("box docs/boxes/codescout/readme.md: made"),
            "{s}"
        );
        assert!(!s.contains("removed"), "runtime still holds probes: {s}");
        assert!(
            s.contains("rewrite docs/boxes/quality/bugs/b1.md: 3 citation(s)"),
            "{s}"
        );
        assert!(
            s.contains("rewrite .codescout/box/roles.toml: 1 citation(s)"),
            "{s}"
        );
        assert!(
            s.contains("by hand docs/boxes/runtime/recon/e1.md:4: in frontmatter"),
            "{s}"
        );
        assert!(s.contains("by hand src/x.rs: names the old place"), "{s}");
        assert!(!s.contains("audit"), "an audit log is never read: {s}");
        assert!(s.contains("a dry run, nothing written"), "{s}");
        assert_eq!(read(r, "docs/boxes/quality/bugs/b1.md"), before);
        assert!(r.join("docs/boxes/runtime/recon/e1.md").is_file());
        assert!(!r.join("docs/boxes/codescout").exists());
    }

    // mutation: the signal reads a part of a name (`repo-name`), or reads `this repository` as another.
    #[test]
    fn a_line_names_another_repository_by_the_whole_word_only() {
        for (line, foreign) in [
            (
                "The external consumer repository solved it with `runtime/recon`.",
                true,
            ),
            ("Other repositories keep `runtime/recon` too.", true),
            ("The repo has `runtime/recon`.", true),
            ("The same repo, `runtime/recon`.", false),
            ("This repository's `runtime/recon`.", false),
            ("our repository holds runtime/recon", false),
            (
                "See docs/repo/x.md and repo-name.md and a_repo and x.repo",
                false,
            ),
            ("repo.md cites runtime/recon", false),
            ("a line with no such word: runtime/recon", false),
            ("a repository-wide rule", false),
        ] {
            assert_eq!(names_another_repository(line), foreign, "{line}");
        }
    }

    // mutation: a line about another repository is rewritten, or listed without being kept, or
    // a line about this one is left.
    #[tokio::test]
    async fn a_citation_in_a_line_about_another_repository_is_left_and_listed() {
        let dir = fixture(true);
        let r = dir.path();
        let text = "---\nkind: entry\ntitle: C\n---\n\nThis repository keeps runtime/recon.\nThe external consumer repository solved it with a box, `runtime/recon`, and [[runtime-recon]].\nAnd runtime/recon again.\n";
        put(r, "docs/boxes/quality/bugs/c1.md", text);
        sh(r, &["add", "-A"]);
        sh(r, &["commit", "-q", "-m", "c1"]);
        let dry = run(r, &["recon", "codescout"]).await;
        let s = &dry.stdout;
        assert!(
            s.contains("rewrite docs/boxes/quality/bugs/c1.md: 2 citation(s)"),
            "{s}"
        );
        assert!(
            s.contains(
                "by hand docs/boxes/quality/bugs/c1.md:7: names another repository; left as it is"
            ),
            "{s}"
        );
        assert_eq!(read(r, "docs/boxes/quality/bugs/c1.md"), text, "dry run");
        let words: Vec<String> = ["recon", "codescout", "--apply"]
            .iter()
            .map(|w| w.to_string())
            .collect();
        let applied = mv(r, &words, false, false).await;
        assert_eq!(applied.code, 0, "{}", applied.stdout);
        let after = read(r, "docs/boxes/quality/bugs/c1.md");
        let lines: Vec<&str> = after.lines().collect();
        assert_eq!(lines[5], "This repository keeps codescout/recon.");
        assert_eq!(
            lines[6],
            "The external consumer repository solved it with a box, `runtime/recon`, and [[runtime-recon]]."
        );
        assert_eq!(lines[7], "And codescout/recon again.");
    }

    // mutation: a citation is rewritten past its token (`runtime-recon-extra`), the roles file is left, or
    // the folder, the state folder or the box readme do not move.
    #[tokio::test]
    async fn apply_moves_the_folder_and_the_state_and_repoints_citations() {
        let dir = fixture(false);
        let r = dir.path();
        let out = run(r, &["runtime/recon", "codescout", "--apply"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(r.join("docs/boxes/codescout/recon/e2.md").is_file());
        assert!(!r.join("docs/boxes/runtime/recon").exists());
        assert!(r.join("docs/boxes/codescout/readme.md").is_file());
        assert!(
            !r.join("docs/boxes/runtime").exists(),
            "runtime held nothing else: its readme goes"
        );
        assert!(r
            .join(".codescout/box/state/codescout/recon/state.json")
            .is_file());
        assert_eq!(
            read(r, "docs/boxes/quality/bugs/b1.md"),
            "---\nkind: entry\ntitle: B\n---\n\nCites [[codescout-recon:R-1]], [[codescout-recon]], and codescout/recon. Not [[runtime-recon-extra]].\n"
        );
        assert_eq!(
            read(r, ".codescout/box/roles.toml"),
            "[roles]\nrecon = \"codescout/recon\"\n"
        );
        let e1 = read(r, "docs/boxes/codescout/recon/e1.md");
        assert!(
            e1.contains("related: '[[runtime-recon:R-2]]'"),
            "a frontmatter stays: {e1}"
        );
        assert!(
            e1.contains("See [[codescout-recon:R-2]] and docs/boxes/codescout/recon/e2.md."),
            "{e1}"
        );
        assert_eq!(
            read(r, "src/x.rs"),
            "const P: &str = \"docs/boxes/runtime/recon\";\n"
        );
        assert!(out.stdout.contains("commit: "), "{}", out.stdout);
        assert!(
            out.stdout
                .contains("docs(boxes): move runtime/recon to codescout/recon"),
            "{}",
            out.stdout
        );
    }

    #[tokio::test]
    async fn the_printed_stage_command_includes_the_old_collection_and_box_readme() {
        let dir = fixture(false);
        let r = dir.path();
        put(r, "src/x.rs", "// Unrelated working-tree change.\n");
        let out = run(r, &["runtime/recon", "codescout", "--apply"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        let commit = out
            .stdout
            .lines()
            .find_map(|line| line.strip_prefix("commit: "))
            .unwrap_or_else(|| panic!("{}", out.stdout));
        let (stage, _) = commit
            .split_once(" && ")
            .unwrap_or_else(|| panic!("{commit}"));
        let staged = std::process::Command::new("sh")
            .args(["-c", stage])
            .current_dir(r)
            .output()
            .unwrap();
        assert!(
            staged.status.success(),
            "{stage}: {}",
            String::from_utf8_lossy(&staged.stderr)
        );

        let paths = git(r, &["diff", "--cached", "--no-renames", "--name-only"]).unwrap();
        assert_eq!(
            String::from_utf8(paths)
                .unwrap()
                .lines()
                .collect::<Vec<_>>(),
            [
                ".codescout/box/roles.toml",
                "CLAUDE.md",
                "docs/boxes/codescout/readme.md",
                "docs/boxes/codescout/recon/e1.md",
                "docs/boxes/codescout/recon/e2.md",
                "docs/boxes/codescout/recon/readme.md",
                "docs/boxes/moves.toml",
                "docs/boxes/quality/bugs/b1.md",
                "docs/boxes/runtime/readme.md",
                "docs/boxes/runtime/recon/e1.md",
                "docs/boxes/runtime/recon/e2.md",
                "docs/boxes/runtime/recon/readme.md",
            ]
        );
    }

    // mutation: the box readme of the source is removed although another collection stays in it.
    #[tokio::test]
    async fn a_box_that_keeps_another_collection_keeps_its_readme() {
        let dir = fixture(true);
        let r = dir.path();
        let out = run(r, &["recon", "codescout/log", "--apply"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(r.join("docs/boxes/runtime/readme.md").is_file());
        assert!(r.join("docs/boxes/runtime/probes/readme.md").is_file());
        assert!(r.join("docs/boxes/codescout/log/e1.md").is_file());
        assert!(read(r, "docs/boxes/quality/bugs/b1.md").contains("[[codescout-log:R-1]]"));
    }

    // mutation: the group folder of the moved collection counts as the moved collection, so a box
    // that still holds a sibling collection in the group loses its readme.
    #[tokio::test]
    async fn a_box_that_keeps_a_sibling_in_the_group_keeps_its_readme() {
        let dir = fixture(false);
        let r = dir.path();
        std::fs::remove_dir_all(r.join("docs/boxes/runtime/recon")).unwrap();
        for name in ["cm", "cl"] {
            put(
                r,
                &format!("docs/boxes/runtime/evals/{name}/readme.md"),
                "---\nkind: collection\ntitle: C\n---\n",
            );
        }
        sh(r, &["add", "-A"]);
        sh(r, &["commit", "-qm", "a group of two"]);
        let out = run(r, &["runtime/evals/cm", "codescout", "--apply"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(r.join("docs/boxes/codescout/evals/cm/readme.md").is_file());
        assert!(r.join("docs/boxes/runtime/evals/cl/readme.md").is_file());
        assert!(
            r.join("docs/boxes/runtime/readme.md").is_file(),
            "the box still holds a collection: its readme stays"
        );
        assert!(!out.stdout.contains("removed"), "{}", out.stdout);
    }

    // The folder of the only collection of a group is empty after the move and is removed; the box
    // then holds nothing but its generated readme, which goes too.
    #[tokio::test]
    async fn moving_the_only_collection_of_a_group_removes_the_group_and_the_box_stub() {
        let dir = fixture(false);
        let r = dir.path();
        std::fs::remove_dir_all(r.join("docs/boxes/runtime/recon")).unwrap();
        put(
            r,
            "docs/boxes/runtime/evals/cm/readme.md",
            "---\nkind: collection\ntitle: C\n---\n",
        );
        sh(r, &["add", "-A"]);
        sh(r, &["commit", "-qm", "a group of one"]);
        let dry = run(r, &["runtime/evals/cm", "codescout"]).await;
        assert_eq!(dry.code, 0, "{}", dry.stdout);
        assert!(
            dry.stdout
                .contains("group docs/boxes/runtime/evals: empty folder removed"),
            "{}",
            dry.stdout
        );
        assert!(
            dry.stdout
                .contains("box docs/boxes/runtime/readme.md: generated stub removed"),
            "{}",
            dry.stdout
        );
        let out = run(r, &["runtime/evals/cm", "codescout", "--apply"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(r.join("docs/boxes/codescout/evals/cm/readme.md").is_file());
        assert!(
            !r.join("docs/boxes/runtime").exists(),
            "the group folder and the generated box readme are gone"
        );
    }

    // A box that holds another collection beside the emptied group keeps its readme.
    #[tokio::test]
    async fn an_emptied_group_goes_and_a_box_with_other_content_stays() {
        let dir = fixture(true);
        let r = dir.path();
        std::fs::remove_dir_all(r.join("docs/boxes/runtime/recon")).unwrap();
        put(
            r,
            "docs/boxes/runtime/evals/cm/readme.md",
            "---\nkind: collection\ntitle: C\n---\n",
        );
        sh(r, &["add", "-A"]);
        sh(r, &["commit", "-qm", "a group of one beside probes"]);
        let out = run(r, &["runtime/evals/cm", "codescout", "--apply"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(!r.join("docs/boxes/runtime/evals").exists());
        assert!(r.join("docs/boxes/runtime/readme.md").is_file());
        assert!(r.join("docs/boxes/runtime/probes/readme.md").is_file());
    }

    #[tokio::test]
    async fn mv_out_of_a_group_removes_the_empty_group_folder() {
        let dir = fixture(true);
        let r = dir.path();
        // Two groups deep: both empty folders go; a group that keeps another collection stays.
        for rel in [
            "docs/boxes/runtime/a/b/cm/readme.md",
            "docs/boxes/runtime/a/keep/readme.md",
            "docs/boxes/runtime/evals/cm/readme.md",
        ] {
            put(r, rel, "---\nkind: collection\ntitle: C\n---\n");
        }
        sh(r, &["add", "-A"]);
        sh(r, &["commit", "-qm", "groups"]);
        let out = run(r, &["runtime/a/b/cm", "quality", "--apply"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(r.join("docs/boxes/quality/a/b/cm/readme.md").is_file());
        assert!(
            !r.join("docs/boxes/runtime/a/b").exists(),
            "the empty group goes"
        );
        assert!(
            r.join("docs/boxes/runtime/a/keep/readme.md").is_file(),
            "a group that holds another collection stays"
        );
        let out = run(r, &["runtime/evals/cm", "quality/evals-cm", "--apply"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(r.join("docs/boxes/quality/evals-cm/readme.md").is_file());
        assert!(
            !r.join("docs/boxes/runtime/evals").exists(),
            "docs/boxes/runtime/evals is empty and removed"
        );
    }

    // A move that lands in the group it leaves does not empty it.
    #[tokio::test]
    async fn a_move_within_its_group_keeps_the_group_folder() {
        let dir = fixture(true);
        let r = dir.path();
        put(
            r,
            "docs/boxes/runtime/evals/cm/readme.md",
            "---\nkind: collection\ntitle: C\n---\n",
        );
        sh(r, &["add", "-A"]);
        sh(r, &["commit", "-qm", "a group"]);
        let out = run(r, &["runtime/evals/cm", "runtime/evals/cl", "--apply"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(r.join("docs/boxes/runtime/evals/cl/readme.md").is_file());
        assert!(!r.join("docs/boxes/runtime/evals/cm").exists());
    }

    // A flat `runtime/evals-cm` and a nested `runtime/evals/cm` share the readme key
    // `runtime-evals-cm`: the move keeps every key citation and repoints the address and path.
    #[tokio::test]
    async fn mv_moves_a_flat_collection_into_a_group() {
        let dir = fixture(true);
        let r = dir.path();
        put(
            r,
            "docs/boxes/runtime/evals-cm/readme.md",
            "---\nkind: collection\ntitle: C\n---\n",
        );
        put(
            r,
            "docs/boxes/runtime/evals-cm/e1.md",
            "---\nkind: entry\ntitle: E\n---\n\nbody\n",
        );
        put(
            r,
            "docs/boxes/runtime/evals-cm/files/e1/a.txt",
            "attached\n",
        );
        put(
            r,
            "docs/boxes/quality/bugs/b2.md",
            "---\nkind: entry\ntitle: B2\n---\n\nSee [[runtime-evals-cm:E-1]] and runtime/evals-cm and docs/boxes/runtime/evals-cm/e1.md.\n",
        );
        sh(r, &["add", "-A"]);
        sh(r, &["commit", "-qm", "a flat collection"]);
        let dry = run(r, &["runtime/evals-cm", "runtime/evals/cm"]).await;
        assert_eq!(dry.code, 0, "{}", dry.stdout);
        assert!(
            dry.stdout
                .contains("rewrite docs/boxes/quality/bugs/b2.md: 2 citation(s)"),
            "the address and the path are repointed, the key stays: {}",
            dry.stdout
        );
        let out = run(r, &["runtime/evals-cm", "runtime/evals/cm", "--apply"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(r.join("docs/boxes/runtime/evals/cm/readme.md").is_file());
        assert!(r.join("docs/boxes/runtime/evals/cm/e1.md").is_file());
        assert!(r
            .join("docs/boxes/runtime/evals/cm/files/e1/a.txt")
            .is_file());
        assert!(!r.join("docs/boxes/runtime/evals-cm").exists());
        assert!(
            !r.join("docs/boxes/runtime/evals/readme.md").exists(),
            "a group holds no readme"
        );
        assert_eq!(
            read(r, "docs/boxes/quality/bugs/b2.md"),
            "---\nkind: entry\ntitle: B2\n---\n\nSee [[runtime-evals-cm:E-1]] and runtime/evals/cm and docs/boxes/runtime/evals/cm/e1.md.\n"
        );
    }

    #[tokio::test]
    async fn mv_refuses_a_readme_key_another_collection_holds() {
        let dir = fixture(false);
        let r = dir.path();
        put(
            r,
            "docs/boxes/runtime/evals/cm/readme.md",
            "---\nkind: collection\ntitle: C\n---\n",
        );
        sh(r, &["add", "-A"]);
        sh(r, &["commit", "-qm", "a nested collection"]);
        let out = run(r, &["runtime/recon", "runtime/evals-cm"]).await;
        assert_eq!(out.code, 2, "{}", out.stdout);
        assert!(
            out.stdout
                .contains("runtime/evals-cm has the readme key runtime-evals-cm")
                && out.stdout.contains("runtime/evals/cm already holds"),
            "{}",
            out.stdout
        );
        assert!(r.join("docs/boxes/runtime/recon").is_dir());
    }

    #[tokio::test]
    async fn mv_refuses_a_destination_inside_a_collection() {
        let dir = fixture(true);
        let r = dir.path();
        let out = run(r, &["runtime/recon", "runtime/probes/cm"]).await;
        assert_eq!(out.code, 2, "{}", out.stdout);
        assert!(
            out.stdout.contains("runtime/probes") && out.stdout.contains("never both"),
            "{}",
            out.stdout
        );
    }

    // The words box reserves are refused in every segment of the destination, a group included.
    #[tokio::test]
    async fn a_reserved_word_is_refused_as_a_group_of_the_destination() {
        let dir = fixture(false);
        let r = dir.path();
        let out = run(r, &["runtime/recon", "runtime/new/cm"]).await;
        assert_eq!(out.code, 2, "{}", out.stdout);
        assert!(out.stdout.contains("reserves"), "{}", out.stdout);
    }

    #[tokio::test]
    async fn moving_the_last_collection_keeps_a_custom_box_readme() {
        const SOURCE: &str = "docs/boxes/runtime/readme.md";
        for (label, text) in [
            (
                "prose",
                format!(
                    "{}\nOnly reviewed incidents go here.\n",
                    box_readme("runtime")
                ),
            ),
            (
                "summary",
                box_readme("runtime").replace(
                    "title: Runtime\n",
                    "title: Runtime\nsummary: Keep this guidance.\n",
                ),
            ),
            (
                "custom title",
                box_readme("runtime").replace("Runtime", "Incident history"),
            ),
        ] {
            let dir = fixture(false);
            let r = dir.path();
            put(r, SOURCE, &text);
            sh(r, &["add", "--", SOURCE]);
            sh(r, &["commit", "-qm", "describe the source box"]);

            let dry = run(r, &["runtime/recon", "codescout", "--json"]).await;
            assert_eq!(dry.code, 0, "{label}: {}", dry.stdout);
            assert_eq!(read(r, SOURCE), text, "{label}: dry run changed the readme");
            let preview = run(r, &["runtime/recon", "codescout"]).await;
            assert_eq!(preview.code, 0, "{label}: {}", preview.stdout);
            assert!(
                preview.stdout.contains(&format!("box {SOURCE}: kept")),
                "{label}: {}",
                preview.stdout
            );

            let applied = run(r, &["runtime/recon", "codescout", "--apply", "--json"]).await;
            assert_eq!(applied.code, 0, "{label}: {}", applied.stdout);
            assert!(
                r.join(SOURCE).is_file(),
                "{label}: source readme was removed"
            );
            assert_eq!(read(r, SOURCE), text, "{label}: source readme changed");
            assert!(
                r.join("docs/boxes/codescout/recon/e1.md").is_file(),
                "{label}"
            );
            assert!(!r.join("docs/boxes/runtime/recon").exists(), "{label}");

            for out in [&dry, &applied] {
                let value: serde_json::Value = serde_json::from_str(&out.stdout).unwrap();
                assert!(value["box_removed"].is_null(), "{label}: {value}");
                assert_eq!(value["box_kept"], SOURCE, "{label}: {value}");
            }
            let value: serde_json::Value = serde_json::from_str(&applied.stdout).unwrap();
            assert!(
                !value["commit"].as_str().unwrap().contains(SOURCE),
                "{label}: {value}"
            );
        }
    }

    // mutation: the plan is not idempotent, so a rerun after a stop rewrites again or fails.
    #[tokio::test]
    async fn after_an_apply_nothing_is_left_to_rewrite() {
        let dir = fixture(false);
        let r = dir.path();
        run(r, &["recon", "codescout", "--apply"]).await;
        let old = [("docs/boxes/runtime/recon".to_string(), "x".to_string())];
        let keys = [("runtime-recon".to_string(), "x".to_string())];
        let left = rewrite_body(&read(r, "docs/boxes/quality/bugs/b1.md"), &old, &keys);
        assert_eq!(
            left.count, 0,
            "no citation of the old key is left: {}",
            left.text
        );
        let again = run(r, &["recon", "codescout", "--apply"]).await;
        assert_eq!(again.code, 2, "{}", again.stdout);
    }

    #[tokio::test]
    async fn the_refusals_name_their_reason() {
        let dir = fixture(false);
        let r = dir.path();
        for (words, reason) in [
            (vec!["recon", "runtime"], "already there"),
            (vec!["recon", "quality/bugs"], "exists"),
            (vec!["recon", "new"], "reserves"),
            (vec!["nothing", "codescout"], "nothing"),
            (vec!["recon"], "takes two names"),
            (vec!["recon", "codescout", "extra"], "third"),
            (vec!["recon", "codescout", "--now"], "does not take"),
        ] {
            let out = run(r, &words).await;
            assert_eq!(out.code, 2, "{words:?}: {}", out.stdout);
            assert!(out.stdout.contains(reason), "{words:?}: {}", out.stdout);
        }
    }

    // mutation: the dirty check is skipped, so an uncommitted edit of a file the run writes is overwritten.
    #[tokio::test]
    async fn apply_refuses_while_a_file_it_writes_holds_uncommitted_changes() {
        let dir = fixture(false);
        let r = dir.path();
        let path = "docs/boxes/quality/bugs/b1.md";
        let edited = format!("{}\nmore\n", read(r, path));
        std::fs::write(r.join(path), &edited).unwrap();
        let out = run(r, &["recon", "codescout", "--apply"]).await;
        assert_eq!(out.code, 2, "{}", out.stdout);
        assert!(out.stdout.contains("uncommitted"), "{}", out.stdout);
        assert_eq!(read(r, path), edited, "nothing was written");
        assert!(r.join("docs/boxes/runtime/recon").is_dir());
    }

    // mutation: the record is not written, holds a short address, or its id is not the move's.
    #[tokio::test]
    async fn apply_appends_one_record_with_full_addresses() {
        let dir = fixture(false);
        let r = dir.path();
        let before = chrono::Utc::now().date_naive();
        let out = run(r, &["runtime/recon", "codescout", "--apply"]).await;
        let after = chrono::Utc::now().date_naive();
        assert_eq!(out.code, 0, "{}", out.stdout);
        let recs = records(r);
        assert_eq!(recs.len(), 1, "{recs:?}");
        let rec = &recs[0];
        assert_eq!(rec.from, "runtime/recon");
        assert_eq!(
            rec.to, "codescout/recon",
            "the box-only destination is resolved"
        );
        assert!(rec.date == before || rec.date == after, "{}", rec.date);
        assert_eq!(rec.id, move_id(0, &rec.from, &rec.to, rec.date));
        let commit = out
            .stdout
            .lines()
            .find(|l| l.starts_with("commit: "))
            .unwrap_or_else(|| panic!("{}", out.stdout));
        assert!(commit.contains("docs/boxes/moves.toml"), "{commit}");
    }

    // mutation: a dry run writes the record, or makes the file.
    #[tokio::test]
    async fn a_dry_run_writes_no_record() {
        let dir = fixture(false);
        let r = dir.path();
        let out = run(r, &["runtime/recon", "codescout"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(!r.join(MOVES_FILE).exists());
    }

    // mutation: the second record replaces the first, a group is left out of an address, or the
    // second id is made with the index of the first.
    #[tokio::test]
    async fn a_second_move_appends_after_the_first() {
        let dir = fixture(false);
        let r = dir.path();
        let out = run(r, &["runtime/recon", "runtime/ops/recon", "--apply"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        commit_all(r, "first move");
        let out = run(r, &["runtime/ops/recon", "codescout", "--apply"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        let second = &records(r)[1];
        assert_eq!(second.id, move_id(1, &second.from, &second.to, second.date));
        let addresses: Vec<(String, String)> =
            records(r).into_iter().map(|m| (m.from, m.to)).collect();
        assert_eq!(
            addresses,
            [
                ("runtime/recon".to_string(), "runtime/ops/recon".to_string()),
                (
                    "runtime/ops/recon".to_string(),
                    "codescout/ops/recon".to_string()
                ),
            ]
        );
    }

    // mutation: an uncommitted map is not in the paths the dirty check guards.
    #[tokio::test]
    async fn a_move_is_refused_while_the_map_holds_uncommitted_changes() {
        let dir = fixture(true);
        let r = dir.path();
        let out = run(r, &["runtime/recon", "codescout", "--apply"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        commit_all(r, "first move");
        let text = format!("{}# edited by hand\n", read(r, MOVES_FILE));
        std::fs::write(r.join(MOVES_FILE), text).unwrap();
        let out = run(r, &["runtime/probes", "quality", "--apply"]).await;
        assert_eq!(out.code, 2, "{}", out.stdout);
        assert!(
            out.stdout.contains("docs/boxes/moves.toml"),
            "{}",
            out.stdout
        );
        assert!(r.join("docs/boxes/runtime/probes").is_dir());
        assert_eq!(records(r).len(), 1);
    }

    // mutation: a map that does not parse is overwritten or read as empty, after the folder moved.
    #[tokio::test]
    async fn a_map_that_does_not_parse_refuses_before_anything_moves() {
        let dir = fixture(false);
        let r = dir.path();
        put(r, MOVES_FILE, "[[move]\n");
        commit_all(r, "a broken map");
        let out = run(r, &["runtime/recon", "codescout", "--apply"]).await;
        assert_eq!(out.code, 2, "{}", out.stdout);
        assert!(out.stdout.contains("NOT DONE"), "{}", out.stdout);
        assert!(
            out.stdout.contains("docs/boxes/moves.toml"),
            "{}",
            out.stdout
        );
        assert!(r.join("docs/boxes/runtime/recon").is_dir());
        assert_eq!(read(r, MOVES_FILE), "[[move]\n");
    }

    // mutation: the limit is not checked, or it is checked after the folder moved.
    #[tokio::test]
    async fn mv_is_refused_on_a_branch_with_a_code_commit() {
        let f = on_target(false);
        let r = f.t.repo.path();
        f.t.g(&["checkout", "-q", "-b", "work", "dev"]);
        put(r, "src/x.rs", "fn changed() {}\n");
        commit_all(r, "code");
        let out = run(r, &["runtime/recon", "codescout", "--apply"]).await;
        assert_eq!(out.code, 2, "{}", out.stdout);
        assert!(out.stdout.contains("NOT DONE"), "{}", out.stdout);
        assert!(
            out.stdout.starts_with(
                "NOT DONE — box mv runs only from the tip of dev: this branch holds 1 commit(s) \
                 that are not box commits"
            ),
            "{}",
            out.stdout
        );
        assert!(r.join("docs/boxes/runtime/recon").is_dir(), "nothing moved");
        assert!(!r.join(MOVES_FILE).exists());
    }

    // mutation: a move commit counts as code because it rewrites a citation in CLAUDE.md, so the
    // second move of a series is refused.
    #[tokio::test]
    async fn a_series_of_moves_with_citation_rewrites_off_the_target_tip_may_move() {
        let f = on_target(true);
        let r = f.t.repo.path();
        f.t.g(&["checkout", "-q", "-b", "work", "dev"]);
        for (from, to) in [
            ("runtime/probes", "ops"),
            ("runtime/recon", "codescout"),
            ("ops/probes", "quality"),
        ] {
            let out = run(r, &[from, to, "--apply"]).await;
            assert_eq!(out.code, 0, "{from} -> {to}: {}", out.stdout);
            commit_all(r, &format!("docs(boxes): move {from} to {to}"));
            let touched = f.t.g(&["show", "--name-only", "--format=", "HEAD"]);
            assert!(
                touched.lines().any(|l| l == "CLAUDE.md"),
                "the move commit rewrites a citation outside docs/boxes: {touched}"
            );
        }
        assert_eq!(records(r).len(), 3);
        assert!(read(r, "CLAUDE.md").contains("[[quality-probes]]"));
    }

    // mutation: a repository with no target is limited anyway.
    #[tokio::test]
    async fn with_no_target_branch_mv_has_no_limit() {
        let f = target::tests::fixture(false, true, None);
        let r = f.t.repo.path();
        fill(r, false);
        commit_all(r, "layout");
        f.t.g(&["checkout", "-q", "-b", "work"]);
        put(r, "src/x.rs", "fn changed() {}\n");
        commit_all(r, "code");
        let out = run(r, &["runtime/recon", "codescout", "--apply"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
    }

    // mutation: a target that cannot be told (the roles file does not parse) is read as no
    // target, and the move runs without a limit.
    #[tokio::test]
    async fn mv_is_refused_when_the_target_is_unknown() {
        let f = on_target(false);
        let r = f.t.repo.path();
        put(r, ".codescout/box/roles.toml", "[branch\n");
        commit_all(r, "a broken roles file");
        let out = run(r, &["runtime/recon", "codescout", "--apply"]).await;
        assert_eq!(out.code, 2, "{}", out.stdout);
        assert!(out.stdout.contains("NOT DONE"), "{}", out.stdout);
        assert!(out.stdout.contains("unknown"), "{}", out.stdout);
        assert!(r.join("docs/boxes/runtime/recon").is_dir());
    }

    // mutation: a move into a folder that is there takes the collection's readme in name order, or
    // knows it in lowercase only (a README.md sorts before every lowercase name), so one that stops
    // at a file that sorts after it leaves the rest with no readme at the old address, and a second
    // move finds no collection there.
    #[cfg(unix)]
    #[test]
    fn a_move_that_stops_part_way_leaves_the_readme_at_the_old_address() {
        use std::os::unix::fs::PermissionsExt;
        for readme in ["readme.md", "README.md"] {
            let dir = tempfile::tempdir().unwrap();
            let r = dir.path();
            let source = format!("a/{readme}");
            for f in [source.as_str(), "a/e1.md", "a/z/x.md", "b/z/y.md"] {
                put(r, f, f);
            }
            let z = r.join("b/z");
            let mode =
                |m| std::fs::set_permissions(&z, std::fs::Permissions::from_mode(m)).unwrap();
            mode(0o555);
            if std::fs::write(z.join("probe"), "").is_ok() {
                eprintln!("skipped: permissions do not bind this user, so no move fails");
                return;
            }
            let failed = move_folder(r, "a", "b");
            mode(0o755);
            assert!(failed.is_err(), "{readme}");
            assert!(r.join("b/e1.md").is_file(), "{readme}");
            assert!(r.join(&source).is_file(), "{readme}");
            assert!(!r.join("b").join(readme).exists(), "{readme}");
            move_folder(r, "a", "b").unwrap();
            assert!(r.join("b").join(readme).is_file(), "{readme}");
            assert!(r.join("b/z/x.md").is_file(), "{readme}");
            assert!(!r.join("a").exists(), "{readme}");
        }
    }

    // mutation: the help leaves out the record or the limit, or states the limit as paths only.
    #[test]
    fn the_usage_names_the_record_and_the_limit() {
        assert!(MV_USAGE.contains("docs/boxes/moves.toml"));
        assert!(MV_USAGE.contains("tip of the target branch"));
        assert!(MV_USAGE.contains("each commit beyond it\nis a box commit"));
        assert!(!MV_USAGE.contains("may hold only commits under"));
    }

    #[test]
    fn the_options_read_two_names_and_the_flags() {
        let w = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let o = options(&w(&["a/b", "--apply", "c", "--json"])).unwrap();
        assert_eq!(
            o,
            Options {
                from: Some("a/b".into()),
                to: Some("c".into()),
                apply: true,
                json: true,
                help: false
            }
        );
    }
}
