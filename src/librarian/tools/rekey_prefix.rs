use super::{LibrarianRecoverableError, ToolContext};
use crate::librarian::catalog::rekey::{self, RekeyMode, RekeyReport};
use anyhow::Result;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
struct Args {
    id: String,
    from: String,
    to: String,
    #[serde(default)]
    force: bool,
}

/// Argument parse for `rekey_prefix`: pure, no catalog or filesystem access. `call` runs it
/// first, and [`preflight`] runs it alone so a malformed call is refused before anything resolves.
fn parse_args(args: Value) -> Result<Args> {
    serde_json::from_value(args).map_err(|e| {
        super::deser_error(
            e,
            "rekey_prefix",
            "doc(action=\"rekey_prefix\") requires 'id', 'from' and 'to'",
            "e.g. doc(action=\"rekey_prefix\", id=\"<key>\", from=\"T\", to=\"SRI\"). \
             Dry run by default — read the report, then pass force=true to apply.",
        )
    })
}

/// The part of `call` that cannot write: refuses a malformed call with the tool's own error.
/// See `artifact::preflight`.
pub(crate) fn preflight(args: &Value) -> Result<()> {
    parse_args(args.clone()).map(|_| ())
}

/// Move a ledger's entry-id namespace from one prefix to another, in its files.
///
/// The counterpart `update_entry` deliberately refuses: an entry id is defined by a heading and
/// named by citations, so a field patch cannot re-key it. This action moves the namespace as one
/// unit, in one call: the ledger's headings, index rows, prose self-citations and frontmatter
/// (`entry_prefix`, `entry_high_water_<PREFIX>`), and the `params_schema` id patterns and `prompt`
/// of the sidecar the ledger declares (`expects_augmentation:`). `id` is the ledger's key (bare or
/// `[[repo/key]]`), resolved over the checkout's derived index; the checkout must have opted in
/// ([`derived_checkout_for_write`](super::derived_checkout_for_write) refuses one that has not,
/// before any change). No old-catalog row is read or made.
///
/// **Dry run by default**, like `delete`. The preview is the same code path with writes
/// suppressed, not a second implementation that counts: every refusal is evaluated before the
/// first write in both modes, so an Ok preview means the apply succeeds, short of an I/O failure.
/// The refusals: the same prefix, a target another ledger owns or the token grammar cannot cite, a
/// target the ledger already declares, an unclosed code fence, a declared sidecar that cannot be
/// read or whose schema still pins the old prefix after the rewrite, a ledger or sidecar the write
/// door would refuse (including one whose directory cannot be written, which the replace needs),
/// a document of the key space that cannot be read (it may hold a citation), and another document
/// that cites an entry of the old prefix.
///
/// The sidecar is written first and the ledger second, so a failure between the two leaves a state
/// the same call repeats from: the sidecar already moved, the ledger still holding the old prefix.
///
/// Motivating case: `docs/issues/archive/2026-09-02-prefix-t-collides-again-with-the-zero-padding-protection-gone.md`.
pub async fn call(ctx: &ToolContext, args: Value) -> Result<Value> {
    let a = parse_args(args)?;
    let project = super::derived_checkout_for_write(ctx)?;
    let target = super::write_target::resolve_for_write(ctx, project, "id", &a.id).await?;
    if a.from == a.to {
        return Err(LibrarianRecoverableError::new(
            "rekey_prefix: `from` and `to` are the same prefix — nothing to move",
        ));
    }
    let mode = if a.force {
        RekeyMode::Apply
    } else {
        RekeyMode::Preview
    };
    let roots = super::managed_roots(ctx);
    let plan = plan(&roots, project, &target, &a).await?;

    if mode == RekeyMode::Apply {
        plan.write(&roots, &target.rel_path)?;
    }

    let mut out = json!({
        "rel_path": target.rel_path,
        "from": a.from,
        "to": a.to,
        "applied": a.force,
        "moved": plan.report,
    });
    if let Some(key) = &target.key {
        out["key"] = json!(key);
    }
    if !a.force {
        out["hint"] = json!(
            "Dry run — nothing was written. Every refusal this action can raise has already \
             been evaluated, so an Ok preview means the apply would also succeed. Re-run with \
             force=true to apply."
        );
    } else {
        // The external half this action deliberately does NOT touch, said at the moment the
        // reader can act on it: other documents are other sessions' live work, and a bare
        // `<from>-N` mention in one is not a citation the call can find. The derived index reads
        // citation edges from the files, so there is nothing else to run.
        out["next_step"] = json!(format!(
            "Other documents were not touched: repoint any mention of a `{}` entry in them. The \
             derived index reads citation edges from the files, so nothing else needs running.",
            a.from
        ));
    }
    Ok(out)
}

/// What a rekey would write: the new text of the ledger (`None` when it has nothing to move), the
/// declared sidecar to rewrite (`None` when it declares none, it is not on disk, or it holds
/// nothing to move), and the counts. Built by [`plan`], which raises every refusal.
struct Plan {
    report: RekeyReport,
    ledger: Option<(std::path::PathBuf, String)>,
    sidecar: Option<SidecarWrite>,
}

struct SidecarWrite {
    /// The path the declaration gives, below the git root: how a refusal names the sidecar.
    shown: String,
    path: std::path::PathBuf,
    text: String,
}

impl Plan {
    /// Write the sidecar, then the ledger, each through the write door. A failure of the second
    /// says that the first is written, and that repeating the call finishes.
    fn write(&self, roots: &[std::path::PathBuf], ledger_shown: &str) -> Result<()> {
        if let Some(sidecar) = &self.sidecar {
            crate::librarian::util::write_catalogued_file(roots, &sidecar.path, &sidecar.text)?;
        }
        if let Some((path, text)) = &self.ledger {
            crate::librarian::util::write_catalogued_file(roots, path, text).map_err(|e| {
                match &self.sidecar {
                    Some(sidecar) => LibrarianRecoverableError::with_hint(
                        format!(
                            "rekey_prefix: the sidecar `{}` was rewritten, but the ledger \
                             `{ledger_shown}` could not be: {e:#}",
                            sidecar.shown
                        ),
                        "Repeat the call: the sidecar holds the new prefix and the ledger \
                         holds the old one.",
                    ),
                    None => e,
                }
            })?;
        }
        Ok(())
    }
}

/// Everything a rekey of `target` would do, computed with no write and with every refusal raised,
/// in the order the refusals are documented: the target prefix (owned or not citable), the ledger's
/// own text (declared target, unclosed fence), the declared sidecar, the write door for both files,
/// then the documents that cite the old prefix.
async fn plan(
    roots: &[std::path::PathBuf],
    project: &crate::librarian::current_project::CurrentProject,
    target: &super::write_target::WriteTarget,
    a: &Args,
) -> Result<Plan> {
    super::create::refuse_taken_prefixes_in_index(
        project,
        &target.abs_path,
        std::slice::from_ref(&a.to),
    )
    .await?;

    let shown = target.rel_path.as_str();
    let text = ledger_text(roots, target)?;
    let mut report = RekeyReport::default();
    let key = target.key.as_deref();
    let ledger = rekey::rekey_ledger_text(&text, shown, &a.from, &a.to, key, &mut report)?
        .map(|new| (target.abs_path.clone(), new));
    let sidecar = plan_sidecar(project, shown, key, &text, a, &mut report)?;
    report.sidecar_rewritten = sidecar.is_some();

    refuse_unwritable(roots, &target.abs_path, shown)?;
    if let Some(sidecar) = &sidecar {
        refuse_unwritable(roots, &sidecar.path, &sidecar.shown)?;
    }
    if let Some(key) = key {
        let citers = citers_of(roots, project, shown, key, &a.from)?;
        if !citers.is_empty() {
            return Err(LibrarianRecoverableError::with_hint(
                format!(
                    "rekey_prefix: grammar citations of this ledger's `{}` entries remain in {}",
                    a.from,
                    citers
                        .iter()
                        .map(|p| format!("`{p}`"))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                format!(
                    "Each of those documents holds a `[[{key}:{}-N]]` citation of an entry that \
                     `{}` names; a rekey moves this ledger's ids and its own text, not theirs. \
                     Rewrite that text first, then run the rekey again. Nothing has been written.",
                    a.from, a.from
                ),
            ));
        }
    }
    Ok(Plan {
        report,
        ledger,
        sidecar,
    })
}

/// The ledger's text, read through the write door's refusals (a link, a path outside the
/// repository, a file the door keeps out) before the read. Each refusal names the ledger by its
/// path below the git root.
fn ledger_text(
    roots: &[std::path::PathBuf],
    target: &super::write_target::WriteTarget,
) -> Result<String> {
    use crate::librarian::read_door::{ReadDoor, ReadError};
    let shown = target.rel_path.as_str();
    ReadDoor::new(roots.to_vec())
        .text_for_write(&target.abs_path)
        .map_err(|e| match e {
            ReadError::Refused(_) => LibrarianRecoverableError::with_hint(
                format!(
                    "rekey_prefix: `{shown}` cannot be read for a write (it is a link, lies \
                     outside the repository, or is a file the read door keeps out)"
                ),
                "Nothing has been written.",
            ),
            ReadError::Io(e) if e.kind() == std::io::ErrorKind::NotFound => {
                LibrarianRecoverableError::with_hint(
                    format!("rekey_prefix: the file `{shown}` is not on disk"),
                    "Nothing has been written.",
                )
            }
            ReadError::Io(e) => anyhow::anyhow!(
                "reading `{shown}` to move its prefix failed: {:?}",
                e.kind()
            ),
        })
}

/// The rewrite of the sidecar the ledger's `expects_augmentation:` names, or `None` when there is
/// nothing to write: no declaration, a declaration with no path, a sidecar not on disk (a rekey
/// never creates one), or a sidecar that holds no old prefix. A declared path that leaves the
/// repository, a sidecar that does not read, and a schema that still pins the old prefix after the
/// rewrite are refusals.
fn plan_sidecar(
    project: &crate::librarian::current_project::CurrentProject,
    ledger_shown: &str,
    key: Option<&str>,
    ledger_text: &str,
    a: &Args,
    report: &mut RekeyReport,
) -> Result<Option<SidecarWrite>> {
    use crate::librarian::augmentation_sidecar as sc;
    let declared = crate::librarian::frontmatter::parse(ledger_text)
        .ok()
        .and_then(|(fm, _)| fm)
        .and_then(|fm| fm.extra.get("expects_augmentation").cloned());
    let Some(sc::Declaration::Declared { sidecar: Some(rel) }) =
        declared.as_ref().map(sc::parse_declaration)
    else {
        return Ok(None);
    };
    let root = &project.git_root;
    let path = sc::confined_path(root, &rel, "rewrite")?;
    if !path.is_file() {
        return Ok(None);
    }
    crate::librarian::util::refuse_write_through_symlink(&path)?;
    let mut shape =
        sc::read_in(root, &rel).map_err(|e| match e.downcast::<LibrarianRecoverableError>() {
            Ok(refusal) => anyhow::Error::new(refusal),
            Err(_) => LibrarianRecoverableError::with_hint(
                format!(
                    "rekey_prefix: the sidecar `{rel}` that `{ledger_shown}` declares does not \
                     read as an augmentation shape"
                ),
                "Fix the sidecar by hand, then repeat the call. Nothing has been written.",
            ),
        })?;
    rekey::rekey_sidecar(&mut shape, &rel, &a.from, &a.to, key, report)?;
    if report.schema_patterns_repointed == 0 && !report.prompt_rewritten {
        return Ok(None);
    }
    Ok(Some(SidecarWrite {
        shown: rel,
        path,
        text: sc::render(&shape)?,
    }))
}

/// The write door's refusals for `path`, raised before the first write so a preview promises them:
/// a link, a path that leaves the repository, a file the process cannot write, and a directory in
/// which it cannot replace the file (the write stages a file beside the target and renames it over,
/// which needs write permission on the directory). A path that does not exist yet is not refused
/// here (a rekey writes none that is absent). `shown` names the file.
fn refuse_unwritable(
    roots: &[std::path::PathBuf],
    path: &std::path::Path,
    shown: &str,
) -> Result<()> {
    crate::librarian::util::refuse_write_through_symlink(path)?;
    crate::librarian::util::refuse_catalogued_path_outside_repo(roots, path, "write")?;
    if path.exists() {
        crate::util::fs::refuse_unwritable_existing(path).map_err(|e| {
            LibrarianRecoverableError::with_hint(
                format!("rekey_prefix: `{shown}` cannot be written ({:?})", e.kind()),
                "Nothing has been written. Make the file writable, then repeat the call.",
            )
        })?;
        crate::util::fs::refuse_unwritable_parent(path).map_err(|e| {
            let dir = match std::path::Path::new(shown).parent() {
                Some(dir) if !dir.as_os_str().is_empty() => {
                    format!("its directory `{}`", dir.display())
                }
                _ => "the repository root".to_owned(),
            };
            LibrarianRecoverableError::with_hint(
                format!(
                    "rekey_prefix: `{shown}` cannot be replaced, because {dir} cannot be \
                     written ({:?})",
                    e.kind()
                ),
                "Nothing has been written. Make that directory writable, then repeat the call.",
            )
        })?;
    }
    Ok(())
}

/// The documents, other than the ledger `ledger_shown` keyed `ledger_key`, that cite one of its
/// `<from>-N` entries in the citation grammar (`[[key:T-3]]`, qualified by a repository or not),
/// each named by its path below the git root, in name order.
///
/// The candidates are every markdown file of the checkout that lies in the key space, whatever its
/// name (a file whose name is no valid key holds no key but can still cite one), and the committed
/// entry files of a box: the listing `doc(move)` rewrites key citations over. The scan fails
/// closed: a candidate that is on disk but whose text cannot be read (a mode that denies it, text
/// that is not UTF-8, a read error) may hold a citation, so the call refuses and names those files.
/// A listed file that is gone from disk, and a candidate the read door refuses (a link out of its
/// repository, a path on the deny-list), are not documents of the index and are skipped. A rekey
/// moves this ledger's ids and its own text, never another document's, so a grammar citation in a
/// citer would keep naming an entry the ledger no longer defines.
pub(super) fn citers_of(
    roots: &[std::path::PathBuf],
    project: &crate::librarian::current_project::CurrentProject,
    ledger_shown: &str,
    ledger_key: &str,
    from_prefix: &str,
) -> Result<Vec<String>> {
    use crate::librarian::identity::grammar::{extract, Reference};
    use crate::librarian::identity::key_space;
    use crate::librarian::read_door::ReadError;
    /// The unreadable files a refusal names; the rest are counted.
    const NAMED: usize = 5;
    let unknown = |what: &str| {
        LibrarianRecoverableError::with_hint(
            format!(
                "rekey_prefix: {what}, so the documents that cite `{ledger_shown}` are unknown"
            ),
            "Nothing has been written. Fix that, then repeat the call.",
        )
    };
    let root = &project.git_root;
    let space = key_space::load(root)
        .map_err(|_| unknown(&format!("{} cannot be read", key_space::KEY_SPACE_FILE_REL)))?;
    let listed = crate::librarian::lifecycle::scan::key_space_markdown_candidates(root, &space)
        .map_err(|_| unknown("the files of the checkout cannot be listed"))?;

    let door = crate::librarian::read_door::ReadDoor::new(roots.to_vec());
    let mut citers = std::collections::BTreeSet::new();
    let mut unreadable: Vec<&str> = Vec::new();
    for path in listed.iter().filter(|p| p.as_str() != ledger_shown) {
        let text = match door.text(&root.join(path)) {
            Ok(text) => text,
            Err(ReadError::Refused(_)) => continue,
            Err(ReadError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(ReadError::Io(_)) => {
                unreadable.push(path);
                continue;
            }
        };
        if !text.contains(ledger_key) {
            continue;
        }
        let cites_the_ledger = extract(&text).iter().any(|c| {
            matches!(
                &c.reference,
                Reference::Entry { key, token, .. }
                    if key.as_str() == ledger_key
                        && rekey::retarget_token(token, from_prefix, from_prefix).is_some()
            )
        });
        if cites_the_ledger {
            citers.insert(path.clone());
        }
    }
    if !unreadable.is_empty() {
        let mut named: Vec<String> = unreadable
            .iter()
            .take(NAMED)
            .map(|p| format!("`{p}`"))
            .collect();
        if unreadable.len() > NAMED {
            named.push(format!("and {} more", unreadable.len() - NAMED));
        }
        return Err(LibrarianRecoverableError::with_hint(
            format!(
                "rekey_prefix: {} cannot be read, so the documents that cite `{ledger_shown}` \
                 are unknown",
                named.join(", ")
            ),
            format!(
                "Nothing has been written. Make them readable or list them under `exclude` in \
                 {}, then repeat the call.",
                key_space::KEY_SPACE_FILE_REL
            ),
        ));
    }
    Ok(citers.into_iter().collect())
}
