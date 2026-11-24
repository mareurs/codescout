use super::{LibrarianRecoverableError, ToolContext};
use crate::librarian::catalog::{artifact, augmentation, Catalog};
use anyhow::Result;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
struct Args {
    id: String,
    /// Omit for a PROSE ledger — one whose entries live as `## PREFIX-N` body
    /// sections rather than params rows. The call then allocates an id, and either
    /// writes the section itself (when `title` + `body` + `anchor_heading` are
    /// given) or reserves the id and writes nothing. See
    /// `augmentation::allocate_entry_id`.
    #[serde(default)]
    entry_collection: Option<String>,
    id_prefix: String,
    #[serde(default = "default_entry")]
    entry: Value,
    #[serde(default)]
    cites: Vec<String>,
    /// Section writing. All three or none on a prose ledger, and all three required on a
    /// params ledger (its entry is written into the markdown too): the server formats the
    /// heading as `<level> <ID> — <title>` and inserts it before `anchor_heading`,
    /// in the same file write that records the high-water mark.
    ///
    /// On a prose ledger, supplying them is strictly better than reserving and writing
    /// yourself: a hand-written heading missing its dash-and-title defines no token under
    /// `link_scan`'s `def_re`, and every citation of the entry dangles.
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    anchor_heading: Option<String>,
    /// Index-table row, written in the SAME file write as the section. Both or
    /// neither with `index_after_line`, and only alongside a section.
    ///
    /// `{id}` is substituted with the allocated id — a template rather than a
    /// literal because the caller cannot know the id before the call. Supplying
    /// these closes the interval a two-call protocol guarantees: the row cannot be
    /// written FIRST (the allocator counts a row as a claimed id, so it would
    /// consume the number it names), so a caller writing it afterwards always
    /// leaves the entry row-less in between.
    #[serde(default)]
    index_row: Option<String>,
    /// Existing line to insert `index_row` immediately AFTER, compared with
    /// surrounding whitespace trimmed. For a newest-first table that is the
    /// separator, e.g. `|----|-------|`. Explicit, never inferred.
    #[serde(default)]
    index_after_line: Option<String>,
}

fn default_entry() -> Value {
    json!({})
}

/// Argument parse for `append_entry`: pure, no catalog or filesystem access. `call` runs it
/// first, and [`preflight`] runs it alone so the worktree write guard can sit behind it.
fn parse_args(args: Value) -> Result<Args> {
    let a: Args = serde_json::from_value(args).map_err(|e| {
        super::deser_error(e, "append_entry", "doc(action=\"append_entry\") requires 'id' and 'id_prefix'", "Name the ledger and its id namespace, e.g. doc(action=\"append_entry\", id=\"<key>\", id_prefix=\"R\"). For a PROSE ledger pass anchor_heading + title + body TOGETHER and the section is written for you; for a params ledger pass entry_collection + entry + title + body + anchor_heading (the entry is written into the markdown too).")
    })?;
    if !a.entry.is_object() {
        return Err(LibrarianRecoverableError::new(
            "append_entry: `entry` must be a JSON object",
        ));
    }
    Ok(a)
}

/// The part of `call` that cannot write: refuses a malformed call with the tool's own error.
/// See `artifact::preflight`.
pub(crate) fn preflight(args: &Value) -> Result<()> {
    parse_args(args.clone()).map(|_| ())
}

/// Refuses an id allocation that does not key to the main checkout's ledger, on both the prose
/// and the params path.
///
/// An entry id is a LEDGER-WIDE fact, and a worktree is by definition not the ledger. A write
/// from a worktree forks a shadow whose distinct `artifact_id` misses the reservation and the
/// committed mark, so main and the worktree both issue the same id. Both paths write the entry
/// into the document's markdown as well, so the two `## PREFIX-N` sections then merge into one
/// file and give the token two definers (`doctor`'s `entry_defined_twice`), and no tool
/// renumbers an entry in both stores afterwards
/// (docs/issues/archive/2026-08-17-prose-ledger-worktree-id-collision.md).
///
/// Two halves:
/// - a WORKTREE session naming a main-checkout row, or the session's own shadow of one
///   (a ledger born in the worktree is neither, and has no main twin to collide with);
/// - any session at all naming a worktree's shadow, which the row's own fork records tell
///   (a main-checkout session, a call with no current project, or a session in another
///   worktree). docs/issues/2026-11-08-is-worktree-shadow-guard-covers-worktree-sessions-only.md
///
/// Called BEFORE `resolve_write_target`, which would fork a shadow, an augmentation, a
/// `worktree_fork` event and a lineage link for a refused call (the 2026-07-17 regression).
/// An unknown id is left to the caller's own error. The hint names the call pinned to the main
/// checkout, whose working tree then holds the entry as an uncommitted ledger change.
fn refuse_allocation_off_the_main_ledger(ctx: &ToolContext, cat: &Catalog, id: &str) -> Result<()> {
    let Some(row) = artifact::get(cat, id)? else {
        return Ok(());
    };
    if let Some(cp) = ctx.current_project.as_deref() {
        if super::worktree::is_main_checkout_artifact(cp, &row.abs_path)
            || super::worktree::is_worktree_shadow(cat, cp, &row)?
        {
            return Err(LibrarianRecoverableError::with_hint(
                "append_entry: id allocation is not supported from a worktree checkout".to_string(),
                "An entry id is ledger-wide state and must key to the main tracker. Repeat this \
                 call with the main row's id and `workspace=<main root>`: the entry is written \
                 into the main checkout's working tree, where peers see it as an uncommitted \
                 change to the ledger."
                    .to_string(),
            ));
        }
    }
    if super::worktree::has_fork_record(cat, &row)? {
        return Err(LibrarianRecoverableError::with_hint(
            "append_entry: id allocation is not supported on a worktree's copy of a ledger"
                .to_string(),
            "This id names a worktree shadow of a main ledger. An entry id is ledger-wide state \
             and must key to the main tracker: pass the main row's id with \
             `workspace=<main root>`."
                .to_string(),
        ));
    }
    Ok(())
}

/// The refusal of a params call (one that names an `entry_collection`) that lacks the section
/// fields. An entry on a params ledger is written into the markdown as well as the catalog, and
/// the markdown needs a title, a body and a placement.
fn params_section_refusal(missing: &[&str]) -> anyhow::Error {
    LibrarianRecoverableError::with_hint(
        format!(
            "append_entry: an entry on a params ledger is written into the markdown too, so the \
             call needs `title`, `body` and `anchor_heading` together — missing: {}",
            missing.join(", ")
        ),
        "Pass all three. The server writes the entry as a `<ID> — <title>` section before \
         `anchor_heading` and records the ledger's high-water mark in the same file write; \
         `entry` keeps the structured fields. Nothing has been allocated."
            .to_string(),
    )
}

pub async fn call(ctx: &ToolContext, args: Value) -> Result<Value> {
    let mut a = parse_args(args)?;
    // Above the branch, so the params path and the prose path refuse alike: the params
    // allocator checks no declaration at all, so this is the only place both reach. A
    // ledger can still carry such a prefix — hand-written, or declared before the write
    // paths refused it — and allocating under it is exactly the uncitable-id defect.
    if !crate::util::librarian_guard::is_citable_entry_prefix(&a.id_prefix) {
        return Err(LibrarianRecoverableError::with_hint(
            format!(
                "append_entry: `{}` cannot be cited — an entry token is `[A-Z]{{1,3}}-<n>`, so \
                 an id under it would be written but no citation could address it",
                a.id_prefix
            ),
            format!(
                "Use one to three uppercase letters. If this ledger already declares `{p}`, \
                 move the whole namespace first: doc(action=\"rekey_prefix\", id=\"{id}\", \
                 from=\"{p}\", to=\"<one to three letters>\") — a dry run unless force=true. \
                 Nothing has been allocated.",
                p = a.id_prefix,
                id = a.id
            ),
        ));
    }
    // SECTION CONSTRUCTION, HOISTED ABOVE THE BRANCH — and the hoist is the fix, not a
    // tidy-up. These three steps used to live INSIDE the prose branch, which is this
    // defect stated as code: the routine that honours `title`/`body`/`anchor_heading`/
    // `index_row` sat inside the arm that excluded the params path, so a params caller
    // passing them got `Ok`, no section, no row and no diagnostic
    // (docs/issues/archive/2026-09-12-append-entry-drops-section-and-index-row-on-the-params-path.md).
    //
    // ALL THREE move together, not just the construction. The two refusals are what keep
    // the params path from gaining a way to write a row whose id nothing defines — the
    // dangling-citation shape the second refusal exists to prevent, arriving through the
    // branch that was supposed to be getting safer.
    //
    // Built ONCE and shared rather than constructed per-branch: a second copy reproduces
    // the original defect the moment either drifts.
    //
    // Built BEFORE `a.entry` is moved into `augmentation::append_entry` below, so the
    // params call can pass `section.as_ref()` without restructuring for the borrow.
    //
    // Both-or-neither, refused at the boundary rather than half-applied. Named
    // separately from the section triple because the missing half must be NAMED:
    // `Args` has no `deny_unknown_fields`, so before this existed a caller passing
    // `index_row` alone got `Ok` with no row and no error — a silent drop.
    let index_row = match (&a.index_row, &a.index_after_line) {
        (None, None) => None,
        (Some(row), Some(after)) => Some(augmentation::PendingIndexRow {
            row: row.clone(),
            after_line: augmentation::RowAnchor::Explicit(after.clone()),
        }),
        // A row with no per-call anchor defers to the ARTIFACT's own `snapshot_anchor`
        // frontmatter declaration, resolved in `splice_pending_section` against the
        // bytes about to be written. This is still an explicit target — declared once
        // by the author rather than repeated per call — so it does not reach the
        // auto-guessing the ADR above forbids; an artifact that declares nothing is
        // refused there by name, not silently placed.
        //
        // It was previously the other half of a both-or-neither refusal. That refusal
        // was right while no explicit target existed to defer TO, and the caller's only
        // remaining option was a second call — the capture window
        // `docs/issues/archive/2026-09-02-append-entry-two-call-protocol-manufactures-a-capture-window.md`
        // names. `index_after_line` stays available and still wins when passed.
        (Some(row), None) => Some(augmentation::PendingIndexRow {
            row: row.clone(),
            after_line: augmentation::RowAnchor::Declared,
        }),
        // The reverse half stays refused, and is NOT symmetric with the arm above:
        // an anchor with no row names a placement for nothing, and no artifact-level
        // declaration can supply the row's text.
        (None, Some(_)) => {
            return Err(LibrarianRecoverableError::with_hint(
                "doc(action=\"append_entry\"): `index_after_line` was passed with no \
                 `index_row`, so there is no row to place"
                    .to_string(),
                "Pass `index_row` too — the row text, with `{id}` where the allocated id \
                 goes. To place a row without naming the anchor per call, omit \
                 `index_after_line` and declare the block once on the artifact: \
                 doc(action=\"update\", id=…, patch={\"extra\": {\"snapshot_anchor\": \
                 \"<the table's header line, verbatim>\"}}).",
            ));
        }
    };
    // All three or none. A partial trio is an incomplete intent, and the two
    // halves fail differently: without `anchor_heading` the server would have to
    // GUESS placement, and this project's input-handling law is that a write
    // accepts an explicit target and never infers one — a wrong guess on a write
    // needs manual repair (docs/trackers/ledgers/adr/2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and.md).
    // Without `title` there is no `— <title>` to format, which is the entire
    // reason this path exists.
    let section = match (&a.title, &a.body, &a.anchor_heading) {
        (None, None, None) if index_row.is_some() => {
            return Err(LibrarianRecoverableError::with_hint(
                "doc(action=\"append_entry\"): `index_row` needs a section — pass \
                 `title` + `body` + `anchor_heading` too"
                    .to_string(),
                "A row on its own would cite an id whose entry nothing defines, which is \
                 the dangling-citation shape this path exists to prevent."
                    .to_string(),
            ));
        }
        (None, None, None) => None,
        (Some(title), Some(body), Some(anchor)) => Some(augmentation::PendingSection {
            title: title.clone(),
            body: body.clone(),
            anchor_heading: anchor.clone(),
            index_row,
        }),
        _ => {
            let missing: Vec<&str> = [
                ("title", a.title.is_none()),
                ("body", a.body.is_none()),
                ("anchor_heading", a.anchor_heading.is_none()),
            ]
            .into_iter()
            .filter(|(_, absent)| *absent)
            .map(|(name, _)| name)
            .collect();
            if a.entry_collection.is_some() {
                return Err(params_section_refusal(&missing));
            }
            return Err(LibrarianRecoverableError::with_hint(
                format!(
                    "append_entry: writing a prose entry needs `title`, `body` and \
                     `anchor_heading` together — missing: {}",
                    missing.join(", ")
                ),
                "Pass all three to have the server write the section (heading formatted \
                 as `<ID> — <title>`, so it cannot be born undefined), or pass none of \
                 them to reserve an id only and write the section yourself."
                    .to_string(),
            ));
        }
    };
    // A params entry is written into the markdown too (spec requirement 1: no entry exists
    // only in params), so a params call without its section is refused here, before any
    // catalog access. The library `augmentation::append_entry` still takes `None` (tests, and
    // Plan D's export), which is why the requirement lives in the tool (C1-R16).
    if a.entry_collection.is_some() && section.is_none() {
        return Err(params_section_refusal(&["title", "body", "anchor_heading"]));
    }

    // E6b (R9, R21, R23, R26): with the write gate open, `id` is the text the caller typed (the
    // door left it) and the checkout's derived index names the ledger: the derived arm allocates
    // from the file, or applies a params entry to the row `ensure_old_row` gives it. A refusal there
    // is the answer; only a ledger the index does not hold (a hex id only the old catalog holds)
    // comes back here for the old arm.
    if let Some(project) = super::derived_writes_open(ctx)? {
        let request = super::append_entry_derived::Request {
            id: &a.id,
            id_prefix: &a.id_prefix,
            entry_collection: a.entry_collection.as_deref(),
            entry: a.entry.clone(),
            cites: &a.cites,
            section: section.as_ref(),
        };
        if let Some(out) = super::append_entry_derived::call(ctx, project, request).await? {
            return Ok(out);
        }
    }
    // The old arm resolves its own `id` (R26): a hex id is only trimmed, so the id the door
    // resolved is unchanged, and a key that reached here unresolved (the gate closed since the
    // door, a direct caller) gets the old resolver's answer.
    a.id = super::doc_ref::resolve_one(
        ctx,
        "id",
        &a.id,
        crate::librarian::catalog::cite_text::KeyUse::Write,
    )?;

    // PROSE-LEDGER PATH. Nine of the ten numeric prefixes in `docs/TAXONOMY.md`
    // keep entries as `## PREFIX-N` body sections, not params rows, and so could
    // not reach the allocator at all — which is why they were allocated by hand,
    // and why R-N reused nine ids for unrelated lessons. Omitting
    // `entry_collection` declares this shape: the server reserves the next id
    // under a transaction and hands it back; the caller writes the body. The
    // reservation is what makes the split safe (a lookup alone would only move
    // the race) — see `augmentation::allocate_entry_id`.
    if a.entry_collection.is_none() {
        if a.entry.as_object().is_some_and(|o| !o.is_empty()) {
            return Err(entry_without_collection_refusal());
        }
        let mut cat = ctx.catalog.lock();
        let _armed = super::arm_write_roots(ctx, &cat);
        // BEFORE `resolve_write_target`, which would fork a shadow for a refused call.
        refuse_allocation_off_the_main_ledger(ctx, &cat, &a.id)?;
        // `cites` are written into the section, so a call without one has nowhere to put them.
        // After the worktree refusal, which wins, and before any allocation.
        if !a.cites.is_empty() && section.is_none() {
            return Err(cites_without_section_refusal());
        }
        //
        // ALLOCATE OPTIMISTICALLY — this used to refuse when `ledger_unpushed_commits`
        // found unpushed commits touching the ledger. Removed 2026-09-11: the refusal's
        // only remedy ("push this ledger's commits") named an action every session's
        // standing instruction forbids performing unasked, so the guard was a certain
        // block traded for a mitigation its own doc comment called "PARTIAL BY
        // CONSTRUCTION" — it never prevented the underlying collision (a peer at
        // origin allocates from origin's mark regardless of whether this caller is
        // refused), only converted an invisible divergence into a pushed one.
        //
        // The collision this guarded against is now caught where it is actually
        // publishable and where the party facing it has real agency: at `pre-push`,
        // on the merge commit that resolves a rejected push (`scripts/pre-push-
        // foreign-session-guard.sh`), not at allocate time, where the competing
        // allocation is by definition still invisible.
        // docs/issues/archive/2026-08-31-append-entry-high-water-mark-collides-across-hosts.md
        // docs/issues/archive/2026-09-10-append-entry-refuses-on-unpushed-commits-with-a-remedy-no-session-may-perform.md
        // All three or none. A partial trio is an incomplete intent, and the two
        // halves fail differently: without `anchor_heading` the server would have to
        // GUESS placement, and this project's input-handling law is that a write
        // accepts an explicit target and never infers one — a wrong guess on a write
        // needs manual repair (docs/trackers/ledgers/adr/2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and.md).
        // Without `title` there is no `— <title>` to format, which is the entire
        // reason this path exists.
        let target = super::worktree::resolve_write_target(&mut cat, ctx, &a.id)?;
        let outcome = augmentation::allocate_entry_id_with_cites(
            &mut cat,
            &target,
            &a.id_prefix,
            section.as_ref(),
            &a.cites,
        )?;
        // Phrase the hint in the LEDGER'S shape (see `prose_next_step`).
        // Which input governed is the diagnostic the caller could not see. Only one
        // relation earns words: the committed mark leading BOTH the live body and this
        // machine's reservation table, so the mark alone accounts for the number.
        //
        // `frontmatter_max > body_max` on its own does NOT mean compaction — it is also
        // true immediately after any ordinary reservation, which is why the strict
        // comparison is against both other inputs.
        //
        // Stated as fact in the guidance prose and deliberately NOT under `warning`:
        // that register means "off-golden-path, reconsider before proceeding"
        // (PROGRESSIVE_DISCOVERABILITY Pattern 5a), and a compacted ledger is a CORRECT
        // state the archive cadence produced on purpose. Tagging it would train agents
        // to repair it. The cause is left as alternatives rather than asserted, because
        // the three integers cannot tell compaction from a fresh clone (Anti-Pattern 5).
        // docs/issues/archive/2026-08-17-allocate-outcome-frontmatter-max-dropped-at-the-mcp-boundary.md
        let compaction_note = match outcome.frontmatter_max {
            Some(fm)
                if fm > outcome.body_max.unwrap_or(0) && fm > outcome.reserved_max.unwrap_or(0) =>
            {
                format!(
                    " The committed frontmatter mark ({fm}) alone accounts for this id — it \
                     leads both the live body ({body}) and this machine's reservation table. \
                     Expected where entries were compacted out to an archive companion, or \
                     where the reservation table postdates them (a fresh clone, or an \
                     doc(move)); neither is drift.",
                    body = outcome
                        .body_max
                        .map_or_else(|| "none".to_string(), |b| b.to_string()),
                )
            }
            _ => String::new(),
        };
        let next_step = prose_next_step(
            &outcome.id,
            outcome.heading_level,
            outcome.adopted,
            outcome.section_written,
            &compaction_note,
        );
        let mut out = json!({
            "id": outcome.id,
            "artifact_id": target,
            "reserved": !outcome.section_written,
            "section_written": outcome.section_written,
            "body_max": outcome.body_max,
            "reserved_max": outcome.reserved_max,
            "frontmatter_max": outcome.frontmatter_max,
            "next_step": next_step,
        });
        if outcome.adopted {
            out["adopted"] = json!(true);
        }
        // What was written into the section, so the caller sees the text twin of each edge.
        if !outcome.cites.is_empty() {
            out["cites"] = json!(outcome.cites);
        }
        if let Some(note) = outcome.key_note {
            out["key_note"] = json!(note);
        }
        return Ok(out);
    }

    let mut cat = ctx.catalog.lock();
    let _armed = super::arm_write_roots(ctx, &cat);
    // BEFORE `resolve_write_target`: a refused call must not fork a shadow row, an
    // augmentation, a `worktree_fork` event and a lineage link (the 2026-07-17 regression).
    refuse_allocation_off_the_main_ledger(ctx, &cat, &a.id)?;
    let target = super::worktree::resolve_write_target(&mut cat, ctx, &a.id)?;
    let outcome = augmentation::append_entry(
        &mut cat,
        &target,
        a.entry_collection
            .as_deref()
            .expect("the None case returned above"),
        &a.id_prefix,
        a.entry,
        &a.cites,
        // The wiring this hoist existed for. `section` is built once above the branch,
        // so the params path honours the same five fields the prose path does and a
        // params caller no longer gets `Ok` with nothing written.
        section.as_ref(),
    )?;
    Ok(params_answer(outcome, &target))
}

/// The refusal of `entry` fields on a prose ledger (no `entry_collection`): both arms give it.
pub(super) fn entry_without_collection_refusal() -> anyhow::Error {
    LibrarianRecoverableError::with_hint(
        "append_entry: `entry` fields cannot be stored without an `entry_collection`".to_string(),
        "This ledger has no params collection, so those fields would be silently \
         dropped. Omit `entry` to reserve an id, then write the fields into the \
         markdown body yourself."
            .to_string(),
    )
}

/// The refusal of `cites` on a prose ledger without a section to write them into: both arms give
/// it.
pub(super) fn cites_without_section_refusal() -> anyhow::Error {
    LibrarianRecoverableError::with_hint(
        "append_entry: `cites` on a prose ledger is written into the entry's section, so \
         the call needs `title`, `body` and `anchor_heading` with it"
            .to_string(),
        "Add `title`, `body` and `anchor_heading`: the server writes the section with a \
         `**Cites:**` line of grammar citations. To reserve an id only, omit `cites`. \
         Nothing has been allocated."
            .to_string(),
    )
}

/// The `next_step` of a prose allocation of `id`, on both arms: an adopted section, a written
/// section, or a reserved id the caller writes. `compaction_note` is the arm's note that the
/// committed mark alone accounts for the id (empty when it does not).
///
/// Phrased in the LEDGER'S shape, never in one we picked: `heading_level` is the level the
/// ledger's existing entries use. The hard-coded `##` here told the `###` U-N ledger to write H2 —
/// against its 36 siblings, its own augmentation prompt, and docs/TAXONOMY.md, all three of which
/// say H3. When the body heads nothing there is no observation to report, and saying so is the
/// point: a default announced as a default is not a lie; a default announced as a convention is.
/// U-40 in docs/trackers/codescout-usage-frictions.md.
pub(super) fn prose_next_step(
    id: &str,
    heading_level: Option<usize>,
    adopted: bool,
    section_written: bool,
    compaction_note: &str,
) -> String {
    let (heading, level_note) = match heading_level {
        Some(n) => (
            "#".repeat(n),
            " That is the level this ledger's existing entries use.",
        ),
        None => (
            "##".to_string(),
            " That level is a DEFAULT — this ledger heads no entry yet, so match the \
             surrounding entries if any turn up.",
        ),
    };
    // Two different outcomes, and the response must not describe one as the other.
    // A caller told to "write the section" after the server already wrote it would
    // write a duplicate heading — two active definers for one token, which is worse
    // than the dangling case this path exists to prevent.
    if adopted {
        // The section was already in the file (a failed earlier call wrote it and persisted
        // no id), so this call wrote no second one: saying "wrote" would be false and
        // "reserved" would send the caller to write a duplicate. This call may still have
        // raised the frontmatter mark, so it does not claim to have written nothing. No
        // `compaction_note`: that note attributes the id to the committed mark, and an
        // adopted id came from the section already in the file.
        format!(
            "{id} was already in the file under this title, body and cites, so it is now \
             recorded and no second section was written. The heading is \
             `{heading} {id} — <title>`, so the entry is citable. Do NOT write the section \
             again."
        )
    } else if section_written {
        format!(
            "Wrote {id} and recorded the ledger's high-water mark, in one file write. \
             The heading is `{heading} {id} — <title>`, which is the shape link_scan \
             requires to define the token, so the entry is already citable. Do NOT \
             write the section again.{compaction_note}"
        )
    } else {
        format!(
            "Reserved {id} and recorded the ledger's high-water mark in frontmatter; the \
             entry itself is yours to write. Add the section as \
             `{heading} {id} — <title>` — link_scan defines an entry token only \
             in that shape, so a heading without the dash-and-title defines nothing and \
             every citation of {id} dangles.{level_note} Next time, pass `title`, `body` \
             and `anchor_heading` to have the server write it and remove that \
             failure mode entirely.{compaction_note}"
        )
    }
}

/// The answer of a params append (`augmentation::append_entry`'s `outcome`) on the row
/// `artifact_id`, on both arms.
pub(super) fn params_answer(outcome: augmentation::AppendOutcome, artifact_id: &str) -> Value {
    // `section_written` mirrors the prose path's field, and it is what tells a caller the
    // server already wrote the heading. Without it the fix is invisible to exactly the
    // caller it serves: the two hints below tell you to write a section and a row, and a
    // caller who did ask for them has no way to know the request was honoured rather than
    // dropped — which is the shape of the bug this wiring closes.
    let mut out = json!({
        "id": outcome.id,
        "artifact_id": artifact_id,
        "section_written": outcome.section_written,
    });
    if let Some(w) = outcome.warning {
        out["warning"] = json!(w);
    }
    if outcome.adopted {
        // Present only when set. The params path returns no `next_step` otherwise, so this one
        // is what tells the caller the section needs no second write.
        out["adopted"] = json!(true);
        out["next_step"] = json!(format!(
            "{id} was already in the file under this title, body and cites, so it is now recorded and \
             no second section was written. Do NOT write the section again.",
            id = outcome.id
        ));
    }
    if !outcome.snapshot_missing.is_empty() {
        out["snapshot_missing"] = json!(outcome.snapshot_missing);
        out["snapshot_hint"] = json!(format!(
            "This tracker keeps a rendered snapshot in its body, and {} row(s) are not in it. \
             The entry's section is in the markdown, but its table row and structured fields \
             live in the catalog, which is machine-local and git-ignored — a row absent from \
             the body is in no repo. Add the row(s) to the body's table/section \
             via doc(action=\"update\", patch={{body_edits: [...]}}).",
            outcome.snapshot_missing.len()
        ));
    }
    // Separate from snapshot_missing on purpose: that one is satisfied by an index row,
    // and a row defines no citable token. Both can be present at once, and they ask for
    // different things — a row, and a heading.
    if let Some(note) = outcome.undefined_in_body {
        out["undefined_in_body"] = json!(note);
    }
    // What was written into the section, so the caller sees the text twin of each edge.
    if !outcome.cites.is_empty() {
        out["cites"] = json!(outcome.cites);
    }
    if let Some(note) = outcome.key_note {
        out["key_note"] = json!(note);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::catalog::artifact::{upsert as art_upsert, ArtifactRow};
    use crate::librarian::catalog::augmentation::{upsert as aug_upsert, AugmentationRow};
    use crate::librarian::catalog::Catalog;
    use crate::librarian::tools::TestToolContextBuilder;

    fn mk_ctx() -> ToolContext {
        TestToolContextBuilder::new(Catalog::open_in_memory().unwrap()).build()
    }

    fn seed(ctx: &ToolContext, id: &str) {
        let now = chrono::Utc::now().timestamp_millis();
        let cat = ctx.catalog.lock();
        art_upsert(
            &cat,
            &ArtifactRow {
                id: id.to_string(),
                abs_path: std::path::PathBuf::from(format!("/test/{id}.md")),
                kind: "tracker".to_string(),
                status: "active".to_string(),
                title: Some("T".to_string()),
                owners: vec![],
                tags: vec![],
                topic: None,
                time_scope: None,
                source: None,
                created_at: now,
                updated_at: now,
                file_mtime: now,
                file_sha256: "x".to_string(),
                confidence: 1.0,
            },
        )
        .unwrap();
        aug_upsert(
            &cat,
            &AugmentationRow {
                artifact_id: id.to_string(),
                prompt: "test".to_string(),
                params: r#"{"failures":[]}"#.to_string(),
                last_refreshed_at: None,
                refresh_count: 0,
                created_at: "2026-01-01T00:00:00.000Z".to_string(),
                updated_at: "2026-01-01T00:00:00.000Z".to_string(),
                render_template: None,
                params_schema: None,
                append_mode: false,
                history_cap: None,
                entry_collection: Some("failures".to_string()),
                refreshed_at_commit: None,
            },
        )
        .unwrap();
    }

    /// The anchor heading every params fixture below carries, and the section fields a params
    /// call must now pass (an entry on a params ledger is written into the markdown too).
    const ANCHOR: &str = "## Template for new entries";

    /// `args` with the three section fields a params call needs.
    fn with_section(mut args: Value) -> Value {
        args["title"] = json!("entry");
        args["body"] = json!("prose");
        args["anchor_heading"] = json!(ANCHOR);
        args
    }

    /// A ledger file that carries what a params write needs: a frontmatter block to hold the
    /// high-water mark, and an anchor heading (`## Template…`) the section is placed before. Each
    /// is added only when `body` lacks it.
    fn ledger_text(body: &str) -> String {
        let head = if body.starts_with("---") {
            ""
        } else {
            "---\nkind: tracker\nentry_prefix: F\n---\n\n"
        };
        let tail = if body.contains("## Template") {
            String::new()
        } else {
            format!("\n{ANCHOR}\n\nboilerplate\n")
        };
        format!("{head}{body}{tail}")
    }

    /// `seed` for a test whose call reaches the section write: the row points at a real ledger
    /// file in `dir` (frontmatter and anchor heading), returned. The file of the test id
    /// `a00000000000000<N>` is `art<N>.md`, so a cite can name it by a path whose key is `art<N>`.
    fn seed_on_disk(ctx: &ToolContext, id: &str, dir: &std::path::Path) -> std::path::PathBuf {
        let stem = id
            .strip_prefix("a00000000000000")
            .map_or_else(|| id.to_string(), |n| format!("art{n}"));
        let path = dir.join(format!("{stem}.md"));
        std::fs::write(&path, ledger_text("# Ledger\n")).unwrap();
        seed(ctx, id);
        ctx.catalog
            .lock()
            .conn
            .execute(
                "UPDATE artifact SET abs_path = ?1 WHERE id = ?2",
                rusqlite::params![path.to_str().unwrap(), id],
            )
            .unwrap();
        path
    }

    /// Seed a tracker whose markdown file really exists, so the body-reading
    /// half of `append_entry` has something to read. The default `seed` points
    /// at `/test/<id>.md`, which does not exist — fine for id allocation,
    /// useless for snapshot checks.
    fn seed_with_body(
        ctx: &ToolContext,
        id: &str,
        path: &std::path::Path,
        body: &str,
        rows: &[&str],
    ) {
        std::fs::write(path, ledger_text(body)).unwrap();
        let now = chrono::Utc::now().timestamp_millis();
        let cat = ctx.catalog.lock();
        art_upsert(
            &cat,
            &ArtifactRow {
                id: id.to_string(),
                abs_path: path.to_path_buf(),
                kind: "tracker".to_string(),
                status: "active".to_string(),
                title: Some("T".to_string()),
                owners: vec![],
                tags: vec![],
                topic: None,
                time_scope: None,
                source: None,
                created_at: now,
                updated_at: now,
                file_mtime: now,
                file_sha256: "x".to_string(),
                confidence: 1.0,
            },
        )
        .unwrap();
        let entries: Vec<Value> = rows
            .iter()
            .map(|r| json!({"id": r, "status": "open"}))
            .collect();
        aug_upsert(
            &cat,
            &AugmentationRow {
                artifact_id: id.to_string(),
                prompt: "test".to_string(),
                params: json!({ "failures": entries }).to_string(),
                last_refreshed_at: None,
                refresh_count: 0,
                created_at: "2026-01-01T00:00:00.000Z".to_string(),
                updated_at: "2026-01-01T00:00:00.000Z".to_string(),
                // None on purpose: the signal must NOT depend on
                // `render_template`, whose job is to project params into
                // `librarian(context)` so the body can stay prose-only.
                render_template: None,
                params_schema: None,
                append_mode: false,
                history_cap: None,
                entry_collection: Some("failures".to_string()),
                refreshed_at_commit: None,
            },
        )
        .unwrap();
    }

    /// docs/issues/archive/2026-08-16-append-entry-leaves-the-rendered-snapshot-stale-with-no-signal.md
    ///
    /// The append succeeds and the row lands in the catalog, which is
    /// machine-local and git-ignored. Without this the response was a bare
    /// `{id, artifact_id}` — indistinguishable from a row that reached git.
    ///
    /// The body carries a MAJORITY of the rows (3 of 5 after the append), which
    /// is what a maintained snapshot lagging at the tail looks like; below that
    /// the tracker is treated as params-canonical and stays silent (see
    /// `body_keeps_snapshot`).
    #[tokio::test]
    async fn append_names_the_rows_the_body_snapshot_is_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("queue.md");
        let ctx = mk_ctx();
        // Body renders F-1..F-3; params already ran ahead with F-4.
        seed_with_body(
            &ctx,
            "a000000000000001",
            &path,
            "# Q\n\n| ID |\n| F-1 |\n| F-2 |\n| F-3 |\n",
            &["F-1", "F-2", "F-3", "F-4"],
        );

        let result = call(
            &ctx,
            with_section(
                json!({"id": "a000000000000001", "entry_collection": "failures",
                   "id_prefix": "F", "entry": {"status": "fail"}}),
            ),
        )
        .await
        .unwrap();

        assert_eq!(result["id"], "F-5");
        let missing: Vec<String> = serde_json::from_value(result["snapshot_missing"].clone())
            .expect("snapshot_missing must be present when the body is behind");
        assert_eq!(
            missing,
            vec!["F-4".to_string(), "F-5".to_string()],
            "F-4 was already adrift and F-5 was just created; F-1..F-3 are rendered"
        );
        assert!(result["snapshot_hint"].as_str().unwrap().contains("git"));
        let hint = result["snapshot_hint"].as_str().unwrap();
        assert!(
            hint.contains("section is in the markdown") && hint.contains("table row"),
            "the entry's section is committed; only its table row and fields are not: {hint}"
        );
    }
    // mutation: restore "Entry rows live in the catalog ..." as the snapshot hint's first
    // sentence → the `section is in the markdown` assertion is red.

    /// `append_entry` refuses an `id_prefix` the token grammar cannot express. The PARAMS
    /// path is the load-bearing one: its allocator checks no declaration at all, so nothing
    /// but this refusal stands between `DCTX` and a committed uncitable id. On the prose path
    /// the allocator's own "not declared" refusal would shadow it, and a test there would
    /// stay green with this check deleted.
    ///
    /// The `DCX` control proves the fixture is otherwise admissible, so the refusal is the
    /// prefix's and not the ledger's.
    #[tokio::test]
    async fn append_refuses_an_id_prefix_that_cannot_be_cited() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("queue.md");
        let ctx = mk_ctx();
        seed_with_body(&ctx, "a000000000000001", &path, "# Q\n", &[]);

        let err = call(
            &ctx,
            with_section(
                json!({"id": "a000000000000001", "entry_collection": "failures",
                   "id_prefix": "DCTX", "entry": {"status": "fail"}}),
            ),
        )
        .await
        .expect_err("an uncitable id_prefix must be refused on the params path");
        assert!(err.to_string().contains("cannot be cited"), "got: {err}");

        let ok = call(
            &ctx,
            with_section(
                json!({"id": "a000000000000001", "entry_collection": "failures",
                   "id_prefix": "DCX", "entry": {"status": "fail"}}),
            ),
        )
        .await
        .expect("a three-letter prefix on the same ledger must allocate");
        assert_eq!(
            ok["id"], "DCX-1",
            "and nothing was allocated under the refused one"
        );
    }

    /// docs/issues/archive/2026-08-18-an-index-row-satisfies-the-drift-check-but-defines-no-citable-token.md
    ///
    /// The params path used to leave the new id uncitable (an index row defines no token) and
    /// said so in `undefined_in_body`. The tool now writes the `## <ID> — <title>` heading in
    /// the same call, so the id is defined and the note is absent, while the row-snapshot half
    /// (`snapshot_missing`) still reports on its own: the two facts stay independent.
    #[tokio::test]
    async fn append_defines_the_new_id_so_it_reports_no_citation_gap() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("queue.md");
        let ctx = mk_ctx();
        seed_with_body(
            &ctx,
            "a000000000000001",
            &path,
            "# Q\n\n| ID |\n| F-1 |\n| F-2 |\n| F-3 |\n",
            &["F-1", "F-2", "F-3"],
        );

        let result = call(
            &ctx,
            with_section(
                json!({"id": "a000000000000001", "entry_collection": "failures",
                   "id_prefix": "F", "entry": {"status": "fail"}}),
            ),
        )
        .await
        .unwrap();

        assert_eq!(result["id"], "F-4");
        assert!(
            result.get("undefined_in_body").is_none(),
            "a params entry is written as a `## F-4 — <title>` section, so the new id is \
             defined and citable: {result}"
        );
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains("## F-4 — entry"),
            "the heading that defines the token is on disk"
        );
        assert!(
            result["snapshot_missing"].is_array(),
            "and the row half still reports independently: {result}"
        );
    }
    // The wiring of `undefined_in_body` at this call site cannot fire through the tool any more
    // (a params call always writes its heading); the library keeps `None` and its test is
    // `append_entry_does_not_claim_a_snapshot_when_the_body_is_headings_only`.
    // mutation: pass `None` for the section in `call`'s `augmentation::append_entry` → the
    // heading assertion is red.

    /// The gate. A tracker whose body anchors no ids keeps its rows in params
    /// deliberately — flagging it would fire on every append forever.
    #[tokio::test]
    async fn append_says_nothing_about_snapshots_for_a_prose_only_tracker() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("prose.md");
        let ctx = mk_ctx();
        seed_with_body(
            &ctx,
            "a000000000000001",
            &path,
            "# Notes\n\nprose only.\n",
            &["F-1"],
        );

        let result = call(
            &ctx,
            with_section(
                json!({"id": "a000000000000001", "entry_collection": "failures",
                   "id_prefix": "F", "entry": {"status": "fail"}}),
            ),
        )
        .await
        .unwrap();

        assert!(
            result.get("snapshot_missing").is_none(),
            "no body snapshot means nothing can be behind, got: {result}"
        );
    }

    #[tokio::test]
    async fn call_assigns_and_returns_next_id() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = mk_ctx();
        let path = seed_on_disk(&ctx, "a000000000000001", dir.path());

        let result = call(
            &ctx,
            with_section(json!({
                "id": "a000000000000001",
                "entry_collection": "failures",
                "id_prefix": "F",
                "entry": {"status": "fail"}
            })),
        )
        .await
        .unwrap();

        assert_eq!(result["id"], "F-1");
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains("entry_high_water_F: 1"),
            "the entry is in the markdown under the committed mark"
        );
    }

    /// A prose ledger: augmented (so it is declared) but with NO
    /// `entry_collection`, because its entries are `## R-N` body sections.
    fn seed_prose(ctx: &ToolContext, id: &str, abs_path: &std::path::Path) {
        let now = chrono::Utc::now().timestamp_millis();
        let cat = ctx.catalog.lock();
        art_upsert(
            &cat,
            &ArtifactRow {
                id: id.to_string(),
                abs_path: abs_path.to_path_buf(),
                kind: "tracker".to_string(),
                status: "active".to_string(),
                title: Some("Prose ledger".to_string()),
                owners: vec![],
                tags: vec![],
                topic: None,
                time_scope: None,
                source: None,
                created_at: now,
                updated_at: now,
                file_mtime: now,
                file_sha256: "x".to_string(),
                confidence: 1.0,
            },
        )
        .unwrap();
        aug_upsert(
            &cat,
            &AugmentationRow {
                artifact_id: id.to_string(),
                prompt: "prose ledger".to_string(),
                params: "{}".to_string(),
                last_refreshed_at: None,
                refresh_count: 0,
                created_at: "2026-01-01T00:00:00.000Z".to_string(),
                updated_at: "2026-01-01T00:00:00.000Z".to_string(),
                render_template: None,
                params_schema: None,
                append_mode: false,
                history_cap: None,
                // Left in place deliberately: the allocator no longer consults the
                // augmentation at all — the declaration is `entry_prefix` in
                // frontmatter — so an augmentation being present must not change
                // the outcome. This fixture is the control for that.
                entry_collection: None,
                refreshed_at_commit: None,
            },
        )
        .unwrap();
    }

    #[tokio::test]
    async fn omitting_entry_collection_reserves_an_id_and_writes_no_entry() {
        let dir = tempfile::tempdir().unwrap();
        let md = dir.path().join("ledger.md");
        let original =
            "---\nkind: tracker\nentry_prefix: R\n---\n\n# Ledger\n\n## R-41 — an entry\n";
        std::fs::write(&md, original).unwrap();

        let ctx = mk_ctx();
        seed_prose(&ctx, "a000000000000001", &md);

        let result = call(&ctx, json!({"id": "a000000000000001", "id_prefix": "R"}))
            .await
            .unwrap();

        assert_eq!(
            result["id"], "R-42",
            "reserved from the body max, not params"
        );
        assert_eq!(result["reserved"], true);
        assert_eq!(result["body_max"], 41);
        assert!(
            result["next_step"].as_str().unwrap().contains("— <title>"),
            "the hint must teach def_re's heading shape, got: {}",
            result["next_step"]
        );
        // A reservation writes the ledger's committed high-water mark and NOTHING
        // else: the entry is still the caller's to write. Asserted as exact equality
        // against `original` plus the one spliced line, so any additional or reordered
        // byte fails here — a normalizing frontmatter rewrite would change several
        // (BL-34), and that is the failure mode this guards.
        assert_eq!(
            std::fs::read_to_string(&md).unwrap(),
            "---\nkind: tracker\nentry_prefix: R\nentry_high_water_R: 42\n---\n\n# Ledger\n\n## R-41 — an entry\n",
            "the reservation must add exactly the high-water line"
        );

        // The reservation has to survive the read, or the tool re-issues the
        // same id to the next caller — which is the collision this exists to
        // prevent.
        let again = call(&ctx, json!({"id": "a000000000000001", "id_prefix": "R"}))
            .await
            .unwrap();
        assert_eq!(again["id"], "R-43");
        // ...and the committed mark advances with it, in place rather than duplicated.
        assert_eq!(
            std::fs::read_to_string(&md).unwrap(),
            "---\nkind: tracker\nentry_prefix: R\nentry_high_water_R: 43\n---\n\n# Ledger\n\n## R-41 — an entry\n",
            "the second reservation must splice the existing line, not append a second"
        );
    }

    /// U-40. The hint asserted `## <id> — <title>` for every ledger. The U-N ledger
    /// keeps entries at `###` — as do its 36 siblings, its own augmentation prompt, and
    /// `docs/TAXONOMY.md` — so an agent following the hint wrote a heading matching
    /// nothing around it. The level was derivable from the body the allocator already
    /// reads; asserting it instead is the whole defect, and it is the same shape as the
    /// two other lies fixed today: a tool stating a convention it never looked up.
    #[tokio::test]
    async fn reservation_hint_uses_the_ledgers_own_heading_level() {
        let dir = tempfile::tempdir().unwrap();
        let md = dir.path().join("ledger.md");
        std::fs::write(
            &md,
            "---\nkind: tracker\nentry_prefix: U\n---\n\n# Ledger\n\n### U-38 — a\n\n### U-39 — b\n",
        )
        .unwrap();

        let ctx = mk_ctx();
        seed_prose(&ctx, "a000000000000001", &md);

        let result = call(&ctx, json!({"id": "a000000000000001", "id_prefix": "U"}))
            .await
            .unwrap();
        let hint = result["next_step"].as_str().unwrap();

        // Backticked so `### U-40` cannot be satisfied by a `## U-40` substring match.
        assert!(
            hint.contains("`### U-40 — <title>`"),
            "the hint must name the level this ledger actually uses, got: {hint}"
        );
    }

    /// The complement, and the half that keeps the fix honest. With nothing headed —
    /// a first entry, or an index of rows — there IS no observed level, and the hint
    /// must say its suggestion is a default rather than quietly pick one. A tool that
    /// cannot tell you which of those it is doing is the original bug at one remove.
    #[tokio::test]
    async fn reservation_hint_admits_when_the_heading_level_is_a_default() {
        let dir = tempfile::tempdir().unwrap();
        let md = dir.path().join("ledger.md");
        std::fs::write(
            &md,
            "---\nkind: tracker\nentry_prefix: F\n---\n\n# Ledger\n\n| ID | Title |\n|----|-------|\n| F-7 | a row |\n",
        )
        .unwrap();

        let ctx = mk_ctx();
        seed_prose(&ctx, "a000000000000001", &md);

        let result = call(&ctx, json!({"id": "a000000000000001", "id_prefix": "F"}))
            .await
            .unwrap();
        let hint = result["next_step"].as_str().unwrap();

        assert!(
            hint.contains("DEFAULT"),
            "with no headed entry the hint must flag its level as a default, got: {hint}"
        );
        assert!(
            !hint.contains("this ledger's existing entries use"),
            "nothing is headed here, so the hint must not claim to have observed a \
             level, got: {hint}"
        );
    }

    /// `AllocateOutcome` carries three derivation inputs and the prose branch reported
    /// one. Which input governed is the diagnostic — the caller saw `body_max` with
    /// nothing to compare it against. These are facts about the allocation, so they go
    /// out as data rather than under a severity-tagged guidance key.
    /// `docs/issues/archive/2026-08-17-allocate-outcome-frontmatter-max-dropped-at-the-mcp-boundary.md`
    #[tokio::test]
    async fn reservation_reports_all_three_derivation_inputs() {
        let dir = tempfile::tempdir().unwrap();
        let md = dir.path().join("ledger.md");
        std::fs::write(
            &md,
            "---\nkind: tracker\nentry_prefix: R\n---\n\n# Ledger\n\n## R-41 — an entry\n",
        )
        .unwrap();

        let ctx = mk_ctx();
        seed_prose(&ctx, "a000000000000001", &md);

        let first = call(&ctx, json!({"id": "a000000000000001", "id_prefix": "R"}))
            .await
            .unwrap();
        assert_eq!(first["body_max"], 41);
        assert!(
            first.get("reserved_max").is_some(),
            "reserved_max must be present even when null, or absent reads as zero: {first}"
        );
        assert!(
            first.get("frontmatter_max").is_some(),
            "frontmatter_max must be present even when null: {first}"
        );
        assert!(first["frontmatter_max"].is_null(), "no mark existed yet");

        // The second call is where all three are populated: the first wrote the
        // committed mark and recorded the reservation.
        let second = call(&ctx, json!({"id": "a000000000000001", "id_prefix": "R"}))
            .await
            .unwrap();
        assert_eq!(second["id"], "R-43");
        assert_eq!(second["body_max"], 41, "the body did not move");
        assert_eq!(second["reserved_max"], 42);
        assert_eq!(second["frontmatter_max"], 42);
    }

    /// The one state worth naming in words: the committed mark leads the body, which
    /// means entries were compacted out to an archive companion. It is a CORRECT state
    /// produced by the archive cadence, so it must not arrive under `warning` — that
    /// register means "off-golden-path, reconsider before proceeding" and would train
    /// agents to repair a ledger that policy deliberately shaped this way.
    #[tokio::test]
    async fn reservation_names_compaction_without_calling_it_a_warning() {
        let dir = tempfile::tempdir().unwrap();
        let md = dir.path().join("ledger.md");
        std::fs::write(
            &md,
            "---\nkind: tracker\nentry_prefix: HY\nentry_high_water_HY: 11\n---\n\n\
             # Ledger\n\nEntries through HY-11 live in the archive companion.\n",
        )
        .unwrap();

        let ctx = mk_ctx();
        seed_prose(&ctx, "a000000000000001", &md);

        let result = call(&ctx, json!({"id": "a000000000000001", "id_prefix": "HY"}))
            .await
            .unwrap();

        assert_eq!(result["id"], "HY-12", "the committed mark governs");
        assert!(result["body_max"].is_null(), "the live body claims no id");
        assert_eq!(result["frontmatter_max"], 11);

        let next_step = result["next_step"].as_str().unwrap();
        assert!(
            next_step.contains("compact"),
            "the governing input must be named in words, not left as three integers \
             for the caller to compare: {next_step}"
        );
        assert!(
            result.get("warning").is_none(),
            "a compacted ledger is correct, not off-golden-path: {result}"
        );
    }

    #[tokio::test]
    async fn a_prose_ledger_refuses_entry_fields_it_would_silently_drop() {
        let dir = tempfile::tempdir().unwrap();
        let md = dir.path().join("ledger.md");
        std::fs::write(&md, "---\nentry_prefix: R\n---\n\n## R-1 — x\n").unwrap();
        let ctx = mk_ctx();
        seed_prose(&ctx, "a000000000000001", &md);

        let err = call(
            &ctx,
            json!({"id": "a000000000000001", "id_prefix": "R", "entry": {"status": "open"}}),
        )
        .await
        .unwrap_err();

        assert!(
            err.to_string().contains("cannot be stored"),
            "dropping the caller's fields silently would be worse than refusing: {err}"
        );
    }

    #[tokio::test]
    async fn a_prose_ledger_takes_cites_with_a_section_and_refuses_them_without() {
        let dir = tempfile::tempdir().unwrap();
        // A repository: the cite's grammar text is named against the ledger's git root.
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        let md = dir.path().join("ledger.md");
        let before = "---\nentry_prefix: R\n---\n\n## R-1 — x\n\n## Template for new entries\n";
        std::fs::write(&md, before).unwrap();
        let ctx = mk_ctx();
        seed_prose(&ctx, "a000000000000001", &md);
        seed_on_disk(&ctx, "a000000000000002", dir.path());

        // Without a section the cites have no place to land: refused, naming the fields to add,
        // and nothing is reserved or written.
        let err = call(
            &ctx,
            json!({"id": "a000000000000001", "id_prefix": "R", "cites": ["art2.md"]}),
        )
        .await
        .unwrap_err();
        let msg = format!("{err:#}");
        assert!(
            msg.contains("cites")
                && msg.contains("`title`")
                && msg.contains("`body`")
                && msg.contains("`anchor_heading`"),
            "{msg}"
        );
        assert!(
            !msg.contains(&dir.path().display().to_string()) && !msg.contains("a000000000000002"),
            "no path and no id: {msg}"
        );
        assert_eq!(std::fs::read_to_string(&md).unwrap(), before);
        let reserved: i64 = ctx
            .catalog
            .lock()
            .conn
            .query_row("SELECT COUNT(*) FROM entry_reservation", [], |r| r.get(0))
            .unwrap();
        assert_eq!(reserved, 0, "nothing was reserved");

        // With the section the same cite is written into it as grammar text.
        let out = call(
            &ctx,
            json!({
                "id": "a000000000000001", "id_prefix": "R", "cites": ["art2.md"],
                "title": "t", "body": "b", "anchor_heading": "## Template for new entries"
            }),
        )
        .await
        .unwrap();
        assert_eq!(out["id"], "R-2", "{out}");
        assert_eq!(out["cites"], json!(["[[art2]]"]));
        let text = std::fs::read_to_string(&md).unwrap();
        assert!(text.contains("b\n\n**Cites:** [[art2]]\n"), "{text}");
        let rows: i64 = ctx
            .catalog
            .lock()
            .conn
            .query_row(
                "SELECT COUNT(*) FROM entry_cite WHERE src_local = 'R-2' AND origin = 'write'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rows, 1);
    }
    // mutation: restore the unconditional `cites` refusal on the prose path (`if !a.cites.is_empty()`
    // with no section test) → the second half's `unwrap` panics. Drop the refusal in `call` → the
    // library's own refusal (it also names the three fields) keeps the first half green; drop both →
    // the first half's `unwrap_err` panics.

    #[tokio::test]
    async fn call_warns_when_params_lags_the_body() {
        // Regression: docs/issues/archive/2026-07-20-append-entry-id-drift-params-vs-body.md
        // Skipping the colliding id is only half the repair — params is still
        // missing the rows the body documents, so say so.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tracker.md");
        std::fs::write(
            &path,
            ledger_text(&format!("## F-8 — body-only entry\n\n{ANCHOR}\n")),
        )
        .unwrap();

        let ctx = mk_ctx();
        seed(&ctx, "a000000000000001");
        {
            let cat = ctx.catalog.lock();
            cat.conn
                .execute(
                    "UPDATE artifact SET abs_path = ?1 WHERE id = 'a000000000000001'",
                    [path.to_str().unwrap()],
                )
                .unwrap();
        }

        let result = call(
            &ctx,
            with_section(json!({
                "id": "a000000000000001",
                "entry_collection": "failures",
                "id_prefix": "F",
                "entry": {"status": "fail"}
            })),
        )
        .await
        .unwrap();

        assert_eq!(result["id"], "F-9");
        let warning = result["warning"].as_str().expect("expected a warning");
        assert!(
            warning.contains("F-8"),
            "warning should name the body's max: {warning}"
        );
    }

    #[tokio::test]
    async fn call_omits_warning_when_params_is_current() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = mk_ctx();
        seed_on_disk(&ctx, "a000000000000001", dir.path());

        let result = call(
            &ctx,
            with_section(json!({
                "id": "a000000000000001",
                "entry_collection": "failures",
                "id_prefix": "F",
                "entry": {"status": "fail"}
            })),
        )
        .await
        .unwrap();

        assert_eq!(result["id"], "F-1");
        assert!(result.get("warning").is_none());
    }

    #[tokio::test]
    async fn call_rejects_non_object_entry() {
        let ctx = mk_ctx();
        seed(&ctx, "a000000000000001");

        let err = call(
            &ctx,
            with_section(json!({
                "id": "a000000000000001",
                "entry_collection": "failures",
                "id_prefix": "F",
                "entry": "not an object"
            })),
        )
        .await
        .unwrap_err();

        assert!(err.downcast_ref::<LibrarianRecoverableError>().is_some());
        assert!(
            err.to_string().contains("`entry` must be a JSON object"),
            "the refusal this test names, and not the missing-section one: {err:#}"
        );
    }

    #[tokio::test]
    async fn call_missing_artifact_returns_recoverable_error() {
        let ctx = mk_ctx();

        let err = call(
            &ctx,
            with_section(json!({
                "id": "0000000000000bad",
                "entry_collection": "failures",
                "id_prefix": "F",
                "entry": {}
            })),
        )
        .await
        .unwrap_err();

        assert!(err.downcast_ref::<LibrarianRecoverableError>().is_some());
        let text = format!("{err:#}");
        assert!(
            text.contains("has no augmentation") && !text.contains("written into the markdown too"),
            "the not-found refusal this test names, and not the missing-section one: {text}"
        );
    }
    // mutation: drop the `with_section(...)` wrap from the call → the section refusal answers
    // first and the message pin is red (the error type alone would still hold).
    /// A params call without its section fields is refused in the TOOL, before any catalog
    /// access: nothing is allocated, nothing is written, and the refusal names every missing
    /// field. A partial trio names only what is absent. The library keeps accepting `None`.
    #[tokio::test]
    async fn a_params_append_without_a_section_is_refused_and_allocates_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = mk_ctx();
        let path = seed_on_disk(&ctx, "a000000000000001", dir.path());
        let before = std::fs::read_to_string(&path).unwrap();

        let err = call(
            &ctx,
            json!({"id": "a000000000000001", "entry_collection": "failures", "id_prefix": "F", "entry": {}}),
        )
        .await
        .unwrap_err();
        let text = format!("{err:#}");
        assert!(err.downcast_ref::<LibrarianRecoverableError>().is_some());
        assert!(
            text.contains("written into the markdown too")
                && text.contains("title, body, anchor_heading"),
            "the refusal says why and names the missing fields: {text}"
        );

        let partial = call(
            &ctx,
            json!({"id": "a000000000000001", "entry_collection": "failures", "id_prefix": "F", "entry": {},
                   "title": "t"}),
        )
        .await
        .unwrap_err();
        let text = format!("{partial:#}");
        assert!(
            text.contains("written into the markdown too")
                && text.contains("missing: body, anchor_heading"),
            "a partial trio on a params ledger gets the params refusal, naming only what is \
             absent: {text}"
        );

        let params = augmentation::get(&ctx.catalog.lock(), "a000000000000001")
            .unwrap()
            .unwrap()
            .params;
        assert_eq!(params, r#"{"failures":[]}"#, "nothing was allocated");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), before);

        // Before any catalog access: an id the catalog has never seen gets the same refusal,
        // not the not-found one.
        let unknown = call(
            &ctx,
            json!({"id": "0000000000000bad", "entry_collection": "failures", "id_prefix": "F", "entry": {}}),
        )
        .await
        .unwrap_err();
        assert!(
            format!("{unknown:#}").contains("written into the markdown too"),
            "{unknown:#}"
        );
    }
    /// The hint on a call that cannot even be parsed says what a params call needs NOW: the
    /// section fields too, or the caller follows it into the section refusal.
    #[tokio::test]
    async fn the_parse_hint_says_a_params_call_needs_the_section_fields() {
        let ctx = mk_ctx();
        let err = call(&ctx, json!({"entry_collection": "failures"}))
            .await
            .unwrap_err();
        let text = format!("{err:?}");
        assert!(
            text.contains(
                "for a params ledger pass entry_collection + entry + title + body + anchor_heading"
            ),
            "{text}"
        );
    }
    // mutation: restore "for a params ledger pass entry_collection + entry." in `parse_args` → red.

    // mutation: remove the `a.entry_collection.is_some() && section.is_none()` refusal in `call`
    // → the first call returns Ok.

    #[tokio::test]
    async fn params_allocation_is_refused_from_a_worktree() {
        let ctx = crate::librarian::tools::worktree::test_support::wt_ctx(
            Catalog::open_in_memory().unwrap(),
        );
        let main_id = {
            let c = ctx.catalog.lock();
            crate::librarian::tools::worktree::test_support::seed_main_tracker(&c)
        };

        let err = call(
            &ctx,
            json!({
                "id": main_id,
                "entry_collection": "items",
                "id_prefix": "F",
                "title": "t",
                "body": "b",
                "anchor_heading": "## Template for new entries"
            }),
        )
        .await
        .unwrap_err();
        assert!(err.downcast_ref::<LibrarianRecoverableError>().is_some());
        let text = format!("{err:#}");
        assert!(
            text.contains("not supported from a worktree")
                && text.contains("workspace=")
                && text.contains("main row's id"),
            "expected the shared refusal naming the main-checkout route and the main row's id, got: {text}"
        );
        assert_nothing_forked(&ctx, 1);
        let c = ctx.catalog.lock();
        let main_aug = augmentation::get(&c, &main_id).unwrap().unwrap();
        assert!(
            main_aug.params.contains("F-1") && !main_aug.params.contains("F-2"),
            "main untouched"
        );
    }

    /// The refusal fires BEFORE `resolve_write_target`, so a refused call leaves no shadow
    /// artifact row, no `worktree_fork` event and no `worktree_of` lineage link (the
    /// 2026-07-17 regression). `artifacts` is the number of artifact rows the fixture seeded.
    fn assert_nothing_forked(ctx: &ToolContext, artifacts: i64) {
        let cat = ctx.catalog.lock();
        let count = |sql: &str| -> i64 { cat.conn.query_row(sql, [], |r| r.get(0)).unwrap() };
        assert_eq!(
            count("SELECT COUNT(*) FROM artifact"),
            artifacts,
            "must refuse before resolve_write_target forks a shadow artifact row"
        );
        assert_eq!(
            count("SELECT COUNT(*) FROM events WHERE kind = 'worktree_fork'"),
            0,
            "must refuse before resolve_write_target emits a worktree_fork event"
        );
        assert_eq!(
            count("SELECT COUNT(*) FROM artifact_link WHERE rel = 'worktree_of'"),
            0,
            "must refuse before resolve_write_target inserts a worktree_of lineage link"
        );
    }

    /// The shadow arm of the shared guard on the PARAMS path: a main-checkout session
    /// (`main_root: None`, so neither the main-checkout nor the session-bound shadow test
    /// holds) names a worktree's fork. Only `has_fork_record` refuses it. The shadow holds a
    /// params collection, so the unchanged-file and unchanged-params assertions have teeth:
    /// mutation: call `refuse_allocation_off_the_main_ledger` AFTER
    /// `augmentation::append_entry` (below `resolve_write_target` and the write) and the
    /// refusal text still matches, but the shadow's params and file have changed.
    #[tokio::test]
    async fn params_allocation_is_refused_on_a_shadow_from_a_main_checkout_session() {
        use crate::librarian::current_project::CurrentProject;
        use std::sync::Arc;

        let (dir, mut ctx, _main_id, shadow_id) = forked_shadow();
        let main_root = dir.path().join("repo");
        ctx.current_project = Some(Arc::new(CurrentProject {
            abs_path: main_root.clone(),
            git_root: main_root,
            main_root: None,
            umbrella: None,
        }));
        let (shadow_abs, shadow_before) = {
            let c = ctx.catalog.lock();
            // The shadow carries a params collection, so an allocation that got past the
            // refusal WOULD write an entry and a section.
            augmentation::upsert(
                &c,
                &augmentation::AugmentationRow {
                    artifact_id: shadow_id.clone(),
                    prompt: "p".into(),
                    params: r#"{"items":[]}"#.into(),
                    last_refreshed_at: None,
                    refresh_count: 0,
                    created_at: "2026-01-01T00:00:00.000Z".into(),
                    updated_at: "2026-01-01T00:00:00.000Z".into(),
                    render_template: None,
                    params_schema: None,
                    append_mode: false,
                    history_cap: None,
                    entry_collection: Some("items".into()),
                    refreshed_at_commit: None,
                },
            )
            .unwrap();
            let abs = artifact::get(&c, &shadow_id).unwrap().unwrap().abs_path;
            let text = std::fs::read_to_string(&abs).unwrap();
            (abs, text)
        };
        let err = call(
            &ctx,
            json!({
                "id": shadow_id, "entry_collection": "items", "id_prefix": "HY",
                "title": "from main", "body": "b", "anchor_heading": "# Ledger"
            }),
        )
        .await
        .expect_err("allocated on a worktree shadow");
        assert!(err.downcast_ref::<LibrarianRecoverableError>().is_some());
        let text = format!("{err:#}");
        assert!(
            text.contains("worktree") && text.contains("workspace="),
            "expected the shadow arm of the shared guard, got: {text}"
        );
        assert_eq!(
            std::fs::read_to_string(&shadow_abs).unwrap(),
            shadow_before,
            "a refused call leaves the shadow file untouched"
        );
        let c = ctx.catalog.lock();
        let artifacts: i64 = c
            .conn
            .query_row("SELECT COUNT(*) FROM artifact", [], |r| r.get(0))
            .unwrap();
        assert_eq!(artifacts, 2, "main row + the one shadow, nothing new");
        assert_eq!(
            augmentation::get(&c, &shadow_id).unwrap().unwrap().params,
            r#"{"items":[]}"#,
            "the refused call wrote no entry into the shadow's params"
        );
    }

    /// The regression guard for
    /// `docs/issues/archive/2026-08-17-prose-ledger-worktree-id-collision.md`.
    ///
    /// Both branches refuse alike now (`params_allocation_is_refused_from_a_worktree` is the
    /// params twin), through one guard: an entry id is ledger-wide state and must key to
    /// the main tracker. The prose branch could never inherit the fork's repair —
    /// `merge_worktree`'s renumber runs inside `if let Some(coll_name) = &coll` over params
    /// rows, and the `worktree_fork` event snapshots `base_params` with no body counterpart
    /// to diff a prose section against. Measured before the guard existed: main issued
    /// `HY-11`, the worktree issued `HY-11` again, and `merge_worktree` reported
    /// `entries_renumbered: 0`. The params branch writes its `## F-N` heading into the
    /// file too, so a worktree allocation there would define one token twice as well.
    ///
    /// Own fixture rather than `wt_ctx` / `seed_main_tracker`: those seed
    /// `/repo/docs/trackers/t.md`, a path with no file behind it, and the prose branch
    /// reads the ledger body off disk. The worktree root is nested inside the repo,
    /// matching this project's own layout (`.claude/worktrees/`, `.worktrees/`);
    /// `is_main_checkout_artifact` discriminates by `under(main) && !under(worktree)`,
    /// so the nesting resolves correctly.
    #[tokio::test]
    async fn prose_allocation_is_refused_from_a_worktree() {
        use crate::librarian::current_project::CurrentProject;
        use crate::librarian::ids;
        use std::sync::Arc;

        let dir = tempfile::tempdir().unwrap();
        let main_root = dir.path().join("repo");
        let wt_root = main_root.join(".worktrees/feat");
        let rel = "docs/trackers/ledger.md";
        let body = "---\nkind: tracker\nentry_prefix: HY\n---\n\n# Ledger\n\n## HY-10 — the newest entry\n";

        // Both checkouts hold the same file at fork time — what git gives a fresh
        // worktree, and why both trees would otherwise derive the same body_max.
        for root in [&main_root, &wt_root] {
            std::fs::create_dir_all(root.join("docs/trackers")).unwrap();
            std::fs::write(root.join(rel), body).unwrap();
        }

        let main_abs = main_root.join(rel);
        let main_id = ids::artifact_id_from_abs(&main_abs);

        let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_current_project(Arc::new(CurrentProject {
                abs_path: wt_root.clone(),
                git_root: wt_root.clone(),
                main_root: Some(main_root.clone()),
                umbrella: None,
            }))
            .build();

        // A prose ledger: catalogued, frontmatter-declared, NO augmentation and no
        // entry_collection. Nine of the ten prefixes in TAXONOMY.md are this shape.
        let now = chrono::Utc::now().timestamp_millis();
        {
            let cat = ctx.catalog.lock();
            art_upsert(
                &cat,
                &ArtifactRow {
                    id: main_id.clone(),
                    abs_path: main_abs.clone(),
                    kind: "tracker".to_string(),
                    status: "active".to_string(),
                    title: Some("Ledger".to_string()),
                    owners: vec![],
                    tags: vec![],
                    topic: None,
                    time_scope: None,
                    source: None,
                    created_at: now,
                    updated_at: now,
                    file_mtime: now,
                    file_sha256: "x".to_string(),
                    confidence: 1.0,
                },
            )
            .unwrap();
        }

        // Discriminating half: the SAME ledger allocates fine from the main checkout.
        // Without this the test could pass because the fixture refuses everything.
        let main_alloc = {
            let mut cat = ctx.catalog.lock();
            augmentation::allocate_entry_id(&mut cat, &main_id, "HY", None)
                .unwrap()
                .id
        };
        assert_eq!(main_alloc, "HY-11", "the main checkout must still allocate");

        let err = call(&ctx, json!({"id": main_id, "id_prefix": "HY", "entry": {}}))
            .await
            .unwrap_err();
        assert!(err.downcast_ref::<LibrarianRecoverableError>().is_some());
        assert!(
            err.to_string().contains("worktree"),
            "expected the worktree guard, got: {err}"
        );

        // The guard must refuse BEFORE resolve_write_target forks. The 2026-07-17
        // regression was a refusal that fired after, so a refused call still
        // materialized a shadow row, an augmentation, a fork event and a lineage link —
        // contradicting the "writes nothing" contract. Same assertions as
        // `append_with_cites_from_worktree_is_refused`.
        let cat = ctx.catalog.lock();
        let artifacts: i64 = cat
            .conn
            .query_row("SELECT COUNT(*) FROM artifact", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            artifacts, 1,
            "must refuse before resolve_write_target forks a shadow artifact row"
        );
        let fork_events: i64 = cat
            .conn
            .query_row(
                "SELECT COUNT(*) FROM events WHERE kind = 'worktree_fork'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            fork_events, 0,
            "must refuse before resolve_write_target emits a worktree_fork event"
        );
        let lineage: i64 = cat
            .conn
            .query_row(
                "SELECT COUNT(*) FROM artifact_link WHERE rel = 'worktree_of'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            lineage, 0,
            "must refuse before resolve_write_target inserts a worktree_of lineage link"
        );
    }
    /// A worktree session over a prose ledger that both checkouts hold at fork time:
    /// returns the tempdir guard, the context, and the (main, worktree) ledger paths.
    /// The ledger carries `entry_prefix: HY` and a newest entry `HY-10`.
    fn worktree_prose_fixture() -> (
        tempfile::TempDir,
        ToolContext,
        std::path::PathBuf,
        std::path::PathBuf,
    ) {
        use crate::librarian::current_project::CurrentProject;
        use std::sync::Arc;

        let dir = tempfile::tempdir().unwrap();
        let main_root = dir.path().join("repo");
        let wt_root = main_root.join(".worktrees/feat");
        let rel = "docs/trackers/ledger.md";
        let body = "---\nkind: tracker\nentry_prefix: HY\n---\n\n# Ledger\n\n## HY-10 — the newest entry\n";
        for root in [&main_root, &wt_root] {
            std::fs::create_dir_all(root.join("docs/trackers")).unwrap();
            std::fs::write(root.join(rel), body).unwrap();
        }
        let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_current_project(Arc::new(CurrentProject {
                abs_path: wt_root.clone(),
                git_root: wt_root.clone(),
                main_root: Some(main_root.clone()),
                umbrella: None,
            }))
            .build();
        (dir, ctx, main_root.join(rel), wt_root.join(rel))
    }

    fn catalogue_ledger(ctx: &ToolContext, id: &str, abs_path: &std::path::Path) {
        let now = chrono::Utc::now().timestamp_millis();
        let cat = ctx.catalog.lock();
        art_upsert(
            &cat,
            &ArtifactRow {
                id: id.to_string(),
                abs_path: abs_path.to_path_buf(),
                kind: "tracker".to_string(),
                status: "active".to_string(),
                title: Some("Ledger".to_string()),
                owners: vec![],
                tags: vec![],
                topic: None,
                time_scope: None,
                source: None,
                created_at: now,
                updated_at: now,
                file_mtime: now,
                file_sha256: "x".to_string(),
                confidence: 1.0,
            },
        )
        .unwrap();
    }

    /// `docs/issues/archive/2026-11-05-append-entry-worktree-override-bypasses-main-only-rule.md`.
    ///
    /// `prose_allocation_is_refused_from_a_worktree` covers a caller that names the
    /// MAIN row. A caller that names the worktree's own SHADOW of that ledger (the
    /// `artifact_id` an earlier write returned) passed the same guard, because a row
    /// under the worktree root is not a "main checkout artifact" — and the allocator
    /// then ran against the shadow's id, missing main's reservation: the collision the
    /// guard's own comment describes.
    #[tokio::test]
    async fn prose_allocation_is_refused_on_a_worktree_shadow_of_a_main_ledger() {
        use crate::librarian::ids;

        let (_dir, ctx, main_abs, wt_abs) = worktree_prose_fixture();
        let main_id = ids::artifact_id_from_abs(&main_abs);
        catalogue_ledger(&ctx, &main_id, &main_abs);

        // Fork main's ledger into the worktree overlay, exactly as any worktree write
        // to the main row does.
        let shadow_id = {
            let mut cat = ctx.catalog.lock();
            crate::librarian::tools::worktree::resolve_write_target(&mut cat, &ctx, &main_id)
                .unwrap()
        };
        assert_ne!(shadow_id, main_id, "the fork must have produced a shadow");
        assert_eq!(
            artifact::get(&ctx.catalog.lock(), &shadow_id)
                .unwrap()
                .unwrap()
                .abs_path,
            wt_abs
        );
        let before = std::fs::read_to_string(&wt_abs).unwrap();

        let err = call(
            &ctx,
            json!({
                "id": shadow_id, "id_prefix": "HY",
                "title": "from the shadow", "body": "b", "anchor_heading": "# Ledger"
            }),
        )
        .await
        .unwrap_err();
        assert!(err.downcast_ref::<LibrarianRecoverableError>().is_some());
        assert!(
            err.to_string().contains("worktree"),
            "expected the worktree guard, got: {err}"
        );

        // Writes nothing: no section, no high-water mark, no extra artifact row.
        assert_eq!(
            std::fs::read_to_string(&wt_abs).unwrap(),
            before,
            "a refused call must leave the shadow file untouched"
        );
        let artifacts: i64 = ctx
            .catalog
            .lock()
            .conn
            .query_row("SELECT COUNT(*) FROM artifact", [], |r| r.get(0))
            .unwrap();
        assert_eq!(artifacts, 2, "main row + the one shadow, nothing new");
    }

    /// Control for the test above: a ledger BORN in the worktree has no catalog lineage (no
    /// `worktree_of` link, no `worktree_fork` event), so the guard has no record of a main
    /// row it shadows, and it must keep allocating. (The fixture writes the same ledger file
    /// under both roots, so a main twin exists on disk; only the catalog says it is not a fork.)
    #[tokio::test]
    async fn prose_allocation_is_allowed_on_a_worktree_born_ledger() {
        use crate::librarian::ids;

        let (_dir, ctx, _main_abs, wt_abs) = worktree_prose_fixture();
        let wt_id = ids::artifact_id_from_abs(&wt_abs);
        catalogue_ledger(&ctx, &wt_id, &wt_abs);

        let out = call(
            &ctx,
            json!({
                "id": wt_id, "id_prefix": "HY",
                "title": "born here", "body": "b", "anchor_heading": "# Ledger"
            }),
        )
        .await
        .unwrap();
        assert_eq!(out["id"], "HY-11");
    }

    /// Fork main's ledger into the worktree overlay and return `(ctx, main_id, shadow_id)`,
    /// with `ctx` already holding the shadow. Shared by the residual-case probes below.
    fn forked_shadow() -> (tempfile::TempDir, ToolContext, String, String) {
        use crate::librarian::ids;

        let (dir, ctx, main_abs, _wt_abs) = worktree_prose_fixture();
        let main_id = ids::artifact_id_from_abs(&main_abs);
        catalogue_ledger(&ctx, &main_id, &main_abs);
        let shadow_id = {
            let mut cat = ctx.catalog.lock();
            crate::librarian::tools::worktree::resolve_write_target(&mut cat, &ctx, &main_id)
                .unwrap()
        };
        assert_ne!(shadow_id, main_id, "the fork must have produced a shadow");
        (dir, ctx, main_id, shadow_id)
    }

    /// `docs/issues/2026-11-08-is-worktree-shadow-guard-covers-worktree-sessions-only.md`,
    /// case (ii): a call with no current project names the worktree shadow. The worktree
    /// guard sits inside `if let Some(cp)`, so it cannot catch this call.
    #[tokio::test]
    async fn prose_allocation_is_refused_on_a_shadow_with_no_current_project() {
        let (_dir, mut ctx, _main_id, shadow_id) = forked_shadow();
        ctx.current_project = None;
        let out = call(
            &ctx,
            json!({
                "id": shadow_id, "id_prefix": "HY",
                "title": "no project", "body": "b", "anchor_heading": "# Ledger"
            }),
        )
        .await;
        let err = out.expect_err("allocated on a worktree shadow");
        assert!(err.downcast_ref::<LibrarianRecoverableError>().is_some());
        assert!(
            err.to_string().contains("worktree"),
            "expected the shadow guard, got: {err}"
        );
    }

    /// Same bug, case (i): a main-checkout session (`main_root: None`) names the worktree
    /// shadow.
    #[tokio::test]
    async fn prose_allocation_is_refused_on_a_shadow_from_a_main_checkout_session() {
        use crate::librarian::current_project::CurrentProject;
        use std::sync::Arc;

        let (dir, mut ctx, _main_id, shadow_id) = forked_shadow();
        let main_root = dir.path().join("repo");
        ctx.current_project = Some(Arc::new(CurrentProject {
            abs_path: main_root.clone(),
            git_root: main_root,
            main_root: None,
            umbrella: None,
        }));
        let out = call(
            &ctx,
            json!({
                "id": shadow_id, "id_prefix": "HY",
                "title": "from main", "body": "b", "anchor_heading": "# Ledger"
            }),
        )
        .await;
        let err = out.expect_err("allocated on a worktree shadow");
        assert!(err.downcast_ref::<LibrarianRecoverableError>().is_some());
        assert!(
            err.to_string().contains("worktree"),
            "expected the shadow guard, got: {err}"
        );
    }

    /// Same bug, case (iii): a session in worktree A names the shadow that worktree B forked,
    /// where B lies OUTSIDE `main_root` (a sibling directory, like `~/.codex/worktrees/...`).
    /// B's shadow is not under `main_root`, so `is_main_checkout_artifact` is false, and it
    /// is not under A's root, so the session-bound shadow test is false too.
    #[tokio::test]
    async fn prose_allocation_is_refused_on_another_worktrees_shadow_outside_main_root() {
        use crate::librarian::current_project::CurrentProject;
        use crate::librarian::ids;
        use std::sync::Arc;

        let (dir, mut ctx, main_abs, _wt_abs) = worktree_prose_fixture();
        let main_root = dir.path().join("repo");
        let main_id = ids::artifact_id_from_abs(&main_abs);
        catalogue_ledger(&ctx, &main_id, &main_abs);

        // Worktree B, outside `main_root`, forks main's ledger.
        let wt_b = dir.path().join("wt-b");
        std::fs::create_dir_all(wt_b.join("docs/trackers")).unwrap();
        std::fs::copy(&main_abs, wt_b.join("docs/trackers/ledger.md")).unwrap();
        ctx.current_project = Some(Arc::new(CurrentProject {
            abs_path: wt_b.clone(),
            git_root: wt_b.clone(),
            main_root: Some(main_root.clone()),
            umbrella: None,
        }));
        let shadow_id = {
            let mut cat = ctx.catalog.lock();
            crate::librarian::tools::worktree::resolve_write_target(&mut cat, &ctx, &main_id)
                .unwrap()
        };
        assert_ne!(shadow_id, main_id, "the fork must have produced a shadow");
        let shadow_abs = artifact::get(&ctx.catalog.lock(), &shadow_id)
            .unwrap()
            .unwrap()
            .abs_path;
        assert!(
            shadow_abs.starts_with(&wt_b) && !shadow_abs.starts_with(&main_root),
            "B's shadow must lie outside main_root: {shadow_abs:?}"
        );

        // A session in worktree A (also outside `main_root`) names B's shadow.
        let wt_a = dir.path().join("wt-a");
        std::fs::create_dir_all(&wt_a).unwrap();
        ctx.current_project = Some(Arc::new(CurrentProject {
            abs_path: wt_a.clone(),
            git_root: wt_a,
            main_root: Some(main_root),
            umbrella: None,
        }));
        let out = call(
            &ctx,
            json!({
                "id": shadow_id, "id_prefix": "HY",
                "title": "from worktree A", "body": "b", "anchor_heading": "# Ledger"
            }),
        )
        .await;
        let err = out.expect_err("allocated on another worktree's shadow");
        assert!(err.downcast_ref::<LibrarianRecoverableError>().is_some());
        assert!(
            err.to_string().contains("worktree"),
            "expected the shadow guard, got: {err}"
        );
    }

    /// Prose allocation on `wt_id` must be refused by the worktree guard and leave the
    /// file untouched. Shared by the two single-record shadow tests below.
    async fn assert_prose_allocation_refused_as_shadow(
        ctx: &ToolContext,
        wt_id: &str,
        wt_abs: &std::path::Path,
    ) {
        let before = std::fs::read_to_string(wt_abs).unwrap();
        let err = call(
            ctx,
            json!({
                "id": wt_id, "id_prefix": "HY",
                "title": "from the shadow", "body": "b", "anchor_heading": "# Ledger"
            }),
        )
        .await
        .unwrap_err();
        assert!(err.downcast_ref::<LibrarianRecoverableError>().is_some());
        assert!(
            err.to_string().contains("worktree"),
            "expected the worktree guard, got: {err}"
        );
        assert_eq!(
            std::fs::read_to_string(wt_abs).unwrap(),
            before,
            "a refused call must leave the shadow file untouched"
        );
    }

    /// `is_worktree_shadow`'s LINEAGE half alone: a row under the worktree root that the
    /// catalog records with a `worktree_of` link and NO `worktree_fork` event (the legacy
    /// shape `merge_worktree`'s tests build) is still a shadow. Deleting the link check
    /// leaves the event check, which sees nothing here, so this fails only if the link
    /// half is gone.
    #[tokio::test]
    async fn prose_allocation_is_refused_on_a_lineage_only_worktree_shadow() {
        use crate::librarian::catalog::links;
        use crate::librarian::ids;

        let (_dir, ctx, main_abs, wt_abs) = worktree_prose_fixture();
        let main_id = ids::artifact_id_from_abs(&main_abs);
        let wt_id = ids::artifact_id_from_abs(&wt_abs);
        catalogue_ledger(&ctx, &main_id, &main_abs);
        catalogue_ledger(&ctx, &wt_id, &wt_abs);
        links::insert(
            &ctx.catalog.lock(),
            &links::LinkRow {
                src_id: wt_id.clone(),
                dst_id: main_id,
                rel: crate::librarian::tools::worktree::LINEAGE_REL.to_string(),
                created_at: 0,
            },
        )
        .unwrap();
        let fork_events: i64 = ctx
            .catalog
            .lock()
            .conn
            .query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0))
            .unwrap();
        assert_eq!(fork_events, 0, "precondition: no event of any kind");

        assert_prose_allocation_refused_as_shadow(&ctx, &wt_id, &wt_abs).await;
    }

    /// `is_worktree_shadow`'s EVENT half alone: a row under the worktree root with a
    /// `worktree_fork` event and NO `worktree_of` link is still a shadow. Replacing the
    /// event count's verdict with `false` leaves the link check, which sees nothing here.
    #[tokio::test]
    async fn prose_allocation_is_refused_on_an_event_only_worktree_shadow() {
        use crate::librarian::catalog::events;
        use crate::librarian::ids;

        let (_dir, ctx, _main_abs, wt_abs) = worktree_prose_fixture();
        let wt_id = ids::artifact_id_from_abs(&wt_abs);
        catalogue_ledger(&ctx, &wt_id, &wt_abs);
        events::insert(
            &ctx.catalog.lock(),
            &events::EventRow {
                id: ulid::Ulid::new().to_string(),
                artifact_id: wt_id.clone(),
                kind: crate::librarian::tools::worktree::FORK_EVENT_KIND.to_string(),
                payload: "{}".to_string(),
                anchor_commit: None,
                head_commit: None,
                author: Some("worktree-overlay".to_string()),
                created_at: 0,
            },
        )
        .unwrap();
        let links: i64 = ctx
            .catalog
            .lock()
            .conn
            .query_row("SELECT COUNT(*) FROM artifact_link", [], |r| r.get(0))
            .unwrap();
        assert_eq!(links, 0, "precondition: no lineage link");

        assert_prose_allocation_refused_as_shadow(&ctx, &wt_id, &wt_abs).await;
    }

    #[tokio::test]
    async fn append_with_cites_writes_entry_cite_and_not_artifact_link() {
        let dir = tempfile::tempdir().unwrap();
        // A repository: the cite's grammar text is named against the ledger's git root.
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        let ctx = mk_ctx();
        // an augmented tracker with entry_collection "failures" and a real file
        let path = seed_on_disk(&ctx, "a000000000000001", dir.path());
        seed_on_disk(&ctx, "a000000000000002", dir.path());
        let out = call(
            &ctx,
            with_section(json!({
                "id": "a000000000000001", "entry_collection": "failures", "id_prefix": "F",
                "entry": {"status": "fail"}, "cites": ["art2.md"]
            })),
        )
        .await
        .unwrap();
        assert_eq!(out["id"], "F-1");
        assert_eq!(
            out["cites"],
            json!(["[[art2]]"]),
            "the response names the grammar text written"
        );
        assert!(out.get("key_note").is_none(), "{out}");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("prose\n\n**Cites:** [[art2]]\n"), "{text}");
        let cat = ctx.catalog.lock();
        // slug minted on art1; one entry_cite row; zero artifact_link rows.
        let slug: String = cat
            .conn
            .query_row(
                "SELECT slug FROM artifact WHERE id='a000000000000001'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let ec = crate::librarian::catalog::entry_cite::outgoing(&cat, &slug).unwrap();
        assert_eq!(ec.len(), 1);
        assert_eq!(ec[0].dst_ref, "a000000000000002");
        let al: i64 = cat
            .conn
            .query_row("SELECT COUNT(*) FROM artifact_link", [], |r| r.get(0))
            .unwrap();
        assert_eq!(al, 0, "cites must not touch artifact_link");
    }
    // mutation: skip `with_cites` in `append_entry` → the `**Cites:**` assertion is red.

    #[tokio::test]
    async fn append_with_unresolvable_cite_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        let ctx = mk_ctx();
        let path = seed_on_disk(&ctx, "a000000000000001", dir.path());
        let before = std::fs::read_to_string(&path).unwrap();
        let err = call(
            &ctx,
            with_section(json!({
                "id": "a000000000000001", "entry_collection": "failures", "id_prefix": "F",
                "entry": {"status": "fail"}, "cites": ["no-such-target"]
            })),
        )
        .await
        .unwrap_err();
        assert!(err.downcast_ref::<LibrarianRecoverableError>().is_some());
        let cat = ctx.catalog.lock();
        // atomic: entry NOT appended.
        let aug = augmentation::get(&cat, "a000000000000001")
            .unwrap()
            .unwrap();
        assert!(
            !aug.params.contains("F-1"),
            "entry must not be written when a cite is bad"
        );
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            before,
            "nor may the section or the mark reach the file for a refused cite"
        );
    }
    /// A ledger whose own file name is not a canonical key still takes the entry, and the tool
    /// response says so by file name.
    #[tokio::test]
    async fn the_response_carries_a_key_note_when_the_ledger_name_is_not_a_key() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        let ctx = mk_ctx();
        seed_with_body(
            &ctx,
            "a000000000000001",
            &dir.path().join("Ledger_One.md"),
            "# Ledger\n",
            &[],
        );

        let out = call(
            &ctx,
            with_section(json!({
                "id": "a000000000000001", "entry_collection": "failures", "id_prefix": "F",
                "entry": {"status": "fail"}
            })),
        )
        .await
        .unwrap();

        assert_eq!(out["id"], "F-1");
        let note = out["key_note"]
            .as_str()
            .expect("the response carries a key_note");
        assert!(note.contains("Ledger_One.md"), "{note}");
        assert!(out.get("cites").is_none(), "no cites were given: {out}");
    }

    // mutation: drop the `out["key_note"]` assignment in `call` → `expect` panics.

    /// The prose branch of the tool returns the same note by file name. Without `.git` at the
    /// root the ledger has no git root to judge the name against, so the first half runs in a
    /// repository, and a ledger whose name is a key gets no note.
    #[tokio::test]
    async fn the_prose_response_carries_a_key_note_when_the_ledger_name_is_not_a_key() {
        for (name, expect_note) in [("Ledger_One.md", true), ("ledger-one.md", false)] {
            let dir = tempfile::tempdir().unwrap();
            std::fs::create_dir_all(dir.path().join(".git")).unwrap();
            let md = dir.path().join(name);
            std::fs::write(
                &md,
                "---\nkind: tracker\nentry_prefix: R\n---\n\n# Ledger\n\n## Template\n",
            )
            .unwrap();
            let ctx = mk_ctx();
            seed_prose(&ctx, "a000000000000001", &md);

            let out = call(
                &ctx,
                json!({"id": "a000000000000001", "id_prefix": "R", "anchor_heading": "## Template",
                       "title": "t", "body": "b"}),
            )
            .await
            .unwrap();

            assert_eq!(out["id"], "R-1", "{name}: {out}");
            if expect_note {
                let note = out["key_note"]
                    .as_str()
                    .expect("the prose response carries a key_note");
                assert!(note.contains(name), "{note}");
            } else {
                assert!(out.get("key_note").is_none(), "{name}: {out}");
            }
        }
    }
    // mutation: drop the `out["key_note"]` assignment in the prose branch of `call` → `expect`
    // panics.

    /// A context rooted at `root` (a git root), for a call that appends and then scans.
    fn scan_ctx(root: &std::path::Path) -> ToolContext {
        use crate::librarian::current_project::CurrentProject;
        use crate::librarian::workspace::Root;
        TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_root(Root {
                name: "r".into(),
                path: root.to_path_buf(),
            })
            .with_current_project(std::sync::Arc::new(CurrentProject {
                abs_path: root.to_path_buf(),
                git_root: root.to_path_buf(),
                main_root: None,
                umbrella: None,
            }))
            .build()
    }

    /// A target document at `path` holding `text`, with `slug`, whose params carry entry `F-3`.
    fn seed_target(ctx: &ToolContext, id: &str, slug: &str, path: &std::path::Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
        seed(ctx, id);
        let cat = ctx.catalog.lock();
        cat.conn
            .execute(
                "UPDATE artifact SET abs_path = ?1, slug = ?2 WHERE id = ?3",
                rusqlite::params![path.to_str().unwrap(), slug, id],
            )
            .unwrap();
        cat.conn
            .execute(
                "UPDATE artifact_augmentation SET params = ?1 WHERE artifact_id = ?2",
                rusqlite::params![r#"{"failures":[{"id":"F-3"}]}"#, id],
            )
            .unwrap();
    }

    /// `(dst_ref, origin)` of every `entry_cite` row whose source entry is `local`.
    fn rows_for(ctx: &ToolContext, local: &str) -> Vec<(String, String)> {
        let cat = ctx.catalog.lock();
        let mut stmt = cat
            .conn
            .prepare(
                "SELECT dst_ref, origin FROM entry_cite WHERE src_local = ?1 \
                 ORDER BY dst_ref, origin",
            )
            .unwrap();
        stmt.query_map([local], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    /// The old scanner beside the write row: it reads `target:F-3` inside `[[target:F-3]]` and
    /// derives the same `<slug>:F-3` the write row holds, and `entry_cite`'s key leaves `origin`
    /// out, so its insert is ignored.
    #[tokio::test]
    async fn a_write_scan_after_a_cited_append_keeps_one_write_row() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("mine");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        let ctx = scan_ctx(&root);
        seed_on_disk(&ctx, "a000000000000001", &root);
        seed_target(
            &ctx,
            "a000000000000002",
            "target-slug",
            &root.join("target.md"),
            "## F-3 — t\n\nbody\n",
        );
        let out = call(
            &ctx,
            with_section(json!({
                "id": "a000000000000001", "entry_collection": "failures", "id_prefix": "F",
                "entry": {}, "cites": ["target-slug:F-3"]
            })),
        )
        .await
        .unwrap();
        assert_eq!(out["cites"], json!(["[[target:F-3]]"]));
        let new_id = out["id"].as_str().unwrap().to_string();

        let scan = crate::librarian::tools::link_scan::call(&ctx, json!({ "write": true }))
            .await
            .unwrap();

        assert_eq!(
            scan["counts"]["entry_edges"]["skipped_existing"],
            json!(1),
            "{scan:#}"
        );
        assert_eq!(
            scan["counts"]["entry_edges"]["written"],
            json!(0),
            "{scan:#}"
        );
        assert_eq!(
            rows_for(&ctx, &new_id),
            vec![("target-slug:F-3".to_string(), "write".to_string())]
        );
    }
    // mutation: insert the write row with dst_ref `target:F-3` (key, not slug) → written 1.

    /// A cite into ANOTHER repository is written `[[foreign/key:F-3]]`, and the old scanner
    /// still reads `key:F-3` out of it and looks `key` up as a file STEM of the repository it
    /// scans. With no such file there it reports a cross-repository reference and makes no edge.
    #[tokio::test]
    async fn a_write_scan_of_a_cross_repository_cite_makes_no_edge_when_no_local_file_has_the_stem()
    {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("mine");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        let ctx = scan_ctx(&root);
        seed_on_disk(&ctx, "a000000000000001", &root);
        let (foreign, new_id) = cross_repository_append(&ctx, tmp.path()).await;
        assert!(foreign.join("docs/xtarget.md").exists());

        let scan = crate::librarian::tools::link_scan::call(&ctx, json!({ "write": true }))
            .await
            .unwrap();

        assert_eq!(
            scan["counts"]["entry_edges"]["written"],
            json!(0),
            "{scan:#}"
        );
        assert_eq!(
            rows_for(&ctx, &new_id),
            vec![("xslug:F-3".to_string(), "write".to_string())],
            "only the write row"
        );
    }

    /// `[[foreign/key:F-3]]` names a document of another repository. When the repository being
    /// scanned holds a DIFFERENT file whose stem equals the foreign key and that file defines the
    /// token, the old scanner must still make no edge to it: the write row alone points at the cited
    /// foreign document.
    #[tokio::test]
    async fn a_write_scan_of_a_cross_repository_cite_makes_no_edge_to_a_local_file_that_shares_the_stem(
    ) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("mine");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        let ctx = scan_ctx(&root);
        seed_on_disk(&ctx, "a000000000000001", &root);
        seed_target(
            &ctx,
            "art3",
            "local-namesake",
            &root.join("docs/xtarget.md"),
            "## F-3 — a different entry\n",
        );
        let (_foreign, new_id) = cross_repository_append(&ctx, tmp.path()).await;

        let scan = crate::librarian::tools::link_scan::call(&ctx, json!({ "write": true }))
            .await
            .unwrap();

        assert_eq!(
            scan["counts"]["entry_edges"]["written"],
            json!(0),
            "{scan:#}"
        );
        assert_eq!(
            rows_for(&ctx, &new_id),
            vec![("xslug:F-3".to_string(), "write".to_string())],
            "the scan must not edge to the local namesake of the foreign key"
        );
    }

    /// Appends to `art1` an entry that cites `F-3` of `xtarget.md` in a committed-name
    /// repository `foreign` (slug `xslug`) beside the ledger's repository; returns that
    /// repository's root and the new entry's id.
    async fn cross_repository_append(
        ctx: &ToolContext,
        base: &std::path::Path,
    ) -> (std::path::PathBuf, String) {
        let foreign = base.join("foreign");
        std::fs::create_dir_all(foreign.join(".git")).unwrap();
        std::fs::create_dir_all(foreign.join(".codescout")).unwrap();
        std::fs::write(
            foreign.join(".codescout/repo.toml"),
            "name = \"foreign-repo\"\n",
        )
        .unwrap();
        seed_target(
            ctx,
            "a000000000000002",
            "xslug",
            &foreign.join("docs/xtarget.md"),
            "## F-3 — t\n",
        );
        let out = call(
            ctx,
            with_section(json!({
                "id": "a000000000000001", "entry_collection": "failures", "id_prefix": "F",
                "entry": {}, "cites": ["xslug:F-3"]
            })),
        )
        .await
        .unwrap();
        assert_eq!(out["cites"], json!(["[[foreign-repo/xtarget:F-3]]"]));
        (foreign, out["id"].as_str().unwrap().to_string())
    }

    #[tokio::test]
    async fn append_with_cites_from_worktree_is_refused() {
        let ctx = crate::librarian::tools::worktree::test_support::wt_ctx(
            Catalog::open_in_memory().unwrap(),
        );
        let main_id = {
            let c = ctx.catalog.lock();
            crate::librarian::tools::worktree::test_support::seed_main_tracker(&c)
        };
        // Cite the main tracker's own id — resolvable via the 16-hex branch, so
        // WITHOUT the worktree guard this append would succeed. This makes the
        // guard the only possible source of the error (discriminating test).
        let err = call(
            &ctx,
            json!({
                "id": main_id, "entry_collection": "items", "id_prefix": "F",
                "entry": {"t": "x"}, "cites": [main_id.clone()],
                "title": "t", "body": "b", "anchor_heading": "## Template for new entries"
            }),
        )
        .await
        .unwrap_err();
        assert!(err.downcast_ref::<LibrarianRecoverableError>().is_some());
        assert!(
            err.to_string().contains("not supported from a worktree")
                && format!("{err:#}").contains("workspace="),
            "expected the shared worktree refusal, got: {err:#}"
        );
        let c = ctx.catalog.lock();
        let n: i64 = c
            .conn
            .query_row("SELECT COUNT(*) FROM entry_cite", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            n, 0,
            "guard must refuse before any entry_cite row is written"
        );
        // 2026-07-17 regression: the refusal used to fire AFTER
        // resolve_write_target had already forked and committed a shadow row
        // for the worktree — the entry write is atomic, but the shadow fork
        // wasn't gated on it. Assert the guard now refuses BEFORE any shadow
        // materializes at all: exactly the one seeded main artifact, no
        // worktree_fork event, no worktree_of lineage link.
        let n_artifacts: i64 = c
            .conn
            .query_row("SELECT COUNT(*) FROM artifact", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            n_artifacts, 1,
            "guard must refuse before resolve_write_target forks a shadow artifact row"
        );
        let n_fork_events: i64 = c
            .conn
            .query_row(
                "SELECT COUNT(*) FROM events WHERE kind = 'worktree_fork'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            n_fork_events, 0,
            "guard must refuse before resolve_write_target emits a worktree_fork event"
        );
        let n_lineage_links: i64 = c
            .conn
            .query_row(
                "SELECT COUNT(*) FROM artifact_link WHERE rel = 'worktree_of'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            n_lineage_links, 0,
            "guard must refuse before resolve_write_target inserts a worktree_of lineage link"
        );
    }

    fn commit_all(repo: &git2::Repository, msg: &str) {
        let mut idx = repo.index().unwrap();
        idx.add_all(["*"].iter(), git2::IndexAddOption::DEFAULT, None)
            .unwrap();
        idx.write().unwrap();
        let tree = repo.find_tree(idx.write_tree().unwrap()).unwrap();
        let sig = git2::Signature::now("t", "t@e").unwrap();
        let parents: Vec<git2::Commit> = repo
            .head()
            .ok()
            .and_then(|h| h.peel_to_commit().ok())
            .into_iter()
            .collect();
        let refs: Vec<&git2::Commit> = parents.iter().collect();
        repo.commit(Some("HEAD"), &sig, &sig, msg, &tree, &refs)
            .unwrap();
    }

    fn commit_path(root: &std::path::Path, rel: &str, msg: &str) {
        let repo = git2::Repository::open(root).unwrap();
        let mut idx = repo.index().unwrap();
        idx.add_path(std::path::Path::new(rel)).unwrap();
        idx.write().unwrap();
        let tree = repo.find_tree(idx.write_tree().unwrap()).unwrap();
        let sig = git2::Signature::now("t", "t@e").unwrap();
        let parents: Vec<git2::Commit> = repo
            .head()
            .ok()
            .and_then(|h| h.peel_to_commit().ok())
            .into_iter()
            .collect();
        let refs: Vec<&git2::Commit> = parents.iter().collect();
        repo.commit(Some("HEAD"), &sig, &sig, msg, &tree, &refs)
            .unwrap();
    }

    /// Bare origin + a clone whose branch tracks it, both holding `ledger.md`, `other.md`,
    /// and a nested `docs/trackers/ledger.md`. TWO repos is the load-bearing detail: with
    /// one, the per-file and per-branch implementations are indistinguishable and both
    /// pass. The NESTED ledger is equally load-bearing: with only a top-level `ledger.md`,
    /// a ledger's basename and its repo-relative path are the same string, so an
    /// implementation that keys off `file_name()` instead of the real repo-relative path
    /// is indistinguishable from the correct one. A real ledger always lives under
    /// `docs/trackers/*.md` or similar, never at the repo root.
    fn repo_with_upstream() -> (tempfile::TempDir, std::path::PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let origin = tmp.path().join("origin.git");
        git2::Repository::init_bare(&origin).unwrap();

        let work = tmp.path().join("work");
        let repo = git2::Repository::init(&work).unwrap();
        std::fs::write(work.join("ledger.md"), "base").unwrap();
        std::fs::write(work.join("other.md"), "base").unwrap();
        std::fs::create_dir_all(work.join("docs/trackers")).unwrap();
        std::fs::write(work.join("docs/trackers/ledger.md"), "base").unwrap();
        commit_all(&repo, "base");

        repo.remote("origin", origin.to_str().unwrap()).unwrap();
        let head = repo.head().unwrap();
        let branch_name = head.shorthand().unwrap().to_string();
        repo.find_remote("origin")
            .unwrap()
            .push(
                &[&format!(
                    "refs/heads/{branch_name}:refs/heads/{branch_name}"
                )],
                None,
            )
            .unwrap();
        let mut branch = repo
            .find_branch(&branch_name, git2::BranchType::Local)
            .unwrap();
        branch
            .set_upstream(Some(&format!("origin/{branch_name}")))
            .unwrap();
        (tmp, work)
    }
    /// THE REGRESSION TEST FOR "ALLOCATE OPTIMISTICALLY." Until 2026-09-11 this exact
    /// fixture (a ledger with an unpushed commit touching it) refused with "push this
    /// ledger's commits, then allocate" — a remedy no session may perform unasked. The
    /// check that produced that refusal is gone; the collision it guarded against is now
    /// caught at `pre-push`, on the merge commit that would actually publish it, not here.
    /// docs/issues/archive/2026-09-10-append-entry-refuses-on-unpushed-commits-with-a-remedy-no-session-may-perform.md
    #[tokio::test]
    async fn allocation_succeeds_while_the_ledger_has_unpushed_commits() {
        let (tmp, work) = repo_with_upstream();
        let ledger = work.join("ledger.md");
        std::fs::write(&ledger, "---\nentry_prefix: R\n---\n\n# L\n\n## R-1 — a\n").unwrap();
        commit_path(&work, "ledger.md", "add ledger, deliberately left unpushed");

        let ctx = mk_ctx();
        seed_prose(&ctx, "1ed0000000000000", &ledger);

        let result = call(
            &ctx,
            json!({
                "id": "1ed0000000000000", "id_prefix": "R",
                "anchor_heading": "## L", "title": "t", "body": "b"
            }),
        )
        .await
        .unwrap();

        assert_eq!(
            result["id"], "R-2",
            "allocation must succeed against a ledger with unpushed commits touching it, \
             not refuse and name an unperformable remedy"
        );
        let _ = tmp;
    }

    /// REACHABILITY. `allocate_entry_id` gaining the capability is not the same as a
    /// caller being able to use it — a feature registered nowhere carries a passing
    /// suite and cannot be reached (`IC-3`, and CLAUDE.md § Testing Discipline names
    /// two tools that shipped in exactly that state for months).
    ///
    /// This is the only test that fails if the tool's `Args` never learn the fields,
    /// because `Args` has no `deny_unknown_fields`: a caller passing `index_row`
    /// today gets no error and no row, which is a silent drop rather than a refusal.
    #[tokio::test]
    async fn the_tool_writes_the_index_row_in_the_same_call() {
        let (tmp, work) = repo_with_upstream();
        let ledger = work.join("ledger.md");
        std::fs::write(
            &ledger,
            "---\nentry_prefix: R\n---\n\n| ID |\n|----|\n| R-1 |\n\n## L\n\n## R-1 — a\n",
        )
        .unwrap();
        let ctx = mk_ctx();
        seed_prose(&ctx, "1ed0000000000000", &ledger);

        let out = call(
            &ctx,
            json!({
                "id": "1ed0000000000000", "id_prefix": "R",
                "anchor_heading": "## L", "title": "t", "body": "b",
                "index_row": "| {id} |", "index_after_line": "|----|"
            }),
        )
        .await
        .unwrap();
        assert_eq!(out["id"], "R-2");

        let text = std::fs::read_to_string(&ledger).unwrap();
        assert!(text.contains("## R-2 — t"), "the section must land: {text}");
        assert!(
            text.contains("| R-2 |"),
            "the row must land in the SAME call — this is the whole feature: {text}"
        );
        let _ = tmp;
    }

    /// The PARAMS-path twin of `the_tool_writes_the_index_row_in_the_same_call`, and the
    /// discriminating test for
    /// `docs/issues/archive/2026-09-12-append-entry-drops-section-and-index-row-on-the-params-path.md`.
    ///
    /// **Asserts against the FILE, never against the response.** The response carries an
    /// allocated id whether or not anything was written — that IS the defect being fixed:
    /// the call returned `Ok` with an id, no section, no row and no diagnostic. A test that
    /// asserts on `result["id"]` passes under the mutation it exists to catch while feeling
    /// like a test of the write, which is the shape that let this ship.
    ///
    /// The `snapshot_missing` assertion is the second half and is not decoration. That list
    /// is derived from a body read taken BEFORE the write, so left alone it names the id
    /// whose row this very call just added — asking the caller to do by hand the exact
    /// thing that was just done for them. That is this bug re-appearing one field over.
    #[tokio::test]
    async fn a_params_append_writes_its_section_and_index_row_in_the_same_call() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("queue.md");
        let ctx = mk_ctx();
        seed_with_body(
            &ctx,
            "a000000000000001",
            &path,
            "# Q\n\n| ID |\n|----|\n| F-1 |\n\n## Template\n",
            &["F-1"],
        );

        let result = call(
            &ctx,
            json!({"id": "a000000000000001", "entry_collection": "failures",
                   "id_prefix": "F", "entry": {"status": "fail"},
                   "anchor_heading": "## Template", "title": "t", "body": "b",
                   "index_row": "| {id} |", "index_after_line": "|----|"}),
        )
        .await
        .unwrap();
        assert_eq!(result["id"], "F-2");

        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("## F-2 — t"),
            "the section must land on the PARAMS path too — an id with no heading defines \
             no citable token: {text}"
        );
        assert!(
            text.contains("| F-2 |"),
            "the index row must land in the SAME call; a second call is the capture window \
             this closes: {text}"
        );
        assert_eq!(
            result["section_written"], true,
            "the caller must be told the server wrote the section, or the hint sends them \
             to write it again: {result}"
        );
        let missing: Vec<String> =
            serde_json::from_value(result["snapshot_missing"].clone()).unwrap_or_default();
        assert!(
            !missing.contains(&"F-2".to_string()),
            "`snapshot_missing` is derived from a body read taken BEFORE the write, so it \
             must not ask for the row this call just added: {missing:?}"
        );
    }
    /// A retry of a call that failed after its section reached disk. The oracle is the FILE
    /// (one section, not two) and the response's own words: `adopted` is present only when set,
    /// and the `next_step` must not describe an adoption as a write.
    #[tokio::test]
    async fn an_adopted_params_retry_says_the_section_was_already_in_the_file() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("queue.md");
        let ctx = mk_ctx();
        seed_with_body(
            &ctx,
            "a000000000000001",
            &path,
            "# Q\n\n## F-1 — t\n\n**Valid:** dated 2026-01-01\n\nb\n\n## Template\n",
            &[],
        );
        let args = || {
            json!({"id": "a000000000000001", "entry_collection": "failures",
                   "id_prefix": "F", "entry": {"status": "fail"},
                   "anchor_heading": "## Template", "title": "t", "body": "b"})
        };

        let result = call(&ctx, args()).await.unwrap();

        assert_eq!(result["id"], "F-1");
        assert_eq!(result["adopted"], true, "{result}");
        assert_eq!(result["section_written"], true, "{result}");
        let step = result["next_step"].as_str().unwrap();
        assert!(
            step.contains("already in the file")
                && step.contains("no second section was written")
                && !step.contains("nothing new was written"),
            "an adoption may still raise the mark, so it must not claim it wrote nothing: {step}"
        );
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.matches("## F-").count(), 1, "{text}");

        // The same call again is no longer an adoption: params now record F-1.
        let again = call(&ctx, args()).await.unwrap();
        assert_eq!(again["id"], "F-2");
        assert!(
            again.get("adopted").is_none() && again.get("next_step").is_none(),
            "`adopted` is present only when set: {again}"
        );
    }
    // mutation: never set `out["adopted"]` / `out["next_step"]` on the params path → the first
    // block red.

    #[tokio::test]
    async fn an_adopted_prose_retry_says_the_section_was_already_in_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let md = dir.path().join("ledger.md");
        std::fs::write(
            &md,
            "---\nkind: tracker\nentry_prefix: R\nentry_high_water_R: 1\n---\n\n# Ledger\n\n\
             ## R-1 — t\n\n**Valid:** dated 2026-01-01\n\nb\n\n## Template\n",
        )
        .unwrap();
        let ctx = mk_ctx();
        seed_prose(&ctx, "a000000000000001", &md);

        let result = call(
            &ctx,
            json!({"id": "a000000000000001", "id_prefix": "R", "anchor_heading": "## Template",
                   "title": "t", "body": "b"}),
        )
        .await
        .unwrap();

        assert_eq!(result["id"], "R-1");
        assert_eq!(result["adopted"], true, "{result}");
        assert_eq!(result["reserved"], false, "{result}");
        let step = result["next_step"].as_str().unwrap();
        assert!(
            step.contains("already in the file")
                && step.contains("no second section was written")
                && !step.contains("nothing new")
                && !step.contains("Wrote R-1")
                && !step.contains("Reserved R-1"),
            "an adoption is neither a write nor a reservation: {step}"
        );
        assert_eq!(
            std::fs::read_to_string(&md)
                .unwrap()
                .matches("## R-")
                .count(),
            1
        );
    }
    // mutation: drop the `outcome.adopted` arm of the prose `next_step` → "Wrote R-1" appears.

    /// The compaction note attributes an id to the committed mark ("the committed frontmatter mark
    /// alone accounts for this id"). An adopted id came from the section already in the file, so
    /// the note must not appear even when the mark leads the body and the reservation table.
    #[tokio::test]
    async fn an_adopted_prose_retry_never_attributes_its_id_to_the_committed_mark() {
        let dir = tempfile::tempdir().unwrap();
        let md = dir.path().join("ledger.md");
        std::fs::write(
            &md,
            "---\nkind: tracker\nentry_prefix: R\nentry_high_water_R: 5\n---\n\n# Ledger\n\n\
             ## R-1 — t\n\n**Valid:** dated 2026-01-01\n\nb\n\n## Template\n",
        )
        .unwrap();
        let ctx = mk_ctx();
        seed_prose(&ctx, "a000000000000001", &md);

        let result = call(
            &ctx,
            json!({"id": "a000000000000001", "id_prefix": "R", "anchor_heading": "## Template",
                   "title": "t", "body": "b"}),
        )
        .await
        .unwrap();

        assert_eq!(result["id"], "R-1");
        assert_eq!(result["adopted"], true, "{result}");
        assert_eq!(
            result["frontmatter_max"], 5,
            "the fixture must have the mark leading the body, or the note is not in play"
        );
        let step = result["next_step"].as_str().unwrap();
        assert!(
            !step.contains("accounts for this id"),
            "the adopted id is R-1, not a number the mark produced: {step}"
        );
    }
    // mutation: append `{compaction_note}` to the adopted arm of the prose `next_step` → the
    // "accounts for this id" assertion red.

    /// An adopted section adds no index row in this call, so `snapshot_missing` keeps naming the
    /// row the orphan never got: the retry must not claim a row it did not write.
    #[tokio::test]
    async fn an_adopted_retry_does_not_claim_an_index_row_it_did_not_write() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("queue.md");
        let ctx = mk_ctx();
        seed_with_body(
            &ctx,
            "a000000000000001",
            &path,
            "# Q\n\n| ID |\n| F-1 |\n| F-2 |\n| F-3 |\n\n## F-4 — t\n\n\
             **Valid:** dated 2026-01-01\n\nb\n\n## Template\n",
            &["F-1", "F-2", "F-3"],
        );

        let result = call(
            &ctx,
            json!({"id": "a000000000000001", "entry_collection": "failures",
                   "id_prefix": "F", "entry": {"status": "fail"},
                   "anchor_heading": "## Template", "title": "t", "body": "b",
                   "index_row": "| {id} |", "index_after_line": "| ID |"}),
        )
        .await
        .unwrap();

        assert_eq!(
            (result["id"].as_str(), result["adopted"].as_bool()),
            (Some("F-4"), Some(true))
        );
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            !text.contains("| F-4 |"),
            "an adoption writes nothing, so no row appears: {text}"
        );
        let missing: Vec<String> =
            serde_json::from_value(result["snapshot_missing"].clone()).unwrap_or_default();
        assert_eq!(missing, vec!["F-4".to_string()], "{result}");
    }
    // mutation: drop `&& !adopted` from the `snapshot_missing.retain` guard → `missing` is empty.

    /// The point of the whole `snapshot_anchor` mechanism: a caller passes `index_row`
    /// with NO `index_after_line`, and the row lands at the block's TAIL because the
    /// artifact declared where its block is.
    ///
    /// **Asserts on POSITION, not merely presence.** `text.contains("| F-2 |")` would
    /// pass with the row spliced under the header, which is the wrong end of a
    /// newest-last ledger and the exact mistake a caller naming the separator by hand
    /// makes. The index comparison against `| F-1 |` is what discriminates, and it is
    /// why this test cannot be collapsed into the `contains` style of its siblings.
    ///
    /// Fixture detail that is load-bearing: `## Template` after the table. It gives the
    /// walk a non-table line to stop at, so a locator that ran to EOF would still place
    /// the row correctly here and pass — without it this test is monotone under that
    /// mutation.
    #[tokio::test]
    async fn a_declared_snapshot_anchor_places_the_row_at_the_blocks_tail() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("queue.md");
        let ctx = mk_ctx();
        seed_with_body(
            &ctx,
            "a000000000000001",
            &path,
            "---\nkind: tracker\nsnapshot_anchor: '| ID |'\n---\n\n# Q\n\n| ID |\n|----|\n| F-1 |\n\n## Template\n",
            &["F-1"],
        );

        let result = call(
            &ctx,
            json!({"id": "a000000000000001", "entry_collection": "failures",
                   "id_prefix": "F", "entry": {"status": "fail"},
                   "anchor_heading": "## Template", "title": "t", "body": "b",
                   "index_row": "| {id} |"}),
        )
        .await
        .unwrap();
        assert_eq!(result["id"], "F-2");

        let text = std::fs::read_to_string(&path).unwrap();
        let f1 = text.find("| F-1 |").expect("the seeded row must survive");
        let f2 = text
            .find("| F-2 |")
            .unwrap_or_else(|| panic!("the row must land with no index_after_line: {text}"));
        assert!(
            f2 > f1,
            "the row must land AFTER the last existing row, not under the header: {text}"
        );
        assert_eq!(
            result["section_written"], true,
            "the section still lands on this path: {result}"
        );
    }

    /// The negative control, and the reason the mechanism does not quietly guess: an
    /// artifact that declares no `snapshot_anchor` is REFUSED by name, and the ledger is
    /// left byte-identical.
    ///
    /// Most trackers are this shape on purpose — measured 2026-09-13, only 3 of the 15
    /// codescout artifacts with a `render_template` render a table into the body at all
    /// — so this path is the common one, not an edge case.
    #[tokio::test]
    async fn an_undeclared_anchor_refuses_by_name_and_writes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("queue.md");
        let ctx = mk_ctx();
        let before = "---\nkind: tracker\n---\n\n# Q\n\n| ID |\n|----|\n| F-1 |\n\n## Template\n";
        seed_with_body(&ctx, "a000000000000001", &path, before, &["F-1"]);

        let err = call(
            &ctx,
            json!({"id": "a000000000000001", "entry_collection": "failures",
                   "id_prefix": "F", "entry": {"status": "fail"},
                   "anchor_heading": "## Template", "title": "t", "body": "b",
                   "index_row": "| {id} |"}),
        )
        .await
        .unwrap_err();
        let msg = format!("{err}");
        assert!(
            msg.contains("snapshot_anchor"),
            "the refusal must NAME the missing declaration, or the reader cannot act on \
             it: {msg}"
        );
        // Byte-identical: the abort happens before any write, so the promise the error
        // text makes ("nothing was written") is checked rather than trusted.
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            before,
            "a refused placement must leave the ledger untouched"
        );
    }

    /// An explicit `index_after_line` still wins when passed, so the new path is
    /// additive. Without this, a change that made `Declared` unconditional would pass
    /// every other test here.
    #[tokio::test]
    async fn an_explicit_after_line_still_overrides_the_declaration() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("queue.md");
        let ctx = mk_ctx();
        seed_with_body(
            &ctx,
            "a000000000000001",
            &path,
            "---\nkind: tracker\nsnapshot_anchor: '| ID |'\n---\n\n# Q\n\n| ID |\n|----|\n| F-1 |\n\n## Template\n",
            &["F-1"],
        );

        call(
            &ctx,
            json!({"id": "a000000000000001", "entry_collection": "failures",
                   "id_prefix": "F", "entry": {"status": "fail"},
                   "anchor_heading": "## Template", "title": "t", "body": "b",
                   "index_row": "| {id} |", "index_after_line": "|----|"}),
        )
        .await
        .unwrap();

        let text = std::fs::read_to_string(&path).unwrap();
        let sep = text.find("|----|").unwrap();
        let f1 = text.find("| F-1 |").unwrap();
        let f2 = text.find("| F-2 |").unwrap();
        assert!(
            f2 > sep && f2 < f1,
            "the explicitly named separator must win over the declared tail: {text}"
        );
    }

    /// A row with no anchor ANYWHERE — none passed per call, none declared on the
    /// artifact — is refused at the boundary, and the refusal must name the field the
    /// caller can act on.
    ///
    /// **This was a both-or-neither test and is no longer one.** `index_row` alone is
    /// now legal when the artifact declares `snapshot_anchor`; what survives is the
    /// narrower and more durable claim, that a refusal names an actionable field rather
    /// than reporting an incomplete pair. Rationale updated rather than the test
    /// deleted: the contract outlived the rule that motivated it.
    ///
    /// Pairs with `an_undeclared_anchor_refuses_by_name_and_writes_nothing`, which pins
    /// the OTHER addressee — that the same refusal also names `snapshot_anchor`. One
    /// test per route, because a message naming only one of the two leaves half the
    /// readers with no next step, and neither assertion reds for the other's deletion.
    #[tokio::test]
    async fn an_index_row_without_its_anchor_is_refused_and_names_the_missing_half() {
        let (tmp, work) = repo_with_upstream();
        let ledger = work.join("ledger.md");
        std::fs::write(&ledger, "---\nentry_prefix: R\n---\n\n## L\n\n## R-1 — a\n").unwrap();
        let ctx = mk_ctx();
        seed_prose(&ctx, "1ed0000000000000", &ledger);

        let err = call(
            &ctx,
            json!({
                "id": "1ed0000000000000", "id_prefix": "R",
                "anchor_heading": "## L", "title": "t", "body": "b",
                "index_row": "| {id} |"
            }),
        )
        .await
        .unwrap_err();
        let text = err.to_string();
        assert!(
            text.contains("index_after_line"),
            "the refusal must name the MISSING field, not merely that a pair is incomplete: {text}"
        );
        let _ = tmp;
    }
}
/// Doc-to-code gate: every `append_entry` recipe in `docs/TAXONOMY.md`'s *Main taxonomy* table
/// must be one `call` accepts. Spec: docs/superpowers/specs/2026-09-27-taxonomy-append-recipes-test-design.md.
#[cfg(test)]
mod taxonomy_recipes {
    use crate::librarian::catalog::augmentation::declared_prefixes_from_frontmatter;
    use crate::librarian::frontmatter::{self, Frontmatter};
    use crate::librarian::tools::doctor::{parse_declaration, Declaration};
    use crate::util::librarian_guard::is_citable_entry_prefix;
    use crate::util::markdown_fence::FenceState;
    use std::path::{Path, PathBuf};

    const CALL_OPENER: &str = "doc(action=\"append_entry\"";
    const SECTION: &str = "## Main taxonomy";

    #[derive(Debug, Clone, PartialEq)]
    enum Shape {
        Prose,
        Params {
            collection: String,
        },
        /// The F-N row: `<topic>` in its target stands for every session log. The W-N row has
        /// no call of its own ("Same"), so the template check requires W alongside F.
        Template,
    }

    #[derive(Debug, Clone, PartialEq)]
    struct Recipe {
        line: usize,
        label: String,
        id_prefix: String,
        target: String,
        shape: Shape,
    }

    #[derive(Debug, Default)]
    struct Scan {
        recipes: Vec<Recipe>,
        unparseable: Vec<String>,
        non_recipe_rows: Vec<String>,
        rows_seen: usize,
    }

    fn at(line: usize, label: &str) -> String {
        format!("docs/TAXONOMY.md:{line} ({label})")
    }

    /// Argument text of the call whose `(` is at byte `open`; `None` if it never closes.
    /// Tracks double-quoted strings (with `\` escapes) and `([{` depth.
    fn call_args(text: &str, open: usize) -> Option<&str> {
        let bytes = text.as_bytes();
        let (mut depth, mut in_str, mut i) = (0usize, false, open);
        while i < bytes.len() {
            let b = bytes[i];
            if in_str {
                match b {
                    b'\\' => i += 1,
                    b'"' => in_str = false,
                    _ => {}
                }
            } else {
                match b {
                    b'"' => in_str = true,
                    b'(' | b'[' | b'{' => depth += 1,
                    b')' | b']' | b'}' => {
                        depth = depth.checked_sub(1)?;
                        if depth == 0 {
                            if b == b')' {
                                return Some(&text[open + 1..i]);
                            }
                            return None;
                        }
                    }
                    _ => {}
                }
            }
            i += 1;
        }
        None
    }

    /// Byte offset of `needle` (`key="` or `key=`) in `args` at depth 0, outside strings, at a word
    /// boundary: the one scan behind `top_level_arg` and `has_top_level_arg`.
    fn find_top_level(args: &str, needle: &str) -> Option<usize> {
        let bytes = args.as_bytes();
        let (mut depth, mut in_str, mut i) = (0usize, false, 0);
        while i < bytes.len() {
            let b = bytes[i];
            if in_str {
                match b {
                    b'\\' => i += 1,
                    b'"' => in_str = false,
                    _ => {}
                }
            } else if depth == 0
                && bytes[i..].starts_with(needle.as_bytes())
                && (i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_'))
            {
                return Some(i);
            } else {
                match b {
                    b'"' => in_str = true,
                    b'(' | b'[' | b'{' => depth += 1,
                    b')' | b']' | b'}' => depth = depth.saturating_sub(1),
                    _ => {}
                }
            }
            i += 1;
        }
        None
    }

    /// Value of `key="…"` at depth 0 of `args`, outside strings, at a word boundary.
    fn top_level_arg(args: &str, key: &str) -> Option<String> {
        let needle = format!("{key}=\"");
        let start = find_top_level(args, &needle)? + needle.len();
        let len = args[start..].find('"')?;
        Some(args[start..start + len].to_string())
    }

    /// The arguments a params call must pass: the fields `params_section_refusal` names.
    /// `the_gates_section_arguments_are_the_ones_the_refusal_names` ties this list to that text.
    const SECTION_ARGS: [&str; 3] = ["title", "body", "anchor_heading"];

    /// Does `args` pass `key=` at depth 0, whatever its value is spelled as (`title=…` and
    /// `title="x"` alike)? A field inside `entry={title, …}` is nested and does not count.
    fn has_top_level_arg(args: &str, key: &str) -> bool {
        find_top_level(args, &format!("{key}=")).is_some()
    }

    /// The finding for a PARAMS recipe (one that names an `entry_collection`) that leaves out part
    /// of the section: `append_entry` writes a params entry into the markdown too, and refuses a
    /// call without `title`, `body` and `anchor_heading` together. `here` names the recipe.
    fn params_section_finding(here: &str, args: &str) -> Option<String> {
        let missing: Vec<&str> = SECTION_ARGS
            .into_iter()
            .filter(|k| !has_top_level_arg(args, k))
            .collect();
        (!missing.is_empty()).then(|| {
            format!(
                "{here}: the params recipe passes no {}, but append_entry writes a params entry into \
             the markdown as a section and refuses a params call without `title`, `body` and \
             `anchor_heading` together. Repair the recipe: add title=…, body=… and \
             anchor_heading=\"<the heading the section goes before>\" to the call.",
                missing.join(", ")
            )
        })
    }

    fn first_tracker_path(cell: &str) -> Option<String> {
        cell.split('`')
            .skip(1)
            .step_by(2)
            .find(|s| s.starts_with("docs/trackers/") && s.ends_with(".md"))
            .map(str::to_string)
    }

    fn parse_row(line: &str) -> Result<(String, Option<String>, String), String> {
        let mut calls: Vec<(String, Option<String>)> = Vec::new();
        for (open, _) in line.match_indices(CALL_OPENER) {
            let args = call_args(line, open + "doc".len())
                .ok_or("the append_entry call never closes its `(`")?;
            let prefix = top_level_arg(args, "id_prefix")
                .ok_or("the append_entry call passes no id_prefix=\"…\"")?;
            calls.push((prefix, top_level_arg(args, "entry_collection")));
        }
        if calls.windows(2).any(|w| w[0] != w[1]) {
            return Err(format!(
                "the row holds append_entry calls that disagree: {calls:?}"
            ));
        }
        // Only the Lives-in cell (the second) is split out: it never holds a pipe, while the
        // append-tool cell can hold unescaped ones inside a code span.
        let lives_in = line.split(" | ").nth(1).unwrap_or_default();
        let target = first_tracker_path(lives_in)
            .ok_or("the Lives-in cell names no backticked docs/trackers/…md target")?;
        let (prefix, collection) = calls.swap_remove(0);
        Ok((prefix, collection, target))
    }

    fn scan_main_taxonomy(text: &str) -> Scan {
        let mut scan = Scan::default();
        let mut fence = FenceState::new();
        let mut in_section = false;
        for (idx, line) in text.lines().enumerate() {
            if fence.feed(line) || fence.in_fence() {
                continue;
            }
            if line.starts_with("## ") {
                in_section = line.trim_end() == SECTION;
                continue;
            }
            if !in_section || !line.starts_with('|') {
                continue;
            }
            // A row that names append_entry but that the scanner cannot read as a recipe would
            // otherwise pass unchecked, so it is a finding, never a skip.
            let mentions = line.contains("append_entry");
            if !line.starts_with("| **") {
                if mentions {
                    scan.unparseable.push(format!(
                        "docs/TAXONOMY.md:{}: a table row mentions append_entry but has no bold `| **X-N** |` \
                     label, so no recipe is read from it",
                        idx + 1
                    ));
                }
                continue;
            }
            scan.rows_seen += 1;
            let label = line["| **".len()..]
                .split(['*', '|'])
                .next()
                .unwrap_or_default()
                .trim()
                .to_string();
            if !line.contains(CALL_OPENER) {
                if mentions {
                    scan.unparseable.push(format!(
                        "{}: mentions append_entry but no call opens with `{CALL_OPENER}`, so a reordered or \
                     reformatted recipe is not read and would pass unchecked",
                        at(idx + 1, &label)
                    ));
                } else {
                    scan.non_recipe_rows.push(label);
                }
                continue;
            }
            match parse_row(line) {
                Ok((id_prefix, collection, target)) => {
                    let shape = match collection {
                        Some(collection) => Shape::Params { collection },
                        None if target.contains("<topic>") => Shape::Template,
                        None => Shape::Prose,
                    };
                    scan.recipes.push(Recipe {
                        line: idx + 1,
                        label,
                        id_prefix,
                        target,
                        shape,
                    });
                }
                Err(why) => scan
                    .unparseable
                    .push(format!("{}: {why}", at(idx + 1, &label))),
            }
        }
        scan
    }
    /// Session logs that declared no `entry_prefix` when this gate landed (2026-09-27), so the
    /// F-N recipe is refused there. SHRINK-ONLY: declare `entry_prefix: [F, W]` in one, then
    /// delete its line; the test reds until you do.
    const TEMPLATE_EXEMPT: &[&str] = &["local-onnx-embedding-session-log.md"];
    /// The names `TEMPLATE_EXEMPT` landed with. Growing the list past these reds
    /// `the_template_exemption_list_only_shrinks`, which makes "shrink-only" a check, not a comment.
    const TEMPLATE_EXEMPT_AT_LANDING: &[&str] = &[
        "local-onnx-embedding-session-log.md",
        "pr-review-session-log.md",
        "release-promotion-session-log.md",
        "structural-edit-gate-session-log.md",
        "worktree-semantic-search-session-log.md",
    ];

    impl Recipe {
        fn at(&self) -> String {
            at(self.line, &self.label)
        }
    }

    fn read_fm(path: &Path) -> Result<Option<Frontmatter>, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("cannot be read ({e})"))?;
        frontmatter::parse(&text)
            .map(|(fm, _)| fm)
            .map_err(|e| format!("has frontmatter that does not parse ({e})"))
    }

    /// Mirrors the declaration check of both allocators, `allocate_entry_id` and the derived arm's
    /// `entry_alloc::allocate`, whose shared refusal is `refuse_undeclared_prefix`: the prose path
    /// refuses an empty declared set, and one lacking the recipe's prefix.
    fn check_prose(root: &Path, r: &Recipe) -> Option<String> {
        let fm = match read_fm(&root.join(&r.target)) {
            Ok(fm) => fm,
            Err(e) => {
                return Some(format!(
                "{}: routes {}-N writes to `{}`, which {e} — archived or moved? Update the row.",
                r.at(),
                r.id_prefix,
                r.target
            ))
            }
        };
        let declared = declared_prefixes_from_frontmatter(fm.as_ref());
        if declared.contains(&r.id_prefix) {
            return None;
        }
        let (refusal, value) = if declared.is_empty() {
            (
                format!(
                    "allocate_entry_id: `{}` does not declare an entry_prefix",
                    r.target
                ),
                format!("\"{}\"", r.id_prefix),
            )
        } else {
            // `extra` keys are upserted, so the remedy must restate the existing namespaces or it
            // would replace them.
            let all: Vec<String> = declared
                .iter()
                .chain(std::iter::once(&r.id_prefix))
                .map(|d| format!("\"{d}\""))
                .collect();
            (
                format!(
                    "allocate_entry_id: `{}` is not declared by this ledger (it declares {})",
                    r.id_prefix,
                    declared.join(", ")
                ),
                format!("[{}]", all.join(", ")),
            )
        };
        Some(format!(
            "{}: prose recipe for id_prefix=\"{p}\" is refused — {refusal}. If `{t}` is yours, repair ONE \
         side: declare it (doc(action=\"update\", id=<artifact id of {t}>, patch={{extra: \
         {{\"entry_prefix\": {value}}}}})), or correct the TAXONOMY row if the recipe is what is wrong.",
            r.at(),
            p = r.id_prefix,
            t = r.target
        ))
    }

    /// Does `body` keep a table row for `prefix`: a line outside any fence whose first cell is
    /// `<prefix>-<digits>`?
    ///
    /// This is what makes a ledger "table-keeping" for the gate below, because the bug it serves
    /// (`docs/issues/archive/2026-09-02-append-entry-two-call-protocol-manufactures-a-capture-window.md`)
    /// is about a second WRITE, and the second write is a row. Measured 2026-09-07: 21 of 49
    /// guarded ledgers keep rows. A row whose first cell is wrapped (`**F-1**`, a link) is not
    /// recognised, which errs toward NOT requiring `index_row`; no ledger here writes one.
    fn keeps_index_rows(body: &str, prefix: &str) -> bool {
        let mut fence = FenceState::new();
        body.lines().any(|line| {
            if fence.feed(line) || fence.in_fence() {
                return false;
            }
            let Some(rest) = line.trim_start().strip_prefix('|') else {
                return false;
            };
            let cell = rest.split('|').next().unwrap_or_default().trim();
            cell.strip_prefix(prefix)
                .and_then(|r| r.strip_prefix('-'))
                .is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
        })
    }

    /// The finding for a PROSE recipe aimed at a ledger that keeps rows for its prefix, when the
    /// recipe leaves the row to a second call.
    ///
    /// `append_entry` writes the section, the high-water mark and the Index row in ONE `fs::write`
    /// when it is handed `index_row`; without it the section lands and the row is a separate write,
    /// a window in which a peer's commit captures one without the other (measured: the second
    /// ledger to show it was `bug-fix-session-log:F-118`). The parameters are opt-in, so a recipe
    /// that omits them keeps the window for every agent that follows it, and nothing migrated the
    /// recipes when the parameters shipped. A row also needs a place to go: `index_after_line` per
    /// call, or a `snapshot_anchor` the ledger declares once, and `append_entry` refuses a row with
    /// neither.
    ///
    /// `here` names the recipe, `rel` the ledger it writes, and `body` is that ledger's body.
    fn index_row_finding(
        here: &str,
        rel: &str,
        fm: Option<&Frontmatter>,
        body: &str,
        prefix: &str,
        args: &str,
    ) -> Option<String> {
        if !keeps_index_rows(body, prefix) {
            return None;
        }
        if top_level_arg(args, "index_row").is_none() {
            return Some(format!(
                "{here}: the recipe for id_prefix=\"{prefix}\" passes no index_row=\"…\", but `{rel}` keeps \
             {prefix}-N rows in a table, so an agent following it writes the section and then the row in a \
             SECOND write, the window another session's commit can capture. Repair the recipe: pass \
             index_row=\"| {{id}} | … |\" in this call, plus index_after_line=\"<the table's separator \
             line>\" or declare the table once (doc(action=\"update\", id=<artifact id of {rel}>, \
             patch={{extra: {{\"snapshot_anchor\": \"<the table's header line, verbatim>\"}}}}))."
            ));
        }
        let anchored = top_level_arg(args, "index_after_line").is_some()
            || crate::librarian::catalog::augmentation::declared_snapshot_anchor(fm).is_some();
        (!anchored).then(|| {
            format!(
                "{here}: the recipe for id_prefix=\"{prefix}\" passes index_row but nothing says where the \
             row goes: no index_after_line in the call, and `{rel}` declares no snapshot_anchor, so \
             append_entry refuses it by name. Repair ONE side: add index_after_line=\"<the table's \
             separator line>\" to the recipe, or declare the table once \
             (doc(action=\"update\", id=<artifact id of {rel}>, patch={{extra: {{\"snapshot_anchor\": \
             \"<the table's header line, verbatim>\"}}}}))."
            )
        })
    }

    /// `index_row_finding` for a TAXONOMY recipe. A `Recipe` keeps no arguments, so this re-reads
    /// the recipe's own row for its calls, and the ledger it routes to. Nothing here is silent: an
    /// unreadable target is `check_prose`'s finding and a call that never closes is the scanner's,
    /// so each is skipped here only because it is already reported.
    fn taxonomy_index_row_findings(root: &Path, r: &Recipe) -> Vec<String> {
        let Ok(tax) = std::fs::read_to_string(root.join("docs/TAXONOMY.md")) else {
            return Vec::new();
        };
        let Some(line) = tax.lines().nth(r.line.saturating_sub(1)) else {
            return vec![format!(
                "{}: the row is past the end of docs/TAXONOMY.md",
                r.at()
            )];
        };
        let Ok(text) = std::fs::read_to_string(root.join(&r.target)) else {
            return Vec::new();
        };
        let Ok((fm, body)) = frontmatter::parse(&text) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (open, _) in line.match_indices(CALL_OPENER) {
            let Some(args) = call_args(line, open + "doc".len()) else {
                continue;
            };
            out.extend(index_row_finding(
                &r.at(),
                &r.target,
                fm.as_ref(),
                body,
                &r.id_prefix,
                args,
            ));
        }
        out
    }

    /// `params_section_finding` for a TAXONOMY params recipe, re-read from its own row like
    /// `taxonomy_index_row_findings`. A row that cannot be re-read is reported there or by the
    /// scanner, so it is skipped here only because it is already reported.
    fn taxonomy_section_findings(root: &Path, r: &Recipe) -> Vec<String> {
        let Ok(tax) = std::fs::read_to_string(root.join("docs/TAXONOMY.md")) else {
            return Vec::new();
        };
        let Some(line) = tax.lines().nth(r.line.saturating_sub(1)) else {
            return Vec::new();
        };
        line.match_indices(CALL_OPENER)
            .filter_map(|(open, _)| call_args(line, open + "doc".len()))
            .filter_map(|args| params_section_finding(&r.at(), args))
            .collect()
    }

    /// Every Main-table recipe against the check for its shape, plus the index-row gate for a
    /// prose one. A function rather than the body of the corpus test, so a test can hand it a
    /// fixture and see that the gate is wired in: the corpus test reads the real docs, which stay
    /// clean, so deleting the call from it would otherwise pass.
    fn check_main_taxonomy_recipes(root: &Path, recipes: &[Recipe]) -> Vec<String> {
        let mut failures = Vec::new();
        for r in recipes {
            if !is_citable_entry_prefix(&r.id_prefix) {
                failures.push(format!(
                    "{}: id_prefix=\"{}\" is refused by append_entry before either branch — an entry \
                     token is `[A-Z]{{1,3}}-<n>`. Correct the TAXONOMY row.",
                    r.at(),
                    r.id_prefix
                ));
                continue;
            }
            match &r.shape {
                Shape::Prose => {
                    failures.extend(check_prose(root, r));
                    failures.extend(taxonomy_index_row_findings(root, r));
                }
                Shape::Params { collection } => {
                    failures.extend(check_params(root, r, collection));
                    failures.extend(taxonomy_section_findings(root, r));
                }
                Shape::Template => failures.extend(check_template(root, r, TEMPLATE_EXEMPT)),
            }
        }
        failures
    }

    /// The params path checks no declaration; it refuses when no augmentation declares the
    /// collection. Offline, the committed sidecar is what a fresh clone re-attaches.
    fn check_params(root: &Path, r: &Recipe, collection: &str) -> Option<String> {
        let fm = match read_fm(&root.join(&r.target)) {
            Ok(fm) => fm.unwrap_or_default(),
            Err(e) => {
                return Some(format!(
                    "{}: routes writes to `{}`, which {e}.",
                    r.at(),
                    r.target
                ))
            }
        };
        let missing = |what: &str| {
            format!(
                "{}: params recipe (entry_collection=\"{collection}\") targets `{}`, which {what} — on a \
             fresh clone no augmentation re-attaches, so append_entry refuses it. If the tracker is \
             yours, commit its shape as a sidecar. `librarian(action=\"doctor\", \
             fix=\"export_augmentations\")` has NO per-file scope: its dry run lists every un-exported \
             tracker under the root, other sessions' included, so confirm it only if every file it \
             lists is yours.",
                r.at(),
                r.target
            )
        };
        let sidecar = match fm.extra.get("expects_augmentation").map(parse_declaration) {
            Some(Declaration::Declared { sidecar: Some(rel) }) => rel,
            Some(Declaration::Declared { sidecar: None }) => {
                return Some(missing(
                    "declares `expects_augmentation: true` but names no committed sidecar",
                ))
            }
            Some(Declaration::Unparseable) => {
                return Some(missing(
                    "carries an `expects_augmentation` value that declares nothing",
                ))
            }
            Some(Declaration::Absent) | None => {
                return Some(missing("declares no `expects_augmentation` sidecar"))
            }
        };
        match crate::librarian::augmentation_sidecar::read(&root.join(&sidecar)) {
            Err(e) => Some(format!("{}: sidecar `{sidecar}` does not read: {e:#}", r.at())),
            Ok(s) if s.entry_collection.as_deref() == Some(collection) => None,
            Ok(s) => Some(format!(
                "{}: names entry_collection=\"{collection}\", but `{sidecar}` declares {:?} — append_entry \
             refuses a collection the augmentation does not declare. Repair ONE side: the TAXONOMY \
             row, or the augmentation.",
                r.at(),
                s.entry_collection
            )),
        }
    }

    fn check_template(root: &Path, r: &Recipe, exempt: &[&str]) -> Vec<String> {
        let Some((dir, suffix)) = r.target.split_once("<topic>") else {
            return vec![format!(
                "{}: template target `{}` has no `<topic>`",
                r.at(),
                r.target
            )];
        };
        let dir_path = root.join(dir);
        let mut names: Vec<String> = match std::fs::read_dir(&dir_path) {
            Ok(entries) => entries
                .flatten()
                .filter_map(|e| e.file_name().into_string().ok())
                .filter(|n| n.ends_with(suffix))
                .collect(),
            Err(e) => return vec![format!("{}: cannot list `{dir}`: {e}", r.at())],
        };
        names.sort();
        let mut out = Vec::new();
        if names.is_empty() {
            out.push(format!(
                "{}: `{}` matches no file — the template shape went vacuous",
                r.at(),
                r.target
            ));
        }
        // The recipe's OWN prefix, plus W because the W-N row carries no call ("Same").
        let required = [r.id_prefix.as_str(), "W"];
        for name in &names {
            let rel = format!("{dir}{name}");
            let declared = match read_fm(&dir_path.join(name)) {
                Ok(fm) => declared_prefixes_from_frontmatter(fm.as_ref()),
                Err(e) => {
                    out.push(format!("{}: `{rel}` {e}", r.at()));
                    continue;
                }
            };
            let is_exempt = exempt.contains(&name.as_str());
            let has_required = required.iter().all(|p| declared.iter().any(|d| d == p));
            match (is_exempt, declared.is_empty(), has_required) {
                (true, true, _) | (false, _, true) => {}
                (true, false, _) => out.push(format!(
                    "`{rel}` now declares {} — delete its line from TEMPLATE_EXEMPT \
                 (src/librarian/tools/append_entry.rs); the list only shrinks.",
                    declared.join(", ")
                )),
                (false, true, _) => out.push(format!(
                    "{}: `{rel}` declares no entry_prefix, so the {p}-N recipe is refused there. If this log \
                 is YOURS: declare it before appending, as docs/templates/session-log.md says \
                 (doc(action=\"update\", id=<its artifact id>, patch={{extra: {{\"entry_prefix\": \
                 [\"{p}\", \"W\"]}}}})). If it is NOT yours, it is likely a peer's log in progress — this \
                 test reads the working tree: attribute it with bundled/file-provenance.py and ask \
                 them; do not declare it for them. If its owner is no longer live \
                 (scripts/peer-sessions.sh lists who is), declaring it is safe — a declaration adds no \
                 definers (context-injection-session-log:F-1) — or ask the operator; never add it to \
                 TEMPLATE_EXEMPT.",
                    r.at(),
                    p = r.id_prefix
                )),
                (false, false, false) => out.push(format!(
                    "{}: `{rel}` declares {} — the F-N recipe passes id_prefix=\"{p}\" and the W-N row is \
                 \"Same\", so a session log must declare both {p} and W.",
                    r.at(),
                    declared.join(", "),
                    p = r.id_prefix
                )),
            }
        }
        for ex in exempt {
            if !names.iter().any(|n| n == ex) {
                out.push(format!(
                    "TEMPLATE_EXEMPT names `{dir}{ex}`, which no longer exists — delete the line."
                ));
            }
        }
        out
    }
    /// Each recipe shape the scanner must find; a shape it lost is named, one at a time.
    fn missing_shapes(recipes: &[Recipe]) -> Vec<&'static str> {
        let has = |want: fn(&Shape) -> bool| recipes.iter().any(|r| want(&r.shape));
        let mut out = Vec::new();
        if !has(|s| matches!(s, Shape::Prose)) {
            out.push("prose");
        }
        if !has(|s| matches!(s, Shape::Params { .. })) {
            out.push("params");
        }
        if !has(|s| matches!(s, Shape::Template)) {
            out.push("template");
        }
        out
    }

    fn report(failures: &[String], population: &str) -> String {
        format!(
            "{} TAXONOMY append_entry recipe finding(s) — each would be refused, or the gate cannot read \
         it:\n  {}\n\nThis test reads the WORKING TREE of a shared checkout. If a file a finding names \
         is not yours — a peer's in-progress row or tracker — attribute it (python3 \
         bundled/file-provenance.py <path>) and tell its owner; do not repair it for them. If it is \
         yours, apply the repair its line names.\n\n{population}",
            failures.len(),
            failures.join("\n  ")
        )
    }

    /// Asserts the CODE contract per recipe shape. Params recipes are deliberately NOT required
    /// to declare `entry_prefix` — only the prose path reads it (bug-fix-session-log:F-176) — but
    /// they must pass `title`, `body` and `anchor_heading`, which the params path refuses without.
    /// Covers only the *Main taxonomy* table of docs/TAXONOMY.md: TAXONOMY's other tables,
    /// CLAUDE.md, sidecar prompts and ledger templates also route writers to append_entry and are
    /// not read here.
    #[test]
    fn every_taxonomy_append_entry_recipe_is_one_the_code_accepts() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(root.join("docs/TAXONOMY.md"))
            .expect("docs/TAXONOMY.md is the surface under test");
        let scan = scan_main_taxonomy(&text);

        let count =
            |want: fn(&Shape) -> bool| scan.recipes.iter().filter(|r| want(&r.shape)).count();
        let prose = count(|s| matches!(s, Shape::Prose));
        let params = count(|s| matches!(s, Shape::Params { .. }));
        let template = count(|s| matches!(s, Shape::Template));
        let population = format!(
            "examined {} rows under `{SECTION}`: {prose} prose, {params} params, {template} template \
         recipe(s); rows with no recipe: {:?}",
            scan.rows_seen, scan.non_recipe_rows
        );
        let missing = missing_shapes(&scan.recipes);
        assert!(
            missing.is_empty(),
            "no {missing:?} recipe found — the scanner lost that shape or the section moved; this is not \
         a clean corpus. {population}"
        );

        let mut failures = scan.unparseable.clone();
        failures.extend(check_main_taxonomy_recipes(&root, &scan.recipes));
        assert!(failures.is_empty(), "{}", report(&failures, &population));
    }

    /// A miniature TAXONOMY. Load-bearing details: the fenced ZZ row and the Q row under the
    /// NEXT section must be ignored; the R row's `index_row="| {id} | … |"` has unescaped pipes
    /// that break any cell-splitting parser; A has no call (not a recipe); B has a call with no
    /// id_prefix (unparseable, line 12).
    const FIXTURE: &str = r##"# T
## Main taxonomy
```sh
| **ZZ-N** | `docs/trackers/in-fence.md` | c | `doc(action="append_entry", id="z", id_prefix="ZZ")` | p |
```
| Prefix | Lives in | Captures | Append tool | Promotes to |
|---|---|---|---|---|
| **R-N** | `docs/trackers/r.md` (artifact `abc`) | c | `doc(action="append_entry", id="abc", id_prefix="R", index_row="| {id} | … |", title=…)` | p |
| **T-N** | `docs/trackers/t.md` | c | `doc(action="append_entry", id="t", entry_collection="observations", id_prefix="T", entry={…})` | p |
| **F-N** | `docs/trackers/<topic>-session-log.md` | c | `doc(action="append_entry", id=<log's artifact id>, id_prefix="F", title=…)` | p |
| **A-N** | `docs/trackers/a.md` | c | per the tracker's convention | p |
| **B-N** | `docs/trackers/b.md` | c | `doc(action="append_entry", id="b", title=…)` | p |
## Next section
| **Q-N** | `docs/trackers/q.md` | c | `doc(action="append_entry", id="q", id_prefix="Q")` | p |
"##;

    fn open_of(row: &str) -> usize {
        row.find(CALL_OPENER).unwrap() + "doc".len()
    }

    #[test]
    fn a_call_span_closes_over_a_nested_literal() {
        let row = r##"x `doc(action="append_entry", id_prefix="T", entry={a: [1, (2)]})` tail"##;
        assert_eq!(
            call_args(row, open_of(row)),
            Some(r##"action="append_entry", id_prefix="T", entry={a: [1, (2)]}"##)
        );
    }

    #[test]
    fn a_paren_inside_a_quoted_string_does_not_close_the_call() {
        let row = r##"`doc(action="append_entry", title="a ) b", id_prefix="R")`"##;
        let args = call_args(row, open_of(row)).expect("closes at the real paren");
        assert_eq!(top_level_arg(args, "id_prefix").as_deref(), Some("R"));
    }

    #[test]
    fn an_unclosed_call_span_is_none() {
        let row = r##"`doc(action="append_entry", id_prefix="R", entry={…)`"##;
        assert_eq!(call_args(row, open_of(row)), None);
    }

    #[test]
    fn only_a_top_level_argument_at_a_word_boundary_counts() {
        // Load-bearing decoys: a nested object and a longer key both spell `id_prefix="…"`.
        // INERT decoy: the quoted mention's quotes are escaped, so the needle cannot match it
        // whatever the string rule does; the string rule is covered by the bracket test below.
        let args =
            r#"body="id_prefix=\"Q\"", entry={id_prefix="Z"}, xid_prefix="Y", id_prefix="R""#;
        assert_eq!(top_level_arg(args, "id_prefix").as_deref(), Some("R"));
    }

    #[test]
    fn a_bracket_inside_a_quoted_value_does_not_hide_a_later_argument() {
        // Load-bearing: without the string rule the `{` counts as depth, and every later
        // argument — here the recipe's own prefix — reads as nested and is lost.
        let args = r#"title="{", id_prefix="R""#;
        assert_eq!(top_level_arg(args, "id_prefix").as_deref(), Some("R"));
    }

    #[test]
    fn an_underscore_is_a_word_character_for_the_key_boundary() {
        let args = r#"x_id_prefix="Y", id_prefix="R""#;
        assert_eq!(top_level_arg(args, "id_prefix").as_deref(), Some("R"));
    }

    #[test]
    fn an_escaped_quote_does_not_end_a_string_inside_a_call() {
        // Load-bearing: the `)` sits after an escaped quote, still inside the string.
        let row = r##"`doc(action="append_entry", title="a \") b", id_prefix="R")`"##;
        let args = call_args(row, open_of(row)).expect("closes at the real paren");
        assert_eq!(top_level_arg(args, "id_prefix").as_deref(), Some("R"));
    }

    #[test]
    fn a_row_that_mentions_append_entry_but_is_not_read_as_a_recipe_is_unparseable() {
        // Each of the first three is a real recipe the scanner cannot read — reordered
        // arguments, a spaced `=`, an unbolded label — and would otherwise pass unchecked.
        let text = "## Main taxonomy\n\
        | **R-N** | `docs/trackers/r.md` | c | `doc(id=\"x\", action=\"append_entry\", id_prefix=\"Q\")` | p |\n\
        | **S-N** | `docs/trackers/s.md` | c | `doc(action = \"append_entry\", id_prefix=\"S\")` | p |\n\
        | U-N | `docs/trackers/u.md` | c | `doc(action=\"append_entry\", id_prefix=\"U\")` | p |\n\
        | **A-N** | `docs/trackers/a.md` | c | per the tracker's convention | p |\n";
        let scan = scan_main_taxonomy(text);
        assert!(scan.recipes.is_empty(), "{:?}", scan.recipes);
        assert_eq!(scan.unparseable.len(), 3, "{:?}", scan.unparseable);
        assert_eq!(scan.non_recipe_rows, vec!["A-N".to_string()]);
    }

    #[test]
    fn the_scanner_classifies_each_row_and_ignores_fenced_and_foreign_rows() {
        let scan = scan_main_taxonomy(FIXTURE);
        let got: Vec<(&str, &str, Shape)> = scan
            .recipes
            .iter()
            .map(|r| (r.label.as_str(), r.id_prefix.as_str(), r.shape.clone()))
            .collect();
        assert_eq!(
            got,
            vec![
                ("R-N", "R", Shape::Prose),
                (
                    "T-N",
                    "T",
                    Shape::Params {
                        collection: "observations".into()
                    }
                ),
                ("F-N", "F", Shape::Template),
            ]
        );
        assert_eq!(scan.recipes[0].target, "docs/trackers/r.md");
        assert_eq!(scan.recipes[0].line, 8);
        assert_eq!(scan.non_recipe_rows, vec!["A-N".to_string()]);
        assert_eq!(scan.unparseable.len(), 1, "{:?}", scan.unparseable);
        assert!(
            scan.unparseable[0].starts_with("docs/TAXONOMY.md:12 (B-N)"),
            "{:?}",
            scan.unparseable
        );
        assert_eq!(
            scan.rows_seen, 5,
            "the fenced ZZ row and the Q row under the next section are not rows"
        );
    }

    #[test]
    fn two_calls_that_disagree_are_unparseable_not_a_guess() {
        let row = r##"| **X-N** | `docs/trackers/x.md` | c | `doc(action="append_entry", id_prefix="X")` or `doc(action="append_entry", id_prefix="Y")` | p |"##;
        let err = parse_row(row).unwrap_err();
        assert!(err.contains("disagree"), "{err}");
    }

    #[test]
    fn a_target_is_read_only_from_the_lives_in_cell() {
        // Load-bearing: the Captures cell names a real-looking tracker. Binding to it would
        // check the wrong file and pass.
        let row = r##"| **X-N** | Same file as F-N | see `docs/trackers/other.md` | `doc(action="append_entry", id_prefix="X")` | p |"##;
        let err = parse_row(row).unwrap_err();
        assert!(
            err.contains("Lives-in cell names no backticked docs/trackers"),
            "{err}"
        );
    }

    #[test]
    fn a_renamed_section_yields_no_rows() {
        let scan =
            scan_main_taxonomy(&FIXTURE.replace("## Main taxonomy", "## Main taxonomy (renamed)"));
        assert_eq!(scan.rows_seen, 0);
        assert!(scan.recipes.is_empty());
    }

    #[test]
    fn crlf_scans_like_lf() {
        let lf = scan_main_taxonomy(FIXTURE);
        let crlf = scan_main_taxonomy(&FIXTURE.replace('\n', "\r\n"));
        assert_eq!(crlf.recipes, lf.recipes);
        assert_eq!(crlf.unparseable, lf.unparseable);
        assert_eq!(crlf.rows_seen, lf.rows_seen);
    }
    fn recipe(target: &str, id_prefix: &str, shape: Shape) -> Recipe {
        Recipe {
            line: 1,
            label: "X-N".into(),
            id_prefix: id_prefix.into(),
            target: target.into(),
            shape,
        }
    }

    fn put(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    #[test]
    fn prose_check_mirrors_both_allocator_refusals() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(
            root,
            "docs/trackers/ok.md",
            "---\nkind: tracker\nentry_prefix: R\n---\n# ok\n",
        );
        put(
            root,
            "docs/trackers/none.md",
            "---\nkind: tracker\n---\n# none\n",
        );
        put(
            root,
            "docs/trackers/other.md",
            "---\nkind: tracker\nentry_prefix: Q\n---\n# other\n",
        );
        assert_eq!(
            check_prose(root, &recipe("docs/trackers/ok.md", "R", Shape::Prose)),
            None
        );
        let none = check_prose(root, &recipe("docs/trackers/none.md", "R", Shape::Prose)).unwrap();
        assert!(none.contains("does not declare an entry_prefix"), "{none}");
        let other =
            check_prose(root, &recipe("docs/trackers/other.md", "R", Shape::Prose)).unwrap();
        assert!(
            other.contains("is not declared by this ledger") && other.contains("declares Q"),
            "{other}"
        );
        // The remedy must ADD to the declaration: `extra` keys are upserted, so a scalar
        // `"entry_prefix": "R"` would replace Q and strand the ledger's existing namespace.
        assert!(other.contains(r#""entry_prefix": ["Q", "R"]"#), "{other}");
        let gone = check_prose(root, &recipe("docs/trackers/gone.md", "R", Shape::Prose)).unwrap();
        assert!(gone.contains("archived or moved"), "{gone}");
    }

    #[test]
    fn params_check_reads_the_committed_sidecar_not_entry_prefix() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        // No entry_prefix on purpose: the params path never reads one (bug-fix-session-log:F-176).
        put(
            root,
            "docs/trackers/p.md",
            "---\nkind: tracker\nexpects_augmentation: docs/augmentations/p.yaml\n---\n# p\n",
        );
        put(
            root,
            "docs/augmentations/p.yaml",
            "prompt: \"p\"\nentry_collection: issues\n",
        );
        put(
            root,
            "docs/trackers/bare.md",
            "---\nkind: tracker\n---\n# bare\n",
        );
        put(
            root,
            "docs/trackers/yes.md",
            "---\nkind: tracker\nexpects_augmentation: true\n---\n# yes\n",
        );
        put(
            root,
            "docs/trackers/no.md",
            "---\nkind: tracker\nexpects_augmentation: false\n---\n# no\n",
        );
        put(
            root,
            "docs/trackers/junk.md",
            "---\nkind: tracker\nexpects_augmentation: maybe\n---\n# junk\n",
        );
        // Load-bearing: the declaration names a sidecar that does not exist, the fresh-clone case.
        put(
            root,
            "docs/trackers/lost.md",
            "---\nkind: tracker\nexpects_augmentation: docs/augmentations/lost.yaml\n---\n# lost\n",
        );
        let p = |c: &str| {
            recipe(
                "docs/trackers/p.md",
                "P",
                Shape::Params {
                    collection: c.into(),
                },
            )
        };
        let at = |t: &str| {
            recipe(
                t,
                "P",
                Shape::Params {
                    collection: "issues".into(),
                },
            )
        };
        assert_eq!(check_params(root, &p("issues"), "issues"), None);
        let wrong = check_params(root, &p("items"), "items").unwrap();
        assert!(wrong.contains("declares Some(\"issues\")"), "{wrong}");
        let bare = check_params(root, &at("docs/trackers/bare.md"), "issues").unwrap();
        assert!(
            bare.contains("declares no `expects_augmentation` sidecar"),
            "{bare}"
        );
        let no = check_params(root, &at("docs/trackers/no.md"), "issues").unwrap();
        assert!(
            no.contains("declares no `expects_augmentation` sidecar"),
            "{no}"
        );
        let yes = check_params(root, &at("docs/trackers/yes.md"), "issues").unwrap();
        assert!(yes.contains("names no committed sidecar"), "{yes}");
        let junk = check_params(root, &at("docs/trackers/junk.md"), "issues").unwrap();
        assert!(junk.contains("declares nothing"), "{junk}");
        let lost = check_params(root, &at("docs/trackers/lost.md"), "issues").unwrap();
        assert!(
            lost.contains("`docs/augmentations/lost.yaml` does not read"),
            "{lost}"
        );
    }

    #[test]
    fn template_check_enforces_f_and_w_with_a_shrink_only_exemption_list() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(
            root,
            "docs/trackers/a-session-log.md",
            "---\nentry_prefix: [F, W]\n---\n",
        );
        put(
            root,
            "docs/trackers/b-session-log.md",
            "---\nkind: tracker\n---\n",
        );
        put(
            root,
            "docs/trackers/c-session-log.md",
            "---\nentry_prefix: F\n---\n",
        );
        put(
            root,
            "docs/trackers/d-session-log.md",
            "---\nentry_prefix: [F, W]\n---\n",
        );
        let r = recipe("docs/trackers/<topic>-session-log.md", "F", Shape::Template);
        let out = check_template(root, &r, &["d-session-log.md", "gone-session-log.md"]);
        let joined = out.join("\n");
        assert!(
            !joined.contains("a-session-log.md"),
            "a declares [F, W]: {joined}"
        );
        assert!(
            joined.contains("b-session-log.md` declares no entry_prefix"),
            "{joined}"
        );
        // Every addressee the undeclared-log remedy names must survive: its author, a live peer
        // who owns it, and the case where the owner is gone and nobody is left to ask.
        assert!(joined.contains("If this log is YOURS"), "{joined}");
        assert!(
            joined.contains("bundled/file-provenance.py")
                && joined.contains("do not declare it for them"),
            "{joined}"
        );
        assert!(joined.contains("scripts/peer-sessions.sh"), "{joined}");
        assert!(
            joined.contains("c-session-log.md` declares F —"),
            "{joined}"
        );
        assert!(
            joined.contains("d-session-log.md` now declares F, W"),
            "{joined}"
        );
        assert!(
            joined.contains("gone-session-log.md`, which no longer exists"),
            "{joined}"
        );
        assert_eq!(out.len(), 4, "{joined}");
    }

    #[test]
    fn the_template_check_requires_the_recipes_own_prefix() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(
            root,
            "docs/trackers/a-session-log.md",
            "---\nentry_prefix: [F, W]\n---\n",
        );
        // Load-bearing: FX is citable, so only this check can see that no log declares it.
        let r = recipe(
            "docs/trackers/<topic>-session-log.md",
            "FX",
            Shape::Template,
        );
        let out = check_template(root, &r, &[]);
        assert_eq!(out.len(), 1, "{out:?}");
        assert!(out[0].contains("must declare both FX and W"), "{out:?}");
    }
    #[test]
    fn a_single_missing_shape_is_named() {
        let p = recipe("docs/trackers/a.md", "R", Shape::Prose);
        let t = recipe("docs/trackers/<topic>-session-log.md", "F", Shape::Template);
        let m = recipe(
            "docs/trackers/m.md",
            "T",
            Shape::Params {
                collection: "c".into(),
            },
        );
        assert_eq!(missing_shapes(&[p.clone(), t.clone()]), vec!["params"]);
        assert_eq!(missing_shapes(&[p, m.clone()]), vec!["template"]);
        assert_eq!(missing_shapes(&[m, t]), vec!["prose"]);
        assert_eq!(missing_shapes(&[]).len(), 3);
    }

    #[test]
    fn every_failure_report_carries_the_peer_branch() {
        // The corpus test reads the WORKING TREE of a shared checkout, so any finding can be a
        // peer's in-progress edit; the report must say so whichever arm produced it.
        let out = report(
            &["docs/TAXONOMY.md:1 (X-N): something".to_string()],
            "examined 1 row",
        );
        assert!(out.contains("docs/TAXONOMY.md:1 (X-N): something"), "{out}");
        assert!(
            out.contains("bundled/file-provenance.py") && out.contains("do not repair it for them"),
            "{out}"
        );
        assert!(out.contains("examined 1 row"), "{out}");
    }

    #[test]
    fn the_template_exemption_list_only_shrinks() {
        let grown: Vec<&&str> = TEMPLATE_EXEMPT
            .iter()
            .filter(|n| !TEMPLATE_EXEMPT_AT_LANDING.contains(n))
            .collect();
        assert!(
            grown.is_empty(),
            "{grown:?} were ADDED to TEMPLATE_EXEMPT, which only shrinks: declare `entry_prefix: [F, W]` in \
         the log instead (if it is a live peer's log, ask them)."
        );
    }

    // ── The second surface: append_entry recipes inside committed augmentation-sidecar prompts ──
    //
    // `docs/augmentations/*.yaml` carries each augmented ledger's `prompt`, which `doc(action="get")`
    // serves to every agent and which teaches a literal call. Nothing read it: a prompt could
    // instruct a call its own ledger refuses (bug fc491a58, whose parent found exactly that).
    // Only the conditions that REFUSE a call are checked — the same two as the TAXONOMY gate.
    // The call's literal `id="…"` is not: whether an artifact id resolves needs the catalog, and
    // that liveness is owned by the commit-time hook (spec § Out of scope).

    use crate::librarian::augmentation_sidecar::{self, SIDECAR_DIR};
    use std::collections::BTreeMap;

    /// Spellings of a call this gate reads, as (opener, byte offset of its `(`). `doc(append_entry,`
    /// is real — review-catches writes it. A bare `append_entry(…)` is deliberately NOT read: today
    /// it occurs only outside `prompt`, as a fragment in schema text, where reading it would check
    /// a sentence as if it were an instruction. A prompt whose only recipe is spelled some unread
    /// way is caught per sidecar instead (`scan_sidecar_prompts`), never skipped.
    const SIDECAR_OPENERS: [(&str, usize); 2] =
        [("doc(action=\"append_entry\"", 3), ("doc(append_entry", 3)];

    #[derive(Debug, Clone, PartialEq)]
    struct SidecarCall {
        sidecar: String,
        id_prefix: String,
        collection: Option<String>,
    }

    #[derive(Debug, Default)]
    struct SidecarScan {
        /// Sidecars that read, recipe or not.
        sidecars: usize,
        /// Calls that parsed with a citable `id_prefix`.
        calls: Vec<SidecarCall>,
        failures: Vec<String>,
    }

    /// One call read out of a prompt: `(id_prefix, entry_collection, argument text)`, or why it
    /// could not be read.
    type PromptCall = Result<(Option<String>, Option<String>, String), String>;

    /// Every call in `prompt` written in a `SIDECAR_OPENERS` spelling, in source order, as
    /// (id_prefix, entry_collection). An `Err` is a call that never closes its `(`.
    fn prompt_calls(prompt: &str) -> Vec<PromptCall> {
        let mut found = Vec::new();
        for (opener, paren) in SIDECAR_OPENERS {
            for (at, _) in prompt.match_indices(opener) {
                let call = match call_args(prompt, at + paren) {
                    Some(args) => Ok((
                        top_level_arg(args, "id_prefix"),
                        top_level_arg(args, "entry_collection"),
                        args.to_string(),
                    )),
                    None => Err(format!(
                        "the append_entry call at byte {at} never closes its `(`"
                    )),
                };
                found.push((at, call));
            }
        }
        found.sort_by_key(|(at, _)| *at);
        found.into_iter().map(|(_, call)| call).collect()
    }

    /// Spellings read in a sidecar's `render_template`: the two prompt spellings plus the bare
    /// `append_entry(…)`. The librarian renders that template into the context agents read, and
    /// the bare spelling is how its `Append:` line is written. It is not read in `prompt`
    /// (`SIDECAR_OPENERS`), where a bare mention is a fragment of schema text.
    const RENDER_OPENERS: [(&str, usize); 3] = [
        ("doc(action=\"append_entry\"", 3),
        ("doc(append_entry", 3),
        ("append_entry(", 12),
    ];

    /// Findings for the calls in a sidecar's `render_template`: one that never closes its `(`, and
    /// a params call (one that names `entry_collection`) without `title`, `body` and
    /// `anchor_heading`. A prose call or a bare mention is not judged here.
    fn render_template_findings(rel: &str, template: &str) -> Vec<String> {
        let mut found = Vec::new();
        for (opener, paren) in RENDER_OPENERS {
            for (at, _) in template.match_indices(opener) {
                found.push((at, call_args(template, at + paren)));
            }
        }
        found.sort_by_key(|(at, _)| *at);
        found
            .into_iter()
            .enumerate()
            .filter_map(|(n, (_, args))| {
                let here = format!("`{rel}` render_template, call {}", n + 1);
                match args {
                    None => Some(format!(
                        "{here}: the append_entry call never closes its `(`"
                    )),
                    Some(args) if has_top_level_arg(args, "entry_collection") => {
                        params_section_finding(&here, args)
                    }
                    Some(_) => None,
                }
            })
            .collect()
    }

    /// Sidecar (repo-relative) -> the artifacts under `docs/` whose `expects_augmentation` names it.
    /// A sidecar belongs to exactly one ledger; the prose check reads that ledger's prefixes.
    fn sidecar_owners(root: &Path) -> BTreeMap<String, Vec<String>> {
        fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x == "md") {
                    out.push(p);
                }
            }
        }
        let mut files = Vec::new();
        walk(&root.join("docs"), &mut files);
        files.sort();
        let mut owners: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for p in files {
            let Ok(Some(fm)) = read_fm(&p) else { continue };
            if let Some(Declaration::Declared { sidecar: Some(rel) }) =
                fm.extra.get("expects_augmentation").map(parse_declaration)
            {
                let owner = p
                    .strip_prefix(root)
                    .unwrap_or(&p)
                    .to_string_lossy()
                    .replace('\\', "/");
                owners.entry(rel).or_default().push(owner);
            }
        }
        owners
    }

    /// Reads every `docs/augmentations/*.yaml` under `root` and checks each `append_entry` call in
    /// its prompt against the two conditions that make the code refuse it. Nothing is skipped: a
    /// sidecar that does not read, a call that does not close, a recipe with no owning ledger and a
    /// prompt that mentions the tool in no readable spelling are each a finding.
    fn scan_sidecar_prompts(root: &Path) -> SidecarScan {
        let mut scan = SidecarScan::default();
        let mut names: Vec<String> = std::fs::read_dir(root.join(SIDECAR_DIR))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.ends_with(".yaml"))
            .collect();
        names.sort();
        let owners = sidecar_owners(root);
        for name in names {
            let rel = format!("{SIDECAR_DIR}/{name}");
            let sidecar = match augmentation_sidecar::read(&root.join(&rel)) {
                Ok(s) => s,
                Err(e) => {
                    scan.failures.push(format!("`{rel}` does not read: {e:#}"));
                    continue;
                }
            };
            scan.sidecars += 1;
            if let Some(template) = &sidecar.render_template {
                scan.failures
                    .extend(render_template_findings(&rel, template));
            }
            let calls = prompt_calls(&sidecar.prompt);
            if calls.is_empty() {
                if sidecar.prompt.contains("append_entry") {
                    let spellings = SIDECAR_OPENERS.map(|(o, _)| format!("`{o}…`")).join(" or ");
                    scan.failures.push(format!(
                        "`{rel}`'s prompt mentions append_entry but holds no call in a spelling this gate \
                     reads ({spellings}), so its recipe would pass unchecked. Write the call in one of \
                     them, or add the new spelling to SIDECAR_OPENERS \
                     (src/librarian/tools/append_entry.rs)."
                    ));
                }
                continue;
            }
            let owner = match owners.get(&rel).map(Vec::as_slice) {
                Some([one]) => Some(one.clone()),
                Some(many) => {
                    scan.failures.push(format!(
                        "`{rel}` is declared by {} artifacts ({}); a sidecar belongs to exactly one \
                     ledger, and the prose check cannot tell which one's prefixes to read. Keep one \
                     `expects_augmentation` and remove the rest.",
                        many.len(),
                        many.join(", ")
                    ));
                    None
                }
                None => {
                    scan.failures.push(format!(
                        "`{rel}` holds an append_entry recipe but no artifact under docs/ declares \
                     `expects_augmentation: {rel}`, so the prompt is served to nobody and nothing can \
                     follow it. Declare it in its ledger's frontmatter (doc(action=\"update\", \
                     id=<the ledger's artifact id>, patch={{extra: {{\"expects_augmentation\": \
                     \"{rel}\"}}}})), or delete the orphan sidecar."
                    ));
                    None
                }
            };
            let declared = owner
                .as_ref()
                .and_then(|o| read_fm(&root.join(o)).ok())
                .map(|fm| declared_prefixes_from_frontmatter(fm.as_ref()));
            let owner = owner.unwrap_or_default();
            for (n, call) in calls.into_iter().enumerate() {
                let at = format!("`{rel}` prompt, call {}", n + 1);
                let (id_prefix, collection, args) = match call {
                    Ok(c) => c,
                    Err(why) => {
                        scan.failures.push(format!("{at}: {why}"));
                        continue;
                    }
                };
                let Some(prefix) = id_prefix else {
                    scan.failures.push(no_id_prefix_finding(&at));
                    continue;
                };
                if !is_citable_entry_prefix(&prefix) {
                    scan.failures.push(format!(
                        "{at}: id_prefix=\"{prefix}\" is refused by append_entry before either branch — \
                     an entry token is `[A-Z]{{1,3}}-<n>`. Correct the prompt."
                    ));
                    continue;
                }
                scan.calls.push(SidecarCall {
                    sidecar: rel.clone(),
                    id_prefix: prefix.clone(),
                    collection: collection.clone(),
                });
                match collection {
                    Some(c) => {
                        if sidecar.entry_collection.as_deref() != Some(c.as_str()) {
                            scan.failures.push(format!(
                                "{at}: names entry_collection=\"{c}\", but `{rel}` declares {:?} — \
                             append_entry refuses a collection the augmentation does not declare, so an \
                             agent following this prompt is refused. Repair ONE side: the call in this \
                             prompt, or the sidecar's entry_collection.",
                                sidecar.entry_collection
                            ));
                        }
                        scan.failures.extend(params_section_finding(&at, &args));
                    }
                    None => {
                        let Some(declared) = &declared else { continue };
                        if declared.is_empty() {
                            scan.failures.push(format!(
                                "{at}: prose call for id_prefix=\"{prefix}\" is refused — \
                             allocate_entry_id: `{owner}` does not declare an entry_prefix. Repair ONE \
                             side: declare it (doc(action=\"update\", id=<artifact id of {owner}>, \
                             patch={{extra: {{\"entry_prefix\": \"{prefix}\"}}}})), or correct the prompt."
                            ));
                        } else if !declared.contains(&prefix) {
                            // `extra` keys are upserted, so the remedy restates the existing namespaces.
                            let all: Vec<String> = declared
                                .iter()
                                .chain(std::iter::once(&prefix))
                                .map(|d| format!("\"{d}\""))
                                .collect();
                            scan.failures.push(format!(
                                "{at}: prose call for id_prefix=\"{prefix}\" is refused — \
                             allocate_entry_id: `{prefix}` is not declared by this ledger (it declares \
                             {}). Repair ONE side: declare it (doc(action=\"update\", id=<artifact id \
                             of {owner}>, patch={{extra: {{\"entry_prefix\": [{}]}}}})), or correct the \
                             prompt.",
                                declared.join(", "),
                                all.join(", ")
                            ));
                        } else if let Some(f) = std::fs::read_to_string(root.join(&owner))
                            .ok()
                            .and_then(|text| {
                                let (fm, body) = frontmatter::parse(&text).ok()?;
                                index_row_finding(&at, &owner, fm.as_ref(), body, &prefix, &args)
                            })
                        {
                            scan.failures.push(f);
                        }
                    }
                }
            }
        }
        scan
    }

    fn sidecar_report(failures: &[String], population: &str) -> String {
        format!(
            "{} sidecar-prompt append_entry finding(s) — each would be refused, or the gate cannot read \
         it:\n  {}\n\nThis test reads the WORKING TREE of a shared checkout. If a file a finding names \
         is not yours — a peer's in-progress sidecar or ledger — attribute it (python3 \
         bundled/file-provenance.py <path>) and tell its owner; do not repair it for them. If it is \
         yours, apply the repair its line names.\n\n{population}",
            failures.len(),
            failures.join("\n  ")
        )
    }

    /// Asserts, per call in every sidecar prompt, the conditions that make `append_entry`
    /// refuse: a params call must name the collection its own sidecar declares and pass `title`,
    /// `body` and `anchor_heading`, and a prose call's prefix must be declared by the ledger that
    /// owns the sidecar.
    #[test]
    fn every_sidecar_prompt_append_entry_call_is_one_the_code_accepts() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let scan = scan_sidecar_prompts(&root);
        let params = scan.calls.iter().filter(|c| c.collection.is_some()).count();
        let prose = scan.calls.len() - params;
        let population = format!(
            "examined {} sidecar(s) under `{SIDECAR_DIR}`: {} call(s), {prose} prose, {params} params",
            scan.sidecars,
            scan.calls.len()
        );
        assert!(
            scan.sidecars > 0 && prose > 0 && params > 0,
            "the scanner found no sidecar, or lost a whole call shape — this is not a clean corpus. \
         {population}"
        );
        assert!(
            scan.failures.is_empty(),
            "{}",
            sidecar_report(&scan.failures, &population)
        );
    }

    /// A ledger `docs/trackers/l.md` whose frontmatter declares `fm_extra` and names the sidecar
    /// `docs/augmentations/l.yaml`, which holds `prompt` and, if given, `entry_collection`.
    fn sidecar_fixture(root: &Path, fm_extra: &str, prompt: &str, collection: Option<&str>) {
        put(
            root,
            "docs/trackers/l.md",
            &format!(
                "---\nkind: tracker\nexpects_augmentation: docs/augmentations/l.yaml\n{fm_extra}---\n# l\n"
            ),
        );
        // A JSON string is a valid YAML scalar, so no prompt text needs escaping by hand.
        let mut y = format!("prompt: {}\n", serde_json::to_string(prompt).unwrap());
        if let Some(c) = collection {
            y.push_str(&format!("entry_collection: {c}\n"));
        }
        put(root, "docs/augmentations/l.yaml", &y);
    }

    fn scan_of(fm_extra: &str, prompt: &str, collection: Option<&str>) -> SidecarScan {
        let dir = tempfile::tempdir().unwrap();
        sidecar_fixture(dir.path(), fm_extra, prompt, collection);
        scan_sidecar_prompts(dir.path())
    }

    #[test]
    fn a_params_call_naming_its_sidecars_collection_is_clean() {
        let scan = scan_of(
            "",
            r###"To add: doc(action="append_entry", id="x", entry_collection="issues", id_prefix="WIN", entry={a}, title=…, body=…, anchor_heading="## T")"###,
            Some("issues"),
        );
        assert!(scan.failures.is_empty(), "{:?}", scan.failures);
        assert_eq!(
            scan.calls,
            vec![SidecarCall {
                sidecar: "docs/augmentations/l.yaml".into(),
                id_prefix: "WIN".into(),
                collection: Some("issues".into())
            }]
        );
        assert_eq!(scan.sidecars, 1);
    }

    #[test]
    fn a_params_call_naming_another_collection_is_refused() {
        let scan = scan_of(
            "",
            r###"doc(action="append_entry", id="x", entry_collection="tasks", id_prefix="WIN", entry={a}, title=…, body=…, anchor_heading="## T")"###,
            Some("issues"),
        );
        assert_eq!(scan.failures.len(), 1, "{:?}", scan.failures);
        let f = &scan.failures[0];
        assert!(
            f.contains(r#"entry_collection="tasks""#) && f.contains("issues"),
            "{f}"
        );
    }

    #[test]
    fn a_params_call_against_a_sidecar_declaring_no_collection_is_refused() {
        let scan = scan_of(
            "",
            r###"doc(action="append_entry", id="x", entry_collection="issues", id_prefix="WIN", entry={a}, title=…, body=…, anchor_heading="## T")"###,
            None,
        );
        assert_eq!(scan.failures.len(), 1, "{:?}", scan.failures);
        assert!(
            scan.failures[0].contains("declares None"),
            "{:?}",
            scan.failures
        );
    }

    #[test]
    fn a_prose_call_whose_prefix_the_owner_declares_is_clean() {
        let scan = scan_of(
            "entry_prefix: [R, W]\n",
            r###"doc(action="append_entry", id="x", id_prefix="R", anchor_heading="## T", title=…, body=…)"###,
            None,
        );
        assert!(scan.failures.is_empty(), "{:?}", scan.failures);
        assert_eq!(scan.calls.len(), 1);
    }

    #[test]
    fn a_prose_call_is_refused_when_the_owner_declares_another_prefix_or_none() {
        let call = r###"doc(action="append_entry", id="x", id_prefix="R", anchor_heading="## T", title=…, body=…)"###;
        let other = scan_of("entry_prefix: Q\n", call, None);
        assert_eq!(other.failures.len(), 1, "{:?}", other.failures);
        assert!(
            other.failures[0].contains("is not declared by this ledger")
                && other.failures[0].contains("declares Q"),
            "{:?}",
            other.failures
        );
        let none = scan_of("", call, None);
        assert_eq!(none.failures.len(), 1, "{:?}", none.failures);
        assert!(
            none.failures[0].contains("does not declare an entry_prefix"),
            "{:?}",
            none.failures
        );
    }

    #[test]
    fn the_second_spelling_doc_append_entry_is_read() {
        // A wrong collection, so a clean parse cannot satisfy this: only a READ call can fail.
        let scan = scan_of(
            "",
            r###"Call doc(append_entry, entry_collection="tasks", id_prefix="RC", entry={a}, title=…, body=…, anchor_heading="## T") to add."###,
            Some("catches"),
        );
        assert_eq!(scan.calls.len(), 1, "{:?}", scan.calls);
        assert_eq!(scan.failures.len(), 1, "{:?}", scan.failures);
    }

    #[test]
    fn a_prompt_mentioning_append_entry_with_no_readable_call_is_a_finding() {
        // A real recipe in a spelling nobody reads would otherwise pass unchecked.
        let scan = scan_of("", r##"Add one with append_entry(id_prefix="Z")."##, None);
        assert!(scan.calls.is_empty());
        assert_eq!(scan.failures.len(), 1, "{:?}", scan.failures);
        assert!(
            scan.failures[0].contains("mentions append_entry"),
            "{:?}",
            scan.failures
        );
        // No mention, no recipe, no finding: 10 of today's 25 sidecars are like this.
        let quiet = scan_of("", "A plain ledger with no recipe.", None);
        assert!(quiet.failures.is_empty() && quiet.calls.is_empty());
        assert_eq!(quiet.sidecars, 1);
    }

    #[test]
    fn a_mention_beside_a_readable_call_is_not_a_finding() {
        // Load-bearing: the mention rule is per SIDECAR. Reconnaissance-patterns mentions
        // append_entry three times around one call; a per-mention rule would red on the prose.
        let scan = scan_of(
            "entry_prefix: R\n",
            r##"append_entry allocates ids. doc(action="append_entry", id="x", id_prefix="R", title=…) is the call; append_entry is atomic."##,
            None,
        );
        assert!(scan.failures.is_empty(), "{:?}", scan.failures);
        assert_eq!(scan.calls.len(), 1);
    }

    #[test]
    fn a_call_with_no_id_prefix_or_an_uncitable_one_is_a_finding() {
        let none = scan_of("", r##"doc(action="append_entry", id="x", title=…)"##, None);
        assert_eq!(none.failures.len(), 1, "{:?}", none.failures);
        assert!(
            none.failures[0].contains("no id_prefix"),
            "{:?}",
            none.failures
        );
        let bad = scan_of(
            "entry_prefix: toolong\n",
            r##"doc(action="append_entry", id="x", id_prefix="toolong", title=…)"##,
            None,
        );
        assert_eq!(bad.failures.len(), 1, "{:?}", bad.failures);
        assert!(
            bad.failures[0].contains("refused by append_entry before either branch"),
            "{:?}",
            bad.failures
        );
        assert!(none.calls.is_empty() && bad.calls.is_empty());
    }

    #[test]
    fn every_call_in_a_prompt_is_checked_not_only_the_first() {
        let scan = scan_of(
            "entry_prefix: R\n",
            r##"doc(action="append_entry", id="x", id_prefix="R", title=…) then doc(action="append_entry", id="x", id_prefix="Q", title=…)"##,
            None,
        );
        assert_eq!(scan.calls.len(), 2, "{:?}", scan.calls);
        assert_eq!(scan.failures.len(), 1, "{:?}", scan.failures);
        assert!(scan.failures[0].contains("call 2"), "{:?}", scan.failures);
    }

    #[test]
    fn an_unclosed_call_is_a_finding_not_a_skip() {
        let scan = scan_of(
            "",
            r##"doc(action="append_entry", id="x", id_prefix="R""##,
            None,
        );
        assert_eq!(scan.failures.len(), 1, "{:?}", scan.failures);
        assert!(
            scan.failures[0].contains("never closes"),
            "{:?}",
            scan.failures
        );
    }

    #[test]
    fn a_sidecar_with_a_recipe_needs_exactly_one_owner() {
        let call = r###"doc(action="append_entry", id="x", entry_collection="issues", id_prefix="WIN", entry={a}, title=…, body=…, anchor_heading="## T")"###;
        // No ledger declares it.
        let dir = tempfile::tempdir().unwrap();
        put(
            dir.path(),
            "docs/augmentations/l.yaml",
            &format!(
                "prompt: {}\nentry_collection: issues\n",
                serde_json::to_string(call).unwrap()
            ),
        );
        let orphan = scan_sidecar_prompts(dir.path());
        assert_eq!(orphan.failures.len(), 1, "{:?}", orphan.failures);
        assert!(
            orphan.failures[0].contains("no artifact"),
            "{:?}",
            orphan.failures
        );
        // Two ledgers declare it.
        let dir = tempfile::tempdir().unwrap();
        sidecar_fixture(dir.path(), "", call, Some("issues"));
        put(
            dir.path(),
            "docs/trackers/l2.md",
            "---\nkind: tracker\nexpects_augmentation: docs/augmentations/l.yaml\n---\n# l2\n",
        );
        let twice = scan_sidecar_prompts(dir.path());
        assert_eq!(twice.failures.len(), 1, "{:?}", twice.failures);
        assert!(
            twice.failures[0].contains("2 artifacts"),
            "{:?}",
            twice.failures
        );
    }

    const SIDECAR_R_CALL: &str = r###"doc(action="append_entry", id="x", id_prefix="R", anchor_heading="## T", title=…, body=…)"###;

    /// A fresh copy of the shipped session-log template, dropped in `docs/trackers/` untouched,
    /// must pass BOTH recipe gates the moment it exists. Until it did, the window between copying
    /// it and declaring `entry_prefix` redded every session's run in a shared tree, correctly: the
    /// recipe it teaches would really have been refused (bug 4d25c5b2).
    #[test]
    fn a_fresh_copy_of_the_session_log_template_passes_the_recipe_gates() {
        let real = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let template = std::fs::read_to_string(real.join("docs/templates/session-log.md"))
            .expect("docs/templates/session-log.md");
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "docs/trackers/fresh-session-log.md", &template);

        let scan = scan_ledger_recipes(root);
        assert!(
            scan.prose > 0,
            "the template teaches a prose recipe; a scan that sees none proves nothing: {scan:?}"
        );
        assert!(scan.failures.is_empty(), "{:?}", scan.failures);
        // The F-N row's own shape: every `<topic>-session-log.md` must declare F and W.
        let f_row = recipe("docs/trackers/<topic>-session-log.md", "F", Shape::Template);
        let failures = check_template(root, &f_row, &[]);
        assert!(failures.is_empty(), "{failures:?}");
    }

    #[test]
    fn only_yaml_files_in_the_sidecar_dir_are_sidecars() {
        // Load-bearing: `notes.txt` would NOT read as a sidecar (it is not valid YAML), so a scan
        // that lists every file in the directory reports it as a finding.
        let dir = tempfile::tempdir().unwrap();
        sidecar_fixture(dir.path(), "entry_prefix: [R]\n", SIDECAR_R_CALL, None);
        put(
            dir.path(),
            "docs/augmentations/notes.txt",
            "prompt: [unclosed\n",
        );
        let scan = scan_sidecar_prompts(dir.path());
        assert!(scan.failures.is_empty(), "{:?}", scan.failures);
        assert_eq!(scan.sidecars, 1);
    }

    #[test]
    fn only_markdown_files_can_own_a_sidecar() {
        // Load-bearing: the stray file declares the SAME sidecar the real ledger does. Read as an
        // owner it makes the sidecar's ownership two artifacts, which is a finding.
        let dir = tempfile::tempdir().unwrap();
        sidecar_fixture(dir.path(), "entry_prefix: [R]\n", SIDECAR_R_CALL, None);
        put(
            dir.path(),
            "docs/notes.txt",
            "---\nkind: tracker\nexpects_augmentation: docs/augmentations/l.yaml\nentry_prefix: R\n---\nx\n",
        );
        let scan = scan_sidecar_prompts(dir.path());
        assert!(scan.failures.is_empty(), "{:?}", scan.failures);
        assert_eq!(scan.calls.len(), 1);
    }

    #[test]
    fn a_prose_call_in_an_orphan_sidecar_reports_the_orphan_and_nothing_else() {
        // Load-bearing: with no owning ledger there is no declaration to compare against. Treated
        // as an empty one, the same call is ALSO reported as refused for a ledger named ``.
        let dir = tempfile::tempdir().unwrap();
        put(
            dir.path(),
            "docs/augmentations/l.yaml",
            &format!(
                "prompt: {}\n",
                serde_json::to_string(SIDECAR_R_CALL).unwrap()
            ),
        );
        let scan = scan_sidecar_prompts(dir.path());
        assert_eq!(scan.failures.len(), 1, "{:?}", scan.failures);
        assert!(
            scan.failures[0].contains("no artifact under docs/"),
            "{:?}",
            scan.failures
        );
    }

    #[test]
    fn a_sidecar_that_does_not_read_is_a_finding() {
        let dir = tempfile::tempdir().unwrap();
        put(
            dir.path(),
            "docs/augmentations/broken.yaml",
            "prompt: [unclosed\n",
        );
        let scan = scan_sidecar_prompts(dir.path());
        assert_eq!(scan.failures.len(), 1, "{:?}", scan.failures);
        assert!(
            scan.failures[0].contains("does not read"),
            "{:?}",
            scan.failures
        );
        assert_eq!(scan.sidecars, 0);
    }

    #[test]
    fn a_prose_call_may_use_any_declared_prefix_not_only_the_first() {
        // Load-bearing: W is the SECOND declared prefix. A check that compares only the first
        // declared prefix passes every fixture that uses R and refuses this one.
        let scan = scan_of(
            "entry_prefix: [R, W]\n",
            r###"doc(action="append_entry", id="x", id_prefix="W", anchor_heading="## T", title=…, body=…)"###,
            None,
        );
        assert!(scan.failures.is_empty(), "{:?}", scan.failures);
        assert_eq!(scan.calls.len(), 1);
    }

    #[test]
    fn calls_are_numbered_in_source_order_across_spellings() {
        // Load-bearing: the FIRST call in the text is in the second spelling, and it is the bad one.
        // Numbered by spelling instead of by position, the good call would come first and the
        // finding would say `call 2`, sending a reader to the wrong sentence of the prompt.
        let scan = scan_of(
            "entry_prefix: R\n",
            r##"doc(append_entry, id_prefix="Q", title=…) then doc(action="append_entry", id="x", id_prefix="R", title=…)"##,
            None,
        );
        assert_eq!(scan.calls.len(), 2, "{:?}", scan.calls);
        assert_eq!(scan.failures.len(), 1, "{:?}", scan.failures);
        assert!(scan.failures[0].contains("call 1"), "{:?}", scan.failures);
    }
    // ── Surface three: the recipes the ledgers carry themselves ───────────────────────────────
    //
    // `docs/trackers/*.md` holds each ledger's own `## Template for new entries` and the how-to
    // prose above it, and teaches the same literal call. Bug fc491a58's reproduction found 38 calls
    // in 28 ledgers and only 18 of them under that heading, so the scan reads the WHOLE body, not a
    // section — and raw, because the template's own call sits inside an HTML comment. A call is
    // judged against the ledger it is WRITTEN IN: a ledger that documents another ledger's call
    // is refused here, and today none does.

    const LEDGER_DIR: &str = "docs/trackers";

    #[derive(Debug, Default)]
    struct LedgerScan {
        /// Ledgers that read, recipe or not.
        ledgers: usize,
        prose: usize,
        params: usize,
        /// Calls written as a sentence about the form, not as a recipe. See `is_form_mention`.
        mentions: usize,
        /// Params recipes that pass no section and are named in `KNOWN_SECTIONLESS_LEDGER_RECIPES`:
        /// exempt from `failures`, and the list's staleness check reads them.
        known_sectionless: Vec<(String, String)>,
        failures: Vec<String>,
    }

    /// Params recipes, as (ledger path, id_prefix), that pass no `title`, `body` and
    /// `anchor_heading` yet. They sit in librarian-managed trackers, which an edit from a worktree
    /// would fork; they are fixed from the main checkout. SHRINK-ONLY, in the shape of
    /// `KNOWN_ABSENT` (tests/ledger_field_labels.rs): an unlisted sectionless params recipe fails
    /// `every_ledger_append_entry_recipe_is_one_the_code_accepts`, and a listed one that has gained
    /// its section (or is gone) fails it until its line is removed.
    const KNOWN_SECTIONLESS_LEDGER_RECIPES: &[(&str, &str)] = &[];

    fn is_known_sectionless(known: &[(&str, &str)], rel: &str, prefix: &str) -> bool {
        known.iter().any(|(f, p)| *f == rel && *p == prefix)
    }

    /// The scan's findings plus one per `KNOWN_SECTIONLESS_LEDGER_RECIPES` entry that no longer has
    /// a sectionless params recipe in the scan: the list only shrinks, so a fixed recipe must leave
    /// it in the same change.
    fn ledger_findings(scan: &LedgerScan) -> Vec<String> {
        ledger_findings_against(scan, KNOWN_SECTIONLESS_LEDGER_RECIPES)
    }

    /// `ledger_findings` against an explicit list, so a test can exercise the exemption and the
    /// staleness check while the real list is empty.
    fn ledger_findings_against(scan: &LedgerScan, known: &[(&str, &str)]) -> Vec<String> {
        let mut out = scan.failures.clone();
        for (rel, prefix) in known {
            if !scan
                .known_sectionless
                .iter()
                .any(|(f, p)| f == rel && p == prefix)
            {
                out.push(format!(
                    "KNOWN_SECTIONLESS_LEDGER_RECIPES names `{rel}` ({prefix}), but no params recipe \
                 for {prefix} there lacks its section any more — delete the entry \
                 (src/librarian/tools/append_entry.rs); the list only shrinks."
                ));
            }
        }
        out
    }

    /// The finding for a ledger call that passes no `id_prefix`. A sentence that only QUOTES the
    /// call shape in backticks reads as a call to the scanner, which cannot tell a quote from a
    /// call, and the writer of such a sentence wrote no call and has nothing to correct, so the text
    /// names that cause beside the one it assumes. The recipe of a ledger names the repair in words.
    fn no_id_prefix_finding(at: &str) -> String {
        format!(
            "{at}: the append_entry call passes no id_prefix=\"…\", so nothing says which ledger \
             namespace it writes. If this line only quotes the call shape in prose, the scanner \
             reads the quote as a call: name the recipe in words and leave the shape out"
        )
    }

    /// A call whose arguments, after the opener's own `action="append_entry"` / `append_entry`, are
    /// only an ellipsis is a sentence ABOUT the form, not a recipe anyone could follow:
    /// `doc(action="append_entry", …)` in a ledger's how-to line. It is counted, never skipped, and
    /// the rule is exact — a call with ANY other argument and no `id_prefix` is still a finding.
    fn is_form_mention(args: &str) -> bool {
        let args = args.trim();
        let rest = args
            .strip_prefix("action=\"append_entry\"")
            .or_else(|| args.strip_prefix("append_entry"));
        matches!(
            rest.and_then(|r| r.trim_start().strip_prefix(','))
                .map(str::trim),
            Some("…" | "...")
        )
    }

    /// Reads every `docs/trackers/*.md` directly under `root` and checks each `append_entry` call in
    /// its body against the two conditions that make the code refuse it. Nothing is skipped: a
    /// ledger that does not read, a call that does not close, and a call with no `id_prefix` are each
    /// a finding; only a bare mention of the form (`is_form_mention`) is set aside, and it is counted.
    fn scan_ledger_recipes(root: &Path) -> LedgerScan {
        scan_ledger_recipes_against(root, KNOWN_SECTIONLESS_LEDGER_RECIPES)
    }

    /// `scan_ledger_recipes` against an explicit known list, so a test can exercise the exemption
    /// while the real list is empty.
    fn scan_ledger_recipes_against(root: &Path, known: &[(&str, &str)]) -> LedgerScan {
        let mut scan = LedgerScan::default();
        let mut names: Vec<String> = std::fs::read_dir(root.join(LEDGER_DIR))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.ends_with(".md"))
            .collect();
        names.sort();
        for name in names {
            let rel = format!("{LEDGER_DIR}/{name}");
            let text = match std::fs::read_to_string(root.join(&rel)) {
                Ok(t) => t,
                Err(e) => {
                    scan.failures.push(format!("`{rel}` cannot be read ({e})"));
                    continue;
                }
            };
            let (fm, body) = match frontmatter::parse(&text) {
                Ok(parsed) => parsed,
                Err(e) => {
                    scan.failures
                        .push(format!("`{rel}` has frontmatter that does not parse ({e})"));
                    continue;
                }
            };
            scan.ledgers += 1;
            let declared = declared_prefixes_from_frontmatter(fm.as_ref());
            // The collection the ledger's own sidecar declares; a ledger naming none declares None.
            let collection = fm.as_ref().and_then(|fm| {
                match fm.extra.get("expects_augmentation").map(parse_declaration) {
                    Some(Declaration::Declared {
                        sidecar: Some(side),
                    }) => augmentation_sidecar::read(&root.join(side))
                        .ok()
                        .and_then(|s| s.entry_collection),
                    _ => None,
                }
            });
            // `body` is a slice of `text`, so its offset converts a position in it to a file line.
            let body_at = body.as_ptr() as usize - text.as_ptr() as usize;
            let mut found: Vec<(usize, Option<&str>)> = Vec::new();
            for (opener, paren) in SIDECAR_OPENERS {
                for (at, _) in body.match_indices(opener) {
                    found.push((at, call_args(body, at + paren)));
                }
            }
            found.sort_by_key(|(at, _)| *at);
            for (at, args) in found {
                let line = text[..body_at + at].matches('\n').count() + 1;
                let here = format!("`{rel}:{line}`");
                let Some(args) = args else {
                    scan.failures.push(format!(
                        "{here}: the append_entry call never closes its `(`"
                    ));
                    continue;
                };
                if is_form_mention(args) {
                    scan.mentions += 1;
                    continue;
                }
                let Some(prefix) = top_level_arg(args, "id_prefix") else {
                    scan.failures.push(no_id_prefix_finding(&here));
                    continue;
                };
                if !is_citable_entry_prefix(&prefix) {
                    scan.failures.push(format!(
                        "{here}: id_prefix=\"{prefix}\" is refused by append_entry before either branch — \
                     an entry token is `[A-Z]{{1,3}}-<n>`. Correct the recipe."
                    ));
                    continue;
                }
                match top_level_arg(args, "entry_collection") {
                    Some(c) => {
                        scan.params += 1;
                        if collection.as_deref() != Some(c.as_str()) {
                            scan.failures.push(format!(
                                "{here}: names entry_collection=\"{c}\", but this ledger's sidecar declares \
                             {collection:?} — append_entry refuses a collection the augmentation does \
                             not declare, so an agent following this recipe is refused. Repair ONE \
                             side: the recipe, or the sidecar's entry_collection."
                            ));
                        }
                        if let Some(finding) = params_section_finding(&here, args) {
                            if is_known_sectionless(known, &rel, &prefix) {
                                scan.known_sectionless.push((rel.clone(), prefix.clone()));
                            } else {
                                scan.failures.push(finding);
                            }
                        }
                    }
                    None => {
                        scan.prose += 1;
                        if declared.is_empty() {
                            scan.failures.push(format!(
                                "{here}: prose call for id_prefix=\"{prefix}\" is refused — \
                             allocate_entry_id: `{rel}` does not declare an entry_prefix. Repair ONE \
                             side: declare it (doc(action=\"update\", id=<artifact id of {rel}>, \
                             patch={{extra: {{\"entry_prefix\": \"{prefix}\"}}}})), or correct the recipe."
                            ));
                        } else if !declared.contains(&prefix) {
                            // `extra` keys are upserted, so the remedy restates the existing namespaces.
                            let all: Vec<String> = declared
                                .iter()
                                .chain(std::iter::once(&prefix))
                                .map(|d| format!("\"{d}\""))
                                .collect();
                            scan.failures.push(format!(
                                "{here}: prose call for id_prefix=\"{prefix}\" is refused — \
                             allocate_entry_id: `{prefix}` is not declared by this ledger (it declares \
                             {}). Repair ONE side: declare it (doc(action=\"update\", id=<artifact id \
                             of {rel}>, patch={{extra: {{\"entry_prefix\": [{}]}}}})), or correct the \
                             recipe.",
                                declared.join(", "),
                                all.join(", ")
                            ));
                        } else if let Some(f) =
                            index_row_finding(&here, &rel, fm.as_ref(), body, &prefix, args)
                        {
                            scan.failures.push(f);
                        }
                    }
                }
            }
        }
        scan
    }

    fn ledger_report(failures: &[String], population: &str) -> String {
        format!(
            "{} ledger append_entry finding(s) — each would be refused, or the gate cannot read \
         it:\n  {}\n\nThis test reads the WORKING TREE of a shared checkout. If a file a finding names \
         is not yours — a peer's in-progress ledger — attribute it (python3 \
         bundled/file-provenance.py <path>) and tell its owner; do not repair it for them. If it is \
         yours, apply the repair its line names.\n\n{population}",
            failures.len(),
            failures.join("\n  ")
        )
    }

    /// Asserts, per `append_entry` call written in `docs/trackers/*.md`, the conditions that make
    /// the code refuse it: a prose call's prefix must be declared by the ledger it is written in,
    /// a params call must name the collection that ledger's sidecar declares, and a params call
    /// must pass `title`, `body` and `anchor_heading` (a recipe named in
    /// `KNOWN_SECTIONLESS_LEDGER_RECIPES` is exempt until it is fixed; the list is empty today).
    #[test]
    fn every_ledger_append_entry_recipe_is_one_the_code_accepts() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let scan = scan_ledger_recipes(&root);
        let population = format!(
            "examined {} ledger(s) under `{LEDGER_DIR}`: {} prose call(s), {} params call(s), {} mention(s) of the form",
            scan.ledgers, scan.prose, scan.params, scan.mentions
        );
        // The shapes this corpus must still hold are the ones a live ledger writes. A bare mention of
        // the form is not one of them: no live ledger need contain it, and the synthetic scans below
        // (`mentions` == 1) pin that the scanner counts it.
        assert!(
            scan.ledgers > 0 && scan.prose > 0,
            "the scanner found no ledger, or lost a whole call shape — this is not a clean corpus. \
         {population}"
        );
        let findings = ledger_findings(&scan);
        assert!(
            findings.is_empty(),
            "{}",
            ledger_report(&findings, &population)
        );
    }

    /// A ledger `docs/trackers/l.md` carrying `fm_extra` and `body`; with `collection`, also naming
    /// the sidecar `docs/augmentations/l.yaml` that declares it.
    fn ledger_fixture(root: &Path, fm_extra: &str, body: &str, collection: Option<&str>) {
        let aug = if collection.is_some() {
            "expects_augmentation: docs/augmentations/l.yaml\n"
        } else {
            ""
        };
        put(
            root,
            "docs/trackers/l.md",
            &format!("---\nkind: tracker\n{aug}{fm_extra}---\n{body}"),
        );
        if let Some(c) = collection {
            put(
                root,
                "docs/augmentations/l.yaml",
                &format!("prompt: p\nentry_collection: {c}\n"),
            );
        }
    }

    fn ledger_scan_of(fm_extra: &str, body: &str, collection: Option<&str>) -> LedgerScan {
        let dir = tempfile::tempdir().unwrap();
        ledger_fixture(dir.path(), fm_extra, body, collection);
        scan_ledger_recipes(dir.path())
    }

    const LEDGER_F_CALL: &str = r###"doc(action="append_entry", id="x", id_prefix="F", anchor_heading="## T", title=…, body=…)"###;

    #[test]
    fn a_ledger_recipe_whose_prefix_the_ledger_declares_is_clean() {
        let scan = ledger_scan_of("entry_prefix: [F, W]\n", LEDGER_F_CALL, None);
        assert!(scan.failures.is_empty(), "{:?}", scan.failures);
        assert_eq!((scan.ledgers, scan.prose, scan.params), (1, 1, 0));
    }

    #[test]
    fn a_ledger_recipe_may_use_any_declared_prefix_not_only_the_first() {
        // Load-bearing: W is the SECOND declared prefix, so a check that reads only the first
        // declared prefix passes every fixture that uses F and refuses this one.
        let call = LEDGER_F_CALL.replace(r#"id_prefix="F""#, r#"id_prefix="W""#);
        let scan = ledger_scan_of("entry_prefix: [F, W]\n", &call, None);
        assert!(scan.failures.is_empty(), "{:?}", scan.failures);
        assert_eq!(scan.prose, 1);
    }

    #[test]
    fn a_ledger_recipe_is_refused_when_the_ledger_declares_another_prefix() {
        let scan = ledger_scan_of("entry_prefix: Q\n", LEDGER_F_CALL, None);
        assert_eq!(scan.failures.len(), 1, "{:?}", scan.failures);
        let f = &scan.failures[0];
        assert!(
            f.contains("is not declared by this ledger") && f.contains("declares Q"),
            "{f}"
        );
    }

    #[test]
    fn a_ledger_recipe_is_refused_when_the_ledger_declares_no_prefix() {
        let scan = ledger_scan_of("", LEDGER_F_CALL, None);
        assert_eq!(scan.failures.len(), 1, "{:?}", scan.failures);
        assert!(
            scan.failures[0].contains("does not declare an entry_prefix"),
            "{:?}",
            scan.failures
        );
    }

    // ---- the index-row gate (bug fd6e59eac80544f9) ----

    /// A ledger body that keeps F rows in a table.
    const F_ROWS: &str = "| ID | Title |\n|----|-------|\n| F-1 | first |\n";
    const F_ROW_CALL: &str = r###"doc(action="append_entry", id="x", id_prefix="F", anchor_heading="## T", title=…, body=…, index_row="| {id} | … |")"###;

    #[test]
    fn a_ledger_keeps_rows_for_a_prefix_only_when_a_table_row_starts_with_that_prefix_and_a_number()
    {
        assert!(keeps_index_rows("| F-1 | a |\n", "F"));
        assert!(
            keeps_index_rows("  | F-12 | a |\n", "F"),
            "leading spaces are not part of the cell"
        );
        // Each of these is a near miss that a looser match would count.
        assert!(
            !keeps_index_rows("| FX-1 | a |\n", "F"),
            "a longer prefix is another namespace"
        );
        assert!(
            !keeps_index_rows("| F-1x | a |\n", "F"),
            "a suffixed id is no entry token"
        );
        assert!(!keeps_index_rows("| F- | a |\n", "F"), "no number, no row");
        assert!(
            !keeps_index_rows("F-1 | a |\n", "F"),
            "no leading pipe is no table"
        );
        assert!(
            !keeps_index_rows("| W-1 | a |\n", "F"),
            "another prefix's row"
        );
        assert!(
            !keeps_index_rows("```\n| F-1 | a |\n```\n", "F"),
            "a fenced example is not the ledger's own table"
        );
        // A KNOWN limit, pinned so it is not mistaken for coverage: a wrapped first cell is
        // not recognised, which errs toward not requiring `index_row`.
        assert!(!keeps_index_rows("| **F-1** | a |\n", "F"));
    }

    #[test]
    fn a_ledger_recipe_with_no_index_row_is_a_finding_when_the_ledger_keeps_rows() {
        let body = format!("{F_ROWS}\n{LEDGER_F_CALL}");
        let scan = ledger_scan_of("entry_prefix: F\n", &body, None);
        assert_eq!(scan.failures.len(), 1, "{:?}", scan.failures);
        let f = &scan.failures[0];
        assert!(
            f.contains("docs/trackers/l.md") && f.contains("passes no index_row"),
            "the finding must name the ledger and the omission: {f}"
        );
        assert!(
            f.contains("snapshot_anchor") && f.contains("index_after_line"),
            "and offer both ways to place the row, or the reader has no next step: {f}"
        );
    }

    #[test]
    fn a_ledger_recipe_is_clean_when_the_ledger_keeps_no_row_for_its_prefix() {
        // F's recipe, W's rows: the check is per prefix, not per ledger.
        let body = format!("| W-1 | a |\n\n{LEDGER_F_CALL}");
        let scan = ledger_scan_of("entry_prefix: [F, W]\n", &body, None);
        assert!(scan.failures.is_empty(), "{:?}", scan.failures);
    }

    #[test]
    fn a_ledger_recipe_with_an_index_row_and_its_anchor_is_clean() {
        let call = F_ROW_CALL.replace(
            r#"index_row="| {id} | … |")"#,
            r#"index_row="| {id} | … |", index_after_line="|----|-------|")"#,
        );
        let body = format!("{F_ROWS}\n{call}");
        let scan = ledger_scan_of("entry_prefix: F\n", &body, None);
        assert!(scan.failures.is_empty(), "{:?}", scan.failures);
    }

    #[test]
    fn an_index_row_alone_is_clean_only_when_the_ledger_declares_a_snapshot_anchor() {
        let body = format!("{F_ROWS}\n{F_ROW_CALL}");
        let declared = ledger_scan_of(
            "entry_prefix: F\nsnapshot_anchor: '| ID | Title |'\n",
            &body,
            None,
        );
        assert!(declared.failures.is_empty(), "{:?}", declared.failures);

        let undeclared = ledger_scan_of("entry_prefix: F\n", &body, None);
        assert_eq!(undeclared.failures.len(), 1, "{:?}", undeclared.failures);
        assert!(
            undeclared.failures[0].contains("nothing says where the row goes"),
            "{}",
            undeclared.failures[0]
        );
    }

    #[test]
    fn a_form_mention_and_a_params_call_are_not_judged_for_an_index_row() {
        let mention = format!("{F_ROWS}\ndoc(action=\"append_entry\", …)");
        let scan = ledger_scan_of("entry_prefix: F\n", &mention, None);
        assert!(scan.failures.is_empty(), "{:?}", scan.failures);

        // A params ledger's rows are rendered from params, not typed into the call.
        let params = format!(
            "{F_ROWS}\ndoc(action=\"append_entry\", id=\"x\", entry_collection=\"c\", id_prefix=\"F\", entry={{a}}, title=…, body=…, anchor_heading=\"## T\")"
        );
        let scan = ledger_scan_of("entry_prefix: F\n", &params, Some("c"));
        assert!(scan.failures.is_empty(), "{:?}", scan.failures);
    }

    #[test]
    fn an_undeclared_prefix_is_reported_once_not_again_for_its_missing_index_row() {
        // The call is refused outright, so a second finding about its row would send the reader
        // to repair a recipe that the first finding says is wrong for another reason.
        let body = format!("{F_ROWS}\n{LEDGER_F_CALL}");
        let scan = ledger_scan_of("entry_prefix: Q\n", &body, None);
        assert_eq!(scan.failures.len(), 1, "{:?}", scan.failures);
        assert!(scan.failures[0].contains("is not declared by this ledger"));
    }

    /// A TAXONOMY recipe is re-read from its own row, so the row's line number must reach it.
    #[test]
    fn a_taxonomy_recipe_for_a_table_keeping_ledger_must_pass_index_row() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(
            root,
            "docs/trackers/l.md",
            &format!("---\nkind: tracker\nentry_prefix: F\n---\n{F_ROWS}"),
        );
        let row =
            |call: &str| format!("| h |\n| **F-N** | `docs/trackers/l.md` | x | `{call}` |\n");
        let r = Recipe {
            line: 2,
            label: "F-N".into(),
            id_prefix: "F".into(),
            target: "docs/trackers/l.md".into(),
            shape: Shape::Prose,
        };

        put(root, "docs/TAXONOMY.md", &row(LEDGER_F_CALL));
        let out = taxonomy_index_row_findings(root, &r);
        assert_eq!(out.len(), 1, "{out:?}");
        assert!(
            out[0].contains("docs/TAXONOMY.md:2") && out[0].contains("passes no index_row"),
            "{out:?}"
        );

        put(root, "docs/TAXONOMY.md", &row(F_ROW_CALL));
        let out = taxonomy_index_row_findings(root, &r);
        assert_eq!(
            out.len(),
            1,
            "an index_row with no anchor anywhere still refuses: {out:?}"
        );
        assert!(
            out[0].contains("nothing says where the row goes"),
            "{out:?}"
        );

        // The line must be the recipe's own, not the first row's.
        let far = Recipe {
            line: 99,
            ..r.clone()
        };
        let out = taxonomy_index_row_findings(root, &far);
        assert_eq!(out.len(), 1, "{out:?}");
        assert!(out[0].contains("past the end"), "{out:?}");
    }

    /// The gate is wired into BOTH TAXONOMY checks, not only defined. The corpus tests read the
    /// real docs and stay clean, so each wiring needs a fixture that goes red when the call is
    /// dropped from it.
    #[test]
    fn both_taxonomy_checks_run_the_index_row_gate() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(
            root,
            "docs/trackers/l.md",
            &format!("---\nkind: tracker\nentry_prefix: F\n---\n{F_ROWS}"),
        );
        put(
            root,
            "docs/TAXONOMY.md",
            &format!("| h |\n| **F-N** | `docs/trackers/l.md` | x | `{LEDGER_F_CALL}` |\n"),
        );
        let r = Recipe {
            line: 2,
            label: "F-N".into(),
            id_prefix: "F".into(),
            target: "docs/trackers/l.md".into(),
            shape: Shape::Prose,
        };
        let main = check_main_taxonomy_recipes(root, std::slice::from_ref(&r));
        assert!(
            main.iter().any(|f| f.contains("passes no index_row")),
            "the Main-table check dropped the index-row gate: {main:?}"
        );
        let ws = check_work_stream_recipes(root, std::slice::from_ref(&r));
        assert!(
            ws.iter().any(|f| f.contains("passes no index_row")),
            "the work-stream check dropped the index-row gate: {ws:?}"
        );
    }

    /// The same gate over a sidecar prompt, read against the ledger that declares the sidecar.
    #[test]
    fn a_sidecar_prose_recipe_for_a_table_keeping_owner_must_pass_index_row() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let prompt = format!("To add: {LEDGER_F_CALL}");
        sidecar_fixture(root, "entry_prefix: F\n", &prompt, None);
        // `sidecar_fixture` writes an empty ledger body; give the owner its rows.
        put(
            root,
            "docs/trackers/l.md",
            &format!(
                "---\nkind: tracker\nexpects_augmentation: docs/augmentations/l.yaml\nentry_prefix: F\n---\n{F_ROWS}"
            ),
        );
        let scan = scan_sidecar_prompts(root);
        assert_eq!(scan.failures.len(), 1, "{:?}", scan.failures);
        assert!(
            scan.failures[0].contains("passes no index_row"),
            "{:?}",
            scan.failures
        );

        // And with no rows in the owner there is nothing to keep, so the same prompt is clean.
        sidecar_fixture(root, "entry_prefix: F\n", &prompt, None);
        let scan = scan_sidecar_prompts(root);
        assert!(scan.failures.is_empty(), "{:?}", scan.failures);
    }

    #[test]
    fn a_ledger_params_call_naming_its_sidecars_collection_is_clean() {
        let call = r###"doc(action="append_entry", id="x", entry_collection="issues", id_prefix="WIN", entry={a}, title=…, body=…, anchor_heading="## T")"###;
        let scan = ledger_scan_of("", call, Some("issues"));
        assert!(scan.failures.is_empty(), "{:?}", scan.failures);
        assert_eq!((scan.prose, scan.params), (0, 1));
    }

    #[test]
    fn a_ledger_params_call_naming_another_collection_is_refused() {
        let call = r###"doc(action="append_entry", id="x", entry_collection="tasks", id_prefix="WIN", entry={a}, title=…, body=…, anchor_heading="## T")"###;
        let scan = ledger_scan_of("", call, Some("issues"));
        assert_eq!(scan.failures.len(), 1, "{:?}", scan.failures);
        let f = &scan.failures[0];
        assert!(
            f.contains(r#"entry_collection="tasks""#) && f.contains("issues"),
            "{f}"
        );
    }

    #[test]
    fn a_ledger_params_call_with_no_sidecar_is_refused() {
        let call = r###"doc(action="append_entry", id="x", entry_collection="issues", id_prefix="WIN", entry={a}, title=…, body=…, anchor_heading="## T")"###;
        let scan = ledger_scan_of("", call, None);
        assert_eq!(scan.failures.len(), 1, "{:?}", scan.failures);
        assert!(
            scan.failures[0].contains("declares None"),
            "{:?}",
            scan.failures
        );
    }

    // ---- the section requirement on a params recipe (Plan C1 Task 6) ----
    //
    // `append_entry` writes a params entry into the markdown too and refuses a params call without
    // `title`, `body` and `anchor_heading` together, so a recipe that teaches the call without
    // them teaches a refusal. The gate's list of the three fields is tied to the refusal's own
    // text by `the_gates_section_arguments_are_the_ones_the_refusal_names`.

    const PARAMS_NO_SECTION: &str = r###"doc(action="append_entry", id="x", entry_collection="issues", id_prefix="WIN", entry={a})"###;

    #[test]
    fn a_params_call_without_a_section_is_a_recipe_finding() {
        // Mutation: drop the `params_section_finding` call from the sidecar scan -> no finding.
        let scan = scan_of("", PARAMS_NO_SECTION, Some("issues"));
        assert_eq!(scan.failures.len(), 1, "{:?}", scan.failures);
        let f = &scan.failures[0];
        assert!(
            f.contains("passes no title, body, anchor_heading"),
            "the finding must name every missing field: {f}"
        );
        assert!(
            f.contains("docs/augmentations/l.yaml"),
            "and the sidecar: {f}"
        );
    }

    #[test]
    fn a_params_call_missing_one_section_field_names_only_that_field() {
        // Load-bearing: `title` and `body` are present, so only `anchor_heading` may be named.
        let call = PARAMS_NO_SECTION.replace("entry={a}", "entry={a}, title=…, body=…");
        let scan = scan_of("", &call, Some("issues"));
        assert_eq!(scan.failures.len(), 1, "{:?}", scan.failures);
        assert!(
            scan.failures[0].contains("passes no anchor_heading, but"),
            "{:?}",
            scan.failures
        );
    }

    #[test]
    fn section_fields_named_only_inside_the_entry_object_do_not_count() {
        // Load-bearing: `entry={title, body, anchor_heading}` is nested, and the server reads the
        // top-level arguments. A scan that matched anywhere in the call would pass this recipe.
        let call = PARAMS_NO_SECTION.replace(
            "entry={a}",
            "entry={title=\"t\", body=\"b\", anchor_heading=\"## T\"}",
        );
        let scan = scan_of("", &call, Some("issues"));
        assert_eq!(scan.failures.len(), 1, "{:?}", scan.failures);
        assert!(
            scan.failures[0].contains("passes no title, body, anchor_heading"),
            "{:?}",
            scan.failures
        );
    }

    #[test]
    fn a_prose_recipe_is_not_asked_for_params_arguments() {
        // The prose path has its own all-or-none rule; the new condition reads params calls only.
        let scan = scan_of("entry_prefix: [R, W]\n", SIDECAR_R_CALL, None);
        assert!(scan.failures.is_empty(), "{:?}", scan.failures);
    }

    #[test]
    fn the_gates_section_arguments_are_the_ones_the_refusal_names() {
        // Ties `SECTION_ARGS` to the refusal text of `params_section_refusal`, the message an
        // agent meets when a params call lacks its section. What the call does with each field
        // is covered by `a_params_append_without_a_section_is_refused_and_allocates_nothing`.
        // Mutation: drop `body` from the refusal's "needs `title`, `body` and
        // `anchor_heading`" sentence, or add a field to `SECTION_ARGS` -> the lists differ.
        let text = super::params_section_refusal(&[]).to_string();
        let message = text.split(" (hint:").next().unwrap_or(&text);
        let named: Vec<&str> = message.split('`').skip(1).step_by(2).collect();
        assert_eq!(named, SECTION_ARGS, "{text}");
    }

    #[test]
    fn a_params_call_in_a_render_template_is_read_like_one_in_a_prompt() {
        // The librarian renders `render_template` into the context agents read, and its
        // `Append:` line is a recipe. Mutation: drop the `render_template_findings` call from
        // `scan_sidecar_prompts` -> no finding.
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let put_sidecar = |template: &str| {
            sidecar_fixture(root, "", "A plain ledger with no recipe.", Some("audits"));
            put(
                root,
                "docs/augmentations/l.yaml",
                &format!(
                    "prompt: p\nentry_collection: audits\nrender_template: {}\n",
                    serde_json::to_string(template).unwrap()
                ),
            );
        };
        put_sidecar("Append: `append_entry(entry_collection=\"audits\", id_prefix=\"A\")`.");
        let scan = scan_sidecar_prompts(root);
        assert_eq!(scan.failures.len(), 1, "{:?}", scan.failures);
        assert!(
            scan.failures[0].contains("docs/augmentations/l.yaml` render_template, call 1")
                && scan.failures[0].contains("passes no title, body, anchor_heading"),
            "{:?}",
            scan.failures
        );
        // A recipe that carries its section, a prose mention and a bare mention are clean.
        for clean in [
            "Append: `append_entry(entry_collection=\"audits\", id_prefix=\"A\", title=…, body=…, anchor_heading=\"## H\")`.",
            "Append: `doc(action=\"append_entry\", id_prefix=\"A\", title=…, body=…, anchor_heading=\"## H\")`.",
            "`append_entry` allocates the id.",
            "append_entry() allocates the id.",
        ] {
            put_sidecar(clean);
            let scan = scan_sidecar_prompts(root);
            assert!(scan.failures.is_empty(), "{clean}: {:?}", scan.failures);
        }
        // The second prompt spelling is read in a template too.
        put_sidecar("doc(append_entry, entry_collection=\"audits\", id_prefix=\"A\")");
        assert_eq!(scan_sidecar_prompts(root).failures.len(), 1);
    }

    #[test]
    fn a_taxonomy_params_recipe_without_a_section_is_a_finding() {
        // Mutation: drop `taxonomy_section_findings` from the `Shape::Params` arm -> no finding.
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(
            root,
            "docs/trackers/t.md",
            "---\nkind: tracker\nexpects_augmentation: docs/augmentations/t.yaml\n---\n# t\n",
        );
        put(
            root,
            "docs/augmentations/t.yaml",
            "prompt: p\nentry_collection: observations\n",
        );
        let row =
            |call: &str| format!("| h |\n| **T-N** | `docs/trackers/t.md` | x | `{call}` |\n");
        let r = Recipe {
            line: 2,
            label: "T-N".into(),
            id_prefix: "T".into(),
            target: "docs/trackers/t.md".into(),
            shape: Shape::Params {
                collection: "observations".into(),
            },
        };
        let bare = r###"doc(action="append_entry", id="t", entry_collection="observations", id_prefix="T", entry={…})"###;
        put(root, "docs/TAXONOMY.md", &row(bare));
        let out = check_main_taxonomy_recipes(root, std::slice::from_ref(&r));
        assert_eq!(out.len(), 1, "{out:?}");
        assert!(
            out[0].contains("docs/TAXONOMY.md:2 (T-N)")
                && out[0].contains("passes no title, body, anchor_heading"),
            "{out:?}"
        );

        let full = r###"doc(action="append_entry", id="t", entry_collection="observations", id_prefix="T", entry={…}, title=…, body=…, anchor_heading="## History")"###;
        put(root, "docs/TAXONOMY.md", &row(full));
        let out = check_main_taxonomy_recipes(root, std::slice::from_ref(&r));
        assert!(out.is_empty(), "{out:?}");
    }

    #[test]
    fn the_known_list_exempts_a_sectionless_recipe_and_only_that_one() {
        // A recipe at a listed (path, prefix) is exempt and recorded; the same recipe at any
        // other path is a finding. Mutation: drop the `is_known_sectionless` test -> the unlisted
        // recipe is exempt too, or the listed one is reported.
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let call = r###"doc(action="append_entry", id="x", entry_collection="claims", id_prefix="DC", entry={a})"###;
        for name in ["claim-decay.md", "other.md"] {
            put(
                root,
                &format!("docs/trackers/{name}"),
                &format!(
                    "---\nkind: tracker\nexpects_augmentation: docs/augmentations/l.yaml\n---\n{call}\n"
                ),
            );
        }
        put(
            root,
            "docs/augmentations/l.yaml",
            "prompt: p\nentry_collection: claims\n",
        );
        let scan = scan_ledger_recipes_against(root, &[("docs/trackers/claim-decay.md", "DC")]);
        assert_eq!(
            scan.known_sectionless,
            vec![("docs/trackers/claim-decay.md".to_string(), "DC".to_string())]
        );
        assert_eq!(scan.failures.len(), 1, "{:?}", scan.failures);
        assert!(
            scan.failures[0].contains("docs/trackers/other.md")
                && scan.failures[0].contains("anchor_heading"),
            "{:?}",
            scan.failures
        );
    }

    #[test]
    fn a_known_sectionless_recipe_that_gains_its_section_must_leave_the_list() {
        // Mutation: never report a stale known-list entry -> no finding.
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let call = r###"doc(action="append_entry", id="x", entry_collection="claims", id_prefix="DC", entry={a}, title=…, body=…, anchor_heading="## Template for new entries")"###;
        put(
            root,
            "docs/trackers/claim-decay.md",
            &format!(
                "---\nkind: tracker\nexpects_augmentation: docs/augmentations/l.yaml\n---\n{call}\n"
            ),
        );
        put(
            root,
            "docs/augmentations/l.yaml",
            "prompt: p\nentry_collection: claims\n",
        );
        let known = [
            ("docs/trackers/claim-decay.md", "DC"),
            ("docs/trackers/windows-platform-support.md", "WIN"),
        ];
        let scan = scan_ledger_recipes_against(root, &known);
        assert!(scan.failures.is_empty(), "{:?}", scan.failures);
        assert!(scan.known_sectionless.is_empty());
        let findings = ledger_findings_against(&scan, &known);
        let stale: Vec<&String> = findings
            .iter()
            .filter(|f| {
                f.contains("KNOWN_SECTIONLESS_LEDGER_RECIPES names `docs/trackers/claim-decay.md`")
            })
            .collect();
        assert_eq!(stale.len(), 1, "{findings:?}");
        // The other listed recipe is absent from this fixture, so it is stale as well.
        assert_eq!(findings.len(), 2, "{findings:?}");
    }

    #[test]
    fn a_call_that_is_only_an_ellipsis_is_a_counted_mention_not_a_finding() {
        let scan = ledger_scan_of(
            "",
            r#"Append with ONE doc(action="append_entry", …) call."#,
            None,
        );
        assert!(scan.failures.is_empty(), "{:?}", scan.failures);
        assert_eq!((scan.mentions, scan.prose, scan.params), (1, 0, 0));
        // The ASCII spelling is the same sentence.
        let ascii = ledger_scan_of(
            "",
            r#"Append with ONE doc(action="append_entry", ...) call."#,
            None,
        );
        assert!(ascii.failures.is_empty(), "{:?}", ascii.failures);
        assert_eq!(ascii.mentions, 1);
    }
    #[test]
    fn a_mention_in_the_second_spelling_is_counted_too() {
        // Load-bearing: `doc(append_entry, …)` carries no `action="…"` prefix, so a mention rule that
        // strips only that spelling files this sentence as a call with no `id_prefix`.
        let scan = ledger_scan_of("", "Append with ONE doc(append_entry, …) call.", None);
        assert!(scan.failures.is_empty(), "{:?}", scan.failures);
        assert_eq!((scan.mentions, scan.prose, scan.params), (1, 0, 0));
    }

    #[test]
    fn a_call_with_other_arguments_and_no_id_prefix_is_a_finding_not_a_mention() {
        // Load-bearing: the mention rule is EXACT. Widened to "no id_prefix", this real recipe
        // would be swallowed as a sentence about the form and pass unchecked.
        let scan = ledger_scan_of(
            "entry_prefix: F\n",
            r#"doc(action="append_entry", id="x", title="t")"#,
            None,
        );
        assert_eq!(scan.mentions, 0);
        assert_eq!(scan.failures.len(), 1, "{:?}", scan.failures);
        assert!(
            scan.failures[0].contains("passes no id_prefix"),
            "{:?}",
            scan.failures
        );
    }

    /// FR (inbox 2026-11-21): a prose quote of the call shape is reported as a call with no
    /// `id_prefix`, and the finding named only the writer's assumed mistake. It now names the
    /// quoted-shape cause too, at both scan sites (a ledger recipe and a sidecar prompt).
    #[test]
    fn a_no_id_prefix_finding_names_a_quoted_call_shape_as_a_possible_cause() {
        let scan = ledger_scan_of(
            "entry_prefix: F\n",
            r#"doc(action="append_entry", id="x", title="t")"#,
            None,
        );
        assert_eq!(scan.failures.len(), 1, "{:?}", scan.failures);
        assert!(
            scan.failures[0].contains("passes no id_prefix")
                && scan.failures[0].contains("quotes the call shape in prose"),
            "{:?}",
            scan.failures
        );
        let text = no_id_prefix_finding("`x` prompt, call 1");
        assert!(text.starts_with("`x` prompt, call 1: "), "{text}");
        assert!(text.contains("name the recipe in words"), "{text}");
    }

    #[test]
    fn a_ledger_call_with_an_uncitable_prefix_is_refused_before_either_branch() {
        // Declared, so the declared-prefix arm would ACCEPT it: only the shape check refuses.
        let call = LEDGER_F_CALL.replace(r#"id_prefix="F""#, r#"id_prefix="toolong""#);
        let scan = ledger_scan_of("entry_prefix: toolong\n", &call, None);
        assert_eq!(scan.failures.len(), 1, "{:?}", scan.failures);
        assert!(
            scan.failures[0].contains("[A-Z]{1,3}"),
            "{:?}",
            scan.failures
        );
    }

    #[test]
    fn a_ledger_call_that_never_closes_is_a_finding() {
        let scan = ledger_scan_of(
            "entry_prefix: F\n",
            r#"doc(action="append_entry", id="x", id_prefix="F""#,
            None,
        );
        assert_eq!(scan.failures.len(), 1, "{:?}", scan.failures);
        assert!(
            scan.failures[0].contains("never closes"),
            "{:?}",
            scan.failures
        );
    }

    #[test]
    fn the_second_spelling_is_read_in_a_ledger_too() {
        // A wrong prefix, so a clean parse cannot satisfy this: only a READ call can fail.
        let scan = ledger_scan_of(
            "entry_prefix: F\n",
            r#"Call doc(append_entry, id_prefix="Q", title=…) to add."#,
            None,
        );
        assert_eq!(scan.failures.len(), 1, "{:?}", scan.failures);
    }

    #[test]
    fn a_call_inside_an_html_comment_is_read() {
        // The shipped template keeps its own recipe in a comment, so a scan of the RENDERED text
        // would see none of the 18 calls that live there.
        let body =
            format!("<!-- Insert above this line with ONE call:\n\n   {LEDGER_F_CALL}\n-->\n");
        let scan = ledger_scan_of("entry_prefix: Q\n", &body, None);
        assert_eq!(scan.failures.len(), 1, "{:?}", scan.failures);
    }

    #[test]
    fn every_call_in_a_ledger_is_checked_and_a_finding_names_its_line() {
        // Load-bearing: the FIRST call is in the second spelling and is the bad one; the second
        // is also bad. Order is by position, and both are reported.
        // Lines: 1-4 frontmatter, 5 heading, 6 blank, 7 the second-spelling call, 8 the other.
        let body = "# t\n\ndoc(append_entry, id_prefix=\"Q\", title=…)\ndoc(action=\"append_entry\", id=\"x\", id_prefix=\"Z\", title=…)\n";
        let scan = ledger_scan_of("entry_prefix: F\n", body, None);
        assert_eq!(scan.failures.len(), 2, "{:?}", scan.failures);
        assert!(
            scan.failures[0].contains("docs/trackers/l.md:7"),
            "{:?}",
            scan.failures
        );
        assert!(
            scan.failures[1].contains("docs/trackers/l.md:8"),
            "{:?}",
            scan.failures
        );
    }

    #[test]
    fn only_markdown_files_directly_under_the_ledger_dir_are_ledgers() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        ledger_fixture(root, "entry_prefix: F\n", "no calls here\n", None);
        // Both would be findings if read; neither is a ledger.
        put(root, "docs/trackers/notes.txt", LEDGER_F_CALL);
        put(root, "docs/trackers/sub/deeper.md", LEDGER_F_CALL);
        let scan = scan_ledger_recipes(root);
        assert!(scan.failures.is_empty(), "{:?}", scan.failures);
        assert_eq!(scan.ledgers, 1);
    }

    #[test]
    fn a_ledger_that_does_not_read_is_a_finding() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        // Frontmatter that opens and never parses.
        put(
            root,
            "docs/trackers/broken.md",
            "---\nkind: [unclosed\n---\nbody\n",
        );
        // A directory named like a ledger: listed by read_dir, unreadable as text.
        std::fs::create_dir_all(root.join("docs/trackers/dir.md")).unwrap();
        let scan = scan_ledger_recipes(root);
        assert_eq!(scan.failures.len(), 2, "{:?}", scan.failures);
        assert!(
            scan.failures
                .iter()
                .any(|f| f.contains("broken.md") && f.contains("does not parse")),
            "{:?}",
            scan.failures
        );
        assert!(
            scan.failures
                .iter()
                .any(|f| f.contains("dir.md") && f.contains("cannot be read")),
            "{:?}",
            scan.failures
        );
        assert_eq!(scan.ledgers, 0);
    }

    // ── Surface four: TAXONOMY's own other recipe-bearing tables ──────────────────────────────
    //
    // `## Work-stream-specific prefixes` carries two tables the Main-taxonomy gate never reads: the
    // resume queues (`| Prefix | Tracker | Stream |`, every row prose, the recipe written once below
    // the table) and the work-stream ledgers (`| Prefix | Ledger | Captures | Entries | Append |`,
    // the shape in the last column). Both name a tracker by bare filename under `docs/trackers/`.
    // The checks are the existing ones, so only the row grammar is new. Tables are recognised by
    // their EXACT header, because `### Measured drift` sits inside this section and holds a table
    // whose first header cell is also `Prefix`; a row that mentions append_entry in a table this
    // scanner does not read is a finding, so a third layout cannot pass unchecked.

    const WORK_STREAM_SECTION: &str = "## Work-stream-specific prefixes";

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Table {
        ResumeQueue,
        WorkStream,
    }

    #[derive(Debug, Default)]
    struct WorkStreamScan {
        resume_rows: usize,
        work_stream_rows: usize,
        recipes: Vec<Recipe>,
        unparseable: Vec<String>,
    }

    /// The cells of a table line, trimmed. A row's own `|` inside a code span is not escaped in this
    /// file, so only the first cells and the LAST are trusted by callers.
    fn table_cells(line: &str) -> Vec<&str> {
        line.trim_start_matches('|')
            .trim_end()
            .trim_end_matches('|')
            .split(" | ")
            .map(str::trim)
            .collect()
    }

    fn header_kind(cells: &[&str]) -> Option<Table> {
        match cells {
            ["Prefix", "Tracker", "Stream"] => Some(Table::ResumeQueue),
            ["Prefix", "Ledger", "Captures", "Entries", "Append"] => Some(Table::WorkStream),
            _ => None,
        }
    }

    /// First backticked `*.md` token of `cell`, as a repo-relative path under `docs/trackers/`.
    fn bare_tracker_path(cell: &str) -> Option<String> {
        cell.split('`')
            .skip(1)
            .step_by(2)
            .find(|s| s.ends_with(".md"))
            .map(|s| format!("docs/trackers/{s}"))
    }

    fn scan_work_stream_tables(text: &str) -> WorkStreamScan {
        let mut scan = WorkStreamScan::default();
        let mut fence = FenceState::new();
        let mut in_section = false;
        // The table the current run of `|` lines belongs to; `None` between tables and inside one
        // whose header this scanner does not read.
        let mut table: Option<Table> = None;
        for (idx, line) in text.lines().enumerate() {
            if fence.feed(line) || fence.in_fence() {
                continue;
            }
            if line.starts_with("## ") {
                in_section = line.starts_with(WORK_STREAM_SECTION);
                table = None;
                continue;
            }
            if !in_section {
                continue;
            }
            if !line.starts_with('|') {
                table = None;
                continue;
            }
            let cells = table_cells(line);
            if let Some(kind) = header_kind(&cells) {
                table = Some(kind);
                continue;
            }
            let row = idx + 1;
            let mentions = line.contains("append_entry");
            let Some(kind) = table else {
                if mentions {
                    scan.unparseable.push(format!(
                        "{}: a table row mentions append_entry but sits in a table \
                     whose header this scanner does not read, so no recipe is read from it",
                        at(row, cells[0].trim_matches('*'))
                    ));
                }
                continue;
            };
            if !line.starts_with("| **") {
                if mentions {
                    scan.unparseable.push(format!(
                        "{}: a row mentions append_entry but has no bold `| **X-N** |` \
                     label, so no recipe is read from it",
                        at(row, cells[0].trim_matches('*'))
                    ));
                }
                continue;
            }
            let label = cells[0].trim_matches('*').to_string();
            let want_cells = match kind {
                Table::ResumeQueue => 3,
                Table::WorkStream => 5,
            };
            match kind {
                Table::ResumeQueue => scan.resume_rows += 1,
                Table::WorkStream => scan.work_stream_rows += 1,
            }
            if cells.len() < want_cells {
                scan.unparseable.push(format!(
                    "{}: the row has {} cell(s), the table's header has {want_cells}",
                    at(row, &label),
                    cells.len()
                ));
                continue;
            }
            let Some(id_prefix) = label.strip_suffix("-N") else {
                scan.unparseable.push(format!(
                    "{}: the label is not `PREFIX-N`, so no id_prefix is read from it",
                    at(row, &label)
                ));
                continue;
            };
            let Some(target) = bare_tracker_path(cells[1]) else {
                scan.unparseable.push(format!(
                    "{}: the tracker cell names no backticked `*.md` file",
                    at(row, &label)
                ));
                continue;
            };
            let shape = match kind {
                Table::ResumeQueue => Shape::Prose,
                Table::WorkStream => {
                    let append = cells[cells.len() - 1].trim_matches('`');
                    match top_level_arg(append, "entry_collection") {
                        Some(collection) => Shape::Params { collection },
                        None if append == "prose" => Shape::Prose,
                        None => {
                            scan.unparseable.push(format!(
                                "{}: the Append cell `{append}` is neither `prose` nor \
                             `entry_collection=\"…\"`, so a third spelling is not read and would pass \
                             unchecked",
                                at(row, &label)
                            ));
                            continue;
                        }
                    }
                }
            };
            scan.recipes.push(Recipe {
                line: row,
                label: label.clone(),
                id_prefix: id_prefix.to_string(),
                target,
                shape,
            });
        }
        scan
    }

    /// Each recipe against the check for its shape. A work-stream row is never a template: the
    /// scanner only builds `Prose` and `Params`, so that arm reports rather than panics and is
    /// otherwise unreachable.
    fn check_work_stream_recipes(root: &Path, recipes: &[Recipe]) -> Vec<String> {
        recipes
            .iter()
            .flat_map(|r| match &r.shape {
                Shape::Prose => check_prose(root, r)
                    .into_iter()
                    .chain(taxonomy_index_row_findings(root, r))
                    .collect::<Vec<_>>(),
                Shape::Params { collection } => check_params(root, r, collection)
                    .into_iter()
                    .collect::<Vec<_>>(),
                Shape::Template => vec![format!(
                    "{}: a work-stream row cannot be a template recipe",
                    r.at()
                )],
            })
            .collect()
    }

    // Not extended with the params-section requirement, deliberately: the FND and FT `Append`
    // cells of the work-stream table are `entry_collection="…"` SHAPE LABELS that name a
    // collection and no call arguments (`scan_work_stream_tables` builds `Shape::Params` from
    // them), so they state nothing the section requirement contradicts. The call recipes live in
    // the Main taxonomy table, which `every_taxonomy_append_entry_recipe_is_one_the_code_accepts`
    // checks.

    #[test]
    fn every_work_stream_taxonomy_recipe_is_one_the_code_accepts() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let text =
            std::fs::read_to_string(root.join("docs/TAXONOMY.md")).expect("docs/TAXONOMY.md");
        let scan = scan_work_stream_tables(&text);
        let params = scan
            .recipes
            .iter()
            .filter(|r| matches!(r.shape, Shape::Params { .. }))
            .count();
        let population = format!(
            "examined {} resume-queue row(s) and {} work-stream row(s): {} prose, {params} params",
            scan.resume_rows,
            scan.work_stream_rows,
            scan.recipes.len() - params
        );
        assert!(
            scan.resume_rows > 0 && scan.work_stream_rows > 0 && params > 0,
            "the scanner lost a whole table or a whole shape — this is not a clean corpus. {population}"
        );
        assert!(
            scan.unparseable.is_empty(),
            "{}",
            report(&scan.unparseable, &population)
        );
        let failures = check_work_stream_recipes(&root, &scan.recipes);
        assert!(failures.is_empty(), "{}", report(&failures, &population));
    }

    const WS_FIXTURE: &str = "\
## Main taxonomy
| Prefix | Tracker | Stream |
| **ZZ-N** | `before.md` | before the section |

## Work-stream-specific prefixes (not durable taxonomy slots)

| Prefix | Tracker | Stream |
|---|---|---|
| **SV-N** | `resume-a.md` (`abc123`) | stream a |
| **GG-N** | `resume-b.md` | stream b |

### Measured drift
| Prefix | Files | Why no row |
|---|---:|---|
| `C` | 10 | local |

| Prefix | Ledger | Captures | Entries | Append |
|---|---|---|---:|---|
| **AA-N** | `aa.md` (`id`) | a thing | 21 | prose |
| **FND-N** | `fnd.md` | findings | 18 | `entry_collection=\"findings\"` |

## Next section
| Prefix | Tracker | Stream |
| **QQ-N** | `after.md` | after the section |
";

    #[test]
    fn the_work_stream_scanner_reads_both_tables_and_only_inside_the_section() {
        let scan = scan_work_stream_tables(WS_FIXTURE);
        assert!(scan.unparseable.is_empty(), "{:?}", scan.unparseable);
        assert_eq!((scan.resume_rows, scan.work_stream_rows), (2, 2));
        let got: Vec<(&str, &str, &str, Shape)> = scan
            .recipes
            .iter()
            .map(|r| {
                (
                    r.label.as_str(),
                    r.id_prefix.as_str(),
                    r.target.as_str(),
                    r.shape.clone(),
                )
            })
            .collect();
        assert_eq!(
            got,
            vec![
                ("SV-N", "SV", "docs/trackers/resume-a.md", Shape::Prose),
                ("GG-N", "GG", "docs/trackers/resume-b.md", Shape::Prose),
                ("AA-N", "AA", "docs/trackers/aa.md", Shape::Prose),
                (
                    "FND-N",
                    "FND",
                    "docs/trackers/fnd.md",
                    Shape::Params {
                        collection: "findings".into()
                    }
                ),
            ]
        );
        // The row's line is a 1-based line of the file, so a finding points at the row.
        let sv = &scan.recipes[0];
        assert_eq!(
            WS_FIXTURE
                .lines()
                .nth(sv.line - 1)
                .unwrap()
                .split(" | ")
                .next(),
            Some("| **SV-N**")
        );
    }

    #[test]
    fn a_third_append_spelling_is_a_finding_not_a_skip() {
        let text = WS_FIXTURE.replace("| prose |", "| sometimes prose |");
        let scan = scan_work_stream_tables(&text);
        assert_eq!(scan.unparseable.len(), 1, "{:?}", scan.unparseable);
        assert!(
            scan.unparseable[0].contains("AA-N"),
            "{:?}",
            scan.unparseable
        );
        assert!(
            !scan.recipes.iter().any(|r| r.label == "AA-N"),
            "an unread row must not also be checked as prose"
        );
    }

    #[test]
    fn a_row_that_is_not_a_prefix_dash_n_label_is_a_finding() {
        let text = WS_FIXTURE.replace("**GG-N**", "**GG**");
        let scan = scan_work_stream_tables(&text);
        assert_eq!(scan.unparseable.len(), 1, "{:?}", scan.unparseable);
        assert!(scan.unparseable[0].contains("GG"), "{:?}", scan.unparseable);
    }

    #[test]
    fn a_short_row_is_a_finding_not_a_panic() {
        let text = WS_FIXTURE.replace(
            "| **FND-N** | `fnd.md` | findings | 18 | `entry_collection=\"findings\"` |",
            "| **FND-N** | `fnd.md` |",
        );
        let scan = scan_work_stream_tables(&text);
        assert_eq!(scan.unparseable.len(), 1, "{:?}", scan.unparseable);
        assert!(
            scan.unparseable[0].contains("FND-N"),
            "{:?}",
            scan.unparseable
        );
    }

    #[test]
    fn a_row_naming_no_tracker_file_is_a_finding() {
        let text = WS_FIXTURE.replace("`resume-b.md`", "no backticked file");
        let scan = scan_work_stream_tables(&text);
        assert_eq!(scan.unparseable.len(), 1, "{:?}", scan.unparseable);
        assert!(
            scan.unparseable[0].contains("GG-N"),
            "{:?}",
            scan.unparseable
        );
    }

    #[test]
    fn a_row_in_a_table_whose_header_is_not_read_is_a_finding_only_if_it_mentions_append_entry() {
        // Load-bearing: this table's header is one the scanner does not read, and its row is
        // bold-labelled like the real ones. Silence here would mean a third table layout passes
        // unchecked; but the `### Measured drift` table in the real file must stay quiet.
        let quiet = format!(
            "{WS_FIXTURE}\n## Work-stream-specific prefixes again\n| Prefix | Other |\n|---|---|\n| **XX-N** | nothing here |\n"
        );
        assert!(
            scan_work_stream_tables(&quiet).unparseable.is_empty(),
            "{:?}",
            scan_work_stream_tables(&quiet).unparseable
        );
        let loud = format!(
            "{WS_FIXTURE}\n## Work-stream-specific prefixes again\n| Prefix | Other |\n|---|---|\n| **XX-N** | `doc(action=\"append_entry\")` |\n"
        );
        let scan = scan_work_stream_tables(&loud);
        assert_eq!(scan.unparseable.len(), 1, "{:?}", scan.unparseable);
        assert!(
            scan.unparseable[0].contains("XX-N"),
            "{:?}",
            scan.unparseable
        );
    }

    #[test]
    fn a_row_without_a_bold_label_is_a_finding_only_if_it_mentions_append_entry() {
        // In a table the scanner DOES read, so only the label rule can decide: the row below is
        // otherwise a perfectly good resume-queue row.
        let quiet = WS_FIXTURE.replace("| **GG-N** |", "| GG-N |");
        let scan = scan_work_stream_tables(&quiet);
        assert!(scan.unparseable.is_empty(), "{:?}", scan.unparseable);
        assert_eq!(
            scan.resume_rows, 1,
            "an unlabelled row is not a row of the table"
        );
        let loud = WS_FIXTURE.replace(
            "| **GG-N** | `resume-b.md` | stream b |",
            "| GG-N | `resume-b.md` | `doc(action=\"append_entry\")` |",
        );
        let scan = scan_work_stream_tables(&loud);
        assert_eq!(scan.unparseable.len(), 1, "{:?}", scan.unparseable);
        assert!(
            scan.unparseable[0].contains("GG-N"),
            "{:?}",
            scan.unparseable
        );
    }

    #[test]
    fn a_table_kind_does_not_leak_into_the_next_table_or_the_next_heading() {
        // Load-bearing: both rows are bold-labelled and mention append_entry. Were the previous
        // table's kind still in force they would be READ as that table's rows (and counted), not
        // reported as rows of a table whose header the scanner does not know.
        let after_blank = format!(
            "{WS_FIXTURE}\n## Work-stream-specific prefixes again\n| Prefix | Tracker | Stream |\n|---|---|---|\n| **A-N** | `a.md` | s |\n\n| Prefix | Other |\n|---|---|\n| **XX-N** | `doc(action=\"append_entry\")` |\n"
        );
        let scan = scan_work_stream_tables(&after_blank);
        assert_eq!(scan.resume_rows, 3, "the A-N row is a real resume row");
        assert_eq!(scan.unparseable.len(), 1, "{:?}", scan.unparseable);
        assert!(
            scan.unparseable[0].contains("XX-N"),
            "{:?}",
            scan.unparseable
        );
        let after_heading = format!(
            "{WS_FIXTURE}\n## Work-stream-specific prefixes again\n| Prefix | Tracker | Stream |\n|---|---|---|\n| **A-N** | `a.md` | s |\n## Work-stream-specific prefixes once more\n| **XX-N** | `doc(action=\"append_entry\")` |\n"
        );
        let scan = scan_work_stream_tables(&after_heading);
        assert_eq!(scan.resume_rows, 3, "the A-N row is a real resume row");
        assert_eq!(scan.unparseable.len(), 1, "{:?}", scan.unparseable);
        assert!(
            scan.unparseable[0].contains("XX-N"),
            "{:?}",
            scan.unparseable
        );
    }

    #[test]
    fn a_row_short_of_its_tables_cells_is_a_finding_for_each_table() {
        // Load-bearing: each is ONE cell short of its own table, so a count that is right for the
        // other table (3 for the work-stream table, 5 for the resume queue) cannot refuse both.
        let resume = WS_FIXTURE.replace(
            "| **SV-N** | `resume-a.md` (`abc123`) | stream a |",
            "| **SV-N** | `resume-a.md` (`abc123`) |",
        );
        let scan = scan_work_stream_tables(&resume);
        assert_eq!(scan.unparseable.len(), 1, "{:?}", scan.unparseable);
        assert!(
            scan.unparseable[0].contains("SV-N"),
            "{:?}",
            scan.unparseable
        );
        let work_stream = WS_FIXTURE.replace(
            "| **AA-N** | `aa.md` (`id`) | a thing | 21 | prose |",
            "| **AA-N** | `aa.md` (`id`) | a thing | prose |",
        );
        let scan = scan_work_stream_tables(&work_stream);
        assert_eq!(scan.unparseable.len(), 1, "{:?}", scan.unparseable);
        assert!(
            scan.unparseable[0].contains("AA-N"),
            "{:?}",
            scan.unparseable
        );
    }

    #[test]
    fn the_tracker_is_the_first_md_file_not_the_first_backticked_token() {
        // Load-bearing: an artifact id is backticked BEFORE the file here.
        let text = WS_FIXTURE.replace("`resume-a.md` (`abc123`)", "(`abc123`) `resume-a.md`");
        let scan = scan_work_stream_tables(&text);
        assert!(scan.unparseable.is_empty(), "{:?}", scan.unparseable);
        assert_eq!(scan.recipes[0].target, "docs/trackers/resume-a.md");
    }

    #[test]
    fn a_backticked_prose_append_cell_is_still_prose() {
        let text = WS_FIXTURE.replace("| 21 | prose |", "| 21 | `prose` |");
        let scan = scan_work_stream_tables(&text);
        assert!(scan.unparseable.is_empty(), "{:?}", scan.unparseable);
        let aa = scan.recipes.iter().find(|r| r.label == "AA-N").unwrap();
        assert_eq!(aa.shape, Shape::Prose);
    }

    #[test]
    fn the_append_cell_is_the_last_cell_even_when_an_earlier_cell_holds_a_pipe() {
        // Load-bearing: the Captures cell holds ` | `, which this file does not escape, so the row
        // splits into SIX cells and the Append cell is not the fifth.
        let text = WS_FIXTURE.replace("| a thing | 21 |", "| a | b thing | 21 |");
        let scan = scan_work_stream_tables(&text);
        assert!(scan.unparseable.is_empty(), "{:?}", scan.unparseable);
        let aa = scan.recipes.iter().find(|r| r.label == "AA-N").unwrap();
        assert_eq!(aa.shape, Shape::Prose);
    }

    #[test]
    fn a_work_stream_table_inside_a_fence_is_not_read() {
        let text = format!("```\n{WS_FIXTURE}```\n");
        let scan = scan_work_stream_tables(&text);
        assert_eq!(scan.recipes.len(), 0, "{:?}", scan.recipes);
        assert_eq!((scan.resume_rows, scan.work_stream_rows), (0, 0));
    }

    /// Ledgers `docs/trackers/{aa,fnd}.md`: `aa` declares `AA`; `fnd` names a sidecar whose collection
    /// is `findings`.
    fn work_stream_tree(root: &Path) {
        put(
            root,
            "docs/trackers/aa.md",
            "---\nkind: tracker\nentry_prefix: AA\n---\n# aa\n",
        );
        put(
            root,
            "docs/trackers/fnd.md",
            "---\nkind: tracker\nexpects_augmentation: docs/augmentations/fnd.yaml\n---\n# fnd\n",
        );
        put(
            root,
            "docs/augmentations/fnd.yaml",
            "prompt: p\nentry_collection: findings\n",
        );
    }

    fn ws_recipe(label: &str, target: &str, shape: Shape) -> Recipe {
        Recipe {
            line: 7,
            label: label.into(),
            id_prefix: label.trim_end_matches("-N").into(),
            target: target.into(),
            shape,
        }
    }

    #[test]
    fn work_stream_recipes_are_checked_with_the_checks_for_their_shape() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        work_stream_tree(root);
        let clean = [
            ws_recipe("AA-N", "docs/trackers/aa.md", Shape::Prose),
            ws_recipe(
                "FND-N",
                "docs/trackers/fnd.md",
                Shape::Params {
                    collection: "findings".into(),
                },
            ),
        ];
        let failures = check_work_stream_recipes(root, &clean);
        assert!(failures.is_empty(), "{failures:?}");
        // A prose row whose ledger declares another prefix: only the PROSE check can refuse it.
        let wrong_prefix = [ws_recipe("ZZ-N", "docs/trackers/aa.md", Shape::Prose)];
        let failures = check_work_stream_recipes(root, &wrong_prefix);
        assert_eq!(failures.len(), 1, "{failures:?}");
        assert!(
            failures[0].contains("is not declared by this ledger"),
            "{failures:?}"
        );
        // A params row naming another collection: only the PARAMS check can refuse it.
        let wrong_collection = [ws_recipe(
            "FND-N",
            "docs/trackers/fnd.md",
            Shape::Params {
                collection: "tasks".into(),
            },
        )];
        let failures = check_work_stream_recipes(root, &wrong_collection);
        assert_eq!(failures.len(), 1, "{failures:?}");
        assert!(
            failures[0].contains("declares Some(\"findings\")"),
            "{failures:?}"
        );
        // A row whose tracker is gone is named, with the row's line.
        let gone = [ws_recipe("AA-N", "docs/trackers/missing.md", Shape::Prose)];
        let failures = check_work_stream_recipes(root, &gone);
        assert_eq!(failures.len(), 1, "{failures:?}");
        assert!(failures[0].contains("docs/TAXONOMY.md:7"), "{failures:?}");
    }
}
