use crate::librarian::catalog::cite_text::grammar_form_of;
use crate::librarian::catalog::dual_write::{
    commit_after_file_write, write_entry_into_ledger, FileWrite, RetryRule,
};
use crate::librarian::catalog::Catalog;
use crate::librarian::text::cites::with_cites;
use crate::librarian::text::entry_section::{
    body_claimed_indices, body_entry_heading_level, cite_did_not_resolve, cite_is_ambiguous,
    claims_an_owned_prefix, declared_prefixes_from_frontmatter, ledger_key_note,
    prefix_owners_among, refuse_taken_prefixes_among, refuse_undeclared_prefix, PendingSection,
};
use crate::librarian::text::twin_write::find_unrecorded_section;
use crate::librarian::tools::LibrarianRecoverableError;
use anyhow::Result;
use rusqlite::OptionalExtension;
use serde_json::{json, Value};

#[derive(Debug, Clone)]
pub struct AugmentationRow {
    pub artifact_id: String,
    pub prompt: String,
    pub params: String, // raw JSON text
    pub created_at: String,
    pub updated_at: String,
    /// Optional JSON Schema (draft-07+) validating `params` on every merge.
    pub params_schema: Option<String>,
    /// When true, artifact_update prepends a new dated section instead of replacing the body.
    pub append_mode: bool,
    /// Max number of dated `## YYYY-MM-DD` sections to retain. Oldest are dropped beyond cap.
    pub history_cap: Option<i64>,
    /// Names the params array whose objects are the tracker's filterable
    /// entry rows (e.g. "failures", "children"). None = not entry-filterable.
    pub entry_collection: Option<String>,
}

pub fn upsert(cat: &Catalog, row: &AugmentationRow) -> Result<()> {
    cat.conn.execute(
        "INSERT INTO artifact_augmentation
           (artifact_id, prompt, params, created_at, updated_at,
            params_schema, append_mode, history_cap, entry_collection)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(artifact_id) DO UPDATE SET
           prompt = excluded.prompt,
           params = excluded.params,
           params_schema = excluded.params_schema,
           append_mode = excluded.append_mode,
           history_cap = excluded.history_cap,
           entry_collection = excluded.entry_collection,
           updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
        rusqlite::params![
            row.artifact_id,
            row.prompt,
            row.params,
            row.created_at,
            row.updated_at,
            row.params_schema,
            row.append_mode as i64,
            row.history_cap,
            row.entry_collection,
        ],
    )?;
    Ok(())
}

pub fn get(cat: &Catalog, artifact_id: &str) -> Result<Option<AugmentationRow>> {
    get_by_conn(&cat.conn, artifact_id)
}

/// The columns of `artifact_augmentation`, in the order [`row_from_sql`] reads them.
pub(crate) const AUGMENTATION_COLUMNS: &str =
    "artifact_id, prompt, params, created_at, updated_at, \
     params_schema, append_mode, history_cap, entry_collection";

/// `get` against a bare connection, for callers that hold one rather than a `Catalog` —
/// notably `doctor`'s scan family, whose functions all take `&rusqlite::Connection`.
pub fn get_by_conn(
    conn: &rusqlite::Connection,
    artifact_id: &str,
) -> Result<Option<AugmentationRow>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {AUGMENTATION_COLUMNS} FROM artifact_augmentation WHERE artifact_id = ?1"
    ))?;
    let mut rows = stmt.query_map([artifact_id], row_from_sql)?;
    Ok(rows.next().transpose()?)
}

pub(crate) fn row_from_sql(row: &rusqlite::Row<'_>) -> rusqlite::Result<AugmentationRow> {
    Ok(AugmentationRow {
        artifact_id: row.get(0)?,
        prompt: row.get(1)?,
        params: row.get(2)?,
        created_at: row.get(3)?,
        updated_at: row.get(4)?,
        params_schema: row.get(5)?,
        append_mode: row.get::<_, i64>(6).map(|v| v != 0)?,
        history_cap: row.get(7)?,
        entry_collection: row.get(8)?,
    })
}

/// What a prose-ledger allocation assigned, and what it was derived from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllocateOutcome {
    /// The assigned `<id_prefix>-N`.
    pub id: String,
    /// Highest index the markdown body already claims, if any.
    pub body_max: Option<u64>,
    /// Highest index a previous allocation reserved, if any. Non-`None` with a
    /// value at or above `body_max` means an id was handed out and the body has
    /// not caught up — see the leak note below.
    pub reserved_max: Option<u64>,
    /// Highest index the ledger's COMMITTED frontmatter mark carried on entry.
    /// The only one of the three that survives a clone, a move, or compaction.
    pub frontmatter_max: Option<u64>,
    /// Heading level this ledger's existing entry sections use, when it has any.
    ///
    /// Carried so the caller can phrase its "now write the section" hint in the
    /// ledger's own shape instead of asserting one. `None` means the body headed
    /// nothing — and the caller must then say the level is a default rather than an
    /// observation. See `body_entry_heading_level`, and U-40 in
    /// `docs/trackers/codescout-usage-frictions.md` for what the assertion cost.
    ///
    /// Deliberately still an OBSERVATION even when a `PendingSection` was written:
    /// the allocator formats that section at `heading_level.unwrap_or(2)`, but it does
    /// not overwrite this field with the level it chose. A caller cannot otherwise
    /// tell "the ledger uses H3" from "nothing was headed, so I picked H2", and
    /// asserting the latter as the former is U-40 itself.
    pub heading_level: Option<usize>,
    /// Whether a `PendingSection` was supplied and written in the same file write.
    ///
    /// `false` is the reserve-only path: the id is durable, the entry is the caller's
    /// to write, and the returned hint must say so. `true` means the entry is already
    /// on disk with a `def_re`-conformant heading and the caller must NOT write it
    /// again.
    pub section_written: bool,
    /// Whether the section this call carried was ALREADY in the file (a failed earlier call
    /// wrote it and persisted no id), so this call recorded that section's id and wrote no
    /// second one. `section_written` is `true` then: the section is on disk and the caller
    /// must not write it again. See [`twin_write::find_unrecorded_section`].
    pub adopted: bool,
    /// Each cite of the call as the grammar text written into the section, in input order with
    /// exact repeats dropped. Empty when the call carried no cites.
    pub cites: Vec<String>,
    /// Set when the ledger's own file name is not a canonical key and a section was written: the
    /// entry is in the file and its bare token resolves inside the ledger, but `[[key:TOKEN]]`
    /// cannot name it from another document until the file is renamed. The params path carries
    /// the same note (`AppendOutcome::key_note`).
    pub key_note: Option<String>,
}

/// Every prefix declared by an artifact under `root`, mapped to the declaring paths.
///
/// Both declarations count as ownership — `entry_prefix` (a ledger allocating ids) and
/// `external_prefix` (a namespace whose ids live outside markdown). Status is ignored, and
/// that is load-bearing: an ARCHIVED ledger still owns its namespace, because citations of
/// its entries still resolve to it, and a new ledger reusing the prefix would capture them
/// as silent wrong edges — `T-1`…`T-12` bound ~65 citations of three retired ledgers into a
/// new one that way (docs/issues/archive/2026-08-18-three-ledgers-own-prefix-t-kept-apart-only-by-zero-padding.md).
pub(crate) fn prefix_owners_under(
    conn: &rusqlite::Connection,
    root: &std::path::Path,
) -> Result<std::collections::BTreeMap<String, Vec<String>>> {
    let mut stmt = conn.prepare("SELECT abs_path FROM artifact ORDER BY abs_path")?;
    let paths: Vec<String> = stmt
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    prefix_owners_among(paths.into_iter().map(std::path::PathBuf::from), root)
}

/// Refuse to let `declaring` claim any of `prefixes` that another artifact in the same
/// repository already owns, naming the owner and offering free alternatives.
///
/// The collision this closes is not a small-namespace problem — 37 prefixes are in use out
/// of ~18,000 expressible — it is two authors picking the same mnemonic (`T` for tool, test
/// and task), which nothing checked. Asked at every WRITE path that can declare a prefix:
/// `doc(create)` and `rekey_prefix` read the owners from the checkout's derived index
/// (`create::refuse_taken_prefixes_in_index`, through [`refuse_taken_prefixes_among`]), and
/// `doc(update)` reads them from the old catalog's rows (through
/// [`refuse_taken_prefixes_shown`]). A hand-edited frontmatter bypasses all three, which is what
/// `doctor`'s `entry_prefix_declared_twice` is for.
///
/// Scoped to `declaring`'s git root, falling back to its directory outside a repository. A
/// catalog that has not indexed a sibling ledger yet cannot see it — a false ACCEPT, the
/// permissive direction, which `doctor` catches after the next reindex. A linked WORKTREE is
/// its own git root here and cannot see the main checkout's ledgers either; same direction,
/// caught by `doctor` after the next reindex.
///
/// This form reads the owners from the old catalog's rows, and is compiled for the tests of the
/// policy only: `doc(update)` reads the same rows through [`refuse_taken_prefixes_shown`], and
/// `doc(create)` and `rekey_prefix` read the derived index ([`refuse_taken_prefixes_among`]);
/// each names the owners below the git root.
#[cfg(test)]
pub(crate) fn refuse_taken_prefixes(
    conn: &rusqlite::Connection,
    declaring: &std::path::Path,
    prefixes: &[String],
) -> Result<()> {
    refuse_taken_prefixes_shown(conn, declaring, prefixes, &|owner| owner.to_string())
}

/// [`refuse_taken_prefixes`], naming each owner by `show(stored path)`: the derived arm shows
/// owners below the git root, since a refusal of that arm names no absolute path. The identity
/// gives [`refuse_taken_prefixes`]'s text exactly.
pub(crate) fn refuse_taken_prefixes_shown(
    conn: &rusqlite::Connection,
    declaring: &std::path::Path,
    prefixes: &[String],
    show: &dyn Fn(&str) -> String,
) -> Result<()> {
    if !claims_an_owned_prefix(prefixes) {
        return Ok(());
    }
    let dir = declaring.parent().unwrap_or(std::path::Path::new("."));
    let root = crate::librarian::current_project::lookup_git_root(dir)
        .unwrap_or_else(|| dir.to_path_buf());
    let owners = prefix_owners_under(conn, &root)?;
    refuse_taken_prefixes_among(&owners, declaring, prefixes, show)
}

/// Allocate the next `<id_prefix>-N` for a **ledger**: an artifact that declares
/// `entry_prefix: <PREFIX>` in its frontmatter and keeps entries as
/// `## PREFIX-N` body sections and/or `| PREFIX-N |` index rows.
///
/// This is the allocator's second caller, alongside `append_entry`. The split is
/// the point: id *identity* is a ledger-wide concern, while pushing a row into
/// `params.<entry_collection>` is one particular storage choice. Nine of the ten
/// numeric prefixes in `docs/TAXONOMY.md` keep entries in prose, so gating
/// identity on params left them allocating by hand — which is how the R-N ledger
/// came to reuse nine ids for unrelated lessons.
///
/// **The counter is derived from three inputs, and committed to one.** `entry_prefix`
/// and `entry_high_water_<PREFIX>` both live in committed frontmatter, so a fresh
/// clone knows what the ledger is *and* how far it has counted. `entry_reservation`
/// is machine-local and now serves only as the within-machine race guard it is
/// actually good at, and `body_max` is a cross-check. `next` is the max of all three.
///
/// An earlier version of this function derived the counter from the reservation and
/// the body alone, and argued the machine-local table was safe to lose because it was
/// "re-derivable from the committed body". That premise held only while the live body
/// contained every id ever issued — and compaction, which moves entries out to an
/// archive companion, lowers `body_max` by design, while the machine-local reservation is
/// absent on a fresh clone or a second machine (`graft_rows` folds a source's reservations
/// onto the destination row, keeping the higher mark). With both understating, the `.max(1)` floor
/// reissued `HY-1`, and because the resolver binds a token to its sole ACTIVE definer,
/// every historical citation silently re-pointed with no dangling or ambiguous count
/// moving. Measured 2026-08-17;
/// `docs/issues/archive/2026-08-17-ledger-id-reissue-silently-repoints-citations.md`.
///
/// **Why this is race-free without writing the entry.** The reservation is
/// recorded inside the same `IMMEDIATE` transaction that reads the maximum, so a
/// concurrent caller observes it and receives N+1. Handing back an id without
/// recording it would only move the race — that is the defect in a bare "next
/// free index" lookup, measured 2026-08-17 with a four-minute margin between two
/// sessions computing the same `R-97` (R-98). Because the reservation is durable,
/// the body write may safely follow in a separate call, which keeps entry prose
/// unconstrained by any server-side template.
///
/// A reserved-but-never-written id leaks an integer. Deliberate: integers are
/// cheap, and every ledger convention in this repo already forbids reuse.
///
/// **`cites`** are written only with a `section`: each is resolved ([`resolve_cites`], the params
/// path's resolver) inside the transaction before the reservation is staged, and the section is
/// written with one `**Cites:**` line at its end; the `entry_cite` `origin='write'` rows are
/// inserted beside the reservation. `cites` without a section are refused with nothing reserved,
/// and a cite the grammar cannot name refuses the whole call. A retry adopts an orphan section
/// only when its title, body and cites all match: the adoption key is the section as rendered.
pub fn allocate_entry_id_with_cites(
    cat: &mut Catalog,
    artifact_id: &str,
    id_prefix: &str,
    section: Option<&PendingSection>,
    cites: &[String],
) -> Result<AllocateOutcome> {
    // `cites` have no place to land without a section: the entry's text is the section, and a
    // cite with no text would exist only as a catalog row (spec requirement 3). Refused before the
    // transaction opens, so nothing is read, reserved or written.
    if !cites.is_empty() && section.is_none() {
        return Err(LibrarianRecoverableError::with_hint(
            "allocate_entry_id: `cites` needs a section to be written into".to_string(),
            "Pass `title`, `body` and `anchor_heading` together with `cites`: the server writes the \
             citations as a `**Cites:**` line at the end of the section. Nothing has been \
             reserved."
                .to_string(),
        ));
    }
    let roots = cat.write_roots();
    let tx = cat
        .conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;

    let abs_path: Option<String> = tx
        .query_row(
            "SELECT abs_path FROM artifact WHERE id = ?1",
            [artifact_id],
            |r| r.get(0),
        )
        .optional()?;
    let Some(abs_path) = abs_path else {
        return Err(LibrarianRecoverableError::new(format!(
            "allocate_entry_id: unknown artifact `{artifact_id}`"
        )));
    };
    // The document as a refusal may name it: its label, never the absolute path.
    let label = crate::librarian::text::twin_write::document_label(std::path::Path::new(&abs_path));
    let doc = crate::librarian::read_door::ReadDoor::new(roots.clone())
        .text_for_write(std::path::Path::new(&abs_path))
        .map_err(|e| match e {
            crate::librarian::read_door::ReadError::Refused(r) => r,
            crate::librarian::read_door::ReadError::Io(e) => {
                LibrarianRecoverableError::new(format!(
                    "allocate_entry_id: cannot read {label}: {} — the ledger's own body is \
                 where the id maximum is derived from",
                    crate::librarian::text::twin_write::without_path(
                        &e.to_string(),
                        std::path::Path::new(&abs_path),
                        &label
                    )
                ))
            }
        })?;

    // One read, three answers: the declaration, the body maximum, and (via the
    // body) the durability check the caller needs.
    let (fm, body) = crate::librarian::frontmatter::parse(&doc)
        .map_err(|e| LibrarianRecoverableError::new(format!("allocate_entry_id: {e}")))?;
    // Scalar or sequence: a session log legitimately owns two namespaces (F-N
    // frictions and W-N wins), so `entry_prefix: [F, W]` must be as valid as
    // `entry_prefix: R`. Reservations are keyed per (artifact, prefix), so the
    // counters stay independent either way.
    let declared = declared_prefixes_from_frontmatter(fm.as_ref());

    if !declared.iter().any(|d| d == id_prefix) {
        return Err(refuse_undeclared_prefix(
            &label,
            id_prefix,
            &declared,
            artifact_id,
        ));
    }

    // Line-anchored headings and index-row leading cells only, so a prose aside
    // cannot blow a hole in the numbering. Scanned over the BODY, so a prefix
    // mentioned in frontmatter is not mistaken for an entry.
    let body_claimed = body_claimed_indices(body, id_prefix);
    let body_max = body_claimed.iter().next_back().copied();

    // The COMMITTED high-water mark, and the only input that survives what
    // `body_max` and `reserved_max` cannot: a fresh clone or a second machine (no
    // reservation row), and compaction (which lowers `body_max` BY DESIGN when
    // entries move to an archive companion). Accepts a number or a string, because a hand-written
    // or previously-quoted value should still be honoured rather than silently
    // read as absent — reading it as absent is exactly the reissue.
    let frontmatter_max: Option<u64> =
        crate::librarian::text::twin_write::frontmatter_mark(&doc, id_prefix);

    // SQLite has no unsigned integers and rusqlite does not implement FromSql for
    // u64, so the column round-trips as i64. Clamping at 0 keeps a hand-edited
    // negative row from wrapping into a colossal id.
    let reserved_max: Option<u64> = tx
        .query_row(
            "SELECT max_allocated FROM entry_reservation WHERE artifact_id = ?1 AND prefix = ?2",
            rusqlite::params![artifact_id, id_prefix],
            |r| r.get::<_, i64>(0),
        )
        .optional()?
        .map(|v| v.max(0) as u64);

    // A section already in the file under this title, body and cites, whose id the reservation table
    // does not cover, is the orphan of a failed earlier call: that call wrote the file, then lost
    // the catalog COMMIT, so its id was never persisted. Adopt it instead of numbering a second
    // section (C1-R3). "Recorded" here is ONE per-prefix maximum, so a peer that reserved a
    // higher id after our failed commit makes the orphan look recorded and it is not adopted;
    // the commit below keeps `RetryRule::DeleteFirst` for exactly that case (C1-R22).
    //
    // Every cite is resolved and rendered as grammar text BEFORE the reservation is staged and
    // before anything is written ([`resolve_cites`], the params path's own resolver): a cite the
    // grammar cannot name refuses the call, the transaction drops, and no reservation, section,
    // mark or `entry_cite` row exists. The adoption key is the section AS RENDERED with its
    // `**Cites:**` line, so a retry with the same title, body and cites adopts, and different
    // cites are a new entry.
    let resolved = resolve_cites(&tx, Some(&abs_path), cites, section.is_some())?;
    let rendered: Option<PendingSection> = section.map(|s| with_cites(s, &resolved.forms));
    let adopted_n: Option<u64> = rendered.as_ref().and_then(|s| {
        find_unrecorded_section(&doc, id_prefix, &s.title, &s.body, &|n| {
            reserved_max.is_some_and(|r| n <= r)
        })
    });
    let adopted = adopted_n.is_some();

    // Max of all THREE, so no single input can walk the counter backwards. That is
    // the whole property: each source is unreliable in a different way, and none of
    // them is ever wrong in the *high* direction.
    let next = adopted_n.unwrap_or_else(|| {
        crate::librarian::entry_alloc::next_id(&[body_max, reserved_max, frontmatter_max])
    });

    tx.execute(
        "INSERT INTO entry_reservation (artifact_id, prefix, max_allocated, updated_at)
         VALUES (?1, ?2, ?3, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
         ON CONFLICT(artifact_id, prefix) DO UPDATE SET
           max_allocated = excluded.max_allocated,
           updated_at    = excluded.updated_at",
        rusqlite::params![artifact_id, id_prefix, next as i64],
    )?;
    // The same `origin='write'` rows the params path inserts. A prose entry has no params row,
    // but the row is what the old scanner's tables read until Plan D; the scan's
    // `INSERT OR IGNORE` on `(src_slug, src_local, dst_ref, rel)` keeps one row if it runs later.
    if !resolved.refs.is_empty() {
        let slug = crate::librarian::catalog::artifact::ensure_slug(&tx, artifact_id)?;
        let now = chrono::Utc::now().timestamp_millis();
        for dst_ref in &resolved.refs {
            crate::librarian::catalog::entry_cite::insert_with(
                &tx,
                &crate::librarian::catalog::entry_cite::EntryCiteRow {
                    src_slug: slug.clone(),
                    src_local: format!("{id_prefix}-{next}"),
                    dst_ref: dst_ref.clone(),
                    rel: "cites".to_string(),
                    origin: "write".to_string(),
                    created_at: now,
                },
            )?;
        }
    }

    // Persist the mark BEFORE committing, and fail the whole allocation if it cannot
    // be written. The ordering is the durability argument:
    //
    // * write fails → `?` returns, the transaction rolls back, no id was handed out.
    //   Refusing is right: an id whose committed mark did not advance is precisely
    //   the reissue this exists to prevent, so a silent fallback would reintroduce it.
    // * write succeeds, commit fails → the commit goes through `commit_after_file_write`,
    //   which puts the file back (mark included) whenever it still holds our bytes. Only
    //   when that restore cannot run (a peer rewrote the file, or the restore itself
    //   failed) does the mark stay ahead of the database, and that is still safe: `next`
    //   takes the max, so the following call reads the higher mark and simply skips an
    //   integer.
    //
    // Concurrency on one machine is handled by the enclosing IMMEDIATE transaction —
    // a second session blocks on the write lock, so it cannot interleave here.
    //
    // The mark and the entry section are written by `write_entry_into_ledger` in ONE file
    // write; see `PendingSection` for why this cannot be a second write by the caller.
    //
    // The heading is formatted there and nowhere else: `<level> <ID> — <title>` is
    // exactly `link_scan`'s `def_re` (`^\s*([A-Z]{1,3}-\d+)\s+[—–-]\s+`), so an entry
    // written through this path cannot be born undefined. Callers used to receive the
    // id plus a hint asking them to format it, and a heading missing its
    // dash-and-title defines no token — the mechanism behind ~30 of 39 sampled
    // dangling tokens in this repo. CAP-5 defect class 2.
    // `observed_level` is an OBSERVATION and stays `None` when the body heads nothing,
    // because the caller phrases its hint differently for a default than for a
    // convention — collapsing it with the formatting default is U-40 in
    // `docs/trackers/codescout-usage-frictions.md`, where a hard-coded `##` told a
    // `###` ledger the wrong level while claiming it was the ledger's own.
    let observed_level = body_entry_heading_level(body, id_prefix);
    let id = format!("{id_prefix}-{next}");
    // An adopted section is already in the file, so only the committed mark can be behind it:
    // it is written when it is below the adopted id (a mark-only write: a failed commit then says
    // the retry is safe, because no section was written by this call), and the file is left
    // alone when the mark already covers it.
    //
    // `abs_path` is the catalog's, and a row can be an in-root link to a file outside the
    // repository; the write refuses a link. Before the commit, so the reservation
    // inserted above rolls back with the transaction.
    let written: Option<FileWrite> = if adopted && frontmatter_max.is_some_and(|m| m >= next) {
        // No write, so no row refresh from `write_entry_into_ledger`. The section and the mark
        // are on disk because an earlier call put them there and its commit failed; that
        // rollback took the row refresh with it, so the row may still hash the older bytes.
        // docs/issues/2026-11-14-adopted-append-entry-with-no-write-never-records-the-file-on-the-row.md
        crate::librarian::catalog::dual_write::record_written_file(
            &tx,
            artifact_id,
            &abs_path,
            &doc,
        )?;
        None
    } else {
        Some(write_entry_into_ledger(
            &tx,
            &roots,
            artifact_id,
            std::path::Path::new(&abs_path),
            &doc,
            id_prefix,
            next,
            if adopted { None } else { rendered.as_ref() },
            true,
            "allocate_entry_id",
        )?)
    };

    // A commit that fails after the file write restores the file (when it still holds our
    // bytes) and says which remedy applies, instead of leaving the section behind an id that
    // was never persisted.
    commit_after_file_write(
        tx,
        written.as_ref(),
        &id,
        "allocate_entry_id",
        // An adopted section stays in the file whatever this call wrote, so a failed commit
        // gets the delete-first remedy even when this call wrote nothing or only the mark.
        if adopted {
            RetryRule::AdoptedOrphan
        } else {
            RetryRule::DeleteFirst
        },
    )?;

    // After the commit, like the params path: the note reads the file name and must never be
    // able to fail a write that already succeeded.
    let key_note = if section.is_some() {
        ledger_key_note(&abs_path, &id)
    } else {
        None
    };
    Ok(AllocateOutcome {
        id,
        body_max,
        reserved_max,
        frontmatter_max,
        heading_level: observed_level,
        section_written: section.is_some(),
        adopted,
        cites: resolved.forms,
        key_note,
    })
}
/// [`allocate_entry_id_with_cites`] for a caller with no cites: the same call with `&[]`, so the
/// allocator's many callers keep their signature.
pub fn allocate_entry_id(
    cat: &mut Catalog,
    artifact_id: &str,
    id_prefix: &str,
    section: Option<&PendingSection>,
) -> Result<AllocateOutcome> {
    allocate_entry_id_with_cites(cat, artifact_id, id_prefix, section, &[])
}

/// Resolve a user-supplied cite ref to a stable `entry_cite.dst_ref`.
/// Accepts: a 16-hex artifact id that exists; a `<slug>:<local>` whose slug is a
/// known artifact and whose local exists in that artifact's entry_collection; or a
/// rel_path (suffix of exactly one artifact's abs_path). Rejects anything else.
pub(crate) fn resolve_cite_ref(conn: &rusqlite::Connection, raw: &str) -> Result<String> {
    // 1. artifact id (16 lowercase hex chars).
    let is_hex16 = raw.len() == 16 && raw.bytes().all(|b| b.is_ascii_hexdigit());
    if is_hex16 {
        let exists: bool = conn
            .query_row(
                "SELECT 1 FROM artifact WHERE id=?1",
                rusqlite::params![raw],
                |_| Ok(true),
            )
            .optional()?
            .is_some();
        if exists {
            return Ok(raw.to_string());
        }
    }
    // 2. <slug>:<local>
    if let Some((slug, local)) = raw.split_once(':') {
        let coll: Option<Option<String>> = conn
            .query_row(
                "SELECT au.entry_collection
                   FROM artifact a JOIN artifact_augmentation au ON au.artifact_id = a.id
                  WHERE a.slug = ?1",
                rusqlite::params![slug],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(Some(collection)) = coll {
            let params_text: String = conn.query_row(
                "SELECT au.params FROM artifact a
                   JOIN artifact_augmentation au ON au.artifact_id = a.id
                  WHERE a.slug = ?1",
                rusqlite::params![slug],
                |r| r.get(0),
            )?;
            let params: Value = serde_json::from_str(&params_text).unwrap_or_else(|_| json!({}));
            let local_exists = params
                .get(&collection)
                .and_then(|v| v.as_array())
                .into_iter()
                .flatten()
                .any(|e| e.get("id").and_then(|v| v.as_str()) == Some(local));
            if local_exists {
                return Ok(raw.to_string());
            }
        }
        return Err(LibrarianRecoverableError::new(format!(
            "append_entry: cite `{raw}` — no such entry (slug or local id not found)"
        )));
    }
    // 3. rel_path suffix match — must resolve to exactly one artifact. Byte-exact, not `LIKE`:
    // `LIKE` folds ASCII case, so `notes.md` also named the row of `Notes.md` (and made a
    // pair of them ambiguous). `substr` with a negative start takes the last N CHARACTERS and
    // `length` counts characters, so the two agree for a non-ASCII path.
    let suffix = format!("/{raw}");
    let mut stmt = conn.prepare(
        "SELECT id FROM artifact WHERE abs_path = ?1 OR substr(abs_path, -length(?2)) = ?2",
    )?;
    let ids: Vec<String> = stmt
        .query_map(rusqlite::params![raw, suffix], |r| r.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    match ids.len() {
        1 => Ok(ids.into_iter().next().unwrap()),
        0 => Err(cite_did_not_resolve(raw)),
        n => Err(cite_is_ambiguous(raw, n)),
    }
}

/// The cites of one `append_entry` call after resolution.
struct ResolvedCites {
    /// Each ref's `entry_cite.dst_ref`, in input order (what the `origin='write'` rows key on).
    refs: Vec<String>,
    /// Each ref as grammar text, in input order with exact repeats dropped. Empty when the call
    /// writes no section, so there is no text to carry them.
    forms: Vec<String>,
}

/// Resolves every cite of an `append_entry` call, and, when the call writes a section, renders
/// each as grammar text with [`grammar_form_of`] against the ledger's git root. The first cite
/// that cannot be resolved or named refuses the whole call.
///
/// The ledger's git root is the one above its file ([`lookup_git_root`]); a ledger that lies in
/// no git repository has no repository to name its cites against, so a call that cites from it is
/// refused, by file name. A call with no cites needs no root.
fn resolve_cites(
    conn: &rusqlite::Connection,
    ledger_path: Option<&str>,
    cites: &[String],
    writes_section: bool,
) -> Result<ResolvedCites> {
    let mut refs = Vec::with_capacity(cites.len());
    let mut forms: Vec<String> = Vec::new();
    let text_root = match (writes_section, ledger_path, cites.is_empty()) {
        (true, Some(path), false) => {
            let root =
                crate::librarian::current_project::lookup_git_root(std::path::Path::new(path))
                    .ok_or_else(|| {
                        let name = std::path::Path::new(path)
                            .file_name()
                            .map_or_else(|| path.to_string(), |n| n.to_string_lossy().into_owned());
                        LibrarianRecoverableError::new(format!(
                    "append_entry: `{name}` lies in no git repository, so its citations cannot \
                     be written as grammar text — retry without `cites`; nothing was written"
                ))
                    })?;
            Some(root)
        }
        _ => None,
    };
    for raw in cites {
        let dst_ref = resolve_cite_ref(conn, raw)?;
        if let Some(root) = &text_root {
            let form = grammar_form_of(conn, root, &dst_ref)?;
            if !forms.contains(&form) {
                forms.push(form);
            }
        }
        refs.push(dst_ref);
    }
    Ok(ResolvedCites { refs, forms })
}

pub fn list_all_ids(cat: &Catalog) -> Result<Vec<String>> {
    let mut stmt = cat
        .conn
        .prepare("SELECT artifact_id FROM artifact_augmentation ORDER BY artifact_id")?;
    let ids = stmt
        .query_map([], |row| row.get(0))?
        .collect::<Result<Vec<String>, _>>()?;
    Ok(ids)
}

pub fn get_batch(
    cat: &Catalog,
    ids: &[String],
) -> Result<std::collections::HashMap<String, AugmentationRow>> {
    if ids.is_empty() {
        return Ok(std::collections::HashMap::new());
    }
    let placeholders = ids
        .iter()
        .enumerate()
        .map(|(i, _)| format!("?{}", i + 1))
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!(
        "SELECT {AUGMENTATION_COLUMNS} FROM artifact_augmentation WHERE artifact_id IN ({placeholders})"
    );
    let mut stmt = cat.conn.prepare(&sql)?;
    let params: Vec<&dyn rusqlite::ToSql> = ids.iter().map(|s| s as &dyn rusqlite::ToSql).collect();
    let rows = stmt
        .query_map(params.as_slice(), row_from_sql)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows
        .into_iter()
        .map(|r| (r.artifact_id.clone(), r))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::catalog::artifact::upsert as art_upsert;
    use crate::librarian::preview::row::{ArtifactRow, TestArtifactRowBuilder};
    use crate::librarian::text::entry_section::{PendingIndexRow, RowAnchor};
    use chrono::Utc;

    fn sample_art(id: &str) -> ArtifactRow {
        let now = Utc::now().timestamp_millis();
        TestArtifactRowBuilder::new(id)
            .with_kind("tracker")
            .with_title("T")
            .with_created_at(now)
            .with_updated_at(now)
            .with_file_mtime(now)
            .with_file_sha256("abc")
            .build()
    }

    fn aug(artifact_id: &str) -> AugmentationRow {
        AugmentationRow {
            artifact_id: artifact_id.to_string(),
            prompt: "test prompt".to_string(),
            params: "{}".to_string(),
            created_at: "2026-01-01T00:00:00.000Z".to_string(),
            updated_at: "2026-01-01T00:00:00.000Z".to_string(),
            params_schema: None,
            append_mode: false,
            history_cap: None,
            entry_collection: None,
        }
    }

    #[test]
    fn upsert_and_get_roundtrip() {
        let cat = Catalog::open_in_memory().unwrap();
        art_upsert(&cat, &sample_art("art1")).unwrap();
        upsert(&cat, &aug("art1")).unwrap();
        let row = get(&cat, "art1").unwrap().expect("row should exist");
        assert_eq!(row.artifact_id, "art1");
        assert_eq!(row.prompt, "test prompt");
    }

    // ---- a file this module writes keeps its artifact row current --------------------------

    /// The row's content columns must describe the file this module just wrote. `doctor`'s
    /// `row_behind_file` compares exactly `file_sha256` with the file's hash, so a writer that
    /// leaves the row behind makes every ledger it touches read as needing a `reindex`.
    /// docs/issues/archive/2026-09-28-update-entry-snapshot-resync-leaves-the-catalog-row-behind-its-file.md
    fn assert_row_describes_file(cat: &Catalog, id: &str, path: &std::path::Path, writer: &str) {
        let row = crate::librarian::catalog::artifact::get(cat, id)
            .unwrap()
            .expect("the artifact row exists");
        let on_disk = crate::librarian::util::sha_of_bytes(&std::fs::read(path).unwrap());
        assert_eq!(
            row.file_sha256, on_disk,
            "{writer} rewrote the file, so the row's file_sha256 must hash the bytes it wrote; \
             otherwise doctor reports row_behind_file until a reindex"
        );
        let mtime = std::fs::metadata(path)
            .unwrap()
            .modified()
            .unwrap()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;
        assert_eq!(
            row.file_mtime, mtime,
            "{writer} rewrote the file, so the row's file_mtime must be the file's own mtime"
        );
    }

    /// An artifact row whose content columns describe no file at all.
    fn stale_art(id: &str, path: &std::path::Path) -> ArtifactRow {
        let mut art = sample_art(id);
        art.abs_path = path.to_path_buf();
        // LOAD-BEARING: `abc` is no file's sha256 and `1` no real mtime, so the assertions pass
        // only if the writer stored fresh values. `sample_art`'s `now` mtime can equal the
        // file's to the millisecond and let a missing mtime refresh through.
        art.file_sha256 = "abc".to_string();
        art.file_mtime = 1;
        art
    }

    // ---- a row that is a link to a file outside the repo is never written through -----------
    //
    // Every writer below takes `abs_path` from the catalog row, and a row can name a link out of
    // the repository (a catalogued file replaced by one, or an older catalog). Fixtures replace the ledger a
    // helper just wrote with a link to a copy in a SEPARATE tempdir (bound by the caller; an
    // inline temporary would drop and leave the link dangling). Unix-only: links.

    /// Move `md`'s bytes into a fresh directory and leave a symlink at `md` pointing there.
    /// Returns the directory (keep it alive) and the victim path.
    #[cfg(unix)]
    fn replace_with_outward_link(md: &std::path::Path) -> (tempfile::TempDir, std::path::PathBuf) {
        let outside = tempfile::tempdir().unwrap();
        let victim = outside.path().join("victim.md");
        std::fs::write(&victim, std::fs::read(md).unwrap()).unwrap();
        std::fs::remove_file(md).unwrap();
        std::os::unix::fs::symlink(&victim, md).unwrap();
        (outside, victim)
    }

    /// The assertions every site shares: refused with the link named, the victim byte-identical,
    /// and the link still a link.
    #[cfg(unix)]
    fn assert_refused_and_untouched(
        err: &anyhow::Error,
        md: &std::path::Path,
        victim: &std::path::Path,
        victim_before: &str,
    ) {
        assert!(
            format!("{err:#}").contains("symbolic link"),
            "the refusal must say why: {err:#}"
        );
        assert_eq!(std::fs::read_to_string(victim).unwrap(), victim_before);
        assert!(std::fs::symlink_metadata(md)
            .unwrap()
            .file_type()
            .is_symlink());
    }

    #[cfg(unix)]
    #[test]
    fn allocate_entry_id_refuses_a_row_that_is_a_link_to_a_file_outside_the_repo() {
        let dir = tempfile::tempdir().unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        let (md, before) = ledger_fixture(dir.path(), &mut cat);
        let (_outside, victim) = replace_with_outward_link(&md);

        let err = allocate_entry_id(&mut cat, "art1", "F", None)
            .expect_err("the high-water-mark write must not follow the link");

        assert_refused_and_untouched(&err, &md, &victim, &before);
        // The reservation was inserted inside the transaction before the refusal; it must have
        // rolled back, or the next allocation skips an id for a call that wrote nothing.
        let reserved: Option<i64> = cat
            .conn
            .query_row(
                "SELECT max_allocated FROM entry_reservation WHERE artifact_id='art1'",
                [],
                |r| r.get(0),
            )
            .optional()
            .unwrap();
        assert_eq!(reserved, None, "a refused allocation consumes no id");
    }

    #[test]
    fn allocate_entry_id_leaves_the_row_describing_the_file_it_wrote() {
        let dir = tempfile::tempdir().unwrap();
        let md = dir.path().join("ledger.md");
        // No section: recording the high-water mark alone rewrites the frontmatter, the
        // smallest input on which this writer touches the file.
        std::fs::write(
            &md,
            "---\nkind: tracker\nentry_prefix: F\n---\n\n# Ledger\n\n\
             ## Template for new entries\n\nboilerplate\n",
        )
        .unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        art_upsert(&cat, &stale_art("art1", &md)).unwrap();

        allocate_entry_id(&mut cat, "art1", "F", None).unwrap();

        assert_row_describes_file(&cat, "art1", &md, "allocate_entry_id");
    }

    // ---- prefix uniqueness -----------------------------------------------------------------

    /// A temp repository (`.git` makes it one for `lookup_git_root`) with its ledgers written
    /// to disk AND seeded into the catalog, since the check reads both.
    fn repo_with(files: &[(&str, &str)]) -> (tempfile::TempDir, Catalog) {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join(".git")).unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        for (i, (rel, text)) in files.iter().enumerate() {
            let p = tmp.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, text).unwrap();
            art_upsert(
                &cat,
                &TestArtifactRowBuilder::new(&format!("a{i}"))
                    .with_abs_path(&p)
                    .build(),
            )
            .unwrap();
        }
        (tmp, cat)
    }

    fn prefixes(ps: &[&str]) -> Vec<String> {
        ps.iter().map(|p| p.to_string()).collect()
    }

    /// The whole feature in one case: a second ledger claiming a taken prefix is refused, and
    /// the refusal names who owns it and what is free. The remedy half is asserted as SHAPE
    /// (an owner path, a free alternative), never as prose, so rewording stays green and the
    /// deletion of either half reds.
    #[test]
    fn a_prefix_another_ledger_owns_is_refused_naming_the_owner_and_a_free_alternative() {
        let (tmp, cat) = repo_with(&[(
            "docs/trackers/recon.md",
            "---\nkind: tracker\nentry_prefix: R\n---\n\n## R-1 — first\n",
        )]);
        let err = refuse_taken_prefixes(
            &cat.conn,
            &tmp.path().join("docs/trackers/new.md"),
            &prefixes(&["R"]),
        )
        .unwrap_err();
        let rec = err
            .downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>()
            .expect("a refusal the caller can act on must stay recoverable");
        let text = format!("{} {}", rec.message, rec.hint.clone().unwrap_or_default());
        assert!(text.contains("recon.md"), "must name the owner: {text}");
        assert!(
            text.contains("`RA`") || text.contains("`RB`"),
            "must offer a free alternative to pick instead: {text}"
        );
    }

    /// A suggested alternative is FREE. Load-bearing: `RA` is taken here, so a suggestion
    /// list that skipped the ownership check would offer it — and the first test cannot see
    /// that, since its fixture owns only `R` and every `R?` candidate is free anyway. A
    /// refusal that hands the caller a taken prefix sends them straight into a second refusal.
    #[test]
    fn a_suggested_alternative_is_never_itself_taken() {
        let (tmp, cat) = repo_with(&[
            ("docs/trackers/r.md", "---\nentry_prefix: R\n---\n"),
            ("docs/trackers/ra.md", "---\nentry_prefix: RA\n---\n"),
        ]);
        let err = refuse_taken_prefixes(
            &cat.conn,
            &tmp.path().join("docs/trackers/new.md"),
            &prefixes(&["R"]),
        )
        .unwrap_err();
        let rec = err
            .downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>()
            .unwrap();
        let hint = rec.hint.clone().unwrap_or_default();
        assert!(!hint.contains("`RA`"), "offered a taken prefix: {hint}");
        assert!(
            hint.contains("`RB`"),
            "the next free one should be offered: {hint}"
        );
    }

    /// A prefix the entry-token grammar cannot express is refused even when FREE — the
    /// ownership refusal above never fires here, since no other ledger holds `DCTX`, which is
    /// exactly how the live `DCTX` ledger was born. The remedy is asserted as SHAPE: a
    /// three-letter alternative is offered.
    ///
    /// The `DCX` control is load-bearing: without it, a refusal of EVERY prefix passes.
    /// docs/issues/archive/2026-09-21-a-four-letter-entry-prefix-allocates-but-cannot-be-cited.md
    #[test]
    fn a_prefix_the_token_grammar_cannot_express_is_refused_even_when_free() {
        let (tmp, cat) = repo_with(&[]);
        let new = tmp.path().join("docs/trackers/new.md");
        for bad in ["DCTX", "r"] {
            let err = refuse_taken_prefixes(&cat.conn, &new, &prefixes(&[bad])).unwrap_err();
            let rec = err
                .downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>()
                .expect("a refusal the caller can act on must stay recoverable");
            let hint = rec.hint.clone().unwrap_or_default();
            assert!(
                rec.message.contains(bad),
                "must name `{bad}`: {}",
                rec.message
            );
            if bad == "DCTX" {
                assert!(
                    hint.contains("`DCA`"),
                    "must offer a citable alternative: {hint}"
                );
            } else {
                // Uppercased before suggesting: `rA` would be a second uncitable prefix.
                assert!(hint.contains("`RA`"), "must suggest uppercase: {hint}");
            }
        }
        refuse_taken_prefixes(&cat.conn, &new, &prefixes(&["DCX"]))
            .expect("a free three-letter prefix is citable and must pass");
    }

    /// Re-declaring your OWN prefix is not a conflict — `doc(update)` rewrites the whole
    /// `extra` value, so a ledger touching an unrelated key re-sends its own declaration.
    #[test]
    fn a_ledger_re_declaring_its_own_prefix_is_not_a_conflict() {
        let (tmp, cat) = repo_with(&[(
            "docs/trackers/recon.md",
            "---\nkind: tracker\nentry_prefix: R\n---\n",
        )]);
        refuse_taken_prefixes(
            &cat.conn,
            &tmp.path().join("docs/trackers/recon.md"),
            &prefixes(&["R"]),
        )
        .expect("the owner re-declaring its own prefix must pass");
    }

    /// The owner is recognized under ANY spelling of its path that the catalog's own
    /// write normalization (`RepoPath`, i.e. `to_forward_slash`) maps onto the stored one.
    ///
    /// The Windows shape of this bug: `tmp.path().join("docs/trackers/recon.md")` is
    /// `C:\…\docs/trackers/recon.md` there, the stored row is all-forward-slash, and a raw
    /// text comparison refused the owner as a conflict with itself (c6cff39d, first seen on
    /// the wine lane). The sibling test above only reds on Windows. This one reds
    /// everywhere, because `to_forward_slash` rewrites `\` on every platform. On Linux,
    /// `trackers\recon.md` is ONE filename component, so this path names no real file. It
    /// exists only as a second spelling of the stored path, which is exactly what
    /// `declaring` is on Windows.
    #[test]
    fn the_owner_is_recognized_under_a_backslash_spelling_of_its_own_path() {
        let (tmp, cat) = repo_with(&[(
            "docs/trackers/recon.md",
            "---\nkind: tracker\nentry_prefix: R\n---\n",
        )]);
        refuse_taken_prefixes(
            &cat.conn,
            // Load-bearing: the last separator is a BACKSLASH. With `/` this is the
            // byte-identical spelling and the test passes whether or not `me` is normalized.
            &tmp.path().join("docs").join("trackers\\recon.md"),
            &prefixes(&["R"]),
        )
        .expect("a second spelling of the owner's own path must not read as another owner");
    }

    /// The one shared family. Load-bearing: the declarer here would be refused for `R` in the
    /// same call if the exemption were a blanket "allow everything", so the case pins that
    /// the exemption is F/W and nothing wider.
    #[test]
    fn the_session_log_family_is_shared_and_nothing_else_is() {
        let (tmp, cat) = repo_with(&[
            (
                "docs/trackers/a-session-log.md",
                "---\nentry_prefix: [F, W]\n---\n",
            ),
            ("docs/trackers/recon.md", "---\nentry_prefix: R\n---\n"),
        ]);
        let new = tmp.path().join("docs/trackers/b-session-log.md");
        refuse_taken_prefixes(&cat.conn, &new, &prefixes(&["F", "W"]))
            .expect("every session log declares F and W, cited qualified by stem");
        assert!(
            refuse_taken_prefixes(&cat.conn, &new, &prefixes(&["F", "W", "R"])).is_err(),
            "the exemption covers F and W only"
        );
    }

    /// An `external_prefix` declaration owns its prefix exactly as a ledger does: a ledger
    /// declaring `entry_prefix: TC` would make `TC` known to the resolver and turn every
    /// citation of the benchmark's ids dangling — the measured −1 finding, +6 damage.
    #[test]
    fn an_external_namespace_owns_its_prefix() {
        let (tmp, cat) = repo_with(&[(
            "docs/trackers/benchmark.md",
            "---\nexternal_prefix:\n  TC: scripts/tc-suites/legacy-natural.json\n---\n",
        )]);
        assert!(refuse_taken_prefixes(
            &cat.conn,
            &tmp.path().join("docs/trackers/new.md"),
            &prefixes(&["TC"]),
        )
        .is_err());
    }

    /// Status is ignored: an archived ledger's namespace is still bound by every citation of
    /// its entries, so reusing it captures them. Pinned against an "active rows only"
    /// optimisation that would read as harmless.
    #[test]
    fn an_archived_ledger_still_owns_its_prefix() {
        let (tmp, cat) = repo_with(&[(
            "docs/trackers/archive/old.md",
            "---\nkind: tracker\nstatus: archived\nentry_prefix: U\n---\n",
        )]);
        cat.conn
            .execute("UPDATE artifact SET status = 'archived'", [])
            .unwrap();
        assert!(refuse_taken_prefixes(
            &cat.conn,
            &tmp.path().join("docs/trackers/new.md"),
            &prefixes(&["U"]),
        )
        .is_err());
    }

    /// Ownership is per REPOSITORY: bare citations resolve inside one repo, and a cross-repo
    /// citation is qualified (`<repo>:<TOKEN>`). Refusing across repos would stop a sibling
    /// project from ever using `R` because this one does. Load-bearing: the two temp repos
    /// are SIBLINGS, so neither path is a prefix of the other.
    #[test]
    fn a_ledger_in_another_repository_does_not_own_the_prefix_here() {
        let (other, cat) = repo_with(&[("docs/trackers/recon.md", "---\nentry_prefix: R\n---\n")]);
        let here = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(here.path().join(".git")).unwrap();
        let _keep = other;
        refuse_taken_prefixes(
            &cat.conn,
            &here.path().join("docs/trackers/new.md"),
            &prefixes(&["R"]),
        )
        .expect("a prefix owned in a sibling repository is free here");
    }

    #[test]
    fn upsert_replaces_on_conflict() {
        let cat = Catalog::open_in_memory().unwrap();
        art_upsert(&cat, &sample_art("art1")).unwrap();
        upsert(&cat, &aug("art1")).unwrap();
        let mut updated = aug("art1");
        updated.prompt = "New prompt".to_string();
        upsert(&cat, &updated).unwrap();
        let row = get(&cat, "art1").unwrap().unwrap();
        assert_eq!(row.prompt, "New prompt");
    }

    /// `upsert` writes the nine columns of `AugmentationRow` and names no other: a row it inserts
    /// carries the defaults of the table's other columns (the test reads the three bookkeeping
    /// ones), and a conflict leaves whatever those columns hold.
    // pins the shape of the SQL; the row has no field to write them from.
    #[test]
    fn upsert_names_the_nine_row_columns_and_no_bookkeeping_column() {
        let cat = Catalog::open_in_memory().unwrap();
        art_upsert(&cat, &sample_art("art1")).unwrap();
        let bookkeeping = || -> (Option<String>, i64, Option<String>) {
            cat.conn
                .query_row(
                    "SELECT last_refreshed_at, refresh_count, refreshed_at_commit \
                     FROM artifact_augmentation WHERE artifact_id = 'art1'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .unwrap()
        };

        upsert(&cat, &aug("art1")).unwrap();
        assert_eq!(bookkeeping(), (None, 0, None));

        cat.conn
            .execute(
                "UPDATE artifact_augmentation SET last_refreshed_at = '2026-01-02T00:00:00.000Z', \
                 refresh_count = 4, refreshed_at_commit = 'c1' WHERE artifact_id = 'art1'",
                [],
            )
            .unwrap();
        let mut updated = aug("art1");
        updated.prompt = "New prompt".to_string();
        upsert(&cat, &updated).unwrap();

        assert_eq!(get(&cat, "art1").unwrap().unwrap().prompt, "New prompt");
        assert_eq!(
            bookkeeping(),
            (
                Some("2026-01-02T00:00:00.000Z".to_string()),
                4,
                Some("c1".to_string())
            )
        );
    }

    #[test]
    fn cascade_delete_removes_augmentation() {
        let cat = Catalog::open_in_memory().unwrap();
        art_upsert(&cat, &sample_art("art1")).unwrap();
        upsert(&cat, &aug("art1")).unwrap();
        crate::librarian::catalog::artifact::delete(&cat, "art1").unwrap();
        assert!(get(&cat, "art1").unwrap().is_none());
    }

    #[test]
    fn list_all_ids_returns_augmented() {
        let cat = Catalog::open_in_memory().unwrap();
        art_upsert(&cat, &sample_art("art1")).unwrap();
        art_upsert(&cat, &sample_art("art2")).unwrap();
        upsert(&cat, &aug("art1")).unwrap();
        let ids = list_all_ids(&cat).unwrap();
        assert_eq!(ids, vec!["art1"]);
    }

    #[test]
    fn get_batch_returns_map() {
        let cat = Catalog::open_in_memory().unwrap();
        art_upsert(&cat, &sample_art("art1")).unwrap();
        art_upsert(&cat, &sample_art("art2")).unwrap();
        upsert(&cat, &aug("art1")).unwrap();
        let map = get_batch(&cat, &["art1".to_string(), "art2".to_string()]).unwrap();
        assert!(map.contains_key("art1"));
        assert!(!map.contains_key("art2"));
    }

    #[test]
    fn append_mode_and_history_cap_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let cat = Catalog::open(dir.path().join("cat.db").as_path()).unwrap();
        let art = sample_art("a1");
        crate::librarian::catalog::artifact::upsert(&cat, &art).unwrap();
        let mut row = aug("a1");
        row.append_mode = true;
        row.history_cap = Some(5);
        upsert(&cat, &row).unwrap();
        let got = get(&cat, "a1").unwrap().unwrap();
        assert!(got.append_mode);
        assert_eq!(got.history_cap, Some(5));
    }

    #[test]
    fn append_mode_defaults_to_false() {
        let dir = tempfile::tempdir().unwrap();
        let cat = Catalog::open(dir.path().join("cat.db").as_path()).unwrap();
        let art = sample_art("a2");
        crate::librarian::catalog::artifact::upsert(&cat, &art).unwrap();
        upsert(&cat, &aug("a2")).unwrap();
        let got = get(&cat, "a2").unwrap().unwrap();
        assert!(!got.append_mode);
        assert_eq!(got.history_cap, None);
    }
    #[test]
    fn entry_collection_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let cat = Catalog::open(dir.path().join("cat.db").as_path()).unwrap();
        crate::librarian::catalog::artifact::upsert(&cat, &sample_art("ec-art")).unwrap();
        upsert(
            &cat,
            &AugmentationRow {
                artifact_id: "ec-art".into(),
                prompt: "p".into(),
                params: "{}".into(),
                created_at: "2026-05-28T00:00:00.000Z".into(),
                updated_at: "2026-05-28T00:00:00.000Z".into(),
                params_schema: None,
                append_mode: false,
                history_cap: None,
                entry_collection: Some("failures".into()),
            },
        )
        .unwrap();
        let got = get(&cat, "ec-art").unwrap().unwrap();
        assert_eq!(got.entry_collection.as_deref(), Some("failures"));
    }

    /// A ledger declares its namespace in FRONTMATTER — committed, so the
    /// declaration survives a fresh clone — and needs no augmentation and no
    /// entry_collection at all. Nine of the ten numeric prefixes in
    /// `docs/TAXONOMY.md` are this shape.
    #[test]
    fn allocate_entry_id_reads_the_body_max_from_a_frontmatter_declared_ledger() {
        let dir = tempfile::tempdir().unwrap();
        let md = dir.path().join("ledger.md");
        std::fs::write(
            &md,
            "---\nkind: tracker\nentry_prefix: R\n---\n\n\
                 # Ledger\n\n| ID | Pattern |\n|----|---------|\n| R-9 | a row-only entry |\n\n\
                 ## R-5 — a body entry\n\nprose mentioning R-400, which must not count\n",
        )
        .unwrap();

        let mut cat = Catalog::open_in_memory().unwrap();
        let mut art = sample_art("art1");
        art.abs_path = md.clone();
        art_upsert(&cat, &art).unwrap();

        let out = allocate_entry_id(&mut cat, "art1", "R", None).unwrap();
        assert_eq!(out.id, "R-10", "max across BOTH body formats, plus one");
        assert_eq!(out.body_max, Some(9));
        assert_eq!(out.reserved_max, None);
    }

    /// The reason the allocation is *recorded* rather than merely returned.
    /// Between these two calls the body does not change, so a bare "next free
    /// index" lookup would hand out the same id twice — which is the measured
    /// R-97 collision (R-98) reproduced in miniature.
    #[test]
    fn allocate_entry_id_does_not_reissue_when_the_body_has_not_caught_up() {
        let dir = tempfile::tempdir().unwrap();
        let md = dir.path().join("ledger.md");
        std::fs::write(
            &md,
            "---\nkind: tracker\nentry_prefix: R\n---\n\n## R-41 — an entry\n",
        )
        .unwrap();

        let mut cat = Catalog::open_in_memory().unwrap();
        let mut art = sample_art("art1");
        art.abs_path = md.clone();
        art_upsert(&cat, &art).unwrap();

        let first = allocate_entry_id(&mut cat, "art1", "R", None).unwrap();
        let second = allocate_entry_id(&mut cat, "art1", "R", None).unwrap();

        assert_eq!(first.id, "R-42");
        assert_eq!(second.id, "R-43", "the reservation must survive the read");
        assert_eq!(second.reserved_max, Some(42));
    }

    /// The regression guard for
    /// `docs/issues/archive/2026-08-17-ledger-id-reissue-silently-repoints-citations.md`.
    ///
    /// The counterpart to the test above. There the body lags the reservation and the
    /// reservation saves us. Here BOTH lag the ledger's real history — the case the
    /// old two-input derivation could not survive:
    ///
    /// * compaction moves entries OUT of the live body into an archive companion (the
    ///   definer still resolves from there), so `body_max` is not
    ///   monotonic;
    /// * the reservation is machine-local, so a fresh clone or a second machine has none
    ///   (the test deletes it below). `graft_rows` folds a source's reservations onto the
    ///   destination, keeping the higher mark
    ///   (`graft_folds_entry_reservations_taking_the_higher_mark`), so a graft does not
    ///   reset the counter.
    ///
    /// With both understating, the `.max(1)` floor handed back `HY-1`, which the
    /// archived companion still defines. Worse than a plain collision: the resolver
    /// binds a token to its sole ACTIVE definer, so every historical citation of
    /// `HY-1` silently re-pointed while `dangling` and `ambiguous` both stayed flat.
    #[test]
    fn allocate_entry_id_never_reissues_an_id_the_archive_still_defines() {
        let dir = tempfile::tempdir().unwrap();
        let live = dir.path().join("ledger.md");
        let archive = dir.path().join("ledger-archived-entries.md");
        let entries: String = (1..=10)
            .map(|n| format!("## HY-{n} — entry {n}\n\n"))
            .collect();

        std::fs::write(
            &live,
            format!("---\nkind: tracker\nentry_prefix: HY\n---\n\n# Ledger\n\n{entries}"),
        )
        .unwrap();

        let mut cat = Catalog::open_in_memory().unwrap();
        let mut art = sample_art("live");
        art.abs_path = live.clone();
        art_upsert(&cat, &art).unwrap();

        let first = allocate_entry_id(&mut cat, "live", "HY", None).unwrap();
        assert_eq!(first.id, "HY-11", "precondition: history runs to HY-10");
        assert_eq!(first.frontmatter_max, None, "no mark existed yet");

        // The load-bearing new behaviour: the mark is COMMITTED state now, in the file.
        let after = std::fs::read_to_string(&live).unwrap();
        assert!(
            after.contains("entry_high_water_HY: 11"),
            "the allocation must record its mark in frontmatter, got:\n{after}"
        );

        // Compaction. Entries keep their headings in the companion — reducing them to
        // bare rows would destroy their definitions, which is a different defect. The
        // archive artifact is seeded so the fixture states WHY a low id would be wrong.
        std::fs::write(
            &archive,
            format!(
                "---\nkind: tracker\nstatus: archived\nentry_prefix: HY\n---\n\n# Archived\n\n{entries}"
            ),
        )
        .unwrap();
        let mut arch = sample_art("archived");
        arch.abs_path = archive.clone();
        arch.status = "archived".to_string();
        art_upsert(&cat, &arch).unwrap();

        // Compact THROUGH `replace_body`, not by hand-writing the file. That is the
        // fixture decision the whole test turns on: real compaction is a body edit, and
        // a body edit preserves the frontmatter block byte for byte. Hand-writing the
        // compacted file would erase the mark and quietly test nothing.
        let compacted = crate::librarian::frontmatter::replace_body(
            &after,
            "\n# Ledger\n\nEntries archived.\n",
        )
        .expect("the ledger has a frontmatter block");
        std::fs::write(&live, &compacted).unwrap();

        // Counter loss — what a fresh clone or a second machine produces. Only the committed mark is left to carry the history.
        cat.conn
            .execute(
                "DELETE FROM entry_reservation WHERE artifact_id = 'live'",
                [],
            )
            .unwrap();

        let out = allocate_entry_id(&mut cat, "live", "HY", None).unwrap();
        assert_eq!(out.body_max, None, "the live body claims no id any more");
        assert_eq!(out.reserved_max, None, "the reservation is gone");
        assert_eq!(
            out.frontmatter_max,
            Some(11),
            "the committed mark is the only surviving input"
        );
        assert_eq!(
            out.id, "HY-12",
            "must not reissue an id the archived companion still defines"
        );
    }

    /// One ledger can host several namespaces — a session log carries both F-N
    /// frictions and W-N wins — so `entry_prefix` accepts a sequence, and the
    /// high-water marks must not bleed into each other. Reservations are keyed
    /// per (artifact, prefix) precisely for this.
    #[test]
    fn allocate_entry_id_keeps_prefixes_independent() {
        let dir = tempfile::tempdir().unwrap();
        let md = dir.path().join("session-log.md");
        std::fs::write(
            &md,
            "---\nkind: tracker\nentry_prefix:\n  - F\n  - W\n---\n\n# Session log\n",
        )
        .unwrap();

        let mut cat = Catalog::open_in_memory().unwrap();
        let mut art = sample_art("art1");
        art.abs_path = md.clone();
        art_upsert(&cat, &art).unwrap();

        assert_eq!(
            allocate_entry_id(&mut cat, "art1", "F", None).unwrap().id,
            "F-1"
        );
        assert_eq!(
            allocate_entry_id(&mut cat, "art1", "F", None).unwrap().id,
            "F-2"
        );
        assert_eq!(
            allocate_entry_id(&mut cat, "art1", "W", None).unwrap().id,
            "W-1",
            "a second prefix must start at 1, not inherit F's high-water mark"
        );
    }

    /// The template's own `## Index` / `## Wins Index` example rows used to be
    /// digit-shaped (`| F-1 | ... |`, `| W-1 | ... |`) — structurally
    /// indistinguishable from a real claimed entry to `body_claimed_indices`, so
    /// bootstrapping fresh from the template and allocating the first real F and
    /// W entry returned `F-2`/`W-2`, never `F-1`/`W-1`. Fixed by using a
    /// non-digit placeholder (`F-<n>`/`W-<n>`) that the allocator's `(\d+)`
    /// capture cannot match.
    /// docs/issues/archive/2026-08-21-session-log-template-example-row-burns-id.md
    #[test]
    fn fresh_session_log_template_bootstrap_allocates_f1_and_w1() {
        let template_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("docs/templates/session-log.md");
        let template_body = std::fs::read_to_string(&template_path)
            .unwrap_or_else(|e| panic!("read {}: {e}", template_path.display()));

        let dir = tempfile::tempdir().unwrap();
        let md = dir.path().join("session-log.md");
        // The template exactly as shipped, with nothing prepended: its own frontmatter must declare
        // F and W, or the first allocation below is refused on a fresh copy (bug 4d25c5b2). A
        // fixture that supplied the declaration itself would pass whatever the template said.
        std::fs::write(&md, &template_body).unwrap();

        let mut cat = Catalog::open_in_memory().unwrap();
        let mut art = sample_art("art1");
        art.abs_path = md.clone();
        art_upsert(&cat, &art).unwrap();

        assert_eq!(
            allocate_entry_id(&mut cat, "art1", "F", None).unwrap().id,
            "F-1",
            "a fresh copy of the template must not pre-burn F-1 via its own example row"
        );
        assert_eq!(
            allocate_entry_id(&mut cat, "art1", "W", None).unwrap().id,
            "W-1",
            "a fresh copy of the template must not pre-burn W-1 via its own example row"
        );
    }

    #[test]
    fn allocate_entry_id_requires_a_declared_ledger() {
        let dir = tempfile::tempdir().unwrap();
        let md = dir.path().join("not-a-ledger.md");
        // Note the fixture: the body DOES carry a `## R-4` heading. A ledger is
        // declared, never inferred from content — inferring would turn every design
        // doc that quotes an id into an allocatable namespace. Measured 2026-08-17:
        // 27 unaugmented trackers in this repo, only THREE of them ledgers.
        std::fs::write(
            &md,
            "---\nkind: tracker\ntitle: A design doc, not a ledger\n---\n\n## R-4 — looks like one\n",
        )
        .unwrap();

        let mut cat = Catalog::open_in_memory().unwrap();
        let mut art = sample_art("art1");
        art.abs_path = md.clone();
        art_upsert(&cat, &art).unwrap();

        let err = allocate_entry_id(&mut cat, "art1", "R", None).unwrap_err();
        let text = err.to_string();
        assert!(
            text.contains("does not declare an entry_prefix"),
            "expected a declare-the-ledger error, got: {text}"
        );
        // A hint that names an impossible call is worse than no hint. An earlier
        // draft of this error prescribed `doc(action="augment", merge=true, …)`, which
        // refuses with "call doc(action=\"augment\") first" exactly when no augmentation
        // exists — the state the error reported. Caught by running it, not by
        // re-reading it. Assert the hint names the remedy that works from THIS
        // state: the frontmatter declaration.
        assert!(
            text.contains("extra") && text.contains("entry_prefix"),
            "the hint must name the frontmatter declaration: {text}"
        );
        assert!(
            // Anchor on the CALL SHAPE, not the word: `!contains("augmentation")`
            // fails on the correct hint, which mentions augmentation only to say
            // none is needed. Fourth time in two days that a keyword check counted
            // a document's discussion of a token as a use of it.
            !text.contains("doc(action=\"augment\""),
            "the declaration is frontmatter, not an augmentation — a hint pointing at \
         the catalog would recreate the portability defect HY-10 names: {text}"
        );
    }

    /// The claim the whole prototype exists to test: two OS-level writers on
    /// one catalog file, against a ledger with no params collection at all,
    /// must not receive the same id. Mirrors the params-path test above.
    #[test]
    fn allocate_entry_id_serializes_across_independent_connections() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("cat.sqlite");
        let md = dir.path().join("ledger.md");
        std::fs::write(
            &md,
            "---\nkind: tracker\nentry_prefix: R\n---\n\n# Ledger\n\n## R-41 — an entry\n",
        )
        .unwrap();

        {
            let cat = Catalog::open(&db).unwrap();
            let mut art = sample_art("art1");
            art.abs_path = md.clone();
            art_upsert(&cat, &art).unwrap();
        }

        // Both connections are opened HERE, before the race: `Catalog::open` is setup and fails with
        // "applying schema: database is locked" when two opens collide on a slow host (see
        // `append_entry_serializes_across_independent_connections_to_same_file`). Only the
        // allocations race, released together by the barrier.
        let mut cat1 = Catalog::open(&db).unwrap();
        let mut cat2 = Catalog::open(&db).unwrap();
        // Write once on each connection before the race; see
        // `append_entry_serializes_across_independent_connections_to_same_file`.
        art_upsert(&cat1, &sample_art("warm")).unwrap();
        art_upsert(&cat2, &sample_art("warm2")).unwrap();
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let b1 = barrier.clone();
        let h1 = std::thread::spawn(move || {
            b1.wait();
            allocate_entry_id(&mut cat1, "art1", "R", None).unwrap().id
        });
        let h2 = std::thread::spawn(move || {
            barrier.wait();
            allocate_entry_id(&mut cat2, "art1", "R", None).unwrap().id
        });

        let mut ids = vec![h1.join().unwrap(), h2.join().unwrap()];
        ids.sort();
        assert_eq!(
            ids,
            vec!["R-42".to_string(), "R-43".to_string()],
            "concurrent allocations against a PROSE ledger must not collide"
        );
    }

    /// Direction (3) of
    /// `docs/issues/archive/2026-09-02-append-entry-two-call-protocol-manufactures-a-capture-window.md`:
    /// the section and its index row land in ONE file write, closing the interval in
    /// which the ledger holds an entry that no row names.
    ///
    /// Measured 2026-09-07: 21 of 49 guarded ledgers keep an entry-row table, so the
    /// cheaper "stop instructing the row" direction is a loss for 43% of them.
    ///
    /// LOAD-BEARING: the fixture's table carries `| F-1 | first |` AND a `## F-1`
    /// section, so both of the allocator's body inputs agree on the maximum. If only
    /// one carried it, this test would also be asserting which input wins, which is a
    /// different question with its own tests.
    #[test]
    fn the_section_and_its_index_row_land_in_one_write() {
        let dir = tempfile::tempdir().unwrap();
        let md = dir.path().join("ledger.md");
        std::fs::write(
            &md,
            "---\nkind: tracker\nentry_prefix: F\n---\n\n# Ledger\n\n## Index\n\n\
             | ID | Title |\n|----|-------|\n| F-1 | first |\n\n\
             ## F-1 — first\n\nbody\n\n## Template for new entries\n\nboilerplate\n",
        )
        .unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        let mut art = sample_art("art1");
        art.abs_path = md.clone();
        art_upsert(&cat, &art).unwrap();

        let section = PendingSection {
            title: "second".to_string(),
            body: "the prose".to_string(),
            anchor_heading: "## Template for new entries".to_string(),
            index_row: Some(PendingIndexRow {
                row: "| {id} | second |".to_string(),
                after_line: RowAnchor::Explicit("|----|-------|".to_string()),
            }),
        };
        let out = allocate_entry_id(&mut cat, "art1", "F", Some(&section)).unwrap();
        assert_eq!(out.id, "F-2");

        let text = std::fs::read_to_string(&md).unwrap();
        assert!(
            text.contains("## F-2 — second"),
            "the section must still be written: {text}"
        );
        assert!(
            text.contains("| F-2 | second |"),
            "the row must be written with `{{id}}` substituted: {text}"
        );
        // Discriminator: kills an implementation that inserts the template verbatim,
        // which would satisfy "a row was written" without the id ever resolving.
        assert!(
            !text.contains("{id}"),
            "the placeholder must not survive into the file: {text}"
        );
        // Placement is explicit, never inferred — same law as `anchor_heading`
        // (docs/boxes/knowledge/adr/2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and.md).
        let sep = text.find("|----|-------|").unwrap();
        let new_row = text.find("| F-2 | second |").unwrap();
        let old_row = text.find("| F-1 | first |").unwrap();
        assert!(
            sep < new_row && new_row < old_row,
            "the row must land immediately after its anchor line, above existing rows: {text}"
        );
    }

    /// A missing row anchor must refuse BEFORE anything is written — the same
    /// discipline `anchor_heading` already has. Otherwise a caller who mistypes the
    /// separator burns an id AND leaves a half-written ledger.
    ///
    /// The retry is the discriminator: an implementation that writes the section,
    /// fails on the row, and lets the transaction commit would issue F-3 on the
    /// second call. Asserting only "it errored" is monotone under exactly that bug.
    #[test]
    fn a_missing_index_row_anchor_writes_nothing_and_allocates_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let md = dir.path().join("ledger.md");
        let before = "---\nkind: tracker\nentry_prefix: F\n---\n\n# Ledger\n\n\
                      | ID | Title |\n|----|-------|\n| F-1 | first |\n\n\
                      ## F-1 — first\n\nbody\n\n## Template for new entries\n\nboilerplate\n";
        std::fs::write(&md, before).unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        let mut art = sample_art("art1");
        art.abs_path = md.clone();
        art_upsert(&cat, &art).unwrap();

        let bad = PendingSection {
            title: "never lands".to_string(),
            body: "x".to_string(),
            anchor_heading: "## Template for new entries".to_string(),
            index_row: Some(PendingIndexRow {
                row: "| {id} | never |".to_string(),
                after_line: RowAnchor::Explicit("| NO SUCH SEPARATOR |".to_string()),
            }),
        };
        let err = allocate_entry_id(&mut cat, "art1", "F", Some(&bad)).unwrap_err();
        let text = err.to_string();
        assert!(
            text.contains("index row"),
            "the refusal must name WHICH anchor failed — the section anchor was fine: {text}"
        );

        assert_eq!(
            std::fs::read_to_string(&md).unwrap(),
            before,
            "the file must be byte-identical: the section must not land without its row"
        );

        let good = PendingSection {
            index_row: None,
            ..bad.clone()
        };
        let out = allocate_entry_id(&mut cat, "art1", "F", Some(&good)).unwrap();
        assert_eq!(
            out.id, "F-2",
            "the refused call must not have burned an id — F-3 here means the \
             transaction committed through the error"
        );
    }

    /// The point of the whole path: the SERVER formats the heading, so an entry cannot
    /// be born undefined. `link_scan`'s `def_re` is
    /// `^\s*([A-Z]{1,3}-\d+)\s+[—–-]\s+`, and a heading missing its dash-and-title
    /// defines no token — the mechanism behind ~30 of 39 sampled dangling tokens in
    /// this repo. Reserve-and-let-the-agent-write leaves that failure available;
    /// this closes it. CAP-5 defect class 2.
    #[test]
    fn a_written_section_gets_a_def_re_conformant_heading_at_the_ledgers_own_level() {
        let dir = tempfile::tempdir().unwrap();
        let md = dir.path().join("ledger.md");
        // Existing entries are H3, so the new one must be H3 — not a hard-coded H2.
        // U-40 in docs/trackers/codescout-usage-frictions.md is what happens otherwise.
        std::fs::write(
            &md,
            "---\nkind: tracker\nentry_prefix: U\n---\n\n# Ledger\n\n### U-38 — first\n\nbody\n\n## Template for new entries\n\nboilerplate\n",
        )
        .unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        let mut art = sample_art("art1");
        art.abs_path = md.clone();
        art_upsert(&cat, &art).unwrap();

        let section = PendingSection {
            title: "server wrote this".to_string(),
            body: "the prose".to_string(),
            anchor_heading: "## Template for new entries".to_string(),
            index_row: None,
        };
        let out = allocate_entry_id(&mut cat, "art1", "U", Some(&section)).unwrap();

        assert_eq!(out.id, "U-39");
        assert!(out.section_written, "the section must be reported written");
        assert_eq!(
            out.heading_level,
            Some(3),
            "heading_level stays an OBSERVATION of the ledger, not the level we chose"
        );

        let text = std::fs::read_to_string(&md).unwrap();
        assert!(
            text.contains("### U-39 — server wrote this"),
            "heading must be `<level> <ID> — <title>` at the ledger's own level: {text}"
        );
        assert!(
            text.contains("the prose"),
            "the section body must be written: {text}"
        );
        // The anchor still follows it — inserted BEFORE, not appended at the end.
        let entry_at = text.find("### U-39").unwrap();
        let anchor_at = text.find("## Template for new entries").unwrap();
        assert!(
            entry_at < anchor_at,
            "the entry must be inserted before the anchor, not after it: {text}"
        );
        assert!(
            text.contains("the prose\n\n## Template for new entries"),
            "a blank line must separate the section from the anchor heading that \
             follows, or the heading is glued to the last prose line: {text}"
        );
        // And the mark advanced in the SAME write.
        assert!(
            text.contains("entry_high_water_U: 39"),
            "the committed mark must advance in the same file write: {text}"
        );
    }

    /// Sets up a ledger artifact with an empty `failures` collection and its file on
    /// disk, returning the file's path and its exact pre-call bytes.
    fn ledger_fixture(dir: &std::path::Path, cat: &mut Catalog) -> (std::path::PathBuf, String) {
        ledger_fixture_named(dir, cat, "ledger.md")
    }

    /// [`ledger_fixture`] with the ledger's file named `name`.
    fn ledger_fixture_named(
        dir: &std::path::Path,
        cat: &mut Catalog,
        name: &str,
    ) -> (std::path::PathBuf, String) {
        let md = dir.join(name);
        let before = "---\nkind: tracker\nentry_prefix: F\n---\n\n# Ledger\n\n\
                      ## Template for new entries\n\nboilerplate\n"
            .to_string();
        std::fs::write(&md, &before).unwrap();
        let mut art = sample_art("art1");
        art.abs_path = md.clone();
        art_upsert(cat, &art).unwrap();
        let mut a = aug("art1");
        a.entry_collection = Some("failures".to_string());
        a.params = r#"{"failures":[]}"#.to_string();
        upsert(cat, &a).unwrap();
        (md, before)
    }

    fn pending(title: &str) -> PendingSection {
        PendingSection {
            title: title.to_string(),
            body: "prose".to_string(),
            anchor_heading: "## Template for new entries".to_string(),
            index_row: None,
        }
    }

    // ---- a retry finds the section it already wrote ------------------------------------------
    //
    // The oracle for every test below is the FILE and the catalog's own tables, read back; the
    // response's `id` alone would be satisfied by the defect (a second section under a new id).

    /// A ledger whose file already holds `## F-1 — first` with the body `prose` (as a failed
    /// call left it), and whose catalog records nothing: params empty, no reservation. `mark`
    /// is the committed `entry_high_water_F`, when the file has one.
    fn orphan_fixture(
        dir: &std::path::Path,
        cat: &mut Catalog,
        mark: Option<u64>,
    ) -> std::path::PathBuf {
        let (md, _) = ledger_fixture(dir, cat);
        let mark_line = mark
            .map(|m| format!("entry_high_water_F: {m}\n"))
            .unwrap_or_default();
        std::fs::write(
            &md,
            format!(
                "---\nkind: tracker\nentry_prefix: F\n{mark_line}---\n\n# Ledger\n\n\
                 ## F-1 — first\n\n**Valid:** dated 2026-01-01\n\nprose\n\n\
                 ## Template for new entries\n\nboilerplate\n"
            ),
        )
        .unwrap();
        md
    }

    fn reserved_max(cat: &Catalog, artifact_id: &str, prefix: &str) -> Option<i64> {
        cat.conn
            .query_row(
                "SELECT max_allocated FROM entry_reservation WHERE artifact_id = ?1 AND prefix = ?2",
                rusqlite::params![artifact_id, prefix],
                |r| r.get(0),
            )
            .optional()
            .unwrap()
    }

    // mutation: skip the adoption lookup on the params path → F-2, two sections.
    // mutation: drop `&& !adopted` from the `warning` filter → the `warning.is_none()` assertion
    // red.

    // mutation: drop the `else` that records the row in the no-write adoption → the row keeps
    // the older hash and `assert_row_describes_file` is red.

    // ---- the params path writes the entry into the markdown ----------------------------------
    //
    // Oracles: the parse oracle (`parse_document` on the bytes read back from disk) for what the
    // file defines, and the FILE itself for the mark; the response's `id` alone would be
    // satisfied by a params-only row.

    // mutation: leave `write_mark: false` in the params path's `write_entry_into_ledger` call →
    // the `entry_high_water_F: 1` assertion is red.

    // mutation: drop `.max(committed_mark.map_or(0, |m| m + 1))` from `next` → F-1.

    // mutation: pass `write_mark: false` → the call is Ok and the section is written.
    // mutation: restore the old hint wording in `write_entry_into_ledger` ("... the same block
    // already carries the `entry_prefix` declaration that made this a ledger") → the hint
    // assertion is red.

    // mutation: change the write guard to `if !adopted` → the file keeps no mark.

    // mutation: pass `None` instead of `written_section.as_ref()` to `commit_after_file_write` →
    // the file keeps the mark the rolled-back call wrote and the equality assertion is red.

    /// A temp repository (a `.git` directory makes it one for `lookup_git_root`) holding the
    /// params ledger `docs/<ledger>` (artifact `art1`), the document `docs/other.md`
    /// (`0123456789abcdef`), and `docs/target.md` (`fedcba9876543210`, slug `target-slug`, entry
    /// `F-3` in its params). Returns the ledger's path.
    fn cite_repo(dir: &std::path::Path, cat: &mut Catalog, ledger: &str) -> std::path::PathBuf {
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        let docs = dir.join("docs");
        std::fs::create_dir_all(&docs).unwrap();
        let (md, _) = ledger_fixture_named(&docs, cat, ledger);
        plain_doc(cat, "0123456789abcdef", &docs.join("other.md"), None);
        plain_doc(
            cat,
            "fedcba9876543210",
            &docs.join("target.md"),
            Some("target-slug"),
        );
        let mut a = aug("fedcba9876543210");
        a.entry_collection = Some("failures".to_string());
        a.params = r#"{"failures":[{"id":"F-3"}]}"#.to_string();
        upsert(cat, &a).unwrap();
        md
    }

    /// A one-line markdown file at `path` and its catalog row; `slug` is set when given.
    fn plain_doc(cat: &Catalog, id: &str, path: &std::path::Path, slug: Option<&str>) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "# Doc\n").unwrap();
        art_upsert(
            cat,
            &TestArtifactRowBuilder::new(id).with_abs_path(path).build(),
        )
        .unwrap();
        if let Some(slug) = slug {
            cat.conn
                .execute(
                    "UPDATE artifact SET slug = ?1 WHERE id = ?2",
                    rusqlite::params![slug, id],
                )
                .unwrap();
        }
    }

    /// The `origin='write'` `entry_cite` rows of entry `local`.
    fn write_rows(cat: &Catalog, local: &str) -> i64 {
        cat.conn
            .query_row(
                "SELECT COUNT(*) FROM entry_cite WHERE src_local = ?1 AND origin = 'write'",
                [local],
                |r| r.get(0),
            )
            .unwrap()
    }

    fn cited(raw: &[&str]) -> Vec<String> {
        raw.iter().map(|s| s.to_string()).collect()
    }

    // mutation: skip the `entry_cite` insert when the section is adopted → the query finds no row.

    // mutation: compare the adoption against the caller's un-rendered body (`s.body` instead of
    // the rendered section's) → the orphan is adopted as F-1 and the assertion is red.

    // mutation: skip `with_cites` (`rendered = section.cloned()`) → no citation parses.
    // mutation: `with_cites` puts a `# Other` heading before the body → the section-bounds
    // assertion is red (the text assertion still passes).

    // mutation: swallow `grammar_form_of`'s error in `resolve_cites` (`.unwrap_or_default()`) → the
    // call is Ok and `unwrap_err` panics. The file and params halves hold by construction: every
    // refusal precedes the write.

    // mutation: same as above (swallow `grammar_form_of`'s error) → the call is Ok.

    // mutation: same as above (`if true` in `grammar_form_of`) → `[[notes]]`, the assertion is red.

    // mutation: in `grammar_form_of`, take the same-repository branch always (`if true`) → the
    // cite is written unqualified and the call is Ok (and the named case loses its prefix).

    // mutation: in `resolve_cites`, take the text path only when the ledger has a git root (a
    // `match` guard) → the call is Ok with no forms.

    // mutation: wrap the `cites_line` text in an HTML comment → no edges.

    // mutation: never set `key_note` → `expect` panics.

    /// The prose path writes the same kind of section and must carry the same note.
    #[test]
    fn a_prose_ledger_whose_own_name_is_not_a_key_still_takes_the_entry_and_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        let md = cite_repo(dir.path(), &mut cat, "Ledger_One.md");

        let out = allocate_entry_id(&mut cat, "art1", "F", Some(&pending("first"))).unwrap();

        let text = std::fs::read_to_string(&md).unwrap();
        assert!(text.contains("## F-1 — first"), "{text}");
        let note = out.key_note.expect("the ledger's name is not a key");
        assert!(
            note.contains("Ledger_One.md") && note.contains("F-1"),
            "{note}"
        );
        assert!(
            !note.contains(&dir.path().display().to_string()),
            "a file name, not a path: {note}"
        );

        // A reserve-only call writes no section, so it has no entry to warn about.
        let reserve = allocate_entry_id(&mut cat, "art1", "F", None).unwrap();
        assert_eq!(reserve.key_note, None, "{reserve:?}");
    }
    // mutation: never set `key_note` in `allocate_entry_id_with_cites` → `expect` panics.

    // ---- the prose path writes `cites` too ----------------------------------------------------
    //
    // The ledger is the `cite_repo` fixture (a real `.git`; its params row is never read by the
    // prose path), driven through `allocate_entry_id_with_cites`. Oracles: the parse oracle on the
    // bytes read back, the commit oracle for resolved edges, and the file and the catalog's own
    // tables for what a refusal must leave untouched.

    /// Oracle: parse.
    #[test]
    fn prose_cites_are_grammar_text_and_write_rows() {
        use crate::librarian::identity::grammar::Reference;
        use crate::librarian::identity::key::Key;
        let dir = tempfile::tempdir().unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        let md = cite_repo(dir.path(), &mut cat, "ledger.md");

        let out = allocate_entry_id_with_cites(
            &mut cat,
            "art1",
            "F",
            Some(&pending("first")),
            &cited(&["docs/other.md", "target-slug:F-3", "docs/other.md"]),
        )
        .unwrap();

        assert_eq!(out.id, "F-1");
        assert_eq!(out.cites, vec!["[[other]]", "[[target:F-3]]"]);
        let text = std::fs::read_to_string(&md).unwrap();
        assert!(
            text.contains("prose\n\n**Cites:** [[other]], [[target:F-3]]\n"),
            "one line at the end of the section, input order, the repeat dropped: {text}"
        );
        let parsed = crate::librarian::derived::build::parse_document(
            "docs/ledger.md",
            &text,
            &crate::librarian::classify::default_rules().unwrap(),
        );
        assert!(
            parsed.citations.iter().any(|c| c.reference
                == Reference::File {
                    repo: None,
                    key: Key::parse("other").unwrap()
                }),
            "{text}"
        );
        assert!(
            parsed.citations.iter().any(|c| c.reference
                == Reference::Entry {
                    repo: None,
                    key: Key::parse("target").unwrap(),
                    token: "F-3".into()
                }),
            "{text}"
        );
        let entry = parsed
            .entries
            .iter()
            .find(|e| e.token == out.id)
            .expect("the entry's section is defined");
        assert_eq!(parsed.citations.len(), 2, "{text}");
        for c in &parsed.citations {
            assert!(
                (entry.heading_line..=entry.end_line).contains(&c.line),
                "the cites line lies inside {}'s section, not after it: {text}",
                out.id
            );
        }
        assert_eq!(
            write_rows(&cat, &out.id),
            2,
            "the prose path writes the same origin='write' rows as the params path"
        );
        assert_eq!(reserved_max(&cat, "art1", "F"), Some(1));
        assert!(text.contains("entry_high_water_F: 1"), "{text}");
    }
    // mutation: skip `with_cites` on the prose path (`rendered = section.cloned()`) → the text
    // assertion is red (`out.cites` still lists the forms).
    // mutation: skip the `entry_cite` insert on the prose path → `write_rows` is 0.

    /// Oracle: the file's bytes and the catalog's reservation table.
    #[test]
    fn prose_cites_without_a_section_are_refused_and_reserve_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        let md = cite_repo(dir.path(), &mut cat, "ledger.md");
        let before = std::fs::read_to_string(&md).unwrap();

        let err =
            allocate_entry_id_with_cites(&mut cat, "art1", "F", None, &cited(&["docs/other.md"]))
                .unwrap_err();

        let msg = format!("{err:#}");
        assert!(
            msg.contains("`title`") && msg.contains("`body`") && msg.contains("`anchor_heading`"),
            "the refusal names the fields that give the cites a place to land: {msg}"
        );
        assert!(
            !msg.contains(&dir.path().display().to_string()) && !msg.contains("0123456789abcdef"),
            "no path and no id: {msg}"
        );
        assert_eq!(reserved_max(&cat, "art1", "F"), None, "nothing reserved");
        assert_eq!(std::fs::read_to_string(&md).unwrap(), before);
        assert_eq!(write_rows(&cat, "F-1"), 0);
    }
    // mutation: drop the no-section refusal → Ok with an id and no text (`unwrap_err` panics).

    /// A cite the grammar cannot name refuses the whole call, the good cite before it included.
    /// Oracle: the file's bytes, the reservation table and the `entry_cite` rows.
    #[test]
    fn a_prose_cite_of_a_non_canonical_name_aborts_and_reserves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        let md = cite_repo(dir.path(), &mut cat, "ledger.md");
        plain_doc(
            &cat,
            "5555555555555555",
            &dir.path().join("docs/Bad_Name.md"),
            None,
        );
        let before = std::fs::read_to_string(&md).unwrap();

        let err = allocate_entry_id_with_cites(
            &mut cat,
            "art1",
            "F",
            Some(&pending("first")),
            &cited(&["docs/other.md", "docs/Bad_Name.md"]),
        )
        .unwrap_err();

        let msg = format!("{err:#}");
        assert!(msg.contains("Bad_Name.md"), "{msg}");
        assert!(
            !msg.contains(&dir.path().display().to_string()) && !msg.contains("5555555555555555"),
            "no path and no id: {msg}"
        );
        assert_eq!(reserved_max(&cat, "art1", "F"), None, "nothing reserved");
        assert_eq!(std::fs::read_to_string(&md).unwrap(), before);
        assert_eq!(write_rows(&cat, "F-1"), 0, "no row of the good cite either");
    }
    // mutation: swallow `grammar_form_of`'s error in `resolve_cites` (`.unwrap_or_default()`) → the
    // call is Ok and `unwrap_err` panics. The brief's mutation (stage the reservation before the
    // cites resolve and commit it on error) is unreachable through this function: an `Err` return
    // drops the transaction, which rolls the reservation back.

    /// Oracle: commit. The text the prose call wrote resolves, in the derived index built from a
    /// commit, to the entry it defines and to the file and the entry it cites.
    #[test]
    fn a_dual_written_prose_entry_resolves_in_the_derived_index_after_a_commit() {
        use crate::librarian::derived::testkit::{build_files, edges_from, entry_tokens};
        let dir = tempfile::tempdir().unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        let md = cite_repo(dir.path(), &mut cat, "ledger.md");
        let out = allocate_entry_id_with_cites(
            &mut cat,
            "art1",
            "F",
            Some(&pending("first")),
            &cited(&["docs/other.md", "target-slug:F-3"]),
        )
        .unwrap();
        let ledger_text = std::fs::read_to_string(&md).unwrap();

        let b = build_files(&[
            ("docs/ledger.md", &ledger_text),
            ("docs/target.md", "## F-3 — t\n"),
            ("docs/other.md", "# O\n"),
        ]);

        assert_eq!(
            entry_tokens(&b.conn, "docs/ledger.md"),
            vec![out.id.clone()]
        );
        let edges = edges_from(&b.conn, "docs/ledger.md");
        assert!(
            edges.contains(&(
                "entry".into(),
                None,
                Some("target".into()),
                Some("F-3".into())
            )),
            "{edges:?}"
        );
        assert!(
            edges.contains(&("file".into(), None, Some("other".into()), None)),
            "{edges:?}"
        );
    }
    // mutation: wrap the `cites_line` text in an HTML comment → no edges.

    /// A cite into another repository is `[[repo/key]]` on the prose path too: it shares
    /// `resolve_cites` with the params path. Oracle: the file's bytes and the `entry_cite` rows.
    #[test]
    fn a_prose_cite_into_a_named_other_repository_is_qualified_by_its_name() {
        let dir = tempfile::tempdir().unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        let md = cite_repo(dir.path(), &mut cat, "ledger.md");
        let other = dir.path().join("elsewhere");
        std::fs::create_dir_all(other.join(".git")).unwrap();
        std::fs::create_dir_all(other.join(".codescout")).unwrap();
        std::fs::write(
            other.join(".codescout/repo.toml"),
            "name = \"other-repo\"\n",
        )
        .unwrap();
        plain_doc(&cat, "4444444444444444", &other.join("docs/notes.md"), None);

        let out = allocate_entry_id_with_cites(
            &mut cat,
            "art1",
            "F",
            Some(&pending("first")),
            &cited(&["4444444444444444"]),
        )
        .unwrap();

        assert_eq!(out.cites, vec!["[[other-repo/notes]]"]);
        let text = std::fs::read_to_string(&md).unwrap();
        assert!(text.contains("**Cites:** [[other-repo/notes]]"), "{text}");
        assert_eq!(write_rows(&cat, &out.id), 1);
    }
    // mutation: in `grammar_form_of`, take the same-repository branch always (`if true`) →
    // `[[notes]]`, the assertion is red.

    /// The prose adoption key includes the `**Cites:**` line, as the params key does: a retry with
    /// the same title, body and cites adopts the orphan and records its cite rows. Oracle: the
    /// file's bytes (unchanged: the mark already covers the id) and the catalog's tables.
    #[test]
    fn a_prose_retry_with_the_same_title_body_and_cites_adopts_and_records_the_rows() {
        let dir = tempfile::tempdir().unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        let md = cite_repo(dir.path(), &mut cat, "ledger.md");
        std::fs::write(
            &md,
            "---\nkind: tracker\nentry_prefix: F\nentry_high_water_F: 1\n---\n\n# Ledger\n\n\
             ## F-1 — first\n\n**Valid:** dated 2026-01-01\n\nprose\n\n\
             **Cites:** [[other]]\n\n\
             ## Template for new entries\n\nboilerplate\n",
        )
        .unwrap();
        let before = std::fs::read_to_string(&md).unwrap();

        let out = allocate_entry_id_with_cites(
            &mut cat,
            "art1",
            "F",
            Some(&pending("first")),
            &cited(&["0123456789abcdef"]),
        )
        .unwrap();

        assert_eq!((out.id.as_str(), out.adopted), ("F-1", true));
        assert_eq!(out.cites, vec!["[[other]]"]);
        assert_eq!(std::fs::read_to_string(&md).unwrap(), before);
        assert_eq!(reserved_max(&cat, "art1", "F"), Some(1));
        assert_eq!(write_rows(&cat, "F-1"), 1, "the adopted entry's cite row");
    }
    // mutation: skip the `entry_cite` insert when the section is adopted → `write_rows` is 0.

    /// Different cites are a different entry on the prose path, in both directions: an orphan with
    /// no cites line is not adopted by a call that cites, and an orphan that has one is not adopted
    /// by a call that does not. Oracle: the file's bytes.
    #[test]
    fn a_prose_orphan_is_adopted_only_by_a_call_with_the_same_cites() {
        // Orphan without the line, call with cites.
        let dir = tempfile::tempdir().unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        let md = cite_repo(dir.path(), &mut cat, "ledger.md");
        std::fs::write(
            &md,
            "---\nkind: tracker\nentry_prefix: F\n---\n\n# Ledger\n\n\
             ## F-1 — first\n\n**Valid:** dated 2026-01-01\n\nprose\n\n\
             ## Template for new entries\n\nboilerplate\n",
        )
        .unwrap();
        let out = allocate_entry_id_with_cites(
            &mut cat,
            "art1",
            "F",
            Some(&pending("first")),
            &cited(&["0123456789abcdef"]),
        )
        .unwrap();
        assert_eq!((out.id.as_str(), out.adopted), ("F-2", false));
        let text = std::fs::read_to_string(&md).unwrap();
        assert!(
            text.contains("## F-2 — first") && text.contains("**Cites:** [[other]]"),
            "{text}"
        );

        // Orphan with the line, call without cites.
        let dir = tempfile::tempdir().unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        let md = cite_repo(dir.path(), &mut cat, "ledger.md");
        std::fs::write(
            &md,
            "---\nkind: tracker\nentry_prefix: F\n---\n\n# Ledger\n\n\
             ## F-1 — first\n\n**Valid:** dated 2026-01-01\n\nprose\n\n\
             **Cites:** [[other]]\n\n\
             ## Template for new entries\n\nboilerplate\n",
        )
        .unwrap();
        let out = allocate_entry_id(&mut cat, "art1", "F", Some(&pending("first"))).unwrap();
        assert_eq!((out.id.as_str(), out.adopted), ("F-2", false));
    }
    // mutation: compare the prose adoption against the caller's un-rendered body (`s.body` instead
    // of the rendered section's) → the first half adopts F-1 and is red.

    /// A prose call that cites and whose COMMIT fails leaves the file and the catalog as they were:
    /// the section, its cites line and the mark are restored, and no `entry_cite` row survives the
    /// rollback. Oracle: the file's bytes and the catalog's tables.
    #[test]
    fn a_prose_commit_failure_after_a_cited_write_restores_the_file_and_keeps_no_row() {
        let dir = tempfile::tempdir().unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        let md = cite_repo(dir.path(), &mut cat, "ledger.md");
        let before = std::fs::read_to_string(&md).unwrap();
        cat.conn
            .execute_batch(
                "CREATE TABLE commit_tripwire(
                     missing TEXT REFERENCES artifact(id) DEFERRABLE INITIALLY DEFERRED
                 );
                 CREATE TRIGGER commit_tripwire_trg AFTER INSERT ON entry_reservation
                 BEGIN
                     INSERT INTO commit_tripwire(missing) VALUES ('no-such-artifact');
                 END;",
            )
            .unwrap();

        let err = allocate_entry_id_with_cites(
            &mut cat,
            "art1",
            "F",
            Some(&pending("first")),
            &cited(&["docs/other.md"]),
        )
        .unwrap_err();

        let hint = err
            .downcast_ref::<LibrarianRecoverableError>()
            .expect("a recoverable error, so it routes isError:false")
            .hint
            .clone()
            .unwrap_or_default();
        assert!(hint.contains("safe to retry as-is"), "{hint}");
        assert_eq!(std::fs::read_to_string(&md).unwrap(), before);
        assert_eq!(write_rows(&cat, "F-1"), 0, "the rollback took the row");
        assert_eq!(reserved_max(&cat, "art1", "F"), None);
    }
    // mutation: pass `None` instead of `written.as_ref()` to `commit_after_file_write` on the prose
    // path → the file keeps the section and the cites line and the equality assertion is red.

    #[test]
    fn a_prose_retry_with_no_later_reservation_adopts_the_section() {
        let dir = tempfile::tempdir().unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        let md = orphan_fixture(dir.path(), &mut cat, Some(1));
        let before = std::fs::read_to_string(&md).unwrap();

        let out = allocate_entry_id(&mut cat, "art1", "F", Some(&pending("first"))).unwrap();

        assert_eq!((out.id.as_str(), out.adopted), ("F-1", true));
        assert_eq!(reserved_max(&cat, "art1", "F"), Some(1));
        assert_eq!(
            std::fs::read_to_string(&md).unwrap(),
            before,
            "the committed mark already holds 1, so the adoption has nothing to write"
        );
    }

    /// The no-write prose adoption has the same row gap as the params one: the earlier failed call
    /// left the section and the mark on disk and its row refresh rolled back, so the retry must
    /// bring the row up to the file.
    #[test]
    fn a_prose_adoption_that_writes_nothing_still_brings_the_row_up_to_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        let md = orphan_fixture(dir.path(), &mut cat, Some(1));
        // LOAD-BEARING: `abc` is no file's sha256 and `1` no real mtime.
        cat.conn
            .execute(
                "UPDATE artifact SET file_sha256 = 'abc', file_mtime = 1 WHERE id = 'art1'",
                [],
            )
            .unwrap();
        let before = std::fs::read_to_string(&md).unwrap();

        let out = allocate_entry_id(&mut cat, "art1", "F", Some(&pending("first"))).unwrap();

        assert_eq!((out.id.as_str(), out.adopted), ("F-1", true));
        assert_eq!(
            std::fs::read_to_string(&md).unwrap(),
            before,
            "control: this is the branch that writes no file"
        );
        assert_row_describes_file(&cat, "art1", &md, "a no-write prose adoption");
    }

    // mutation: drop the `record_written_file` call in the no-write prose adoption → the row keeps
    // the older hash and `assert_row_describes_file` is red.

    /// The refusals of the prose allocator name the ledger by its label, never by its absolute path.
    /// Mutation: put `{abs_path}` back into either text.
    #[test]
    fn the_allocators_refusals_never_name_an_absolute_path() {
        let dir = tempfile::tempdir().unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        let (md, _) = ledger_fixture(dir.path(), &mut cat);
        let root = dir.path().to_str().unwrap().to_owned();

        // No declaration at all.
        std::fs::write(&md, "---\nkind: tracker\n---\n\n# Ledger\n").unwrap();
        let undeclared = allocate_entry_id(&mut cat, "art1", "F", None)
            .unwrap_err()
            .to_string();
        assert!(
            undeclared.contains("does not declare an entry_prefix"),
            "{undeclared}"
        );
        assert!(!undeclared.contains(&root), "{undeclared}");

        // A declaration that does not hold the prefix asked for.
        std::fs::write(
            &md,
            "---\nkind: tracker\nentry_prefix: F\n---\n\n# Ledger\n",
        )
        .unwrap();
        let other = allocate_entry_id(&mut cat, "art1", "Z", None)
            .unwrap_err()
            .to_string();
        assert!(other.contains("declares `entry_prefix: F`"), "{other}");
        assert!(!other.contains(&root), "{other}");
    }

    // mutation: skip the adoption lookup on the prose path → F-2.

    #[test]
    fn a_prose_adoption_raises_a_committed_mark_that_is_below_the_adopted_id() {
        let dir = tempfile::tempdir().unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        let md = orphan_fixture(dir.path(), &mut cat, None);

        let out = allocate_entry_id(&mut cat, "art1", "F", Some(&pending("first"))).unwrap();

        assert_eq!((out.id.as_str(), out.adopted), ("F-1", true));
        let text = std::fs::read_to_string(&md).unwrap();
        assert!(
            text.contains("entry_high_water_F: 1\n"),
            "an adopted id must be under the committed mark, or a fresh clone reissues it: {text}"
        );
        assert_eq!(
            text.matches("## F-").count(),
            1,
            "a mark-only write: no second section: {text}"
        );
        assert_eq!(reserved_max(&cat, "art1", "F"), Some(1));
        assert_eq!(
            crate::librarian::catalog::artifact::get(&cat, "art1")
                .unwrap()
                .unwrap()
                .file_sha256,
            crate::librarian::util::sha_of_bytes(text.as_bytes()),
            "the row records the bytes the adoption wrote"
        );
    }
    // mutation: skip the mark write when the adopted id is above the committed mark → the
    // `entry_high_water_F: 1` assertion red.

    // mutation: `find_unrecorded_section` ignores the body comparison (titles only) → F-1 adopted,
    // red.

    /// An ADOPTED prose call whose own COMMIT fails leaves the adopted section in the file, so its
    /// hint is the delete-first remedy for that section, whether the call wrote nothing (the mark
    /// already covered the id) or wrote only the mark. "Safe to retry as-is" is false here: once a
    /// peer reserves a later id the retry no longer finds the orphan and writes a second section
    /// (C1-R22). The oracle is the hint text and the file bytes.
    #[test]
    fn an_adopted_prose_call_whose_commit_fails_keeps_the_delete_first_remedy() {
        for mark in [Some(1u64), None] {
            let dir = tempfile::tempdir().unwrap();
            let mut cat = Catalog::open_in_memory().unwrap();
            let md = orphan_fixture(dir.path(), &mut cat, mark);
            let before = std::fs::read_to_string(&md).unwrap();
            cat.conn
                .execute_batch(
                    "CREATE TABLE commit_tripwire(
                         missing TEXT REFERENCES artifact(id) DEFERRABLE INITIALLY DEFERRED
                     );
                     CREATE TRIGGER commit_tripwire_trg AFTER INSERT ON entry_reservation
                     BEGIN
                         INSERT INTO commit_tripwire(missing) VALUES ('no-such-artifact');
                     END;",
                )
                .unwrap();

            let err =
                allocate_entry_id(&mut cat, "art1", "F", Some(&pending("first"))).unwrap_err();

            let hint = err
                .downcast_ref::<LibrarianRecoverableError>()
                .expect("a recoverable error, so it routes isError:false")
                .hint
                .clone()
                .unwrap_or_default();
            assert!(
                hint.contains("Delete the `F-1` section"),
                "mark {mark:?}: the adopted section is still in the file, so the caller deletes \
                 it first: {hint}"
            );
            assert!(
                !hint.contains("safe to retry as-is"),
                "mark {mark:?}: a blind retry can write a second section: {hint}"
            );
            assert!(
                !hint.contains(&dir.path().to_string_lossy().into_owned()),
                "mark {mark:?}: no absolute path in a hint: {hint}"
            );
            assert_eq!(
                std::fs::read_to_string(&md).unwrap(),
                before,
                "mark {mark:?}: the adopted section stays, and a mark this call wrote is restored"
            );
        }
    }
    // mutation: pass `RetryRule::DeleteFirst` for an adopted call in `allocate_entry_id` → the
    // no-write case says "no file was touched ... safe to retry as-is" and the mark-only case says
    // "No section was written ... safe to retry as-is", red.

    // mutation: `is_recorded = |_| false` → adopts F-1, red.

    /// One file write, or the peer race comes back. `allocate_entry_id` writes the
    /// frontmatter mark inside its `IMMEDIATE` transaction; a caller that wrote the
    /// section afterwards would read-modify-write the file a second time outside that
    /// transaction, and a peer allocating in between would have its committed mark
    /// clobbered — walking the counter BACKWARDS, which is the reissue defect
    /// `2026-08-17-ledger-id-reissue-silently-repoints-citations.md` closed.
    ///
    /// Asserting on the OUTCOME of a failed placement is how that is pinned: a bad
    /// anchor must leave the file byte-identical, which is only possible if the mark
    /// and the section share one write.
    #[test]
    fn a_bad_anchor_writes_nothing_at_all_not_even_the_high_water_mark() {
        let dir = tempfile::tempdir().unwrap();
        let md = dir.path().join("ledger.md");
        let before = "---\nkind: tracker\nentry_prefix: R\n---\n\n# Ledger\n\n## R-7 — an entry\n";
        std::fs::write(&md, before).unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        let mut art = sample_art("art1");
        art.abs_path = md.clone();
        art_upsert(&cat, &art).unwrap();

        let section = PendingSection {
            title: "never lands".to_string(),
            body: "x".to_string(),
            anchor_heading: "## No Such Heading".to_string(),
            index_row: None,
        };
        let err = allocate_entry_id(&mut cat, "art1", "R", Some(&section)).unwrap_err();
        let text = err.to_string();
        assert!(
            text.contains("No Such Heading"),
            "the error must name the anchor it could not find: {text}"
        );

        assert_eq!(
            std::fs::read_to_string(&md).unwrap(),
            before,
            "a failed placement must leave the file byte-identical — the mark and the \
             section share one write, so neither lands"
        );

        // And the id was not consumed: the next successful call still gets R-8.
        let ok = allocate_entry_id(&mut cat, "art1", "R", None).unwrap();
        assert_eq!(
            ok.id, "R-8",
            "a refused placement must not burn the id it would have used"
        );
    }

    /// docs/issues/archive/2026-08-27-append-entry-anchor-is-undiscoverable-through-the-surface-its-error-names.md
    ///
    /// The old hint sent the caller to `doc(action="get")` to discover the
    /// anchor. On the artifact class this feature exists for, that surface cannot
    /// answer: its heading window fills from the TOP, and a ledger's append anchor
    /// is its LAST heading (`append_entry` inserts *before* it), so on a long ledger
    /// the needed heading was dropped every single time. Measured on
    /// `reconnaissance-patterns.md`: 20 of 92 headings returned, all from lines
    /// 1–607, with the anchor at line 4038 of 4100.
    ///
    /// The document is already in memory at the failure, so the recovery belongs
    /// here rather than in a referral to a surface that truncates.
    #[test]
    fn a_bad_anchor_names_the_anchors_that_do_exist() {
        let dir = tempfile::tempdir().unwrap();
        let md = dir.path().join("ledger.md");
        std::fs::write(
            &md,
            "---\nkind: tracker\nentry_prefix: R\n---\n\n# Ledger\n\n## R-7 — an entry\n\n## Template for new entries\n",
        )
        .unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        let mut art = sample_art("art1");
        art.abs_path = md.clone();
        art_upsert(&cat, &art).unwrap();

        let section = PendingSection {
            title: "never lands".to_string(),
            body: "x".to_string(),
            anchor_heading: "## No Such Heading".to_string(),
            index_row: None,
        };
        let err = allocate_entry_id(&mut cat, "art1", "R", Some(&section)).unwrap_err();
        let text = err.to_string();

        assert!(
            text.contains("## Template for new entries"),
            "the hint must name the anchor that actually exists, with its `#` prefix, \
             so the retry can be composed from the error alone: {text}"
        );
        assert!(
            !text.contains("doc(action=\"get\""),
            "the hint must NOT prescribe the surface that cannot answer — that \
             referral is the defect this closes: {text}"
        );
    }

    /// New entries are born with a declared decay class the same way they are born
    /// with a def_re-conformant heading: by construction, not by convention.
    #[test]
    fn allocator_stamps_a_default_validity_into_the_section_it_writes() {
        let dir = tempfile::tempdir().unwrap();
        let md = dir.path().join("ledger.md");
        std::fs::write(
            &md,
            "---\nkind: tracker\nentry_prefix: U\n---\n\n## U-1 — first\n\nx\n\n## Template for new entries\n",
        )
        .unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        let mut art = sample_art("art1");
        art.abs_path = md.clone();
        art_upsert(&cat, &art).unwrap();

        let section = PendingSection {
            title: "server wrote this".to_string(),
            body: "the prose".to_string(),
            anchor_heading: "## Template for new entries".to_string(),
            index_row: None,
        };
        allocate_entry_id(&mut cat, "art1", "U", Some(&section)).unwrap();

        let written = std::fs::read_to_string(&md).unwrap();
        // Pins the exact stamped form: today's date (not some other format), a blank
        // line separating the stamp from the prose (or the anchor heading glues to
        // it), and the stamp landing BEFORE the prose, not after.
        let today = Utc::now().format("%Y-%m-%d").to_string();
        assert!(
            written.contains(&format!("**Valid:** dated {today}\n\nthe prose")),
            "a section the server writes must be born with today's date, blank-line \
             separated, immediately ahead of the caller's prose:\n{written}"
        );
    }

    /// `s.body.trim_end()` matters beyond cosmetics: the section must still end with
    /// exactly the `\n\n` this file's own trailing-blank-line comment promises before
    /// the anchor heading. A body that already carries trailing blank lines would
    /// otherwise stack past that, gluing extra blank lines in front of the anchor
    /// instead of exactly one.
    #[test]
    fn allocator_trims_trailing_whitespace_from_the_body_before_stamping() {
        let dir = tempfile::tempdir().unwrap();
        let md = dir.path().join("ledger.md");
        std::fs::write(
            &md,
            "---\nkind: tracker\nentry_prefix: U\n---\n\n## U-1 — first\n\nx\n\n## Template for new entries\n",
        )
        .unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        let mut art = sample_art("art1");
        art.abs_path = md.clone();
        art_upsert(&cat, &art).unwrap();

        let section = PendingSection {
            title: "trailing whitespace".to_string(),
            body: "the prose\n\n\n".to_string(),
            anchor_heading: "## Template for new entries".to_string(),
            index_row: None,
        };
        allocate_entry_id(&mut cat, "art1", "U", Some(&section)).unwrap();

        let written = std::fs::read_to_string(&md).unwrap();
        assert!(
            written.contains("the prose\n\n## Template for new entries"),
            "trailing whitespace in the caller's body must be trimmed, leaving \
             exactly one blank line before the anchor heading:\n{written}"
        );
    }

    /// The `None` branch depends on `parse_validity` skipping fenced code blocks —
    /// a body whose ONLY `**Valid:**` line sits inside a worked-example fence must
    /// still read as `Ok(None)` and get stamped, not be treated as a caller
    /// declaration. Pinned from this side of the module boundary (this task may not
    /// touch `statements.rs`): a future change there that stops skipping fences
    /// would flip this test red without anything else here noticing, and the entry
    /// would be born with the fenced example as its FIRST (and so authoritative,
    /// under first-wins) `**Valid:**` line.
    #[test]
    fn allocator_stamps_when_the_only_valid_line_is_inside_a_fence() {
        let dir = tempfile::tempdir().unwrap();
        let md = dir.path().join("ledger.md");
        std::fs::write(
            &md,
            "---\nkind: tracker\nentry_prefix: U\n---\n\n## U-1 — first\n\nx\n\n## Template for new entries\n",
        )
        .unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        let mut art = sample_art("art1");
        art.abs_path = md.clone();
        art_upsert(&cat, &art).unwrap();

        let section = PendingSection {
            title: "worked example".to_string(),
            body: "Example syntax:\n\n```\n**Valid:** invariant\n```\n\nthe prose".to_string(),
            anchor_heading: "## Template for new entries".to_string(),
            index_row: None,
        };
        allocate_entry_id(&mut cat, "art1", "U", Some(&section)).unwrap();

        let written = std::fs::read_to_string(&md).unwrap();
        let today = Utc::now().format("%Y-%m-%d").to_string();
        assert!(
            written.contains(&format!("**Valid:** dated {today}")),
            "a fenced **Valid:** line is a worked example, not a declaration — the \
             section must still be stamped with a real one:\n{written}"
        );
        assert_eq!(
            written.matches("**Valid:**").count(),
            2,
            "the fenced example line plus exactly one stamped declaration — never a \
             second REAL declaration:\n{written}"
        );
    }

    /// An explicit class is left alone — double-stamping would make the parser's
    /// first-match rule pick between the caller's class and the stamped default
    /// arbitrarily.
    #[test]
    fn allocator_does_not_double_stamp_a_caller_declared_class() {
        let dir = tempfile::tempdir().unwrap();
        let md = dir.path().join("ledger.md");
        std::fs::write(
            &md,
            "---\nkind: tracker\nentry_prefix: U\n---\n\n## U-1 — first\n\nx\n\n## Template for new entries\n",
        )
        .unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        let mut art = sample_art("art1");
        art.abs_path = md.clone();
        art_upsert(&cat, &art).unwrap();

        let section = PendingSection {
            title: "a law".to_string(),
            body: "**Valid:** invariant\n\nthe prose".to_string(),
            anchor_heading: "## Template for new entries".to_string(),
            index_row: None,
        };
        allocate_entry_id(&mut cat, "art1", "U", Some(&section)).unwrap();

        let written = std::fs::read_to_string(&md).unwrap();
        assert_eq!(
            written.matches("**Valid:**").count(),
            1,
            "an explicit class must not be joined by a stamped default:\n{written}"
        );
        assert!(written.contains("**Valid:** invariant"));
    }

    /// A malformed `**Valid:**` (e.g. an unparsable date) has no correct repair:
    /// joining it with a stamped default would make the malformed line authoritative
    /// under first-wins (`parse_validity` takes the FIRST declaration), and
    /// permanently unparseable. Refusing outright is the only interpretation that has
    /// exactly one reading (docs/boxes/knowledge/adr/2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and.md).
    /// Asserting the file is byte-identical pins "no id allocated, nothing written" —
    /// same shape as `a_bad_anchor_writes_nothing_at_all_not_even_the_high_water_mark`.
    #[test]
    fn allocator_refuses_a_malformed_caller_declared_class_rather_than_double_stamping() {
        let dir = tempfile::tempdir().unwrap();
        let md = dir.path().join("ledger.md");
        let before = "---\nkind: tracker\nentry_prefix: U\n---\n\n## U-1 — first\n\nx\n\n## Template for new entries\n";
        std::fs::write(&md, before).unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        let mut art = sample_art("art1");
        art.abs_path = md.clone();
        art_upsert(&cat, &art).unwrap();

        let section = PendingSection {
            title: "a broken law".to_string(),
            body: "**Valid:** dated notadate\n\nthe prose".to_string(),
            anchor_heading: "## Template for new entries".to_string(),
            index_row: None,
        };
        let err = allocate_entry_id(&mut cat, "art1", "U", Some(&section)).unwrap_err();
        let text = err.to_string();
        assert!(
            text.contains("not an ISO date"),
            "the parser's own error must propagate, not be swallowed: {text}"
        );

        assert_eq!(
            std::fs::read_to_string(&md).unwrap(),
            before,
            "a refused stamp must leave the file byte-identical — no second `**Valid:**` line"
        );

        // And the id was not consumed: the next successful call still gets U-2.
        let ok = allocate_entry_id(&mut cat, "art1", "U", None).unwrap();
        assert_eq!(
            ok.id, "U-2",
            "a refused stamp must not burn the id it would have used"
        );
    }

    #[test]
    fn resolve_cite_ref_resolves_existing_hex_id() {
        let cat = Catalog::open_in_memory().unwrap();
        art_upsert(&cat, &sample_art("0123456789abcdef")).unwrap();

        let resolved = resolve_cite_ref(&cat.conn, "0123456789abcdef").unwrap();
        assert_eq!(resolved, "0123456789abcdef");
    }

    #[test]
    fn resolve_cite_ref_resolves_slug_local() {
        let cat = Catalog::open_in_memory().unwrap();
        art_upsert(&cat, &sample_art("art1")).unwrap();
        cat.conn
            .execute("UPDATE artifact SET slug='trk' WHERE id='art1'", [])
            .unwrap();
        let mut a = aug("art1");
        a.entry_collection = Some("items".to_string());
        a.params = r#"{"items":[{"id":"F-1"}]}"#.to_string();
        upsert(&cat, &a).unwrap();

        let resolved = resolve_cite_ref(&cat.conn, "trk:F-1").unwrap();
        assert_eq!(resolved, "trk:F-1");
    }

    #[test]
    fn resolve_cite_ref_rejects_unknown_local() {
        let cat = Catalog::open_in_memory().unwrap();
        art_upsert(&cat, &sample_art("art1")).unwrap();
        cat.conn
            .execute("UPDATE artifact SET slug='trk' WHERE id='art1'", [])
            .unwrap();
        let mut a = aug("art1");
        a.entry_collection = Some("items".to_string());
        a.params = r#"{"items":[{"id":"F-1"}]}"#.to_string();
        upsert(&cat, &a).unwrap();

        let err = resolve_cite_ref(&cat.conn, "trk:F-99").unwrap_err();
        assert!(err.downcast_ref::<LibrarianRecoverableError>().is_some());
    }

    #[test]
    fn resolve_cite_ref_rejects_ambiguous_rel_path() {
        let cat = Catalog::open_in_memory().unwrap();
        art_upsert(
            &cat,
            &TestArtifactRowBuilder::new("dup-a")
                .with_abs_path("/a/dup.md")
                .build(),
        )
        .unwrap();
        art_upsert(
            &cat,
            &TestArtifactRowBuilder::new("dup-b")
                .with_abs_path("/b/dup.md")
                .build(),
        )
        .unwrap();

        let err = resolve_cite_ref(&cat.conn, "dup.md").unwrap_err();
        assert!(err.downcast_ref::<LibrarianRecoverableError>().is_some());
    }

    #[test]
    fn resolve_cite_ref_escapes_like_wildcards_in_rel_path() {
        let cat = Catalog::open_in_memory().unwrap();
        art_upsert(
            &cat,
            &TestArtifactRowBuilder::new("underscore")
                .with_abs_path("/x/foo_bar.md")
                .build(),
        )
        .unwrap();
        art_upsert(
            &cat,
            &TestArtifactRowBuilder::new("letterx")
                .with_abs_path("/x/fooXbar.md")
                .build(),
        )
        .unwrap();

        let resolved = resolve_cite_ref(&cat.conn, "foo_bar.md").unwrap();
        assert_eq!(resolved, "underscore");
    }

    /// `LIKE` ignores ASCII case, and an `ESCAPE` clause cures only the wildcard half: a cite of
    /// `notes.md` matched the row of `Notes.md` and, with both present, was reported ambiguous
    /// instead of resolving to the file it names. The suffix comparison is byte-exact.
    /// docs/issues/archive/2026-10-18-the-remaining-like-prefix-sites-are-case-folded-or-unbounded-and-none-is-destructive-today.md
    #[test]
    fn resolve_cite_ref_does_not_fold_case_in_a_rel_path() {
        let cat = Catalog::open_in_memory().unwrap();
        art_upsert(
            &cat,
            &TestArtifactRowBuilder::new("upper")
                .with_abs_path("/x/Notes.md")
                .build(),
        )
        .unwrap();

        let err = resolve_cite_ref(&cat.conn, "notes.md").unwrap_err();
        assert!(
            err.to_string().contains("did not resolve"),
            "a case-only sibling is not the file named, got: {err}"
        );

        art_upsert(
            &cat,
            &TestArtifactRowBuilder::new("lower")
                .with_abs_path("/x/notes.md")
                .build(),
        )
        .unwrap();
        assert_eq!(
            resolve_cite_ref(&cat.conn, "notes.md").unwrap(),
            "lower",
            "the exact-case row resolves; the case-only sibling is not a second match"
        );
        // The suffix still anchors at a `/`: `otes.md` is not a path component of either row.
        assert!(resolve_cite_ref(&cat.conn, "otes.md").is_err());
        // And a whole-path cite still resolves by equality.
        assert_eq!(resolve_cite_ref(&cat.conn, "/x/Notes.md").unwrap(), "upper");
    }
}
