use anyhow::Result;
use serde::Deserialize;
use serde_json::{json, Value};

use super::ToolContext;
use crate::util::fs::to_forward_slash;

#[derive(Deserialize)]
struct Args {
    id: String,
    new_rel_path: String,
}

/// Repo-relative paths of files whose text mentions `stem`, or `None` if the scan could
/// not run at all.
///
/// Keyed on the file STEM rather than the full relative path, because both forms occur in
/// prose and `audit_doc_refs` resolves a bare basename via fallback — so a path-only scan
/// would miss the citations that lint scores lowest and a reader still has to fix. Stems in
/// this corpus are dated slugs and effectively unique; a short or generic stem would
/// over-report, which is the safe direction for a field whose job is "how much work is this
/// move".
///
/// `--untracked` is deliberate: a citation in a file another session has not committed
/// breaks exactly as hard as a committed one, and on a shared checkout that is the common
/// case rather than the exotic one.
fn files_mentioning(root: &std::path::Path, stem: &str, exclude: &str) -> Option<Vec<String>> {
    // The environment of this process without the variables that redirect git, which the caller
    // may export: the answer is about the repository at `root`, not about the one a variable names
    // (bug 08ee16941a0b5db2).
    let mut cmd = std::process::Command::new("git");
    cmd.arg("-C")
        .arg(root)
        .args(["grep", "--untracked", "-l", "-z", "-F", "-e", stem]);
    for var in crate::util::git_env::GIT_REDIRECTING_ENV {
        cmd.env_remove(var);
    }
    let out = cmd
        .output()
        // UNCOVERED, and deliberately labelled rather than left to look guarded: this `?`
        // fires only when the git BINARY cannot be spawned, and no test reaches it —
        // measured 2026-09-09 by mutating it to `Some(Vec::new())`, which left all 18 tests
        // green. `a_citation_scan_that_cannot_run_reports_null_not_an_empty_list` exercises
        // the OTHER `None` site below, where git ran and exited non-zero. Two sites, one
        // covered; the same feature, so a single mutation read as coverage for both until
        // it was run per SITE. Simulating an absent git needs PATH manipulation in-process
        // and is not worth it — but the next person should know this line is unguarded
        // rather than infer protection from the test name.
        .ok()?;
    // `git grep` exits 1 with empty output when there are no matches. That is a real zero
    // and must be reported as one. Any OTHER non-zero is a failed scan, and returning an
    // empty list for it would assert "nothing cites this" on no evidence — the failure this
    // whole field exists to prevent, reproduced one layer down.
    if !out.status.success() && out.status.code() != Some(1) {
        return None;
    }
    // `-z`: one NUL ends each name, and git quotes none. Without it a path with a non-ASCII byte
    // comes back as `"docs/notes-\303\251/bar.md"`, a name that is no file. A name is taken as
    // git wrote it, spaces included, so it is not trimmed.
    let mut files: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .map(str::to_string)
        .filter(|l| !l.is_empty() && l != exclude)
        .collect();
    files.sort();
    files.dedup();
    Some(files)
}

/// The dateless slug for a dated-slug stem (`YYYY-MM-DD-<slug>` -> `<slug>`), or `None` if
/// `stem` does not have that shape. Mirrors `scripts/pre-commit-ledger-counts.py`'s `_stem()`
/// exactly, byte for byte -- every `**Members:**` line under `docs/trackers/issue-clusters/`
/// cites a member by THIS form, deliberately, so a cluster member's identity survives an
/// archive move (the same reason that script strips the date). `files_mentioning` searches
/// for the dated stem alone, which cannot match a citation holding only the dateless form:
/// the search string is not a substring of the cited text.
/// `docs/issues/archive/2026-09-13-inbound-path-citations-cannot-see-a-slug-form-citation.md`.
fn dateless_slug(stem: &str) -> Option<&str> {
    let bytes = stem.as_bytes();
    if stem.len() > 11 && bytes[4] == b'-' && bytes[7] == b'-' && bytes[10] == b'-' {
        Some(&stem[11..])
    } else {
        None
    }
}

/// Every file citing `old_stem`, each paired with whether it mentions the **dated** stem.
///
/// THE BOOLEAN IS AN OBSERVATION, NOT A VERDICT, and the distinction is the whole design.
/// `files_mentioning` deliberately over-reports — its doc comment says so — so this cannot
/// honestly answer "must this be re-pointed?". What it can answer is "did the dated stem
/// appear in this file", and that turns out to be sound in exactly one direction:
///
/// * `false` — the file does NOT mention `2026-09-14-foo`. Every citation of the old path
///   (`docs/issues/2026-09-14-foo.md`) contains that substring, so the file **cannot** hold
///   one. Nothing is owed. This direction carries a claim.
/// * `true` — the file mentions it, which may be the dead path OR a bare dated stem that
///   survives the move untouched, since a move changes only the DIRECTORY. Ambiguous, and
///   deliberately left so: the caller looks.
///
/// That asymmetry is the point. The population this clears is not hypothetical — every
/// `**Members:**` line under `docs/trackers/issue-clusters/` cites by the dateless slug as
/// house style, and on 2026-09-15 seven consecutive archive moves each reported one such
/// entry in a field named for paths, each costing a hand-run grep to discover that nothing
/// was owed. Worse than the make-work: a caller who trusts the field name and EDITS an
/// `IC-N` file converts a slug citation into a path one, which is the exact form
/// `docs/issues/archive/2026-09-13-inbound-path-citations-cannot-see-a-slug-form-citation.md`
/// records the scan as having been blind to.
///
/// **Both scans are run and merged exactly as before**; this only stops discarding which one
/// matched. No extra `git` invocation, no match text, no second cap — the information was
/// already computed and thrown away at `extend`/`dedup`.
///
/// `None` when either scan could not run, matching the caller's existing
/// `null`-means-the-scan-could-not-run convention rather than reporting half a result.
fn citations_with_dated_flag(
    root: &std::path::Path,
    old_stem: &str,
    exclude: &str,
) -> Option<Vec<(String, bool)>> {
    let dated = files_mentioning(root, old_stem, exclude)?;
    let dated_set: std::collections::HashSet<String> = dated.iter().cloned().collect();

    let mut all = dated;
    if let Some(slug) = dateless_slug(old_stem) {
        all.extend(files_mentioning(root, slug, exclude)?);
        all.sort();
        all.dedup();
    }

    Some(
        all.into_iter()
            .map(|p| {
                let dated = dated_set.contains(&p);
                (p, dated)
            })
            .collect(),
    )
}
/// What the KEY half of a move did, for the response. A key is the lowercase file stem, or the
/// folder name for a `README.md` ([`crate::librarian::identity::key::key_of`]), so a move that changes
/// it strands every `[[oldkey]]` and `[[oldkey:TOKEN]]` in the corpus.
///
/// Reported field by field rather than as one verdict, because the four outcomes want different
/// reactions from the caller: nothing owed (`changed` false), done (`rewritten`), done but for
/// some files (`failed`), and not attempted (`skipped`, with the reason).
#[derive(Debug, Default)]
struct KeyRewrite {
    old_key: Option<String>,
    new_key: Option<String>,
    /// The key changed and the destination has a key: the two keys differ, so every `[[oldkey]]`
    /// citation is stale. True also when the destination has none (outside the key space, or a name
    /// that is no key), where `skipped` says why nothing was rewritten. False when the old path has
    /// no key, or both paths have the same one.
    changed: bool,
    /// Repo-relative path and the number of citations rewritten in it, in path order.
    rewritten: Vec<(String, usize)>,
    /// Repo-relative path and why the write door or the read refused it. The move itself stands.
    failed: Vec<(String, String)>,
    /// Why nothing was attempted although the key changed; `None` when the rewrite ran.
    skipped: Option<String>,
}

/// What the path half of a move did to the other files, for the response.
#[derive(Debug, Default)]
struct InboundFix {
    /// Repo-relative path and the number of citations and links rewritten in it, in path order.
    rewritten: Vec<(String, usize)>,
    /// Repo-relative path and why it was not edited. The move stands.
    failed: Vec<(String, String)>,
}

/// Point the path citations and the relative links of the live markdown files among `citing` at the
/// new path of the moved file ([`crate::librarian::lifecycle::relayout::rewrite_moved_path`]).
///
/// A file is edited when it is a markdown file of the key space that the checkout lists (the
/// candidates of the key half, so a local entry file is never edited), it is not the moved file, and
/// it is no record ([`crate::librarian::classify::is_record`]): a record keeps the old path. Runs
/// AFTER the rename, so nothing here may undo it: a refused file is listed and the rest go on. A
/// file whose frontmatter names the old path is listed as failed too, with its lines, and the body is
/// still rewritten.
fn fix_inbound_paths(
    roots: &[std::path::PathBuf],
    root: &std::path::Path,
    rules: &[crate::librarian::classify::CompiledRule],
    citing: &[String],
    old_rel: &str,
    new_rel: &str,
    new_full: &std::path::Path,
) -> InboundFix {
    let mut out = InboundFix::default();
    let Ok(space) = crate::librarian::identity::key_space::load(root) else {
        return out;
    };
    let Ok(candidates) =
        crate::librarian::lifecycle::scan::key_space_markdown_candidates(root, &space)
    else {
        return out;
    };
    let moved = new_full.canonicalize().ok();
    let door = crate::librarian::read_door::ReadDoor::new(roots.to_vec());
    for path in citing {
        let full = root.join(path);
        if !candidates.contains(path)
            || path == old_rel
            || path == new_rel
            || (moved.is_some() && full.canonicalize().ok() == moved)
            || crate::librarian::classify::is_record(rules, path)
            || !full.exists()
        {
            continue;
        }
        let text = match door
            .text_for_write(&full)
            .map_err(crate::librarian::read_door::ReadError::into_anyhow)
        {
            Ok(t) => t,
            Err(e) => {
                out.failed.push((path.clone(), said_of(e)));
                continue;
            }
        };
        let fixed = crate::librarian::lifecycle::relayout::rewrite_moved_path(
            &text, path, old_rel, new_rel,
        );
        if !fixed.frontmatter_lines.is_empty() {
            let lines: Vec<String> = fixed
                .frontmatter_lines
                .iter()
                .map(|n| n.to_string())
                .collect();
            out.failed.push((
                path.clone(),
                format!(
                    "the old path is in the frontmatter (line {}): edit it by hand",
                    lines.join(", ")
                ),
            ));
        }
        if fixed.count == 0 {
            continue;
        }
        match crate::librarian::util::write_catalogued_file(roots, &full, &fixed.text) {
            Ok(()) => out.rewritten.push((path.clone(), fixed.count)),
            Err(e) => out.failed.push((path.clone(), said_of(e))),
        }
    }
    out
}

/// What the link half of a move did to the moved file, for the response.
#[derive(Debug, Default)]
struct LinkFix {
    /// The relative links of the moved file that now name the place their targets are.
    rewritten: usize,
    /// Why the file was not edited: the words of the read or write door's refusal. The move stands.
    failed: Option<String>,
}

/// The words of a refusal of the read or write door, or the error as it is.
fn said_of(e: anyhow::Error) -> String {
    match e.downcast_ref::<super::LibrarianRecoverableError>() {
        Some(refusal) => refusal.message.clone(),
        None => format!("{e:#}"),
    }
}

/// Point the relative links of the moved file at the places their targets are, from where the file
/// landed ([`crate::librarian::lifecycle::relayout::rewrite_relative_links`]). A move that keeps the
/// folder owes nothing, and the file is not read. Runs AFTER the rename, so nothing here may undo it.
fn fix_outbound_links(
    roots: &[std::path::PathBuf],
    old_rel: &str,
    new_rel: &str,
    new_full: &std::path::Path,
) -> LinkFix {
    let mut out = LinkFix::default();
    if std::path::Path::new(old_rel).parent() == std::path::Path::new(new_rel).parent() {
        return out;
    }
    let door = crate::librarian::read_door::ReadDoor::new(roots.to_vec());
    let text = match door
        .text_for_write(new_full)
        .map_err(crate::librarian::read_door::ReadError::into_anyhow)
    {
        Ok(text) => text,
        Err(e) => {
            out.failed = Some(said_of(e));
            return out;
        }
    };
    let (fixed, count) =
        crate::librarian::lifecycle::relayout::rewrite_relative_links(&text, old_rel, new_rel);
    if count == 0 {
        return out;
    }
    match crate::librarian::util::write_catalogued_file(roots, new_full, &fixed) {
        Ok(()) => out.rewritten = count,
        Err(e) => out.failed = Some(said_of(e)),
    }
    out
}

/// Re-point the `[[oldkey]]` and `[[oldkey:TOKEN]]` citations of every markdown document in the
/// key space after a move that changed the document's key.
///
/// Runs AFTER the rename, so nothing here may undo or abort the move: a
/// file that cannot be written is listed in [`KeyRewrite::failed`] and the rest go on.
///
/// **The key space decides who has a key** (`.codescout/key-space.toml`, the rule the key gate and
/// the derived index read). A document under an excluded subtree holds no key, so it is neither a
/// holder in the collision check nor a file to rewrite: those subtrees are recorded evidence and
/// fixtures, "kept as captured". A file that does not read leaves the holders unknown, so nothing is
/// rewritten.
///
/// **A key is not unique** (`rel_path_for` is not injective). The rewrite is withheld, with the
/// reason, when another document already holds the new key (every converted citation would become
/// ambiguous). The old key cannot be held by another document: the move resolved it to one (K2);
/// another listed file with it is a link or a file that is not UTF-8, which no citation reaches.
/// The two paths of the move itself are not "another document".
///
/// **Candidates are every markdown file of the checkout that lies in the key space**, whatever its
/// name: a file whose name is no valid key holds no key but can still cite one. A committed entry
/// file of a box (`files/**/*.md`) is a candidate and never a holder; a local one (`.hidden/`) is
/// neither, since the rewritten files are staged and a local file is never committed. The listing
/// is `list_checkout_paths_and_entry_files`, which needs `root` to be the top level of its git
/// checkout (from a folder below it git lists only that subtree) and reads NUL-separated paths,
/// which git does not quote. The moved file is a candidate: it cites its own entries by key
/// (`[[oldkey:F-1]]`).
///
/// The edit is `rewrite_record_citations` with an empty `defined` set: only an `Entry` or `File`
/// citation of exactly the old key changes, a label stays, and a code span is no citation. A citation
/// qualified with a repository name is not touched.
fn rewrite_key_citations(
    roots: &[std::path::PathBuf],
    root: &std::path::Path,
    old_rel: &str,
    new_rel: &str,
    new_full: &std::path::Path,
) -> KeyRewrite {
    use crate::librarian::identity::key::key_of;
    use crate::librarian::identity::key_space::{self, KEY_SPACE_FILE_REL};
    use crate::librarian::lifecycle::layout::is_box_support_path;

    let flat = |e: &anyhow::Error| format!("{e:#}").replace("; ", ", ");
    let old_raw = key_of(old_rel).ok();
    let new_raw = key_of(new_rel);
    let mut out = KeyRewrite {
        old_key: old_raw.as_ref().map(|k| k.as_str().to_string()),
        new_key: new_raw.as_ref().ok().map(|k| k.as_str().to_string()),
        ..KeyRewrite::default()
    };
    // No old key: nothing could cite it. The same key on both sides: nothing moved.
    let Some(old) = out.old_key.clone() else {
        return out;
    };
    if out.new_key.as_deref() == Some(old.as_str()) {
        return out;
    }

    let space = match key_space::load(root) {
        Ok(space) => space,
        Err(e) => {
            out.changed = true;
            out.skipped = Some(format!(
                "{KEY_SPACE_FILE_REL} could not be read ({}), so the holders of the keys are unknown",
                flat(&e)
            ));
            return out;
        }
    };
    // A path outside the key space holds no key, so no citation names it: a document that left
    // such a subtree has nothing to re-point.
    if space.is_outside(old_rel) {
        out.old_key = None;
        return out;
    }
    out.changed = true;
    let new = match &new_raw {
        Ok(k) => k.as_str().to_string(),
        Err(e) => {
            out.skipped = Some(format!(
                "the destination has no key ({e}), so `[[{old}]]` citations have nothing to be \
                 re-pointed to"
            ));
            return out;
        }
    };
    if space.is_outside(new_rel) {
        out.new_key = None;
        out.skipped = Some(format!(
            "the destination `{new_rel}` lies outside the key space ({KEY_SPACE_FILE_REL}), so \
             it has no key and `[[{old}]]` citations have nothing to be re-pointed to"
        ));
        return out;
    }

    let candidates = crate::librarian::lifecycle::scan::key_space_markdown_candidates(root, &space);
    let listed = match candidates {
        Ok(paths) => paths,
        Err(e) => {
            out.skipped = Some(format!(
                "the files of the checkout cannot be listed ({}), so the holders of the keys are \
                 unknown",
                flat(&e)
            ));
            return out;
        }
    };
    // On disk: `--cached` still names a file this move just renamed away until the caller stages
    // the move.
    let docs: Vec<&String> = listed.iter().filter(|p| root.join(p).exists()).collect();

    let moved = new_full.canonicalize().ok();
    for path in &docs {
        if path.as_str() == old_rel
            || path.as_str() == new_rel
            || (moved.is_some() && root.join(path.as_str()).canonicalize().ok() == moved)
            || is_box_support_path(path)
        {
            continue;
        }
        // Another listed file with the old key is no document of the index: the move resolved the
        // old key to one document (K2), so it is a link or a file that is not UTF-8, which no
        // citation resolves to. It withholds nothing.
        match key_of(path) {
            Ok(k) if k.as_str() == new => {
                out.skipped = Some(format!(
                    "the new key `{new}` already names `{path}`, so a citation re-pointed to it \
                     would be ambiguous and none was rewritten"
                ));
                return out;
            }
            _ => {}
        }
    }

    let door = crate::librarian::read_door::ReadDoor::new(roots.to_vec());
    let said = said_of;
    for path in docs {
        let full = root.join(path);
        // A file that cannot be read as text cannot hold a citation the grammar can parse.
        match door.text(&full) {
            Ok(text) if text.contains(&old) => {}
            _ => continue,
        }
        let text = match door
            .text_for_write(&full)
            .map_err(crate::librarian::read_door::ReadError::into_anyhow)
        {
            Ok(t) => t,
            Err(e) => {
                out.failed.push((path.clone(), said(e)));
                continue;
            }
        };
        let (rewritten, counts) =
            crate::librarian::tracker_migration::rewrite::rewrite_record_citations(
                &text,
                &std::collections::BTreeSet::new(),
                &old,
                &new,
            );
        if counts.rewritten == 0 {
            continue; // the file mentions the key only where no citation is
        }
        match crate::librarian::util::write_catalogued_file(roots, &full, &rewritten) {
            Ok(()) => out.rewritten.push((path.clone(), counts.rewritten)),
            Err(e) => out.failed.push((path.clone(), said(e))),
        }
    }
    out
}

/// How many citing files to name before switching to a count alone.
const CITATION_SAMPLE: usize = 20;

/// Argument parse for `move`: pure, no catalog or filesystem access. `call` runs it first, and
/// [`preflight`] runs it alone so a malformed call is refused before anything resolves.
fn parse_args(args: Value) -> Result<Args> {
    serde_json::from_value(args).map_err(|e| {
        super::deser_error(
            e,
            "move",
            "doc(action=\"move\") requires 'id' and 'new_rel_path'",
            "e.g. doc(action=\"move\", id=\"<key>\", new_rel_path=\"docs/archive/foo.md\"). new_rel_path is relative to the repo root; get the key from doc(action=\"find\", ...), which shows the id only where a key cannot name the document.",
        )
    })
}

/// The part of `call` that cannot write: refuses a malformed call with the tool's own error.
/// See `artifact::preflight`.
pub(crate) fn preflight(args: &Value) -> Result<()> {
    parse_args(args.clone()).map(|_| ())
}

/// The refusal for a destination that holds something. One text for both places that can find it:
/// the existence check before the move, and the no-clobber publish when a file appears between
/// that check and the rename.
fn destination_occupied(new_rel_path: &str) -> anyhow::Error {
    super::LibrarianRecoverableError::new(format!(
        "destination '{new_rel_path}' already exists — choose a different path or delete it first"
    ))
}

/// The text of the document at `old_full`, read through the read door before anything moves: a
/// file that resolves outside its repository is refused with the door's refusal, and one that
/// cannot be read as UTF-8 text is refused naming `rel_path`. The answer is the content the archive
/// guard and the protected-file guard judge.
fn read_before_moving(
    roots: Vec<std::path::PathBuf>,
    rel_path: &str,
    old_full: &std::path::Path,
) -> Result<String> {
    crate::librarian::read_door::ReadDoor::new(roots)
        .text(old_full)
        .map_err(|e| match e {
            crate::librarian::read_door::ReadError::Refused(r) => r,
            crate::librarian::read_door::ReadError::Io(e) => {
                super::LibrarianRecoverableError::with_hint(
                    format!("refusing to move `{rel_path}`: cannot read it as UTF-8 text ({e})"),
                    "Nothing was moved. Make the file readable text and repeat the call.",
                )
            }
        })
}

/// Rename a document's file and re-point the `[[old-key]]` citations of the other documents and of
/// the moved file.
///
/// A file operation behind the write guard ([`derived_checkout_for_write`](super::derived_checkout_for_write)
/// refuses a checkout that has not opted in, before any change). `id` is the document's key (bare or
/// `[[repo/key]]`), resolved over the checkout's derived index; the file is `<git root>/<rel_path>` of
/// the session's own checkout, and a linked-worktree session moves its worktree's file. No byte of
/// the file changes except its own `[[old-key]]` and `[[old-key:TOKEN]]` citations and, when the move
/// changes its folder, the target of each relative link that the move breaks (`outbound_links_rewritten`),
/// and the answer names no 16-hex id.
///
/// Every refusal comes before the rename: a destination that is spelled outside the repository, or
/// reaches outside it through a link, or exists; a source in a directory that is a link out of the
/// repository; a file that cannot be read as text; a `fixed` or `mitigated` bug moved under `archive/`
/// without its fix anchor; a destination that is one of codescout's protected config files. The rename
/// publishes without replacing, so a file that appears at the destination after the check is refused
/// with the file still at the source.
pub async fn call(ctx: &ToolContext, args: Value) -> Result<Value> {
    let a = parse_args(args)?;

    // Defense-in-depth: new_rel_path must stay within the resolved root. Reject
    // absolute paths and `..` segments so a move can never escape the project
    // even if root resolution is wrong (1a5acfc0).
    if a.new_rel_path.is_empty()
        || std::path::Path::new(&a.new_rel_path).components().any(|c| {
            !matches!(
                c,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )
        })
    {
        return Err(super::LibrarianRecoverableError::new(format!(
            "new_rel_path '{}' must be a non-empty relative path with no '..' or absolute segments",
            a.new_rel_path
        )));
    }

    let project = super::derived_checkout_for_write(ctx)?;
    let target = super::write_target::resolve_for_write(project, "id", &a.id).await?;

    // `new_rel_path` is relative to the repository root, the same root the index's `rel_path` is.
    let root_path = project.git_root.clone();
    let old_full = target.abs_path.clone();
    let new_full = root_path.join(&a.new_rel_path);
    let roots = super::managed_roots(ctx);

    // Spelling is checked above; RESOLUTION is checked here. `esc/sub/moved.md` with `esc` a link out
    // of the repository passed the spelling check, and `create_dir_all` built `sub` outside, `rename`
    // moved the document there and `moved: true` came back (measured). The SOURCE is the mirror: a
    // file below a link directory would have the OUTSIDE file renamed into the repository. Both go
    // through the SAME decision `doc(update)` and `doc(delete)` make (`util::door_root`), before
    // anything is created.
    crate::librarian::util::refuse_catalogued_path_outside_repo(&roots, &new_full, "move to")?;
    if let Some(src_parent) = old_full.parent() {
        crate::librarian::util::refuse_catalogued_dir_outside_repo(
            &roots,
            src_parent,
            "move from",
        )?;
    }

    if new_full.exists() {
        return Err(destination_occupied(&a.new_rel_path));
    }

    // The content is read BEFORE anything moves, and a file that cannot be read as text is refused
    // here: the archive guard and the protected-file guard below judge it. Through the read door: a
    // file that resolves outside its repository is refused before anything moves.
    let content_before = read_before_moving(roots.clone(), &target.rel_path, &old_full)?;

    // Moving a `fixed`/`mitigated` bug under `archive/` takes it out of doctor's
    // `terminal_status_without_fix_anchor` (which skips archive paths) exactly as
    // `update`'s flip to `archived` does, so the same guard runs here, over the kind and the status
    // of the document's row in the derived index. A record already under `archive/` was already
    // outside that check, so a move within it is not guarded.
    // docs/issues/archive/2026-09-28-archived-without-fix-provenance-is-unchecked.md
    if super::doctor::in_archive_dir(&new_full) && !super::doctor::in_archive_dir(&old_full) {
        super::doctor::refuse_unanchored_archive(
            &target.row.kind,
            &target.row.status,
            &content_before,
            "move",
        )?;
    }

    // A move carries the file's bytes to the destination without passing through
    // `atomic_write`, so the guard on codescout's own config files has to be asked here
    // too: otherwise a markdown file holding `[security] profile = "root"` could be moved
    // onto `.codescout/project.toml` (measured: it landed).
    crate::config::protected_files::check_write_shown(&new_full, &content_before, &a.new_rel_path)
        .map_err(|msg| anyhow::anyhow!(msg))?;

    if let Some(parent) = new_full.parent() {
        std::fs::create_dir_all(parent)?;
    }

    // Published without replacing: `std::fs::rename` replaces whatever is at the destination, and a
    // file can appear there after the `exists` check above (a concurrent `doc(create)` or a
    // hand-made file). `rename_no_clobber` links, then removes the old name, so an occupied
    // destination is refused with the file still at the source. A failed removal of the old name
    // takes the link back, so the file is at one path unless that rollback fails too (the error then
    // says so) or the process dies between the link and the remove. On a file system without hard
    // links `rename_no_clobber` falls back to check-then-rename, which a concurrent creator can race.
    // Windows: the link step is `CreateHardLinkW`; whether it links a symlink source itself or
    // follows it is unverified (the Unix `linkat` does not follow).
    if let Err(e) = crate::util::fs::rename_no_clobber(&old_full, &new_full) {
        if e.kind() == std::io::ErrorKind::AlreadyExists
            && std::fs::symlink_metadata(&new_full).is_ok()
        {
            return Err(destination_occupied(&a.new_rel_path));
        }
        return Err(e.into());
    }

    // The moved file's own relative links: a link `(sibling.md)` read from the old folder names another
    // file from the new one. Run right after the rename and before the key rewrite, which reads the
    // file again, so both halves edit the text the other left. A file the write door refuses is
    // reported in `outbound_links_failed`; the move stands.
    let links = match new_full.strip_prefix(&root_path) {
        Ok(new_rel) => fix_outbound_links(
            &roots,
            &target.rel_path,
            &to_forward_slash(new_rel),
            &new_full,
        ),
        Err(_) => LinkFix::default(),
    };

    // Scanned AFTER the move, so it reads the tree the caller is about to commit rather
    // than the one they started from, and excludes the artifact's own new path — a file
    // carrying its former slug in a superseded note cites itself, which is not work.
    // Scans the DATED stem first, then the dateless slug too when the stem has that shape
    // (`dateless_slug`'s doc comment says why: issue-clusters Members lines cite by the
    // dateless form on purpose). Either scan failing to run makes the whole result `None`
    // rather than silently reporting only the half that succeeded.
    let citing = old_full
        .file_stem()
        .and_then(|s| s.to_str())
        .and_then(|stem| citations_with_dated_flag(&root_path, stem, &a.new_rel_path));
    let citing_files: Option<Vec<String>> = citing
        .as_ref()
        .map(|v| v.iter().map(|(p, _)| p.clone()).collect());

    // Whether this move keeps the artifact's file STEM, which decides whether anything can
    // be cleared at all. Found by naming the claim rather than by reading more code: a
    // dateless-slug citation is untouched by a move only because the slug itself survives,
    // and `new_rel_path` is arbitrary — a move that RENAMES the stem breaks slug citations
    // exactly as hard as path ones. So when the stem changes, nothing is cleared and the
    // caller is told why rather than shown an empty list to interpret.
    let stem_preserved = old_full.file_stem().and_then(|s| s.to_str())
        == std::path::Path::new(&a.new_rel_path)
            .file_stem()
            .and_then(|s| s.to_str());

    // THE KEY HALF of the same obligation: a key is the file stem (the folder, for a `README.md`), so
    // a move that changes it strands every `[[oldkey]]` citation in the corpus. Run AFTER the
    // rename, so that nothing in it can undo or abort the move: a file the write door refuses is
    // reported in `key_citations_failed` and the rest are still rewritten.
    let key_rewrite = match new_full.strip_prefix(&root_path) {
        Ok(new_rel) => rewrite_key_citations(
            &roots,
            &root_path,
            &target.rel_path,
            &to_forward_slash(new_rel),
            &new_full,
        ),
        Err(_) => KeyRewrite::default(),
    };

    // THE PATH HALF: the live markdown files that cite the old path or link to it, pointed at the new
    // one (`fix_inbound_paths`). Records and files outside the key space keep the old path. Run after
    // the key half, which has rewritten some of the same files: each reads the file from disk.
    let inbound = match (&citing_files, new_full.strip_prefix(&root_path)) {
        (Some(files), Ok(new_rel)) => fix_inbound_paths(
            &roots,
            &root_path,
            &ctx.rules,
            files,
            &target.rel_path,
            &to_forward_slash(new_rel),
            &new_full,
        ),
        _ => InboundFix::default(),
    };

    Ok(json!({
        // The key half of the move (`rewrite_key_citations`). `old_key` and `new_key` are `null`
        // when that side's path has no key (a name outside `^[a-z0-9]+(-[a-z0-9]+)*$`).
        // `key_rewrite_skipped` is `null` when the rewrite ran and a reason when it was withheld,
        // so an empty `key_citations_rewritten` never has to be read as "checked, found none".
        // Every path in `key_citations_rewritten` was edited on disk and goes in the same commit
        // as the move.
        "old_key": key_rewrite.old_key,
        "new_key": key_rewrite.new_key,
        "key_changed": key_rewrite.changed,
        "key_citations_rewritten": key_rewrite
            .rewritten
            .iter()
            .map(|(path, count)| json!({ "path": path, "count": count }))
            .collect::<Vec<_>>(),
        "key_citations_failed": key_rewrite
            .failed
            .iter()
            .map(|(path, error)| json!({ "path": path, "error": error }))
            .collect::<Vec<_>>(),
        "key_rewrite_skipped": key_rewrite.skipped,
        // The relative links of the moved file that the move broke, pointed at their targets again
        // (`fix_outbound_links`); `outbound_links_failed` is the reason the write door refused the
        // file, `null` when it did not. The links of OTHER files to the moved file are the path half
        // (`path_citations_rewritten`).
        "outbound_links_rewritten": links.rewritten,
        "outbound_links_failed": links.failed,
        // The files the key half and the path half edited, other than the moved file itself, as absolute paths like
        // `stage_together`. They go in the same commit as the move: a caller who follows
        // `stage_together` alone commits the move without them, and on a shared index a peer's
        // commit then takes them up.
        "stage_also": key_rewrite
            .rewritten
            .iter()
            .chain(&inbound.rewritten)
            .map(|(path, _)| to_forward_slash(&root_path.join(path)))
            .filter(|abs| *abs != to_forward_slash(&new_full))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>(),
        // The live files whose path citations and relative links to the old path were pointed at the
        // new one, and the files that could not be: the write door refused them, or the old path is
        // in their frontmatter, which is never edited. Records and files outside the key space are
        // in neither list: `inbound_citations_recorded` names the records.
        "path_citations_rewritten": inbound
            .rewritten
            .iter()
            .map(|(path, count)| json!({ "path": path, "count": count }))
            .collect::<Vec<_>>(),
        "path_citations_failed": inbound
            .failed
            .iter()
            .map(|(path, error)| json!({ "path": path, "error": error }))
            .collect::<Vec<_>>(),
        "old_abs_path": to_forward_slash(&old_full),
        "new_abs_path": to_forward_slash(&new_full),
        // A move is a tracked DELETION plus an untracked ADDITION, so every
        // selector defined over index entries — `git add -u`, `git commit -a` —
        // enumerates only the first half and silently undoes the archive with a
        // green commit. Both paths were always reported; what the caller could not
        // read off two adjacent fields is that they must be staged TOGETHER, so the
        // imperative is carried here rather than left to be inferred.
        // docs/issues/archive/2026-09-02-tracked-only-staging-commits-half-an-archive-move.md
        // The number that decides whether this archive is a ONE-file commit or a
        // thirteen-file one, and the only field here computed from the repo rather than
        // from an index. Every path in it cites the location this move just
        // invalidated, and each must be re-pointed in the SAME commit: `audit_doc_refs`
        // scores a live path-shaped citation that no longer resolves at `high`, and
        // ordinary backticks are not an escape from it.
        //
        // Deliberately NOT derived from `cites` edges, and that is the whole point of the
        // field. An index holds markdown documents only, so a citation inside a `.rs`
        // comment can never become an edge. Measured 2026-09-09 against
        // `docs/issues/archive/2026-09-01-peer-idle-timeout-test-is-the-third-load-sensitive-step.md`:
        // the link graph held THREE incoming `cites` and a repo scan found THIRTEEN citing
        // files, three of them source. Reporting the edge count would have been a plausible
        // number wrong by 4x, and a caller acting on it archives the file and reds CI on ten
        // live citations — which is the bug this field exists for, met by hand first.
        //
        // `null` means the scan could not run, NOT that nothing cites the old path.
        "inbound_path_citations": citing_files
            .as_ref()
            .map(|f| f.iter().take(CITATION_SAMPLE).cloned().collect::<Vec<_>>()),
        // Carried BESIDE the list because the list is capped, and a sample presented as a
        // complete population is its own defect class. The count is what a caller sizes the
        // commit from; the sample is only what they start with.
        "inbound_path_citation_count": citing_files.as_ref().map(|f| f.len()),
        // The subset of the SAME CAPPED ENTRIES above that cannot cite the old path, because
        // they never mention its dated stem. Projected from one capped vector rather than
        // scanned again, so the two lists correspond by construction — two independently
        // `.take(CITATION_SAMPLE)`-ed samples could not be subtracted from one another, which
        // is `IC-13` (a capped result presented as complete) built into the seam.
        //
        // Named for what it CLAIMS, and the claim is sound in this direction only: a file
        // with no mention of `2026-09-14-foo` cannot hold a citation of
        // `docs/issues/2026-09-14-foo.md`. The complement is deliberately NOT published as
        // "needs re-pointing" — a file that does mention the dated stem may be citing a bare
        // stem that survives the move, and the over-reporting scan cannot tell. Everything
        // not listed here is "look at it", which is what the caller was already doing to all
        // of them.
        //
        // EMPTY WHEN THE STEM CHANGED, and the sibling flag is what says so: slug citations
        // survive a move only because the slug does, so a rename clears nothing. An empty
        // list on its own would read as "we checked and found none", which is a different
        // fact from "we could not clear anything here".
        "inbound_citations_cleared": citing.as_ref().map(|v| {
            if !stem_preserved {
                return Vec::new();
            }
            v.iter()
                .take(CITATION_SAMPLE)
                .filter(|(_, dated)| !*dated)
                .map(|(p, _)| p.clone())
                .collect::<Vec<_>>()
        }),
        // Carried BESIDE `inbound_citations_cleared` because the two only disambiguate as a pair.
        "citation_stem_preserved": stem_preserved,
        // The subset of the SAME CAPPED ENTRIES that are records: an archived document, a dated
        // snapshot, or any path a rule of `.codescout/librarian.toml` marks so
        // ([`crate::librarian::classify::is_record`]). A record states what was true when it was
        // written, so its old path is history and stays: re-pointing it rewrites the record. Every
        // other listed file is live. Projected from the one capped vector, like the field above.
        // `null` when the scan could not run.
        "inbound_citations_recorded": citing_files.as_ref().map(|f| {
            f.iter()
                .take(CITATION_SAMPLE)
                .filter(|p| crate::librarian::classify::is_record(&ctx.rules, p))
                .cloned()
                .collect::<Vec<_>>()
        }),
        "stage_together": [to_forward_slash(&old_full), to_forward_slash(&new_full)],
        // Deliberately path-free. `stage_together` is relativized by
        // `path_strip::PATH_KEYS` and a prose string is not, so a path embedded here
        // would render absolute beside a relative sibling.
        //
        // The confirmation names two PROPERTIES — staged-ness and content — and warns
        // against the LETTER, because `R` is monotone in both directions and failed in
        // each. It vanishes when the archive is most correct (writing the outcome, SHA
        // and patch-id into the body before moving drops similarity to 44%, under git's
        // 50% default), and it appears when the archive is most broken (a destination
        // holding a stale copy is ~95% similar, so a bad move renders identically).
        // Two sessions were misled in opposite directions by the same sentence:
        // docs/issues/archive/2026-09-08-the-archive-move-confirmation-signal-is-a-letter-not-staged-ness.md
        // docs/trackers/archive/bug-fix-session-log.md § F-111
        "stage_hint": "Stage both halves of this move together — `git add -- <old> <new>` \
                       using the two entries of `stage_together` — then confirm in `git \
                       status --short` that both halves are STAGED, i.e. lettered in \
                       column 1: either one `R` line, or a `D` plus an `A`. A leading \
                       space (` D`) or a `??` is half-staged. Do NOT confirm on the `R` \
                       alone — it is a SIMILARITY verdict, not a staging or a content one: \
                       the same body-rewriting archive flow has measured 44%, 55% and 58%, \
                       straddling git's 50% default, so a PRESENT `R` is not evidence your \
                       archive was shallow and an ABSENT one is not evidence anything is \
                       wrong; and it appears identically when the destination holds a \
                       STALE copy. For content, check the destination \
                       for something you wrote just before the move. `git add -u` and `git \
                       commit -a` are defined over paths that already have an index entry, \
                       so they take the deletion and never enumerate the addition, which \
                       undoes the archive without reporting anything.",
        "moved": true
    }))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::librarian::{
        tools::{
            mv,
            testfixture::{derived_ctx, plain},
            ToolContext,
        },
        workspace::{Root, WorkspaceConfig},
    };

    /// A context over the git checkout at `root` that has opted in (the committed ignore line), whose
    /// derived index reads `files` (committed).
    fn checkout_ctx(root: &std::path::Path, files: &[(&str, &str)]) -> ToolContext {
        let ignore = format!("{}\n", crate::librarian::derived::guard::IGNORE_LINE);
        let mut all = vec![(".gitignore", ignore.as_str())];
        all.extend_from_slice(files);
        crate::librarian::derived::testkit::committed_checkout(root, &all);
        let root = std::fs::canonicalize(root).unwrap();
        derived_ctx(plain(&root))
    }

    /// `docs/trackers/foo.md` (key `foo`) in the checkout at `tmp`, with a stale 16-hex `id:` in its
    /// frontmatter.
    fn mk_ctx(tmp: &std::path::Path) -> ToolContext {
        checkout_ctx(
            tmp,
            &[(
                "docs/trackers/foo.md",
                "---\nid: aabbccdd11223344\nkind: tracker\n---\n# Foo\n",
            )],
        )
    }

    /// A move must name the STAGING ACTION, not merely the two paths.
    ///
    /// **The regression test the bug file proposed would have passed against the
    /// defect, and that is the finding.**
    /// `docs/issues/archive/2026-09-02-tracked-only-staging-commits-half-an-archive-move.md`
    /// § *Tests added* specifies that "a regression test would assert that a `move`
    /// response names both paths" — but `old_abs_path` / `new_abs_path` were already
    /// emitted unconditionally when that file was written, so the proposed assertion
    /// is green on the broken shape. What was missing was never the data.
    ///
    /// Measured 2026-09-02: one session ran six archive moves in a row, read both
    /// path fields in all six responses, and still had to consult that file's
    /// § *Workarounds* to learn that `git add -u` takes only the tracked deletion.
    /// Data presence did not produce the action across six consecutive
    /// opportunities, which is why this asserts on the imperative.
    ///
    /// `stage_hint` deliberately carries no path of its own: `stage_together` is
    /// relativized by `path_strip::PATH_KEYS` and a prose string is not, so a path
    /// embedded here would print absolute beside a relative sibling.
    ///
    /// Mutation this kills: deleting `stage_together` / `stage_hint` and keeping the
    /// two path fields — exactly the shape that shipped.
    #[tokio::test]
    async fn move_names_the_staging_action_not_only_the_two_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx(tmp.path());

        let result = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "foo",
                "new_rel_path": "docs/archive/foo.md"
            }),
        )
        .await
        .unwrap();

        let pair = result["stage_together"]
            .as_array()
            .expect("stage_together must be an array naming both halves of the move");
        assert_eq!(pair.len(), 2, "both halves, in `git add` order: {pair:?}");
        assert!(
            pair[0].as_str().unwrap().ends_with("docs/trackers/foo.md"),
            "first element is the vanished path — the tracked deletion: {pair:?}"
        );
        assert!(
            pair[1].as_str().unwrap().ends_with("docs/archive/foo.md"),
            "second element is the new path — the untracked addition: {pair:?}"
        );

        let hint = result["stage_hint"]
            .as_str()
            .expect("stage_hint must name the command rather than leave it inferred");
        assert!(
            hint.contains("git add --"),
            "the hint must name the pathspec form that works: {hint}"
        );
        assert!(
            hint.contains("git add -u"),
            "the hint must name the selector that silently half-stages: {hint}"
        );
        assert!(
            hint.contains("git status --short"),
            "the hint must name the command that confirms the staging landed: {hint}"
        );
        // WHAT that command must show is asserted by
        // `the_archive_confirmation_names_staged_ness_and_content_on_both_surfaces`.
        // This assertion read `hint.contains('R')` until 2026-09-08 and was doubly wrong:
        // it pinned the letter this bug removed, and a bare `contains('R')` matches any
        // capital R in any word, so it never discriminated the rename line at all.
    }
    /// A scan that cannot run reports `None` (`null` in the answer), never an empty list.
    ///
    /// The tmp directory is not a git repo, so `git grep` fails outright. An empty list here
    /// would assert "nothing cites the old path" on no evidence — which is the exact defect
    /// the `inbound_path_citations` field was added to prevent, reproduced one layer down
    /// inside the prevention: a caller cannot tell a measured zero from an unasked question
    /// unless the two are spelled differently. `call` runs inside a git checkout, so the scan is
    /// asked here, where it can be made to fail.
    ///
    /// Mutation this kills: `.unwrap_or_default()` on the scan result, or returning
    /// `Some(vec![])` instead of `None` when git exits non-zero.
    #[test]
    fn a_citation_scan_that_cannot_run_reports_null_not_an_empty_list() {
        let tmp = tempfile::tempdir().unwrap();

        assert_eq!(
            super::citations_with_dated_flag(tmp.path(), "foo", "docs/archive/foo.md"),
            None,
            "no git repo means the scan never ran; an empty list would claim it found nothing"
        );
        assert_eq!(
            super::files_mentioning(tmp.path(), "foo", ""),
            None,
            "the path scan reports the same for the same reason"
        );
    }

    /// The scan must see a citing file that is UNTRACKED.
    ///
    /// **Untracked is the case that matters, not an edge case.** On this shared checkout the
    /// citing file is routinely another session's work in progress, and a citation in an
    /// uncommitted file breaks exactly as hard as a committed one. Dropping `--untracked`
    /// from the `git grep` leaves this test's citer invisible and the count at 0 — a green
    /// tree and a confident wrong number.
    ///
    /// The fixture's citer is deliberately never `git add`ed. **Do not "tidy" this by staging
    /// it**: staged or committed, the assertion passes with or without `--untracked` and stops
    /// discriminating, which no assertion in this file could then catch.
    ///
    /// Mutations this kills: removing `--untracked`; returning the catalog's `cites` edges
    /// instead of a repo scan (there are none here, so the count would be 0).
    #[tokio::test]
    async fn the_citation_scan_sees_an_untracked_citing_file() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx(tmp.path());

        assert!(
            std::process::Command::new("git")
                .arg("-C")
                .arg(tmp.path())
                .arg("init")
                .output()
                .is_ok_and(|o| o.status.success()),
            "fixture needs a git repo for the scan to run at all"
        );

        // The artifact's OWN body must cite its own old path — a superseded note, which is the
        // ordinary real case. This line is load-bearing and was added after a scout found the
        // self-exclusion assertion below could not fail without it: `mk_ctx` seeds the body as
        // `# Foo`, capital, and the scan is case-sensitive, so the artifact never matched its
        // own stem and the exclusion was never exercised. Delete this write and that assertion
        // goes green whether or not the filter exists.
        let src = tmp.path().join("docs/trackers/foo.md");
        let seeded = std::fs::read_to_string(&src).unwrap();
        std::fs::write(&src, format!("{seeded}\nformerly `docs/trackers/foo.md`\n")).unwrap();

        // Never staged. See the doc comment — the untracked-ness is the load-bearing detail.
        let citer = tmp.path().join("docs/notes-citing-foo.md");
        std::fs::create_dir_all(citer.parent().unwrap()).unwrap();
        std::fs::write(&citer, "see `docs/trackers/foo.md` for the rationale\n").unwrap();

        let result = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "foo",
                "new_rel_path": "docs/archive/foo.md"
            }),
        )
        .await
        .unwrap();

        let listed: Vec<String> = result["inbound_path_citations"]
            .as_array()
            .expect("the scan ran, so the list must be present rather than null")
            .iter()
            .map(|v| v.as_str().unwrap_or_default().to_string())
            .collect();

        assert!(
            listed.iter().any(|p| p.ends_with("notes-citing-foo.md")),
            "the untracked citer must be named so the caller can re-point it: {listed:?}"
        );
        assert!(
            !listed.iter().any(|p| p.ends_with("docs/archive/foo.md")),
            "the artifact's own new path is not a citation of itself: {listed:?}"
        );
        assert_eq!(
            result["inbound_path_citation_count"].as_u64(),
            Some(listed.len() as u64),
            "with a list this short the count and the sample must agree; they diverge only \
         above the cap, and a count that disagrees below it means one of them is derived \
         from the wrong set"
        );
    }

    /// REPRODUCTION for the reported bug (docs/issues/2026-09-13-inbound-path-citations-cannot-
    /// see-a-slug-form-citation.md): does a citation written as a bare SLUG, with no path
    /// wrapper at all, get missed?
    ///
    /// `files_mentioning` greps for `old_full.file_stem()` -- which for a dated-slug filename
    /// IS the slug -- as a plain `-F` substring, so a bare-slug mention should already be a
    /// substring hit with no path syntax required. This test exists to settle empirically
    /// whether that reasoning holds, per the reported bug's own admission that its root cause
    /// was "not established in code; the behaviour is black-box so far".
    #[tokio::test]
    async fn the_citation_scan_sees_a_bare_slug_with_no_path_wrapper() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx(tmp.path());

        assert!(
            std::process::Command::new("git")
                .arg("-C")
                .arg(tmp.path())
                .arg("init")
                .output()
                .is_ok_and(|o| o.status.success()),
            "fixture needs a git repo for the scan to run at all"
        );

        // No path syntax anywhere -- exactly the form the reported bug claims is invisible.
        let citer = tmp
            .path()
            .join("docs/trackers/issue-clusters/ic-example.md");
        std::fs::create_dir_all(citer.parent().unwrap()).unwrap();
        std::fs::write(&citer, "**Members:** foo\n").unwrap();

        let result = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "foo",
                "new_rel_path": "docs/archive/foo.md"
            }),
        )
        .await
        .unwrap();

        let listed: Vec<String> = result["inbound_path_citations"]
            .as_array()
            .expect("the scan ran, so the list must be present rather than null")
            .iter()
            .map(|v| v.as_str().unwrap_or_default().to_string())
            .collect();

        assert!(
            listed.iter().any(|p| p.ends_with("ic-example.md")),
            "a bare-slug citation with no path wrapper must be found: {listed:?}"
        );
    }

    /// SECOND reproduction, credited to a peer's correction of the first
    /// (`c57e9f7272b36f3f` § Summary/Root cause, updated 2026-09-13): the real
    /// mechanism was the DATE PREFIX, not the path wrapper. `files_mentioning` searched only
    /// for the artifact's dated file stem (`2026-09-13-example-bug`), but every
    /// `**Members:**` line under `docs/trackers/issue-clusters/` cites members by the
    /// DATELESS slug (`example-bug`) on purpose -- a cluster member's identity has to
    /// survive an archive move, and `scripts/pre-commit-ledger-counts.py`'s `_stem()`
    /// already strips the date for exactly that reason. Fixed by also searching the
    /// dateless form (`dateless_slug`) and merging both scans.
    ///
    /// `the_citation_scan_sees_a_bare_slug_with_no_path_wrapper` above does not exercise this
    /// -- it varies the path-wrapper dimension while holding the date-prefix dimension
    /// constant (its fixture's stem, "foo", has no date to begin with), so it could not have
    /// failed in the direction this bug reported.
    #[tokio::test]
    async fn the_citation_scan_finds_a_dateless_slug_citation() {
        let (tmp, ctx) = cleared_fixture().await;

        // The dateless form, exactly how an issue-clusters Members line cites it -- no
        // date, no path, no backticks even, since the ledger's own text above omits them
        // half the time too.
        let citer = tmp
            .path()
            .join("docs/trackers/issue-clusters/ic-example.md");
        std::fs::create_dir_all(citer.parent().unwrap()).unwrap();
        std::fs::write(&citer, "**Members:** example-bug\n").unwrap();

        let result = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "2026-09-13-example-bug",
                "new_rel_path": "docs/issues/archive/2026-09-13-example-bug.md"
            }),
        )
        .await
        .unwrap();

        let listed: Vec<String> = result["inbound_path_citations"]
            .as_array()
            .expect("the scan ran, so the list must be present rather than null")
            .iter()
            .map(|v| v.as_str().unwrap_or_default().to_string())
            .collect();

        assert!(
            listed.iter().any(|p| p.ends_with("ic-example.md")),
            "a dateless-slug citation must be found: {listed:?}"
        );
    }
    /// Fixture for the four `inbound_citations_cleared` cases below: a dated-stem artifact in a
    /// real git repo, ready for citers to be written around it. Returns the tempdir and ctx.
    ///
    /// Factored because four tests need the identical seven-step setup and a divergence between
    /// any two of them would be invisible — fixture construction only; every assertion stays in
    /// the test that makes it.
    #[cfg(test)]
    async fn cleared_fixture() -> (tempfile::TempDir, super::ToolContext) {
        fixture_at(
            "docs/issues/2026-09-13-example-bug.md",
            "aabbccdd11223399",
            "# Example Bug\n",
        )
        .await
    }

    /// The setup `cleared_fixture` documents, for any artifact path and id: one document with a
    /// frontmatter `id:` in a real git checkout that has opted in. `body` follows the frontmatter.
    #[cfg(test)]
    async fn fixture_at(
        rel: &str,
        id: &str,
        body: &str,
    ) -> (tempfile::TempDir, super::ToolContext) {
        let tmp = tempfile::tempdir().unwrap();
        let text = format!("---\nid: {id}\nkind: bug\n---\n{body}");
        let ctx = checkout_ctx(tmp.path(), &[(rel, text.as_str())]);
        (tmp, ctx)
    }

    #[cfg(test)]
    fn write_citer(tmp: &tempfile::TempDir, rel: &str, body: &str) {
        let p = tmp.path().join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, body).unwrap();
    }

    #[cfg(test)]
    fn names(v: &serde_json::Value, key: &str) -> Vec<String> {
        v[key]
            .as_array()
            .unwrap_or_else(|| panic!("{key} must be present rather than null"))
            .iter()
            .map(|x| x.as_str().unwrap_or_default().to_string())
            .collect()
    }

    /// THE CORE DISCRIMINATION, and the reason this field exists.
    ///
    /// Two citers, identical in every way the old field could see: both are markdown, both are
    /// reported in `inbound_path_citations`, and both were indistinguishable to a caller who
    /// had to re-run the grep per entry to tell them apart. They take OPPOSITE remedies — the
    /// path citation is dead and must be re-pointed; editing the slug citation would convert an
    /// `IC-N` Members line into the path form that the scan was once blind to.
    ///
    /// NON-VACUOUS BY CONSTRUCTION: asserts a present entry AND an absent one, so a `cleared`
    /// that returned everything and a `cleared` that returned nothing both fail. A test that
    /// only checked the slug file was listed would pass against `cleared == all`.
    #[tokio::test]
    async fn a_slug_only_citation_is_cleared_and_a_path_citation_is_not() {
        let (tmp, ctx) = cleared_fixture().await;

        // Cites the DATELESS slug only — the house form of every issue-clusters Members line.
        write_citer(
            &tmp,
            "docs/trackers/issue-clusters/ic-example.md",
            "**Members:** example-bug\n",
        );
        // Cites the full OLD PATH — dead the instant the move lands.
        write_citer(
            &tmp,
            "src/thing.rs",
            "// BUG docs/issues/2026-09-13-example-bug.md\n",
        );

        let result = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "2026-09-13-example-bug",
                "new_rel_path": "docs/issues/archive/2026-09-13-example-bug.md"
            }),
        )
        .await
        .unwrap();

        let listed = names(&result, "inbound_path_citations");
        let cleared = names(&result, "inbound_citations_cleared");

        assert!(
            listed.iter().any(|p| p.ends_with("ic-example.md"))
                && listed.iter().any(|p| p.ends_with("thing.rs")),
            "both citers must still appear in the union, which is unchanged: {listed:?}"
        );
        assert!(
            cleared.iter().any(|p| p.ends_with("ic-example.md")),
            "a slug-only citer cannot hold a path citation, so it must be cleared: {cleared:?}"
        );
        assert!(
            !cleared.iter().any(|p| p.ends_with("thing.rs")),
            "a citer of the old PATH must never be cleared: {cleared:?}"
        );
        assert_eq!(
            result["citation_stem_preserved"], true,
            "this move keeps the stem, which is what makes clearing sound at all"
        );
    }

    /// A file citing BOTH forms is not cleared — the conservative direction.
    ///
    /// `dedup()` collapses a file that matched both scans into one entry, so the flag has to be
    /// a property of the SET MEMBERSHIP rather than of the last scan to touch it. Build this
    /// wrong (`dated` overwritten by the dateless pass) and the file reads as cleared while
    /// holding a dead path citation, which is the one outcome worse than the original defect:
    /// it tells the caller to skip a file that genuinely breaks.
    #[tokio::test]
    async fn a_file_citing_both_forms_is_not_cleared() {
        let (tmp, ctx) = cleared_fixture().await;

        write_citer(
            &tmp,
            "docs/trackers/issue-clusters/ic-both.md",
            "**Members:** example-bug\n\nSee docs/issues/2026-09-13-example-bug.md for the full account.\n",
        );

        let result = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "2026-09-13-example-bug",
                "new_rel_path": "docs/issues/archive/2026-09-13-example-bug.md"
            }),
        )
        .await
        .unwrap();

        let listed = names(&result, "inbound_path_citations");
        let cleared = names(&result, "inbound_citations_cleared");

        assert!(
            listed.iter().any(|p| p.ends_with("ic-both.md")),
            "the citer must be in the union: {listed:?}"
        );
        assert!(
            !cleared.iter().any(|p| p.ends_with("ic-both.md")),
            "a file holding BOTH forms holds a dead path citation and must not be cleared: {cleared:?}"
        );
    }

    /// A move that RENAMES the stem clears nothing, and says why.
    ///
    /// Found by naming the claim rather than by reading code: "a slug citation is unaffected by
    /// this move" is sound only because the slug survives it. `new_rel_path` is arbitrary, so a
    /// move that changes the stem breaks slug citations exactly as hard as path ones. Without
    /// this branch the field would clear an `IC-N` Members line that a rename had just killed —
    /// a confident wrong answer in the direction that loses data.
    ///
    /// The boolean is asserted beside the empty list on purpose: an empty list alone reads as
    /// "checked, found none", which is a different fact from "could clear nothing here".
    #[tokio::test]
    async fn a_move_that_renames_the_stem_clears_nothing_and_says_so() {
        let (tmp, ctx) = cleared_fixture().await;

        write_citer(
            &tmp,
            "docs/trackers/issue-clusters/ic-example.md",
            "**Members:** example-bug\n",
        );

        let result = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "2026-09-13-example-bug",
                "new_rel_path": "docs/issues/archive/2026-09-13-renamed-bug.md"
            }),
        )
        .await
        .unwrap();

        assert_eq!(
            result["citation_stem_preserved"], false,
            "the stem changed, and the flag is the only surface saying so"
        );
        assert!(
            names(&result, "inbound_citations_cleared").is_empty(),
            "a rename kills slug citations too, so nothing may be cleared: {:?}",
            result["inbound_citations_cleared"]
        );
        assert!(
            names(&result, "inbound_path_citations")
                .iter()
                .any(|p| p.ends_with("ic-example.md")),
            "the citer is still reported as work — only the CLEARING is withheld"
        );
    }
    #[cfg(test)]
    async fn move_to(ctx: &super::ToolContext, id: &str, new_rel: &str) -> serde_json::Value {
        mv::call(
            ctx,
            serde_json::json!({ "action": "move", "id": id, "new_rel_path": new_rel }),
        )
        .await
        .unwrap()
    }

    #[cfg(test)]
    fn read_rel(tmp: &tempfile::TempDir, rel: &str) -> String {
        std::fs::read_to_string(tmp.path().join(rel)).unwrap()
    }

    /// THE BUG THIS BLOCK EXISTS FOR: a key is the lowercase file stem, so a move that renames the
    /// stem changes the key, and every `[[oldkey]]` in another document stopped naming a file.
    /// `move` reported the citing files and rewrote none of them.
    ///
    /// Asserted on the BYTES of the citing file, not on a count: a response that says
    /// `rewritten: 2` over an unchanged file is the failure this test must not accept. The code
    /// span holds the old key on purpose, because a citation inside code is no citation
    /// (`extract_spanned`), and a rewrite that touched it would damage a document that cites nothing.
    #[tokio::test]
    async fn a_move_that_changes_the_key_rewrites_the_key_citations_of_other_documents() {
        let (tmp, ctx) = cleared_fixture().await;
        write_citer(
            &tmp,
            "docs/a.md",
            "See [[2026-09-13-example-bug]] and [[2026-09-13-example-bug:F-1|the first]].\n\n\
             In code: `[[2026-09-13-example-bug]]`.\n",
        );

        let result = move_to(
            &ctx,
            "2026-09-13-example-bug",
            "docs/issues/archive/2026-09-13-renamed-bug.md",
        )
        .await;

        assert_eq!(
            read_rel(&tmp, "docs/a.md"),
            "See [[2026-09-13-renamed-bug]] and [[2026-09-13-renamed-bug:F-1|the first]].\n\n\
             In code: `[[2026-09-13-example-bug]]`.\n",
            "both citations take the new key, the label stays, the code span is left alone"
        );
        assert_eq!(result["key_changed"], true);
        assert_eq!(result["old_key"], "2026-09-13-example-bug");
        assert_eq!(result["new_key"], "2026-09-13-renamed-bug");
        assert_eq!(
            result["key_citations_rewritten"],
            serde_json::json!([{ "path": "docs/a.md", "count": 2 }]),
        );
        assert_eq!(result["key_citations_failed"], serde_json::json!([]));
        assert!(
            result["key_rewrite_skipped"].is_null(),
            "nothing was withheld: {}",
            result["key_rewrite_skipped"]
        );
    }

    /// A committed entry file of a box (`files/<key>/*.md`) cites like any other markdown, so a move
    /// that changes the key rewrites it; the move answer already names it among the citing files. It
    /// holds no key: an attachment whose name is the old key withholds nothing. A local entry file
    /// (`.hidden/`) is never rewritten, because the rewritten files are staged and a local file is
    /// never committed.
    #[tokio::test]
    async fn a_move_rewrites_the_citations_of_a_committed_entry_file_and_no_local_one() {
        let (tmp, ctx) = cleared_fixture().await;
        let box_dir = "docs/boxes/bugs/bugs";
        let notes = format!("{box_dir}/files/2026-01-01-k/notes.md");
        let local = format!("{box_dir}/.hidden/2026-01-01-k/local.md");
        write_citer(&tmp, &notes, "See [[2026-09-13-example-bug]].\n");
        write_citer(&tmp, &local, "See [[2026-09-13-example-bug]].\n");
        // A capture of the box named like the key: no document of the index (a box support path),
        // so it neither blocks the move by key nor withholds the rewrite.
        write_citer(
            &tmp,
            &format!("{box_dir}/files/2026-01-01-k/2026-09-13-example-bug.md"),
            "A capture named like the key.\n",
        );

        let result = move_to(
            &ctx,
            "2026-09-13-example-bug",
            "docs/issues/archive/2026-09-13-renamed-bug.md",
        )
        .await;

        assert!(
            result["key_rewrite_skipped"].is_null(),
            "an entry file holds no key: {}",
            result["key_rewrite_skipped"]
        );
        assert_eq!(read_rel(&tmp, &notes), "See [[2026-09-13-renamed-bug]].\n");
        assert_eq!(read_rel(&tmp, &local), "See [[2026-09-13-example-bug]].\n");
        assert_eq!(
            result["key_citations_rewritten"],
            serde_json::json!([{ "path": notes, "count": 1 }]),
        );
        assert!(
            names(&result, "inbound_path_citations").contains(&notes),
            "the answer names the entry file it rewrote among the citing files: {}",
            result["inbound_path_citations"]
        );
    }

    /// A move that keeps the key owes no rewrite, and touches no other file.
    #[tokio::test]
    async fn a_move_that_keeps_the_key_rewrites_nothing() {
        let (tmp, ctx) = cleared_fixture().await;
        let text = "See [[2026-09-13-example-bug]].\n";
        write_citer(&tmp, "docs/a.md", text);

        let result = move_to(
            &ctx,
            "2026-09-13-example-bug",
            "docs/issues/archive/2026-09-13-example-bug.md",
        )
        .await;

        assert_eq!(result["key_changed"], false);
        assert_eq!(read_rel(&tmp, "docs/a.md"), text);
        assert_eq!(result["key_citations_rewritten"], serde_json::json!([]));
    }

    /// The moved file cites its OWN entries by key (`[[key:F-1]]`), so the rename strands those too.
    /// The existing path scan excludes the moved file, because a former slug in a note is not work;
    /// this scan must not, because here the citation is of the file's own key.
    #[tokio::test]
    async fn the_moved_file_s_own_key_citations_are_rewritten() {
        let (tmp, ctx) = fixture_at(
            "docs/issues/2026-09-13-example-bug.md",
            "aabbccdd11223399",
            "# Example Bug\n\nSee [[2026-09-13-example-bug:F-1]] below.\n",
        )
        .await;

        let result = move_to(
            &ctx,
            "2026-09-13-example-bug",
            "docs/issues/archive/2026-09-13-renamed-bug.md",
        )
        .await;

        let moved = read_rel(&tmp, "docs/issues/archive/2026-09-13-renamed-bug.md");
        assert!(
            moved.contains("See [[2026-09-13-renamed-bug:F-1]] below."),
            "the moved file must cite itself by its new key: {moved}"
        );
        assert!(
            moved.contains("id: ") && moved.contains("kind: bug"),
            "the frontmatter of the moved file must survive the citation rewrite: {moved}"
        );
        assert_eq!(
            result["key_citations_rewritten"],
            serde_json::json!([{
                "path": "docs/issues/archive/2026-09-13-renamed-bug.md",
                "count": 1
            }]),
        );
    }

    /// THE BUG THIS BLOCK EXISTS FOR (2026-12-18): `inbound_path_citations` mixed live documents with
    /// audit logs, recorded data and archived issues, and the caller wrote an exclusion list by hand,
    /// or edited a record. The records among the listed files are now named, by the classifier's own
    /// rules: an archive folder, a dated snapshot, and a path a project rule declares so. Asserted
    /// on the exact subset, with a live file that must stay out and a record that must go in.
    #[tokio::test]
    async fn the_records_among_the_citing_files_are_named() {
        let (tmp, mut ctx) = cleared_fixture().await;
        let old = "docs/issues/2026-09-13-example-bug.md";
        for rel in [
            "docs/a.md",                                 // live
            "docs/issues/archive/2026-01-01-old-bug.md", // archived
            "docs/research/2026-02-02-report.md",        // dated snapshot
            ".codescout/audit/2026-12.jsonl",            // a project rule
        ] {
            write_citer(&tmp, rel, &format!("cites {old}\n"));
        }
        let mut rules = crate::librarian::classify::load_rules(
            "[[rule]]\nglob = \"**/.codescout/audit/*.jsonl\"\nkind = \"audit\"\n\
             time_scope = \"dated_snapshot\"\n",
        )
        .unwrap();
        rules.extend(crate::librarian::classify::default_rules().unwrap());
        ctx.rules = Arc::new(rules);

        let result = move_to(
            &ctx,
            "2026-09-13-example-bug",
            "docs/issues/archive/2026-09-13-example-bug.md",
        )
        .await;

        assert_eq!(
            names(&result, "inbound_citations_recorded"),
            vec![
                ".codescout/audit/2026-12.jsonl".to_string(),
                "docs/issues/archive/2026-01-01-old-bug.md".to_string(),
                "docs/research/2026-02-02-report.md".to_string(),
            ],
        );
        assert!(
            names(&result, "inbound_path_citations").contains(&"docs/a.md".to_string()),
            "the live file is listed with the others: {}",
            result["inbound_path_citations"]
        );
    }

    /// THE INBOUND HALF of the bug of 2026-12-18: the files that cite the moved file by path or link
    /// to it kept the dead path, and the caller found them by hand. The live markdown files are
    /// pointed at the new path now, a prose path citation and a relative link (from another folder
    /// and from the same one, `#fragment` kept). Asserted on the BYTES of each file, with every file
    /// that must stay: a record, a source file, and the frontmatter line, which is listed and never
    /// edited.
    #[tokio::test]
    async fn the_live_files_that_cite_the_old_path_are_pointed_at_the_new_one() {
        let (tmp, mut ctx) = cleared_fixture().await;
        // The production rules, whose defaults make an archive folder hold records.
        ctx.rules = Arc::new(crate::librarian::classify::default_rules().unwrap());
        let old = "docs/issues/2026-09-13-example-bug.md";
        let new = "docs/issues/archive/2026-09-13-example-bug.md";
        write_citer(
            &tmp,
            "docs/a.md",
            &format!("See {old} and [l](issues/2026-09-13-example-bug.md#f), [x](other.md).\n"),
        );
        write_citer(
            &tmp,
            "docs/issues/neighbour.md",
            "See [n](2026-09-13-example-bug.md).\n",
        );
        write_citer(
            &tmp,
            "docs/b.md",
            &format!("---\ntitle: B\nsee: {old}\n---\nBody {old}.\n"),
        );
        let record = format!("A record cites {old}.\n");
        write_citer(&tmp, "docs/issues/archive/2026-01-01-old-bug.md", &record);
        let source = format!("// BUG {old}\n");
        write_citer(&tmp, "src/thing.rs", &source);

        let result = move_to(&ctx, "2026-09-13-example-bug", new).await;

        assert_eq!(
            read_rel(&tmp, "docs/a.md"),
            format!(
                "See {new} and [l](issues/archive/2026-09-13-example-bug.md#f), [x](other.md).\n"
            ),
        );
        assert_eq!(
            read_rel(&tmp, "docs/issues/neighbour.md"),
            "See [n](archive/2026-09-13-example-bug.md).\n"
        );
        assert_eq!(
            read_rel(&tmp, "docs/b.md"),
            format!("---\ntitle: B\nsee: {old}\n---\nBody {new}.\n"),
            "the body is rewritten and the frontmatter is kept"
        );
        assert_eq!(
            read_rel(&tmp, "docs/issues/archive/2026-01-01-old-bug.md"),
            record
        );
        assert_eq!(read_rel(&tmp, "src/thing.rs"), source);
        assert_eq!(
            result["path_citations_rewritten"],
            serde_json::json!([
                { "path": "docs/a.md", "count": 2 },
                { "path": "docs/b.md", "count": 1 },
                { "path": "docs/issues/neighbour.md", "count": 1 },
            ]),
        );
        assert_eq!(
            result["path_citations_failed"],
            serde_json::json!([{
                "path": "docs/b.md",
                "error": "the old path is in the frontmatter (line 3): edit it by hand"
            }]),
        );
        let also = names(&result, "stage_also");
        for rel in ["docs/a.md", "docs/b.md", "docs/issues/neighbour.md"] {
            assert!(
                also.iter().any(|p| p.ends_with(rel)),
                "{rel} is staged with the move: {also:?}"
            );
        }
        assert!(
            !also
                .iter()
                .any(|p| p.ends_with("2026-01-01-old-bug.md") || p.ends_with("thing.rs")),
            "{also:?}"
        );
    }

    /// THE BUG THIS BLOCK EXISTS FOR (2026-12-18): a move to another folder left every relative link of
    /// the moved file naming a file that does not exist there (11 links of a tracker moved from
    /// `docs/trackers/` to `docs/research/`), and nothing in the answer said so. Asserted on the BYTES
    /// of the moved file. A URL, an anchor and an absolute path are no relative link, a `#fragment`
    /// stays, the frontmatter is kept, and a `[[key]]` citation is the key half's business.
    #[tokio::test]
    async fn the_relative_links_of_the_moved_file_are_pointed_at_their_targets_again() {
        let (tmp, ctx) = fixture_at(
            "docs/issues/2026-09-13-example-bug.md",
            "aabbccdd11223399",
            "# Example Bug\n\n\
             See [a](other.md), [b](sub/y.md#frag), [c](https://example.com/z.md), [d](#top) and \
             [e](/abs.md), and [[2026-09-13-example-bug]].\n\n\
             [ref]: other.md\n",
        )
        .await;

        let result = move_to(
            &ctx,
            "2026-09-13-example-bug",
            "docs/research/2026-09-13-example-bug.md",
        )
        .await;

        let moved = read_rel(&tmp, "docs/research/2026-09-13-example-bug.md");
        assert!(
            moved.contains(
                "See [a](../issues/other.md), [b](../issues/sub/y.md#frag), \
                 [c](https://example.com/z.md), [d](#top) and [e](/abs.md), \
                 and [[2026-09-13-example-bug]]."
            ),
            "{moved}"
        );
        assert!(moved.contains("\n[ref]: ../issues/other.md\n"), "{moved}");
        assert!(
            moved.contains("id: ") && moved.contains("kind: bug"),
            "the frontmatter survives the link rewrite: {moved}"
        );
        assert_eq!(result["outbound_links_rewritten"], 3);
        assert!(result["outbound_links_failed"].is_null(), "{result}");
    }

    /// A rename inside one folder breaks no relative link, and the moved file is not even read for it.
    #[tokio::test]
    async fn a_move_within_one_folder_leaves_the_relative_links_alone() {
        let body = "# Example Bug\n\nSee [a](other.md).\n";
        let (tmp, ctx) = fixture_at(
            "docs/issues/2026-09-13-example-bug.md",
            "aabbccdd11223399",
            body,
        )
        .await;

        let result = move_to(
            &ctx,
            "2026-09-13-example-bug",
            "docs/issues/2026-09-13-renamed-bug.md",
        )
        .await;

        let moved = read_rel(&tmp, "docs/issues/2026-09-13-renamed-bug.md");
        assert!(moved.contains("See [a](other.md)."), "{moved}");
        assert_eq!(result["outbound_links_rewritten"], 0);
        assert!(result["outbound_links_failed"].is_null(), "{result}");
    }

    /// The destination's key may already name another document. Rewriting `[[oldkey]]` to it would
    /// make every converted citation ambiguous, so nothing is rewritten and the move says why.
    #[tokio::test]
    async fn a_destination_key_that_another_document_holds_is_not_rewritten_to() {
        let (tmp, ctx) = cleared_fixture().await;
        write_citer(&tmp, "docs/other/2026-09-13-renamed-bug.md", "# Other\n");
        let text = "See [[2026-09-13-example-bug]].\n";
        write_citer(&tmp, "docs/a.md", text);

        let result = move_to(
            &ctx,
            "2026-09-13-example-bug",
            "docs/issues/archive/2026-09-13-renamed-bug.md",
        )
        .await;

        assert_eq!(read_rel(&tmp, "docs/a.md"), text);
        let why = result["key_rewrite_skipped"]
            .as_str()
            .unwrap_or_else(|| panic!("a withheld rewrite must say why: {result}"));
        assert!(
            why.contains("2026-09-13-renamed-bug") && why.contains("docs/other/"),
            "the reason must name the new key and its other holder: {why}"
        );
    }

    /// A folder index (`README.md`) takes its FOLDER's name as its key (`key_of`), so a move that
    /// keeps the stem `readme` still changes the key. A rewrite keyed on "the stem changed" would
    /// have missed this move, which is why the trigger is the two keys differing, not the two
    /// stems.
    #[tokio::test]
    async fn moving_a_folder_index_to_another_folder_changes_its_key() {
        let (tmp, ctx) = fixture_at("docs/alpha/README.md", "aabbccdd11223388", "# Alpha\n").await;
        write_citer(&tmp, "docs/a.md", "See [[alpha]] and [[alpha:F-1]].\n");

        let result = move_to(&ctx, "alpha", "docs/beta/README.md").await;

        assert_eq!(
            result["citation_stem_preserved"], true,
            "the stem is `readme` before and after: this is the case the stem cannot see"
        );
        assert_eq!(result["old_key"], "alpha");
        assert_eq!(result["new_key"], "beta");
        assert_eq!(result["key_changed"], true);
        assert_eq!(
            read_rel(&tmp, "docs/a.md"),
            "See [[beta]] and [[beta:F-1]].\n"
        );
    }

    /// The move has already happened when the rewrite runs, so a citing file the write door refuses
    /// must be REPORTED and must not undo or abort anything: the other citing file is still
    /// rewritten and `moved` is still true.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_citing_file_that_cannot_be_written_is_reported_and_the_rest_are_rewritten() {
        use std::os::unix::fs::PermissionsExt;
        let (tmp, ctx) = cleared_fixture().await;
        let text = "See [[2026-09-13-example-bug]].\n";
        write_citer(&tmp, "docs/locked.md", text);
        write_citer(&tmp, "docs/open.md", text);
        std::fs::set_permissions(
            tmp.path().join("docs/locked.md"),
            std::fs::Permissions::from_mode(0o444),
        )
        .unwrap();

        let result = move_to(
            &ctx,
            "2026-09-13-example-bug",
            "docs/issues/archive/2026-09-13-renamed-bug.md",
        )
        .await;

        assert_eq!(result["moved"], true);
        assert_eq!(
            read_rel(&tmp, "docs/open.md"),
            "See [[2026-09-13-renamed-bug]].\n"
        );
        assert_eq!(read_rel(&tmp, "docs/locked.md"), text);
        let failed = result["key_citations_failed"].as_array().unwrap();
        assert_eq!(failed.len(), 1, "{failed:?}");
        assert_eq!(failed[0]["path"], "docs/locked.md");
        assert!(
            failed[0]["error"].as_str().is_some_and(|e| !e.is_empty()),
            "a failure carries its reason: {failed:?}"
        );
    }
    /// A markdown file whose NAME is not a valid key (`Old_Notes.md`: an uppercase letter and an
    /// underscore) holds no key, but it can still CITE one, and the move must rewrite that citation.
    /// A scan that filtered its candidates with `key_of` skipped such a file silently: it was
    /// neither rewritten nor reported. The eval `*.review.md` files are this population.
    #[tokio::test]
    async fn a_markdown_file_whose_name_is_not_a_key_is_still_rewritten() {
        let (tmp, ctx) = cleared_fixture().await;
        write_citer(
            &tmp,
            "docs/issues/Old_Notes.md",
            "See [[2026-09-13-example-bug]].\n",
        );

        let result = move_to(
            &ctx,
            "2026-09-13-example-bug",
            "docs/issues/archive/2026-09-13-renamed-bug.md",
        )
        .await;

        assert_eq!(
            read_rel(&tmp, "docs/issues/Old_Notes.md"),
            "See [[2026-09-13-renamed-bug]].\n"
        );
        assert_eq!(
            result["key_citations_rewritten"],
            serde_json::json!([{ "path": "docs/issues/Old_Notes.md", "count": 1 }]),
        );
    }

    /// `git grep -l` quotes a path with a non-ASCII byte (`"docs/notes-\303\251/bar.md"`), and the
    /// quoted text names no file. The scan reads NUL-separated paths, so such a file is found.
    #[tokio::test]
    async fn a_markdown_file_under_a_non_ascii_directory_is_rewritten() {
        let (tmp, ctx) = cleared_fixture().await;
        write_citer(
            &tmp,
            "docs/notes-é/bar.md",
            "See [[2026-09-13-example-bug]].\n",
        );

        let result = move_to(
            &ctx,
            "2026-09-13-example-bug",
            "docs/issues/archive/2026-09-13-renamed-bug.md",
        )
        .await;

        assert_eq!(
            read_rel(&tmp, "docs/notes-é/bar.md"),
            "See [[2026-09-13-renamed-bug]].\n"
        );
        assert!(result["key_citations_failed"]
            .as_array()
            .unwrap()
            .is_empty());
    }

    /// Only markdown is rewritten. A source file that carries the text `[[oldkey]]` (a comment, a
    /// string in a test) is not a document, and an edit there would change code.
    #[tokio::test]
    async fn a_file_that_is_not_markdown_is_left_alone() {
        let (tmp, ctx) = cleared_fixture().await;
        let rust = "// see [[2026-09-13-example-bug]]\nfn main() {}\n";
        let text = "see [[2026-09-13-example-bug]]\n";
        write_citer(&tmp, "src/thing.rs", rust);
        write_citer(&tmp, "docs/data.txt", text);

        let result = move_to(
            &ctx,
            "2026-09-13-example-bug",
            "docs/issues/archive/2026-09-13-renamed-bug.md",
        )
        .await;

        assert_eq!(read_rel(&tmp, "src/thing.rs"), rust);
        assert_eq!(read_rel(&tmp, "docs/data.txt"), text);
        assert_eq!(result["key_citations_rewritten"], serde_json::json!([]));
    }

    /// A file that mentions the old key only where no citation is (a code span) is read and left
    /// as it is, and is NOT listed as rewritten. The list is what the caller stages, and a file
    /// listed with `count: 0` is a file that was written for nothing.
    #[tokio::test]
    async fn a_file_that_mentions_the_key_only_in_code_is_not_reported() {
        let (tmp, ctx) = cleared_fixture().await;
        let code_only = "Spell it `[[2026-09-13-example-bug]]`.\n";
        write_citer(&tmp, "docs/code-only.md", code_only);
        write_citer(&tmp, "docs/real.md", "See [[2026-09-13-example-bug]].\n");

        let result = move_to(
            &ctx,
            "2026-09-13-example-bug",
            "docs/issues/archive/2026-09-13-renamed-bug.md",
        )
        .await;

        assert_eq!(read_rel(&tmp, "docs/code-only.md"), code_only);
        assert_eq!(
            result["key_citations_rewritten"],
            serde_json::json!([{ "path": "docs/real.md", "count": 1 }]),
        );
    }

    /// `.codescout/key-space.toml` names subtrees whose documents hold no key and are "kept as
    /// captured" (recorded evidence, fixtures, memory stores). Such a document is not a holder of
    /// the new key, so it must not block the rewrite, and it is not rewritten either.
    #[tokio::test]
    async fn a_subtree_outside_the_key_space_is_neither_rewritten_nor_a_holder() {
        let (tmp, ctx) = cleared_fixture().await;
        write_citer(
            &tmp,
            ".codescout/key-space.toml",
            "exclude = [\"fixtures\"]\n",
        );
        let captured = "Recorded: [[2026-09-13-example-bug]].\n";
        write_citer(&tmp, "fixtures/captured.md", captured);
        // Holds the NEW key's name, but outside the key space: no key, so no collision.
        write_citer(&tmp, "fixtures/2026-09-13-renamed-bug.md", "# Fixture\n");
        write_citer(&tmp, "docs/a.md", "See [[2026-09-13-example-bug]].\n");

        let result = move_to(
            &ctx,
            "2026-09-13-example-bug",
            "docs/issues/archive/2026-09-13-renamed-bug.md",
        )
        .await;

        assert!(
            result["key_rewrite_skipped"].is_null(),
            "an excluded document holds no key and must not withhold the rewrite: {}",
            result["key_rewrite_skipped"]
        );
        assert_eq!(read_rel(&tmp, "fixtures/captured.md"), captured);
        assert_eq!(
            read_rel(&tmp, "docs/a.md"),
            "See [[2026-09-13-renamed-bug]].\n"
        );
        assert_eq!(
            result["key_citations_rewritten"],
            serde_json::json!([{ "path": "docs/a.md", "count": 1 }]),
        );
    }

    /// A move INTO a subtree outside the key space leaves the document with no key, so there is
    /// nothing to re-point the citations to. Nothing is rewritten and the move says why.
    #[tokio::test]
    async fn a_move_into_a_subtree_outside_the_key_space_rewrites_nothing() {
        let (tmp, ctx) = cleared_fixture().await;
        write_citer(
            &tmp,
            ".codescout/key-space.toml",
            "exclude = [\"fixtures\"]\n",
        );
        let text = "See [[2026-09-13-example-bug]].\n";
        write_citer(&tmp, "docs/a.md", text);

        let result = move_to(
            &ctx,
            "2026-09-13-example-bug",
            "fixtures/2026-09-13-renamed-bug.md",
        )
        .await;

        assert_eq!(read_rel(&tmp, "docs/a.md"), text);
        assert_eq!(result["key_changed"], true);
        assert!(result["new_key"].is_null(), "{}", result["new_key"]);
        let why = result["key_rewrite_skipped"]
            .as_str()
            .unwrap_or_else(|| panic!("a withheld rewrite must say why: {result}"));
        assert!(why.contains("key space"), "{why}");
    }

    /// A destination whose name is not a valid key (`Bad_Name.md`) has no key either. The citations
    /// of the old key have nothing to be re-pointed to, so none is rewritten.
    #[tokio::test]
    async fn a_destination_without_a_key_rewrites_nothing() {
        let (tmp, ctx) = cleared_fixture().await;
        let text = "See [[2026-09-13-example-bug]].\n";
        write_citer(&tmp, "docs/a.md", text);

        let result = move_to(&ctx, "2026-09-13-example-bug", "docs/Bad_Name.md").await;

        assert_eq!(read_rel(&tmp, "docs/a.md"), text);
        assert_eq!(result["key_changed"], true);
        assert!(result["new_key"].is_null());
        let why = result["key_rewrite_skipped"]
            .as_str()
            .unwrap_or_else(|| panic!("a withheld rewrite must say why: {result}"));
        assert!(why.contains("no key"), "{why}");
    }

    /// The edited files must be staged with the move: a caller who follows `stage_together` alone
    /// commits the move without them, and on the shared index a peer's commit then sweeps them up.
    /// The moved file is already in `stage_together`, so `stage_also` names the OTHER files.
    #[tokio::test]
    async fn stage_also_names_the_files_the_rewrite_edited() {
        let (tmp, ctx) = fixture_at(
            "docs/issues/2026-09-13-example-bug.md",
            "aabbccdd11223399",
            "# Example Bug\n\nSee [[2026-09-13-example-bug:F-1]].\n",
        )
        .await;
        write_citer(&tmp, "docs/a.md", "See [[2026-09-13-example-bug]].\n");

        let result = move_to(
            &ctx,
            "2026-09-13-example-bug",
            "docs/issues/archive/2026-09-13-renamed-bug.md",
        )
        .await;

        let also: Vec<String> = result["stage_also"]
            .as_array()
            .unwrap_or_else(|| panic!("stage_also must be present: {result}"))
            .iter()
            .map(|v| v.as_str().unwrap_or_default().to_string())
            .collect();
        assert_eq!(
            also,
            vec![tmp.path().join("docs/a.md").to_string_lossy().to_string()],
            "the citing file is staged with the move; the moved file is already in stage_together"
        );
    }
    /// `list_checkout_paths` also lists every file under `docs/trackers`, markdown or not. A JSON
    /// or text file there that spells `[[oldkey]]` is data, and an edit would change it.
    #[tokio::test]
    async fn a_non_markdown_file_under_the_trackers_folder_is_left_alone() {
        let (tmp, ctx) = cleared_fixture().await;
        let json = "{\"cites\": \"[[2026-09-13-example-bug]]\"}\n";
        write_citer(&tmp, "docs/trackers/data.json", json);
        write_citer(&tmp, "docs/a.md", "See [[2026-09-13-example-bug]].\n");

        let result = move_to(
            &ctx,
            "2026-09-13-example-bug",
            "docs/issues/archive/2026-09-13-renamed-bug.md",
        )
        .await;

        assert_eq!(read_rel(&tmp, "docs/trackers/data.json"), json);
        assert_eq!(
            result["key_citations_rewritten"],
            serde_json::json!([{ "path": "docs/a.md", "count": 1 }]),
        );
    }

    /// A document that LEAVES a subtree outside the key space held no key there, so no citation
    /// names it. The move reports no old key and rewrites nothing, even though `[[oldkey]]` text
    /// exists elsewhere (it names whatever document holds that key, if any).
    #[tokio::test]
    async fn a_move_out_of_a_subtree_outside_the_key_space_rewrites_nothing() {
        let (tmp, ctx) = fixture_at(
            "fixtures/2026-09-13-example-bug.md",
            "aabbccdd11223366",
            "# Example Bug\n",
        )
        .await;
        write_citer(
            &tmp,
            ".codescout/key-space.toml",
            "exclude = [\"fixtures\"]\n",
        );
        let text = "See [[2026-09-13-example-bug]].\n";
        write_citer(&tmp, "docs/a.md", text);

        let result = move_to(
            &ctx,
            "2026-09-13-example-bug",
            "docs/issues/2026-09-13-renamed-bug.md",
        )
        .await;

        assert_eq!(result["key_changed"], false);
        assert!(result["old_key"].is_null(), "{}", result["old_key"]);
        assert_eq!(read_rel(&tmp, "docs/a.md"), text);
        assert_eq!(result["key_citations_rewritten"], serde_json::json!([]));
    }

    /// `git ls-files --cached` still names a tracked file that was deleted from the working tree
    /// and not yet staged. Such a file holds no key any more, so it must not withhold the rewrite.
    /// Every other test leaves all files untracked, so only a committed-then-deleted file reaches
    /// this branch.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_tracked_file_that_is_gone_from_disk_is_not_a_holder() {
        let (tmp, ctx) = cleared_fixture().await;
        write_citer(&tmp, "docs/other/2026-09-13-example-bug.md", "# Other\n");
        fixture_git(tmp.path(), &["add", "docs/other/2026-09-13-example-bug.md"]);
        fixture_git(tmp.path(), &["commit", "-q", "-m", "one"]);
        std::fs::remove_file(tmp.path().join("docs/other/2026-09-13-example-bug.md")).unwrap();
        write_citer(&tmp, "docs/a.md", "See [[2026-09-13-example-bug]].\n");

        let result = move_to(
            &ctx,
            "2026-09-13-example-bug",
            "docs/issues/archive/2026-09-13-renamed-bug.md",
        )
        .await;

        assert!(
            result["key_rewrite_skipped"].is_null(),
            "a deleted file holds no key: {}",
            result["key_rewrite_skipped"]
        );
        assert_eq!(
            read_rel(&tmp, "docs/a.md"),
            "See [[2026-09-13-renamed-bug]].\n"
        );
    }

    /// `inbound_citations_cleared` is a SUBSET of the capped sample beside it.
    ///
    /// The two lists are projections of one capped vector precisely so a caller can subtract
    /// them. Two independently `.take(CITATION_SAMPLE)`-ed scans would produce samples that do
    /// not correspond — a cleared path absent from the sample, or worse a sample entry the
    /// caller cannot classify — which is `IC-13` (a capped result presented as complete) built
    /// into the seam rather than merely risked.
    ///
    /// Asserted as a property over whatever the scan returns rather than against a fixed list,
    /// so it keeps holding when the fixture grows.
    #[tokio::test]
    async fn the_cleared_list_is_a_subset_of_the_sample_it_is_read_beside() {
        let (tmp, ctx) = cleared_fixture().await;

        // TWENTY-FIVE, and the number is load-bearing: `CITATION_SAMPLE` is 20, so a fixture
        // under it cannot express the failure this test names. With 25 slug-only citers the
        // sample holds 20 while an UNCAPPED cleared list would hold 25, and the subset property
        // below reds. Measured: at 5 citers, deleting `.take(CITATION_SAMPLE)` from the cleared
        // projection kills nothing and the test reports success over a mutation that shipped.
        for i in 0..25 {
            write_citer(
                &tmp,
                &format!("docs/trackers/issue-clusters/ic-{i:02}.md"),
                "**Members:** example-bug\n",
            );
        }
        write_citer(
            &tmp,
            "src/thing.rs",
            "// BUG docs/issues/2026-09-13-example-bug.md\n",
        );

        let result = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "2026-09-13-example-bug",
                "new_rel_path": "docs/issues/archive/2026-09-13-example-bug.md"
            }),
        )
        .await
        .unwrap();

        let listed = names(&result, "inbound_path_citations");
        let cleared = names(&result, "inbound_citations_cleared");

        assert!(
            !cleared.is_empty(),
            "the property below is vacuous over an empty cleared list, so this must find some"
        );
        for c in &cleared {
            assert!(
                listed.contains(c),
                "cleared entry {c} is absent from the sample it must be subtracted from: {listed:?}"
            );
        }
    }

    /// Direct unit test on the boundary itself, not just an end-to-end citation-found
    /// assertion -- credited to a peer's mutation finding: `assert!(listed.iter().any(...))`
    /// in the integration test can be satisfied by an OVERLAPPING substring rather than the
    /// exact slug, because a citer's text is itself matched by `-F` substring search. Proven
    /// live: mutating the slice bound from `stem[11..]` to `stem[12..]` produces
    /// `"xample-bug"` instead of `"example-bug"` -- one byte short -- and the integration
    /// test above still passed, because `"xample-bug"` is *also* a substring of the citer's
    /// `"example-bug"` text. `assert_eq!` on the exact output has no such overlap to hide
    /// behind.
    #[test]
    fn dateless_slug_strips_exactly_the_date_prefix() {
        assert_eq!(
            super::dateless_slug("2026-09-13-example-bug"),
            Some("example-bug"),
            "must strip exactly the 11-byte YYYY-MM-DD- prefix, no more and no less"
        );
        assert_eq!(
            super::dateless_slug("not-a-dated-stem"),
            None,
            "a stem without dashes at positions 4, 7, 10 has no dateless form"
        );
        assert_eq!(
            super::dateless_slug("2026-09-13"),
            None,
            "exactly the date with nothing after it has no slug to return"
        );
    }

    /// The archive confirmation must name two PROPERTIES — staged-ness and content — on
    /// BOTH surfaces that state it, and must not rest on git's `R` letter.
    ///
    /// `R` is a SIMILARITY verdict, and it is monotone in opposite directions across the
    /// two failures that actually happened, so a check written on the letter is blind to
    /// both:
    ///
    /// - It VANISHES when the archive is most correct. Writing the outcome, fix SHA and
    ///   patch-id into a bug file before moving it is the *normal* archive flow, and it
    ///   drops similarity under git's 50% default — measured 44% at `f7d61237`, six
    ///   points under. A correct, fully staged move then renders `D` + `A`, a shape the
    ///   old wording named nowhere, so a correct archive read as unconfirmed.
    ///   CONFIRMED 2026-09-16, and the confirmation SHARPENS this bullet rather than
    ///   repeating it. Two archives doing the same body-rewriting work scored 55%
    ///   (`cbe62fa7`) and 58% (`ab36eb55`) and KEPT their `R`, while `f7d61237` at 44%
    ///   emits no rename line at all under `git diff-tree -M --summary`. Same flow,
    ///   opposite verdicts, six and eight points either side of one threshold — so the
    ///   letter is not biased LOW, it is UNSTABLE across ordinary archives, and a reader
    ///   who calibrates on either reading gets the opposite answer from the next one.
    ///   Recorded as a DENOMINATOR and not a catch (CLAUDE.md § Testing Discipline: when
    ///   a re-derivation confirms, publish the confirmation). The datapoint worth more
    ///   than the percentages: two sessions re-derived this property independently the
    ///   same day, each believed it novel, and neither found this comment — because the
    ///   claim lives in a TEST DOC COMMENT, which is the surface a docs-only search does
    ///   not reach. CLAUDE.md § Observer Blindness already prescribes the defence both
    ///   skipped: grep `tests/`, `scripts/pre-commit-*` and hooks for the population's
    ///   name, not only the docs.
    ///   docs/issues/archive/2026-09-08-the-archive-move-confirmation-signal-is-a-letter-not-staged-ness.md
    /// - It APPEARS when the archive is most broken. A destination holding a stale copy
    ///   of its source is similar enough to pair, so a bad move renders `R` identically
    ///   to a good one (F-111 estimates ~95%; not re-measured here — what is certain is
    ///   that it paired, which is how that session was misled). One session cited that
    ///   `R` as proof the destination held fresh bytes, twice in one day.
    ///   docs/trackers/archive/bug-fix-session-log.md § F-111
    ///
    /// **Every surface is asserted here (`stage_hint` and the `librarian` guide) because
    /// nothing else checks that they agree.** They were written together and say the same
    /// thing, so a reader cross-checking one against another finds agreement and learns
    /// nothing. This is that check. A third copy, in `tracker-conventions`, went when that
    /// guide was cut to a citation grammar.
    ///
    /// The bug file said *two* surfaces and this test covered two. The third
    /// (`get_guide("librarian")` § *Archiving / Moving Trackers*) surfaced only when the
    /// tool auto-injected it during the fix's own archive move, still reading "expect one
    /// `R` line, never ` D` + `??`" — a defect surviving in the guide that was explaining
    /// the very operation being fixed. Enumerating the call sites from the bug file's
    /// list, rather than from the corpus, would have shipped it.
    ///
    /// The guide assertions are SCOPED to the staging paragraph, and the scoping is
    /// load-bearing rather than tidiness: `stale` occurs 5 more times elsewhere in
    /// `librarian.md`, so an unscoped
    /// `contains("stale")` stays green with the entire paragraph deleted.
    ///
    /// Each slice is then bounded ABOVE rather than below, which is the non-obvious half.
    /// A missing OPEN anchor panics. A missing CLOSE anchor is the one that hurts — the
    /// slice runs to end-of-body and absorbs unrelated prose, so the assertions pass on
    /// the wrong text; a lower bound is monotone under exactly that failure and cannot
    /// see it. The first version used a lower bound and it did active harm: it fired
    /// before the content assertions and masked them, reddening site 3 for the wrong
    /// reason.
    ///
    /// Mutation once per guarded SITE, since one kill says nothing about the others:
    /// reverting ANY surface to the `R`-letter form reds this test, each naming its own
    /// surface in the failure message, and no reversion is caught by another surface's
    /// assertions.
    #[tokio::test]
    async fn the_archive_confirmation_names_staged_ness_and_content_on_every_surface() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx(tmp.path());

        let result = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "foo",
                "new_rel_path": "docs/archive/foo.md"
            }),
        )
        .await
        .unwrap();

        let hint = result["stage_hint"]
            .as_str()
            .expect("stage_hint must be emitted on every move");

        let guide_slice = |topic: &str, open: &str, close: &str| -> &'static str {
            let body = crate::prompts::topic_body(topic)
                .unwrap_or_else(|| panic!("the {topic} guide must compile in"));
            let from = body.find(open).unwrap_or_else(|| {
                panic!("{topic}: the staging paragraph's opening anchor {open:?} must exist")
            });
            let rest = &body[from..];
            match rest.find(close) {
                Some(i) => &rest[..i],
                None => rest,
            }
        };
        let librarian = guide_slice("librarian", "**Stage both halves:", "Two consequences");

        // Each slice is bounded ABOVE, and the direction is the whole point. A missing
        // OPEN anchor panics in `guide_slice`. A missing CLOSE anchor is the dangerous
        // one: the slice runs to end-of-body and silently absorbs unrelated prose —
        // measured, `librarian` would reach 3151 bytes and pick up 2 further `stale`
        // hits, so every content assertion below would pass on text that is not this
        // paragraph. A lower bound cannot see that direction at all. Worse, a lower
        // bound large enough to be interesting fires FIRST and MASKS the content
        // assertions it was meant to protect: the first mutation run reddened site 3 on
        // "not a real slice" rather than on the missing discriminator, which is a red
        // that proves sensitivity to the file without proving the assertions discriminate.
        const SLICE_CEILING: usize = 2_000; // the librarian slice measured 294 on 2026-10-17
        assert!(
            !librarian.is_empty() && librarian.len() < SLICE_CEILING,
            "non-vacuity: the librarian guide's slice is {} bytes, outside (0, {SLICE_CEILING}) — a \
             closing anchor that moved lets the slice absorb unrelated prose, and every \
             assertion below then passes on the wrong text",
            librarian.len()
        );

        for (surface, text) in [("stage_hint", hint), ("librarian guide", librarian)] {
            let lower = text.to_ascii_lowercase();
            assert!(
                lower.contains("column 1"),
                "{surface} must state the STAGED-NESS discriminator — both halves lettered \
                 in column 1 — rather than a letter whose presence depends on how much of \
                 the body the archiver rewrote: {text}"
            );
            assert!(
                lower.contains("similarit"),
                "{surface} must say `R` is a SIMILARITY verdict; without that, a reader \
                 takes the letter for a staging check or a content check: {text}"
            );
            assert!(
                lower.contains("stale"),
                "{surface} must name the STALE-destination case, which renders `R` \
                 identically to a correct move (F-111): {text}"
            );
        }
    }

    /// The other half, and the reason this is not simply the normalizing writer.
    ///
    /// `frontmatter::rewrite_frontmatter_normalizing` inserts a frontmatter block when none exists,
    /// so applying it unconditionally would stamp an `id:` onto files that never had
    /// one. A stamp changes what the file asserts about itself, so a file with no `id:` stays
    /// without one.
    ///
    /// A file with no `id:` is not asserting anything false. Only a wrong id is repaired.
    #[tokio::test]
    async fn move_does_not_stamp_an_id_onto_a_file_that_never_had_one() {
        let tmp = tempfile::tempdir().unwrap();
        let prose = "---\nkind: tracker\nstatus: active\n---\n# Prose\n";
        let ctx = checkout_ctx(tmp.path(), &[("docs/trackers/prose.md", prose)]);

        mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "prose",
                "new_rel_path": "docs/archive/prose.md"
            }),
        )
        .await
        .unwrap();

        let text = std::fs::read_to_string(tmp.path().join("docs/archive/prose.md")).unwrap();
        assert_eq!(
            text, prose,
            "a file with no id must not gain one — stamping it would newly subject a \
             prose tracker to the librarian guard"
        );
    }

    /// BL-34, asserted at the caller: a move does not re-serialize the frontmatter block.
    ///
    /// The fixture is hand-authored YAML: flow sequence, double-quoted title, a
    /// `{Placeholder}` (valid YAML for a flow mapping), a null key. Every one is
    /// something a parse→write round-trip rewrites. The file is the same bytes after the move,
    /// its stale `id:` line included.
    #[tokio::test]
    async fn move_leaves_hand_authored_frontmatter_byte_for_byte() {
        let tmp = tempfile::tempdir().unwrap();
        let original = concat!(
            "---\n",
            "kind: tracker\n",
            "title: \"Foo Tracker\"\n",
            "id: aabbccdd11223344\n",
            "tags: [alpha, beta]\n",
            "created: {YYYY-MM-DD}\n",
            "topic: null\n",
            "---\n",
            "\n# Foo\n",
        );
        let ctx = checkout_ctx(tmp.path(), &[("docs/trackers/foo.md", original)]);

        mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "foo",
                "new_rel_path": "docs/archive/foo.md"
            }),
        )
        .await
        .unwrap();

        let moved = std::fs::read_to_string(tmp.path().join("docs/archive/foo.md")).unwrap();
        assert_eq!(
            moved, original,
            "a move writes no byte of the file: not the stale `id:` line, and not a re-serialized \
             block (a round-trip drops null keys and expands flow values)"
        );
    }

    #[tokio::test]
    async fn move_errors_if_destination_exists() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx(tmp.path());

        let dst = tmp.path().join("docs/archive/bar.md");
        std::fs::create_dir_all(dst.parent().unwrap()).unwrap();
        std::fs::write(&dst, "already here").unwrap();

        let err = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "foo",
                "new_rel_path": "docs/archive/bar.md"
            }),
        )
        .await
        .unwrap_err();

        let err = err.to_string();
        assert!(err.contains("already exists"));
        assert!(
            err.contains("delete it first"),
            "an occupied destination really is safe to clear, so it names that remedy: {err}"
        );
        assert!(
            tmp.path().join("docs/trackers/foo.md").exists(),
            "the source stays in place"
        );
        assert_eq!(std::fs::read_to_string(&dst).unwrap(), "already here");
    }

    /// The destination is free when `call` checks it, and a file appears there before the
    /// publish. The seam fires only inside `rename_no_clobber_with`, so what this test detects is
    /// a move that does NOT publish through `rename_no_clobber`: such a move replaces the occupant
    /// silently (its bytes are lost), where the no-clobber
    /// publish refuses with the SAME plain text the check gives and changes nothing. The
    /// no-clobber guarantee itself is pinned by `util::fs::no_clobber_tests`. The occupant is
    /// planted through the seam, because a file that is already there before the call is refused
    /// by the old check and passes unfixed.
    #[tokio::test]
    async fn a_file_planted_after_the_existence_check_is_refused_and_nothing_moves() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx(tmp.path());
        let src = tmp.path().join("docs/trackers/foo.md");
        let dst = tmp.path().join("docs/archive/foo.md");
        let src_bytes = std::fs::read(&src).unwrap();
        assert!(!dst.exists(), "precondition: the destination is free");

        let _planted = crate::util::fs::set_before_publish(|p| {
            std::fs::write(p, "RACER").unwrap();
        });
        let err = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "foo",
                "new_rel_path": "docs/archive/foo.md"
            }),
        )
        .await
        .expect_err("a move must not replace a file that appeared after the check");

        assert!(
            err.downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>()
                .is_some(),
            "the refusal is recoverable, as the check's is: {err:#}"
        );
        let text = err.to_string();
        assert!(
            text.contains("destination 'docs/archive/foo.md' already exists")
                && text.contains("choose a different path or delete it first"),
            "the plain occupied-destination refusal: {text}"
        );
        assert_eq!(
            std::fs::read(&dst).unwrap(),
            b"RACER",
            "the occupant is untouched"
        );
        assert_eq!(
            std::fs::read(&src).unwrap(),
            src_bytes,
            "the source stays in place"
        );
        let mut left: Vec<_> = std::fs::read_dir(dst.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(
            left,
            vec!["foo.md"],
            "no staging or link residue beside the occupant"
        );
    }

    /// A link is no document of the derived index, so a move that names one is refused before the
    /// rename: the link keeps its place and its target, and the target keeps its bytes.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_symlink_is_refused_and_neither_it_nor_its_target_changes() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx(tmp.path());
        let target = tmp.path().join("docs/real.md");
        let content = "---\nkind: tracker\n---\n# Real\n";
        std::fs::write(&target, content).unwrap();
        let link = tmp.path().join("docs/trackers/link.md");
        std::os::unix::fs::symlink(&target, &link).unwrap();

        let err = mv::call(
            &ctx,
            serde_json::json!({ "id": "link", "new_rel_path": "docs/archive/link.md" }),
        )
        .await
        .expect_err("a link is no document of the index");

        assert!(
            err.downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>()
                .is_some(),
            "{err:#}"
        );
        assert!(
            std::fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink(),
            "the link stays where it was"
        );
        assert!(!tmp.path().join("docs/archive/link.md").exists());
        assert_eq!(std::fs::read_link(&link).unwrap(), target);
        assert_eq!(
            std::fs::read_to_string(&target).unwrap(),
            content,
            "the target is untouched"
        );
    }

    /// Makes a directory writable again on drop, so a failed assertion cannot leave a read-only
    /// directory that the temp dir cannot remove.
    #[cfg(unix)]
    struct RestoreMode(std::path::PathBuf);

    #[cfg(unix)]
    impl Drop for RestoreMode {
        fn drop(&mut self) {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
        }
    }

    /// THE ROLLBACK. The source directory is read-only and the destination is writable, so the link
    /// into the destination succeeds and removing the old name then fails with EACCES. The move
    /// must fail with the file at ONE path (the source) and no file at the destination. Without
    /// the rollback the file is left at both paths.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_source_that_cannot_be_unlinked_leaves_the_file_at_the_source_only() {
        use std::os::unix::fs::PermissionsExt;
        if crate::util::private_dir::effective_uid() == 0 {
            return; // root ignores the mode bits, so the removal cannot be made to fail this way
        }
        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx(tmp.path());
        let src_dir = tmp.path().join("docs/trackers");
        let src = src_dir.join("foo.md");
        let dst = tmp.path().join("docs/archive/foo.md");
        let src_bytes = std::fs::read(&src).unwrap();
        std::fs::set_permissions(&src_dir, std::fs::Permissions::from_mode(0o555)).unwrap();
        let _restore = RestoreMode(src_dir.clone());

        let err = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "foo",
                "new_rel_path": "docs/archive/foo.md"
            }),
        )
        .await
        .expect_err("the old name cannot be removed, so the move fails");

        assert!(
            format!("{err:#}")
                .to_lowercase()
                .contains("permission denied"),
            "the removal error is what comes back: {err:#}"
        );
        assert_eq!(
            std::fs::read(&src).unwrap(),
            src_bytes,
            "the source is intact"
        );
        assert!(
            std::fs::symlink_metadata(&dst).is_err(),
            "no file may remain at the destination: the file is at one path"
        );
    }

    #[tokio::test]
    async fn move_errors_on_unknown_id() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx(tmp.path());

        let err = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "deadbeefdeadbeef",
                "new_rel_path": "docs/archive/foo.md"
            }),
        )
        .await
        .unwrap_err();

        assert!(
            err.downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>()
                .is_some(),
            "{err:#}"
        );
        let text = format!("{err:#}");
        assert!(
            text.contains("`id`") && text.contains("is a 16-hex id"),
            "{text}"
        );
        assert!(tmp.path().join("docs/trackers/foo.md").exists());
    }

    #[tokio::test]
    async fn move_succeeds_for_active_project_absent_from_legacy_roots() {
        // Regression for docs/issues/archive/2026-06-03-artifact-delete-refuses-in-workspace-artifact.md
        // (mv shares delete's guard): under the `[[project]]` model the active project is in
        // `current_project`, not `workspace.roots`. `new_rel_path` must resolve relative to the
        // active project's git_root.
        let tmp = tempfile::tempdir().unwrap();
        let mut ctx = mk_ctx(tmp.path());
        ctx.workspace = Arc::new(WorkspaceConfig {
            roots: vec![],
            ignore: vec![],
            rules: vec![],
            umbrellas: vec![],
        });

        let result = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "foo",
                "new_rel_path": "docs/archive/foo.md"
            }),
        )
        .await
        .unwrap();

        assert_eq!(result["moved"], true);
        assert!(tmp.path().join("docs/archive/foo.md").exists());
        assert!(!tmp.path().join("docs/trackers/foo.md").exists());
    }

    #[tokio::test]
    async fn move_resolves_under_nested_project_not_ancestor_root() {
        // 1a5acfc0: active project nested under an ancestor [[roots]] entry.
        // The move must resolve against the nested project, not the ancestor.
        let tmp = tempfile::tempdir().unwrap();
        let ancestor = tmp.path().to_path_buf();
        let child = ancestor.join("child");
        std::fs::create_dir_all(&child).unwrap();
        let mut ctx = mk_ctx(&child); // seeds artifact at child/docs/trackers/foo.md

        // Workspace registers the ANCESTOR as a legacy [[roots]] entry; the
        // active project is the nested child (its own repo), absent from roots.
        ctx.workspace = Arc::new(WorkspaceConfig {
            roots: vec![Root {
                name: "ancestor".into(),
                path: ancestor.clone(),
            }],
            ignore: vec![],
            rules: vec![],
            umbrellas: vec![],
        });

        let result = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "foo",
                "new_rel_path": "docs/archive/foo.md"
            }),
        )
        .await
        .unwrap();

        assert_eq!(result["moved"], true);
        assert!(
            child.join("docs/archive/foo.md").exists(),
            "move resolved under the nested active project"
        );
        assert!(
            !ancestor.join("docs/archive/foo.md").exists(),
            "move did NOT escape to the ancestor [[roots]] entry"
        );
    }

    #[tokio::test]
    async fn move_rejects_new_rel_path_escape() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx(tmp.path());
        let err = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "foo",
                "new_rel_path": "../escape/foo.md"
            }),
        )
        .await
        .unwrap_err();
        assert!(
            err.to_string().contains("..") || err.to_string().contains("relative"),
            "got: {err}"
        );
    }

    // --- The archive guard at the move surface. Moving a `fixed`/`mitigated` bug under an
    // `archive` directory takes it out of doctor's `terminal_status_without_fix_anchor` (which
    // skips archive paths) exactly as `update`'s flip to `archived` does.
    // docs/issues/archive/2026-09-28-archived-without-fix-provenance-is-unchecked.md

    /// LOAD-BEARING: the exact shape `doctor` parses — two labelled bullets, backticked.
    const FIX_PROVENANCE: &str =
        "## Fix provenance\n\n- **SHA:** `5a72304c` (`experiments`)\n- **patch-id:** `e9f8df63b911`\n";

    /// A bug at `rel` with `status`, whose file body is `body` (hash-free unless a
    /// test adds a pointer).
    fn mk_bug_ctx(tmp: &std::path::Path, rel: &str, status: &str, body: &str) -> ToolContext {
        let text = format!("---\nid: bbccddee11223344\nkind: bug\nstatus: {status}\n---\n{body}");
        checkout_ctx(tmp, &[(rel, text.as_str())])
    }

    #[tokio::test]
    async fn moving_an_unanchored_fixed_or_mitigated_bug_into_archive_is_refused_and_moves_nothing()
    {
        for status in ["fixed", "mitigated"] {
            let tmp = tempfile::tempdir().unwrap();
            let rel = "docs/issues/2026-09-28-example.md";
            let dest = "docs/issues/archive/2026-09-28-example.md";
            let ctx = mk_bug_ctx(tmp.path(), rel, status, "## Summary\n\nNo pointer here.\n");
            let before = std::fs::read_to_string(tmp.path().join(rel)).unwrap();

            let err = mv::call(
                &ctx,
                serde_json::json!({"id": "2026-09-28-example", "new_rel_path": dest}),
            )
            .await
            .expect_err("an unanchored terminal bug must not be moved into archive/");
            let msg = format!("{err:#}");
            assert!(
                msg.contains("## Fix provenance"),
                "{status}: must name the section: {msg}"
            );
            assert!(
                msg.contains("no_fix_commit"),
                "{status}: must name the escape: {msg}"
            );

            assert!(
                tmp.path().join(rel).exists(),
                "{status}: the file must stay put"
            );
            assert!(
                !tmp.path().join(dest).exists(),
                "{status}: nothing may land in archive/"
            );
            assert_eq!(
                std::fs::read_to_string(tmp.path().join(rel)).unwrap(),
                before,
                "{status}: the file is not changed"
            );
        }
    }

    #[tokio::test]
    async fn moving_an_anchored_fixed_bug_into_archive_succeeds() {
        let tmp = tempfile::tempdir().unwrap();
        let body = format!("## Summary\n\nFixed.\n\n{FIX_PROVENANCE}");
        let ctx = mk_bug_ctx(
            tmp.path(),
            "docs/issues/2026-09-28-example.md",
            "fixed",
            &body,
        );
        mv::call(
            &ctx,
            serde_json::json!({
                "id": "2026-09-28-example",
                "new_rel_path": "docs/issues/archive/2026-09-28-example.md"
            }),
        )
        .await
        .expect("a declared pointer discharges the guard");
        assert!(tmp
            .path()
            .join("docs/issues/archive/2026-09-28-example.md")
            .exists());
    }

    // mutation: `in_archive_dir` counts a box or collection named `archive` below `docs/boxes/`.
    #[tokio::test]
    async fn moving_an_unanchored_fixed_bug_into_a_collection_named_archive_is_not_an_archive_move()
    {
        let tmp = tempfile::tempdir().unwrap();
        let rel = "docs/boxes/b/b/2026-09-28-example.md";
        let dest = "docs/boxes/archive/archive/2026-09-28-example.md";
        let ctx = mk_bug_ctx(tmp.path(), rel, "fixed", "## Summary\n\nNo pointer here.\n");

        mv::call(
            &ctx,
            serde_json::json!({"id": "2026-09-28-example", "new_rel_path": dest}),
        )
        .await
        .expect("a collection named archive is no archive folder");
        assert!(tmp.path().join(dest).exists());
        assert!(!tmp.path().join(rel).exists());
    }

    /// Regression for
    /// `docs/issues/archive/2026-09-20-the-fix-anchor-check-accepts-a-sha-with-no-patch-id.md`, at the
    /// move surface: the SHA half alone dies at rebase, so the move guard demands the pair too.
    /// The anchored move above is the positive twin (both bullets pass).
    #[tokio::test]
    async fn moving_a_bug_with_a_sha_and_no_patch_id_into_archive_is_refused_and_moves_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let rel = "docs/issues/2026-09-28-example.md";
        let dest = "docs/issues/archive/2026-09-28-example.md";
        let ctx = mk_bug_ctx(
            tmp.path(),
            rel,
            "fixed",
            "## Fix provenance\n\n- **SHA:** `5a72304c` (`experiments`)\n",
        );

        let err = mv::call(
            &ctx,
            serde_json::json!({"id": "2026-09-28-example", "new_rel_path": dest}),
        )
        .await
        .expect_err("a SHA with no patch-id must not discharge the move guard");
        let msg = format!("{err:#}");
        assert!(
            msg.contains("no patch-id") && msg.contains("orphans"),
            "the refusal must say what is missing and why it matters: {msg}"
        );
        assert!(tmp.path().join(rel).exists(), "the file must stay put");
        assert!(
            !tmp.path().join(dest).exists(),
            "nothing may land in archive/"
        );
    }

    /// The controls. Each input is admitted by every move-guard condition EXCEPT the one it
    /// names, so a mutation of that one condition is the only thing that can turn it red.
    #[tokio::test]
    async fn the_move_guard_leaves_non_archive_destinations_already_archived_bugs_and_archive_internal_moves_alone(
    ) {
        for (rel, status, dest, why) in [
            (
                "docs/issues/2026-09-28-example.md",
                "fixed",
                "docs/issues/2026-09-28-renamed.md",
                "a destination outside archive/ keeps the record in doctor's population",
            ),
            (
                "docs/issues/2026-09-28-example.md",
                "archived",
                "docs/issues/archive/2026-09-28-example.md",
                "the documented flow flips status first, and `update` guarded that flip",
            ),
            (
                "docs/issues/archive/2026-09-28-example.md",
                "fixed",
                "docs/issues/archive/old/2026-09-28-example.md",
                "a record already under archive/ was already outside doctor's population",
            ),
        ] {
            let tmp = tempfile::tempdir().unwrap();
            let ctx = mk_bug_ctx(tmp.path(), rel, status, "## Summary\n\nNo pointer here.\n");
            mv::call(
                &ctx,
                serde_json::json!({"id": "2026-09-28-example", "new_rel_path": dest}),
            )
            .await
            .unwrap_or_else(|e| panic!("{rel} ({status}) -> {dest} must move ({why}): {e:#}"));
        }
    }

    /// The stem the `files_mentioning` fixtures hold in every file.
    #[cfg(unix)]
    const REDIRECT_STEM: &str = "needle-stem";

    /// A fixture `git` command in `dir`: the machine's git configuration shut out, and the six
    /// names of `GIT_REDIRECTING_ENV` removed by the test itself, not by the code under test, so
    /// the fixture is built the same way whatever the child exports. Every call must succeed.
    #[cfg(unix)]
    fn fixture_git(dir: &std::path::Path, args: &[&str]) {
        let mut cmd = std::process::Command::new("git");
        cmd.arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "init.defaultBranch=main",
            ])
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("LC_ALL", "C");
        for var in crate::util::git_env::GIT_REDIRECTING_ENV {
            cmd.env_remove(var);
        }
        let out = cmd.output().unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// Runs, in a child that exports `variable` as the git directory of a second repository whose
    /// `info/exclude` holds `*.md`, a fixture repository with two tracked files and one untracked
    /// file that all mention [`REDIRECT_STEM`]. `name` is the calling test's own function name.
    ///
    /// The control comes first: a `git grep` that keeps the variable finds nothing (exit 1, empty
    /// output), so the variable matters in this fixture. Then `files_mentioning` must still list
    /// the three files.
    #[cfg(unix)]
    fn files_mentioning_ignores_exported(name: &str, variable: &str) {
        let write = |root: &std::path::Path, rel: &str, text: &str| {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        // Built in the parent and, harmlessly, again in the child: the child's environment names
        // this repository, so it must exist before the child starts.
        let other = tempfile::tempdir().unwrap();
        fixture_git(other.path(), &["init", "-q"]);
        write(other.path(), ".git/info/exclude", "*.md\n");
        let redirect = other.path().join(".git").to_string_lossy().into_owned();
        // Where git looks for its default global ignore file.
        let xdg = tempfile::tempdir().unwrap();
        let xdg_home = xdg.path().to_string_lossy().into_owned();
        crate::platform::test_child::run(
            module_path!(),
            name,
            &[
                (variable, Some(&redirect)),
                ("GIT_CONFIG_GLOBAL", Some("/dev/null")),
                ("GIT_CONFIG_NOSYSTEM", Some("1")),
                ("XDG_CONFIG_HOME", Some(&xdg_home)),
                ("LC_ALL", Some("C")),
            ],
            || {
                let repo = tempfile::tempdir().unwrap();
                fixture_git(repo.path(), &["init", "-q"]);
                for rel in ["tracked.md", "sub/s.md", "untracked.md"] {
                    write(repo.path(), rel, &format!("cites {REDIRECT_STEM}\n"));
                }
                fixture_git(repo.path(), &["add", "tracked.md", "sub/s.md"]);
                fixture_git(repo.path(), &["commit", "-q", "-m", "one"]);

                // Control: a git that keeps the variable reads the other repository's index and
                // exclude file, and finds nothing.
                let control = std::process::Command::new("git")
                    .arg("-C")
                    .arg(repo.path())
                    .args(["grep", "--untracked", "-l", "-F", "-e", REDIRECT_STEM])
                    .output()
                    .unwrap();
                assert_eq!(
                    control.status.code(),
                    Some(1),
                    "{variable} did not change `git grep`: {}",
                    String::from_utf8_lossy(&control.stderr)
                );
                assert!(
                    control.stdout.is_empty(),
                    "{variable} did not change `git grep`: {}",
                    String::from_utf8_lossy(&control.stdout)
                );

                assert_eq!(
                    super::files_mentioning(repo.path(), REDIRECT_STEM, ""),
                    Some(vec![
                        "sub/s.md".to_string(),
                        "tracked.md".to_string(),
                        "untracked.md".to_string()
                    ]),
                    "an exported {variable} changed what files_mentioning scans"
                );
            },
        );
    }

    /// An exported `GIT_DIR` that names another repository must not decide which repository
    /// `files_mentioning` scans (bug 08ee16941a0b5db2).
    #[cfg(unix)]
    #[test]
    fn exported_git_dir_does_not_change_files_mentioning() {
        files_mentioning_ignores_exported(
            "exported_git_dir_does_not_change_files_mentioning",
            "GIT_DIR",
        );
    }

    /// An exported `GIT_COMMON_DIR` that names another repository makes `git grep --untracked`
    /// read that repository's `info/exclude`, so it must not reach `files_mentioning` (bug
    /// 08ee16941a0b5db2).
    #[cfg(unix)]
    #[test]
    fn exported_git_common_dir_does_not_change_files_mentioning() {
        files_mentioning_ignores_exported(
            "exported_git_common_dir_does_not_change_files_mentioning",
            "GIT_COMMON_DIR",
        );
    }

    /// Git quotes a path that holds a non-ASCII byte unless it is asked for `-z`: a file under
    /// `docs/notes-é/` came back as `"docs/notes-\303\251/bar.md"`, quotation marks and octal escapes
    /// included, and was reported as a name that is no file. Run in a child with git's own config
    /// ignored, because a `core.quotepath=false` of the machine would hide the defect.
    // mutation: leave `-z` out of the call; split the output on newlines; compare `exclude` with a
    // trimmed name.
    #[cfg(unix)]
    #[test]
    fn files_mentioning_names_a_file_under_a_non_ascii_directory_by_its_real_path() {
        crate::platform::test_child::run(
            module_path!(),
            "files_mentioning_names_a_file_under_a_non_ascii_directory_by_its_real_path",
            &[
                ("GIT_CONFIG_GLOBAL", Some("/dev/null")),
                ("GIT_CONFIG_NOSYSTEM", Some("1")),
                ("LC_ALL", Some("C")),
            ],
            || {
                let repo = tempfile::tempdir().unwrap();
                fixture_git(repo.path(), &["init", "-q"]);
                for rel in ["docs/notes-é/bar.md", "docs/é-untracked.md", "plain.md"] {
                    let path = repo.path().join(rel);
                    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                    std::fs::write(path, "cites the-stem\n").unwrap();
                }
                fixture_git(repo.path(), &["add", "docs/notes-é/bar.md", "plain.md"]);
                fixture_git(repo.path(), &["commit", "-q", "-m", "one"]);

                assert_eq!(
                    super::files_mentioning(repo.path(), "the-stem", ""),
                    Some(vec![
                        "docs/notes-é/bar.md".to_string(),
                        "docs/é-untracked.md".to_string(),
                        "plain.md".to_string(),
                    ]),
                    "a non-ASCII path must come back as the file's own name"
                );
                // The file being moved is left out by its real name too.
                assert_eq!(
                    super::files_mentioning(repo.path(), "the-stem", "docs/notes-é/bar.md"),
                    Some(vec![
                        "docs/é-untracked.md".to_string(),
                        "plain.md".to_string(),
                    ]),
                );
            },
        );
    }

    /// The read before a rename: a file that is not UTF-8 is refused naming its repo-relative path,
    /// the cause, and that nothing was moved; a readable one answers its text. Mutation: reword the
    /// message, or drop `rel_path` from it.
    #[test]
    fn a_file_that_is_not_utf8_is_refused_before_it_moves() {
        use crate::librarian::tools::LibrarianRecoverableError;
        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap();
        let bad = root.join("bad.md");
        std::fs::write(&bad, b"---\nkind: spec\n---\n\xff\xfe body\n").unwrap();
        let good = root.join("good.md");
        std::fs::write(&good, "# Good\n").unwrap();

        let err = super::read_before_moving(vec![root.clone()], "docs/bad.md", &bad)
            .expect_err("invalid UTF-8 is refused");
        let rec = err
            .downcast::<LibrarianRecoverableError>()
            .expect("the refusal is recoverable");

        assert_eq!(
            rec.message,
            "refusing to move `docs/bad.md`: cannot read it as UTF-8 text (invalid utf-8 sequence \
             of 1 bytes from index 19)"
        );
        assert_eq!(
            rec.hint.as_deref(),
            Some("Nothing was moved. Make the file readable text and repeat the call.")
        );
        assert!(
            !rec.message.contains(root.to_str().unwrap()),
            "{}",
            rec.message
        );
        assert_eq!(
            super::read_before_moving(vec![root], "docs/good.md", &good).unwrap(),
            "# Good\n"
        );
    }
}
