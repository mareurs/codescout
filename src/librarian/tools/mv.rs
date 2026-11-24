use anyhow::Result;
use serde::Deserialize;
use serde_json::{json, Value};

use super::ToolContext;
use crate::librarian::catalog::artifact;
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

/// Re-point the `[[oldkey]]` and `[[oldkey:TOKEN]]` citations of every markdown document in the
/// key space after a move that changed the document's key.
///
/// Runs AFTER the rename and the catalog re-key, so nothing here may undo or abort the move: a
/// file that cannot be written is listed in [`KeyRewrite::failed`] and the rest go on.
///
/// **The key space decides who has a key** (`.codescout/key-space.toml`, the rule the key gate and
/// the derived index read). A document under an excluded subtree holds no key, so it is neither a
/// holder in the collision check nor a file to rewrite: those subtrees are recorded evidence and
/// fixtures, "kept as captured". A file that does not read leaves the holders unknown, so nothing is
/// rewritten.
///
/// **A key is not unique** (`rel_path_for` is not injective). The rewrite is withheld, with the
/// reason, when another document still holds the old key (its citers name THAT document and are
/// right as they stand) or already holds the new one (every converted citation would become
/// ambiguous). The two paths of the move itself are not "another document".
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
///
/// Each rewritten file's catalog row keeps its old `file_sha256` until the next reindex, which
/// re-upserts a row whose hash differs (`doctor` reports `row_behind_file` meanwhile).
fn rewrite_key_citations(
    roots: &[std::path::PathBuf],
    root: &std::path::Path,
    old_rel: &str,
    new_rel: &str,
    new_full: &std::path::Path,
) -> KeyRewrite {
    use crate::librarian::identity::key::key_of;
    use crate::librarian::identity::key_space::{self, KEY_SPACE_FILE_REL};
    use crate::librarian::lifecycle::layout::entry_files_of;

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

    let listed = match crate::librarian::lifecycle::scan::list_checkout_paths_and_entry_files(root)
    {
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
    // Markdown that lies in the key space and is on disk: `--cached` still names a file this move
    // just renamed away until the caller stages the move.
    let docs: Vec<&String> = listed
        .iter()
        .filter(|p| p.to_ascii_lowercase().ends_with(".md"))
        .filter(|p| !space.is_outside(p))
        .filter(|p| entry_files_of(p).is_none_or(|f| !f.hidden))
        .filter(|p| root.join(p).exists())
        .collect();

    let moved = new_full.canonicalize().ok();
    for path in &docs {
        if path.as_str() == old_rel
            || path.as_str() == new_rel
            || (moved.is_some() && root.join(path.as_str()).canonicalize().ok() == moved)
            || entry_files_of(path).is_some()
        {
            continue;
        }
        match key_of(path) {
            Ok(k) if k.as_str() == old => {
                out.skipped = Some(format!(
                    "the old key `{old}` still names `{path}`, so `[[{old}]]` citations resolve \
                     there and none was rewritten"
                ));
                return out;
            }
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
    let said = |e: anyhow::Error| match e.downcast_ref::<super::LibrarianRecoverableError>() {
        Some(refusal) => refusal.message.clone(),
        None => format!("{e:#}"),
    };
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
/// [`preflight`] runs it alone so the worktree write guard can sit behind it.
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

    // E6b-R25: a hex id with no row, on a checkout whose rows are not kept, is refused with the
    // plain reason (the upkeep rule opens git, so it is asked with no catalog lock held, and only
    // once the row is missing). A checkout that keeps rows gives "unknown id" below.
    if artifact::get(&ctx.catalog.lock(), &a.id)?.is_none() {
        super::old_row::refuse_rowless_if_stopped(ctx, "move", &a.id)?;
    }

    // The catalog guard lives in an EXPLICIT BLOCK, and the block is the fix rather
    // than a tidy-up. `refile` below is `async`, and this guard is a
    // `parking_lot::MutexGuard` -- not `Send`, so holding it across that `.await`
    // does not compile. `drop(cat)` does NOT satisfy that: the binding stays in
    // scope for the generator's state machine even once moved, so only ending the
    // scope works. The `Send` error is the surface symptom; the substance is that
    // `SqliteVecArtifactStore::refile` re-acquires THIS mutex, and parking_lot's is
    // not reentrant -- so a version that merely silenced the compiler would hang
    // that backend on every move.
    let (old_full, new_full, new_id, root_path, id_repair_error) = {
        let cat = ctx.catalog.lock();
        let row = artifact::get(&cat, &a.id)?.ok_or_else(|| {
            super::LibrarianRecoverableError::new(format!("unknown id `{}`", a.id))
        })?;

        // Fork-on-first-write gate: a worktree session may not move an artifact
        // that belongs to the main checkout — that would rename the shared
        // file/row out from under the main checkout. Merge first, or run from
        // the main checkout.
        if let Some(cp) = ctx.current_project.as_deref() {
            if super::worktree::is_main_checkout_artifact(cp, &row.abs_path) {
                return Err(super::LibrarianRecoverableError::new(
                "refused from a worktree session: this artifact belongs to the main checkout. \
                 Merge the worktree (librarian action=\"merge_worktree\") or run this from the main checkout.",
            ));
            }
        }

        // Find the managed root that contains this artifact — a workspace
        // `[[roots]]` entry or the active project. `new_rel_path` is interpreted
        // relative to that root. See `super::managed_roots`. The SAME function the door
        // uses (`util::managed_base`): it also names a root for a row spelled through a link to
        // the project (`home/proj/x.md` against a root of `data/proj`), which the purely lexical
        // `containing_root` did not, so `doc(update)` wrote such a row and `doc(move)` said "no
        // managed root contains" it.
        let roots = super::managed_roots(ctx);
        let root_path =
            crate::librarian::util::managed_base(&roots, &row.abs_path).ok_or_else(|| {
                super::LibrarianRecoverableError::new(format!(
                    "artifact '{}' is outside every managed root — refusing to move {}",
                    a.id,
                    row.abs_path.display()
                ))
            })?;

        let old_full = row.abs_path.clone();
        let new_full = root_path.join(&a.new_rel_path);

        // Spelling is checked above; RESOLUTION is checked here. `esc/sub/moved.md` with `esc` a
        // link out of the repository passed the spelling check, and `create_dir_all` built `sub`
        // outside, `rename` moved the document there and `moved: true` came back (measured).
        // The SOURCE is the mirror: a row below a link directory would have the OUTSIDE file
        // renamed into the repository. The leaf may be a link (a rename moves the link itself),
        // so the source is checked through its parent. Both before anything is created. Both go
        // through the SAME decision `doc(update)` and `doc(delete)` make (`util::door_root`): the
        // id repair that follows the move writes through that door, so a destination it would
        // refuse must be refused HERE, while nothing has moved. (Judged against the managed root
        // alone, a destination below a nested repository's link back into the superproject passed
        // here, the file was renamed, and the repair was then refused: a half-done move.)
        crate::librarian::util::refuse_catalogued_path_outside_repo(&roots, &new_full, "move to")?;
        if let Some(src_parent) = old_full.parent() {
            crate::librarian::util::refuse_catalogued_dir_outside_repo(
                &roots,
                src_parent,
                "move from",
            )?;
        }
        // A link whose target does not exist cannot be moved: the id repair that follows the
        // move reads through it and fails with ENOENT, after the link has already moved and
        // before the catalog row has. Refused up front, for relative and absolute targets alike.
        if std::fs::read_link(&old_full).is_ok() && std::fs::metadata(&old_full).is_err() {
            return Err(super::LibrarianRecoverableError::with_hint(
                format!(
                    "refusing to move `{}`: it is a dangling symbolic link (its target does not exist)",
                    old_full.display()
                ),
                "Nothing was moved. Repair or remove the link first, or move the file it should point at.",
            ));
        }
        // `rename` moves a LINK without retargeting it, so a link whose target is spelled
        // RELATIVELY resolves against the new directory. It still means the same file when both
        // directories reach the target the same way (`a/x.md -> ../real/x.md` moved to `b/x.md`),
        // and dangles, or silently names ANOTHER file, when they do not (the id repair's read then
        // failed with ENOENT after the move, leaving the move half done). The first version
        // refused any relative link whose directory changed, which also refused the former; this
        // compares where the target lands from each directory.
        if old_full.parent() != new_full.parent() {
            if let (Ok(target), Some(old_dir), Some(new_dir)) = (
                std::fs::read_link(&old_full),
                old_full.parent(),
                new_full.parent(),
            ) {
                if target.is_relative()
                    && crate::librarian::util::link_target_landing(old_dir, &target)
                        != crate::librarian::util::link_target_landing(new_dir, &target)
                {
                    return Err(super::LibrarianRecoverableError::with_hint(
                        format!(
                            "refusing to move `{}`: it is a symbolic link with the RELATIVE target `{}`, \
                             and a move does not retarget a link, so from `{}` it would not resolve to \
                             the file it names now",
                            old_full.display(),
                            target.display(),
                            new_dir.display()
                        ),
                        "Nothing was moved. Move it within its own directory, to a directory from which \
                         the same relative target reaches the same file, or replace the link with \
                         one whose target is absolute, or move the file it points at.",
                    ));
                }
            }
        }

        if new_full.exists() {
            // A destination that exists WHILE THIS ID'S OWN OLD PATH DOES NOT is a
            // half-completed move, not an occupied path. `mv` renames before it re-keys the
            // catalog, so a failure in between leaves the artifact at the destination with
            // the row still naming the old one — and the two states want OPPOSITE remedies.
            // The discriminator was already in scope (`row.abs_path`, read above) and simply
            // not consulted, which is why the refusal used to send that caller to delete the
            // artifact's only surviving copy.
            // docs/issues/archive/2026-09-15-a-half-completed-move-is-refused-with-a-remedy-that-deletes-the-artifact.md
            if !old_full.exists() {
                return Err(super::LibrarianRecoverableError::with_hint(
                    format!(
                        "destination '{}' already exists, and this artifact's own recorded \
                         path '{}' does not — a previous move of this id renamed the file \
                         and then failed before the catalog caught up",
                        a.new_rel_path,
                        old_full.display()
                    ),
                    format!(
                        "The file at the destination IS this artifact, and it is the only \
                         copy — do NOT remove it. To finish the move, put it back at '{}' \
                         and re-run this call: the catalog row still points there, so the \
                         move then completes with its history graft intact. \
                         `librarian(action=\"doctor\")` reports this same state as \
                         `missing_file` against the old path.",
                        old_full.display()
                    ),
                ));
            }
            return Err(destination_occupied(&a.new_rel_path));
        }

        // The content is read BEFORE anything moves, and a file that cannot be read as text is
        // refused here. It used to be read only by the id repair AFTER the rename, so a file the
        // repair could not read (mode 000, invalid UTF-8, a link to a directory, a row that is a
        // directory) was renamed and the catalog row kept the old path: a half-done move, measured
        // four ways. A rename does not change the content, so what is read here is what the repair
        // and the row's digest need afterwards. Through the read door: a row whose file resolves
        // outside its repository is refused here, before anything moves (a move re-keys the row
        // from its content, which the librarian does not read through such a link).
        let content_before = crate::librarian::read_door::ReadDoor::new(super::managed_roots(ctx))
            .text(&old_full)
            .map_err(|e| match e {
                crate::librarian::read_door::ReadError::Refused(r) => r,
                crate::librarian::read_door::ReadError::Io(e) => {
                    super::LibrarianRecoverableError::with_hint(
                        format!(
                            "refusing to move `{}`: cannot read it as UTF-8 text ({e})",
                            old_full.display()
                        ),
                        "Nothing was moved. A move re-keys the document and repairs its frontmatter `id:`, \
                         which needs its content; make the file readable text (or fix the row that names \
                         a directory or a link to one) and re-run.",
                    )
                }
            })?;

        // Moving a `fixed`/`mitigated` bug under `archive/` takes it out of doctor's
        // `terminal_status_without_fix_anchor` (which skips archive paths) exactly as
        // `update`'s flip to `archived` does, so the same guard runs here. A record already
        // under `archive/` was already outside that check, so a move within it is not guarded.
        // docs/issues/archive/2026-09-28-archived-without-fix-provenance-is-unchecked.md
        if super::doctor::in_archive_dir(&new_full) && !super::doctor::in_archive_dir(&old_full) {
            super::doctor::refuse_unanchored_archive(
                &row.kind,
                &row.status,
                &content_before,
                "move",
            )?;
        }

        // A move carries the file's bytes to the destination without passing through
        // `atomic_write`, so the guard on codescout's own config files has to be asked here
        // too: otherwise a markdown file holding `[security] profile = "root"` could be moved
        // onto `.codescout/project.toml` (measured: it landed).
        crate::config::protected_files::check_write(&new_full, &content_before)
            .map_err(|msg| anyhow::anyhow!(msg))?;

        if let Some(parent) = new_full.parent() {
            std::fs::create_dir_all(parent)?;
        }

        // Published without replacing: `std::fs::rename` replaces whatever is at the destination,
        // and a file can appear there after the `exists` check above (a concurrent `doc(create)`
        // or a hand-made file). `rename_no_clobber` links, then removes the old name, so an
        // occupied destination is refused with the file still at the source, the row untouched
        // and nothing re-keyed. A failed removal of the old name takes the link back, so the file
        // is at one path unless that rollback fails too (the error then says so) or the process
        // dies between the link and the remove; that error propagates as the move's did. On a
        // file system without hard links `rename_no_clobber` falls back to check-then-rename,
        // which a concurrent creator can race.
        // Windows: the link step is `CreateHardLinkW`; whether it links a symlink source itself
        // or follows it is unverified (the Unix `linkat` does not follow).
        if let Err(e) = crate::util::fs::rename_no_clobber(&old_full, &new_full) {
            if e.kind() == std::io::ErrorKind::AlreadyExists
                && std::fs::symlink_metadata(&new_full).is_ok()
            {
                return Err(destination_occupied(&a.new_rel_path));
            }
            return Err(e.into());
        }

        let now = chrono::Utc::now().timestamp_millis();

        // Catalog identity is `id == artifact_id_from_abs(abs_path)` — stated in
        // `doctor.rs` and relied on by `migrate_v6`'s implicit id migration. Keeping
        // the old id while rewriting `abs_path` leaves that invariant broken, and the
        // next reindex's `artifact::upsert` pre-clean (`DELETE FROM artifact WHERE
        // abs_path=? AND id != ?`) deletes the row — cascading its events, links,
        // observations and augmentation away, silently and later.
        //
        // So do what `doctor`'s `reseat_worktree` does for the same situation: seed a
        // row at the path-derived id, then graft the history across and drop the old
        // row. `graft_rows` re-points `artifact_link` on BOTH endpoints, so a
        // `worktree_of` lineage edge survives whether it was the shadow or the main
        // twin that moved.
        // docs/issues/archive/2026-08-16-reindex-rekeys-moved-artifacts-and-cascades-away-their-events.md
        let new_id = crate::librarian::ids::artifact_id_from_abs(&new_full);

        // The file's own `id:` now asserts an identity this move just invalidated.
        // Repair it here, in the same call, because nothing downstream can: every
        // write path into a managed artifact refuses one (`edit_file`'s markdown and raw
        // routes both guard on the frontmatter id; `doc(update)`'s `extra`
        // writes custom keys but never `id`), so a later repair pass has no route to
        // the file. BL-23.
        // BEST-EFFORT, as the function's doc always said, and now actually so: the content was read
        // before the move, so what can still fail here is the WRITE (a read-only file, a full
        // disk, the door refusing a path that changed under us). That must not leave the file moved
        // and the row not, so a failure is reported (`id_repair_error`) and the move completes with
        // the file's real, unrepaired content; `doctor` reports the stale `id:` as
        // `frontmatter_id_mismatch`. It used to be returned as an error after the move.
        // `Some(content_before.clone())` saves a second read: a move does not change the bytes,
        // so passing `None` (re-read from the new path) gives the same answer unless something
        // writes the file in between. A mutant of that argument is equivalent for that reason.
        let (content, id_repair_error) =
            match repair_frontmatter_id(&roots, &new_full, &new_id, Some(content_before.clone())) {
                Ok(c) => (c, None),
                Err(e) => {
                    let said = match e.downcast_ref::<super::LibrarianRecoverableError>() {
                        Some(refusal) => refusal.message.clone(),
                        None => format!("{e:#}"),
                    };
                    tracing::warn!(
                        "move: frontmatter id of {} left unrepaired: {said}",
                        new_full.display()
                    );
                    (content_before, Some(said))
                }
            };

        // Both derived AFTER the repair. A digest taken before it describes a file
        // that no longer exists on disk, which leaves the row looking dirty on every
        // subsequent walk.
        let file_mtime = std::fs::metadata(&new_full)
            .ok()
            .and_then(|m| {
                m.modified().ok().and_then(|t| {
                    t.duration_since(std::time::UNIX_EPOCH)
                        .ok()
                        .map(|d| d.as_millis() as i64)
                })
            })
            .unwrap_or(now);
        let file_sha256 = crate::librarian::util::sha_of_bytes(content.as_bytes());

        let updated_row = crate::librarian::catalog::artifact::ArtifactRow {
            id: new_id.clone(),
            abs_path: new_full.clone(),
            updated_at: now,
            file_mtime,
            file_sha256,
            ..row.clone()
        };
        artifact::upsert(&cat, &updated_row)?;

        // Owned: the citation scan below, outside this block, needs the root. (`managed_base`
        // already returns an owned path, so no clone is needed here.)
        (old_full, new_full, new_id, root_path, id_repair_error)
    };

    // Re-file the artifact's chunk vectors onto the new id, BETWEEN the upsert
    // and the graft. Both neighbours are load-bearing: before the upsert the new
    // artifact row does not exist and sqlite's FK rejects the re-point; after the
    // graft the old row is gone and there is nothing left to re-point.
    //
    // A move is a RE-KEY, so re-filing rather than deleting is the whole point —
    // the bytes did not change, and dropping the vectors would take the artifact
    // out of semantic search until someone ran a `reembed`, trading one silent
    // degradation for another. This is a payload/join-row write on both backends;
    // nothing is re-embedded.
    //
    // Until 2026-09-04 neither backend did anything here, and they failed in
    // OPPOSITE directions: Qdrant stranded the vectors under the dead id (7
    // orphan artifacts / 126 points measured on this checkout), while sqlite let
    // the graft's FK cascade delete the chunk rows and the
    // artifact_vec_v2_cascade_delete trigger take their vectors with them.
    // docs/issues/archive/2026-09-04-artifact-vector-delete-has-no-production-caller-so-every-archive-strands-its-vectors.md
    let (vectors_refiled, vectors_refile_error) = {
        // The guard is already gone — the block above ended its scope, which is what
        // makes this `.await` legal at all. Nothing to drop here.
        if new_id != a.id {
            match ctx.artifact_store.as_ref() {
                // A store that CONSTRUCTED and then failed at call time is the same
                // operational fact as one that could not be constructed — the vector
                // backend is down — reached by a different path. Only the second had
                // a fallback until 2026-09-06, and `refile`'s own doc in
                // `artifact_store.rs` already forbade the first: "a `refile` that
                // failed there would turn a working archive into a refused one."
                // It did. CI's `--features server-stack` lane ran without a Qdrant
                // and red for four days, invisible to the documented gate because
                // `server-stack` is not in `default`.
                //
                // So degrade rather than refuse: the catalog half is the half that
                // matters, it is already written, and a `reindex` heals the vectors.
                Some(store) => match store.refile(&a.id, &new_id).await {
                    Ok(n) => (Some(n), None),
                    Err(e) => (None, Some(format!("{e:#}"))),
                },
                // No backend configured (a lean build, or one that could not be
                // constructed). Reported as null rather than 0: "no store to ask" and
                // "asked, the artifact had none" are different facts, and a 0 here
                // would assert the second while meaning the first.
                None => (None, None),
            }
        } else {
            (None, None)
        }
    };

    // Re-acquired under a FRESH binding rather than assigning back to `cat`.
    // Assigning back keeps the original binding live across the `.await` above as
    // far as the generator analysis is concerned — which is why `drop` alone did
    // not fix the `Send` error — so the rebind is load-bearing, not style.
    let mut cat = ctx.catalog.lock();

    // Two transactions (`upsert` autocommits, `graft_rows` runs its own IMMEDIATE
    // tx) — same shape as `reseat_worktree`. A crash between them leaves both rows
    // present with the history still on the old one: recoverable by re-running,
    // not data loss.
    let grafted = if new_id != a.id {
        Some(crate::librarian::catalog::graft::graft_rows(
            &mut cat, &a.id, &new_id,
        )?)
    } else {
        None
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

    // THE ID HALF OF THE SAME OBLIGATION, and it was missing for as long as the path half
    // existed. `previous_id` and `id_changed` are reported three fields down and the tool
    // schema tells the caller to "re-point prose citing the old one" — with no scan behind
    // it, so one half was served and the other narrated. Both are the same call with a
    // different needle. Measured 2026-09-10: two sessions hand-repointed a stale id forty
    // minutes apart, the second having read this response and acted on the field that
    // existed.
    // docs/issues/archive/2026-09-10-doc-move-scans-for-inbound-path-citations-and-not-for-the-id-it-just-re-keyed.md
    //
    // KEPT SEPARATE FROM `citing_files` ON PURPOSE: the two are re-pointed differently — a
    // path citation becomes the new path, an id citation becomes the new id — and a caller
    // sizing a commit needs them apart. Merging them would also make any "the id list is
    // non-empty" assertion vacuous.
    //
    // AND IT DOES NOT INHERIT THE SELF-EXCLUSION ABOVE — the empty `exclude` is deliberate,
    // not an oversight. That exclusion exists because a file carrying its former SLUG in a
    // superseded note cites itself, which is not work. The id case is the opposite: this
    // call has already rewritten the moved file's frontmatter `id:` to the new value
    // (`repair_frontmatter_id`, above), so the only way the new path can still match
    // `previous_id` is that its BODY cites it — a dead 16-hex token in prose, which is
    // precisely the population nothing else catches. `audit_doc_refs` scores a stale
    // path-shaped token at `high`; there is no id-shaped equivalent, and `doctor`'s
    // `frontmatter_id_mismatch` only reaches the frontmatter this call just fixed. Excluding
    // the new path here would hide the one hit that is always genuine.
    let citing_ids = files_mentioning(&root_path, &a.id, "");

    // THE KEY HALF of the same obligation: a key is the file stem (the folder, for a `README.md`), so
    // a move that changes it strands every `[[oldkey]]` citation in the corpus. Run AFTER the
    // rename, the re-key and the graft, so that nothing in it can undo or abort the move: a file the
    // write door refuses is reported in `key_citations_failed` and the rest are still rewritten.
    // A path outside the managed root has no repo-relative spelling, so it has no key to rewrite.
    let key_rewrite = match (
        old_full.strip_prefix(&root_path),
        new_full.strip_prefix(&root_path),
    ) {
        (Ok(old_rel), Ok(new_rel)) => rewrite_key_citations(
            &super::managed_roots(ctx),
            &root_path,
            &to_forward_slash(old_rel),
            &to_forward_slash(new_rel),
            &new_full,
        ),
        _ => KeyRewrite::default(),
    };

    Ok(json!({
        "id": new_id,
        // The id is derived from the path, so a move mints a new one. Reported
        // explicitly: prose that cites the old id has to be re-pointed, and a
        // caller that assumed stability would otherwise find out via a later
        // `unknown id` error.
        "previous_id": a.id,
        // `null` when the file's frontmatter `id:` was repaired or needed no repair; a message
        // when the repair did NOT happen after the rename (its write failed, or the file is a
        // link and is never written through). The move itself stands.
        "id_repair_error": id_repair_error,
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
        // The files the key rewrite edited, other than the moved file itself, as absolute paths like
        // `stage_together`. They go in the same commit as the move: a caller who follows
        // `stage_together` alone commits the move without them, and on a shared index a peer's
        // commit then takes them up.
        "stage_also": key_rewrite
            .rewritten
            .iter()
            .map(|(path, _)| to_forward_slash(&root_path.join(path)))
            .filter(|abs| *abs != to_forward_slash(&new_full))
            .collect::<Vec<_>>(),
        "id_changed": grafted.is_some(),
        "history_grafted": grafted.map(|r| json!({
            "events": r.events_repointed,
            "observations": r.observations_repointed,
            "links": r.links_repointed,
            "event_edges": r.event_edges_repointed,
            // Both of these are here because their ABSENCE was the bug, twice. This
            // object is a hand-picked projection, so a new `GraftReport` field does not
            // reach a caller until someone adds a line here — and a graft that quietly
            // dropped a table was, both times, reported by a `history_grafted` block
            // that looked complete. `entry_reservation` rows were the first
            // (`doc(move)` reset a ledger's id counter); outgoing `entry_cite` rows the
            // second.
            "entry_reservations": r.entry_reservations_folded,
            "entry_citations": r.entry_citations_carried,
        })),
        "old_abs_path": to_forward_slash(&old_full),
        "new_abs_path": to_forward_slash(&new_full),
        // How many chunk vectors followed the artifact onto its new id.
        // Reported because a re-file nobody can observe is indistinguishable
        // from the bug it fixes: the pre-2026-09-04 behaviour also produced a
        // clean `moved: true`. `null` means no vector backend was reachable —
        // deliberately not 0, which would claim the artifact had none.
        "vectors_refiled": vectors_refiled,
        // Carried BESIDE `vectors_refiled` rather than omitted when absent, because
        // the two fields only disambiguate as a pair. `refiled: null` alone is now
        // two different facts: `error: null` means no backend was configured to ask,
        // and `error: <text>` means one was asked and failed — the artifact's vectors
        // are still filed under its dead id and a `reindex` is owed. Dropping the
        // field on success would leave a reader inferring the difference from an
        // absence, which is the shape this whole field family exists to avoid.
        "vectors_refile_error": vectors_refile_error,
        // A move is a tracked DELETION plus an untracked ADDITION, so every
        // selector defined over index entries — `git add -u`, `git commit -a` —
        // enumerates only the first half and silently undoes the archive with a
        // green commit. Both paths were always reported; what the caller could not
        // read off two adjacent fields is that they must be staged TOGETHER, so the
        // imperative is carried here rather than left to be inferred. At the catalog
        // layer this move IS atomic — the split only becomes visible one tool call
        // later, at the git layer, to a different observer.
        // docs/issues/archive/2026-09-02-tracked-only-staging-commits-half-an-archive-move.md
        // The number that decides whether this archive is a ONE-file commit or a
        // thirteen-file one, and the only field here computed from the repo rather than
        // from the catalog. Every path in it cites the location this move just
        // invalidated, and each must be re-pointed in the SAME commit: `audit_doc_refs`
        // scores a live path-shaped citation that no longer resolves at `high`, and
        // ordinary backticks are not an escape from it.
        //
        // Deliberately NOT derived from `cites` edges, and that is the whole point of the
        // field. The catalog indexes markdown artifacts only, so a citation inside a `.rs`
        // comment can never become an edge. Measured 2026-09-09 against
        // `docs/issues/archive/2026-09-01-peer-idle-timeout-test-is-the-third-load-sensitive-step.md`:
        // the link graph held THREE incoming `cites` and a repo scan found THIRTEEN citing
        // files, three of them source. Reporting the edge count would have been a plausible
        // number wrong by 4x, and a caller acting on it archives the file and reds CI on ten
        // live citations — which is the bug this field exists for, met by hand first.
        //
        // `null` means the scan could not run, NOT that nothing cites the old path — the
        // same distinction `vectors_refiled` draws above, for the same reason.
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
        // Carried BESIDE `inbound_citations_cleared` because the two only disambiguate as a
        // pair — the same reason `vectors_refile_error` sits beside `vectors_refiled`.
        "citation_stem_preserved": stem_preserved,
        // Same `null`-means-the-scan-could-not-run convention as its path twin above, and
        // the same cap. A caller reads these as a pair: paths become the new path, ids
        // become `id` from this very response.
        "inbound_id_citations": citing_ids
            .as_ref()
            .map(|f| f.iter().take(CITATION_SAMPLE).cloned().collect::<Vec<_>>()),
        "inbound_id_citation_count": citing_ids.as_ref().map(|f| f.len()),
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

/// Rewrite a moved file's frontmatter `id:` to the id the move just minted, and
/// return the file's post-repair content.
///
/// **Only a present 16-hex CATALOG id is rewritten**, and both halves of that matter.
/// A file carrying no `id:` is not asserting anything false, and
/// `frontmatter::rewrite_frontmatter_normalizing` would *insert* a block rather than
/// skip — stamping an `id:` is exactly what subjects a file to the librarian guard, so
/// archiving a prose tracker like `docs/trackers/archive/skill-frictions.md` would quietly make
/// `edit_file` refuse the workflow CLAUDE.md documents for it.
///
/// A file carrying a value that is *not* a catalog id — `id: ADR-{NUMBER}` in a template,
/// a hand-written slug — is the **same harm reached by a different route**, and the gate
/// missed it until 2026-08-18 because it tested "is there an `id:` value?" rather than "is
/// there a catalog id?". Splicing such a value to a 16-hex id destroys the placeholder AND
/// newly guards every copy of the template, since `is_librarian_id` is false for it today.
/// Reproduced before the fix by
/// `doctor::tests::repair_frontmatter_id_never_rewrites_a_value_that_was_never_a_catalog_id`.
/// The skip is silent here, as befits a best-effort post-rename step; `doctor` reports the
/// condition as `frontmatter_id_is_not_a_catalog_id`.
///
/// **Best-effort for the PARSE, an error for the WRITE.** Unparseable frontmatter must not abort the
/// move and strand the catalog mid-update, so a parse failure is logged and the original content
/// returned (the catalog still re-keys correctly and the file is left exactly as it was). A
/// failure to READ or WRITE is returned as an error: `doctor`'s `repair_frontmatter_id` fix reports
/// it as failed, and `doc(move)` (which reads first, before the rename, and passes the content in
/// as `already_read`) turns a write failure into the `id_repair_error` field rather than an error,
/// because by then the file has moved.
///
/// BL-23 / `docs/issues/archive/2026-08-16-a-moved-artifacts-frontmatter-asserts-its-pre-move-id.md`
pub(super) fn repair_frontmatter_id(
    roots: &[std::path::PathBuf],
    path: &std::path::Path,
    new_id: &str,
    already_read: Option<String>,
) -> anyhow::Result<String> {
    let content = match already_read {
        Some(c) => c,
        // The repair rewrites the file, so the write door's refusal comes before the read.
        None => crate::librarian::read_door::ReadDoor::new(roots.to_vec())
            .text_for_write(path)
            .map_err(crate::librarian::read_door::ReadError::into_anyhow)?,
    };

    // READ through the parser — it is authoritative about what YAML actually sees,
    // including quoting and type coercion. WRITE through a line splice: re-emitting
    // the block would reformat every other key, and a `{Placeholder}` would stop
    // being one. BL-34.
    let needs_repair = match crate::librarian::frontmatter::parse(&content) {
        Ok((Some(fm), _)) => fm
            .id
            .as_deref()
            .is_some_and(|id| id != new_id && crate::util::librarian_guard::is_librarian_id(id)),
        Ok((None, _)) => false,
        Err(err) => {
            tracing::warn!(
                "move: frontmatter unparseable at {}, leaving its id alone: {err:#}",
                path.display()
            );
            false
        }
    };
    if !needs_repair {
        return Ok(content);
    }

    match crate::librarian::frontmatter::replace_scalar_line(&content, "id", new_id) {
        Some(rewritten) => {
            // A link is NOT repaired: `rename` moved the link itself, and a write here would
            // follow it to whatever it points at, possibly a file outside the repository whose
            // `id:` it would overwrite (measured 2026-10-17 on a catalogued outward link).
            // `write_catalogued_file`'s leaf rule refuses it, and that refusal is RETURNED, not
            // swallowed: `doc(move)` reports it in `id_repair_error` (it used to return the
            // content as though the repair had happened), `doctor` lists it as failed. The
            // catalog re-key stands; the stale `id:` is `frontmatter_id_mismatch`.
            crate::librarian::util::write_catalogued_file(roots, path, &rewritten)?;
            Ok(rewritten)
        }
        // The parser found an id the line scan could not: a shape neither anticipated
        // (a folded or flow-mapped `id`, say). Leave the file alone rather than fall
        // back to a whole-block rewrite — the catalog re-key still stands on its own.
        None => {
            tracing::warn!(
                "move: frontmatter declares an id at {} that is not on a plain `id:` line \
                 — left unrepaired",
                path.display()
            );
            Ok(content)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::librarian::{
        catalog::{artifact, artifact::ArtifactRow, Catalog},
        tools::{mv, TestToolContextBuilder, ToolContext},
        workspace::{Root, WorkspaceConfig},
    };

    fn mk_ctx(tmp: &std::path::Path) -> ToolContext {
        let cat = Catalog::open_in_memory().unwrap();

        let row = ArtifactRow {
            id: "aabbccdd11223344".into(),
            abs_path: tmp.join("docs/trackers/foo.md"),
            kind: "tracker".into(),
            status: "active".into(),
            title: Some("Foo Tracker".into()),
            owners: vec![],
            tags: vec![],
            topic: None,
            time_scope: None,
            source: None,
            created_at: 0,
            updated_at: 0,
            file_mtime: 0,
            file_sha256: String::new(),
            confidence: 1.0,
        };
        artifact::upsert(&cat, &row).unwrap();

        let src = tmp.join("docs/trackers/foo.md");
        std::fs::create_dir_all(src.parent().unwrap()).unwrap();
        std::fs::write(
            &src,
            "---\nid: aabbccdd11223344\nkind: tracker\n---\n# Foo\n",
        )
        .unwrap();

        TestToolContextBuilder::new(cat)
            .with_root(Root {
                name: "test-repo".into(),
                path: tmp.to_path_buf(),
            })
            .build()
    }

    #[tokio::test]
    async fn move_renames_file_and_updates_catalog() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx(tmp.path());

        let result = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "aabbccdd11223344",
                "new_rel_path": "docs/archive/foo.md"
            }),
        )
        .await
        .unwrap();

        assert_eq!(result["moved"], true);
        assert!(result["old_abs_path"]
            .as_str()
            .unwrap()
            .ends_with("docs/trackers/foo.md"));
        assert!(result["new_abs_path"]
            .as_str()
            .unwrap()
            .ends_with("docs/archive/foo.md"));

        assert!(tmp.path().join("docs/archive/foo.md").exists());
        assert!(!tmp.path().join("docs/trackers/foo.md").exists());

        // The id is derived from the path, so a move mints a new one and reports
        // both. History follows via `graft_rows` — see
        // `move_carries_history_onto_the_new_id_and_survives_a_reindex`.
        assert_eq!(result["previous_id"], "aabbccdd11223344");
        assert_eq!(result["id_changed"], true);

        let cat = ctx.catalog.lock();
        let new_id = result["id"].as_str().unwrap();
        let row = artifact::get(&cat, new_id).unwrap().unwrap();
        assert!(row.abs_path.ends_with("docs/archive/foo.md"));
        assert!(
            artifact::get(&cat, "aabbccdd11223344").unwrap().is_none(),
            "the old id must not linger as a second row"
        );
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
                "id": "aabbccdd11223344",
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
    /// A scan that cannot run reports `null`, never an empty list.
    ///
    /// The tmp fixture is not a git repo, so `git grep` fails outright. An empty list here
    /// would assert "nothing cites the old path" on no evidence — which is the exact defect
    /// this field was added to prevent, reproduced one layer down inside the prevention.
    /// Same discipline as `vectors_refiled`, and the same reason: a caller cannot tell a
    /// measured zero from an unasked question unless the two are spelled differently.
    ///
    /// Mutation this kills: `.unwrap_or_default()` on the scan result, or returning
    /// `Some(vec![])` instead of `None` when git is unavailable.
    #[tokio::test]
    async fn a_citation_scan_that_cannot_run_reports_null_not_an_empty_list() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx(tmp.path());

        let result = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "aabbccdd11223344",
                "new_rel_path": "docs/archive/foo.md"
            }),
        )
        .await
        .unwrap();

        assert!(
            result["inbound_path_citations"].is_null(),
            "no git repo means the scan never ran; an empty array would claim it found nothing: {}",
            result["inbound_path_citations"]
        );
        assert!(
            result["inbound_path_citation_count"].is_null(),
            "the count must be null for the same reason the list is: {}",
            result["inbound_path_citation_count"]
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
                "id": "aabbccdd11223344",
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
                "id": "aabbccdd11223344",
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
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();

        let row = ArtifactRow {
            id: "aabbccdd11223345".into(),
            abs_path: tmp.path().join("docs/issues/2026-09-13-example-bug.md"),
            kind: "bug".into(),
            status: "open".into(),
            title: Some("Example Bug".into()),
            owners: vec![],
            tags: vec![],
            topic: None,
            time_scope: None,
            source: None,
            created_at: 0,
            updated_at: 0,
            file_mtime: 0,
            file_sha256: String::new(),
            confidence: 1.0,
        };
        artifact::upsert(&cat, &row).unwrap();

        let src = tmp.path().join("docs/issues/2026-09-13-example-bug.md");
        std::fs::create_dir_all(src.parent().unwrap()).unwrap();
        std::fs::write(
            &src,
            "---\nid: aabbccdd11223345\nkind: bug\n---\n# Example Bug\n",
        )
        .unwrap();

        let ctx = TestToolContextBuilder::new(cat)
            .with_root(Root {
                name: "test-repo".into(),
                path: tmp.path().to_path_buf(),
            })
            .build();

        assert!(
            std::process::Command::new("git")
                .arg("-C")
                .arg(tmp.path())
                .arg("init")
                .output()
                .is_ok_and(|o| o.status.success()),
            "fixture needs a git repo for the scan to run at all"
        );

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
                "id": "aabbccdd11223345",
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

    /// The setup `cleared_fixture` documents, for any artifact path and id: one catalogued
    /// artifact with a frontmatter `id:` in a real git repo. `body` follows the frontmatter.
    #[cfg(test)]
    async fn fixture_at(
        rel: &str,
        id: &str,
        body: &str,
    ) -> (tempfile::TempDir, super::ToolContext) {
        fixture_in("", rel, id, body).await
    }

    /// [`fixture_at`] with the managed root `root_rel` below the git checkout (`""` is the top
    /// level). `rel` is relative to that root, and so is every path the move reports.
    #[cfg(test)]
    async fn fixture_in(
        root_rel: &str,
        rel: &str,
        id: &str,
        body: &str,
    ) -> (tempfile::TempDir, super::ToolContext) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join(root_rel);
        let cat = Catalog::open_in_memory().unwrap();

        let row = ArtifactRow {
            id: id.into(),
            abs_path: root.join(rel),
            kind: "bug".into(),
            status: "open".into(),
            title: Some("Example Bug".into()),
            owners: vec![],
            tags: vec![],
            topic: None,
            time_scope: None,
            source: None,
            created_at: 0,
            updated_at: 0,
            file_mtime: 0,
            file_sha256: String::new(),
            confidence: 1.0,
        };
        artifact::upsert(&cat, &row).unwrap();

        let src = root.join(rel);
        std::fs::create_dir_all(src.parent().unwrap()).unwrap();
        std::fs::write(&src, format!("---\nid: {id}\nkind: bug\n---\n{body}")).unwrap();

        let ctx = TestToolContextBuilder::new(cat)
            .with_root(Root {
                name: "test-repo".into(),
                path: root,
            })
            .build();

        assert!(
            std::process::Command::new("git")
                .arg("-C")
                .arg(tmp.path())
                .arg("init")
                .output()
                .is_ok_and(|o| o.status.success()),
            "fixture needs a git repo for the scan to run at all"
        );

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
                "id": "aabbccdd11223399",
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
                "id": "aabbccdd11223399",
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
                "id": "aabbccdd11223399",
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
            "aabbccdd11223399",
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
        let box_dir = "docs/trackers/ledgers/bugs";
        let notes = format!("{box_dir}/files/2026-01-01-k/notes.md");
        let local = format!("{box_dir}/.hidden/2026-01-01-k/local.md");
        write_citer(&tmp, &notes, "See [[2026-09-13-example-bug]].\n");
        write_citer(&tmp, &local, "See [[2026-09-13-example-bug]].\n");
        write_citer(
            &tmp,
            &format!("{box_dir}/files/2026-01-01-k/2026-09-13-example-bug.md"),
            "A capture named like the key.\n",
        );

        let result = move_to(
            &ctx,
            "aabbccdd11223399",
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
            "aabbccdd11223399",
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
            "aabbccdd11223399",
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
            "the frontmatter the move repaired must survive the rewrite: {moved}"
        );
        assert_eq!(
            result["key_citations_rewritten"],
            serde_json::json!([{
                "path": "docs/issues/archive/2026-09-13-renamed-bug.md",
                "count": 1
            }]),
        );
    }

    /// Keys are not unique (`rel_path_for` is not injective). When another document still holds the
    /// old key, `[[oldkey]]` names THAT document and the citers are right as they stand, so a
    /// rewrite would redirect them to the wrong file. The move says why it withheld the rewrite.
    #[tokio::test]
    async fn a_key_another_document_still_holds_is_not_rewritten() {
        let (tmp, ctx) = cleared_fixture().await;
        write_citer(&tmp, "docs/other/2026-09-13-example-bug.md", "# Other\n");
        let text = "See [[2026-09-13-example-bug]].\n";
        write_citer(&tmp, "docs/a.md", text);

        let result = move_to(
            &ctx,
            "aabbccdd11223399",
            "docs/issues/archive/2026-09-13-renamed-bug.md",
        )
        .await;

        assert_eq!(result["key_changed"], true);
        assert_eq!(
            read_rel(&tmp, "docs/a.md"),
            text,
            "the old key still names another document, so its citers are not ours to redirect"
        );
        assert_eq!(result["key_citations_rewritten"], serde_json::json!([]));
        let why = result["key_rewrite_skipped"]
            .as_str()
            .unwrap_or_else(|| panic!("a withheld rewrite must say why: {result}"));
        assert!(
            why.contains("2026-09-13-example-bug") && why.contains("docs/other/"),
            "the reason must name the key and the document that holds it: {why}"
        );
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
            "aabbccdd11223399",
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

        let result = move_to(&ctx, "aabbccdd11223388", "docs/beta/README.md").await;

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
            "aabbccdd11223399",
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
            "aabbccdd11223399",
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
            "aabbccdd11223399",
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
            "aabbccdd11223399",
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
            "aabbccdd11223399",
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
            "aabbccdd11223399",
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
            "aabbccdd11223399",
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

        let result = move_to(&ctx, "aabbccdd11223399", "docs/Bad_Name.md").await;

        assert_eq!(read_rel(&tmp, "docs/a.md"), text);
        assert_eq!(result["key_changed"], true);
        assert!(result["new_key"].is_null());
        let why = result["key_rewrite_skipped"]
            .as_str()
            .unwrap_or_else(|| panic!("a withheld rewrite must say why: {result}"));
        assert!(why.contains("no key"), "{why}");
    }

    /// A managed root below the top level of its git checkout sees only its own subtree, and a
    /// README at that root would take a different key. The holders and the citers elsewhere in the
    /// repository are unknown, so nothing is rewritten and the move says why.
    #[tokio::test]
    async fn a_managed_root_below_the_git_top_level_rewrites_nothing() {
        let (tmp, ctx) = fixture_in(
            "sub",
            "docs/2026-09-13-example-bug.md",
            "aabbccdd11223377",
            "# Example Bug\n",
        )
        .await;
        let text = "See [[2026-09-13-example-bug]].\n";
        write_citer(&tmp, "sub/docs/a.md", text);

        let result = move_to(
            &ctx,
            "aabbccdd11223377",
            "docs/archive/2026-09-13-renamed-bug.md",
        )
        .await;

        assert_eq!(result["moved"], true);
        assert_eq!(read_rel(&tmp, "sub/docs/a.md"), text);
        let why = result["key_rewrite_skipped"]
            .as_str()
            .unwrap_or_else(|| panic!("a withheld rewrite must say why: {result}"));
        assert!(why.contains("top level"), "{why}");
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
            "aabbccdd11223399",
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
            "aabbccdd11223399",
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
            "aabbccdd11223366",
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
            "aabbccdd11223399",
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
                "id": "aabbccdd11223399",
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

    /// The id scan reports `null` when it could not run, exactly as its path twin does.
    ///
    /// Mirrors `a_citation_scan_that_cannot_run_reports_null_not_an_empty_list` on purpose:
    /// the two fields are read as a pair, so a caller who learns that `null` means "unasked"
    /// for one and gets `[]` for the other has been told two different things by one
    /// response. The tmp fixture is not a git repo, so the scan fails outright.
    ///
    /// Mutation this kills: `.unwrap_or_default()` on `citing_ids`, or seeding it with
    /// `Some(vec![])` when git is unavailable.
    #[tokio::test]
    async fn the_id_scan_reports_null_when_it_cannot_run() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx(tmp.path());

        let result = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "aabbccdd11223344",
                "new_rel_path": "docs/archive/foo.md"
            }),
        )
        .await
        .unwrap();

        assert!(
            result["inbound_id_citations"].is_null(),
            "no git repo means the id scan never ran; an empty array would claim it found \
             nothing: {}",
            result["inbound_id_citations"]
        );
        assert!(
            result["inbound_id_citation_count"].is_null(),
            "the count must be null for the same reason the list is: {}",
            result["inbound_id_citation_count"]
        );
    }

    /// The two citation lists must stay SEPARATE, and this is the assertion that pins it.
    ///
    /// **Why separate rather than one list:** they are re-pointed differently — a path
    /// citation becomes the new path, an id citation becomes the new `id` from this same
    /// response — and a caller sizing a commit needs to know how many of each. Merging them
    /// would also make any "the id list is non-empty" assertion vacuous, because the path
    /// citer would satisfy it.
    ///
    /// The fixture is built so **neither citer can satisfy the other's assertion**: one file
    /// mentions only the stem `foo`, the other only the 16-hex id, and neither string occurs
    /// in the other file. That is what makes a merge detectable — under a merged list both
    /// citers appear in both fields and all four assertions below flip together.
    ///
    /// Mutations this kills: returning `citing_files` for `inbound_id_citations`; passing the
    /// stem rather than `a.id` as the id scan's needle; concatenating the two.
    #[tokio::test]
    async fn the_two_citation_lists_stay_separate() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx(tmp.path());

        assert!(
            std::process::Command::new("git")
                .arg("-C")
                .arg(tmp.path())
                .arg("init")
                .output()
                .is_ok_and(|o| o.status.success()),
            "fixture needs a git repo for either scan to run at all"
        );

        // Cites the PATH only. The word `foo` must not appear in the id-citer below, or this
        // file stops discriminating a merge.
        let path_citer = tmp.path().join("docs/cites-the-path.md");
        std::fs::create_dir_all(path_citer.parent().unwrap()).unwrap();
        std::fs::write(&path_citer, "see `docs/trackers/foo.md`\n").unwrap();

        // Cites the ID only. Deliberately says "the tracker" rather than naming the file: the
        // stem is a substring of the path citer's text and `git grep -F` is a plain substring
        // match, so any mention of `foo` here would put this file in BOTH lists for an honest
        // reason and destroy the discrimination.
        let id_citer = tmp.path().join("docs/cites-the-id.md");
        std::fs::write(&id_citer, "the tracker `aabbccdd11223344` explains why\n").unwrap();

        let result = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "aabbccdd11223344",
                "new_rel_path": "docs/archive/foo.md"
            }),
        )
        .await
        .unwrap();

        let names = |v: &serde_json::Value| -> Vec<String> {
            v.as_array()
                .expect("the scan ran, so the list must be present rather than null")
                .iter()
                .map(|x| x.as_str().unwrap_or_default().to_string())
                .collect()
        };
        let paths = names(&result["inbound_path_citations"]);
        let ids = names(&result["inbound_id_citations"]);

        assert!(
            paths.iter().any(|p| p.ends_with("cites-the-path.md")),
            "the path citer belongs to the path list: {paths:?}"
        );
        assert!(
            !paths.iter().any(|p| p.ends_with("cites-the-id.md")),
            "an id citation is not a path citation; a merged list would put it here: {paths:?}"
        );
        assert!(
            ids.iter().any(|p| p.ends_with("cites-the-id.md")),
            "the id citer must be named so the caller can re-point it to the new id: {ids:?}"
        );
        assert!(
            !ids.iter().any(|p| p.ends_with("cites-the-path.md")),
            "a path citation is not an id citation; a merged list would put it here: {ids:?}"
        );
        assert_eq!(
            result["inbound_id_citation_count"].as_u64(),
            Some(ids.len() as u64),
            "below the cap the count and the sample must agree, or one is derived from the \
             wrong set"
        );
    }

    /// The id scan must NOT exclude the moved file's own new path — the opposite of the path
    /// scan, and the difference is the whole point of the field.
    ///
    /// The path scan excludes the new path because a file carrying its former SLUG in a
    /// superseded note cites itself, which is not work. For the id the reverse holds. This
    /// call has already rewritten the moved file's frontmatter `id:` to the new value, so the
    /// only way the new path can still match `previous_id` is that its BODY names it — a dead
    /// 16-hex token in prose, which is exactly the population nothing else catches.
    /// `audit_doc_refs` scores a stale path-shaped token at `high`; there is no id-shaped
    /// equivalent, and `frontmatter_id_mismatch` only reaches the frontmatter this call just
    /// fixed. So the self-hit here is genuine work, and hiding it would leave the one citation
    /// with no other backstop unreported.
    ///
    /// The body write below is load-bearing for the same reason the sibling test's is: without
    /// it the moved file never matches its own old id and this assertion cannot fail. Do not
    /// "tidy" it away.
    ///
    /// Mutation this kills: passing `&a.new_rel_path` as the id scan's `exclude`, i.e. copying
    /// the path scan's call shape without thinking about which direction it runs in.
    #[tokio::test]
    async fn the_id_scan_reports_the_moved_files_own_body_citing_its_old_id() {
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

        // A superseded note in the artifact's OWN body, naming the id it is about to lose.
        let src = tmp.path().join("docs/trackers/foo.md");
        let seeded = std::fs::read_to_string(&src).unwrap();
        std::fs::write(
            &src,
            format!("{seeded}\nsuperseding the note filed as `aabbccdd11223344`\n"),
        )
        .unwrap();

        let result = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "aabbccdd11223344",
                "new_rel_path": "docs/archive/foo.md"
            }),
        )
        .await
        .unwrap();

        let ids: Vec<String> = result["inbound_id_citations"]
            .as_array()
            .expect("the scan ran, so the list must be present rather than null")
            .iter()
            .map(|v| v.as_str().unwrap_or_default().to_string())
            .collect();

        assert!(
            ids.iter().any(|p| p.ends_with("docs/archive/foo.md")),
            "the moved file's own body cites a now-dead id and nothing else will report it: \
             {ids:?}"
        );

        // THE CONTROL, and it is what stops this test passing under a broken frontmatter
        // repair. The file must be listed because of the BODY note, not because its `id:` line
        // still asserts the old value — if the repair regressed, this test would go green for
        // the wrong reason and read as coverage of the exclusion decision.
        let moved = std::fs::read_to_string(tmp.path().join("docs/archive/foo.md")).unwrap();
        assert!(
            !moved.contains("id: aabbccdd11223344"),
            "the frontmatter id must already be repaired, or the assertion above is measuring \
             the repair's failure rather than the exclusion decision: {moved:?}"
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
                "id": "aabbccdd11223344",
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

    /// BL-23 / `docs/issues/archive/2026-08-16-a-moved-artifacts-frontmatter-asserts-its-pre-move-id.md`.
    ///
    /// A move mints a new id, and the file's own `id:` keeps asserting the old one —
    /// which resolves to nothing. This has to be repaired **here**, in the same call
    /// as the graft, because by the time anyone notices, no write path can reach the
    /// file: `edit_file`'s markdown and raw routes both refuse a librarian-managed
    /// artifact, and `doc(update)`'s `extra` writes custom keys but never `id`.
    ///
    /// The `file_sha256` assertion is the load-bearing one. It fails if the rewrite
    /// happens after the hash is taken — the catalog would then record a digest of a
    /// file that no longer exists on disk, and the next reindex would see the row as
    /// dirty on every walk.
    #[tokio::test]
    async fn move_rewrites_the_frontmatter_id_it_just_invalidated() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx(tmp.path());

        let result = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "aabbccdd11223344",
                "new_rel_path": "docs/archive/foo.md"
            }),
        )
        .await
        .unwrap();

        assert_eq!(result["id_changed"], true);
        let new_id = result["id"].as_str().unwrap().to_string();

        let moved = tmp.path().join("docs/archive/foo.md");
        let text = std::fs::read_to_string(&moved).unwrap();
        let (fm, body) = crate::librarian::frontmatter::parse(&text).unwrap();
        let fm = fm.expect("frontmatter must survive the move");

        assert_eq!(
            fm.id.as_deref(),
            Some(new_id.as_str()),
            "the file must assert the id it now has, not the one it was moved away from"
        );
        assert_eq!(
            fm.kind.as_deref(),
            Some("tracker"),
            "rewriting `id` must not disturb the other frontmatter fields"
        );
        assert!(
            body.contains("# Foo"),
            "the body must be byte-untouched, got: {body:?}"
        );

        let cat = ctx.catalog.lock();
        let row = artifact::get(&cat, &new_id).unwrap().unwrap();
        assert_eq!(
            row.file_sha256,
            crate::librarian::util::sha_of_bytes(text.as_bytes()),
            "the recorded sha must describe the file AFTER the frontmatter rewrite — \
             hashing before it leaves the row permanently dirty"
        );
    }

    /// The other half, and the reason this is not simply the normalizing writer.
    ///
    /// `frontmatter::rewrite_frontmatter_normalizing` inserts a frontmatter block when none exists,
    /// so applying it unconditionally would stamp an `id:` onto files that never had
    /// one — and a stamped id is exactly what subjects a file to the librarian guard
    /// (BL-33). Archiving `docs/trackers/archive/skill-frictions.md` would silently make it
    /// unreachable by `edit_file`, the workflow CLAUDE.md documents for it.
    ///
    /// A file with no `id:` is not asserting anything false. Only a wrong id is repaired.
    #[tokio::test]
    async fn move_does_not_stamp_an_id_onto_a_file_that_never_had_one() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx(tmp.path());

        let prose = tmp.path().join("docs/trackers/prose.md");
        std::fs::write(&prose, "---\nkind: tracker\nstatus: active\n---\n# Prose\n").unwrap();
        {
            let cat = ctx.catalog.lock();
            let row = ArtifactRow {
                id: "1111222233334444".into(),
                abs_path: prose.clone(),
                kind: "tracker".into(),
                status: "active".into(),
                title: Some("Prose Tracker".into()),
                owners: vec![],
                tags: vec![],
                topic: None,
                time_scope: None,
                source: None,
                created_at: 0,
                updated_at: 0,
                file_mtime: 0,
                file_sha256: String::new(),
                confidence: 1.0,
            };
            artifact::upsert(&cat, &row).unwrap();
        }

        mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "1111222233334444",
                "new_rel_path": "docs/archive/prose.md"
            }),
        )
        .await
        .unwrap();

        let text = std::fs::read_to_string(tmp.path().join("docs/archive/prose.md")).unwrap();
        let (fm, _) = crate::librarian::frontmatter::parse(&text).unwrap();
        assert!(
            fm.expect("frontmatter block preserved").id.is_none(),
            "a file with no id must not gain one — stamping it would newly subject a \
             prose tracker to the librarian guard. Got: {text:?}"
        );
    }

    /// BL-34, asserted at the caller.
    ///
    /// `frontmatter::replace_scalar_line`'s own tests prove the splice; they cannot prove
    /// `move` *reaches for* it. That gap is exactly how the re-serialization shipped —
    /// `move_rewrites_the_frontmatter_id_it_just_invalidated` was green throughout,
    /// because it only ever asserted that the id changed.
    ///
    /// The fixture is hand-authored YAML: flow sequence, double-quoted title, a
    /// `{Placeholder}` (valid YAML for a flow mapping), a null key. Every one is
    /// something a parse→write round-trip rewrites.
    #[tokio::test]
    async fn move_preserves_hand_authored_frontmatter_outside_the_id_line() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx(tmp.path());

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
        std::fs::write(tmp.path().join("docs/trackers/foo.md"), original).unwrap();

        let result = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "aabbccdd11223344",
                "new_rel_path": "docs/archive/foo.md"
            }),
        )
        .await
        .unwrap();
        let new_id = result["id"].as_str().unwrap().to_string();

        let moved = std::fs::read_to_string(tmp.path().join("docs/archive/foo.md")).unwrap();

        let before: Vec<&str> = original.lines().collect();
        let after: Vec<&str> = moved.lines().collect();
        assert_eq!(
            before.len(),
            after.len(),
            "the line count must not change — a re-serialized block drops null keys and \
             expands flow values. Got:\n{moved}"
        );
        for (b, a) in before.iter().zip(&after) {
            if b.starts_with("id:") {
                continue;
            }
            assert_eq!(b, a, "only the id line may change. Got:\n{moved}");
        }

        // Quoting is the splice's call (`scalar_can_be_bare`), so accept either form —
        // what matters is that the line now names the id the move minted.
        assert!(
            moved.contains(&format!("id: {new_id}")) || moved.contains(&format!("id: '{new_id}'")),
            "the id line must carry the new id, got:\n{moved}"
        );
    }

    /// A move must carry the artifact's history onto the new id, and that id
    /// must survive the next reindex.
    ///
    /// Catalog identity is `id == artifact_id_from_abs(abs_path)` — stated in
    /// `src/librarian/tools/doctor.rs` and relied on by `migrate_v6`. A move that
    /// kept the old id while rewriting `abs_path` leaves that invariant broken,
    /// and the next reindex's `artifact::upsert` pre-clean (`DELETE FROM artifact
    /// WHERE abs_path=? AND id != ?`) deletes the row — cascading its events,
    /// links, observations and augmentation away.
    ///
    /// Measured 2026-08-16 against the live catalog: one reindex following a
    /// 22-tracker archive sweep took the event count from 1845 to 1834 while
    /// reporting `removed: 0`.
    /// docs/issues/archive/2026-08-16-reindex-rekeys-moved-artifacts-and-cascades-away-their-events.md
    ///
    /// **The reindex step is the whole test.** Asserting only that history
    /// follows the move passes the moment `graft_rows` is wired up, and would
    /// still pass if the row were left mismatched — the deletion happens later,
    /// on a walk the test never runs.
    #[tokio::test]
    async fn move_carries_history_onto_the_new_id_and_survives_a_reindex() {
        use crate::librarian::catalog::events;

        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx(tmp.path());
        let old_id = "aabbccdd11223344";

        // History the artifact accumulated while it was live.
        {
            let cat = ctx.catalog.lock();
            events::insert(
                &cat,
                &events::TestEventRowBuilder::new(old_id, "note").build(),
            )
            .unwrap();
        }

        let result = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": old_id,
                "new_rel_path": "docs/archive/foo.md"
            }),
        )
        .await
        .unwrap();

        let archived = tmp.path().join("docs/archive/foo.md");
        let new_id = crate::librarian::ids::artifact_id_from_abs(&archived);

        assert_eq!(
            result["id"].as_str(),
            Some(new_id.as_str()),
            "move must report the id the artifact now has, not the one it had"
        );

        {
            let cat = ctx.catalog.lock();
            assert!(
                artifact::get(&cat, old_id).unwrap().is_none(),
                "the old id must not survive — it no longer matches the path it hashes from"
            );
            let row = artifact::get(&cat, &new_id)
                .unwrap()
                .expect("the artifact must live under the path-derived id");
            assert!(row.abs_path.ends_with("docs/archive/foo.md"));
            assert!(
                events::latest_for_artifact(&cat, &new_id)
                    .unwrap()
                    .is_some(),
                "the event history must be grafted onto the new id, not cascade-deleted"
            );
        }

        // The step that matters: a walk over the repo must now hit ON CONFLICT(id)
        // rather than the abs_path pre-clean, and leave the history alone.
        {
            let cat = ctx.catalog.lock();
            let rules = crate::librarian::classify::load_rules(
                "[[rule]]\nglob = \"**/docs/**/*.md\"\nkind = \"tracker\"\n",
            )
            .unwrap();
            crate::librarian::indexer::index_repo_sync(
                &cat,
                &rules,
                tmp.path(),
                &globset::GlobSet::empty(),
                false,
                false,
                false,
            )
            .unwrap();

            assert!(
                artifact::get(&cat, &new_id).unwrap().is_some(),
                "the reindex must not re-key the artifact it just found in place"
            );
            assert!(
                events::latest_for_artifact(&cat, &new_id)
                    .unwrap()
                    .is_some(),
                "the event history must survive the reindex"
            );
        }
    }

    /// A `doc(move)` on a ledger holding durable outgoing citations must carry them
    /// across AND say that it did.
    ///
    /// The catalog-level guard lives in `catalog::graft`; this one exists because the
    /// number has to survive a SECOND hand-written surface. `history_grafted` is a
    /// hand-picked projection of `GraftReport`, so a row the graft preserves but no
    /// field names is invisible to every caller of the tool — and the bug this closes
    /// was reported by a `move` whose return value carried a four-field INBOUND
    /// citation block while destroying the outbound ones in silence.
    /// docs/issues/archive/2026-09-17-graft-cascade-deletes-the-source-ledgers-outgoing-entry-citations.md
    #[tokio::test]
    async fn move_carries_durable_outgoing_citations_and_reports_the_count() {
        use crate::librarian::catalog::entry_cite::{self, EntryCiteRow};

        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx(tmp.path());
        let old_id = "aabbccdd11223344";

        {
            let cat = ctx.catalog.lock();
            cat.conn
                .execute(
                    "UPDATE artifact SET slug='foo-tracker' WHERE id=?1",
                    [old_id],
                )
                .unwrap();
            // `origin: "write"` is load-bearing: a scan-origin row is rebuilt by the
            // next write-mode `link_scan`, so losing one would prove nothing. Only a
            // durable row makes this about data no rescan can bring back.
            entry_cite::insert_with(
                &cat.conn,
                &EntryCiteRow {
                    src_slug: "foo-tracker".into(),
                    src_local: "T-1".into(),
                    dst_ref: "somewhere:F-2".into(),
                    rel: "cites".into(),
                    origin: "write".into(),
                    created_at: 1,
                },
            )
            .unwrap();
        }

        let result = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": old_id,
                "new_rel_path": "docs/archive/foo.md"
            }),
        )
        .await
        .unwrap();

        {
            let cat = ctx.catalog.lock();
            let rows = entry_cite::outgoing(&cat, "foo-tracker").unwrap();
            assert_eq!(
                rows.len(),
                1,
                "the durable outgoing citation must survive the archive move — \
                 `doc(move)` is the route CLAUDE.md mandates over `git mv` precisely \
                 to protect catalog state"
            );
            assert_eq!(rows[0].origin, "write", "and must still be durable");
        }

        assert_eq!(
            result["history_grafted"]["entry_citations"], 1,
            "and `move` must REPORT it: a preservation no caller can observe is \
             indistinguishable from the silent destruction it replaced, which is how \
             this went unnoticed through a whole citation-accounting block"
        );
    }

    /// A move RE-FILES the artifact's chunk vectors onto the new id — it does not
    /// delete them, and it does not leave them under the dead one.
    ///
    /// This is the test that would have caught the shipped bug, and it has to be
    /// here rather than in `artifact_store`: the store's own tests prove `refile`
    /// works when called, which was never in doubt. What was broken is that
    /// nothing called it. `move_renames_file_and_updates_catalog` passes on the
    /// pre-fix code, and so does every other test in this module, because a
    /// successful move and a successful move that stranded its vectors produce
    /// byte-identical responses apart from the field added for exactly that reason.
    ///
    /// Both directions are asserted, and both matter, because the two backends
    /// failed in OPPOSITE directions from this one missing call: Qdrant left the
    /// vectors under the old id (orphans that answer queries and resolve to
    /// nothing), while sqlite's FK cascade deleted them outright when the graft
    /// dropped the old row. So `new == 3` alone would pass the Qdrant bug if it
    /// also copied, and `old == 0` alone would pass a delete.
    #[tokio::test]
    async fn move_refiles_chunk_vectors_onto_the_new_id() {
        use crate::librarian::artifact_store::test_support::InMemoryArtifactStore;
        // The trait, for `upsert` on the concrete fixture type.
        use crate::librarian::artifact_store::ArtifactVectorStore;

        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        let row = ArtifactRow {
            id: "aabbccdd11223344".into(),
            abs_path: tmp.path().join("docs/trackers/foo.md"),
            kind: "tracker".into(),
            status: "active".into(),
            title: Some("Foo Tracker".into()),
            owners: vec![],
            tags: vec![],
            topic: None,
            time_scope: None,
            source: None,
            created_at: 0,
            updated_at: 0,
            file_mtime: 0,
            file_sha256: String::new(),
            confidence: 1.0,
        };
        artifact::upsert(&cat, &row).unwrap();
        let src = tmp.path().join("docs/trackers/foo.md");
        std::fs::create_dir_all(src.parent().unwrap()).unwrap();
        std::fs::write(
            &src,
            "---\nid: aabbccdd11223344\nkind: tracker\n---\n# Foo\n",
        )
        .unwrap();

        let store = Arc::new(InMemoryArtifactStore::default());
        // Three chunks, not one: a per-chunk bug that moved only the first would be
        // invisible against a single-chunk fixture, which behaves identically under
        // "re-file all" and "re-file one".
        for (c, v) in [("c1", 0.25f32), ("c2", 0.5), ("c3", 0.75)] {
            store
                .upsert("p", c, "aabbccdd11223344", &[v, 1.0 - v])
                .await
                .unwrap();
        }
        // A second artifact that must not move. Without it, a `refile` that
        // re-pointed the entire store would pass every assertion below.
        store
            .upsert("p", "c9", "other-art", &[9.0, 9.0])
            .await
            .unwrap();

        let ctx = TestToolContextBuilder::new(cat)
            .with_root(Root {
                name: "test-repo".into(),
                path: tmp.path().to_path_buf(),
            })
            .with_artifact_store(store.clone())
            .build();

        let result = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "aabbccdd11223344",
                "new_rel_path": "docs/archive/foo.md"
            }),
        )
        .await
        .unwrap();

        let new_id = result["id"].as_str().unwrap().to_string();
        assert_eq!(
            result["vectors_refiled"], 3,
            "the count is reported so a caller can tell a re-file from the no-op it replaced"
        );

        assert_eq!(
            store.chunks_under(&new_id),
            3,
            "vectors did not follow the artifact"
        );
        assert_eq!(
            store.chunks_under("aabbccdd11223344"),
            0,
            "a vector still answers under the dead id — the Qdrant-shaped orphan"
        );
        assert_eq!(
            store.chunks_under("other-art"),
            1,
            "an unrelated artifact was re-filed"
        );

        // Vectors and chunk ids unchanged: re-filing must not re-embed, and the
        // catalog's `artifact_chunk` rows still name these chunk ids, so a re-keyed
        // point would be an orphan wearing the right artifact id.
        assert_eq!(
            store.chunk("c1"),
            Some((new_id.clone(), vec![0.25, 0.75])),
            "the vector was recomputed or dropped rather than re-filed"
        );
    }

    /// A vector store that is REACHABLE-BUT-FAILING must not refuse the move.
    ///
    /// `artifact_store.rs`'s own `refile` doc already states the requirement —
    /// *"`mv` calls this on every id-changing move, including … an unreachable
    /// Qdrant. A `refile` that failed there would turn a working archive into a
    /// refused one."* — and until this test the code could not honour it. `mv`
    /// handled a store that could not be CONSTRUCTED (`None` → `vectors_refiled:
    /// null`, whose own field doc reads *"no vector backend was reachable"*), and
    /// propagated a store that constructed and then failed at CALL time. Those are
    /// the same operational fact — Qdrant is down — reached by two paths, and only
    /// one had a fallback.
    ///
    /// **The failure was invisible to the documented gate.** `server-stack` is not
    /// in `default`, so `cargo test --workspace` never compiles the Qdrant backend;
    /// CI's `--features server-stack` lane did, found no Qdrant, and red for four
    /// days while every local gate stayed green. This test needs neither feature
    /// nor daemon: it injects the failure directly, so it runs in the lean lane too.
    ///
    /// **Why `null` and not `0`.** The distinction is already load-bearing in this
    /// file — `0` asserts "asked, the artifact had none", which would be a lie here
    /// and would make a stranded-vector bug read as a clean move. The error text is
    /// carried in a sibling field rather than dropped, because a re-file that
    /// silently did not happen is the defect the neighbouring test exists to catch.
    #[tokio::test]
    async fn a_failing_vector_store_does_not_refuse_the_move() {
        use crate::librarian::artifact_store::ArtifactVectorStore;

        /// Mirrors an unreachable Qdrant: constructs fine, errors on the call.
        /// `list_collections(artifact)` is the verbatim context string CI saw.
        struct UnreachableStore;
        #[async_trait::async_trait]
        impl ArtifactVectorStore for UnreachableStore {
            async fn upsert(&self, _: &str, _: &str, _: &str, _: &[f32]) -> anyhow::Result<()> {
                anyhow::bail!("list_collections(artifact)")
            }
            async fn delete(&self, _: &str) -> anyhow::Result<()> {
                anyhow::bail!("list_collections(artifact)")
            }
            async fn refile(&self, _: &str, _: &str) -> anyhow::Result<u64> {
                anyhow::bail!("list_collections(artifact)")
            }
            async fn knn(
                &self,
                _: Option<&str>,
                _: &[f32],
                _: usize,
            ) -> anyhow::Result<Vec<(String, f32)>> {
                anyhow::bail!("list_collections(artifact)")
            }
        }

        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        let row = ArtifactRow {
            id: "aabbccdd11223344".into(),
            abs_path: tmp.path().join("docs/trackers/foo.md"),
            kind: "tracker".into(),
            status: "active".into(),
            title: Some("Foo Tracker".into()),
            owners: vec![],
            tags: vec![],
            topic: None,
            time_scope: None,
            source: None,
            created_at: 0,
            updated_at: 0,
            file_mtime: 0,
            file_sha256: String::new(),
            confidence: 1.0,
        };
        artifact::upsert(&cat, &row).unwrap();
        let src = tmp.path().join("docs/trackers/foo.md");
        std::fs::create_dir_all(src.parent().unwrap()).unwrap();
        std::fs::write(
            &src,
            "---\nid: aabbccdd11223344\nkind: tracker\n---\n# Foo\n",
        )
        .unwrap();

        let ctx = TestToolContextBuilder::new(cat)
            .with_root(Root {
                name: "test-repo".into(),
                path: tmp.path().to_path_buf(),
            })
            .with_artifact_store(Arc::new(UnreachableStore))
            .build();

        let result = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "aabbccdd11223344",
                "new_rel_path": "docs/archive/foo.md"
            }),
        )
        .await
        .expect(
            "a move must not be refused because the vector store is down — the catalog \
             half is the half that matters, and `reindex` heals the vectors",
        );

        assert_eq!(result["moved"], true);
        assert!(
            result["id"]
                .as_str()
                .is_some_and(|s| s != "aabbccdd11223344"),
            "the re-key must still have happened: {result:#}"
        );
        assert!(
            result["vectors_refiled"].is_null(),
            "null means 'no vector backend was reachable'; 0 would claim the artifact \
             had no vectors, which is a different and unverified fact: {result:#}"
        );
        // The degradation must be legible. Silence here is the failure mode the
        // sibling test above was written to catch, one layer down.
        assert!(
            result["vectors_refile_error"]
                .as_str()
                .is_some_and(|e| e.contains("list_collections")),
            "a re-file that did not happen must say so, or a stranded-vector bug \
             reads as a clean move: {result:#}"
        );
        // The file moved on disk regardless of the store.
        assert!(tmp.path().join("docs/archive/foo.md").exists());
        assert!(!src.exists());
    }

    #[tokio::test]
    async fn move_errors_if_destination_exists() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx(tmp.path());

        let dst = tmp.path().join("docs/archive/foo.md");
        std::fs::create_dir_all(dst.parent().unwrap()).unwrap();
        std::fs::write(&dst, "already here").unwrap();

        let err = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "aabbccdd11223344",
                "new_rel_path": "docs/archive/foo.md"
            }),
        )
        .await
        .unwrap_err();

        let err = err.to_string();
        assert!(err.contains("already exists"));
        // The other half of the discrimination added by
        // docs/issues/archive/2026-09-15-a-half-completed-move-is-refused-with-a-remedy-that-deletes-the-artifact.md.
        // A GENUINELY occupied destination keeps the delete-it remedy and must not be
        // reported as a half-completed move. Without this pair the branch condition is
        // unguarded: collapsing `if !old_full.exists()` to `if true` left all 29 tests
        // green (measured via scripts/mutation-probe.sh, SURVIVED), because both messages
        // say "already exists" and only the remedy differs.
        assert!(
            err.contains("delete it first"),
            "an occupied destination really is safe to clear, so it must keep that \
             remedy: {err}"
        );
        assert!(
            !err.contains("recorded path"),
            "and must not be reported as a half-completed move — the source file is still \
             exactly where the catalog says it is: {err}"
        );
    }
    /// The catalog row of `id` as the three fields a refused move must leave alone.
    fn row_fields(ctx: &ToolContext, id: &str) -> (String, std::path::PathBuf, String) {
        let cat = ctx.catalog.lock();
        let row = artifact::get(&cat, id).unwrap().expect("the row exists");
        (row.id, row.abs_path, row.file_sha256)
    }

    /// The destination is free when `call` checks it, and a file appears there before the
    /// publish. The seam fires only inside `rename_no_clobber_with`, so what this test detects is
    /// a move that does NOT publish through `rename_no_clobber`: such a move replaces the occupant
    /// silently (its bytes are lost and the catalog re-keys onto them), where the no-clobber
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
        let before = row_fields(&ctx, "aabbccdd11223344");
        assert!(!dst.exists(), "precondition: the destination is free");

        // The hook runs under the catalog lock `call` holds, so it touches the file system only.
        let _planted = crate::util::fs::set_before_publish(|p| {
            std::fs::write(p, "RACER").unwrap();
        });
        let err = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "aabbccdd11223344",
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
        assert!(
            !text.contains("recorded path"),
            "the source still exists, so this is not a half-completed move: {text}"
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
        assert_eq!(
            row_fields(&ctx, "aabbccdd11223344"),
            before,
            "the row is untouched"
        );
        let cat = ctx.catalog.lock();
        assert!(
            artifact::get(&cat, &crate::librarian::ids::artifact_id_from_abs(&dst))
                .unwrap()
                .is_none(),
            "nothing was re-keyed onto the destination"
        );
    }

    /// Moving a link moves the LINK: the target keeps its bytes and the link keeps its target.
    /// (`hard_link` on Linux does not follow a link at the source; this pins that.)
    #[cfg(unix)]
    #[tokio::test]
    async fn moving_a_symlink_moves_the_link_and_not_its_target() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx(tmp.path());
        let target = tmp.path().join("docs/real.md");
        let content = "---\nid: 0123456789abcdef\nkind: tracker\n---\n# Real\n";
        std::fs::write(&target, content).unwrap();
        let link = tmp.path().join("docs/trackers/link.md");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let id = crate::librarian::ids::artifact_id_from_abs(&link);
        {
            let cat = ctx.catalog.lock();
            let mut row = artifact::get(&cat, "aabbccdd11223344").unwrap().unwrap();
            row.id = id.clone();
            row.abs_path = link.clone();
            artifact::upsert(&cat, &row).unwrap();
        }

        mv::call(
            &ctx,
            serde_json::json!({ "id": id, "new_rel_path": "docs/archive/link.md" }),
        )
        .await
        .expect("an absolute in-repo link moves");

        let moved = tmp.path().join("docs/archive/link.md");
        assert!(
            std::fs::symlink_metadata(&moved)
                .unwrap()
                .file_type()
                .is_symlink(),
            "what arrived is the link, not a copy of its target"
        );
        assert_eq!(std::fs::read_link(&moved).unwrap(), target);
        assert!(
            std::fs::symlink_metadata(&link).is_err(),
            "the old name is gone"
        );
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
    /// must fail with the file at ONE path (the source), no file at the destination, and the row
    /// untouched. Without the rollback the file is left at both paths.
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
        let before = row_fields(&ctx, "aabbccdd11223344");
        std::fs::set_permissions(&src_dir, std::fs::Permissions::from_mode(0o555)).unwrap();
        let _restore = RestoreMode(src_dir.clone());

        let err = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "aabbccdd11223344",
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
        assert_eq!(
            row_fields(&ctx, "aabbccdd11223344"),
            before,
            "the row is untouched"
        );
    }

    /// Regression: `docs/issues/archive/2026-09-15-a-half-completed-move-is-refused-with-a-remedy-that-deletes-the-artifact.md`
    ///
    /// `mv` moves the file before re-keying the catalog. When a later step fails, the
    /// artifact is at the destination and the row still names the old path. The retry then
    /// never reaches the move: the destination-exists guard refuses first, and its remedy
    /// — *"choose a different path or delete it first"* — names the artifact's **only**
    /// surviving copy. Following it is data loss.
    ///
    /// The discriminator is already in scope and simply not consulted: `row.abs_path` was
    /// read a few lines earlier, and a destination that exists **while this id's own old
    /// path does not** is a resumed move, not an occupied path.
    ///
    /// LOAD-BEARING: the ABORT trigger must fire on `artifact` INSERT, which is the write
    /// `mv` makes AFTER the move. Move it to a table this path does not write and the
    /// move succeeds, leaving no half-completed state for the second call to meet — every
    /// assertion below then passes while testing nothing.
    #[tokio::test]
    async fn a_half_completed_move_is_named_as_one_not_reported_as_an_occupied_path() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = mk_ctx(tmp.path());
        let old_path = tmp.path().join("docs/trackers/foo.md");
        let new_path = tmp.path().join("docs/archive/foo.md");
        let args = serde_json::json!({
            "action": "move",
            "id": "aabbccdd11223344",
            "new_rel_path": "docs/archive/foo.md"
        });

        // Fail the catalog re-key AFTER the rename has already landed.
        ctx.catalog
            .lock()
            .conn
            .execute_batch(
                "CREATE TRIGGER fail_artifact BEFORE INSERT ON artifact \
                 BEGIN SELECT RAISE(ABORT, 'simulated upsert failure'); END;",
            )
            .unwrap();

        mv::call(&ctx, args.clone()).await.unwrap_err();

        // The half-completed state this bug is about, asserted rather than assumed.
        assert!(
            new_path.exists(),
            "the rename landed, so the file is at the destination"
        );
        assert!(!old_path.exists(), "and it is no longer at the old path");

        ctx.catalog
            .lock()
            .conn
            .execute_batch("DROP TRIGGER fail_artifact;")
            .unwrap();

        // The retry. It is still refused — resuming is a separate, larger change — but the
        // refusal must not send the caller to delete the file.
        let err = mv::call(&ctx, args).await.unwrap_err().to_string();

        assert!(
            !err.contains("delete it first"),
            "the destination is this artifact's ONLY copy — a remedy telling the caller to \
             delete it is the data-loss branch this fix removes: {err}"
        );
        assert!(
            err.contains("docs/trackers/foo.md"),
            "the refusal must name the artifact's own recorded path, which is what the \
             caller has to restore to resume: {err}"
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

        assert!(err.to_string().contains("unknown id"));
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
        ctx.current_project = Some(Arc::new(
            crate::librarian::current_project::CurrentProject {
                abs_path: tmp.path().to_path_buf(),
                git_root: tmp.path().to_path_buf(),
                main_root: None,
                umbrella: None,
            },
        ));

        let result = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "aabbccdd11223344",
                "new_rel_path": "docs/archive/foo.md"
            }),
        )
        .await
        .unwrap();

        assert_eq!(result["moved"], true);
        assert!(tmp.path().join("docs/archive/foo.md").exists());
        assert!(!tmp.path().join("docs/trackers/foo.md").exists());
        // The id is derived from the path, so a move mints a new one and reports
        // both. History follows via `graft_rows` — see
        // `move_carries_history_onto_the_new_id_and_survives_a_reindex`.
        assert_eq!(result["previous_id"], "aabbccdd11223344");
        assert_eq!(result["id_changed"], true);

        let cat = ctx.catalog.lock();
        let new_id = result["id"].as_str().unwrap();
        let row = artifact::get(&cat, new_id).unwrap().unwrap();
        assert!(row.abs_path.ends_with("docs/archive/foo.md"));
        assert!(
            artifact::get(&cat, "aabbccdd11223344").unwrap().is_none(),
            "the old id must not linger as a second row"
        );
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
        ctx.current_project = Some(Arc::new(
            crate::librarian::current_project::CurrentProject {
                abs_path: child.clone(),
                git_root: child.clone(),
                main_root: None,
                umbrella: None,
            },
        ));

        let result = mv::call(
            &ctx,
            serde_json::json!({
                "action": "move",
                "id": "aabbccdd11223344",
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
                "id": "aabbccdd11223344",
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

    #[tokio::test]
    async fn mv_of_main_artifact_from_worktree_is_refused() {
        let ctx = crate::librarian::tools::worktree::test_support::wt_ctx(
            Catalog::open_in_memory().unwrap(),
        );
        let main_id = {
            let c = ctx.catalog.lock();
            crate::librarian::tools::worktree::test_support::seed_main_tracker(&c)
        };

        let err = mv::call(
            &ctx,
            serde_json::json!({"id": main_id, "new_rel_path": "docs/trackers/moved.md"}),
        )
        .await
        .unwrap_err();
        assert!(
            err.to_string().contains("worktree"),
            "refusal names the worktree overlay: {err}"
        );
    }

    #[tokio::test]
    async fn mv_of_worktree_born_artifact_is_allowed() {
        // Mirror of the delete-side test: an artifact born under the
        // worktree's own root (nested inside main_root) must not be refused.
        let tmp = tempfile::tempdir().unwrap();
        let main_root = tmp.path().to_path_buf();
        let wt_root = main_root.join(".worktrees/feat");
        std::fs::create_dir_all(wt_root.join("docs")).unwrap();
        let file_path = wt_root.join("docs/new.md");
        std::fs::write(
            &file_path,
            "---\nid: mvwtbornmvwtbo1\nkind: tracker\n---\n# New\n",
        )
        .unwrap();

        let id = "mvwtbornmvwtbo1";
        let cat = Catalog::open_in_memory().unwrap();
        artifact::upsert(
            &cat,
            &ArtifactRow {
                id: id.into(),
                abs_path: file_path.clone(),
                kind: "tracker".into(),
                status: "active".into(),
                title: Some("Worktree-born".into()),
                owners: vec![],
                tags: vec![],
                topic: None,
                time_scope: None,
                source: None,
                created_at: 0,
                updated_at: 0,
                file_mtime: 0,
                file_sha256: String::new(),
                confidence: 1.0,
            },
        )
        .unwrap();

        let ctx = TestToolContextBuilder::new(cat)
            .with_current_project(Arc::new(
                crate::librarian::current_project::CurrentProject {
                    abs_path: wt_root.clone(),
                    git_root: wt_root.clone(),
                    main_root: Some(main_root.clone()),
                    umbrella: None,
                },
            ))
            .build();

        let result = mv::call(
            &ctx,
            serde_json::json!({"id": id, "new_rel_path": "docs/moved.md"}),
        )
        .await
        .unwrap();

        assert_eq!(result["moved"], true);
        assert!(wt_root.join("docs/moved.md").exists());
        assert!(
            !file_path.exists(),
            "worktree-born artifact must actually be moved, not refused"
        );
    }

    // --- The archive guard at the move surface. Moving a `fixed`/`mitigated` bug under an
    // `archive` directory takes it out of doctor's `terminal_status_without_fix_anchor` (which
    // skips archive paths) exactly as `update`'s flip to `archived` does.
    // docs/issues/archive/2026-09-28-archived-without-fix-provenance-is-unchecked.md

    /// LOAD-BEARING: the exact shape `doctor` parses — two labelled bullets, backticked.
    const FIX_PROVENANCE: &str =
        "## Fix provenance\n\n- **SHA:** `5a72304c` (`experiments`)\n- **patch-id:** `e9f8df63b911`\n";

    /// A bug at `rel`, catalogued at `status`, whose file body is `body` (hash-free unless a
    /// test adds a pointer).
    fn mk_bug_ctx(tmp: &std::path::Path, rel: &str, status: &str, body: &str) -> ToolContext {
        let cat = Catalog::open_in_memory().unwrap();
        let path = tmp.join(rel);
        let row = ArtifactRow {
            id: "bbccddee11223344".into(),
            abs_path: path.clone(),
            kind: "bug".into(),
            status: status.into(),
            title: Some("Example".into()),
            owners: vec![],
            tags: vec![],
            topic: None,
            time_scope: None,
            source: None,
            created_at: 0,
            updated_at: 0,
            file_mtime: 0,
            file_sha256: String::new(),
            confidence: 1.0,
        };
        artifact::upsert(&cat, &row).unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            format!("---\nid: bbccddee11223344\nkind: bug\nstatus: {status}\n---\n{body}"),
        )
        .unwrap();
        TestToolContextBuilder::new(cat)
            .with_root(Root {
                name: "test-repo".into(),
                path: tmp.to_path_buf(),
            })
            .build()
    }

    #[tokio::test]
    async fn moving_an_unanchored_fixed_or_mitigated_bug_into_archive_is_refused_and_moves_nothing()
    {
        for status in ["fixed", "mitigated"] {
            let tmp = tempfile::tempdir().unwrap();
            let rel = "docs/issues/2026-09-28-example.md";
            let dest = "docs/issues/archive/2026-09-28-example.md";
            let ctx = mk_bug_ctx(tmp.path(), rel, status, "## Summary\n\nNo pointer here.\n");

            let err = mv::call(
                &ctx,
                serde_json::json!({"id": "bbccddee11223344", "new_rel_path": dest}),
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
            assert!(
                artifact::get(&ctx.catalog.lock(), "bbccddee11223344")
                    .unwrap()
                    .is_some(),
                "{status}: the row must not be re-keyed"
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
                "id": "bbccddee11223344",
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
            serde_json::json!({"id": "bbccddee11223344", "new_rel_path": dest}),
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
            serde_json::json!({"id": "bbccddee11223344", "new_rel_path": dest}),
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
                serde_json::json!({"id": "bbccddee11223344", "new_rel_path": dest}),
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
}
