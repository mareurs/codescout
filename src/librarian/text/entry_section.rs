//! An entry of a ledger as committed markdown: the section that defines its token, the index row
//! beside it, the frontmatter that declares the id namespace and the high-water mark that counts
//! it. The functions read no database: most take text and give text, `prefix_owners_among` reads
//! documents through `ReadDoor` and `today_iso` reads the clock.
//!
//! The allocator `append_entry` runs (`entry_alloc::allocate`), the prefix-owner refusal of
//! `doc(create)`, `doc(update)` and `rekey_prefix`, and the cutover call these.

use crate::librarian::tools::LibrarianRecoverableError;
use anyhow::Result;
use serde_json::Value;

/// Frontmatter key by which an artifact declares itself a ledger owning an id
/// namespace. Lives in **frontmatter**, not in the augmentation, because a
/// ledger's identity has to travel with the repo: the catalog is machine-local
/// and git-ignored, so an augmentation-based declaration is absent in a fresh
/// clone (HY-10).
pub const ENTRY_PREFIX_KEY: &str = "entry_prefix";

/// Frontmatter key prefix for a ledger's committed high-water mark, one key per
/// declared namespace: `entry_high_water_HY: 11`.
///
/// **Per-prefix scalar keys rather than one nested map**, because the surgical
/// frontmatter writers operate on single `key: value` lines
/// (`frontmatter::upsert_int_line`), and the alternative — re-emitting the whole
/// block to hold a map — reformats hand-authored files (BL-34). A ledger owning two
/// namespaces gets two independent keys, which is also what keeps the two counters
/// independently updatable without a read-modify-write over a shared value.
pub const ENTRY_HIGH_WATER_PREFIX: &str = "entry_high_water_";

/// The frontmatter key holding `id_prefix`'s committed high-water mark.
pub fn entry_high_water_key(id_prefix: &str) -> String {
    format!("{ENTRY_HIGH_WATER_PREFIX}{id_prefix}")
}

/// A body section for the allocator to write in the same file write that records the
/// high-water mark.
///
/// **Why the allocator writes it rather than the caller.** The allocator already writes the
/// file: it splices `entry_high_water_<PREFIX>` into frontmatter in the same string
/// ([`entry_text`](crate::librarian::text::twin_write::entry_text)). A caller that wrote the
/// section afterwards would do a second read-modify-write of the file, so a peer session
/// allocating on the same file in between gets clobbered — and what gets clobbered is
/// the peer's committed mark, walking the counter BACKWARDS. That is the reissue
/// defect `docs/issues/archive/2026-08-17-ledger-id-reissue-silently-repoints-citations.md`
/// closed, reintroduced by the back door. One file write, one transaction.
///
/// The already-accepted failure mode is unchanged: a crash before the write leaks an
/// integer, which every ledger convention here tolerates. A clobbered peer mark is
/// not tolerable, and that is the difference.
/// A row to write into the ledger's index table, in the SAME file write as the
/// section. Direction (3) of
/// `docs/issues/archive/2026-09-02-append-entry-two-call-protocol-manufactures-a-capture-window.md`:
/// the two-call protocol guarantees an interval in which the ledger holds an entry
/// no row names, and no discipline available to the caller closes it — writing the
/// row first is forbidden, because the allocator counts a row as a claimed id.
///
/// One struct rather than two `Option`s on [`PendingSection`], so "a row with no
/// anchor" is unrepresentable instead of refused at runtime.
#[derive(Debug, Clone)]
pub struct PendingIndexRow {
    /// The row text, with `{id}` substituted for the allocated id. A template
    /// rather than a literal because the caller cannot know the id before the
    /// call — that is the same reason the heading is formatted here and not by
    /// the caller.
    pub row: String,
    /// Existing line to insert the row immediately AFTER. Explicit, never
    /// inferred: for a newest-first table this is the separator (`|---|---|`).
    /// Same law as [`PendingSection::anchor_heading`]
    /// (`docs/boxes/knowledge/adr/2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and.md`) \u2014 a wrong
    /// guess about placement on a WRITE needs manual repair.
    pub after_line: RowAnchor,
}

/// Where a [`PendingIndexRow`] is to be placed.
///
/// **Both variants name an EXPLICIT target; neither infers one.** That distinction is
/// the whole reason this is an enum rather than `Option<String>`:
/// `docs/adrs/2026-07-10-repair-and-continue-input-handling.md (deleted; git log --all -- docs/adrs/2026-07-10-repair-and-continue-input-handling.md finds it)` § *The boundary* (the decision is now `docs/boxes/knowledge/adr/2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and.md`)
/// permits accepting an explicit write target and forbids guessing one, and
/// `None` would have re-admitted exactly the state [`PendingIndexRow`]'s own doc
/// says must stay unrepresentable — a row with no anchor at all.
#[derive(Debug, Clone)]
pub enum RowAnchor {
    /// The caller named the line verbatim, per call.
    Explicit(String),
    /// The caller deferred to the ARTIFACT's own [`SNAPSHOT_ANCHOR_KEY`] frontmatter
    /// declaration — still an explicit target, named once by the author in a file
    /// that travels with the repo instead of once per call.
    ///
    /// Resolution happens in [`splice_pending_section`], which already holds the whole
    /// document (frontmatter included) inside the caller's transaction, so the anchor
    /// is read from the same bytes the row is spliced into. Resolving it earlier, at
    /// the tool boundary, would read the file a second time and could observe a
    /// different version than the one written.
    ///
    /// Refuses rather than falling back when the artifact declares no anchor, or when
    /// the declaration matches no line or several: a row placed in a guessed table is
    /// the defect this mechanism exists to prevent, and a wrong guess on a write needs
    /// manual repair.
    Declared,
}

#[derive(Debug, Clone)]
pub struct PendingSection {
    /// Entry title. The allocator formats the heading as `<level> <ID> — <title>`,
    /// which is exactly `link_scan`'s `def_re` shape — so an entry written this way
    /// can never be born undefined. Callers never format the heading themselves;
    /// that is the whole point (CAP-5 defect class 2).
    pub title: String,
    /// Section prose, written beneath the heading — but not always verbatim: the
    /// allocator prepends a default `**Valid:** dated <today>` line when `body`
    /// declares no class, leaves `body` untouched when it already declares one,
    /// and refuses the whole call (no id allocated, nothing written) when the
    /// declaration it does carry fails to parse.
    pub body: String,
    /// Existing heading to insert BEFORE. Required rather than optional: a wrong
    /// guess about placement on a WRITE needs manual repair, and this project's
    /// input-handling law is that writes accept an explicit target and never infer
    /// one (`docs/boxes/knowledge/adr/2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and.md`).
    pub anchor_heading: String,
    /// Optional index-table row, written in the same `fs::write` as the section.
    /// `None` leaves the ledger's table alone, which is correct for the 28 of 49
    /// guarded ledgers that keep no row table (measured 2026-09-07).
    pub index_row: Option<PendingIndexRow>,
}

/// The id namespaces a parsed frontmatter block declares via `entry_prefix`.
///
/// Extracted from the allocator's body so it can be driven by
/// `both_entry_prefix_readers_agree_on_every_yaml_form` alongside the guard's
/// independent text-level reader
/// (`crate::util::librarian_guard::declared_entry_prefixes`). Returns owned
/// `String`s rather than borrowed `&str` so the two readers' outputs compare
/// directly in that test.
///
/// Scalar or sequence: a session log legitimately owns two namespaces (F-N
/// frictions and W-N wins), so `entry_prefix: [F, W]` must be as valid as
/// `entry_prefix: R`. Reservations are keyed per (artifact, prefix), so the
/// counters stay independent either way.
///
/// Only CITABLE prefixes count ([`crate::util::librarian_guard::is_citable_entry_prefix`]):
/// a declaration the token grammar cannot express declares nothing, here exactly as in the
/// guard. Every write path refuses to create one ([`refuse_taken_prefixes_among`] reads the raw
/// value for that), so a surviving one was hand-written, and `append_entry` names the bound
/// when it meets it.
pub(crate) fn declared_prefixes_from_frontmatter(
    fm: Option<&crate::librarian::frontmatter::Frontmatter>,
) -> Vec<String> {
    raw_declared_prefixes(fm)
        .into_iter()
        .filter(|p| crate::util::librarian_guard::is_citable_entry_prefix(p))
        .collect()
}

/// The refusal of an allocation under `id_prefix` that the ledger does not declare, one of the
/// allocators' two texts: a ledger whose frontmatter declares no prefix at all (`declared` empty),
/// or one that declares others. `label` names the ledger as output may name it (never an absolute
/// path) and `address` is the `id` by which the hint's `doc(update)` call reaches it:
/// `entry_alloc::allocate` (the allocator `append_entry` runs) passes the ledger's key.
pub(crate) fn refuse_undeclared_prefix(
    label: &str,
    id_prefix: &str,
    declared: &[String],
    address: &str,
) -> anyhow::Error {
    if declared.is_empty() {
        return LibrarianRecoverableError::with_hint(
            format!("allocate_entry_id: {label} does not declare an entry_prefix"),
            format!(
                "A ledger declares its id namespace in FRONTMATTER, so the declaration is \
                 committed and survives a fresh clone: doc(action=\"update\", id=\"{address}\", \
                 patch={{extra: {{\"{ENTRY_PREFIX_KEY}\": \"{id_prefix}\"}}}}). Pass a list for a \
                 ledger owning two namespaces. No augmentation and no entry_collection are needed."
            ),
        );
    }
    LibrarianRecoverableError::with_hint(
        format!("allocate_entry_id: `{id_prefix}` is not declared by this ledger"),
        format!(
            "{label} declares `{ENTRY_PREFIX_KEY}: {}` — pass one of those, or add \
             `{id_prefix}` to the list.",
            declared.join(", ")
        ),
    )
}

/// Every non-empty `entry_prefix` value as written, citable or not — what a declaration
/// SAYS, for the paths that must see a bad one in order to refuse or report it.
pub(crate) fn raw_declared_prefixes(
    fm: Option<&crate::librarian::frontmatter::Frontmatter>,
) -> Vec<String> {
    match fm.and_then(|f| f.extra.get(ENTRY_PREFIX_KEY)) {
        Some(Value::String(s)) if !s.trim().is_empty() => vec![s.trim().to_string()],
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

/// Frontmatter key declaring an id namespace owned OUTSIDE the markdown corpus — a
/// benchmark suite, a JSON fixture, a code constant — as a map from prefix to the
/// repo-relative file that owns it: `external_prefix: {TC: scripts/tc-suites/x.json}`.
///
/// Read by `doctor`'s `cited_prefix_with_no_definer`, which stays silent for a declared
/// prefix only while that file still holds a `PREFIX-<n>` id, and by
/// [`refuse_taken_prefixes_among`], for which an external namespace is as owned as a ledger's.
/// Deliberately NOT read by `link_scan`: a resolver that learned the prefix would report
/// every citation of it dangling.
/// docs/issues/archive/2026-09-04-a-namespace-owned-outside-the-corpus-cannot-declare-itself.md
pub const EXTERNAL_PREFIX_KEY: &str = "external_prefix";

/// The `external_prefix` declarations in a parsed frontmatter block, as `(prefix,
/// authority)` pairs. A non-map value, or an entry whose value is not a string, yields
/// nothing for that entry — which leaves every consumer in its conservative state
/// (doctor keeps firing; the uniqueness check simply sees no external owner).
pub(crate) fn declared_external_prefixes(
    fm: Option<&crate::librarian::frontmatter::Frontmatter>,
) -> Vec<(String, String)> {
    let Some(Value::Object(map)) = fm.and_then(|f| f.extra.get(EXTERNAL_PREFIX_KEY)) else {
        return Vec::new();
    };
    map.iter()
        .filter_map(|(prefix, v)| Some((prefix.trim().to_string(), v.as_str()?.trim().to_string())))
        .filter(|(p, a)| !p.is_empty() && !a.is_empty())
        .collect()
}

/// Prefixes MANY ledgers may declare at once, and the only ones.
///
/// `docs/templates/session-log.md` gives every per-work-stream log its own `F-N` frictions
/// and `W-N` wins, and those logs are cited QUALIFIED by file stem
/// (`bug-fix-session-log:F-97`), which is what keeps fifteen `F-7`s apart. Refusing a second
/// declaration of `F` would break the template every reconnaissance run copies. Every other
/// prefix has exactly one owner per repository — see [`refuse_taken_prefixes_among`].
///
/// A list rather than a rule derived from the corpus on purpose: the exemption is a decision
/// about ONE family, and a derived rule ("any prefix several ledgers already share") would
/// bless the next accidental collision the moment it happened twice.
pub const SHARED_ENTRY_PREFIXES: &[&str] = &["F", "W"];

/// Every prefix an `extra` frontmatter map claims — `entry_prefix` and `external_prefix`
/// keys alike. The single definition of "a claim", shared by [`prefix_owners_among`] (reading
/// files) and the write paths (reading a caller's `extra` before anything is written), so the
/// guard and the scan it consults cannot disagree about what a declaration says.
///
/// RAW `entry_prefix` values, uncitable ones included: a claim of `DCTX` must reach
/// [`refuse_taken_prefixes_among`] to be refused, and filtering it here would wave it through.
pub(crate) fn claimed_prefixes(extra: &std::collections::BTreeMap<String, Value>) -> Vec<String> {
    let fm = crate::librarian::frontmatter::Frontmatter {
        extra: extra.clone(),
        ..Default::default()
    };
    raw_declared_prefixes(Some(&fm))
        .into_iter()
        .chain(
            declared_external_prefixes(Some(&fm))
                .into_iter()
                .map(|(p, _)| p),
        )
        .collect()
}

/// Every prefix declared by a document at `paths` under `root`, mapped to the declaring paths
/// (spelled by [`RepoPath`](crate::util::fs::RepoPath)). The write paths pass the documents of the
/// checkout's index.
///
/// Both declarations count as ownership: `entry_prefix` (a ledger allocating ids) and
/// `external_prefix` (a namespace whose ids live outside markdown). Status is ignored, and that is
/// load-bearing: an ARCHIVED ledger still owns its namespace, because citations of its entries
/// still resolve to it, and a new ledger reusing the prefix would capture them as silent wrong
/// edges (docs/issues/archive/2026-08-18-three-ledgers-own-prefix-t-kept-apart-only-by-zero-padding.md).
pub(crate) fn prefix_owners_among(
    paths: impl IntoIterator<Item = std::path::PathBuf>,
    root: &std::path::Path,
) -> Result<std::collections::BTreeMap<String, Vec<String>>> {
    let mut owners: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    let door = crate::librarian::read_door::ReadDoor::new(vec![root.to_path_buf()]);
    for path in paths {
        if !path.starts_with(root) {
            continue;
        }
        let Ok(text) = door.text(&path) else {
            continue;
        };
        // Cheap pre-filter: nearly every artifact declares neither key, and a YAML parse per
        // file is the whole cost of this scan.
        if !text.contains(ENTRY_PREFIX_KEY) && !text.contains(EXTERNAL_PREFIX_KEY) {
            continue;
        }
        let fm = crate::librarian::frontmatter::parse(&text)
            .ok()
            .and_then(|(fm, _)| fm);
        let Some(fm) = fm else { continue };
        let path = crate::util::fs::RepoPath::from(&path).into_string();
        for prefix in claimed_prefixes(&fm.extra) {
            let list = owners.entry(prefix).or_default();
            if !list.contains(&path) {
                list.push(path.clone());
            }
        }
    }
    Ok(owners)
}

/// Whether `prefixes` hold a claim with one owner per repository: a prefix outside
/// [`SHARED_ENTRY_PREFIXES`]. Only such a claim needs the owners read; an uncitable prefix is never
/// a shared one, so it counts too.
pub(crate) fn claims_an_owned_prefix(prefixes: &[String]) -> bool {
    prefixes
        .iter()
        .any(|p| !SHARED_ENTRY_PREFIXES.contains(&p.as_str()))
}

/// Refuse to let `declaring` claim any of `prefixes` that another document of `owners` already owns
/// ([`prefix_owners_among`] over the documents of the checkout's index), naming the owner by
/// `show(owner)` and offering free alternatives; refuse a prefix the entry-token grammar cannot
/// express even when it is free. Reads nothing. `doc(create)`, `doc(update)` and `rekey_prefix` ask
/// it (`create::refuse_taken_prefixes_in_index`); a hand-edited frontmatter bypasses all three,
/// which is what `doctor`'s `entry_prefix_declared_twice` is for.
pub(crate) fn refuse_taken_prefixes_among(
    owners: &std::collections::BTreeMap<String, Vec<String>>,
    declaring: &std::path::Path,
    prefixes: &[String],
    show: &dyn Fn(&str) -> String,
) -> Result<()> {
    let uncitable: Vec<&String> = prefixes
        .iter()
        .filter(|p| !crate::util::librarian_guard::is_citable_entry_prefix(p))
        .collect();
    let claimed: Vec<&String> = prefixes
        .iter()
        .filter(|p| !SHARED_ENTRY_PREFIXES.contains(&p.as_str()))
        .collect();
    // `claimed` only drops the shared family, which is citable, so an empty `claimed` already
    // means an empty `uncitable` — one test covers both.
    if claimed.is_empty() {
        return Ok(());
    }
    // The catalog's WRITE normalization, so any spelling a caller passes compares equal to
    // the stored row. Raw `to_string_lossy` was native on Windows (`C:\…\docs/x.md`)
    // against an all-forward-slash `abs_path`, and refused an owner as a conflict with
    // itself. docs/issues/archive/2026-09-24-prefix-owner-check-compares-path-spellings-as-text.md
    let me = crate::util::fs::RepoPath::from(declaring);

    // Refused before ownership, because a free-but-uncitable prefix is the worse outcome: a
    // taken one at least collides where a scan can see it, while this one allocates, commits
    // and is invisible to every citation reader in both directions.
    if !uncitable.is_empty() {
        let described = uncitable
            .iter()
            .map(|p| format!("`{p}`"))
            .collect::<Vec<_>>()
            .join(", ");
        let suggestions = uncitable
            .iter()
            .map(|p| {
                let letters: String = p
                    .chars()
                    .filter(char::is_ascii_alphabetic)
                    .map(|c| c.to_ascii_uppercase())
                    .collect();
                let free = free_prefix_suggestions(&letters, owners);
                format!(
                    "instead of `{p}`: {}",
                    free.iter()
                        .map(|s| format!("`{s}`"))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })
            .collect::<Vec<_>>()
            .join("; ");
        return Err(
            crate::librarian::tools::LibrarianRecoverableError::with_hint(
                format!(
                    "entry prefix {described} cannot be cited — an entry token is \
                     `[A-Z]{{1,3}}-<n>`, so an id under a longer or non-uppercase prefix \
                     allocates and is written, but no citation can address it and no scan \
                     reports it missing."
                ),
                format!(
                    "Pick one to three uppercase letters — {suggestions} (all free in this \
                     repository). Nothing has been written."
                ),
            ),
        );
    }

    let taken: Vec<(&String, Vec<&String>)> = claimed
        .into_iter()
        .filter_map(|p| {
            let others: Vec<&String> = owners
                .get(p)?
                .iter()
                .filter(|o| o.as_str() != me.as_str())
                .collect();
            (!others.is_empty()).then_some((p, others))
        })
        .collect();
    if taken.is_empty() {
        return Ok(());
    }

    let described = taken
        .iter()
        .map(|(p, others)| {
            let others = others
                .iter()
                .map(|o| show(o.as_str()))
                .collect::<Vec<_>>()
                .join(", ");
            format!("`{p}` is owned by {others}")
        })
        .collect::<Vec<_>>()
        .join("; ");
    let suggestions = taken
        .iter()
        .map(|(p, _)| {
            let free = free_prefix_suggestions(p, owners);
            format!(
                "instead of `{p}`: {}",
                free.iter()
                    .map(|s| format!("`{s}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })
        .collect::<Vec<_>>()
        .join("; ");
    Err(
        crate::librarian::tools::LibrarianRecoverableError::with_hint(
            format!(
                "entry prefix already taken in this repository — {described}. A prefix has one \
             owner per repository, because a bare `PREFIX-N` citation resolves to whichever \
             ledger defines it, and two owners bind each other's citations silently."
            ),
            format!(
                "Pick a free prefix — {suggestions} (checked against every declaration here, \
             archived ledgers included, since their citations still resolve). If this is the \
             SAME namespace continued, extend the existing ledger instead of declaring a \
             second one. `F` and `W` are the only shared family (session logs, cited \
             qualified by file stem). Nothing has been written."
            ),
        ),
    )
}

/// Up to three free prefixes near `requested`, for a refusal to hand the caller a next move
/// it can take rather than a bare "taken". Longer candidates first extend the prefix
/// (`R` -> `RA`, `RB`, ...), a three-letter one varies its last letter; the grammar is
/// `[A-Z]{1,3}`, so nothing longer is ever offered, and the shared family is never offered.
fn free_prefix_suggestions(
    requested: &str,
    owners: &std::collections::BTreeMap<String, Vec<String>>,
) -> Vec<String> {
    let stem = if requested.len() < 3 {
        requested.to_string()
    } else {
        requested[..2].to_string()
    };
    ('A'..='Z')
        .map(|c| format!("{stem}{c}"))
        .filter(|c| {
            c != requested
                && !owners.contains_key(c)
                && !SHARED_ENTRY_PREFIXES.contains(&c.as_str())
        })
        .take(3)
        .collect()
}

/// Frontmatter key by which a ledger declares WHERE its rendered snapshot block
/// lives in the body: that block's header line, verbatim.
///
/// **Lives in frontmatter for exactly [`ENTRY_PREFIX_KEY`]'s reason** — the catalog
/// is machine-local and git-ignored, so an augmentation-column declaration is absent
/// in a fresh clone (HY-10), and the block would silently stop being locatable on
/// every machine but the authoring one. The cost signal was concrete: putting it on
/// [`AugmentationRow`] meant editing 58 construction sites across 21 files to add one
/// optional declaration, which is the struct saying the fact does not belong to it.
///
/// **Declared, never derived, and that is the whole point.** Locating the block by
/// matching `render_template`'s static header instead would be auto-*guessing* a
/// write target, which `docs/adrs/2026-07-10-repair-and-continue-input-handling.md (deleted; git log --all -- docs/adrs/2026-07-10-repair-and-continue-input-handling.md finds it)`
/// § *The boundary* forbids (the decision is now `docs/boxes/knowledge/adr/2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and.md`): an absent `index_after_line` is absent input, not
/// malformed input, and that ADR reserves the teaching error for absent. The
/// derivation is also only safe because the header happens to be unique in today's
/// bodies — a property of the corpus rather than of the scheme, and the very
/// collision
/// `docs/issues/archive/2026-09-12-body-snapshot-row-indices-counts-rows-from-unrelated-tables.md`
/// reports.
///
/// A **scalar** key rather than a nested map, for [`ENTRY_HIGH_WATER_PREFIX`]'s
/// reason: the surgical frontmatter writers operate on single `key: value` lines,
/// and re-emitting the whole block to hold a map reformats hand-authored files
/// (BL-34).
pub const SNAPSHOT_ANCHOR_KEY: &str = "snapshot_anchor";

/// The snapshot block's header line as the artifact itself declares it, or `None`
/// when it declares none.
///
/// `None` is the CORRECT state for most trackers, not a gap to fill. Measured
/// 2026-09-13: of the 15 codescout artifacts carrying both a `render_template` and
/// an `entry_collection`, only **3** render a table into the body at all
/// (`open-issue-work-queue`, `legibility-backlog`,
/// `2026-08-16-iron-law-gate-firing-audit`). The other 12 project their template
/// into `librarian(action="context")` and hold no block to anchor — writing one into
/// them would inject a table their author never had.
///
/// Mirrors [`declared_prefixes_from_frontmatter`] deliberately, down to reading
/// `extra` rather than a typed field, so a caller declares this with the same
/// `doc(action="update", patch={extra: …})` surface that already exists.
pub(crate) fn declared_snapshot_anchor(
    fm: Option<&crate::librarian::frontmatter::Frontmatter>,
) -> Option<String> {
    match fm.and_then(|f| f.extra.get(SNAPSHOT_ANCHOR_KEY)) {
        Some(Value::String(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
        _ => None,
    }
}

/// The inclusive line range `(header, last)` of the contiguous `|`-anchored block
/// headed by `anchor`.
///
/// **Refuses rather than guesses, in both directions.** `None` when the anchor
/// matches no line (the declaration has drifted from the body) and `None` when it
/// matches more than one (the declaration does not identify a block). Silently
/// picking the first match is the defect this whole mechanism exists to avoid: it is
/// what `body_snapshot_row_indices` does on its own, and why a row in an unrelated
/// table counts as a snapshot row.
///
/// Walking **down** from a known header is the mirror of `doctor`'s
/// `table_is_about_status`, which walks **up** from a known data row to find its
/// header. Same contiguity rule, opposite direction.
///
/// **Returns the range because two consumers want different halves of one walk**, and
/// deriving either from the other reintroduces the ambiguity this module exists to
/// end: [`snapshot_block_last_line`] wants the tail line's TEXT, since
/// `insert_index_row` addresses by line text; [`snapshot_rows_in_declared_block`]
/// wants the bounds to scan between. Recovering bounds from the text means
/// `rposition`-ing a line that a second table may repeat verbatim.
pub(crate) fn snapshot_block_range(doc: &str, anchor: &str) -> Option<(usize, usize)> {
    let needle = anchor.trim();
    if needle.is_empty() {
        return None;
    }
    let lines: Vec<&str> = doc.lines().collect();
    let mut header: Option<usize> = None;
    for (i, line) in lines.iter().enumerate() {
        if line.trim() == needle {
            if header.is_some() {
                // Ambiguous: two lines answer to this anchor, so it names no single
                // block. Refusing is the contract — see the doc comment.
                return None;
            }
            header = Some(i);
        }
    }
    let start = header?;
    // Contiguous `|` run below the header: separator row, then data rows. Stops at
    // the first non-table line, so a second table further down the file is out of
    // reach by construction rather than by luck.
    let mut last = start;
    for (i, line) in lines.iter().enumerate().skip(start + 1) {
        if line.trim_start().starts_with('|') {
            last = i;
        } else {
            break;
        }
    }
    Some((start, last))
}

/// The last line of the contiguous `|`-anchored block headed by `anchor` — the line
/// a new row must be inserted AFTER to land at the block's tail.
///
/// Returns the line VERBATIM (minus its newline, as `str::lines` yields it) because
/// `insert_index_row` compares trimmed — a caller that reconstructed the text would
/// risk a whitespace mismatch against the very line it just read.
///
/// A projection of [`snapshot_block_range`]; every refusal case is that function's,
/// and the tests below exercise the walk through this wrapper.
pub(crate) fn snapshot_block_last_line(doc: &str, anchor: &str) -> Option<String> {
    let (_, last) = snapshot_block_range(doc, anchor)?;
    doc.lines().nth(last).map(str::to_string)
}

/// Insert `row` immediately after the first line equal to `after_line`, comparing
/// both trimmed so a caller need not reproduce trailing whitespace.
///
/// Errors when the anchor is absent rather than appending somewhere plausible: a
/// write accepts an explicit target and never infers one, and a missed anchor must
/// abort BEFORE anything is written
/// (`docs/boxes/knowledge/adr/2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and.md`). Returns the whole
/// document so the caller splices it into the same `fs::write` as everything else.
fn insert_index_row(doc: &str, after_line: &str, row: &str) -> std::result::Result<String, String> {
    let needle = after_line.trim();
    let mut out = String::with_capacity(doc.len() + row.len() + 1);
    let mut placed = false;
    for line in doc.split_inclusive('\n') {
        out.push_str(line);
        // FIRST match only. A table separator is not unique across a ledger with
        // several tables, and silently filling every one of them would be a worse
        // outcome than refusing; the caller picks the table by naming a line inside it.
        if !placed && line.trim() == needle {
            if !line.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(row);
            out.push('\n');
            placed = true;
        }
    }
    if placed {
        Ok(out)
    } else {
        Err(format!("no line matching `{after_line}`"))
    }
}

/// Turn a [`RowAnchor`] into the literal line [`insert_index_row`] will match against.
///
/// `Explicit` passes through. `Declared` reads the artifact's [`SNAPSHOT_ANCHOR_KEY`]
/// from `doc`'s own frontmatter and walks that block to its tail, so the row lands
/// after the last existing row rather than under the header — which is what a
/// newest-last ledger wants, and what a caller naming the separator by hand cannot
/// express without knowing the current final row.
///
/// **Three distinct refusals, each naming which half is missing**, because they need
/// different repairs and a single "could not place the row" would send the reader to
/// the wrong one: the artifact declares no anchor (author must declare it), the
/// declaration matches nothing (it has drifted from the body), or it matches several
/// (it names no single block). All three abort before any write.
fn resolve_row_anchor(doc: &str, anchor: &RowAnchor, id: &str, caller: &str) -> Result<String> {
    let declared = match anchor {
        RowAnchor::Explicit(line) => return Ok(line.clone()),
        RowAnchor::Declared => {
            let (fm, _) = crate::librarian::frontmatter::parse(doc).unwrap_or((None, doc));
            declared_snapshot_anchor(fm.as_ref()).ok_or_else(|| {
                LibrarianRecoverableError::with_hint(
                    format!(
                        "{caller}: cannot place the index row for {id}: this artifact declares no \
                         `{SNAPSHOT_ANCHOR_KEY}` — no id was allocated and nothing was written"
                    ),
                    format!(
                        "Either pass `index_after_line` explicitly, or declare the block once: \
                         doc(action=\"update\", id=…, patch={{\"extra\": {{\"{SNAPSHOT_ANCHOR_KEY}\": \
                         \"<the table's header line, verbatim>\"}}}}). Most trackers should declare \
                         NONE — a body that renders no snapshot table has no block to anchor."
                    ),
                )
            })?
        }
    };
    snapshot_block_last_line(doc, &declared).ok_or_else(|| {
        // Which of the two failures it was is worth the extra scan: "matches nothing" and
        // "matches several" look identical from a bare None and have opposite repairs.
        let hits = doc.lines().filter(|l| l.trim() == declared.trim()).count();
        let (why, fix) = if hits == 0 {
            (
                "matches no line in the body",
                "The declaration has drifted from the body — update `snapshot_anchor` to the \
                 table's current header line, or restore the header.",
            )
        } else {
            (
                "matches more than one line in the body",
                "The declaration names no single block. Make the snapshot table's header \
                 distinguishable from the other tables that share it, then re-declare.",
            )
        };
        LibrarianRecoverableError::with_hint(
            format!(
                "{caller}: cannot place the index row for {id}: `{SNAPSHOT_ANCHOR_KEY}` \
                 (`{declared}`) {why} — no id was allocated and nothing was written"
            ),
            fix.to_string(),
        )
    })
}

/// `<#×level> <id> — <title>`, a blank line, the prose with the allocator's validity stamp, a blank
/// line.
pub(crate) fn render_pending_section(id: &str, level: usize, s: &PendingSection) -> Result<String> {
    let heading = "#".repeat(level);
    let prose = s.body.trim_end();
    // Every section the server writes is born with a declared decay class, the same way it
    // is born with a def_re-conformant heading: by construction, not by convention. A
    // caller that already declared one is left alone — double-stamping would make the
    // parser's first-match rule pick between the caller's class and this one arbitrarily. A
    // malformed declaration propagates the parser's own error via `?` — before any write —
    // rather than being joined by a second `**Valid:**` line, which would make the
    // malformed one authoritative under first-wins and leave the entry permanently
    // unparseable. Repair only when exactly one interpretation is correct
    // (docs/boxes/knowledge/adr/2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and.md); a malformed date has
    // none.
    let stamped = match crate::librarian::statements::parse_validity(prose)? {
        Some(_) => prose.to_string(),
        None => format!("**Valid:** dated {}\n\n{prose}", today_iso()),
    };
    // The heading is formatted here and nowhere else: `<level> <ID> — <title>` is exactly
    // `link_scan`'s `def_re`, so an entry written through this path cannot be born
    // undefined. Trailing blank line so the anchor heading that follows is not glued to
    // this section's last prose line.
    Ok(format!("{heading} {id} — {}\n\n{stamped}\n\n", s.title))
}

/// Splice a [`PendingSection`] — and its optional index row — into `doc`, returning the
/// whole document so the caller writes it in ONE `fs::write`.
///
/// **Extracted so the params path can reach it, and shared rather than copied for the
/// reason this module keeps paying for.** It was inline in the prose allocator, which
/// is why `append_entry` accepted `title`/`body`/`anchor_heading`/`index_row` and silently
/// dropped all four: the code that honours them lived inside the branch that excluded it
/// (`docs/issues/archive/2026-09-12-append-entry-drops-section-and-index-row-on-the-params-path.md`).
/// A second copy would have reproduced that the moment either drifted.
///
/// `caller` names the function in the refusal text. Both callers abort BEFORE any write,
/// so both can honestly say nothing was written — see each call site for the ordering that
/// makes that true.
pub(crate) fn splice_pending_section(
    doc: &str,
    id: &str,
    level: usize,
    s: &PendingSection,
    caller: &str,
) -> Result<String> {
    let section_text = render_pending_section(id, level, s)?;
    let with_section = crate::tools::markdown::edit_markdown::perform_section_edit_ext(
        doc,
        &s.anchor_heading,
        "insert_before",
        Some(&section_text),
        None,
        false,
    )
    .map_err(|e| {
        // The document is in memory right here, so the recovery can be CONCRETE instead of
        // a referral. Naming the last top-level headings specifically, because a ledger's
        // append anchor is conventionally its final stanza and `doc(action="get")`'s
        // heading window fills from the top.
        let tail: Vec<String> = crate::librarian::preview::headings::parse(doc)
            .into_iter()
            .filter(|h| h.level <= 2)
            .rev()
            .take(3)
            .map(|h| format!("`{} {}`", "#".repeat(h.level as usize), h.text))
            .collect();
        let tail_hint = if tail.is_empty() {
            "This ledger has no top-level heading to anchor against, so the section must be \
             added by hand."
                .to_string()
        } else {
            format!(
                "Its last top-level headings, closest to the end first, are: {}. A ledger's \
                 append anchor is conventionally the final one.",
                tail.join(", ")
            )
        };
        LibrarianRecoverableError::with_hint(
            format!(
                "{caller}: cannot place {id} before `{}`: {e} — no id was allocated and \
                 nothing was written",
                s.anchor_heading
            ),
            format!(
                "`anchor_heading` must name a heading that exists in the ledger verbatim, \
                 including its `#` prefix. {tail_hint}"
            ),
        )
    })?;
    // The row goes into the SAME string the section went into, so one `fs::write` carries
    // both. Writing it as a second call is exactly the window this closes: the row cannot
    // be written FIRST (the allocator counts a row as a claimed id, so it would consume the
    // number it names), so a caller doing two calls always leaves the entry row-less for
    // the interval between them, and no discipline available to them shortens it.
    match &s.index_row {
        None => Ok(with_section),
        Some(r) => {
            let row = r.row.replace("{id}", id);
            // Resolve the anchor against `with_section` — the bytes about to be written,
            // frontmatter included — so a `Declared` anchor is read from the same document
            // version the row lands in. `?` propagates BEFORE any write, so the caller's
            // "nothing was written" promise still holds.
            let after = resolve_row_anchor(&with_section, &r.after_line, id, caller)?;
            insert_index_row(&with_section, &after, &row).map_err(|e| {
                LibrarianRecoverableError::with_hint(
                    format!(
                        "{caller}: cannot place the index row for {id}: {e} — no id was \
                         allocated and nothing was written"
                    ),
                    "`index_row.after_line` must name a line that exists in the ledger, \
                     compared with surrounding whitespace trimmed. For a newest-first table \
                     that is the separator row, e.g. `|----|-------|`.",
                )
            })
        }
    }
}

/// Today as `YYYY-MM-DD`, UTC. `chrono` is already a workspace dependency and this
/// exact format is already used elsewhere in this module tree (`tools/update.rs`) — a hand-rolled civil-date formatter here would be
/// exactly the duplication that drifts.
fn today_iso() -> String {
    chrono::Utc::now().format("%Y-%m-%d").to_string()
}

/// The refusal of a cite that no form resolves: the text `append_entry` gives.
pub(crate) fn cite_did_not_resolve(raw: &str) -> anyhow::Error {
    LibrarianRecoverableError::with_hint(
        format!("append_entry: cite `{raw}` did not resolve"),
        "Cite a document of this checkout by its key or its repo-relative path (a unique suffix of it is enough), or an entry as <key>:<TOKEN>.".to_string(),
    )
}

/// The refusal of a path cite that `n` documents match: the text `append_entry` gives.
pub(crate) fn cite_is_ambiguous(raw: &str, n: usize) -> anyhow::Error {
    LibrarianRecoverableError::new(format!(
        "append_entry: cite `{raw}` is ambiguous ({n} artifacts match)"
    ))
}

/// Every `<id_prefix>-N` index an artifact's markdown body line-anchors.
///
/// Only line-anchored occurrences count: a markdown heading (`## F-12`) or the
/// leading cell of an index-table row (`| F-12 | ... |`), optionally wrapped in
/// backticks/bold/link brackets. Those are exactly the two surfaces the
/// documented 3-step tracker flow writes. Prose mentions are deliberately
/// ignored — an aside like "planned F-999" must not blow a hole in the
/// numbering, and over-allocating is only safe when the trigger is precise.
///
/// An **empty** set is itself the signal that this artifact keeps no body
/// snapshot at all — a prose-only tracker whose rows live purely in `params`.
/// That is a legitimate design (5 of 28 augmented trackers here), so callers
/// checking for snapshot drift must treat empty as "nothing to reconcile"
/// rather than "everything is missing".
pub(crate) fn body_claimed_indices(body: &str, id_prefix: &str) -> std::collections::BTreeSet<u64> {
    let esc = regex::escape(id_prefix);
    let Ok(re) = regex::Regex::new(&format!(
        r"(?m)^(?:#{{1,6}}[ \t]+|\|[ \t]*)[`*\[]*{esc}-(\d+)\b"
    )) else {
        return Default::default();
    };
    re.captures_iter(body)
        .filter_map(|c| c[1].parse::<u64>().ok())
        .collect()
}

/// The heading level this ledger already uses for its `<id_prefix>-N` entry sections.
///
/// `None` when the body line-anchors no such heading: a params-only tracker, an index of
/// rows with no sections, or a ledger's very first entry. That distinction is the whole
/// point. Callers use this to phrase a hint, and a hint that ASSERTS a level it never
/// read is how `append_entry` came to tell the `###` U-N ledger to write `##` — against
/// its 36 siblings, its own augmentation prompt, and `docs/TAXONOMY.md`, all three of
/// which say `###` (U-40 in `docs/trackers/codescout-usage-frictions.md`).
///
/// The **mode**, not the max or the first match: a ledger can carry a stray heading at
/// another depth — a compacted archive section, a hand-written aside — and the level a
/// new entry should match is the one its siblings overwhelmingly use. Ties break to the
/// shallowest, matching markdown's own nesting sense.
///
/// Deliberately NOT folded into `body_claimed_indices`: that function answers "which ids
/// does the body claim", and its answer counts index rows, which have no heading level at
/// all. Two questions, two scanners, one shared shape.
pub(crate) fn body_entry_heading_level(body: &str, id_prefix: &str) -> Option<usize> {
    let esc = regex::escape(id_prefix);
    let re = regex::Regex::new(&format!(r"(?m)^(#{{1,6}})[ \t]+[`*\[]*{esc}-\d+\b")).ok()?;
    let mut counts: std::collections::BTreeMap<usize, usize> = Default::default();
    for c in re.captures_iter(body) {
        *counts.entry(c[1].len()).or_insert(0) += 1;
    }
    counts
        .into_iter()
        .max_by_key(|&(level, n)| (n, std::cmp::Reverse(level)))
        .map(|(level, _)| level)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_claimed_indices_reads_headings_and_index_rows() {
        let body =
            "## F-3 — a\n\n| ID | x |\n| `F-7` | y |\n###### **F-5** z\n| [F-4](#f-4) | w |\n";
        // The whole set, not just its max: snapshot-drift detection asks WHICH
        // ids the body carries, and a max-only assertion cannot tell a
        // contiguous run from one with holes in it.
        assert_eq!(
            body_claimed_indices(body, "F"),
            [3, 4, 5, 7].into_iter().collect()
        );
    }

    /// The walk's whole job: from a declared header, reach the block's LAST row, so a
    /// new row lands at the tail of a newest-last ledger rather than under the header.
    ///
    /// Fixture detail that is load-bearing: the trailing `prose` line after the table.
    /// Without it the table runs to EOF and the loop's `break` is never exercised, so a
    /// walk that ignored non-table lines entirely would still pass.
    #[test]
    fn snapshot_block_last_line_walks_to_the_blocks_tail() {
        let doc = "---\nkind: tracker\n---\n\n| ID | X |\n|----|---|\n| A-1 | a |\n| A-2 | b |\n\nprose\n";
        assert_eq!(
            snapshot_block_last_line(doc, "| ID | X |").as_deref(),
            Some("| A-2 | b |"),
            "must reach the last row, not stop at the header or the separator"
        );
    }

    /// The discriminating test for
    /// `docs/issues/archive/2026-09-12-body-snapshot-row-indices-counts-rows-from-unrelated-tables.md`:
    /// a SECOND table further down must be unreachable. Contiguity is what makes that
    /// true by construction rather than by the first table happening to be last.
    ///
    /// Mutating the walk to skip non-table lines (or to scan the whole document for the
    /// final `|` line) reds exactly here and nowhere else in this file.
    #[test]
    fn snapshot_block_last_line_cannot_reach_a_second_table() {
        let doc = "| ID | X |\n|----|---|\n| A-1 | a |\n\nprose\n\n| Other | T |\n|---|---|\n| A-9 | z |\n";
        assert_eq!(
            snapshot_block_last_line(doc, "| ID | X |").as_deref(),
            Some("| A-1 | a |"),
            "the walk must stop at the blank line, never crossing into the second table"
        );
    }

    /// Two lines answering to one anchor name no single block, so the anchor is not an
    /// explicit target and the call must refuse rather than take the first.
    ///
    /// Mutating the uniqueness check to `break` on first match (returning `Some`) reds
    /// here and NOT in `..._walks_to_the_blocks_tail` — one kill per guarded site, which
    /// is why this is a separate test rather than another assertion there.
    #[test]
    fn snapshot_block_last_line_refuses_a_duplicate_anchor() {
        let doc =
            "| ID | X |\n|----|---|\n| A-1 | a |\n\nprose\n\n| ID | X |\n|----|---|\n| A-9 | z |\n";
        assert_eq!(
            snapshot_block_last_line(doc, "| ID | X |"),
            None,
            "an anchor matching twice identifies no block; refusing is the contract"
        );
    }

    /// A declaration that has drifted from the body refuses too — the other direction of
    /// the same law, and the one a reader hits after renaming a column.
    #[test]
    fn snapshot_block_last_line_refuses_an_absent_anchor() {
        let doc = "| ID | X |\n|----|---|\n| A-1 | a |\n";
        assert_eq!(snapshot_block_last_line(doc, "| Gone | Y |"), None);
        assert_eq!(
            snapshot_block_last_line(doc, "   "),
            None,
            "a blank declaration is absent, not a match against a blank line"
        );
    }

    /// A header with no rows under it yields the header itself, so the first row of an
    /// empty table lands directly beneath it. Degenerate but reachable: it is the state
    /// of every snapshot block on the day it is created.
    #[test]
    fn snapshot_block_last_line_on_an_empty_table_returns_the_header() {
        let doc = "| ID | X |\n\nprose\n";
        assert_eq!(
            snapshot_block_last_line(doc, "| ID | X |").as_deref(),
            Some("| ID | X |")
        );
    }

    /// `declared_snapshot_anchor` reads `extra`, so it must accept what a caller writes
    /// through `doc(update, patch={extra: …})` and reject what would silently become a
    /// match against a blank line.
    #[test]
    fn declared_snapshot_anchor_reads_the_frontmatter_key_and_rejects_blanks() {
        let parse = |doc: &str| {
            let (fm, _) = crate::librarian::frontmatter::parse(doc).unwrap();
            declared_snapshot_anchor(fm.as_ref())
        };
        assert_eq!(
            parse("---\nkind: tracker\nsnapshot_anchor: '| ID | X |'\n---\n\nbody\n").as_deref(),
            Some("| ID | X |")
        );
        assert_eq!(
            parse("---\nkind: tracker\nsnapshot_anchor: '   '\n---\n\nbody\n"),
            None,
            "whitespace-only is a non-declaration, not an anchor"
        );
        assert_eq!(
            parse("---\nkind: tracker\n---\n\nbody\n"),
            None,
            "no key at all is the CORRECT state for most trackers"
        );
    }

    #[test]
    fn body_claimed_indices_ignores_prose_mentions() {
        // A speculative aside must not blow a hole in the numbering — nor count
        // as the body "carrying" that row for snapshot-drift purposes.
        let body = "## F-3 — a\n\nWe should file F-999 for this later. See also F-500.\n";
        assert_eq!(body_claimed_indices(body, "F"), [3].into_iter().collect());
    }

    #[test]
    fn body_claimed_indices_respects_prefix_boundaries() {
        // `F` must not match `FX-9`, and `F-12x` is not `F-12`.
        let body = "## FX-900 — other tracker\n## F-12x — malformed\n## F-2 — real\n";
        assert_eq!(body_claimed_indices(body, "F"), [2].into_iter().collect());
    }

    /// The section text is built in one place: `splice_pending_section` inserts exactly what
    /// `render_pending_section` returns, so the cutover renders a recovered entry as a live write does.
    #[test]
    fn render_pending_section_is_the_text_splice_inserts() {
        let doc = "# L\n\n## U-1 — first\n\nx\n\n## Template for new entries\n";
        let section_of = |body: &str| PendingSection {
            title: "second".into(),
            body: body.into(),
            anchor_heading: "## Template for new entries".into(),
            index_row: None,
        };
        for body in ["prose here\n", "**Valid:** dated 2026-01-02\n\nprose here"] {
            let s = section_of(body);
            let section = render_pending_section("U-2", 2, &s).unwrap();
            let spliced = splice_pending_section(doc, "U-2", 2, &s, "test").unwrap();
            let anchor = "## Template for new entries\n";
            assert_eq!(spliced, doc.replace(anchor, &format!("{section}{anchor}")));
        }
        let stamped = render_pending_section("U-2", 3, &section_of("prose here\n")).unwrap();
        let today = today_iso();
        assert_eq!(
            stamped,
            format!("### U-2 — second\n\n**Valid:** dated {today}\n\nprose here\n\n")
        );
        let declared =
            render_pending_section("U-2", 2, &section_of("**Valid:** dated 2026-01-02\n\nx"))
                .unwrap();
        assert_eq!(
            declared,
            "## U-2 — second\n\n**Valid:** dated 2026-01-02\n\nx\n\n"
        );
        let malformed = render_pending_section("U-2", 2, &section_of("**Valid:** dated nope\n\nx"));
        assert!(
            malformed.is_err(),
            "a malformed declaration is refused, not double-stamped"
        );
    }

    /// An anchor that names no heading is refused with a recovery built from the document in
    /// hand: the hint names its last top-level headings with their `#` prefix, so the retry can
    /// be composed from the error alone, and does not send the caller to `doc(action="get")`,
    /// whose heading window fills from the top while a ledger's anchor is its last heading.
    /// docs/issues/archive/2026-08-27-append-entry-anchor-is-undiscoverable-through-the-surface-its-error-names.md
    #[test]
    fn a_bad_anchor_names_the_anchors_that_do_exist() {
        let doc = "---\nkind: tracker\nentry_prefix: R\n---\n\n# Ledger\n\n## R-7 — an entry\n\n\
                   ## Template for new entries\n";
        let section = PendingSection {
            title: "never lands".into(),
            body: "x".into(),
            anchor_heading: "## No Such Heading".into(),
            index_row: None,
        };
        let err = splice_pending_section(doc, "R-8", 2, &section, "test").unwrap_err();
        let rec = err
            .downcast_ref::<LibrarianRecoverableError>()
            .expect("a recoverable refusal");
        let hint = rec.hint.clone().unwrap_or_default();
        assert!(
            rec.message
                .contains("cannot place R-8 before `## No Such Heading`"),
            "{}",
            rec.message
        );
        assert!(
            hint.contains("`## Template for new entries`"),
            "the hint names the anchor that exists, with its `#` prefix: {hint}"
        );
        assert!(
            !format!("{err:#}").contains("doc(action=\"get\""),
            "no referral to the surface that cannot answer: {hint}"
        );
    }
    // mutation: drop `tail_hint` from the hint, or put the `doc(action="get")` referral back.

    /// An index row whose anchor line is not in the ledger is refused, naming the index row (the
    /// section anchor was fine), so the section never lands without its row.
    #[test]
    fn a_missing_index_row_anchor_is_refused_naming_the_index_row() {
        let doc = "# Ledger\n\n| ID | Title |\n|----|-------|\n| F-1 | first |\n\n\
                   ## Template for new entries\n";
        let section = PendingSection {
            title: "never lands".into(),
            body: "x".into(),
            anchor_heading: "## Template for new entries".into(),
            index_row: Some(PendingIndexRow {
                row: "| {id} | never |".into(),
                after_line: RowAnchor::Explicit("| NO SUCH SEPARATOR |".into()),
            }),
        };
        let err = splice_pending_section(doc, "F-2", 2, &section, "test").unwrap_err();
        let text = format!("{err:#}");
        assert!(
            text.contains("cannot place the index row for F-2"),
            "names WHICH anchor failed: {text}"
        );
    }
    // mutation: skip the row when its anchor is missing (return `with_section`) -> Ok.

    #[test]
    fn body_entry_heading_level_reads_the_level_the_siblings_use() {
        // The U-N ledger's real shape: H3 sections under an H1 title. Asserting H2
        // here — which the hint used to do unconditionally — is the defect (U-40).
        let body = "# Ledger\n\n### U-38 — a\n\n### U-39 — b\n";
        assert_eq!(body_entry_heading_level(body, "U"), Some(3));
    }

    #[test]
    fn body_entry_heading_level_takes_the_mode_not_the_first_or_the_max() {
        // A stray heading at another depth — a compacted archive section, an aside —
        // must not decide the level for every future entry. Two H3s outvote one H2.
        let body = "## R-1 — old, hand-written\n### R-2 — a\n### R-3 — b\n";
        assert_eq!(body_entry_heading_level(body, "R"), Some(3));
    }

    #[test]
    fn body_entry_heading_level_is_none_when_nothing_is_headed() {
        // Index rows carry no heading level, and a first entry has no sibling to
        // match. Both must read as "unknown" rather than as a default, or the caller
        // cannot tell an asserted level from an observed one.
        let body = "# Ledger\n\n| ID | Title |\n|----|-------|\n| F-7 | a row |\n";
        assert_eq!(body_entry_heading_level(body, "F"), None);
        assert_eq!(body_entry_heading_level("# Empty\n", "F"), None);
    }

    #[test]
    fn body_entry_heading_level_respects_prefix_boundaries() {
        // Same boundary rule as body_claimed_indices: `F` must not match `FX-9`.
        let body = "###### FX-900 — other ledger\n## F-2 — real\n";
        assert_eq!(body_entry_heading_level(body, "F"), Some(2));
    }

    #[test]
    fn body_claimed_indices_is_empty_when_body_claims_nothing() {
        // Empty is load-bearing: it is how a prose-only tracker is recognised,
        // so snapshot-drift checks stay silent instead of reporting every row
        // as missing. See `body_claimed_indices`.
        assert!(body_claimed_indices("# Tracker\n\nno entries yet\n", "F").is_empty());
    }

    /// The guard and the allocator each read `entry_prefix`, by different mechanisms,
    /// and they must agree — a disagreement is silent in the dangerous direction: the
    /// allocator honours a form the guard is blind to, so entries in that ledger can
    /// be hand-written past the allocator with no error anywhere.
    ///
    /// Two readers is forced, not sloppy. `src/util/librarian_guard.rs` compiles under
    /// `--no-default-features` where `serde_yml` does not exist, so it hand-parses;
    /// this side already parses `fm` for `entry_high_water_<PREFIX>` and would be made
    /// worse, not better, by reading one frontmatter block two ways. What is NOT
    /// acceptable is holding the agreement in a doc comment — this project has paid
    /// for prose-enforced co-change contracts before
    /// (`docs/adrs/2026-07-25-embedding-transport-boundary.md (deleted; git log --all -- docs/adrs/2026-07-25-embedding-transport-boundary.md finds it)`, where a duplicated
    /// `reqwest` client carried "Mirrors the codescout-embed RemoteEmbedder guard" and
    /// cost 48 needlessly-compiled crates). This test is the mechanism that comment
    /// stood in for.
    #[test]
    fn both_entry_prefix_readers_agree_on_every_yaml_form() {
        for (label, doc) in [
            ("scalar", "---\nkind: tracker\nentry_prefix: R\n---\n\n# L\n"),
            (
                "quoted scalar",
                "---\nkind: tracker\nentry_prefix: 'HY'\n---\n\n# L\n",
            ),
            (
                "double-quoted scalar",
                "---\nkind: tracker\nentry_prefix: \"HY\"\n---\n\n# L\n",
            ),
            (
                "inline flow",
                "---\nkind: tracker\nentry_prefix: [F, W]\n---\n\n# L\n",
            ),
            (
                "block sequence",
                "---\nkind: tracker\nentry_prefix:\n  - F\n  - W\n---\n\n# L\n",
            ),
            (
                "sequence then sibling key",
                "---\nkind: tracker\nentry_prefix:\n  - F\n  - W\nentry_high_water_F: 3\n---\n\n# L\n",
            ),
            // FLUSH items — zero extra indentation — are valid YAML, are the style
            // `serde_yml` emits, and are the form 5 of this repo's 45 `entry_prefix`
            // ledgers use on disk, including the busiest (`bug-fix-session-log.md`).
            // Every block-sequence fixture above is INDENTED; that omission is what let
            // `declared_entry_prefixes` ship a branch that breaks on the first flush
            // item and returns `[]`, so `append_entry`'s cross-host high-water collision
            // guard and the librarian write guard both silently skipped those five
            // files. Indent these two and the hole reopens with the suite still green.
            (
                "flush block sequence",
                "---\nkind: tracker\nentry_prefix:\n- F\n- W\n---\n\n# L\n",
            ),
            // Pairs with the case above: the fix deletes the indentation test, so this
            // pins that the ITEM test (`- ` absent ends the sequence) is what keeps a
            // sibling key from being swallowed as a list item.
            (
                "flush sequence then sibling key",
                "---\nkind: tracker\nentry_prefix:\n- F\n- W\nentry_high_water_F: 3\n---\n\n# L\n",
            ),
            ("absent", "---\nkind: tracker\n---\n\n# L\n"),
            ("bare key", "---\nkind: tracker\nentry_prefix:\n---\n\n# L\n"),
            (
                "empty string",
                "---\nkind: tracker\nentry_prefix: ''\n---\n\n# L\n",
            ),
            (
                "empty flow list",
                "---\nkind: tracker\nentry_prefix: []\n---\n\n# L\n",
            ),
            ("no frontmatter at all", "# L\n\nentry_prefix: R\n"),
            // UNCITABLE declarations — the population the thirteen fixtures above never
            // reached, so the length and case rules were exercised by nothing and
            // `DCTX` shipped as a live ledger both readers disagreed about
            // (docs/issues/archive/2026-09-21-a-four-letter-entry-prefix-allocates-but-cannot-be-cited.md).
            // Each value is one the entry-token grammar `[A-Z]{1,3}-\d+` cannot express;
            // shorten `DCTX` to three letters or uppercase `r` and the case stops
            // discriminating.
            (
                "four letters",
                "---\nkind: tracker\nentry_prefix: DCTX\n---\n\n# L\n",
            ),
            // Mixed list: the citable member must survive, so a reader that drops the
            // whole list on one bad member is caught too.
            (
                "four letters beside a citable one",
                "---\nkind: tracker\nentry_prefix: [DCTX, DWF]\n---\n\n# L\n",
            ),
            (
                "lowercase",
                "---\nkind: tracker\nentry_prefix: r\n---\n\n# L\n",
            ),
        ] {
            let (fm, _body) = crate::librarian::frontmatter::parse(doc).unwrap();
            let librarian_side = declared_prefixes_from_frontmatter(fm.as_ref());
            let guard_side = crate::util::librarian_guard::declared_entry_prefixes(doc);
            assert_eq!(
                librarian_side, guard_side,
                "{label}: the allocator and the guard must read entry_prefix identically — \
                 a form only one of them honours is a silent hole in the guard"
            );
        }
    }

    // ---- prefix uniqueness: the policy `doc(create)`, `doc(update)` and `rekey_prefix` run ------
    //
    // `create::refuse_taken_prefixes_in_index` reads the owners from the checkout's index
    // (`prefix_owners_among`) and refuses through `refuse_taken_prefixes_among`; its own tests
    // pin that wiring. These pin the policy over files written to a temp repository.

    /// A temp repository (a `.git` directory makes it one for `lookup_git_root`) holding `files`,
    /// and their absolute paths: the population an index of it would list.
    fn repo_with(files: &[(&str, &str)]) -> (tempfile::TempDir, Vec<std::path::PathBuf>) {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join(".git")).unwrap();
        let mut paths = Vec::new();
        for (rel, text) in files {
            let p = tmp.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, text).unwrap();
            paths.push(p);
        }
        (tmp, paths)
    }

    /// The refusal of `declaring` claiming `prefixes`, with the owners read from `population`
    /// under `declaring`'s git root and each named by its stored path.
    fn refuse_taken(
        population: &[std::path::PathBuf],
        declaring: &std::path::Path,
        prefixes: &[&str],
    ) -> Result<()> {
        let prefixes: Vec<String> = prefixes.iter().map(|p| p.to_string()).collect();
        if !claims_an_owned_prefix(&prefixes) {
            return Ok(());
        }
        let dir = declaring.parent().unwrap();
        let root = crate::librarian::current_project::lookup_git_root(dir)
            .unwrap_or_else(|| dir.to_path_buf());
        let owners = prefix_owners_among(population.iter().cloned(), &root)?;
        refuse_taken_prefixes_among(&owners, declaring, &prefixes, &|owner| owner.to_string())
    }

    fn recoverable(err: anyhow::Error) -> (String, String) {
        let rec = err
            .downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>()
            .expect("a refusal the caller can act on must stay recoverable");
        (rec.message.clone(), rec.hint.clone().unwrap_or_default())
    }

    /// The whole feature in one case: a second ledger claiming a taken prefix is refused, and
    /// the refusal names who owns it and what is free. The remedy half is asserted as SHAPE
    /// (an owner path, a free alternative), never as prose, so rewording stays green and the
    /// deletion of either half reds.
    #[test]
    fn a_prefix_another_ledger_owns_is_refused_naming_the_owner_and_a_free_alternative() {
        let (tmp, population) = repo_with(&[(
            "docs/trackers/recon.md",
            "---\nkind: tracker\nentry_prefix: R\n---\n\n## R-1 — first\n",
        )]);
        let err = refuse_taken(
            &population,
            &tmp.path().join("docs/trackers/new.md"),
            &["R"],
        )
        .unwrap_err();
        let (message, hint) = recoverable(err);
        let text = format!("{message} {hint}");
        assert!(text.contains("recon.md"), "must name the owner: {text}");
        assert!(
            text.contains("`RA`") || text.contains("`RB`"),
            "must offer a free alternative to pick instead: {text}"
        );
    }
    // mutation: `refuse_taken_prefixes_among` returns Ok when a claimed prefix has an owner.

    /// A suggested alternative is FREE. Load-bearing: `RA` is taken here, so a suggestion
    /// list that skipped the ownership check would offer it, and the first test cannot see
    /// that, since its fixture owns only `R` and every `R?` candidate is free anyway.
    #[test]
    fn a_suggested_alternative_is_never_itself_taken() {
        let (tmp, population) = repo_with(&[
            ("docs/trackers/r.md", "---\nentry_prefix: R\n---\n"),
            ("docs/trackers/ra.md", "---\nentry_prefix: RA\n---\n"),
        ]);
        let err = refuse_taken(
            &population,
            &tmp.path().join("docs/trackers/new.md"),
            &["R"],
        )
        .unwrap_err();
        let (_, hint) = recoverable(err);
        assert!(!hint.contains("`RA`"), "offered a taken prefix: {hint}");
        assert!(
            hint.contains("`RB`"),
            "the next free one should be offered: {hint}"
        );
    }
    // mutation: `free_prefix_suggestions` ignores `owners`.

    /// A prefix the entry-token grammar cannot express is refused even when FREE. The `DCX`
    /// control is load-bearing: without it, a refusal of EVERY prefix passes.
    /// docs/issues/archive/2026-09-21-a-four-letter-entry-prefix-allocates-but-cannot-be-cited.md
    #[test]
    fn a_prefix_the_token_grammar_cannot_express_is_refused_even_when_free() {
        let (tmp, population) = repo_with(&[]);
        let new = tmp.path().join("docs/trackers/new.md");
        for bad in ["DCTX", "r"] {
            let (message, hint) = recoverable(refuse_taken(&population, &new, &[bad]).unwrap_err());
            assert!(message.contains(bad), "must name `{bad}`: {message}");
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
        refuse_taken(&population, &new, &["DCX"])
            .expect("a free three-letter prefix is citable and must pass");
    }
    // mutation: drop the `uncitable` refusal.

    /// Re-declaring your OWN prefix is not a conflict: `doc(update)` rewrites the whole `extra`
    /// value, so a ledger touching an unrelated key re-sends its own declaration.
    #[test]
    fn a_ledger_re_declaring_its_own_prefix_is_not_a_conflict() {
        let (tmp, population) = repo_with(&[(
            "docs/trackers/recon.md",
            "---\nkind: tracker\nentry_prefix: R\n---\n",
        )]);
        refuse_taken(
            &population,
            &tmp.path().join("docs/trackers/recon.md"),
            &["R"],
        )
        .expect("the owner re-declaring its own prefix must pass");
    }
    // mutation: count `declaring` among the other owners.

    /// The owner is recognized under any spelling of its path that `RepoPath` maps onto the
    /// stored one. On Linux `trackers\recon.md` is ONE filename component, so this path names no
    /// real file: it is only a second spelling of the stored path, which is what `declaring` is
    /// on Windows (`C:\…\docs/trackers/recon.md`).
    /// docs/issues/archive/2026-09-24-prefix-owner-check-compares-path-spellings-as-text.md
    #[test]
    fn the_owner_is_recognized_under_a_backslash_spelling_of_its_own_path() {
        let (tmp, population) = repo_with(&[(
            "docs/trackers/recon.md",
            "---\nkind: tracker\nentry_prefix: R\n---\n",
        )]);
        refuse_taken(
            &population,
            // Load-bearing: the last separator is a BACKSLASH. With `/` this is the
            // byte-identical spelling and the test passes whether or not `me` is normalized.
            &tmp.path().join("docs").join("trackers\\recon.md"),
            &["R"],
        )
        .expect("a second spelling of the owner's own path must not read as another owner");
    }
    // mutation: compare `declaring.to_string_lossy()` instead of `RepoPath::from(declaring)`.

    /// The one shared family. Load-bearing: the declarer here would be refused for `R` in the
    /// same call if the exemption were a blanket "allow everything", so the case pins that the
    /// exemption is F/W and nothing wider.
    #[test]
    fn the_session_log_family_is_shared_and_nothing_else_is() {
        let (tmp, population) = repo_with(&[
            (
                "docs/trackers/a-session-log.md",
                "---\nentry_prefix: [F, W]\n---\n",
            ),
            ("docs/trackers/recon.md", "---\nentry_prefix: R\n---\n"),
        ]);
        let new = tmp.path().join("docs/trackers/b-session-log.md");
        refuse_taken(&population, &new, &["F", "W"])
            .expect("every session log declares F and W, cited qualified by stem");
        assert!(
            refuse_taken(&population, &new, &["F", "W", "R"]).is_err(),
            "the exemption covers F and W only"
        );
    }
    // mutation: `SHARED_ENTRY_PREFIXES` check skipped in `refuse_taken_prefixes_among`.

    /// An `external_prefix` declaration owns its prefix exactly as a ledger does: a ledger
    /// declaring `entry_prefix: TC` would make `TC` known to the resolver and turn every
    /// citation of the benchmark's ids dangling.
    #[test]
    fn an_external_namespace_owns_its_prefix() {
        let (tmp, population) = repo_with(&[(
            "docs/trackers/benchmark.md",
            "---\nexternal_prefix:\n  TC: scripts/tc-suites/legacy-natural.json\n---\n",
        )]);
        assert!(refuse_taken(
            &population,
            &tmp.path().join("docs/trackers/new.md"),
            &["TC"],
        )
        .is_err());
    }
    // mutation: `claimed_prefixes` drops the `external_prefix` half.

    /// Status is ignored: an archived ledger's namespace is still bound by every citation of its
    /// entries, so reusing it captures them. Pinned against an "active documents only"
    /// optimisation that would read as harmless.
    #[test]
    fn an_archived_ledger_still_owns_its_prefix() {
        let (tmp, population) = repo_with(&[(
            "docs/trackers/archive/old.md",
            "---\nkind: tracker\nstatus: archived\nentry_prefix: U\n---\n",
        )]);
        assert!(refuse_taken(
            &population,
            &tmp.path().join("docs/trackers/new.md"),
            &["U"],
        )
        .is_err());
    }

    /// Ownership is per REPOSITORY: bare citations resolve inside one repository, and a
    /// cross-repository citation is qualified (`<repo>:<TOKEN>`). Load-bearing: the two temp
    /// repositories are SIBLINGS, so neither path is a prefix of the other.
    #[test]
    fn a_ledger_in_another_repository_does_not_own_the_prefix_here() {
        let (_other, population) =
            repo_with(&[("docs/trackers/recon.md", "---\nentry_prefix: R\n---\n")]);
        let here = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(here.path().join(".git")).unwrap();
        refuse_taken(
            &population,
            &here.path().join("docs/trackers/new.md"),
            &["R"],
        )
        .expect("a prefix owned in a sibling repository is free here");
    }
    // mutation: drop the `path.starts_with(root)` filter in `prefix_owners_among`.
}
